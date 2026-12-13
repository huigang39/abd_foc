use super::*;
pub fn daemon_discovery_file() -> PathBuf {
    let dir = std::env::temp_dir().join("rtscope");
    let _ = fs::create_dir_all(&dir);
    dir.join("rtscope-daemon.json")
}

pub fn handle_rpc_request(state: &mut RtscopeDaemonState, req: &Value) -> Value {
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let method = req["method"].as_str().unwrap_or("");
    let params = req.get("params").unwrap_or(&Value::Null);

    let result: Result<Value, String> = match method {
        "ping" | "daemon.info" => Ok(json!({
            "tool": "rtscope",
            "version": env!("CARGO_PKG_VERSION"),
            "protocolVersion": 5,
            "profileName": state.profile.as_ref().map(|p| p.name.as_str()),
            "samples": state.samples.len(),
            "channels": state.channels
        })),
        "scope.frame" | "scope.state" => Ok(state.frame(params["summaryOnly"] == true)),
        "scope.clear" => state.apply_scope_action(&json!({"action":"clear"})),
        "scope.action" => state.apply_scope_action(params),
        "scope.load_profile" => match params["path"].as_str() {
            Some(p) => state
                .load_profile_from_path(Path::new(p))
                .map(|()| state.build_scope_frame()),
            None => Err("缺少 path 参数".into()),
        },
        "scope.apply_profile" => state
            .apply_profile_value(&params["profile"])
            .map(|()| state.build_scope_frame()),
        "scope.ingest" => {
            let t = params["t"].as_f64().unwrap_or(0.0);
            let chs: Vec<String> = params["channels"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            let vals: Vec<f64> = params["values"]
                .as_array()
                .map(|a| a.iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect())
                .unwrap_or_default();
            state.ingest(t, &chs, &vals);
            Ok(json!({"ok": true}))
        }
        "scope.ingest_batch" => {
            let chs: Vec<String> = params["channels"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            if let Some(rows) = params["rows"].as_array() {
                let mut vals_buf = Vec::with_capacity(chs.len());
                let mut columns = None;
                for r in rows {
                    if state.paused || chs.is_empty() {
                        break;
                    }
                    if let Some(arr) = r.as_array()
                        && let Some(t) = arr.first().and_then(Value::as_f64)
                    {
                        vals_buf.clear();
                        for v in arr.iter().skip(1) {
                            vals_buf.push(v.as_f64().unwrap_or(f64::NAN));
                        }
                        let cols = columns.get_or_insert_with(|| state.prepare_channels(&chs));
                        state.ingest_row(t, cols, &vals_buf);
                    }
                }
            }
            Ok(json!({"ok": true, "seq": state.sample_seq}))
        }
        "scope.poll_samples" => {
            let since = params["sinceSeq"].as_u64().unwrap_or(0);
            let max_rows = params["maxRows"].as_u64().unwrap_or(8192) as usize;
            let restarted = since > state.sample_seq;
            let since = if restarted { 0 } else { since };
            let known_revision = params["knownRevision"].as_u64();
            let include_meta = params["includeMeta"].as_bool().unwrap_or(true)
                && (restarted || known_revision != Some(state.ui_revision));
            let available = state.samples.len();
            let delta = (state.sample_seq.saturating_sub(since)) as usize;
            let take_n = delta.min(available).min(max_rows);
            let start_idx = available.saturating_sub(take_n);
            let rows: Vec<&Vec<f64>> = state.samples.range(start_idx..).collect();
            let mut delta = json!({
                "seq": state.sample_seq,
                "clearSeq": state.clear_seq,
                "uiRevision": state.ui_revision,
                "rows": rows
            });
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
                        "hidden": state.is_hidden_channel(ch_name, idx)
                    }));
                }
                let axis_groups = state
                    .profile
                    .as_ref()
                    .map(|p| json!(p.axis_groups))
                    .unwrap_or_else(|| json!({}));
                delta["channelDefs"] = Value::Array(ch_defs);
                delta["axisGroups"] = axis_groups;
                delta["defaultVisible"] = json!(state.visible_channels);
                delta["defaultWindowS"] = state.window_s.into();
                delta["defaultScaleMode"] = json!(state.scale_mode);
            }
            Ok(delta)
        }
        "scope.open_tab" | "scope.open_live_tab" => {
            let tab_id = params["tabId"].as_str().unwrap_or("live-cal").to_owned();
            let title_opt = params["title"].as_str().map(str::to_owned);
            let chs_opt: Option<Vec<String>> = params["channels"].as_array().map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            });
            state.open_tab(tab_id, title_opt, chs_opt);
            Ok(state.build_scope_frame())
        }
        "scope.open_model" => {
            let model_id = params["modelId"].as_str().unwrap_or("");
            let tab_id = params["tabId"].as_str();
            let committed = params["committed"].as_bool().unwrap_or(false);
            let mut pvals = BTreeMap::new();
            if let Some(obj) = params["params"]
                .as_object()
                .or_else(|| params["sdoValues"].as_object())
            {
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
            state
                .open_model(model_id, tab_id, committed, &pvals, &scatter)
                .map(|()| state.build_scope_frame())
        }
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

    let state = Arc::new(Mutex::new(RtscopeDaemonState::new(50_000, window_s)));
    for incoming in listener.incoming() {
        let Ok(stream) = incoming else {
            continue;
        };
        let shared = Arc::clone(&state);
        thread::spawn(move || handle_client(stream, shared));
    }
    Ok(json!({"status": "stopped"}))
}

fn handle_client(stream: TcpStream, state: Arc<Mutex<RtscopeDaemonState>>) {
    let _ = stream.set_nodelay(true);
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let reader = BufReader::new(stream);
    for line in reader.lines() {
        let Ok(line) = line else {
            break;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let resp = match serde_json::from_str::<Value>(trimmed) {
            Ok(req) => {
                if req["method"].as_str() == Some("server.shutdown") {
                    let ack = json!({"jsonrpc": "2.0", "id": req["id"], "result": {"ok": true}});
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
            Err(e) => json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": {"code": -32700, "message": e.to_string()}
            }),
        };
        if let Ok(mut bytes) = serde_json::to_vec(&resp) {
            bytes.push(b'\n');
            if writer.write_all(&bytes).is_err() {
                break;
            }
        }
    }
}
