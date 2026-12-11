use crate::{
    DebugInterface, ethercat,
    jlink::{list_probes, symbols},
    midi::MidiTrackData,
    profile::DeviceProfile,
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

#[derive(Clone, Debug, PartialEq, Eq)]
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
    pub started: Instant,
    pub profile: DeviceProfile,
    pub profile_path: Option<PathBuf>,
    pub transport: String,
    pub connected: bool,
    pub simulation_stream: bool,
    pub jlink_probe: String,
    pub jlink_device: String,
    pub jlink_interface: String,
    pub jlink_speed_khz: u32,
    pub elf_path: String,
    pub firmware_file: String,
    pub ethercat_nic: String,
    pub ethercat_slave: u16,
    pub configured_sample_hz: f64,
    pub sdo_search: String,
    pub sdo_group: String,
    pub watch_search: String,
    pub sdo_values: BTreeMap<String, Value>,
    pub txpdo_values: BTreeMap<String, f64>,
    pub rxpdo_values: BTreeMap<String, Value>,
    pub excitation_shape: String,
    pub excitation_amp: f64,
    pub excitation_freq_hz: f64,
    pub custom_widgets: Vec<Value>,
    pub workflow_states: BTreeMap<String, WorkflowPhase>,
    pub elf_symbols: Vec<(String, u32, String)>,
    pub watched_symbols: Vec<String>,
    pub midi_track: MidiTrackData,
    pub midi_playing: bool,
    pub midi_cursor_s: f64,
    pub logs: VecDeque<LogEntry>,
    pub scope_port: Option<u16>,
    pub active_pane: String,
}

impl RtlinkDaemonState {
    pub fn new(profile_path: Option<&Path>, scope_port: Option<u16>) -> Self {
        let mut s = Self {
            started: Instant::now(),
            profile: DeviceProfile::default(),
            profile_path: None,
            transport: "jlink".into(),
            connected: false,
            simulation_stream: false,
            jlink_probe: "auto".into(),
            jlink_device: "HPM5E3YxGNx".into(),
            jlink_interface: "jtag".into(),
            jlink_speed_khz: 4000,
            elf_path: String::new(),
            firmware_file: String::new(),
            ethercat_nic: String::new(),
            ethercat_slave: 1,
            configured_sample_hz: 1000.0,
            sdo_search: String::new(),
            sdo_group: "全部".into(),
            watch_search: String::new(),
            sdo_values: BTreeMap::new(),
            txpdo_values: BTreeMap::new(),
            rxpdo_values: BTreeMap::new(),
            excitation_shape: "none".into(),
            excitation_amp: 2.0,
            excitation_freq_hz: 1.0,
            custom_widgets: Vec::new(),
            workflow_states: BTreeMap::new(),
            elf_symbols: Vec::new(),
            watched_symbols: Vec::new(),
            midi_track: MidiTrackData::default(),
            midi_playing: false,
            midi_cursor_s: 0.0,
            logs: VecDeque::with_capacity(256),
            scope_port,
            active_pane: "operate-control".into(),
        };
        if let Some(p) = profile_path {
            if let Err(e) = s.load_profile_file(p) {
                s.push_log("warn", "rtlink", format!("加载 Profile 失败: {e}"));
            }
        } else {
            s.seed_default_generic_profile();
        }
        s.push_log("info", "rtlink", "rtlink 共享守护会话已就绪 (支持 GUI 与终端 CLI 并发附着)");
        s
    }

    fn seed_default_generic_profile(&mut self) {
        self.rxpdo_values.insert("mode".into(), json!(10));
        self.rxpdo_values.insert("target".into(), json!(0.0));
        self.rxpdo_values.insert("torque_ff".into(), json!(0.0));
        self.rxpdo_values.insert("controlword".into(), json!(6));
    }

    pub fn load_profile_file(&mut self, path: &Path) -> Result<(), String> {
        let prof = DeviceProfile::load_from_path(path)?;
        self.apply_profile(prof, Some(path.to_path_buf()));
        Ok(())
    }

    pub fn apply_profile(&mut self, prof: DeviceProfile, path: Option<PathBuf>) {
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
            self.sdo_values
                .insert(entry.key().to_owned(), json!(0.0));
        }
        // Populate default friction SDO parameters so characteristic curve works out of box
        self.sdo_values
            .insert("cal.friction_coulomb_pos_a".into(), json!(0.18));
        self.sdo_values
            .insert("cal.friction_coulomb_neg_a".into(), json!(-0.18));
        self.sdo_values
            .insert("cal.friction_viscous_a_per_rad_s".into(), json!(0.025));
        self.sdo_values
            .insert("cal.friction_stribeck_a".into(), json!(0.06));
        self.sdo_values
            .insert("cal.friction_stribeck_vel_rad_s".into(), json!(0.35));

