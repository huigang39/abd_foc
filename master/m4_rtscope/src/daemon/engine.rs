use super::*;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};

const POISONED_STATE_MSG: &str = "状态锁已损坏";

pub fn daemon_shm_file() -> PathBuf {
    let dir = std::env::temp_dir().join("rtscope");
    let _ = fs::create_dir_all(&dir);
    dir.join("rtscope-daemon.shm")
}

#[derive(Debug, Clone)]
pub struct ScopeSampleDelta {
    pub seq: u64,
    pub clear_seq: u64,
    pub ui_revision: u64,
    pub channel_version: u64,
    pub row_stride: usize,
    pub truncated: bool,
    pub reset: bool,
    pub has_more: bool,
    pub flat_rows: Vec<f64>,
    pub meta: Option<Value>,
}

fn build_diagnostics(state: &RtscopeDaemonState) -> Value {
    let mut channel_stats = serde_json::Map::new();
    let total = state.samples.len();
    for (idx, name) in state.channels.iter().enumerate() {
        let stats = state.samples.column_stats(idx, 0..total);
        if stats.count > 0 {
            channel_stats.insert(
                name.clone(),
                json!({
                    "count": stats.count,
                    "min": stats.min,
                    "max": stats.max,
                    "mean": stats.mean().unwrap_or(0.0),
                    "rms": stats.rms().unwrap_or(0.0),
                    "last": stats.latest,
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

fn build_meta_doc(state: &RtscopeDaemonState) -> Value {
    let mut ch_defs = Vec::with_capacity(state.channels.len());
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
    let preset_tabs = state
        .profile
        .as_ref()
        .map(|profile| json!(profile.preset_tabs))
        .unwrap_or_else(|| json!([]));
    json!({
        "channels": state.channels,
        "channelDefs": ch_defs,
        "presetTabs": preset_tabs,
        "axisGroups": axis_groups,
        "defaultVisible": state.visible_channels,
        "defaultWindowS": state.window_s,
        "defaultScaleMode": state.scale_mode,
    })
}

fn read_samples_json(state: &RtscopeDaemonState, params: &Value) -> Value {
    let since = params["sinceSeq"].as_u64().unwrap_or(0);
    let max_rows = params["maxRows"].as_u64().unwrap_or(8192).min(65_536) as usize;
    let binary_format = params["format"].as_str() == Some("b64");
    let restarted = since > state.sample_seq;
    let since = if restarted { 0 } else { since };
    let known_revision = params["knownRevision"].as_u64();
    let include_meta = params["includeMeta"].as_bool().unwrap_or(true)
        && (restarted || known_revision != Some(state.ui_revision));
    let available = state.samples.len();
    let oldest_seq = state.sample_seq.saturating_sub(available as u64);
    let truncated = !restarted && since < oldest_seq;
    let unread_from_seq = since.max(oldest_seq);
    let unread_total = (state.sample_seq.saturating_sub(unread_from_seq)) as usize;
    let start_idx = available.saturating_sub(unread_total);
    let take_n = unread_total.min(max_rows.max(1));
    let end_idx = start_idx + take_n;
    let returned_seq = unread_from_seq + take_n as u64;
    let has_more = end_idx < available;
    let mut delta = if binary_format {
        let stride = 1 + state.channels.len();
        let mut flat = Vec::with_capacity(take_n * stride);
        state
            .samples
            .extend_row_major(start_idx..end_idx, state.channels.len(), &mut flat);
        json!({
            "seq": returned_seq,
            "clearSeq": state.clear_seq,
            "uiRevision": state.ui_revision,
            "channelVersion": state.channel_version,
            "truncated": truncated,
            "hasMore": has_more,
            "rowStride": stride,
            "rowsB64": rt_shared::f64_b64::encode_f64s(&flat)
        })
    } else {
        let rows: Vec<Vec<f64>> = (start_idx..end_idx)
            .map(|i| state.samples.row_vec(i, state.channels.len()))
            .collect();
        json!({
            "seq": returned_seq,
            "clearSeq": state.clear_seq,
            "uiRevision": state.ui_revision,
            "channelVersion": state.channel_version,
            "truncated": truncated,
            "hasMore": has_more,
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
        let meta = build_meta_doc(state);
        if let Some(obj) = meta.as_object() {
            for (k, v) in obj {
                delta[k] = v.clone();
            }
        }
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

impl RtscopeDaemonState {
    pub fn execute(&mut self, action: &str, params: &Value) -> Result<Value, String> {
        let out = match action {
            "ping" | "daemon.info" => Ok(json!({
                "tool": "rtscope",
                "version": env!("CARGO_PKG_VERSION"),
                "protocolVersion": rt_shared::contracts::RTSCOPE_PROTOCOL_VERSION,
                "profileName": self.profile.as_ref().map(|p| p.name.as_str()),
                "samples": self.samples.len(),
                "channels": self.channels,
                "channelVersion": self.channel_version,
                "shmSamplesPath": self.shm_writer.as_ref().map(|w| w.path().display().to_string())
            })),
            "scope.configure" => configure_scope(self, params),
            "scope.read" => match params["view"].as_str() {
                Some("diagnostics") => Ok(build_diagnostics(self)),
                Some("samples") => Ok(read_samples_json(self, params)),
                Some("summary") => Ok(self.frame(true)),
                _ => Ok(self.frame(params["summaryOnly"] == true)),
            },
            "scope.ingest" => self.ingest_json(params),
            _ => Err(format!("不支持的 rtscope 操作: {action}")),
        };
        if let Some(w) = &self.shm_writer {
            w.set_ui_revision(self.ui_revision);
        }
        out
    }

    pub fn read_samples_delta(
        &self,
        since_seq: u64,
        seen_clear_seq: Option<u64>,
        known_revision: Option<u64>,
        max_rows: usize,
    ) -> ScopeSampleDelta {
        let clear_changed = seen_clear_seq.is_some_and(|prev| prev != self.clear_seq);
        let reset = clear_changed || since_seq > self.sample_seq;
        let effective_since = if reset { 0 } else { since_seq };
        let include_meta = reset || known_revision != Some(self.ui_revision);
        let available = self.samples.len();
        let oldest_seq = self.sample_seq.saturating_sub(available as u64);
        let truncated = !reset && effective_since < oldest_seq;
        let unread_from_seq = effective_since.max(oldest_seq);
        let unread_total = (self.sample_seq.saturating_sub(unread_from_seq)) as usize;
        let start_idx = available.saturating_sub(unread_total);
        let take_n = unread_total.min(max_rows.max(1));
        let end_idx = start_idx + take_n;
        let returned_seq = unread_from_seq + take_n as u64;
        let has_more = end_idx < available;
        let stride = 1 + self.channels.len();
        let mut flat_rows = Vec::with_capacity(take_n * stride);
        if take_n > 0 && !self.channels.is_empty() {
            self.samples
                .extend_row_major(start_idx..end_idx, self.channels.len(), &mut flat_rows);
        }
        ScopeSampleDelta {
            seq: returned_seq,
            clear_seq: self.clear_seq,
            ui_revision: self.ui_revision,
            channel_version: self.channel_version,
            row_stride: stride,
            truncated,
            reset,
            has_more,
            flat_rows,
            meta: include_meta.then(|| build_meta_doc(self)),
        }
    }
}

#[derive(Clone)]
pub struct ScopeEngine {
    inner: Arc<Mutex<RtscopeDaemonState>>,
}

impl ScopeEngine {
    pub fn new(max_points: usize, window_s: f64) -> Self {
        let mut state = RtscopeDaemonState::new(max_points, window_s);
        let shm_path = std::env::temp_dir()
            .join("rtscope")
            .join(format!("rtscope-samples-{}.shm", std::process::id()));
        state.shm_writer = rt_shared::shm::ShmSampleRingWriter::create(
            shm_path,
            rt_shared::shm::DEFAULT_SHM_RING_ROWS,
            rt_shared::shm::DEFAULT_SHM_MAX_STRIDE,
        )
        .ok();
        Self {
            inner: Arc::new(Mutex::new(state)),
        }
    }

    pub fn new_with_shm_path(
        max_points: usize,
        window_s: f64,
        samples_shm_path: Option<PathBuf>,
    ) -> Self {
        let mut state = RtscopeDaemonState::new(max_points, window_s);
        if let Some(p) = samples_shm_path {
            state.shm_writer = rt_shared::shm::ShmSampleRingWriter::create(
                p,
                rt_shared::shm::DEFAULT_SHM_RING_ROWS,
                rt_shared::shm::DEFAULT_SHM_MAX_STRIDE,
            )
            .ok();
        }
        Self {
            inner: Arc::new(Mutex::new(state)),
        }
    }

    pub fn samples_shm_path(&self) -> Option<PathBuf> {
        self.inner
            .lock()
            .ok()
            .and_then(|g| g.shm_writer.as_ref().map(|w| w.path().to_path_buf()))
    }

    pub fn execute(&self, action: &str, params: &Value) -> Result<Value, String> {
        if action == "scope.configure" && params["action"].as_str() == Some("export_csv") {
            let path_opt = params
                .get("value")
                .and_then(Value::as_str)
                .or_else(|| params["path"].as_str())
                .map(str::to_owned);
            let quiet = params["quiet"] == true;
            let (samples_snap, channels_snap) = {
                let guard = self.inner.lock().map_err(|_| POISONED_STATE_MSG)?;
                (guard.samples.clone(), guard.channels.clone())
            };
            let exported = super::export::write_csv_snapshot(
                &samples_snap,
                &channels_snap,
                path_opt.as_deref(),
            )?;
            let exported_str = exported.display().to_string();
            let mut guard = self.inner.lock().map_err(|_| POISONED_STATE_MSG)?;
            guard.last_export_path = Some(exported_str.clone());
            return Ok(if quiet {
                json!({"ok": true})
            } else {
                json!({
                    "exportedPath": exported_str,
                    "frame": guard.build_scope_frame()
                })
            });
        }
        let mut guard = self.inner.lock().map_err(|_| POISONED_STATE_MSG)?;
        guard.execute(action, params)
    }

    pub fn read_samples_delta(
        &self,
        since_seq: u64,
        seen_clear_seq: Option<u64>,
        known_revision: Option<u64>,
        max_rows: usize,
    ) -> Result<ScopeSampleDelta, String> {
        let guard = self.inner.lock().map_err(|_| POISONED_STATE_MSG)?;
        Ok(guard.read_samples_delta(since_seq, seen_clear_seq, known_revision, max_rows))
    }

    pub fn shutdown(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.shm_writer = None;
        }
    }
}

impl rt_shared::shm::SampleSink for ScopeEngine {
    fn ingest_rows(
        &self,
        channel_version: u64,
        seq: u64,
        channels: Option<&[rt_shared::contracts::SampleChannelMeta]>,
        row_stride: usize,
        flat_rows: &[f64],
    ) -> Result<(), String> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| POISONED_STATE_MSG.to_owned())?;
        guard
            .ingest_raw_rows(channel_version, seq, channels, row_stride, flat_rows)
            .map(|_| ())
    }

    fn dispatch_action(&self, action: &str, params: Value) {
        let _ = self.execute(action, &params);
    }
}

pub fn run_shm_daemon(
    shm_path: PathBuf,
    window_s: f64,
    announce_stdout: bool,
) -> Result<Value, String> {
    if let Some(parent) = shm_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        let _ = fs::create_dir_all(parent);
    }
    let stem = shm_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("rtscope");
    let samples_path =
        shm_path.with_file_name(format!("{stem}-samples-{}.shm", std::process::id()));
    let engine = ScopeEngine::new_with_shm_path(1_073_741_824, window_s, Some(samples_path));
    let server = rt_shared::shm::ShmCommandServer::create(&shm_path)?;
    if announce_stdout {
        println!(
            "{}",
            json!({
                "tool": "rtscope",
                "ready": true,
                "shmPath": shm_path.display().to_string(),
                "shmSamplesPath": engine.samples_shm_path().map(|p| p.display().to_string())
            })
        );
        let _ = std::io::stdout().flush();
    }
    let stop = AtomicBool::new(false);
    server.serve_actions_with_samples(&stop, &engine, |action, params, _| {
        if action == "server.shutdown" || action == "daemon.shutdown" {
            stop.store(true, Ordering::Release);
            return Ok(json!({"ok": true}));
        }
        engine.execute(action, params)
    });
    engine.shutdown();
    Ok(json!({"status": "stopped"}))
}
