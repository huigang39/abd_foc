use super::*;
use rt_shared::fs_util::{MAX_RPC_LINE_BYTES, read_bounded_line};

pub fn daemon_discovery_file() -> PathBuf {
    let dir = std::env::temp_dir().join("rtscope");
    let _ = fs::create_dir_all(&dir);
    dir.join("rtscope-daemon.json")
}

fn build_diagnostics(state: &RtscopeDaemonState) -> Value {
    let mut channel_stats = serde_json::Map::new();
    let total = state.samples.len();
    for (idx, name) in state.channels.iter().enumerate() {
        let mut count = 0usize;
        let mut min = f64::INFINITY;
        let mut max = f64::NEG_INFINITY;
        let mut sum = 0.0_f64;
        let mut sq_sum = 0.0_f64;
        let mut last = None;
        for (_, ys) in state.samples.col_slices(idx, 0..total) {
            for &v in ys {
                if v.is_finite() {
                    count += 1;
                    if v < min {
                        min = v;
                    }
                    if v > max {
                        max = v;
                    }
                    sum += v;
                    sq_sum += v * v;
                    last = Some(v);
                }
            }
        }
        if count > 0 {
            let n = count as f64;
            channel_stats.insert(
                name.clone(),
                json!({
                    "count": count,
                    "min": min,
                    "max": max,
                    "mean": sum / n,
                    "rms": (sq_sum / n).sqrt(),
                    "last": last,
                }),
            );
        }
    }
    let t_first = state.samples.front_time();
    let t_last = state.samples.back_time();
    let preset_tab_ids: Vec<String> = state
        .profile
        .as_ref()
        .map(|p| p.preset_tabs.iter().map(|t| t.id.clone()).collect())
        .unwrap_or_default();
    json!({
        "sampleSeq": state.sample_seq,
        "clearSeq": state.clear_seq,
        "uiRevision": state.ui_revision,
        "channelVersion": state.channel_version,
        "bufferedRows": state.samples.len(),
        "maxPoints": state.max_points,
        "paused": state.paused,
        "windowS": state.window_s,
        "fftPoints": state.fft_points,
        "scaleMode": state.scale_mode,
        "activeTab": state.active_tab,
        "channels": state.channels,
        "visibleChannels": state.visible_channels,
        "presetTabIds": preset_tab_ids,
        "timeRangeS": [t_first, t_last],
        "trigger": {
            "mode": state.trigger_mode,
            "edge": state.trigger_edge,
            "channel": state.trigger_channel,
            "level": state.trigger_level,
            "singleArmed": state.single_armed,
            "singleTriggeredAt": state.single_triggered_at
        },
        "channelStats": channel_stats
    })
}

fn read_samples(state: &RtscopeDaemonState, params: &Value) -> Value {
    let since = params["sinceSeq"].as_u64().unwrap_or(0);
    let max_rows = params["maxRows"].as_u64().unwrap_or(8192).min(65_536) as usize;
    let binary_format = params["format"].as_str() == Some("b64");
    let restarted = since > state.sample_seq;
    let since = if restarted { 0 } else { since };
    let known_revision = params["knownRevision"].as_u64();
    let include_meta = params["includeMeta"].as_bool().unwrap_or(true)
        && (restarted || known_revision != Some(state.ui_revision));
    let available = state.samples.len();
    let delta_rows = (state.sample_seq.saturating_sub(since)) as usize;
    let take_n = delta_rows.min(available).min(max_rows);
    let start_idx = available.saturating_sub(take_n);
    let truncated = !restarted && delta_rows > take_n;
    let mut delta = if binary_format {
        let stride = 1 + state.channels.len();
        let mut flat = Vec::with_capacity(take_n * stride);
        state
            .samples
            .extend_row_major(start_idx..available, state.channels.len(), &mut flat);
        json!({
            "seq": state.sample_seq,
            "clearSeq": state.clear_seq,
            "uiRevision": state.ui_revision,
            "channelVersion": state.channel_version,
            "truncated": truncated,
            "rowStride": stride,
            "rowsB64": rt_shared::f64_b64::encode_f64s(&flat)
        })
    } else {
        let rows: Vec<Vec<f64>> = (start_idx..available)
            .map(|i| state.samples.row_vec(i, state.channels.len()))
            .collect();
        json!({
            "seq": state.sample_seq,
            "clearSeq": state.clear_seq,
            "uiRevision": state.ui_revision,
            "channelVersion": state.channel_version,
            "truncated": truncated,
            "rows": rows
        })
    };
    if restarted {
        delta["reset"] = true.into();
    }
    if include_meta || known_revision.is_none() {
        delta["channels"] = json!(state.channels);
    }
    if include_meta {
        let mut ch_defs = Vec::new();
        for (idx, ch_name) in state.channels.iter().enumerate() {
            let meta = state.channel_meta(ch_name, idx);
            ch_defs.push(json!({
                "id": meta.id,
                "label": meta.label,
                "group": meta.group,
                "unit": meta.unit,
                "color": meta.color,
                "colorIndex": idx,
                "axisGroup": meta.axis_group,
                "dashed": meta.dashed,
                "hidden": meta.hidden
            }));
        }
        let axis_groups = state
            .profile
            .as_ref()
            .map(|p| json!(p.axis_groups))
            .unwrap_or_else(|| json!({}));
        delta["channelDefs"] = Value::Array(ch_defs);
        delta["presetTabs"] = state
            .profile
            .as_ref()
            .map(|profile| json!(profile.preset_tabs))
            .unwrap_or_else(|| json!([]));
        delta["axisGroups"] = axis_groups;
        delta["defaultVisible"] = json!(state.visible_channels);
        delta["defaultWindowS"] = state.window_s.into();
        delta["defaultScaleMode"] = json!(state.scale_mode);
    }
    delta
}

