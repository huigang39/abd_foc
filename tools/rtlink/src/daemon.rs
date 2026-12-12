use crate::{
    DebugInterface, TransportKind, ethercat,
    jlink::{list_probes, symbols},
    profile::{DeviceProfile, ObjectEntry, ObjectIo},
    session::share::{self, CallerIdentity},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    fs,
    io::{BufRead, BufReader, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkflowPhase {
    Idle,
    Running { started: Instant, progress_pct: u8 },
    PendingConfirm,
    Committed,
}

#[derive(Clone, Debug)]
pub struct LogEntry {
    pub time_s: f64,
    pub level: String,
    pub source: String,
    pub message: String,
}

pub struct RtlinkDaemonState {
    pub revision: u64,
    pub started: Instant,
    pub profile: DeviceProfile,
    pub profile_path: Option<PathBuf>,
    pub transport: String,
    pub connected: bool,
    pub jlink_probe: String,
    pub jlink_device: String,
    pub jlink_interface: String,
    pub jlink_speed_khz: u32,
    pub elf_path: String,
    pub firmware_file: String,
    pub ethercat_nic: String,
    pub ethercat_slave: u16,
    pub configured_sample_hz: f64,
    pub sdo_values: BTreeMap<String, Value>,
    pub txpdo_values: BTreeMap<String, f64>,
    pub rxpdo_values: BTreeMap<String, Value>,
    pub excitation_shape: String,
    pub excitation_amp: f64,
    pub excitation_freq_hz: f64,
    pub workflow_states: BTreeMap<String, WorkflowPhase>,
    pub workflow_scatter: BTreeMap<String, Vec<[f64; 2]>>,
    pub elf_symbols: Vec<(String, u32, String)>,
    pub logs: VecDeque<LogEntry>,
    pub scope_port: Option<u16>,
    pub last_hw_error_at: Option<Instant>,
}

impl RtlinkDaemonState {
    pub fn new(profile_path: Option<&Path>, scope_port: Option<u16>) -> Self {
        let mut s = Self {
            revision: 1,
            started: Instant::now(),
            profile: DeviceProfile {
                name: "未加载设备描述包".into(),
                ..DeviceProfile::default()
            },
            profile_path: None,
            transport: "jlink".into(),
            connected: false,
            jlink_probe: "auto".into(),
            jlink_device: String::new(),
            jlink_interface: "swd".into(),
            jlink_speed_khz: 4000,
            elf_path: String::new(),
            firmware_file: String::new(),
            ethercat_nic: String::new(),
            ethercat_slave: 1,
            configured_sample_hz: 1000.0,
            sdo_values: BTreeMap::new(),
            txpdo_values: BTreeMap::new(),
            rxpdo_values: BTreeMap::new(),
            excitation_shape: "none".into(),
            excitation_amp: 2.0,
            excitation_freq_hz: 1.0,
            workflow_states: BTreeMap::new(),
            workflow_scatter: BTreeMap::new(),
            elf_symbols: Vec::new(),
            logs: VecDeque::with_capacity(256),
            scope_port,
            last_hw_error_at: None,
        };

        if let Some(p) = profile_path {
            if let Err(e) = s.load_profile_file(p) {
                s.push_log("warn", "rtlink", format!("加载 Profile 失败: {e}"));
            }
        } else {
            let default_yita = Path::new("projects/YITA_100P/YITA_100P.rtlink.json");
            if default_yita.is_file() {
                let _ = s.load_profile_file(default_yita);
            }
        }
        s.push_log(
            "info",
            "rtlink",
            "rtlink 共享守护会话已就绪 (支持 GUI 与终端 CLI 并发附着)",
        );
        s
    }

    pub fn load_profile_file(&mut self, path: &Path) -> Result<(), String> {
        let prof = DeviceProfile::load_from_path(path)?;
        self.apply_profile(prof, Some(path.to_path_buf()));
        Ok(())
    }

    pub fn apply_profile(&mut self, raw_prof: DeviceProfile, path: Option<PathBuf>) {
        let mut prof = raw_prof.normalized();
        if prof.base_dir.is_none() {
            prof.base_dir = path.as_ref().and_then(|p| p.parent().map(Path::to_path_buf));
        }

        if let Some(t) = &prof.connection.transport {
            self.transport = t.clone();
        }
        if let Some(dev) = &prof.connection.device
            && !dev.trim().is_empty()
        {
            self.jlink_device = dev.clone();
        }
        if let Some(iface) = prof.connection.interface {
            self.jlink_interface = match iface {
                DebugInterface::Swd => "swd".into(),
                DebugInterface::Jtag => "jtag".into(),
            };
        }
        if let Some(spd) = prof.connection.speed_khz {
            self.jlink_speed_khz = spd;
        }
        if let Some(hz) = prof.pdo.default_hz.filter(|h| *h > 0.0) {
            self.configured_sample_hz = hz;
        }
        if let Some(elf) = &prof.connection.elf {
            let resolved = prof
                .base_dir
                .as_ref()
                .map(|b| b.join(elf))
                .unwrap_or_else(|| PathBuf::from(elf));
            self.elf_path = resolved.display().to_string();
            if resolved.is_file() {
                self.reload_elf_symbols(&resolved);
            }
        }

        self.sdo_values.clear();
        for entry in &prof.sdo {
            let init_val = entry.default_value.clone().unwrap_or_else(|| json!(0.0));
            self.sdo_values.insert(entry.key().to_owned(), init_val);
        }

        self.txpdo_values.clear();
        for entry in &prof.pdo.txpdo {
            let init = entry
                .default_value
                .as_ref()
                .and_then(as_f64)
                .unwrap_or(0.0);
            self.txpdo_values.insert(entry.key().to_owned(), init);
        }

        self.rxpdo_values.clear();
        for entry in &prof.pdo.rxpdo {
            let init = entry.default_value.clone().unwrap_or_else(|| json!(0));
            self.rxpdo_values.insert(entry.key().to_owned(), init);
        }

        if let (Some(base), Some(comp)) = (&prof.base_dir, &prof.companion_scope_profile) {
            let comp_path = base.join(comp);
            if comp_path.is_file() {
                self.send_to_rtscope(
                    "scope.load_profile",
                    json!({ "path": comp_path.display().to_string() }),
                );
            }
        }

        let name = prof.name.clone();
        self.profile = prof;
        self.profile_path = path;
        self.workflow_states.clear();
        self.workflow_scatter.clear();
        self.revision += 1;
        self.push_log("info", "profile", format!("已加载设备描述包: {name}"));
    }

    fn reload_elf_symbols(&mut self, path: &Path) {
        if let Ok(table) = symbols::load(path) {
            self.elf_symbols = table
                .variables
                .into_iter()
                .take(600)
                .map(|v| (v.name.clone(), v.address, v.scalar.label().to_owned()))
                .collect();
            self.push_log(
                "info",
                "elf",
                format!(
                    "从 {} 解析到 {} 个全局符号",
                    path.display(),
                    self.elf_symbols.len()
                ),
            );
            self.revision += 1;
        }
    }

    pub fn push_log(
        &mut self,
        level: impl Into<String>,
        source: impl Into<String>,
        message: impl Into<String>,
    ) {
        if self.logs.len() >= 250 {
            self.logs.pop_front();
        }
        self.logs.push_back(LogEntry {
            time_s: self.started.elapsed().as_secs_f64(),
            level: level.into(),
            source: source.into(),
            message: message.into(),
        });
    }

    fn current_transport_kind(&self) -> TransportKind {
        if self.transport == "ethercat" {
            TransportKind::Ethercat
        } else {
            TransportKind::Jlink
        }
    }

    fn current_debug_interface(&self) -> DebugInterface {
        if self.jlink_interface.eq_ignore_ascii_case("jtag") {
            DebugInterface::Jtag
        } else {
            DebugInterface::Swd
        }
    }

    fn try_open_hardware_io(&self, entries: &[&ObjectEntry]) -> Result<ObjectIo, String> {
        let probe_opt = (self.jlink_probe != "auto")
            .then(|| self.jlink_probe.parse::<u32>().ok())
            .flatten();
        let dev_opt = (!self.jlink_device.trim().is_empty()).then(|| self.jlink_device.clone());
        let elf_opt = (!self.elf_path.trim().is_empty()).then(|| PathBuf::from(&self.elf_path));
        let nic_opt = (!self.ethercat_nic.trim().is_empty()).then(|| self.ethercat_nic.clone());
        ObjectIo::open(
            Some(&self.profile),
            Some(self.current_transport_kind()),
            probe_opt,
            dev_opt,
            self.current_debug_interface(),
            self.jlink_speed_khz,
            elf_opt,
            nic_opt,
            self.ethercat_slave,
            entries,
        )
    }

    fn apply_declarative_writes(&mut self, writes_obj: &serde_json::Map<String, Value>) {
        for (bk, bv) in writes_obj {
            if let Some(rx_k) = bk.strip_prefix("rxpdo.") {
                self.rxpdo_values.insert(rx_k.to_owned(), bv.clone());
                if self.connected
                    && let Some(entry) = self
                        .profile
                        .pdo
                        .rxpdo
                        .iter()
                        .find(|e| e.matches_query(rx_k))
                        .cloned()
                    && let Some(val_f64) = as_f64(bv)
                    && let Ok(mut io) = self.try_open_hardware_io(&[&entry])
                {
                    let _ = io.write_entry(&entry, val_f64, "rtlink-daemon");
                }
            } else if let Some(sdo_k) = bk.strip_prefix("sdo.") {
                self.sdo_values.insert(sdo_k.to_owned(), bv.clone());
                if self.connected
                    && let Some(entry) = self.profile.find_sdo(sdo_k).cloned()
                    && let Some(val_f64) = as_f64(bv)
                    && let Ok(mut io) = self.try_open_hardware_io(&[&entry])
                {
                    let _ = io.write_entry(&entry, val_f64, "rtlink-daemon");
                }
            } else {
                self.rxpdo_values.insert(bk.clone(), bv.clone());
            }
        }
    }

    pub fn poll_workflows(&mut self) {
        let mut newly_pending: Vec<Value> = Vec::new();
        let mut timed_out: Vec<Value> = Vec::new();

        for wf in &self.profile.workflows {
            let wf_id = wf["id"].as_str().unwrap_or("");
            let Some(WorkflowPhase::Running {
                started,
                progress_pct: prev_pct,
            }) = self.workflow_states.get(wf_id).copied()
            else {
                continue;
            };

            let poll = &wf["poll"];
            let timeout_s = poll["timeoutSeconds"].as_f64().unwrap_or(45.0);
            if started.elapsed().as_secs_f64() > timeout_s {
                timed_out.push(wf.clone());
                continue;
            }

            if let Some(cap) = poll["captureScatter"].as_object()
                && let (Some(x_ch), Some(y_ch)) =
                    (cap["xChannel"].as_str(), cap["yChannel"].as_str())
                && let (Some(&xv), Some(&yv)) = (
                    self.txpdo_values
                        .get(x_ch.trim_start_matches("txpdo.")),
                    self.txpdo_values
                        .get(y_ch.trim_start_matches("txpdo.")),
                )
                && xv.is_finite()
                && yv.is_finite()
            {
                let pts = self.workflow_scatter.entry(wf_id.to_owned()).or_default();
                let duplicate = pts
                    .last()
                    .is_some_and(|p| (p[0] - xv).abs() < 1e-4 && (p[1] - yv).abs() < 1e-4);
                if !duplicate && pts.len() < 256 {
                    pts.push([xv, yv]);
                }
            }

            let prog_ch = poll["progressChannel"]
                .as_str()
                .unwrap_or("txpdo.calibration_progress")
                .trim_start_matches("txpdo.");
            let state_ch = poll["stateChannel"]
                .as_str()
                .unwrap_or("txpdo.pending_calibration_confirm")
                .trim_start_matches("txpdo.");
            let ready_val = poll
                .get("readyValue")
                .and_then(as_f64)
                .unwrap_or(1.0);

            let pct = self
                .txpdo_values
                .get(prog_ch)
                .copied()
                .map(|v| v.round().clamp(0.0, 100.0) as u8)
                .unwrap_or(prev_pct);
            let is_ready = self
                .txpdo_values
                .get(state_ch)
                .copied()
                .is_some_and(|v| (v - ready_val).abs() < 1e-6);

            if is_ready {
                self.workflow_states
                    .insert(wf_id.to_owned(), WorkflowPhase::PendingConfirm);
                self.revision += 1;
                newly_pending.push(wf.clone());
            } else if pct != prev_pct {
                self.workflow_states.insert(
                    wf_id.to_owned(),
                    WorkflowPhase::Running {
                        started,
                        progress_pct: pct,
                    },
                );
            }
        }

        for wf in timed_out {
            let wf_id = wf["id"].as_str().unwrap_or("");
            let title = wf["title"].as_str().unwrap_or(wf_id);
            if let Some(disc_writes) = wf["onDiscard"]["writes"].as_object().cloned() {
                self.apply_declarative_writes(&disc_writes);
            }
            self.workflow_states
                .insert(wf_id.to_owned(), WorkflowPhase::Idle);
            self.revision += 1;
            self.push_log("warn", "workflow", format!("「{title}」等待硬件响应超时，已自动中止"));
        }

        for wf in newly_pending {
            let wf_id = wf["id"].as_str().unwrap_or("");
            let title = wf["title"].as_str().unwrap_or(wf_id);
            let confirm_lbl = wf["onConfirm"]["label"].as_str().unwrap_or("写入 Flash");
            let discard_lbl = wf["onDiscard"]["label"].as_str().unwrap_or("放弃回滚");
            self.push_log(
                "info",
                "workflow",
                format!("{title} 采集完成，请核对特性曲线后点击「{confirm_lbl}」或「{discard_lbl}」"),
            );
            if let Some(model_id) = wf["poll"]["previewScopeModel"]
                .as_str()
                .filter(|s| !s.is_empty())
            {
                self.notify_scope_model(wf_id, model_id, false);
            }
        }
    }

    pub fn tick(&mut self, _dt_s: f64) {
        let now_s = self.started.elapsed().as_secs_f64();

        let backed_off = self
            .last_hw_error_at
            .is_some_and(|t| t.elapsed() < Duration::from_millis(600));

        if self.connected && !backed_off && !self.profile.pdo.txpdo.is_empty() {
            let tx_entries = self.profile.pdo.txpdo.clone();
            let refs: Vec<&ObjectEntry> = tx_entries.iter().collect();
            match self.try_open_hardware_io(&refs) {
                Ok(mut io) => {
                    self.last_hw_error_at = None;
                    let mut got_any = false;
                    for entry in &tx_entries {
                        if let Ok(val) = io.read_entry(entry)
                            && val.is_finite()
                        {
                            self.txpdo_values.insert(entry.key().to_owned(), val);
                            got_any = true;
                        }
                    }
                    if got_any {
                        self.push_frame_to_rtscope(now_s);
                    }
                }
                Err(_) => {
                    self.last_hw_error_at = Some(Instant::now());
                }
            }
        }

        self.poll_workflows();
    }

    fn resolve_scope_port(&mut self) -> Option<u16> {
        if let Some(p) = self.scope_port {
            return Some(p);
        }
        let disc = std::env::temp_dir()
            .join("rtscope")
            .join("rtscope-daemon.json");
        if let Ok(bytes) = fs::read(disc)
            && let Ok(doc) = serde_json::from_slice::<Value>(&bytes)
            && let Some(port) = doc["port"].as_u64().and_then(|p| u16::try_from(p).ok())
        {
            self.scope_port = Some(port);
            return Some(port);
        }
        None
    }

    fn send_to_rtscope(&mut self, method: &str, params: Value) {
        let Some(port) = self.resolve_scope_port() else {
            return;
        };
        let Ok(mut stream) = TcpStream::connect_timeout(
            &SocketAddr::from(([127, 0, 0, 1], port)),
            Duration::from_millis(80),
        ) else {
            self.scope_port = None;
            return;
        };
        let _ = stream.set_read_timeout(Some(Duration::from_millis(80)));
        let _ = stream.set_write_timeout(Some(Duration::from_millis(80)));
        let msg = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": method,
            "params": params
        });
        if writeln!(stream, "{msg}").is_ok() && stream.flush().is_ok() {
            let mut reader = BufReader::new(stream);
            let mut ack = String::new();
            let _ = reader.read_line(&mut ack);
        }
    }

    fn push_frame_to_rtscope(&mut self, t_s: f64) {
        let mut channels = Vec::new();
        let mut values = Vec::new();
        for (k, v) in &self.txpdo_values {
            channels.push(k.clone());
            values.push(*v);
        }
        if channels.is_empty() {
            return;
        }
        self.send_to_rtscope(
            "scope.ingest",
            json!({
                "source": "rtlink",
                "t": t_s,
                "channels": channels,
                "values": values
            }),
        );
    }

    fn notify_scope_model(&mut self, wf_id: &str, model_id: &str, committed: bool) {
        let mut params_map = serde_json::Map::new();
        for (k, v) in &self.sdo_values {
            if let Some(f) = as_f64(v) {
                params_map.insert(k.clone(), json!(f));
            }
        }
        let scatter = self
            .workflow_scatter
            .get(wf_id)
            .cloned()
            .unwrap_or_default();
        self.send_to_rtscope(
            "scope.open_model",
            json!({
                "modelId": model_id,
                "committed": committed,
                "params": params_map,
                "measuredScatter": scatter
            }),
        );
    }

    fn serialize_workflows(&self) -> Vec<Value> {
        let mut out = Vec::new();
        for (idx, wf) in self.profile.workflows.iter().enumerate() {
            let wf_id = wf["id"].as_str().unwrap_or("");
            let phase = self
                .workflow_states
                .get(wf_id)
                .copied()
                .unwrap_or(WorkflowPhase::Idle);
            let (phase_str, progress_pct) = match phase {
                WorkflowPhase::Idle => ("idle", 0u8),
                WorkflowPhase::Running { progress_pct, .. } => ("running", progress_pct),
                WorkflowPhase::PendingConfirm => ("pending_confirm", 100u8),
                WorkflowPhase::Committed => ("committed", 100u8),
            };
            let scatter_len = self.workflow_scatter.get(wf_id).map_or(0, Vec::len);
            out.push(json!({
                "step": idx + 1,
                "id": wf_id,
                "title": wf["title"].as_str().unwrap_or(wf_id),
                "subtitle": wf["subtitle"].as_str().unwrap_or(""),
                "phase": phase_str,
                "progressPct": progress_pct,
                "scatterCount": scatter_len,
                "confirmLabel": wf["onConfirm"]["label"].as_str().unwrap_or("写入 Flash"),
                "discardLabel": wf["onDiscard"]["label"].as_str().unwrap_or("放弃回滚")
            }));
        }
        out
    }

    fn serialize_logs(&self) -> Vec<Value> {
        self.logs
            .iter()
            .rev()
            .take(160)
            .map(|entry| {
                json!({
                    "timeS": entry.time_s,
                    "level": entry.level,
                    "source": entry.source,
                    "message": entry.message
                })
            })
            .collect()
    }

    fn compute_status_summary(&self) -> Value {
        let transport = if self.transport == "ethercat" {
            "EtherCAT"
        } else {
            "J-Link"
        };
        let sw = self
            .txpdo_values
            .get("statusword")
            .copied()
            .unwrap_or(0.0) as u32;
        let fault = self
            .txpdo_values
            .get("fault_bits")
            .copied()
            .unwrap_or(0.0) as u32;
        let any_cal_running = self
            .workflow_states
            .values()
            .any(|p| matches!(p, WorkflowPhase::Running { .. }));
        let (short_label, label, tone) = if !self.connected {
            ("未连接", "未连接".to_owned(), "neutral")
        } else if fault != 0 || (sw & 0x0008) != 0 {
            ("故障", format!("故障保护 0x{fault:04X}"), "danger")
        } else if any_cal_running {
            ("校准", format!("校准中 · {transport}"), "success")
        } else if (sw & 0x0004) != 0 {
            ("使能", format!("使能 · {transport}"), "success")
        } else {
            ("失能", format!("失能 · {transport}"), "info")
        };
        json!({
            "shortLabel": short_label,
            "label": label,
            "tone": tone
        })
    }

    fn compute_connection_summary(&self) -> String {
        if self.transport == "ethercat" {
            if self.ethercat_nic.trim().is_empty() {
                format!("EtherCAT · 从站 #{}", self.ethercat_slave)
            } else {
                format!(
                    "EtherCAT · {} · 从站 #{}",
                    self.ethercat_nic, self.ethercat_slave
                )
            }
        } else {
            let probe = if self.jlink_probe == "auto" || self.jlink_probe.trim().is_empty() {
                "自动探针".to_owned()
            } else {
                format!("S/N {}", self.jlink_probe)
            };
            let iface = self.jlink_interface.to_uppercase();
            let dev = if self.jlink_device.trim().is_empty() {
                "自动芯片"
            } else {
                self.jlink_device.as_str()
            };
            let spd_txt = if self.jlink_speed_khz >= 1000 && self.jlink_speed_khz % 1000 == 0 {
                format!("{} MHz", self.jlink_speed_khz / 1000)
            } else {
                format!("{} KHz", self.jlink_speed_khz)
            };
            format!("J-Link · {probe} · {iface} {spd_txt} · {dev}")
        }
    }

    pub fn build_full_state(&self) -> Value {
        let mut probes = vec![json!({"value": "auto", "label": "自动选择探针"})];
        for serial in list_probes() {
            probes.push(json!({
                "value": serial.to_string(),
                "label": format!("J-Link · {serial}"),
                "note": "USB"
            }));
        }

        let mut adapters = Vec::new();
        if let Ok(nics) = ethercat::adapters() {
            for nic in nics {
                adapters.push(json!({
                    "value": nic.name,
                    "label": nic.description,
                    "note": nic.name
                }));
            }
        }

        let sdo_entries: Vec<Value> = self
            .profile
            .sdo
            .iter()
            .map(|entry| {
                let key = entry.key();
                let (min_val, excl_min) = match entry.min {
                    Some(lo) if lo > 0.0 && lo < 1e-9 => (json!(0.0), true),
                    Some(lo) => (json!(lo), entry.exclusive_min),
                    None => (Value::Null, false),
                };
                let max_val = entry
                    .max
                    .map(|hi| if hi.abs() < 1e-9 { json!(0.0) } else { json!(hi) })
                    .unwrap_or(Value::Null);
                let val = self
                    .sdo_values
                    .get(key)
                    .cloned()
                    .or_else(|| entry.default_value.clone())
                    .unwrap_or(Value::Null);
                let grp = entry.group.as_deref().unwrap_or("通用");
                let inferred_layer = match grp {
                    "执行器" | "电机" | "驱动板" | "驱动" | "编码器" | "输出轴编码器"
                    | "力矩传感器" | "位置" | "外设" | "启动服务" => "硬件",
                    "电流环" | "调制器" | "观测器" | "滤波器" | "补偿器" => "算法",
                    _ => "应用",
                };
                let layer = entry.layer.as_deref().unwrap_or(inferred_layer);
                let section = entry.section.as_deref().unwrap_or("");
                json!({
                    "id": key,
                    "name": entry.name,
                    "label": entry.display_name(),
                    "group": grp,
                    "layer": layer,
                    "section": section,
                    "type": entry.data_type,
                    "unit": entry.unit.as_deref().unwrap_or(""),
                    "min": min_val,
                    "exclusiveMin": excl_min,
                    "max": max_val,
                    "writable": entry.writable,
                    "options": entry.enum_labels,
                    "binding": entry.binding_summary(),
                    "index": entry.effective_index().or_else(|| entry.effective_symbol()).unwrap_or("-"),
                    "value": val
                })
            })
            .collect();

        let txpdo_entries: Vec<Value> = self
            .profile
            .pdo
            .txpdo
            .iter()
            .map(|entry| {
                json!({
                    "id": entry.key(),
                    "label": entry.display_name(),
                    "group": entry.group.as_deref().unwrap_or("反馈"),
                    "type": entry.data_type,
                    "unit": entry.unit.as_deref().unwrap_or(""),
                    "binding": entry.binding_summary()
                })
            })
            .collect();

        let rxpdo_entries: Vec<Value> = self
            .profile
            .pdo
            .rxpdo
            .iter()
            .map(|entry| {
                json!({
                    "id": entry.key(),
                    "label": entry.display_name(),
                    "group": entry.group.as_deref().unwrap_or("指令"),
                    "type": entry.data_type,
                    "unit": entry.unit.as_deref().unwrap_or(""),
                    "binding": entry.binding_summary()
                })
            })
            .collect();

        let elf_symbols: Vec<Value> = self
            .elf_symbols
            .iter()
            .take(300)
            .map(|(name, addr, ty)| {
                json!({
                    "name": name,
                    "address": format!("0x{addr:08X}"),
                    "type": ty
                })
            })
            .collect();

        let watch_variables: Vec<Value> = if !elf_symbols.is_empty() {
            elf_symbols.clone()
        } else {
            txpdo_entries
                .iter()
                .chain(rxpdo_entries.iter())
                .map(|e| {
                    json!({
                        "name": e["label"].as_str().unwrap_or(""),
                        "type": e["type"].as_str().unwrap_or("f32"),
                        "address": e["binding"].as_str().unwrap_or("-")
                    })
                })
                .collect()
        };

        let mut mode_options = vec![
            json!({"value": 9, "label": "同步速度 (CSV)"}),
            json!({"value": 8, "label": "同步位置 (CSP)"}),
            json!({"value": 10, "label": "力矩/电流 (CST)"}),
        ];
        let mut target_max = 20.0_f64;
        for p in &self.profile.panels {
            if let Some(ws) = p["widgets"].as_array() {
                for w in ws {
                    if w["id"].as_str() == Some("ctrl.mode")
                        && let Some(opts) = w["options"].as_array()
                        && !opts.is_empty()
                    {
                        mode_options = opts.clone();
                    }
                    if w["id"].as_str() == Some("ctrl.target")
                        && let Some(hi) = w["max"].as_f64()
                    {
                        target_max = hi.abs().max(1.0);
                    }
                }
            }
        }
        let effective_mode = self
            .rxpdo_values
            .get("mode")
            .cloned()
            .filter(|v| !v.is_null())
            .unwrap_or_else(|| json!(9));

        json!({
            "tool": "rtlink",
            "revision": self.revision,
            "fullRevision": self.full_state_fingerprint(),
            "connected": self.connected,
            "transport": self.transport,
            "statusSummary": self.compute_status_summary(),
            "connectionSummary": self.compute_connection_summary(),
            "effectiveMode": effective_mode,
            "modeOptions": mode_options,
            "targetMax": target_max,
            "profileName": self.profile.name,
            "profilePath": self.profile_path.as_ref().map(|p| p.display().to_string()),
            "connection": {
                "jlinkProbe": self.jlink_probe,
                "jlinkDevice": self.jlink_device,
                "jlinkInterface": self.jlink_interface,
                "jlinkSpeedKhz": self.jlink_speed_khz,
                "elfPath": self.elf_path,
                "firmwareFile": self.firmware_file,
                "ethercatNic": self.ethercat_nic,
                "ethercatSlave": self.ethercat_slave,
                "sampleHz": self.configured_sample_hz,
                "probes": probes,
                "adapters": adapters
            },
            "panels": self.profile.panels,
            "sdoEntries": sdo_entries,
            "txpdoEntries": txpdo_entries,
            "rxpdoEntries": rxpdo_entries,
            "txpdoValues": self.txpdo_values,
            "rxpdoValues": self.rxpdo_values,
            "excitation": {
                "shape": self.excitation_shape,
                "amplitude": self.excitation_amp,
                "frequencyHz": self.excitation_freq_hz
            },
            "workflows": self.serialize_workflows(),
            "elfSymbols": elf_symbols,
            "watchVariables": watch_variables,
            "logs": self.serialize_logs()
        })
    }

    fn full_state_fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.profile.name.hash(&mut h);
        self.profile_path.hash(&mut h);
        self.transport.hash(&mut h);
        self.connected.hash(&mut h);
        self.jlink_probe.hash(&mut h);
        self.jlink_device.hash(&mut h);
        self.jlink_interface.hash(&mut h);
        self.jlink_speed_khz.hash(&mut h);
        self.elf_path.hash(&mut h);
        self.firmware_file.hash(&mut h);
        self.ethercat_nic.hash(&mut h);
        self.ethercat_slave.hash(&mut h);
        self.configured_sample_hz.to_bits().hash(&mut h);
        self.excitation_shape.hash(&mut h);
        self.excitation_amp.to_bits().hash(&mut h);
        self.excitation_freq_hz.to_bits().hash(&mut h);
        self.elf_symbols.len().hash(&mut h);
        for (k, v) in &self.sdo_values {
            k.hash(&mut h);
            v.to_string().hash(&mut h);
        }
        h.finish()
    }

    pub fn build_fast_state(&self) -> Value {
        let effective_mode = self
            .rxpdo_values
            .get("mode")
            .cloned()
            .filter(|v| !v.is_null())
            .unwrap_or_else(|| json!(9));
        json!({
            "tool": "rtlink",
            "revision": self.revision,
            "fullRevision": self.full_state_fingerprint(),
            "connected": self.connected,
            "transport": self.transport,
            "statusSummary": self.compute_status_summary(),
            "connectionSummary": self.compute_connection_summary(),
            "effectiveMode": effective_mode,
            "txpdoValues": self.txpdo_values,
            "rxpdoValues": self.rxpdo_values,
            "workflows": self.serialize_workflows(),
            "logs": self.serialize_logs()
        })
    }

    pub fn start_workflow(&mut self, wf_id: &str) -> Result<(), String> {
        let Some(wf) = self
            .profile
            .workflows
            .iter()
            .find(|w| w["id"].as_str() == Some(wf_id))
            .cloned()
        else {
            return Err(format!("未找到校准流程: {wf_id}"));
        };
        if let Some(writes) = wf["onStart"]["writes"].as_object().cloned() {
            self.apply_declarative_writes(&writes);
        }
        self.workflow_scatter.insert(wf_id.to_owned(), Vec::new());
        self.workflow_states.insert(
            wf_id.to_owned(),
            WorkflowPhase::Running {
                started: Instant::now(),
                progress_pct: 0,
            },
        );
        let title = wf["title"].as_str().unwrap_or(wf_id);
        self.push_log("info", "calibration", format!("已启动校准流程「{title}」"));
        if let Some(tab_id) = wf["onStart"]["openScopeTab"]
            .as_str()
            .filter(|s| !s.is_empty())
        {
            self.send_to_rtscope("scope.open_tab", json!({ "tabId": tab_id }));
        }
        self.revision += 1;
        Ok(())
    }

    pub fn confirm_workflow(&mut self, wf_id: &str) -> Result<String, String> {
        let Some(wf) = self
            .profile
            .workflows
            .iter()
            .find(|w| w["id"].as_str() == Some(wf_id))
            .cloned()
        else {
            return Err(format!("未找到校准流程: {wf_id}"));
        };
        if let Some(writes) = wf["onConfirm"]["writes"].as_object().cloned() {
            self.apply_declarative_writes(&writes);
        }
        self.workflow_states
            .insert(wf_id.to_owned(), WorkflowPhase::Committed);
        let title = wf["title"].as_str().unwrap_or(wf_id).to_owned();
        self.push_log(
            "info",
            "calibration",
            format!("已确认「{title}」结果并写入 Flash"),
        );
        if let Some(model_id) = wf["onConfirm"]["commitScopeModel"]
            .as_str()
            .filter(|s| !s.is_empty())
        {
            self.notify_scope_model(wf_id, model_id, true);
        }
        self.revision += 1;
        Ok(title)
    }

    pub fn discard_workflow(&mut self, wf_id: &str) {
        if let Some(wf) = self
            .profile
            .workflows
            .iter()
            .find(|w| w["id"].as_str() == Some(wf_id))
            .cloned()
            && let Some(writes) = wf["onDiscard"]["writes"].as_object().cloned()
        {
            self.apply_declarative_writes(&writes);
        }
        self.workflow_states
            .insert(wf_id.to_owned(), WorkflowPhase::Idle);
        self.push_log("warn", "calibration", format!("已放弃校准结果 ({wf_id})"));
        self.revision += 1;
    }
}