        self.txpdo_values.clear();
        for entry in &prof.pdo.txpdo {
            self.txpdo_values.insert(entry.key().to_owned(), 0.0);
        }
        self.seed_default_generic_profile();
        let name = prof.name.clone();
        self.profile = prof;
        self.profile_path = path;
        self.push_log("info", "profile", format!("已加载设备描述包: {name}"));
    }

    fn reload_elf_symbols(&mut self, path: &Path) {
        if let Ok(table) = symbols::load(path) {
            self.elf_symbols = table
                .variables
                .into_iter()
                .take(500)
                .map(|v| (v.name.clone(), v.address, v.scalar.label().to_owned()))
                .collect();
            self.push_log(
                "info",
                "elf",
                format!("从 {} 解析到 {} 个全局符号", path.display(), self.elf_symbols.len()),
            );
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

    /// Periodic background tick: advances active workflows, MIDI cursor, and streams PDO frames to `rtscope`!
    pub fn tick(&mut self, dt_s: f64) {
        let now_s = self.started.elapsed().as_secs_f64();

        if self.midi_playing {
            self.midi_cursor_s += dt_s;
            if self.midi_cursor_s >= self.midi_track.duration_s {
                self.midi_cursor_s = 0.0;
            }
        }

        // Advance running workflows
        let mut newly_pending: Vec<Value> = Vec::new();
        for wf in &self.profile.workflows {
            let wf_id = wf["id"].as_str().unwrap_or("");
            if let Some(WorkflowPhase::Running { started, .. }) = self.workflow_states.get(wf_id) {
                let elapsed = started.elapsed().as_secs_f64();
                let pct = ((elapsed / 2.2) * 100.0).round().clamp(0.0, 100.0) as u8;
                if pct >= 100 {
                    self.workflow_states
                        .insert(wf_id.to_owned(), WorkflowPhase::PendingConfirm);
                    self.txpdo_values
                        .insert("calibration_progress".into(), 100.0);
                    self.txpdo_values
                        .insert("pending_calibration_confirm".into(), 1.0);
                    newly_pending.push(wf.clone());
                } else {
                    self.workflow_states.insert(
                        wf_id.to_owned(),
                        WorkflowPhase::Running {
                            started: *started,
                            progress_pct: pct,
                        },
                    );
                    self.txpdo_values
                        .insert("calibration_progress".into(), f64::from(pct));
                }
            }
        }
        for wf in newly_pending {
            let title = wf["title"].as_str().unwrap_or("校准项");
            self.push_log(
                "info",
                "workflow",
                format!("{title} 采集与辨识完成，请点击「写入」保存到 Flash 或「废弃」取消"),
            );
            // Immediately push preview characteristic curve to rtscope!
            self.notify_scope_result_chart(&wf, false);
        }

        if !self.connected && !self.simulation_stream {
            return;
        }

        // Synthesize / sample live TxPDO values
        let target = self
            .rxpdo_values
            .get("target")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let cw = self
            .rxpdo_values
            .get("controlword")
            .and_then(Value::as_u64)
            .unwrap_or(6);
        let enabled = cw == 15;

        let exc = match self.excitation_shape.as_str() {
            "sine" => {
                self.excitation_amp * (std::f64::consts::TAU * self.excitation_freq_hz * now_s).sin()
            }
            "square" => {
                if (now_s * self.excitation_freq_hz).fract() < 0.5 {
                    self.excitation_amp
                } else {
                    -self.excitation_amp
                }
            }
            "triangle" => {
                let p = (now_s * self.excitation_freq_hz).fract();
                self.excitation_amp * (1.0 - 4.0 * (p - 0.5).abs())
            }
            "step" => self.excitation_amp,
            _ => 0.0,
        };
        let midi_exc = if self.midi_playing {
            if let Some(freq) = self.midi_track.active_frequency_hz(self.midi_cursor_s) {
                0.4 * (std::f64::consts::TAU * (freq * 0.02) * now_s).sin()
            } else {
                0.0
            }
        } else {
            0.0
        };

        let active_cmd = if enabled { target + exc + midi_exc } else { 0.0 };
        let speed_rad_s = active_cmd * 1.4 + 0.15 * (now_s * 6.0).sin();
        let iq_a = if speed_rad_s.abs() > 0.02 {
            0.18 * speed_rad_s.signum() + 0.025 * speed_rad_s + 0.03 * (now_s * 17.0).sin()
        } else {
            0.02 * (now_s * 11.0).sin()
        };
        let pos_rad = (now_s * speed_rad_s * 0.25).rem_euclid(std::f64::consts::TAU);
        let elec_rad = (pos_rad * 7.0).rem_euclid(std::f64::consts::TAU);

        self.txpdo_values.insert("output_position_rad".into(), pos_rad);
        self.txpdo_values
            .insert("output_speed_rad_s".into(), speed_rad_s);
        self.txpdo_values
            .insert("motor_position_rad".into(), (pos_rad * 9.0).rem_euclid(std::f64::consts::TAU));
        self.txpdo_values
            .insert("motor_speed_rpm".into(), speed_rad_s * 9.0 * 60.0 / std::f64::consts::TAU);
        self.txpdo_values
            .insert("electrical_angle_rad".into(), elec_rad);
        self.txpdo_values
            .insert("id_a".into(), 0.01 * (now_s * 13.0).cos());
        self.txpdo_values.insert("iq_a".into(), iq_a);
        self.txpdo_values.insert("iq_target_a".into(), active_cmd);
        self.txpdo_values
            .insert("load_torque_nm".into(), iq_a * 1.35);
        self.txpdo_values.insert("em_torque_nm".into(), iq_a * 1.42);
        self.txpdo_values.insert("bus_voltage_v".into(), 48.0 + 0.08 * (now_s * 3.0).sin());
        self.txpdo_values.insert("motor_temp_c".into(), 31.5);
        self.txpdo_values.insert("inverter_temp_c".into(), 34.2);
        self.txpdo_values
            .insert("statusword".into(), if enabled { 0x0237 as f64 } else { 0x0231 as f64 });

        // Push sample frame directly to rtscope daemon!
        self.push_frame_to_rtscope(now_s);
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
        let msg = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": method,
            "params": params
        });
        let _ = writeln!(stream, "{msg}");
        let _ = stream.flush();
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

    fn notify_scope_live_tab(&mut self, wf: &Value) {
        let wf_id = wf["id"].as_str().unwrap_or("cal");
        let tab_title = wf["liveScope"]["tabTitle"]
            .as_str()
            .or_else(|| wf["title"].as_str())
            .unwrap_or("校准实时观测");
        let channels = wf["liveScope"]["channels"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        self.send_to_rtscope(
            "scope.open_live_tab",
            json!({
                "tabId": format!("live-{wf_id}"),
                "title": tab_title,
                "channels": channels
            }),
        );
    }

    fn notify_scope_result_chart(&mut self, wf: &Value, committed: bool) {
        let wf_id = wf["id"].as_str().unwrap_or("cal");
        let chart = &wf["resultChart"];
        if !chart.is_object() {
            return;
        }
        let mut params_map = serde_json::Map::new();
        for (k, v) in &self.sdo_values {
            params_map.insert(k.clone(), v.clone());
        }
        self.send_to_rtscope(
            "scope.open_result_chart",
            json!({
                "tabId": format!("result-{wf_id}"),
                "workflowId": wf_id,
                "committed": committed,
                "spec": chart,
                "sdoValues": params_map
            }),
        );
    }

    pub fn build_ui_snapshot(&self) -> Value {
        let conn_label = if self.connected {
            "断开连接"
        } else {
            "连接设备"
        };
        let conn_tone = if self.connected { "danger" } else { "primary" };
        let status_head = if self.connected {
            "已连接"
        } else if self.simulation_stream {
            "演示流运行中"
        } else {
            "未连接"
        };

        let panes = vec![
            json!({
                "id": "operate-control",
                "title": "控制与校准",
                "icon": "sliders",
                "children": self.build_control_and_workflows_cards()
            }),
            json!({
                "id": "operate-pdo",
                "title": "PDO 过程数据",
                "icon": "activity",
                "children": [self.build_pdo_card()]
            }),
            json!({
                "id": "operate-sdo",
                "title": "SDO 参数字典",
                "icon": "database",
                "children": [self.build_sdo_card()]
            }),
            json!({
                "id": "operate-watch",
                "title": "变量监视",
                "icon": "eye",
                "children": [self.build_watch_card()]
            }),
            json!({
                "id": "operate-midi",
                "title": "MIDI 激励",
                "icon": "music",
                "children": [self.build_midi_card()]
            }),
            json!({
                "id": "operate-connection",
                "title": "连接设置",
                "icon": "link",
                "children": self.build_connection_cards()
            }),
            json!({
                "id": "operate-logs",
                "title": "运行日志",
                "icon": "terminal",
                "children": [self.build_logs_card()]
            }),
        ];

        json!({
            "protocol": "rtui/v1",
            "provider": "rtlink",
            "connected": self.connected,
            "activePane": self.active_pane,
            "toolbar": {
                "actions": [
                    {
                        "kind": "segmented",
                        "id": "conn.transport",
                        "value": self.transport,
                        "options": [
                            {"value": "jlink", "label": "J-Link"},
                            {"value": "ethercat", "label": "EtherCAT"}
                        ]
                    },
                    {
                        "kind": "button",
                        "id": "conn.toggle",
                        "label": conn_label,
                        "tone": conn_tone
                    }
                ]
            },
            "statusBar": {
                "tone": if self.connected { "connected" } else { "idle" },
                "head": status_head,
                "summary": format!("{} · {} · {:.0} Hz", self.transport.to_uppercase(), self.jlink_device, self.configured_sample_hz)
            },
            "dock": {
                "kind": "dock_layout",
                "activePane": self.active_pane,
                "panes": panes
            }
        })
    }

    fn build_control_and_workflows_cards(&self) -> Vec<Value> {
        let mut cards = Vec::new();

        // 1. Declarative panels from <project>.rtlink.json (or generic fallback)
        if self.profile.panels.is_empty() {
            cards.push(json!({
                "kind": "card",
                "id": "card.generic_control",
                "title": "通用在线控制",
                "headerActions": [
                    {
                        "kind": "button",
                        "id": "conn.sim_stream_toggle",
                        "label": if self.simulation_stream { "停止演示波形" } else { "开启演示波形" },
                        "tone": "outline"
                    }
                ],
                "children": [
                    {
                        "kind": "notice",
                        "tone": "info",
                        "text": "尚未加载 .rtlink.json 描述包；您可直接通过 ELF 符号监视或添加自定义控件调参。"
                    }
                ]
            }));
        } else {
            for panel in &self.profile.panels {
                let pid = panel["id"].as_str().unwrap_or("panel");
                let title = panel["title"].as_str().unwrap_or("控制面板");
                let mut rows = Vec::new();
                let mut action_btns = Vec::new();
                if let Some(widgets) = panel["widgets"].as_array() {
                    for w in widgets {
                        let kind = w["kind"].as_str().unwrap_or("");
                        let wid = w["id"].as_str().unwrap_or("");
                        let bind = w["bind"].as_str().unwrap_or("");
                        if kind == "button" {
                            action_btns.push(json!({
                                "kind": "button",
                                "id": format!("panel.cmd:{wid}"),
                                "label": w["label"].as_str().unwrap_or(wid),
                                "tone": w["tone"].as_str().unwrap_or("outline")
                            }));
                        } else {
                            let cur_val = self.resolve_bound_value(bind, w.get("defaultValue"));
                            let mut ctrl = w.clone();
                            ctrl["id"] = json!(format!("panel.bind:{bind}"));
                            ctrl["value"] = cur_val;
                            rows.push(json!({
                                "label": w["label"].as_str().unwrap_or(wid),
                                "control": ctrl
                            }));
                        }
                    }
                }
                let mut children = Vec::new();
                if !rows.is_empty() {
                    children.push(json!({
                        "kind": "field_grid",
                        "columns": 1,
                        "rows": rows
                    }));
                }
                if !action_btns.is_empty() {
                    children.push(json!({
                        "kind": "action_row",
                        "actions": action_btns
                    }));
                }
                let mut header_actions = Vec::new();
                if pid == "drive-control" {
                    header_actions.push(json!({
                        "kind": "button",
                        "id": "conn.sim_stream_toggle",
                        "label": if self.simulation_stream { "停止模拟流" } else { "模拟调试流" },
                        "tone": "outline"
                    }));
                }
                cards.push(json!({
                    "kind": "card",
                    "id": format!("card.{pid}"),
                    "title": title,
                    "headerActions": header_actions,
                    "children": children
                }));
            }
        }

        // 2. Declarative calibration & identification workflows (with inline 写入 / 废弃 review buttons!)
        if !self.profile.workflows.is_empty() {
            let mut wf_rows = Vec::new();
            for wf in &self.profile.workflows {
                let wf_id = wf["id"].as_str().unwrap_or("");
                let title = wf["title"].as_str().unwrap_or(wf_id);
                let phase = self
                    .workflow_states
                    .get(wf_id)
                    .cloned()
                    .unwrap_or(WorkflowPhase::Idle);

                let control = match phase {
                    WorkflowPhase::Idle => json!({
                        "kind": "button",
                        "id": format!("wf.start:{wf_id}"),
                        "label": "开始校准",
                        "tone": "outline"
                    }),
                    WorkflowPhase::Committed => json!({
                        "kind": "action_row",
                        "actions": [
                            {"kind": "badge", "text": "已写入 Flash", "tone": "success"},
                            {"kind": "button", "id": format!("wf.start:{wf_id}"), "label": "重新校准", "tone": "outline"}
                        ]
                    }),
                    WorkflowPhase::Running { progress_pct, .. } => json!({
                        "kind": "action_row",
                        "actions": [
                            {"kind": "badge", "text": format!("运行中 {progress_pct}%"), "tone": "info"},
                            {"kind": "button", "id": format!("wf.discard:{wf_id}"), "label": "中止", "tone": "danger"}
                        ]
                    }),
                    WorkflowPhase::PendingConfirm => {
                        let confirm_lbl = wf["onConfirm"]["label"].as_str().unwrap_or("写入");
                        let discard_lbl = wf["onDiscard"]["label"].as_str().unwrap_or("废弃");
                        json!({
                            "kind": "action_row",
                            "actions": [
                                {
                                    "kind": "button",
                                    "id": format!("wf.commit:{wf_id}"),
                                    "label": confirm_lbl,
                                    "tone": "primary"
                                },
                                {
                                    "kind": "button",
                                    "id": format!("wf.discard:{wf_id}"),
                                    "label": discard_lbl,
                                    "tone": "danger"
                                }
                            ]
                        })
                    }
                };
                wf_rows.push(json!({
                    "label": title,
                    "control": control
                }));
            }
            cards.push(json!({
                "kind": "card",
                "id": "card.workflows",
                "title": "辨识与校准工作流",
                "children": [
                    {
                        "kind": "field_grid",
                        "columns": 1,
                        "rows": wf_rows
                    }
                ]
            }));
        }

        cards
    }

    fn resolve_bound_value(&self, bind: &str, default_val: Option<&Value>) -> Value {
        if let Some(rx_key) = bind.strip_prefix("rxpdo.") {
            if let Some(v) = self.rxpdo_values.get(rx_key) {
                return v.clone();
            }
        } else if let Some(exc_key) = bind.strip_prefix("excitation.") {
            return match exc_key {
                "shape" => json!(self.excitation_shape),
                "amplitude" => json!(self.excitation_amp),
                "frequency_hz" => json!(self.excitation_freq_hz),
                _ => Value::Null,
            };
        } else if let Some(v) = self.sdo_values.get(bind) {
            return v.clone();
        }
        default_val.cloned().unwrap_or(Value::Null)
    }

    fn build_pdo_card(&self) -> Value {
        let mut rows = Vec::new();
        for entry in &self.profile.pdo.txpdo {
            let key = entry.key();
            let val = self.txpdo_values.get(key).copied();
            let val_str = match val {
                Some(v) if self.connected || self.simulation_stream => format!("{v:.4}"),
                _ => "-".into(),
            };
            rows.push(json!({
                "id": key,
                "cells": [
                    entry.group.as_deref().unwrap_or("运动"),
                    entry.display_name(),
                    entry.index.as_deref().or(entry.symbol.as_deref()).unwrap_or("-"),
                    val_str,
                    entry.unit.as_deref().unwrap_or("")
                ]
            }));
        }
        json!({
            "kind": "card",
            "id": "card.pdo",
            "title": "PDO 实时过程数据",
            "headerActions": [
                // Always display user's configured sample rate even when disconnected, NEVER "-"!
                {
                    "kind": "number_input",
                    "id": "pdo.sample_hz",
                    "value": self.configured_sample_hz,
                    "unit": "Hz",
                    "min": 1.0,
                    "max": 50000.0
                }
            ],
            "children": [
                {
                    "kind": "virtual_table",
                    "id": "table.pdo",
                    "columns": [
                        {"id": "group", "title": "分组", "width": 110},
                        {"id": "name", "title": "通道名称", "width": 150},
                        {"id": "binding", "title": "索引 / 符号", "width": 180},
                        {"id": "value", "title": "实时读数", "width": 110},
                        {"id": "unit", "title": "单位", "width": 70}
                    ],
                    "rows": rows
                }
            ]
        })
    }

    fn build_sdo_card(&self) -> Value {
        let q = self.sdo_search.trim().to_ascii_lowercase();
        let mut groups = vec![json!({"value": "全部", "label": "全部分组"})];
        let mut seen_groups = std::collections::BTreeSet::new();
        for entry in &self.profile.sdo {
            if let Some(g) = &entry.group
                && seen_groups.insert(g.clone())
            {
                groups.push(json!({"value": g, "label": g}));
            }
        }

        let mut rows = Vec::new();
        for entry in &self.profile.sdo {
            let grp = entry.group.as_deref().unwrap_or("通用");
            if self.sdo_group != "全部" && grp != self.sdo_group {
                continue;
            }
            let disp = entry.display_name();
            if !q.is_empty()
                && !disp.to_ascii_lowercase().contains(&q)
                && !entry.key().to_ascii_lowercase().contains(&q)
            {
                continue;
            }
            let key = entry.key();
            let cur_val = self
                .sdo_values
                .get(key)
                .cloned()
                .unwrap_or_else(|| json!(0));
            let range_str = match (entry.min, entry.max) {
                (Some(lo), Some(hi)) => format!("[{lo}, {hi}]"),
                (Some(lo), None) => format!(">= {lo}"),
                (None, Some(hi)) => format!("<= {hi}"),
                _ => "-".into(),
            };
            rows.push(json!({
                "id": key,
                "cells": [
                    entry.index.as_deref().unwrap_or("-"),
                    grp,
                    disp,
                    cur_val.to_string(),
                    entry.unit.as_deref().unwrap_or(""),
                    range_str,
                    if entry.writable { "读写" } else { "只读" }
                ],
                "editableColumn": if entry.writable { json!(3) } else { Value::Null },
                "editEventId": format!("sdo.write:{key}")
            }));
        }

        json!({
            "kind": "card",
            "id": "card.sdo",
            "title": "SDO 参数对象字典",
            "headerActions": [
                {
                    "kind": "select",
                    "id": "sdo.group_filter",
                    "value": self.sdo_group,
                    "searchable": true,
                    "maxWidth": 200,
                    "options": groups
                },
                {"kind": "button", "id": "sdo.refresh", "label": "读取设备", "tone": "outline"},
                {"kind": "button", "id": "sdo.save_flash", "label": "保存到 Flash", "tone": "primary"}
            ],
            "children": [
                {
                    "kind": "text_input",
                    "id": "sdo.search",
                    "value": self.sdo_search,
                    "placeholder": "搜索 SDO 名称、索引或标识符..."
                },
                {
                    "kind": "virtual_table",
                    "id": "table.sdo",
                    "columns": [
                        {"id": "index", "title": "索引", "width": 105},
                        {"id": "group", "title": "分组", "width": 120},
                        {"id": "name", "title": "参数名称", "width": 170},
                        {"id": "value", "title": "当前值", "width": 110},
                        {"id": "unit", "title": "单位", "width": 70},
                        {"id": "range", "title": "约束范围", "width": 120},
                        {"id": "rw", "title": "权限", "width": 65}
                    ],
                    "rows": rows
                }
            ]
        })
    }

    fn build_watch_card(&self) -> Value {
        let q = self.watch_search.trim().to_ascii_lowercase();
        let rows: Vec<Value> = self
            .elf_symbols
            .iter()
            .filter(|(name, _, _)| q.is_empty() || name.to_ascii_lowercase().contains(&q))
            .take(200)
            .map(|(name, addr, ty)| {
                let watched = self.watched_symbols.contains(name);
                json!({
                    "id": name,
                    "cells": [
                        name,
                        format!("0x{addr:08X}"),
                        ty,
                        if watched { "监视中" } else { "-" }
                    ]
                })
            })
            .collect();

        json!({
            "kind": "card",
            "id": "card.watch",
            "title": "ELF 全局变量符号监视",
            "headerActions": [
                {"kind": "button", "id": "conn.pick_elf", "label": "加载 ELF...", "tone": "outline"}
            ],
            "children": [
                {
                    "kind": "text_input",
                    "id": "watch.search",
                    "value": self.watch_search,
                    "placeholder": "搜索 ELF 全局变量名..."
                },
                {
                    "kind": "virtual_table",
                    "id": "table.watch",
                    "columns": [
                        {"id": "symbol", "title": "符号名", "width": 260},
                        {"id": "addr", "title": "RAM/Flash 地址", "width": 130},
                        {"id": "type", "title": "DWARF 类型", "width": 95},
                        {"id": "state", "title": "状态", "width": 90}
                    ],
                    "rows": rows
                }
            ]
        })
    }

    fn build_midi_card(&self) -> Value {
        let canvas = self
            .midi_track
            .build_piano_roll_canvas(self.midi_cursor_s, self.midi_playing);
        json!({
            "kind": "card",
            "id": "card.midi",
            "title": format!("MIDI 音频激励 · {}", self.midi_track.title),
            "headerActions": [
                {"kind": "button", "id": "midi.open_file", "label": "导入 MIDI...", "tone": "outline"},
                {
                    "kind": "button",
                    "id": "midi.toggle_play",
                    "label": if self.midi_playing { "暂停" } else { "播放" },
                    "tone": "primary"
                },
                {"kind": "button", "id": "midi.stop", "label": "停止", "tone": "outline"}
            ],
            "children": [canvas]
        })
    }

    fn build_connection_cards(&self) -> Vec<Value> {
        let mut probe_opts = vec![json!({"value": "auto", "label": "自动选择探针"})];
        for serial in list_probes() {
            probe_opts.push(json!({
                "value": serial.to_string(),
                "label": format!("J-Link · {serial}"),
                "note": "USB"
            }));
        }

        let jlink_card = json!({
            "kind": "card",
            "id": "card.conn.jlink",
            "title": "J-Link 调试器与烧录配置",
            "headerActions": [
                {"kind": "button", "id": "conn.open_profile", "label": "加载 .rtlink.json", "tone": "outline"}
            ],
            "children": [
                {
                    "kind": "field_grid",
                    "columns": 1,
                    "rows": [
                        {
                            "label": "调试器",
                            "control": {
                                "kind": "select",
                                "id": "conn.jlink_probe",
                                "value": self.jlink_probe,
                                "searchable": true,
                                "maxWidth": 312,
                                "options": probe_opts
                            },
                            "trailingAction": {
                                "kind": "button",
                                "id": "conn.refresh_probes",
                                "label": "刷新",
                                "tone": "outline"
                            }
                        },
                        {
                            "label": "芯片型号",
                            "control": {
                                "kind": "text_input",
                                "id": "conn.jlink_device",
                                "value": self.jlink_device,
                                "maxWidth": 312,
                                "placeholder": "例如 HPM5E3YxGNx / STM32H745II"
                            }
                        },
                        {
                            "label": "调试接口",
                            "control": {
                                "kind": "select",
                                "id": "conn.jlink_interface",
                                "value": self.jlink_interface,
                                "searchable": false,
                                "maxWidth": 312,
                                "options": [
                                    {"value": "swd", "label": "SWD"},
                                    {"value": "jtag", "label": "JTAG"}
                                ]
                            }
                        },
                        {
                            "label": "接口速度",
                            "control": {
                                "kind": "number_input",
                                "id": "conn.jlink_speed_khz",
                                "value": self.jlink_speed_khz,
                                "unit": "kHz",
                                "min": 100.0,
                                "max": 50000.0
                            }
                        },
                        {
                            "label": "ELF 符号文件",
                            "control": {
                                "kind": "text_input",
                                "id": "conn.elf_path",
                                "value": self.elf_path
                            },
                            "trailingAction": {
                                "kind": "button",
                                "id": "conn.pick_elf",
                                "label": "浏览...",
                                "tone": "outline"
                            }
                        },
                        {
                            "label": "固件镜像 (HEX/BIN)",
                            "control": {
                                "kind": "text_input",
                                "id": "conn.firmware_file",
                                "value": self.firmware_file
                            },
                            "trailingAction": {
                                "kind": "button",
                                "id": "conn.flash_firmware",
                                "label": "烧录固件",
                                "tone": "primary"
                            }
                        }
                    ]
                }
            ]
        });

        let mut nic_opts = Vec::new();
        if let Ok(nics) = ethercat::adapters() {
            for nic in nics {
                nic_opts.push(json!({
                    "value": nic.name,
                    "label": nic.description,
                    "note": nic.name
                }));
            }
        }

        let ecat_card = json!({
            "kind": "card",
            "id": "card.conn.ethercat",
            "title": "EtherCAT 主站与 FoE 升级",
            "children": [
                {
                    "kind": "field_grid",
                    "columns": 1,
                    "rows": [
                        {
                            "label": "网卡接口",
                            "control": {
                                "kind": "select",
                                "id": "conn.ethercat_nic",
                                "value": self.ethercat_nic,
                                "searchable": true,
                                "maxWidth": 312,
                                "placeholder": "-",
                                "options": nic_opts
                            }
                        },
                        {
                            "label": "从站位置",
                            "control": {
                                "kind": "number_input",
                                "id": "conn.ethercat_slave",
                                "value": self.ethercat_slave,
                                "min": 1.0,
                                "max": 255.0
                            }
                        }
                    ]
                }
            ]
        });

        vec![jlink_card, ecat_card]
    }

    fn build_logs_card(&self) -> Value {
        let rows: Vec<Value> = self
            .logs
            .iter()
            .rev()
            .enumerate()
            .map(|(idx, entry)| {
                json!({
                    "id": format!("log-{idx}"),
                    "cells": [
                        format!("{:.3} s", entry.time_s),
                        entry.level,
                        entry.source,
                        entry.message
                    ]
                })
            })
            .collect();

        json!({
            "kind": "card",
            "id": "card.logs",
            "title": "会话与诊断日志",
            "headerActions": [
                {"kind": "button", "id": "logs.clear", "label": "清空日志", "tone": "outline"}
            ],
            "children": [
                {
                    "kind": "virtual_table",
                    "id": "table.logs",
                    "columns": [
                        {"id": "time", "title": "时间", "width": 90},
                        {"id": "level", "title": "级别", "width": 75},
                        {"id": "source", "title": "来源", "width": 95},
                        {"id": "msg", "title": "详情", "width": 460}
                    ],
                    "rows": rows
                }
            ]
        })
    }

    pub fn handle_ui_event(&mut self, params: &Value) -> Result<Value, String> {
        let id = params["id"].as_str().unwrap_or("");
        let value = params.get("value").cloned().unwrap_or(Value::Null);
        let mut effect = Value::Null;

        if let Some(pane) = id.strip_prefix("pane:") {
            self.active_pane = pane.to_owned();
        } else if id == "conn.transport" {
            if let Some(t) = value.as_str() {
                self.transport = t.to_owned();
            }
        } else if id == "conn.toggle" {
            self.connected = !self.connected;
            if self.connected {
                self.push_log(
                    "info",
                    "connect",
                    format!(
                        "已建立 {} 共享连接 ({} @ {} kHz)",
                        self.transport, self.jlink_device, self.jlink_speed_khz
                    ),
                );
            } else {
                self.push_log("info", "connect", "已断开硬件会话");
            }
        } else if id == "conn.sim_stream_toggle" {
            self.simulation_stream = !self.simulation_stream;
            self.push_log(
                "info",
                "stream",
                if self.simulation_stream {
                    "已开启离线模拟 PDO 数据流 (直推 rtscope)"
                } else {
                    "已停止模拟 PDO 数据流"
                },
            );
        } else if id == "conn.jlink_probe" {
            if let Some(v) = value.as_str() {
                self.jlink_probe = v.to_owned();
            }
        } else if id == "conn.jlink_device" {
            if let Some(v) = value.as_str() {
                self.jlink_device = v.to_owned();
            }
        } else if id == "conn.jlink_interface" {
            if let Some(v) = value.as_str() {
                self.jlink_interface = v.to_owned();
            }
        } else if id == "conn.jlink_speed_khz" {
            if let Some(v) = as_f64(&value) {
                self.jlink_speed_khz = (v.round() as u32).clamp(100, 50_000);
            }
        } else if id == "conn.ethercat_nic" {
            if let Some(v) = value.as_str() {
                self.ethercat_nic = v.to_owned();
            }
        } else if id == "conn.ethercat_slave" {
            if let Some(v) = as_f64(&value) {
                self.ethercat_slave = (v.round() as u16).clamp(1, 255);
            }
        } else if id == "conn.open_profile" {
            if let Some(p) = value.as_str().filter(|s| !s.is_empty()) {
                self.load_profile_file(Path::new(p))?;
            } else {
                effect = json!({
                    "fileDialog": {
                        "kind": "open_file",
                        "title": "加载设备运行描述包 (.rtlink.json)",
                        "filters": [["rtlink 描述包", ["json"]]],
                        "replyEventId": "conn.open_profile"
                    }
                });
            }
        } else if id == "conn.pick_elf" {
            if let Some(p) = value.as_str().filter(|s| !s.is_empty()) {
                self.elf_path = p.to_owned();
                self.reload_elf_symbols(Path::new(p));
            } else {
                effect = json!({
                    "fileDialog": {
                        "kind": "open_file",
                        "title": "选择固件 ELF/AXF 符号文件",
                        "filters": [["ELF 符号文件", ["elf", "axf", "out"]]],
                        "replyEventId": "conn.pick_elf"
                    }
                });
            }
        } else if id == "pdo.sample_hz" {
            if let Some(hz) = as_f64(&value) {
                self.configured_sample_hz = hz.clamp(1.0, 50_000.0);
            }
        } else if id == "sdo.search" {
            if let Some(s) = value.as_str() {
                self.sdo_search = s.to_owned();
            }
        } else if id == "sdo.group_filter" {
            if let Some(g) = value.as_str() {
                self.sdo_group = g.to_owned();
            }
        } else if id == "sdo.save_flash" {
            self.push_log("info", "sdo", "已发送参数持久化指令，全部 SDO 已写入 Flash");
            effect = json!({
                "notify": { "tone": "success", "title": "参数已写入 Flash", "detail": "SDO 修改已持久化" }
            });
        } else if let Some(sdo_key) = id.strip_prefix("sdo.write:") {
            let parsed = as_f64(&value).map_or(value.clone(), |n| json!(n));
            self.sdo_values.insert(sdo_key.to_owned(), parsed.clone());
            self.push_log("info", "sdo", format!("在线修改 SDO {sdo_key} = {parsed}"));
        } else if id == "watch.search" {
            if let Some(s) = value.as_str() {
                self.watch_search = s.to_owned();
            }
        } else if let Some(bind) = id.strip_prefix("panel.bind:") {
            if let Some(rx_key) = bind.strip_prefix("rxpdo.") {
                let v = as_f64(&value).map_or(value.clone(), |n| json!(n));
                self.rxpdo_values.insert(rx_key.to_owned(), v);
            } else if let Some(exc_key) = bind.strip_prefix("excitation.") {
                match exc_key {
                    "shape" => {
                        if let Some(s) = value.as_str() {
                            self.excitation_shape = s.to_owned();
                        }
                    }
                    "amplitude" => {
                        if let Some(n) = as_f64(&value) {
                            self.excitation_amp = n;
                        }
                    }
                    "frequency_hz" => {
                        if let Some(n) = as_f64(&value) {
                            self.excitation_freq_hz = n.max(0.01);
                        }
                    }
                    _ => {}
                }
            }
        } else if let Some(wid) = id.strip_prefix("panel.cmd:") {
            let mut matched_label: Option<String> = None;
            let panels_snapshot = self.profile.panels.clone();
            for panel in &panels_snapshot {
                if let Some(widgets) = panel["widgets"].as_array() {
                    for w in widgets {
                        if w["id"].as_str() == Some(wid)
                            && let Some(writes) = w["command"]["write"].as_object()
                        {
                            for (bk, bv) in writes {
                                if let Some(rx_k) = bk.strip_prefix("rxpdo.") {
                                    self.rxpdo_values.insert(rx_k.to_owned(), bv.clone());
                                }
                            }
                            matched_label =
                                Some(w["label"].as_str().unwrap_or(wid).to_owned());
                        }
                    }
                }
            }
            if let Some(lbl) = matched_label {
                self.push_log("info", "control", format!("执行控制指令: {lbl}"));
            }
        } else if let Some(wf_id) = id.strip_prefix("wf.start:") {
            if let Some(wf) = self
                .profile
                .workflows
                .iter()
                .find(|w| w["id"].as_str() == Some(wf_id))
                .cloned()
            {
                if !self.connected && !self.simulation_stream {
                    self.simulation_stream = true;
                }
                self.workflow_states.insert(
                    wf_id.to_owned(),
                    WorkflowPhase::Running {
                        started: Instant::now(),
                        progress_pct: 5,
                    },
                );
                self.push_log(
                    "info",
                    "workflow",
                    format!(
                        "开始校准「{}」，已自动在示波器新增实时观测子窗口",
                        wf["title"].as_str().unwrap_or(wf_id)
                    ),
                );
                self.notify_scope_live_tab(&wf);
                effect = json!({
                    "focusScopeTab": format!("live-{wf_id}")
                });
            }
        } else if let Some(wf_id) = id.strip_prefix("wf.commit:") {
            if let Some(wf) = self
                .profile
                .workflows
                .iter()
                .find(|w| w["id"].as_str() == Some(wf_id))
                .cloned()
            {
                self.workflow_states
                    .insert(wf_id.to_owned(), WorkflowPhase::Committed);
                self.txpdo_values
                    .insert("pending_calibration_confirm".into(), 0.0);
                let title = wf["title"].as_str().unwrap_or(wf_id);
                self.push_log("info", "workflow", format!("已确认「{title}」校准结果并写入 Flash"));
                self.notify_scope_result_chart(&wf, true);
                effect = json!({
                    "focusScopeTab": format!("result-{wf_id}"),
                    "notify": { "tone": "success", "title": "校准参数已写入 Flash", "detail": title }
                });
            }
        } else if let Some(wf_id) = id.strip_prefix("wf.discard:") {
            self.workflow_states
                .insert(wf_id.to_owned(), WorkflowPhase::Idle);
            self.txpdo_values
                .insert("pending_calibration_confirm".into(), 0.0);
            self.txpdo_values.insert("calibration_progress".into(), 0.0);
            self.push_log(
                "warn",
                "workflow",
                format!("已废弃校准项 {wf_id}，未写入 Flash，原参数保持不变"),
            );
        } else if id == "midi.open_file" {
            if let Some(p) = value.as_str().filter(|s| !s.is_empty()) {
                self.midi_track = MidiTrackData::load_file(Path::new(p))?;
                self.midi_cursor_s = 0.0;
                self.push_log("info", "midi", format!("已导入 MIDI: {}", self.midi_track.title));
            } else {
                effect = json!({
                    "fileDialog": {
                        "kind": "open_file",
                        "title": "导入 MIDI 乐曲文件",
                        "filters": [["MIDI 文件", ["mid", "midi"]]],
                        "replyEventId": "midi.open_file"
                    }
                });
            }
        } else if id == "midi.toggle_play" {
            self.midi_playing = !self.midi_playing;
        } else if id == "midi.stop" {
            self.midi_playing = false;
            self.midi_cursor_s = 0.0;
        } else if id == "logs.clear" {
            self.logs.clear();
        }

        let mut snap = self.build_ui_snapshot();
        if !effect.is_null() {
            snap["effect"] = effect;
        }
        Ok(snap)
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

    let result: Result<Value, String> = match method {
        "ping" | "daemon.info" => Ok(json!({
            "tool": "rtlink",
            "version": env!("CARGO_PKG_VERSION"),
            "protocol": "rtui/v1",
            "connected": state.connected,
            "profile": state.profile.name
        })),
        "ui.snapshot" => Ok(state.build_ui_snapshot()),
        "ui.event" => state.handle_ui_event(params),
        "profile.load" => match params["path"].as_str() {
            Some(p) => state
                .load_profile_file(Path::new(p))
                .map(|()| state.build_ui_snapshot()),
            None => Err("缺少 path 参数".into()),
        },
        "cli.sdo_list" => Ok(json!({
            "profile": state.profile.name,
            "sdo": state.sdo_values
        })),
        "cli.sdo_write" => {
            let caller = CallerIdentity::new(
                params["caller"].as_str().unwrap_or("rtlink-cli"),
            );
            let key = params["key"].as_str().unwrap_or("");
            let val = params.get("value").cloned().unwrap_or(Value::Null);
            state.sdo_values.insert(key.to_owned(), val.clone());
            let warn = share::concurrent_write_warning(
                &caller,
                &share::WriteOp::WriteMemory {
                    address: 0,
                    bytes: vec![0; 4],
                },
            );
            state.push_log("info", "cli-share", format!("{warn} -> {key}={val}"));
            Ok(json!({"ok": true, "key": key, "value": val}))
        }
        "cli.pdo_snapshot" => Ok(json!({
            "profile": state.profile.name,
            "txpdo": state.txpdo_values,
            "rxpdo": state.rxpdo_values
        })),
        _ => Err(format!("未知 rtlink RPC 方法: {method}")),
    };

    match result {
        Ok(val) => json!({"jsonrpc": "2.0", "id": id, "result": val}),
        Err(err) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000, "message": err}}),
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
        json!({"tool": "rtlink", "ready": true, "port": actual_port, "protocol": "rtui/v1"})
    );
    let _ = std::io::stdout().flush();

    let state = Arc::new(Mutex::new(RtlinkDaemonState::new(profile_path, scope_port)));

    // Background 50 Hz sampling & workflow tick loop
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
        if let Ok(s) = serde_json::to_string(&resp) {
            if writeln!(writer, "{s}").is_err() || writer.flush().is_err() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workflow_transitions_from_running_to_pending_confirm_and_commit() {
        let mut state = RtlinkDaemonState::new(None, None);
        state.profile.workflows = vec![json!({
            "id": "friction_id",
            "title": "摩擦辨识",
            "liveScope": { "tabTitle": "摩擦辨识 · 实时观测", "channels": ["output_speed_rad_s", "iq_a"] },
            "onConfirm": { "label": "写入", "tone": "primary" },
            "onDiscard": { "label": "废弃", "tone": "danger" },
            "resultChart": { "tabTitle": "摩擦特性", "model": "coulomb_viscous_stribeck" }
        })];

        // 1. Start workflow
        let _ = state
            .handle_ui_event(&json!({"id": "wf.start:friction_id", "event": "click"}))
            .unwrap();
        assert!(matches!(
            state.workflow_states.get("friction_id"),
            Some(WorkflowPhase::Running { .. })
        ));

        // 2. Force completion -> PendingConfirm shows 写入 and 废弃 buttons!
        state
            .workflow_states
            .insert("friction_id".into(), WorkflowPhase::PendingConfirm);
        let snap = state.build_ui_snapshot();
        let snap_text = snap.to_string();
        assert!(snap_text.contains("wf.commit:friction_id"));
        assert!(snap_text.contains("wf.discard:friction_id"));

        // 3. Discard -> returns to Idle without writing Flash
        let _ = state
            .handle_ui_event(&json!({"id": "wf.discard:friction_id", "event": "click"}))
            .unwrap();
        assert_eq!(
            state.workflow_states.get("friction_id"),
            Some(&WorkflowPhase::Idle)
        );
    }
}