fn configure_scope(state: &mut RtscopeDaemonState, params: &Value) -> Result<Value, String> {
    if let Some(action) = params["action"].as_str()
        && !matches!(action, "load_profile" | "apply_profile")
    {
        if action == "open_tab" {
            let tab_id = params["tabId"].as_str().unwrap_or("live-cal").to_owned();
            let title_opt = params["title"].as_str().map(str::to_owned);
            let chs_opt: Option<Vec<String>> = params["channels"].as_array().map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            });
            state.open_tab(tab_id, title_opt, chs_opt);
            return Ok(if params["quiet"] == true {
                json!({"ok": true})
            } else {
                state.build_scope_frame()
            });
        }
        if action == "open_model" {
            let model_id = params["modelId"].as_str().unwrap_or("");
            let tab_id = params["tabId"].as_str();
            let committed = params["committed"].as_bool().unwrap_or(false);
            let mut pvals = BTreeMap::new();
            if let Some(obj) = params["params"].as_object() {
                for (k, v) in obj {
                    if let Some(f) = v.as_f64() {
                        pvals.insert(k.clone(), f);
                    }
                }
            }
            let scatter: Vec<[f64; 2]> = params["measuredScatter"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|pt| {
                            let pair = pt.as_array()?;
                            Some([pair.first()?.as_f64()?, pair.get(1)?.as_f64()?])
                        })
                        .collect()
                })
                .unwrap_or_default();
            return state
                .open_model(model_id, tab_id, committed, &pvals, &scatter)
                .map(|()| {
                    if params["quiet"] == true {
                        json!({"ok": true})
                    } else {
                        state.build_scope_frame()
                    }
                });
        }
        return state.apply_scope_action(params);
    }
    if let Some(p) = params["path"].as_str() {
        let path = Path::new(p);
        let skip =
            params["background"].as_bool() == Some(true) && state.should_skip_background_path(path);
        return if skip {
            Ok(if params["quiet"] == true {
                json!({"ok": true})
            } else {
                state.build_scope_frame()
            })
        } else {
            state.load_profile_from_path(path).map(|()| {
                if params["quiet"] == true {
                    json!({"ok": true})
                } else {
                    state.build_scope_frame()
                }
            })
        };
    }
    if params.get("profile").is_some_and(Value::is_object) {
        let skip = params["background"].as_bool() == Some(true)
            && state.should_skip_background_value(&params["profile"]);
        return if skip {
            Ok(if params["quiet"] == true {
                json!({"ok": true})
            } else {
                state.build_scope_frame()
            })
        } else {
            state.apply_profile_value(&params["profile"]).map(|()| {
                if params["quiet"] == true {
                    json!({"ok": true})
                } else {
                    state.build_scope_frame()
                }
            })
        };
    }
    Err("scope.configure 缺少 path, profile 或 action 参数".into())
}

pub fn handle_rpc_request(state: &mut RtscopeDaemonState, req: &Value) -> Value {
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let method = req["method"].as_str().unwrap_or("");
    let params = req.get("params").unwrap_or(&Value::Null);

    let result: Result<Value, String> = match method {
        "ping" | "daemon.info" => Ok(json!({
            "tool": "rtscope",
            "version": env!("CARGO_PKG_VERSION"),
            "protocolVersion": rt_shared::contracts::RTSCOPE_PROTOCOL_VERSION,
            "profileName": state.profile.as_ref().map(|p| p.name.as_str()),
            "samples": state.samples.len(),
            "channels": state.channels,
            "channelVersion": state.channel_version
        })),
        "scope.configure" => configure_scope(state, params),
        "scope.read" => match params["view"].as_str() {
            Some("diagnostics") => Ok(build_diagnostics(state)),
            Some("samples") => Ok(read_samples(state, params)),
            Some("summary") => Ok(state.frame(true)),
            _ => Ok(state.frame(params["summaryOnly"] == true)),
        },
        "scope.ingest" => state.ingest_rpc(params),
        _ => Err(format!("未知 rtscope RPC 方法: {method}")),
    };

    match result {
        Ok(val) => {
            let mut response = json!({"jsonrpc": "2.0", "id": id});
            response["result"] = val;
            response
        }
        Err(err) => {
            json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000, "message": err}})
        }
    }
}