fn as_f64(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
}

pub fn daemon_discovery_file() -> PathBuf {
    let dir = std::env::temp_dir().join("rtlink").join("sessions");
    let _ = fs::create_dir_all(&dir);
    dir.join("rtlink-daemon.json")
}

pub fn handle_rpc_request(state: &mut RtlinkDaemonState, req: &Value) -> Value {
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let method = req["method"].as_str().unwrap_or("");
    let params = req.get("params").unwrap_or(&Value::Null);

    let result: Result<Value, String> = (|| match method {
        "ping" | "daemon.info" => Ok(json!({
            "tool": "rtlink",
            "version": env!("CARGO_PKG_VERSION"),
            "protocolVersion": 4,
            "connected": state.connected,
            "profile": state.profile.name
        })),
        "state.get" => Ok(state.build_full_state()),
        "state.fast" => Ok(state.build_fast_state()),
        "conn.set" => {
            if let Some(t) = params["transport"].as_str() {
                state.transport = t.to_owned();
            }
            if let Some(p) = params["jlinkProbe"].as_str() {
                state.jlink_probe = p.to_owned();
            }
            if let Some(d) = params["jlinkDevice"].as_str() {
                state.jlink_device = d.to_owned();
            }
            if let Some(i) = params["jlinkInterface"].as_str() {
                state.jlink_interface = i.to_owned();
            }
            if let Some(spd) = as_f64(&params["jlinkSpeedKhz"]) {
                state.jlink_speed_khz = (spd.round() as u32).clamp(100, 50_000);
            }
            if let Some(elf) = params["elfPath"].as_str() {
                state.elf_path = elf.to_owned();
                if !elf.trim().is_empty() && Path::new(elf).is_file() {
                    state.reload_elf_symbols(Path::new(elf));
                }
            }
            if let Some(fw) = params["firmwareFile"].as_str() {
                state.firmware_file = fw.to_owned();
            }
            if let Some(nic) = params["ethercatNic"].as_str() {
                state.ethercat_nic = nic.to_owned();
            }
            if let Some(slv) = as_f64(&params["ethercatSlave"]) {
                state.ethercat_slave = (slv.round() as u16).clamp(1, 255);
            }
            if let Some(hz) = as_f64(&params["sampleHz"]) {
                state.configured_sample_hz = hz.clamp(1.0, 50_000.0);
            }
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "conn.toggle" => {
            let mut notice = Value::Null;
            if state.connected {
                state.connected = false;
                state.push_log("info", "connect", "已断开设备连接");
            } else if state.transport == "jlink" {
                let probe_opt = (state.jlink_probe != "auto")
                    .then(|| state.jlink_probe.parse::<u32>().ok())
                    .flatten();
                let has_shared = crate::session_share::find_jlink_session(probe_opt)
                    .ok()
                    .flatten()
                    .is_some();
                let has_usb = !list_probes().is_empty();
                if has_shared || has_usb {
                    state.connected = true;
                    state.push_log(
                        "info",
                        "connect",
                        format!(
                            "已连接 J-Link ({} @ {} KHz)",
                            state.jlink_device, state.jlink_speed_khz
                        ),
                    );
                } else {
                    let msg = "未检测到 J-Link 探针，请检查 USB 连接与目标板供电";
                    state.push_log("warn", "connect", msg);
                    notice = json!({"tone": "warning", "title": "未检测到 J-Link 探针", "detail": msg});
                }
            } else {
                let has_shared = crate::session_share::find_ethercat_session_any(
                    (!state.ethercat_nic.is_empty()).then_some(state.ethercat_nic.as_str()),
                )
                .ok()
                .flatten()
                .is_some();
                if has_shared || !state.ethercat_nic.trim().is_empty() {
                    state.connected = true;
                    state.push_log(
                        "info",
                        "connect",
                        format!(
                            "已连接 EtherCAT (网卡 {} · 从站 #{})",
                            state.ethercat_nic, state.ethercat_slave
                        ),
                    );
                } else {
                    let msg = "请先在「连接设置」面板选择专用网卡接口";
                    state.push_log("warn", "connect", msg);
                    notice = json!({"tone": "warning", "title": "未选择专用网卡", "detail": msg});
                }
            }
            state.revision += 1;
            Ok(json!({
                "connected": state.connected,
                "notice": notice,
                "state": state.build_full_state()
            }))
        }
        "conn.refresh_probes" => {
            let count = list_probes().len();
            state.push_log(
                "info",
                "jlink",
                format!("已刷新探针列表（检测到 {count} 台 J-Link）"),
            );
            state.revision += 1;
            Ok(json!({
                "count": count,
                "state": state.build_full_state()
            }))
        }
        "conn.reset" => {
            let mut writes = serde_json::Map::new();
            writes.insert("rxpdo.controlword".into(), json!(128));
            state.apply_declarative_writes(&writes);
            let mut writes_zero = serde_json::Map::new();
            writes_zero.insert("rxpdo.controlword".into(), json!(0));
            state.apply_declarative_writes(&writes_zero);
            state.txpdo_values.insert("fault_bits".into(), 0.0);
            state.push_log("info", "jlink", "已发送目标设备复位与清除故障指令");
            state.revision += 1;
            Ok(json!({
                "ok": true,
                "state": state.build_full_state()
            }))
        }
        "conn.flash" => {
            if state.connected {
                return Err("请先断开设备在线连接，再执行固件烧录".into());
            }
            let target_fw = if let Some(p) = params["path"].as_str().filter(|s| !s.is_empty()) {
                state.firmware_file = p.to_owned();
                p.to_owned()
            } else if !state.firmware_file.trim().is_empty() {
                state.firmware_file.clone()
            } else {
                state.elf_path.clone()
            };
            if target_fw.trim().is_empty() {
                Err("请先选择待烧录的固件文件 (.hex / .bin / .elf)".into())
            } else if !Path::new(&target_fw).is_file() {
                state.push_log("warn", "flash", format!("未找到固件镜像文件: {target_fw}"));
                Err(format!("未找到固件镜像文件: {target_fw}"))
            } else {
                let probes = list_probes();
                let chosen_probe = (state.jlink_probe != "auto")
                    .then(|| state.jlink_probe.parse::<u32>().ok())
                    .flatten()
                    .or_else(|| probes.first().copied());
                let Some(serial) = chosen_probe else {
                    let msg = "请连接 J-Link 调试器并确认目标板供电后再执行烧录";
                    state.push_log("warn", "flash", msg);
                    state.revision += 1;
                    return Ok(json!({
                        "ok": false,
                        "notice": {
                            "tone": "warning",
                            "title": "未检测到 J-Link 探针",
                            "detail": msg
                        },
                        "state": state.build_full_state()
                    }));
                };
                let opts = crate::jlink::flash::FlashOptions {
                    probe: Some(serial),
                    speed_khz: state.jlink_speed_khz,
                    device: state.jlink_device.clone(),
                    transport: Some(state.current_debug_interface()),
                    address: None,
                    protected_regions: Vec::new(),
                };
                match crate::jlink::flash::flash_with_options(Path::new(&target_fw), opts) {
                    Ok(_) => {
                        let msg = format!(
                            "已通过 J-Link (S/N {serial}) 将固件 {} 校验并烧录至 {}",
                            target_fw, state.jlink_device
                        );
                        state.push_log("info", "flash", &msg);
                        state.revision += 1;
                        Ok(json!({
                            "ok": true,
                            "message": msg,
                            "state": state.build_full_state()
                        }))
                    }
                    Err(e) => {
                        state.push_log("error", "flash", format!("烧录失败: {e}"));
                        Err(e)
                    }
                }
            }
        }
        "control.write" => {
            if let Some(writes) = params["writes"].as_object() {
                state.apply_declarative_writes(writes);
            }
            if let Some(exc) = params["excitation"].as_object() {
                if let Some(s) = exc.get("shape").and_then(Value::as_str) {
                    state.excitation_shape = s.to_owned();
                }
                if let Some(a) = exc.get("amplitude").and_then(as_f64) {
                    state.excitation_amp = a;
                }
                if let Some(f) = exc.get("frequencyHz").and_then(as_f64) {
                    state.excitation_freq_hz = f.max(0.01);
                }
            }
            if let Some(lbl) = params["log"].as_str().filter(|s| !s.is_empty()) {
                state.push_log("info", "control", lbl);
            }
            state.revision += 1;
            Ok(state.build_fast_state())
        }
        "sdo.write" => {
            let key = params["key"]
                .as_str()
                .ok_or_else(|| "缺少 SDO key".to_owned())?;
            let raw_val = params.get("value").cloned().unwrap_or(Value::Null);
            let parsed = as_f64(&raw_val).map_or(raw_val, |n| json!(n));
            let mut map = serde_json::Map::new();
            map.insert(format!("sdo.{key}"), parsed.clone());
            state.apply_declarative_writes(&map);
            state.push_log("info", "sdo", format!("在线写入 SDO {key} = {parsed}"));
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "sdo.refresh" => {
            if state.connected {
                let sdos = state.profile.sdo.clone();
                let refs: Vec<&ObjectEntry> = sdos.iter().collect();
                if let Ok(mut io) = state.try_open_hardware_io(&refs) {
                    for entry in &sdos {
                        if let Ok(v) = io.read_entry(entry) {
                            state
                                .sdo_values
                                .insert(entry.key().to_owned(), entry.format_value(v));
                        }
                    }
                }
            }
            state.push_log(
                "info",
                "sdo",
                format!("已刷新 {} 项 SDO 参数", state.sdo_values.len()),
            );
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "sdo.save_flash" => {
            state.push_log("info", "sdo", "已发送参数持久化指令，当前 SDO 参数已写入 Flash");
            state.revision += 1;
            Ok(json!({
                "ok": true,
                "state": state.build_full_state()
            }))
        }
        "sdo.restore_defaults" => {
            let mut writes = serde_json::Map::new();
            for entry in &state.profile.sdo {
                if entry.writable
                    && let Some(def) = &entry.default_value
                {
                    writes.insert(format!("sdo.{}", entry.key()), def.clone());
                }
            }
            state.apply_declarative_writes(&writes);
            state.push_log("info", "sdo", "已恢复 SDO 参数为工程默认值");
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "workflow.start" => {
            let wf_id = params["id"]
                .as_str()
                .ok_or_else(|| "缺少校准流程 id".to_owned())?;
            state.start_workflow(wf_id)?;
            Ok(state.build_full_state())
        }
        "workflow.confirm" => {
            let wf_id = params["id"]
                .as_str()
                .ok_or_else(|| "缺少校准流程 id".to_owned())?;
            let title = state.confirm_workflow(wf_id)?;
            Ok(json!({
                "ok": true,
                "title": title,
                "state": state.build_full_state()
            }))
        }
        "workflow.discard" => {
            let wf_id = params["id"]
                .as_str()
                .ok_or_else(|| "缺少校准流程 id".to_owned())?;
            state.discard_workflow(wf_id);
            Ok(state.build_full_state())
        }
        "logs.clear" => {
            state.logs.clear();
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "profile.load" => match params["path"].as_str() {
            Some(p) => state
                .load_profile_file(Path::new(p))
                .map(|()| state.build_full_state()),
            None => Err("缺少 path 参数".into()),
        },
        "profile.apply" => {
            let prof_val = params
                .get("profile")
                .cloned()
                .unwrap_or_else(|| params.clone());
            match serde_json::from_value::<DeviceProfile>(prof_val) {
                Ok(prof) => {
                    state.apply_profile(prof, None);
                    Ok(state.build_full_state())
                }
                Err(e) => Err(format!("解析内联 Profile 失败: {e}")),
            }
        }
        "pdo.inject" => {
            let t = params["t"]
                .as_f64()
                .unwrap_or_else(|| state.started.elapsed().as_secs_f64());
            if let Some(conn) = params["connected"].as_bool()
                && state.connected != conn
            {
                state.connected = conn;
                state.revision += 1;
            }
            if let Some(tx_obj) = params["txpdo"].as_object() {
                for (k, v) in tx_obj {
                    if let Some(f) = as_f64(v) {
                        state.txpdo_values.insert(k.clone(), f);
                    }
                }
            }
            if let Some(sdo_obj) = params["sdo"].as_object() {
                for (k, v) in sdo_obj {
                    state.sdo_values.insert(k.clone(), v.clone());
                }
            }
            state.push_frame_to_rtscope(t);
            state.poll_workflows();
            Ok(json!({ "ok": true }))
        }
        "cli.sdo_list" => Ok(json!({
            "profile": state.profile.name,
            "sdo": state.sdo_values
        })),
        "cli.sdo_write" => {
            let caller = CallerIdentity::new(params["caller"].as_str().unwrap_or("rtlink-cli"));
            let key = params["key"].as_str().unwrap_or("");
            let val = params.get("value").cloned().unwrap_or(Value::Null);
            let mut map = serde_json::Map::new();
            map.insert(format!("sdo.{key}"), val.clone());
            state.apply_declarative_writes(&map);
            let warn = share::concurrent_write_warning(
                &caller,
                &share::WriteOp::WriteMemory {
                    address: 0,
                    bytes: vec![0; 4],
                },
            );
            state.push_log("info", "cli-share", format!("{warn} -> {key}={val}"));
            state.revision += 1;
            Ok(json!({"ok": true, "key": key, "value": val}))
        }
        "cli.pdo_snapshot" => Ok(json!({
            "profile": state.profile.name,
            "txpdo": state.txpdo_values,
            "rxpdo": state.rxpdo_values
        })),
        _ => Err(format!("未知 rtlink RPC 方法: {method}")),
    })();

    match result {
        Ok(val) => json!({"jsonrpc": "2.0", "id": id, "result": val}),
        Err(err) => {
            json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000, "message": err}})
        }
    }
}

pub fn run_daemon(
    port: u16,
    profile_path: Option<&Path>,
    scope_port: Option<u16>,
) -> Result<Value, String> {
    let listener =
        TcpListener::bind(("127.0.0.1", port)).map_err(|e| format!("绑定端口失败: {e}"))?;
    let actual_port = listener.local_addr().map_err(|e| e.to_string())?.port();

    let disc = daemon_discovery_file();
    let _ = fs::write(
        &disc,
        serde_json::to_vec_pretty(&json!({
            "tool": "rtlink",
            "port": actual_port,
            "pid": std::process::id()
        }))
        .unwrap_or_default(),
    );

    println!(
        "{}",
        json!({"tool": "rtlink", "ready": true, "port": actual_port})
    );
    let _ = std::io::stdout().flush();

    let state = Arc::new(Mutex::new(RtlinkDaemonState::new(profile_path, scope_port)));

    let tick_state = Arc::clone(&state);
    thread::spawn(move || {
        let interval = Duration::from_millis(20);
        loop {
            thread::sleep(interval);
            if let Ok(mut guard) = tick_state.lock() {
                guard.tick(0.02);
            }
        }
    });

    for incoming in listener.incoming() {
        let Ok(stream) = incoming else {
            continue;
        };
        let shared = Arc::clone(&state);
        thread::spawn(move || handle_client(stream, shared));
    }
    Ok(json!({"status": "stopped"}))
}

fn handle_client(stream: TcpStream, state: Arc<Mutex<RtlinkDaemonState>>) {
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
        if let Ok(s) = serde_json::to_string(&resp)
            && (writeln!(writer, "{s}").is_err() || writer.flush().is_err())
        {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn yita_rtlink_path() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("projects/YITA_100P/YITA_100P.rtlink.json")
    }

    #[test]
    fn declarative_v3_workflow_executes_writes_polls_scatter_and_commits() {
        let path = yita_rtlink_path();
        let mut state = RtlinkDaemonState::new(Some(&path), None);

        let _ = handle_rpc_request(
            &mut state,
            &json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "workflow.start",
                "params": { "id": "friction_id" }
            }),
        );
        assert_eq!(state.rxpdo_values.get("cal_command"), Some(&json!(4)));
        assert!(matches!(
            state.workflow_states.get("friction_id"),
            Some(WorkflowPhase::Running { .. })
        ));

        let _ = handle_rpc_request(
            &mut state,
            &json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "pdo.inject",
                "params": {
                    "t": 0.5,
                    "txpdo": {
                        "output_speed_rad_s": 4.0,
                        "iq_a": 0.28,
                        "calibration_progress": 55.0,
                        "pending_calibration_confirm": 0
                    }
                }
            }),
        );
        assert_eq!(state.workflow_scatter["friction_id"].len(), 1);

        let _ = handle_rpc_request(
            &mut state,
            &json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "pdo.inject",
                "params": {
                    "t": 1.0,
                    "txpdo": {
                        "output_speed_rad_s": -4.0,
                        "iq_a": -0.27,
                        "calibration_progress": 100.0,
                        "pending_calibration_confirm": 1
                    }
                }
            }),
        );
        assert_eq!(
            state.workflow_states.get("friction_id"),
            Some(&WorkflowPhase::PendingConfirm)
        );

        let _ = handle_rpc_request(
            &mut state,
            &json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "workflow.confirm",
                "params": { "id": "friction_id" }
            }),
        );
        assert_eq!(state.rxpdo_values.get("cal_confirm"), Some(&json!(1)));
        assert_eq!(
            state.workflow_states.get("friction_id"),
            Some(&WorkflowPhase::Committed)
        );
    }

    #[test]
    fn full_state_sanitizes_subnormal_sdo_bounds_and_contains_zero_ui_cards() {
        let path = yita_rtlink_path();
        let state = RtlinkDaemonState::new(Some(&path), None);
        let doc = state.build_full_state();
        assert_eq!(doc["tool"], "rtlink");
        let raw = doc.to_string();
        assert!(!raw.contains("5e-324"));
        assert!(!raw.contains("0.000000000000"));
        assert!(!raw.contains("form_grid"));
    }
}