pub fn run_daemon(port: u16, window_s: f64) -> Result<Value, String> {
    let listener =
        TcpListener::bind(("127.0.0.1", port)).map_err(|e| format!("绑定端口失败: {e}"))?;
    let actual_port = listener.local_addr().map_err(|e| e.to_string())?.port();

    let disc = daemon_discovery_file();
    let _ = fs::write(
        &disc,
        serde_json::to_vec_pretty(&json!({
            "tool": "rtscope",
            "port": actual_port,
            "pid": std::process::id()
        }))
        .unwrap_or_default(),
    );

    println!(
        "{}",
        json!({"tool": "rtscope", "ready": true, "port": actual_port})
    );
    let _ = std::io::stdout().flush();

    let state = Arc::new(Mutex::new(RtscopeDaemonState::new(300_000, window_s)));
    let active_clients = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    for incoming in listener.incoming() {
        let Ok(stream) = incoming else {
            continue;
        };
        if active_clients.load(std::sync::atomic::Ordering::Acquire) >= 64 {
            drop(stream);
            continue;
        }
        active_clients.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        let clients = Arc::clone(&active_clients);
        let shared = Arc::clone(&state);
        thread::spawn(move || {
            struct Guard(Arc<std::sync::atomic::AtomicUsize>);
            impl Drop for Guard {
                fn drop(&mut self) {
                    self.0.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
                }
            }
            let _g = Guard(clients);
            handle_client(stream, shared);
        });
    }
    Ok(json!({"status": "stopped"}))
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct FastIngestRequest {
    id: Value,
    method: String,
    params: FastIngestParams,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct FastIngestParams {
    #[serde(default)]
    schema_version: Option<u32>,
    #[serde(default)]
    channel_version: Option<u64>,
    #[serde(default)]
    seq: Option<u64>,
    #[serde(default)]
    channels: Option<Vec<super::samples::ChannelInput>>,
    row_stride: usize,
    rows_b64: String,
}

fn handle_client(stream: TcpStream, state: Arc<Mutex<RtscopeDaemonState>>) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(10)));
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    loop {
        match read_bounded_line(&mut reader, &mut line, MAX_RPC_LINE_BYTES) {
            Ok(0) => break,
            Ok(_) => {}
            Err(_) => break,
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let resp = if trimmed.contains("\"rowsB64\"")
            && trimmed.contains("\"scope.ingest\"")
            && let Ok(fast) = serde_json::from_str::<FastIngestRequest>(trimmed)
            && fast.method == "scope.ingest"
        {
            if let Ok(mut guard) = state.lock() {
                match guard.ingest_fast(
                    fast.params.schema_version,
                    fast.params.channel_version,
                    fast.params.seq,
                    fast.params.channels,
                    fast.params.row_stride,
                    &fast.params.rows_b64,
                ) {
                    Ok(val) => json!({"jsonrpc": "2.0", "id": fast.id, "result": val}),
                    Err(err) => {
                        json!({"jsonrpc": "2.0", "id": fast.id, "error": {"code": -32000, "message": err}})
                    }
                }
            } else {
                json!({"jsonrpc": "2.0", "id": fast.id, "error": {"code": -32603, "message": "state poisoned"}})
            }
        } else {
            match serde_json::from_str::<Value>(trimmed) {
                Ok(req) => {
                    if req["method"].as_str() == Some("server.shutdown") {
                        let ack =
                            json!({"jsonrpc": "2.0", "id": req["id"], "result": {"ok": true}});
                        let _ = writeln!(writer, "{ack}");
                        let _ = writer.flush();
                        std::process::exit(0);
                    }
                    if let Ok(mut guard) = state.lock() {
                        handle_rpc_request(&mut guard, &req)
                    } else {
                        json!({"jsonrpc": "2.0", "id": req["id"], "error": {"code": -32603, "message": "state poisoned"}})
                    }
                }
                Err(e) => {
                    let err = json!({
                        "jsonrpc": "2.0",
                        "id": Value::Null,
                        "error": {"code": -32700, "message": e.to_string()}
                    });
                    if let Ok(mut bytes) = serde_json::to_vec(&err) {
                        bytes.push(b'\n');
                        let _ = writer.write_all(&bytes);
                    }
                    break;
                }
            }
        };
        if let Ok(mut bytes) = serde_json::to_vec(&resp) {
            bytes.push(b'\n');
            if writer.write_all(&bytes).is_err() {
                break;
            }
        }
    }
}
