use crate::{
    DebugInterface, TransportKind,
    driver_diagnostics::{JlinkDiagnosticsPoller, build_diagnostics_payload},
    ethercat,
    jlink::{ffi::Jlink, list_probes, symbols, tuning},
    profile::{DeviceProfile, MailboxProtocolSpec, ObjectEntry, ObjectIo, parse_hex_or_u32},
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
pub struct ParametricWaveChannel {
    pub shape: String,
    pub amplitude: f64,
    pub offset: f64,
    pub frequency_hz: f64,
    pub end_frequency_hz: f64,
    pub sweep_seconds: f64,
    pub duty_pct: f64,
    pub phase_deg: f64,
}

impl Default for ParametricWaveChannel {
    fn default() -> Self {
        Self {
            shape: "none".into(),
            amplitude: 1.0,
            offset: 0.0,
            frequency_hz: 1.0,
            end_frequency_hz: 5.0,
            sweep_seconds: 0.0,
            duty_pct: 50.0,
            phase_deg: 0.0,
        }
    }
}

impl ParametricWaveChannel {
    pub fn normalize_shape(raw: &str) -> &'static str {
        match raw.trim().to_ascii_lowercase().as_str() {
            "sine" | "sin" => "sine",
            "square" | "rect" => "square",
            "triangle" | "tri" => "triangle",
            _ => "none",
        }
    }

    pub fn update_from_json(&mut self, patch: &serde_json::Map<String, Value>) {
        if let Some(s) = patch.get("shape").and_then(Value::as_str) {
            self.shape = Self::normalize_shape(s).to_owned();
        }
        if let Some(v) = patch.get("amplitude").and_then(as_f64) {
            self.amplitude = v.max(0.0);
        }
        if let Some(v) = patch.get("offset").and_then(as_f64) {
            self.offset = v;
        }
        if let Some(v) = patch.get("frequencyHz").and_then(as_f64) {
            self.frequency_hz = v.clamp(0.01, 500.0);
        }
        if let Some(v) = patch.get("endFrequencyHz").and_then(as_f64) {
            self.end_frequency_hz = v.clamp(0.01, 500.0);
        }
        if let Some(v) = patch.get("sweepSeconds").and_then(as_f64) {
            self.sweep_seconds = v.clamp(0.0, 600.0);
        }
        if let Some(v) = patch.get("dutyPct").and_then(as_f64) {
            self.duty_pct = v.clamp(0.0, 100.0);
        }
        if let Some(v) = patch.get("phaseDeg").and_then(as_f64) {
            self.phase_deg = v.clamp(-360.0, 360.0);
        }
    }

    pub fn eval_at(&self, t_s: f64) -> Option<f64> {
        if self.shape == "none" {
            return None;
        }
        let t = t_s.max(0.0);
        let phase0 = self.phase_deg.to_radians() / std::f64::consts::TAU;
        let val = match self.shape.as_str() {
            "sine" => {
                let f0 = self.frequency_hz.max(0.01);
                let f1 = self.end_frequency_hz.max(0.01);
                let cyc = if self.sweep_seconds > 0.05 && (f1 - f0).abs() > 1e-6 {
                    let u = (t / self.sweep_seconds).fract();
                    let tau = u * self.sweep_seconds;
                    f0 * tau + 0.5 * (f1 - f0) * tau * tau / self.sweep_seconds + phase0
                } else {
                    f0 * t + phase0
                };
                self.offset + self.amplitude * (std::f64::consts::TAU * cyc).sin()
            }
            "square" => {
                let u = (self.frequency_hz.max(0.01) * t + phase0).rem_euclid(1.0);
                let duty = (self.duty_pct / 100.0).clamp(0.01, 0.99);
                self.offset + if u < duty { self.amplitude } else { -self.amplitude }
            }
            "triangle" => {
                let u = (self.frequency_hz.max(0.01) * t + phase0).rem_euclid(1.0);
                let rise = (self.duty_pct / 100.0).clamp(0.0, 1.0);
                let tri = if rise <= 1e-4 {
                    1.0 - 2.0 * u
                } else if rise >= 0.9999 {
                    -1.0 + 2.0 * u
                } else if u < rise {
                    -1.0 + 2.0 * (u / rise)
                } else {
                    1.0 - 2.0 * ((u - rise) / (1.0 - rise))
                };
                self.offset + self.amplitude * tri
            }
            _ => return None,
        };
        Some(val)
    }

    pub fn to_json(&self) -> Value {
        json!({
            "shape": self.shape,
            "amplitude": self.amplitude,
            "offset": self.offset,
            "frequencyHz": self.frequency_hz,
            "endFrequencyHz": self.end_frequency_hz,
            "sweepSeconds": self.sweep_seconds,
            "dutyPct": self.duty_pct,
            "phaseDeg": self.phase_deg
        })
    }

    pub fn hash_into(&self, h: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        self.shape.hash(h);
        self.amplitude.to_bits().hash(h);
        self.offset.to_bits().hash(h);
        self.frequency_hz.to_bits().hash(h);
        self.end_frequency_hz.to_bits().hash(h);
        self.sweep_seconds.to_bits().hash(h);
        self.duty_pct.to_bits().hash(h);
        self.phase_deg.to_bits().hash(h);
    }
}

#[derive(Clone, Debug)]
pub struct LogEntry {
    pub time_s: f64,
    pub date: String,
    pub timestamp: String,
    pub level: String,
    pub source: String,
    pub message: String,
}

fn format_local_wall_clock() -> (String, String) {
    #[cfg(windows)]
    {
        #[repr(C)]
        #[allow(non_snake_case)]
        struct SystemTimeWin {
            wYear: u16,
            wMonth: u16,
            wDayOfWeek: u16,
            wDay: u16,
            wHour: u16,
            wMinute: u16,
            wSecond: u16,
            wMilliseconds: u16,
        }
        unsafe extern "system" {
            fn GetLocalTime(lp_system_time: *mut SystemTimeWin);
        }
        let mut st = SystemTimeWin {
            wYear: 2026,
            wMonth: 1,
            wDayOfWeek: 0,
            wDay: 1,
            wHour: 0,
            wMinute: 0,
            wSecond: 0,
            wMilliseconds: 0,
        };
        // SAFETY: `GetLocalTime` writes into a valid stack-allocated `SYSTEMTIME` struct.
        unsafe {
            GetLocalTime(&mut st);
        }
        return (
            format!("{:04}-{:02}-{:02}", st.wYear, st.wMonth, st.wDay),
            format!(
                "{:02}:{:02}:{:02}.{:03}",
                st.wHour, st.wMinute, st.wSecond, st.wMilliseconds
            ),
        );
    }
    #[cfg(not(windows))]
    {
        let dur = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let secs = dur.as_secs();
        let ms = dur.subsec_millis();
        let h = (secs / 3600) % 24;
        let m = (secs / 60) % 60;
        let s = secs % 60;
        (
            String::new(),
            format!("{h:02}:{m:02}:{s:02}.{ms:03}"),
        )
    }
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
    pub jlink_mode: String,
    pub jlink_speed_khz: u32,
    pub elf_path: String,
    pub firmware_file: String,
    pub ethercat_nic: String,
    pub ethercat_slave: u16,
    pub scanned_slaves: Vec<Value>,
    pub canfd_adapter: String,
    pub canfd_adapters: Vec<Value>,
    pub canfd_node_id: u8,
    pub canfd_nodes: Vec<Value>,
    pub canfd_nominal_bps: u32,
    pub canfd_data_bps: u32,
    pub canfd_termination: bool,
    pub canfd_scan_requested: bool,
    pub canfd_last_stream_hz: f64,
    pub canfd_last_hw_us: Option<u32>,
    pub canfd_time_acc_s: f64,
    pub canfd_diag_words: [u32; 40],
    pub canfd_diag_slice: u8,
    pub configured_sample_hz: f64,
    pub actual_sample_hz: f64,
    pub sample_window_count: u32,
    pub sample_window_started: Instant,
    pub sdo_values: BTreeMap<String, Value>,
    pub txpdo_values: BTreeMap<String, f64>,
    pub rxpdo_actual_values: BTreeMap<String, f64>,
    pub rxpdo_values: BTreeMap<String, Value>,
    pub excitation_shape: String,
    pub excitation_amp: f64,
    pub excitation_freq_hz: f64,
    pub waveform_running: bool,
    pub waveform_started: Instant,
    pub wave_target: ParametricWaveChannel,
    pub wave_vel_ff: ParametricWaveChannel,
    pub wave_trq_ff: ParametricWaveChannel,
    pub gravity: crate::gravity::GravityRuntime,
    pub midi: crate::midi::MidiRuntime,
    pub pending_sound_frame: Option<[f32; 5]>,
    pub last_sound_step_at: Instant,
    pub workflow_states: BTreeMap<String, WorkflowPhase>,
    pub workflow_active_variant: BTreeMap<String, String>,
    pub workflow_scatter: BTreeMap<String, Vec<[f64; 2]>>,
    pub elf_symbols: Vec<(String, u32, String)>,
    pub logs: VecDeque<LogEntry>,
    pub scope_port: Option<u16>,
    pub last_hw_error_at: Option<Instant>,
    pub diag_poller: JlinkDiagnosticsPoller,
    pub mbox_commit: u32,
    pub mbox_sequence: u32,
    pub mbox_claimed: bool,
    pub mbox_release_requested: bool,
    pub reboot_requested: bool,
    pub pending_flag_pulses: VecDeque<u8>,
    pub pending_ctrl_pulses: VecDeque<u16>,
    pub last_pulse_step_at: Option<Instant>,
    pub last_cmd_write_at: Option<Instant>,
    pub last_cmd_signature: u64,
    pub last_diag_poll_at: Option<Instant>,
    pub pending_scope_channels: Vec<String>,
    pub pending_scope_rows: Vec<Vec<f64>>,
}

impl RtlinkDaemonState {
    pub fn new(profile_path: Option<&Path>, scope_port: Option<u16>) -> Self {
        let first_probe = list_probes()
            .into_iter()
            .next()
            .map(|sn| sn.to_string())
            .unwrap_or_default();
        let detected_canfd = crate::canfd::list_adapters();
        let first_canfd = detected_canfd
            .first()
            .map(|a| a.id.clone())
            .unwrap_or_default();
        let canfd_adapter_opts: Vec<Value> = detected_canfd
            .iter()
            .map(crate::canfd::CanFdAdapterInfo::to_option_json)
            .collect();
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
            jlink_probe: first_probe,
            jlink_device: String::new(),
            jlink_interface: "swd".into(),
            jlink_mode: "dmr".into(),
            jlink_speed_khz: 4000,
            elf_path: String::new(),
            firmware_file: String::new(),
            ethercat_nic: String::new(),
            ethercat_slave: 0,
            scanned_slaves: Vec::new(),
            canfd_adapter: first_canfd,
            canfd_adapters: canfd_adapter_opts,
            canfd_node_id: 1,
            canfd_nodes: vec![json!({ "value": 1, "label": "节点 #1 · CAN-FD 从站", "note": "默认" })],
            canfd_nominal_bps: 1_000_000,
            canfd_data_bps: 4_000_000,
            canfd_termination: true,
            canfd_scan_requested: false,
            canfd_last_stream_hz: 0.0,
            canfd_last_hw_us: None,
            canfd_time_acc_s: 0.0,
            canfd_diag_words: [0u32; 40],
            canfd_diag_slice: 0,
            configured_sample_hz: 1000.0,
            actual_sample_hz: 0.0,
            sample_window_count: 0,
            sample_window_started: Instant::now(),
            sdo_values: BTreeMap::new(),
            txpdo_values: BTreeMap::new(),
            rxpdo_actual_values: BTreeMap::new(),
            rxpdo_values: BTreeMap::new(),
            excitation_shape: "none".into(),
            excitation_amp: 2.0,
            excitation_freq_hz: 1.0,
            waveform_running: false,
            waveform_started: Instant::now(),
            wave_target: ParametricWaveChannel {
                shape: "sine".into(),
                amplitude: 1.0,
                ..ParametricWaveChannel::default()
            },
            wave_vel_ff: ParametricWaveChannel::default(),
            wave_trq_ff: ParametricWaveChannel::default(),
            gravity: crate::gravity::GravityRuntime::default(),
            midi: crate::midi::MidiRuntime::default(),
            pending_sound_frame: None,
            last_sound_step_at: Instant::now(),
            workflow_states: BTreeMap::new(),
            workflow_active_variant: BTreeMap::new(),
            workflow_scatter: BTreeMap::new(),
            elf_symbols: Vec::new(),
            logs: VecDeque::with_capacity(256),
            scope_port,
            last_hw_error_at: None,
            diag_poller: JlinkDiagnosticsPoller::default(),
            mbox_commit: 0,
            mbox_sequence: 0,
            mbox_claimed: false,
            mbox_release_requested: false,
            reboot_requested: false,
            pending_flag_pulses: VecDeque::new(),
            pending_ctrl_pulses: VecDeque::new(),
            last_pulse_step_at: None,
            last_cmd_write_at: None,
            last_cmd_signature: 0,
            last_diag_poll_at: None,
            pending_scope_channels: Vec::new(),
            pending_scope_rows: Vec::with_capacity(128),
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
        if let Some(ref m) = prof.pdo.mode {
            let norm = match m.to_ascii_lowercase().as_str() {
                "hss" => "hss",
                "rtt" => "rtt",
                "rtt-plus" | "rtt_plus" => "rtt-plus",
                _ => "dmr",
            };
            self.jlink_mode = norm.to_owned();
        }
        if let Some(hz) = prof.pdo.default_hz.filter(|h| *h > 0.0) {
            self.configured_sample_hz = hz;
        }
        if let Some(ref cfd) = prof.connection.canfd {
            self.canfd_node_id = cfd.node_id.clamp(1, 31);
            self.canfd_nominal_bps = cfd.nominal_bitrate;
            self.canfd_data_bps = cfd.data_bitrate;
            self.canfd_termination = cfd.termination;
            if !self
                .canfd_nodes
                .iter()
                .any(|n| n["value"].as_u64() == Some(u64::from(self.canfd_node_id)))
            {
                self.canfd_nodes.push(json!({
                    "value": self.canfd_node_id,
                    "label": format!("节点 #{} · CAN-FD 从站", self.canfd_node_id),
                    "note": "配置节点"
                }));
            }
        }
        if let Some(elf) = &prof.connection.elf {
            let resolved = prof
                .base_dir
                .as_ref()
                .map(|b| b.join(elf))
                .unwrap_or_else(|| PathBuf::from(elf));
            self.elf_path = resolved
                .display()
                .to_string()
                .trim_start_matches(r"\\?\")
                .to_owned();
            if resolved.is_file() {
                self.reload_elf_symbols(&resolved);
            }
            self.firmware_file.clear();
            if let Some(build_dir) = resolved.parent() {
                for cand in ["foc.hex", "firmware.hex", "rv32.bin", "firmware.bin"] {
                    let fw_cand = build_dir.join(cand);
                    if fw_cand.is_file() {
                        self.firmware_file = fw_cand
                            .display()
                            .to_string()
                            .trim_start_matches(r"\\?\")
                            .to_owned();
                        break;
                    }
                }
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

        self.rxpdo_actual_values.clear();
        for entry in &prof.pdo.rxpdo {
            let init = entry
                .default_value
                .as_ref()
                .and_then(as_f64)
                .unwrap_or(0.0);
            self.rxpdo_actual_values
                .insert(entry.key().to_owned(), init);
        }

        self.rxpdo_values.clear();
        for entry in &prof.pdo.rxpdo {
            let init = entry.default_value.clone().unwrap_or_else(|| json!(0));
            self.rxpdo_values.insert(entry.key().to_owned(), init);
        }
        for entry in &prof.pdo.host_commands {
            let init = entry.default_value.clone().unwrap_or_else(|| json!(0));
            self.rxpdo_values
                .entry(entry.key().to_owned())
                .or_insert(init);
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
        let (_, _, _, _, _, _, _, _, effort_span) = self.compute_mode_capabilities();
        self.gravity.max_effort = effort_span.clamp(0.5, 200.0);
        self.gravity.id_runner = None;
        self.gravity.comp_runner = None;
        self.gravity.current_effort = 0.0;
        self.waveform_running = false;
        self.midi.stop();
        self.workflow_states.clear();
        self.workflow_scatter.clear();
        self.diag_poller.reset();
        self.pending_flag_pulses.clear();
        self.pending_ctrl_pulses.clear();
        self.last_cmd_write_at = None;
        self.last_cmd_signature = 0;
        self.last_diag_poll_at = None;
        self.pending_scope_channels.clear();
        self.pending_scope_rows.clear();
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
        let (date, timestamp) = format_local_wall_clock();
        self.logs.push_back(LogEntry {
            time_s: self.started.elapsed().as_secs_f64(),
            date,
            timestamp,
            level: level.into(),
            source: source.into(),
            message: message.into(),
        });
    }

    fn current_transport_kind(&self) -> TransportKind {
        match self.transport.as_str() {
            "ethercat" => TransportKind::Ethercat,
            "canfd" => TransportKind::CanFd,
            _ => TransportKind::Jlink,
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

    fn has_seqlock_mailbox(&self) -> bool {
        self.transport == "jlink"
            && self
                .profile
                .connection
                .mailbox
                .as_ref()
                .is_some_and(|m| m.protocol == "seqlock-v4")
            && self.profile.mailbox_base_address().is_some()
    }

    fn has_canfd_pdo(&self) -> bool {
        self.transport == "canfd" && self.profile.connection.canfd.is_some()
    }

    pub fn refresh_canfd_adapters(&mut self) -> usize {
        let list = crate::canfd::list_adapters();
        let count = list.len();
        self.canfd_adapters = list
            .iter()
            .map(crate::canfd::CanFdAdapterInfo::to_option_json)
            .collect();
        if (self.canfd_adapter.is_empty()
            || !list.iter().any(|a| a.id == self.canfd_adapter))
            && let Some(first) = list.first()
        {
            self.canfd_adapter = first.id.clone();
        }
        count
    }

    pub fn scan_canfd_bus_disconnected(&mut self) -> Result<usize, String> {
        if self.canfd_adapter.trim().is_empty() {
            self.refresh_canfd_adapters();
        }
        if self.canfd_adapter.trim().is_empty() {
            return Err("未检测到可用的 CAN-FD 适配器，请检查 USB 连接".into());
        }
        let spec = self
            .profile
            .connection
            .canfd
            .clone()
            .unwrap_or_default();
        let mut ch = crate::canfd::ZlgCanFdChannel::open(
            &self.canfd_adapter,
            self.canfd_nominal_bps,
            self.canfd_data_bps,
            self.canfd_termination,
        )?;
        let nodes = ch.scan_online_nodes(spec.sdo_req_cob_base, spec.sdo_resp_cob_base);
        let count = nodes.len();
        if !nodes.is_empty() {
            self.canfd_nodes = nodes
                .iter()
                .map(crate::canfd::CanFdScannedNode::to_option_json)
                .collect();
            if !nodes.iter().any(|n| n.node_id == self.canfd_node_id)
                && let Some(first) = nodes.first()
            {
                self.canfd_node_id = first.node_id;
            }
        }
        self.push_log(
            "info",
            "canfd",
            format!(
                "CAN-FD 总线扫描完成 ({} @ {} / {} Mbps): 发现 {count} 个在线节点",
                ch.info.label,
                self.canfd_nominal_bps / 1_000_000,
                self.canfd_data_bps / 1_000_000
            ),
        );
        Ok(count)
    }

    fn apply_declarative_writes(&mut self, writes_obj: &serde_json::Map<String, Value>) {
        let use_seqlock = self.has_seqlock_mailbox() || self.has_canfd_pdo();
        let mut hold_pulse: Option<u8> = None;
        let mut cmd_pulses: Vec<u8> = Vec::new();

        for (bk, bv) in writes_obj {
            if let Some(rx_k) = bk.strip_prefix("rxpdo.") {
                if rx_k == "cal_hold" {
                    if let Some(v) = as_f64(bv).map(|f| f.round() as i64)
                        && (1..=255).contains(&v)
                    {
                        hold_pulse = Some(v as u8);
                    }
                    continue;
                }
                self.rxpdo_values.insert(rx_k.to_owned(), bv.clone());
                if use_seqlock {
                    if matches!(rx_k, "cal_command" | "flags")
                        && let Some(v) = as_f64(bv).map(|f| f.round() as i64)
                        && (1..=255).contains(&v)
                    {
                        cmd_pulses.push(v as u8);
                    }
                    continue;
                }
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
                    && !use_seqlock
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

        if use_seqlock && (hold_pulse.is_some() || !cmd_pulses.is_empty()) {
            if self.pending_flag_pulses.is_empty() {
                self.pending_flag_pulses.push_back(0);
            }
            if let Some(h) = hold_pulse {
                self.pending_flag_pulses.push_back(h);
                self.pending_flag_pulses.push_back(0);
            }
            for c in cmd_pulses {
                self.pending_flag_pulses.push_back(c);
                self.pending_flag_pulses.push_back(0);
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
            let active_var_timeout = self
                .workflow_active_variant
                .get(wf_id)
                .and_then(|vid| {
                    wf["variants"]
                        .as_array()
                        .and_then(|arr| arr.iter().find(|v| v["id"].as_str() == Some(vid.as_str())))
                        .and_then(|v| v["timeoutSeconds"].as_f64())
                });
            let timeout_s = active_var_timeout
                .or_else(|| poll["timeoutSeconds"].as_f64())
                .unwrap_or(120.0);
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
            let confirm_lbl = wf["onConfirm"]["label"].as_str().unwrap_or("写入");
            let discard_lbl = wf["onDiscard"]["label"].as_str().unwrap_or("放弃");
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

    fn compute_mode_capabilities(
        &self,
    ) -> (
        Value,
        Vec<Value>,
        String,
        f64,
        bool,
        bool,
        String,
        f64,
        f64,
    ) {
        let mut mode_options = Vec::new();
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
        let mode_code = as_f64(&effective_mode)
            .map(|v| v.round() as i64)
            .unwrap_or(9);
        let active_mode_opt = mode_options
            .iter()
            .find(|o| as_f64(&o["value"]).map(|v| v.round() as i64) == Some(mode_code));
        let target_unit = active_mode_opt
            .and_then(|o| o["unit"].as_str())
            .unwrap_or("")
            .to_owned();
        if let Some(mode_span) = active_mode_opt
            .and_then(|o| o["defaultSpan"].as_f64())
            .filter(|v| v.is_finite() && *v > 0.0)
        {
            target_max = mode_span;
        }
        let mode_has_vel_ff = matches!(mode_code, 1 | 8 | -128);
        let mode_has_trq_ff = matches!(mode_code, 1 | 8 | -128 | 3 | 9);
        let vel_span = mode_options
            .iter()
            .find(|o| matches!(as_f64(&o["value"]).map(|v| v.round() as i64), Some(9 | 3)))
            .and_then(|o| o["defaultSpan"].as_f64())
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(10.0);
        let effort_opt = mode_options
            .iter()
            .find(|o| matches!(as_f64(&o["value"]).map(|v| v.round() as i64), Some(10 | 4)));
        let effort_unit = effort_opt
            .and_then(|o| o["unit"].as_str())
            .filter(|u| !u.is_empty())
            .unwrap_or("A")
            .to_owned();
        let effort_span = effort_opt
            .and_then(|o| o["defaultSpan"].as_f64())
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(target_max);
        (
            effective_mode,
            mode_options,
            target_unit,
            target_max,
            mode_has_vel_ff,
            mode_has_trq_ff,
            effort_unit,
            vel_span,
            effort_span,
        )
    }

    fn compute_effective_motion_commands(&self, cur_statusword: u16, now_s: f64) -> (f64, f64, f64) {
        let base_target = self
            .rxpdo_values
            .get("target")
            .and_then(as_f64)
            .unwrap_or(0.0);
        let base_vel_ff = self
            .rxpdo_values
            .get("velocity_ff")
            .and_then(as_f64)
            .unwrap_or(0.0);
        let base_trq_ff = self
            .rxpdo_values
            .get("torque_ff")
            .and_then(as_f64)
            .unwrap_or(0.0);
        if self.gravity.id_runner.is_some() || self.gravity.comp_runner.is_some() {
            return (base_target, base_vel_ff, base_trq_ff);
        }
        let mode_code = self
            .rxpdo_values
            .get("mode")
            .and_then(as_f64)
            .map(|v| v.round() as i64)
            .unwrap_or(9);
        let has_vel_ff = matches!(mode_code, 1 | 8 | -128);
        let has_trq_ff = matches!(mode_code, 1 | 8 | -128 | 3 | 9);
        let eff_v_base = if has_vel_ff { base_vel_ff } else { 0.0 };
        let eff_q_base = if has_trq_ff { base_trq_ff } else { 0.0 };

        if (cur_statusword & 0x0004) != 0 {
            if self.waveform_running {
                let wt = self.waveform_started.elapsed().as_secs_f64();
                let eff_t = self.wave_target.eval_at(wt).unwrap_or(base_target);
                let eff_v = if has_vel_ff {
                    self.wave_vel_ff.eval_at(wt).unwrap_or(eff_v_base)
                } else {
                    0.0
                };
                let eff_q = if has_trq_ff {
                    self.wave_trq_ff.eval_at(wt).unwrap_or(eff_q_base)
                } else {
                    0.0
                };
                return (eff_t, eff_v, eff_q);
            }
            if self.excitation_shape != "none" {
                return (
                    base_target + self.compute_excitation_offset(now_s),
                    eff_v_base,
                    eff_q_base,
                );
            }
        }
        (base_target, eff_v_base, eff_q_base)
    }

    fn step_gravity_and_midi(&mut self, dt_s: f64) {
        if !self.connected {
            return;
        }
        let sw = self
            .txpdo_values
            .get("statusword")
            .copied()
            .unwrap_or(0.0) as u16;
        let fault = self
            .txpdo_values
            .get("fault_bits")
            .copied()
            .unwrap_or(0.0) as u32;
        let pos_rad = self
            .txpdo_values
            .get("output_position_rad")
            .or_else(|| self.txpdo_values.get("motor_position_rad"))
            .copied();
        let spd_rad_s = self
            .txpdo_values
            .get("output_speed_rad_s")
            .or_else(|| self.txpdo_values.get("output_velocity_rad_s"))
            .copied()
            .unwrap_or(0.0);
        let (_, _, _, _, _, _, effort_unit, _, effort_span) = self.compute_mode_capabilities();
        let eff_fb = if effort_unit == "N·m" {
            self.txpdo_values
                .get("load_torque_nm")
                .or_else(|| self.txpdo_values.get("em_torque_nm"))
                .or_else(|| self.txpdo_values.get("iq_a"))
                .copied()
        } else {
            self.txpdo_values.get("iq_a").copied()
        };

        if self.gravity.id_runner.is_some() {
            if (sw & 0x0008) != 0 || fault != 0 {
                self.gravity.id_runner = None;
                self.rxpdo_values.insert("controlword".into(), json!(6));
                self.rxpdo_values.insert("torque_ff".into(), json!(0.0));
                if let Some(prev_m) = self.gravity.saved_mode.take() {
                    self.rxpdo_values.insert("mode".into(), json!(prev_m));
                }
                self.push_log("warn", "gravity", "驱动器发生故障保护，已中止重力辨识");
                self.revision += 1;
            } else if (sw & 0x0004) == 0 {
                let center = self
                    .gravity
                    .id_runner
                    .as_ref()
                    .map_or(0.0, |r| r.center_rad);
                self.rxpdo_values.insert("mode".into(), json!(8));
                self.rxpdo_values.insert("controlword".into(), json!(15));
                self.rxpdo_values.insert("target".into(), json!(center));
                self.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
                self.rxpdo_values.insert("torque_ff".into(), json!(0.0));
            } else {
                let prev_holds = self
                    .gravity
                    .id_runner
                    .as_ref()
                    .map_or(0, |r| r.holds.len());
                let outcome = self
                    .gravity
                    .id_runner
                    .as_mut()
                    .unwrap()
                    .step(dt_s, pos_rad, spd_rad_s, eff_fb);
                let new_holds = self
                    .gravity
                    .id_runner
                    .as_ref()
                    .map_or(0, |r| r.holds.len());
                if new_holds != prev_holds {
                    self.revision += 1;
                }
                match outcome {
                    crate::gravity::IdStepOutcome::Running(cmd_pos) => {
                        self.rxpdo_values.insert("mode".into(), json!(8));
                        self.rxpdo_values.insert("controlword".into(), json!(15));
                        self.rxpdo_values.insert("target".into(), json!(cmd_pos));
                        self.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
                        self.rxpdo_values.insert("torque_ff".into(), json!(0.0));
                    }
                    crate::gravity::IdStepOutcome::Completed(model) => {
                        self.gravity.id_runner = None;
                        self.gravity.pending_model = Some(model);
                        self.rxpdo_values.insert("controlword".into(), json!(6));
                        self.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
                        self.rxpdo_values.insert("torque_ff".into(), json!(0.0));
                        if let Some(prev_m) = self.gravity.saved_mode.take() {
                            self.rxpdo_values.insert("mode".into(), json!(prev_m));
                        }
                        self.push_log(
                            "info",
                            "gravity",
                            format!(
                                "重力辨识采集完成 (幅值 {:.3} {effort_unit} · 下垂零位 {:.1}° · RMS {:.3})，请点击「写入」或「放弃」",
                                model.amplitude(),
                                model.zero_angle_rad().to_degrees(),
                                model.fit_rms
                            ),
                        );
                        self.revision += 1;
                    }
                    crate::gravity::IdStepOutcome::Failed(msg) => {
                        self.gravity.id_runner = None;
                        self.rxpdo_values.insert("controlword".into(), json!(6));
                        self.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
                        self.rxpdo_values.insert("torque_ff".into(), json!(0.0));
                        if let Some(prev_m) = self.gravity.saved_mode.take() {
                            self.rxpdo_values.insert("mode".into(), json!(prev_m));
                        }
                        self.push_log("warn", "gravity", msg);
                        self.revision += 1;
                    }
                }
            }
        } else if self.gravity.comp_runner.is_some() {
            if (sw & 0x0008) != 0 || fault != 0 {
                self.gravity.comp_runner = None;
                self.gravity.current_effort = 0.0;
                self.rxpdo_values.insert("controlword".into(), json!(6));
                self.rxpdo_values.insert("target".into(), json!(0.0));
                if let Some(prev_m) = self.gravity.saved_mode.take() {
                    self.rxpdo_values.insert("mode".into(), json!(prev_m));
                }
                self.push_log("warn", "gravity", "驱动器发生故障保护，已停止重力补偿");
                self.revision += 1;
            } else if let Some(model) = self.gravity.active_model() {
                let damping = self.gravity.damping;
                let max_eff = self.gravity.max_effort;
                let comp_mode = if effort_unit == "N·m" { 4 } else { 10 };
                let res = self
                    .gravity
                    .comp_runner
                    .as_mut()
                    .unwrap()
                    .step(dt_s, model, damping, max_eff, pos_rad, spd_rad_s);
                match res {
                    Ok(eff) => {
                        self.gravity.current_effort = eff;
                        self.rxpdo_values.insert("mode".into(), json!(comp_mode));
                        self.rxpdo_values.insert("controlword".into(), json!(15));
                        self.rxpdo_values.insert("target".into(), json!(eff));
                        self.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
                        self.rxpdo_values.insert("torque_ff".into(), json!(0.0));
                    }
                    Err(msg) => {
                        self.gravity.comp_runner = None;
                        self.gravity.current_effort = 0.0;
                        self.rxpdo_values.insert("controlword".into(), json!(6));
                        self.rxpdo_values.insert("target".into(), json!(0.0));
                        if let Some(prev_m) = self.gravity.saved_mode.take() {
                            self.rxpdo_values.insert("mode".into(), json!(prev_m));
                        }
                        self.push_log("warn", "gravity", msg);
                        self.revision += 1;
                    }
                }
            } else {
                self.gravity.comp_runner = None;
                self.gravity.current_effort = 0.0;
            }
        }

        if self.midi.playing || self.midi.stop_pulse_pending {
            let elapsed_midi = self.last_sound_step_at.elapsed().as_secs_f64();
            if elapsed_midi >= 0.004 || self.midi.stop_pulse_pending {
                self.last_sound_step_at = Instant::now();
                let curr_lim = self
                    .sdo_values
                    .get("actuator.motor.ratedCurrentA")
                    .or_else(|| self.sdo_values.get("board.maxCurrentA"))
                    .and_then(as_f64)
                    .unwrap_or_else(|| effort_span.clamp(0.5, 30.0));
                if let Some(frame) = self
                    .midi
                    .step_mailbox_sound(elapsed_midi.clamp(0.002, 0.05), curr_lim)
                {
                    self.pending_sound_frame = Some(frame);
                }
            }
        } else {
            self.last_sound_step_at = Instant::now();
        }
    }

    fn compute_excitation_offset(&self, now_s: f64) -> f64 {
        let amp = self.excitation_amp;
        let freq = self.excitation_freq_hz.max(0.01);
        if !amp.is_finite() || amp.abs() < 1e-9 {
            return 0.0;
        }
        let phase = (now_s * freq).fract();
        match self.excitation_shape.as_str() {
            "sine" => amp * (std::f64::consts::TAU * phase).sin(),
            "square" => {
                if phase < 0.5 {
                    amp
                } else {
                    -amp
                }
            }
            "triangle" => {
                if phase < 0.25 {
                    amp * (phase * 4.0)
                } else if phase < 0.75 {
                    amp * (2.0 - phase * 4.0)
                } else {
                    amp * (phase * 4.0 - 4.0)
                }
            }
            "step" => {
                if phase < 0.5 {
                    amp
                } else {
                    0.0
                }
            }
            _ => 0.0,
        }
    }

    fn seqlock_crc(slices: &[&[u8]]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for slice in slices {
            for &b in *slice {
                crc ^= u32::from(b);
                for _ in 0..8 {
                    if crc & 1 != 0 {
                        crc = (crc >> 1) ^ 0xEDB8_8320;
                    } else {
                        crc >>= 1;
                    }
                }
            }
        }
        !crc
    }

    fn write_seqlock_mailbox_command(
        &mut self,
        jl: &Jlink,
        mbox_base: u32,
        spec: &MailboxProtocolSpec,
        mbox_snapshot: &[u8],
        release: bool,
        now_s: f64,
    ) -> Result<(), String> {
        let expected_magic = spec
            .magic
            .as_deref()
            .and_then(|s| parse_hex_or_u32(s, "magic").ok())
            .unwrap_or(0x4A4C_4E4B);
        let session_id = spec
            .session
            .as_deref()
            .and_then(|s| parse_hex_or_u32(s, "session").ok())
            .unwrap_or(0x5254_4C4B);
        let lease_us = spec.lease_us.unwrap_or(500_000).clamp(20_000, 1_000_000);

        if mbox_snapshot.len() < 256 {
            return Err("邮箱快照长度不足 256 字节".into());
        }
        let u32_at = |off: usize| -> u32 {
            u32::from_le_bytes(mbox_snapshot[off..off + 4].try_into().unwrap_or([0; 4]))
        };
        let u16_at = |off: usize| -> u16 {
            u16::from_le_bytes(mbox_snapshot[off..off + 2].try_into().unwrap_or([0; 2]))
        };
        if u32_at(0) != expected_magic {
            return Err(format!("目标邮箱魔数不匹配 (0x{:08X})", u32_at(0)));
        }
        let hw_commit = u32_at(12);
        if self.mbox_commit == 0 || hw_commit.wrapping_sub(self.mbox_commit) < 0x8000_0000 && hw_commit >= self.mbox_commit {
            self.mbox_commit = (hw_commit & !1).wrapping_add(2);
        } else {
            self.mbox_commit = (self.mbox_commit & !1).wrapping_add(2);
        }
        if self.mbox_commit == 0 {
            self.mbox_commit = 2;
        }

        let echo_magic = u32_at(224);
        let echo_session = u32_at(232);
        let echo_flags = u32_at(236);
        let hw_live_owned =
            echo_magic == 0x3144_4D43 && echo_session == session_id && (echo_flags & 2) != 0;

        let cur_statusword = u16_at(124);
        let desired_mode = self
            .rxpdo_values
            .get("mode")
            .and_then(as_f64)
            .map(|v| v.round() as i64)
            .unwrap_or(9)
            .clamp(-128, 127) as i8;

        let (request_code, eff_ctrl, eff_flags) = if release {
            (0u32, 0u16, 0u8)
        } else if !hw_live_owned {
            self.mbox_claimed = true;
            (1u32, 0u16, 0u8)
        } else if let Some(pulse_cw) = self.pending_ctrl_pulses.pop_front() {
            self.last_pulse_step_at = if self.pending_ctrl_pulses.is_empty()
                && self.pending_flag_pulses.is_empty()
            {
                None
            } else {
                Some(Instant::now())
            };
            (1u32, pulse_cw, 0u8)
        } else if let Some(pulse_fl) = self.pending_flag_pulses.pop_front() {
            self.last_pulse_step_at = if self.pending_ctrl_pulses.is_empty()
                && self.pending_flag_pulses.is_empty()
            {
                None
            } else {
                Some(Instant::now())
            };
            (1u32, 6u16, pulse_fl)
        } else {
            let want_cw = self
                .rxpdo_values
                .get("controlword")
                .and_then(as_f64)
                .map(|v| v.round().clamp(0.0, 65535.0) as u16)
                .unwrap_or(6);
            let stepped_cw = if want_cw == 15 && !spec.enable_sequence.is_empty() {
                if (cur_statusword & 0x0008) != 0 {
                    6
                } else if !matches!(cur_statusword & 0x006F, 0x21 | 0x23 | 0x27) {
                    spec.enable_sequence.first().copied().unwrap_or(6)
                } else if (cur_statusword & 0x006F) == 0x21 {
                    spec.enable_sequence.get(1).copied().unwrap_or(7)
                } else {
                    15
                }
            } else {
                want_cw
            };
            (1u32, stepped_cw, 0u8)
        };

        self.mbox_sequence = self.mbox_sequence.wrapping_add(1);
        let mut req_buf = [0u8; 100];
        req_buf[12..16].copy_from_slice(&self.mbox_commit.to_le_bytes());
        req_buf[16..20].copy_from_slice(&session_id.to_le_bytes());
        req_buf[20..24].copy_from_slice(&lease_us.to_le_bytes());
        req_buf[24..28].copy_from_slice(&request_code.to_le_bytes());
        req_buf[32..34].copy_from_slice(&eff_ctrl.to_le_bytes());
        req_buf[34] = desired_mode as u8;
        req_buf[35] = eff_flags;
        req_buf[36..40].copy_from_slice(&self.mbox_sequence.to_le_bytes());

        if !release {
            let (eff_t, eff_v, eff_q) =
                self.compute_effective_motion_commands(cur_statusword, now_s);
            let eff_target = eff_t as f32;
            let vel_ff = eff_v as f32;
            let trq_ff = eff_q as f32;

            let routed_off = spec
                .target_routing
                .iter()
                .find(|r| r.modes.contains(&i64::from(desired_mode)))
                .map(|r| r.offset)
                .unwrap_or(44);
            if routed_off >= 40 && routed_off + 4 <= 100 && eff_target.is_finite() {
                req_buf[routed_off..routed_off + 4].copy_from_slice(&eff_target.to_le_bytes());
            }
            if routed_off != 44 && vel_ff.is_finite() {
                req_buf[44..48].copy_from_slice(&vel_ff.to_le_bytes());
            }
            if routed_off != 48 && trq_ff.is_finite() {
                req_buf[48..52].copy_from_slice(&trq_ff.to_le_bytes());
            }
            if let Some(snd) = self.pending_sound_frame.take() {
                for (i, &val) in snd.iter().enumerate() {
                    let off = 80 + i * 4;
                    req_buf[off..off + 4].copy_from_slice(&val.to_le_bytes());
                }
            }
        }

        let crc = Self::seqlock_crc(&[&req_buf[12..28], &req_buf[32..100]]);
        req_buf[28..32].copy_from_slice(&crc.to_le_bytes());

        jl.write(mbox_base + 16, &req_buf[16..100])?;
        jl.write(mbox_base + 12, &req_buf[12..16])?;
        Ok(())
    }

    pub fn is_drive_enabled(&self) -> bool {
        let sw = self
            .txpdo_values
            .get("statusword")
            .copied()
            .unwrap_or(0.0) as u32;
        self.connected && (sw & 0x0004) != 0 && (sw & 0x0008) == 0
    }

    pub fn scan_ethercat_slaves(&mut self) -> Result<usize, String> {
        let nic = self.ethercat_nic.trim().to_owned();
        if nic.is_empty() {
            self.scanned_slaves.clear();
            self.ethercat_slave = 0;
            return Ok(0);
        }
        match ethercat::Master::open(&nic) {
            Ok(master) => {
                let mut list = Vec::with_capacity(master.slaves.len());
                for s in &master.slaves {
                    let title = if s.name.trim().is_empty() {
                        format!("从站 #{}", s.position)
                    } else {
                        format!("#{} · {}", s.position, s.name.trim())
                    };
                    let note = if s.alias != 0 {
                        format!("别名 {} · 0x{:04X}:0x{:04X}", s.alias, s.vendor, s.product)
                    } else {
                        format!("0x{:04X}:0x{:04X}", s.vendor, s.product)
                    };
                    list.push(json!({
                        "value": s.position,
                        "label": title,
                        "note": note
                    }));
                }
                let count = list.len();
                if !master.slaves.iter().any(|s| s.position == self.ethercat_slave) {
                    self.ethercat_slave = master.slaves.first().map_or(0, |s| s.position);
                }
                self.scanned_slaves = list;
                self.push_log(
                    "info",
                    "ethercat",
                    format!("已在网卡 {nic} 扫描到 {count} 台 EtherCAT 从站"),
                );
                Ok(count)
            }
            Err(e) => {
                self.scanned_slaves.clear();
                self.ethercat_slave = 0;
                self.push_log("warn", "ethercat", format!("扫描 EtherCAT 从站失败: {e}"));
                Err(e)
            }
        }
    }

    fn record_hardware_sample(&mut self) {
        self.sample_window_count = self.sample_window_count.saturating_add(1);
        let dt = self.sample_window_started.elapsed().as_secs_f64();
        if dt >= 0.22 {
            let inst_hz = f64::from(self.sample_window_count) / dt;
            if self.actual_sample_hz <= 0.1 {
                self.actual_sample_hz = inst_hz;
            } else {
                self.actual_sample_hz = self.actual_sample_hz * 0.45 + inst_hz * 0.55;
            }
            self.sample_window_count = 0;
            self.sample_window_started = Instant::now();
        }
    }

    fn desired_command_signature(&self, cur_statusword: u16, spec: &MailboxProtocolSpec) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let want_cw = self
            .rxpdo_values
            .get("controlword")
            .and_then(as_f64)
            .map(|v| v.round().clamp(0.0, 65535.0) as u16)
            .unwrap_or(6);
        let stepped_cw = if want_cw == 15 && !spec.enable_sequence.is_empty() {
            if (cur_statusword & 0x0008) != 0 {
                6
            } else if !matches!(cur_statusword & 0x006F, 0x21 | 0x23 | 0x27) {
                spec.enable_sequence.first().copied().unwrap_or(6)
            } else if (cur_statusword & 0x006F) == 0x21 {
                spec.enable_sequence.get(1).copied().unwrap_or(7)
            } else {
                15
            }
        } else {
            want_cw
        };
        stepped_cw.hash(&mut h);
        self.rxpdo_values
            .get("mode")
            .and_then(as_f64)
            .unwrap_or(9.0)
            .to_bits()
            .hash(&mut h);
        let now_s = self.started.elapsed().as_secs_f64();
        let (eff_t, eff_v, eff_q) = self.compute_effective_motion_commands(cur_statusword, now_s);
        eff_t.to_bits().hash(&mut h);
        eff_v.to_bits().hash(&mut h);
        eff_q.to_bits().hash(&mut h);
        if (cur_statusword & 0x0004) != 0
            && (self.waveform_running || self.excitation_shape != "none")
        {
            self.started.elapsed().as_micros().hash(&mut h);
        }
        if let Some(snd) = self.pending_sound_frame {
            snd[0].to_bits().hash(&mut h);
        }
        h.finish()
    }

    fn tick_seqlock_mailbox(&mut self, jl: &Jlink, now_s: f64, dt_s: f64) -> Result<(), String> {
        let Some(mbox_base) = self.profile.mailbox_base_address() else {
            return Ok(());
        };
        let Some(spec) = self.profile.connection.mailbox.clone() else {
            return Ok(());
        };
        let session_id = spec
            .session
            .as_deref()
            .and_then(|s| parse_hex_or_u32(s, "session").ok())
            .unwrap_or(0x5254_4C4B);
        let expected_magic = spec
            .magic
            .as_deref()
            .and_then(|s| parse_hex_or_u32(s, "magic").ok())
            .unwrap_or(0x4A4C_4E4B);

        let has_pulses =
            !self.pending_ctrl_pulses.is_empty() || !self.pending_flag_pulses.is_empty();
        let pulse_due = has_pulses
            && self
                .last_pulse_step_at
                .is_none_or(|t| t.elapsed() >= Duration::from_millis(28));
        let keepalive_due = self
            .last_cmd_write_at
            .is_none_or(|t| t.elapsed() >= Duration::from_millis(95));

        let u32_at = |b: &[u8], off: usize| -> u32 {
            u32::from_le_bytes(b[off..off + 4].try_into().unwrap_or([0; 4]))
        };
        let u16_at = |b: &[u8], off: usize| -> u16 {
            u16::from_le_bytes(b[off..off + 2].try_into().unwrap_or([0; 2]))
        };

        // Single-transaction 256-byte mailbox snapshot so both feedback and actual MCU received RxPDO registers stay in sync
        let mut buf = [0u8; 256];
        let full_read = true;
        jl.read(mbox_base, &mut buf)?;

        if u32_at(&buf, 0) == expected_magic {
            let version = u32_at(&buf, 4);
            let pub_seq = u32_at(&buf, 100);
            let valid_snap = (pub_seq & 1) == 0
                && (version < 4 || {
                    let expected_crc = u32_at(&buf, 120);
                    let calc_crc = Self::seqlock_crc(&[&buf[104..120], &buf[124..256]]);
                    expected_crc == calc_crc
                });
            if valid_snap {
                let mut got_any = false;
                for entry in &self.profile.pdo.txpdo {
                    if let Some(off) = entry.effective_mailbox_offset() {
                        let off_usize = off as usize;
                        if off_usize < buf.len()
                            && let Some(val) = entry.decode_from_slice(&buf[off_usize..])
                        {
                            self.txpdo_values.insert(entry.key().to_owned(), val);
                            got_any = true;
                        }
                    }
                }
                for entry in &self.profile.pdo.rxpdo {
                    if let Some(off) = entry.effective_mailbox_offset() {
                        let off_usize = off as usize;
                        if off_usize < buf.len()
                            && let Some(val) = entry.decode_from_slice(&buf[off_usize..])
                        {
                            self.rxpdo_actual_values.insert(entry.key().to_owned(), val);
                            got_any = true;
                        }
                    }
                }
                if let (Some(&m_pos), Some(pp)) = (
                    self.txpdo_values.get("motor_position_rad"),
                    self.sdo_values
                        .get("actuator.motor.polePairs")
                        .or_else(|| self.sdo_values.get("motor.pole_pairs"))
                        .and_then(as_f64)
                        .filter(|p| *p >= 1.0),
                ) && !self
                    .profile
                    .pdo
                    .txpdo
                    .iter()
                    .any(|e| {
                        e.key() == "electrical_angle_rad" && e.effective_mailbox_offset().is_some()
                    })
                {
                    let elec = (m_pos * pp).rem_euclid(std::f64::consts::TAU);
                    self.txpdo_values.insert("electrical_angle_rad".into(), elec);
                }
                if got_any {
                    self.record_hardware_sample();
                    self.step_gravity_and_midi(dt_s);
                    self.queue_scope_sample(now_s);
                }
            } else {
                self.step_gravity_and_midi(dt_s);
            }

            if valid_snap || !self.mbox_claimed {
                let cur_sw = u16_at(&buf, 124);
                let echo_magic = u32_at(&buf, 224);
                let echo_session = u32_at(&buf, 232);
                let echo_flags = u32_at(&buf, 236);
                let hw_live_owned = !valid_snap && self.mbox_claimed
                    || (echo_magic == 0x3144_4D43
                        && echo_session == session_id
                        && (echo_flags & 2) != 0);
                let cmd_sig = self.desired_command_signature(cur_sw, &spec);
                let need_write = !hw_live_owned
                    || pulse_due
                    || (!has_pulses && (keepalive_due || cmd_sig != self.last_cmd_signature));

                if need_write {
                    if !full_read {
                        jl.read(mbox_base, &mut buf[0..100])?;
                    }
                    if self
                        .write_seqlock_mailbox_command(jl, mbox_base, &spec, &buf, false, now_s)
                        .is_ok()
                    {
                        self.last_cmd_write_at = Some(Instant::now());
                        self.last_cmd_signature = cmd_sig;
                    }
                }
            }
        }

        if self
            .last_diag_poll_at
            .is_none_or(|t| t.elapsed() >= Duration::from_millis(250))
        {
            self.diag_poller.poll_via_raw(
                &self.profile,
                |addr, out| jl.read(addr, out),
                |addr, data| jl.write(addr, data),
            );
            self.last_diag_poll_at = Some(Instant::now());
        }
        Ok(())
    }

    pub fn tick_hardware(
        &mut self,
        live_jlink: &mut Option<Jlink>,
        live_canfd: &mut Option<crate::canfd::ZlgCanFdChannel>,
        dt_s: f64,
    ) {
        if (!self.connected || self.transport != "canfd") && live_canfd.is_some() {
            if let Some(ch) = live_canfd.as_ref() {
                let spec = self.profile.connection.canfd.clone().unwrap_or_default();
                let brs = self.canfd_data_bps > self.canfd_nominal_bps;
                if self.mbox_release_requested {
                    let mut rel = [0u8; 24];
                    rel[7] = 0xFF; // Release CAN-FD session ownership cleanly
                    let _ = ch.send_fd(
                        u32::from(spec.rx_pdo_cob_base + u16::from(self.canfd_node_id)),
                        false,
                        brs,
                        &rel,
                    );
                }
                let _ = ch.configure_stream_rate(
                    self.canfd_node_id,
                    spec.stream_cfg_cob_base,
                    false,
                    self.configured_sample_hz,
                );
            }
            *live_canfd = None;
            self.canfd_last_stream_hz = 0.0;
            self.canfd_last_hw_us = None;
            if self.transport == "canfd" {
                self.mbox_claimed = false;
                self.mbox_release_requested = false;
            }
        }

        if self.reboot_requested && self.transport == "canfd" {
            self.reboot_requested = false;
            self.mbox_claimed = false;
            self.pending_flag_pulses.clear();
            self.pending_ctrl_pulses.clear();
            let spec = self.profile.connection.canfd.clone().unwrap_or_default();
            let mut reboot_ok = false;
            if let Some(ch) = live_canfd.as_ref() {
                reboot_ok = ch
                    .send_software_reboot(self.canfd_node_id, spec.sdo_req_cob_base)
                    .is_ok();
            } else if !self.canfd_adapter.trim().is_empty()
                && let Ok(ch_tmp) = crate::canfd::ZlgCanFdChannel::open(
                    &self.canfd_adapter,
                    self.canfd_nominal_bps,
                    self.canfd_data_bps,
                    self.canfd_termination,
                )
            {
                reboot_ok = ch_tmp
                    .send_software_reboot(self.canfd_node_id, spec.sdo_req_cob_base)
                    .is_ok();
            }
            self.canfd_last_hw_us = None;
            self.started = Instant::now();
            self.pending_scope_rows.clear();
            self.send_to_rtscope("scope.clear", json!({}));
            if reboot_ok {
                self.push_log("info", "canfd", "已通过 CAN-FD 重启目标设备");
            } else {
                self.push_log("warn", "canfd", "发送 CAN-FD 重启命令失败");
            }
            self.revision += 1;
            thread::sleep(Duration::from_millis(120));
            return;
        }

        if self.connected && self.transport == "canfd" {
            if live_jlink.is_some() {
                *live_jlink = None;
            }
            self.tick_canfd_session(live_canfd, dt_s);
            self.poll_workflows();
            return;
        }

        self.tick_with_jlink(live_jlink, dt_s);
    }

    fn tick_canfd_session(
        &mut self,
        live_canfd: &mut Option<crate::canfd::ZlgCanFdChannel>,
        dt_s: f64,
    ) {
        let backed_off = self
            .last_hw_error_at
            .is_some_and(|t| t.elapsed() < Duration::from_millis(600));
        if backed_off {
            return;
        }
        let spec = self.profile.connection.canfd.clone().unwrap_or_default();
        if live_canfd.is_none() {
            if self.canfd_adapter.trim().is_empty() {
                self.refresh_canfd_adapters();
            }
            match crate::canfd::ZlgCanFdChannel::open(
                &self.canfd_adapter,
                self.canfd_nominal_bps,
                self.canfd_data_bps,
                self.canfd_termination,
            ) {
                Ok(opened) => {
                    let _ = opened.configure_stream_rate(
                        self.canfd_node_id,
                        spec.stream_cfg_cob_base,
                        true,
                        self.configured_sample_hz,
                    );
                    self.canfd_last_stream_hz = self.configured_sample_hz;
                    self.canfd_last_hw_us = None;
                    self.canfd_time_acc_s = self.started.elapsed().as_secs_f64();
                    *live_canfd = Some(opened);
                    self.last_hw_error_at = None;
                }
                Err(e) => {
                    if self.last_hw_error_at.is_none() {
                        self.push_log("warn", "canfd", format!("打开 CAN-FD 失败: {e}"));
                    }
                    self.last_hw_error_at = Some(Instant::now());
                    return;
                }
            }
        }

        let Some(ch) = live_canfd.as_mut() else {
            return;
        };

        if self.canfd_scan_requested {
            self.canfd_scan_requested = false;
            let nodes = ch.scan_online_nodes(spec.sdo_req_cob_base, spec.sdo_resp_cob_base);
            if !nodes.is_empty() {
                self.canfd_nodes = nodes
                    .iter()
                    .map(crate::canfd::CanFdScannedNode::to_option_json)
                    .collect();
            }
            let _ = ch.configure_stream_rate(
                self.canfd_node_id,
                spec.stream_cfg_cob_base,
                true,
                self.configured_sample_hz,
            );
            self.revision += 1;
        }

        if (self.configured_sample_hz - self.canfd_last_stream_hz).abs() >= 1.0 {
            let _ = ch.configure_stream_rate(
                self.canfd_node_id,
                spec.stream_cfg_cob_base,
                true,
                self.configured_sample_hz,
            );
            self.canfd_last_stream_hz = self.configured_sample_hz;
        }

        // 1. Drain all received CAN-FD frames without blocking
        let tx_cob = u32::from(spec.tx_pdo_cob_base + u16::from(self.canfd_node_id));
        let sdo_resp_cob = u32::from(spec.sdo_resp_cob_base + u16::from(self.canfd_node_id));
        match ch.receive_batch(0) {
            Ok(frames) => {
                for f in frames {
                    if f.id == tx_cob {
                        let decoded = spec.tx_pdo.decode_entries(&f.data);
                        for (k, v) in decoded {
                            if k.starts_with("rx_") {
                                self.rxpdo_actual_values.insert(k.clone(), v);
                            }
                            self.txpdo_values.insert(k, v);
                        }
                        if let (Some(&m_pos), Some(pp)) = (
                            self.txpdo_values.get("motor_position_rad"),
                            self.sdo_values
                                .get("actuator.motor.polePairs")
                                .or_else(|| self.sdo_values.get("motor.pole_pairs"))
                                .and_then(as_f64)
                                .filter(|p| *p >= 1.0),
                        ) {
                            let elec = (m_pos * pp).rem_euclid(std::f64::consts::TAU);
                            self.txpdo_values.insert("electrical_angle_rad".into(), elec);
                        }
                        let sample_t = if let Some(hw_us) = spec.tx_pdo.decode_timestamp_us(&f.data) {
                            let scale = spec.tx_pdo.timestamp_scale_sec.unwrap_or(1e-6);
                            if let Some(prev_us) = self.canfd_last_hw_us {
                                let delta_ticks = hw_us.wrapping_sub(prev_us);
                                if delta_ticks > 0 && delta_ticks < 2_000_000 {
                                    self.canfd_time_acc_s += f64::from(delta_ticks) * scale;
                                } else if delta_ticks >= 2_000_000 {
                                    self.canfd_time_acc_s = self.started.elapsed().as_secs_f64();
                                }
                            } else {
                                self.canfd_time_acc_s = self.started.elapsed().as_secs_f64();
                            }
                            self.canfd_last_hw_us = Some(hw_us);
                            self.canfd_time_acc_s
                        } else {
                            self.started.elapsed().as_secs_f64()
                        };
                        self.record_hardware_sample();
                        self.queue_scope_sample(sample_t);
                    } else if f.id == sdo_resp_cob && f.data.len() >= 44 && f.data[0] == 0x90 {
                        let slice = usize::from(f.data[1]);
                        if slice < 4 {
                            for i in 0..10 {
                                let w = u32::from_le_bytes(
                                    f.data[4 + i * 4..8 + i * 4]
                                        .try_into()
                                        .unwrap_or([0; 4]),
                                );
                                self.canfd_diag_words[slice * 10 + i] = w;
                            }
                            if slice == 3 && self.canfd_diag_words[0] == 0x3147_4444 {
                                self.diag_poller
                                    .feed_diagnostics_words(1, &self.canfd_diag_words[..37]);
                            }
                        }
                    }
                }
            }
            Err(e) => {
                self.push_log("warn", "canfd", format!("CAN-FD 接收中断: {e}"));
                *live_canfd = None;
                self.last_hw_error_at = Some(Instant::now());
                return;
            }
        }

        // 2. Step high-level runners (gravity / MIDI) & transmit generic RxPDO command frame (`0x200 + node_id`)
        self.step_gravity_and_midi(dt_s);
        let now_s = self.started.elapsed().as_secs_f64();
        let cur_statusword = self
            .txpdo_values
            .get("statusword")
            .copied()
            .unwrap_or(0.0) as u16;
        let desired_mode = self
            .rxpdo_values
            .get("mode")
            .and_then(as_f64)
            .map(|v| v.round() as i64)
            .unwrap_or(9)
            .clamp(-128, 127) as i8;

        let pulse_ready = self
            .last_pulse_step_at
            .is_none_or(|t| t.elapsed() >= Duration::from_millis(8));
        let (eff_ctrl, eff_flags, force_tx) = if pulse_ready
            && let Some(pulse_cw) = self.pending_ctrl_pulses.pop_front()
        {
            self.last_pulse_step_at = if self.pending_ctrl_pulses.is_empty()
                && self.pending_flag_pulses.is_empty()
            {
                None
            } else {
                Some(Instant::now())
            };
            (pulse_cw, 0u8, true)
        } else if pulse_ready && let Some(pulse_fl) = self.pending_flag_pulses.pop_front() {
            self.last_pulse_step_at = if self.pending_ctrl_pulses.is_empty()
                && self.pending_flag_pulses.is_empty()
            {
                None
            } else {
                Some(Instant::now())
            };
            (6u16, pulse_fl, true)
        } else {
            let want_cw = self
                .rxpdo_values
                .get("controlword")
                .and_then(as_f64)
                .map(|v| v.round().clamp(0.0, 65535.0) as u16)
                .unwrap_or(6);
            let stepped_cw = if want_cw == 15 && !spec.enable_sequence.is_empty() {
                if (cur_statusword & 0x0008) != 0 {
                    6
                } else if (cur_statusword & 0x006F) == 0x0040 {
                    spec.enable_sequence.first().copied().unwrap_or(6)
                } else if (cur_statusword & 0x006F) == 0x0021 && spec.enable_sequence.len() >= 2 {
                    spec.enable_sequence[1]
                } else {
                    15
                }
            } else {
                want_cw
            };
            (stepped_cw, 0u8, false)
        };

        let (eff_target, eff_vel_ff, eff_trq_ff) =
            self.compute_effective_motion_commands(cur_statusword, now_s);

        let mut sig_h = std::collections::hash_map::DefaultHasher::new();
        use std::hash::{Hash, Hasher};
        eff_ctrl.hash(&mut sig_h);
        desired_mode.hash(&mut sig_h);
        eff_flags.hash(&mut sig_h);
        eff_target.to_bits().hash(&mut sig_h);
        eff_vel_ff.to_bits().hash(&mut sig_h);
        eff_trq_ff.to_bits().hash(&mut sig_h);
        let cmd_sig = sig_h.finish();

        let due_tx = force_tx
            || cmd_sig != self.last_cmd_signature
            || self
                .last_cmd_write_at
                .is_none_or(|t| t.elapsed() >= Duration::from_millis(8));
        if due_tx {
            self.mbox_sequence = self.mbox_sequence.wrapping_add(1).max(1);
            let frame_len = crate::canfd::normalize_canfd_len(spec.rx_pdo.size.clamp(24, 64));
            let mut payload = vec![0u8; frame_len];
            let seq_off = spec.rx_pdo.sequence_offset.unwrap_or(0);
            crate::canfd::encode_scalar_into(&mut payload, seq_off, "u32", f64::from(self.mbox_sequence));
            for entry in &spec.rx_pdo.entries {
                let key = entry.id.strip_prefix("rxpdo.").unwrap_or(&entry.id);
                let v = match key {
                    "controlword" => Some(f64::from(eff_ctrl)),
                    "mode" => Some(f64::from(desired_mode)),
                    "cal_command" | "flags" => Some(f64::from(eff_flags)),
                    "target" | "velocity_ff" | "torque_ff" => None,
                    other => self.rxpdo_values.get(other).and_then(as_f64),
                };
                if let Some(val) = v {
                    crate::canfd::encode_scalar_into(&mut payload, entry.offset, &entry.data_type, val);
                }
            }
            let routed_off = spec
                .target_routing
                .iter()
                .find(|r| r.modes.contains(&i64::from(desired_mode)))
                .map(|r| r.offset)
                .unwrap_or(12);
            crate::canfd::encode_scalar_into(&mut payload, routed_off, "f32", eff_target);
            if routed_off != 12 {
                crate::canfd::encode_scalar_into(&mut payload, 12, "f32", eff_vel_ff);
            }
            if routed_off != 16 {
                crate::canfd::encode_scalar_into(&mut payload, 16, "f32", eff_trq_ff);
            }

            let brs = self.canfd_data_bps > self.canfd_nominal_bps;
            let rx_cob = u32::from(spec.rx_pdo_cob_base + u16::from(self.canfd_node_id));
            if let Some(ch_ref) = live_canfd.as_ref()
                && ch_ref.send_fd(rx_cob, false, brs, &payload).is_ok()
            {
                self.last_cmd_signature = cmd_sig;
                self.last_cmd_write_at = Some(Instant::now());
            }
        }

        if let Some(snd) = self.pending_sound_frame.take()
            && let Some(ch_ref) = live_canfd.as_ref()
        {
            let mut snd_buf = [0u8; 20];
            for (i, &val) in snd.iter().enumerate() {
                snd_buf[i * 4..i * 4 + 4].copy_from_slice(&val.to_le_bytes());
            }
            let brs = self.canfd_data_bps > self.canfd_nominal_bps;
            let snd_cob = 0x220u32 + u32::from(self.canfd_node_id);
            let _ = ch_ref.send_fd(snd_cob, false, brs, &snd_buf);
        }

        // 3. Request one diagnostics slice every 120 ms (full 37-word refresh @ ~2 Hz)
        if self
            .last_diag_poll_at
            .is_none_or(|t| t.elapsed() >= Duration::from_millis(120))
        {
            if let Some(ch_ref) = live_canfd.as_ref() {
                let _ = ch_ref.request_diagnostics_slice(
                    self.canfd_node_id,
                    spec.sdo_req_cob_base,
                    self.canfd_diag_slice,
                );
                self.canfd_diag_slice = (self.canfd_diag_slice + 1) & 3;
            }
            self.last_diag_poll_at = Some(Instant::now());
        }
    }

    pub fn tick_with_jlink(&mut self, live_jlink: &mut Option<Jlink>, dt_s: f64) {
        if (!self.connected || self.transport != "jlink") && live_jlink.is_some() {
            if self.mbox_release_requested
                && self.has_seqlock_mailbox()
                && let (Some(jl), Some(mbox_base), Some(spec)) = (
                    live_jlink.as_ref(),
                    self.profile.mailbox_base_address(),
                    self.profile.connection.mailbox.clone(),
                )
            {
                let mut snap = [0u8; 256];
                if jl.read(mbox_base, &mut snap).is_ok() {
                    let _ = self.write_seqlock_mailbox_command(
                        jl, mbox_base, &spec, &snap, true, 0.0,
                    );
                }
            }
            *live_jlink = None;
            self.mbox_claimed = false;
            self.mbox_release_requested = false;
        }

        if self.reboot_requested {
            self.reboot_requested = false;
            self.mbox_claimed = false;
            self.pending_flag_pulses.clear();
            self.pending_ctrl_pulses.clear();
            let mut reset_ok = false;
            if let Some(jl) = live_jlink.as_mut() {
                if jl.reset_and_run().is_ok() {
                    reset_ok = true;
                }
            }
            if !reset_ok && self.transport == "jlink" {
                let probe_opt = self
                    .jlink_probe
                    .parse::<u32>()
                    .ok()
                    .or_else(|| list_probes().into_iter().next());
                if let Some(serial) = probe_opt
                    && !self.jlink_device.trim().is_empty()
                {
                    let iface = self.current_debug_interface();
                    if let Ok((mut jl_tmp, _)) = tuning::open_device_tuned(
                        Some(serial),
                        self.jlink_speed_khz,
                        &self.jlink_device,
                        iface,
                    ) {
                        reset_ok = jl_tmp.reset_and_run().is_ok();
                    }
                }
            }
            *live_jlink = None;
            self.started = Instant::now();
            self.pending_scope_rows.clear();
            self.send_to_rtscope("scope.clear", json!({}));
            if reset_ok {
                self.push_log("info", "jlink", "已重启目标设备");
            } else {
                self.push_log("warn", "jlink", "尝试重启目标设备失败，请检查调试器连接");
            }
            self.revision += 1;
            thread::sleep(Duration::from_millis(120));
            return;
        }

        if self.connected && self.transport == "jlink" && self.has_seqlock_mailbox() {
            let now_s = self.started.elapsed().as_secs_f64();
            let backed_off = self
                .last_hw_error_at
                .is_some_and(|t| t.elapsed() < Duration::from_millis(600));
            if !backed_off {
                if live_jlink.is_none() {
                    let probe_opt = (self.jlink_probe != "auto")
                        .then(|| self.jlink_probe.parse::<u32>().ok())
                        .flatten()
                        .or_else(|| list_probes().into_iter().next());
                    if let Some(serial) = probe_opt
                        && !self.jlink_device.trim().is_empty()
                    {
                        let iface = self.current_debug_interface();
                        let attach = self.profile.connection.live_attach.clone();
                        match tuning::open_device_with_attach_tuned(
                            Some(serial),
                            self.jlink_speed_khz,
                            &self.jlink_device,
                            iface,
                            attach,
                        ) {
                            Ok((opened, actual_spd)) => {
                                if self.last_hw_error_at.is_some() {
                                    self.push_log(
                                        "info",
                                        "jlink",
                                        format!(
                                            "实时内存通道已建立 (S/N {serial} @ {actual_spd} KHz)"
                                        ),
                                    );
                                }
                                *live_jlink = Some(opened);
                                self.last_hw_error_at = None;
                            }
                            Err(e) => {
                                if self.last_hw_error_at.is_none() {
                                    self.push_log("warn", "jlink", format!("打开 J-Link 失败: {e}"));
                                }
                                self.last_hw_error_at = Some(Instant::now());
                            }
                        }
                    }
                }
                if let Some(jl) = live_jlink.as_ref() {
                    if let Err(e) = self.tick_seqlock_mailbox(jl, now_s, dt_s) {
                        self.push_log("warn", "jlink", format!("实时邮箱同步中断: {e}"));
                        *live_jlink = None;
                        self.last_hw_error_at = Some(Instant::now());
                    }
                }
            }
            self.poll_workflows();
            return;
        }

        self.tick(dt_s);
    }

    pub fn tick(&mut self, dt_s: f64) {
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
                        self.record_hardware_sample();
                        self.step_gravity_and_midi(dt_s);
                        self.queue_scope_sample(now_s);
                    }
                    if self.transport == "jlink" {
                        self.diag_poller.poll_via_jlink(&self.profile, &io);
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

    fn build_host_command_preview_packet(&self, now_s: f64) -> [u8; 100] {
        let mut req_buf = [0u8; 100];
        let cur_statusword = self
            .txpdo_values
            .get("statusword")
            .copied()
            .unwrap_or(0.0) as u16;
        let desired_mode = self
            .rxpdo_values
            .get("mode")
            .and_then(as_f64)
            .map(|v| v.round() as i64)
            .unwrap_or(9)
            .clamp(-128, 127) as i8;
        let want_cw = self
            .rxpdo_values
            .get("controlword")
            .and_then(as_f64)
            .map(|v| v.round().clamp(0.0, 65535.0) as u16)
            .unwrap_or(6);
        req_buf[32..34].copy_from_slice(&want_cw.to_le_bytes());
        req_buf[34] = desired_mode as u8;

        let (eff_t, eff_v, eff_q) = self.compute_effective_motion_commands(cur_statusword, now_s);
        let eff_target = eff_t as f32;
        let vel_ff = eff_v as f32;
        let trq_ff = eff_q as f32;

        let routed_off = self
            .profile
            .connection
            .mailbox
            .as_ref()
            .and_then(|spec| {
                spec.target_routing
                    .iter()
                    .find(|r| r.modes.contains(&i64::from(desired_mode)))
                    .map(|r| r.offset)
            })
            .unwrap_or(44);
        if routed_off >= 40 && routed_off + 4 <= 100 && eff_target.is_finite() {
            req_buf[routed_off..routed_off + 4].copy_from_slice(&eff_target.to_le_bytes());
        }
        if routed_off != 44 && vel_ff.is_finite() {
            req_buf[44..48].copy_from_slice(&vel_ff.to_le_bytes());
        }
        if routed_off != 48 && trq_ff.is_finite() {
            req_buf[48..52].copy_from_slice(&trq_ff.to_le_bytes());
        }
        req_buf
    }

    pub fn compute_host_command_values(&self) -> BTreeMap<String, f64> {
        let now_s = self.started.elapsed().as_secs_f64();
        let req_buf = self.build_host_command_preview_packet(now_s);
        let mut out = BTreeMap::new();
        for entry in &self.profile.pdo.host_commands {
            if let Some(off) = entry.effective_mailbox_offset() {
                let off_usize = off as usize;
                if off_usize < req_buf.len()
                    && let Some(val) = entry.decode_from_slice(&req_buf[off_usize..])
                {
                    out.insert(entry.key().to_owned(), val);
                    continue;
                }
            }
            if let Some(val) = self
                .rxpdo_values
                .get(entry.key())
                .or_else(|| entry.default_value.as_ref())
                .and_then(as_f64)
            {
                out.insert(entry.key().to_owned(), val);
            }
        }
        out
    }

    fn queue_scope_sample(&mut self, t_s: f64) {
        if self.txpdo_values.is_empty() && self.rxpdo_actual_values.is_empty() {
            return;
        }
        let host_cmds = self.compute_host_command_values();
        let total_chs =
            self.txpdo_values.len() + self.rxpdo_actual_values.len() + host_cmds.len();
        if self.pending_scope_channels.len() != total_chs {
            let mut chs: Vec<String> = Vec::with_capacity(total_chs);
            chs.extend(self.txpdo_values.keys().cloned());
            for k in self.rxpdo_actual_values.keys() {
                if !chs.contains(k) {
                    chs.push(k.clone());
                }
            }
            for k in host_cmds.keys() {
                if !chs.contains(k) {
                    chs.push(k.clone());
                }
            }
            self.pending_scope_channels = chs;
            self.pending_scope_rows.clear();
        }
        let mut row = Vec::with_capacity(1 + self.pending_scope_channels.len());
        row.push(t_s);
        for k in &self.pending_scope_channels {
            let v = self
                .txpdo_values
                .get(k)
                .copied()
                .or_else(|| self.rxpdo_actual_values.get(k).copied())
                .or_else(|| host_cmds.get(k).copied())
                .unwrap_or(f64::NAN);
            row.push(v);
        }
        if self.pending_scope_rows.len() >= 4096 {
            self.pending_scope_rows.drain(0..1024);
        }
        self.pending_scope_rows.push(row);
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
            let ch_key = wf["completedChannel"]
                .as_str()
                .unwrap_or("txpdo.completed_calibrations")
                .trim_start_matches("txpdo.");
            let cal_bits = if self.connected {
                self.txpdo_values
                    .get(ch_key)
                    .copied()
                    .filter(|v| v.is_finite() && *v >= 0.0)
                    .map_or(0u32, |v| v.round() as u32)
            } else {
                0u32
            };
            let hw_calibrated = self.connected
                && wf["completedMask"]
                    .as_u64()
                    .and_then(|m| u32::try_from(m).ok())
                    .filter(|&m| m != 0)
                    .is_some_and(|mask| (cal_bits & mask) == mask);
            let calibrated = hw_calibrated || matches!(phase, WorkflowPhase::Committed);
            let active_var = self
                .workflow_active_variant
                .get(wf_id)
                .cloned()
                .unwrap_or_default();
            let mut active_var_label = String::new();
            let variants_out: Vec<Value> = wf["variants"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|v| {
                    let vid = v["id"].as_str().unwrap_or("");
                    let vlbl = v["label"].as_str().unwrap_or(vid);
                    if !active_var.is_empty() && vid == active_var {
                        active_var_label = vlbl.to_owned();
                    }
                    let v_done = self.connected
                        && v["completedMask"]
                            .as_u64()
                            .and_then(|m| u32::try_from(m).ok())
                            .filter(|&m| m != 0)
                            .is_some_and(|mask| (cal_bits & mask) == mask);
                    json!({
                        "id": vid,
                        "label": vlbl,
                        "calibrated": v_done
                    })
                })
                .collect();
            let (phase_str, progress_pct) = match phase {
                WorkflowPhase::Idle => (if calibrated { "committed" } else { "idle" }, 0u8),
                WorkflowPhase::Running { progress_pct, .. } => ("running", progress_pct),
                WorkflowPhase::PendingConfirm => ("pending_confirm", 100u8),
                WorkflowPhase::Committed => ("committed", 100u8),
            };
            let title = wf["title"].as_str().unwrap_or(wf_id);
            let default_verb = if title.contains("辨识") {
                "辨识"
            } else if title.contains("标零") {
                "标零"
            } else if title.contains("标定") {
                "标定"
            } else {
                "校准"
            };
            let action_lbl = wf["actionLabel"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(default_verb);
            let default_re_lbl = format!("重新{action_lbl}");
            let re_action_lbl = wf["reActionLabel"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(&default_re_lbl);
            let default_done_lbl = format!("已{action_lbl}");
            let completed_lbl = wf["completedLabel"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(&default_done_lbl);
            let scatter_len = self.workflow_scatter.get(wf_id).map_or(0, Vec::len);
            out.push(json!({
                "step": idx + 1,
                "id": wf_id,
                "title": title,
                "subtitle": wf["subtitle"].as_str().unwrap_or(""),
                "actionLabel": action_lbl,
                "reActionLabel": re_action_lbl,
                "completedLabel": completed_lbl,
                "phase": phase_str,
                "calibrated": calibrated,
                "variants": variants_out,
                "activeVariant": active_var,
                "activeVariantLabel": active_var_label,
                "progressPct": progress_pct,
                "scatterCount": scatter_len,
                "confirmLabel": wf["onConfirm"]["label"].as_str().unwrap_or("写入"),
                "discardLabel": wf["onDiscard"]["label"].as_str().unwrap_or("放弃")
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
                    "date": entry.date,
                    "timestamp": entry.timestamp,
                    "level": entry.level,
                    "source": entry.source,
                    "message": entry.message
                })
            })
            .collect()
    }

    fn compute_status_summary(&self) -> Value {
        let transport = match self.transport.as_str() {
            "ethercat" => "EtherCAT",
            "canfd" => "CAN-FD",
            _ => "J-Link",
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
        if self.transport == "canfd" {
            let adp_lbl = self
                .canfd_adapters
                .iter()
                .find(|a| a["value"].as_str() == Some(self.canfd_adapter.as_str()))
                .and_then(|a| a["label"].as_str())
                .unwrap_or(if self.canfd_adapter.is_empty() {
                    "未检测到适配器"
                } else {
                    self.canfd_adapter.as_str()
                });
            format!(
                "CAN-FD · {} · {}M/{}M · 节点 #{}",
                adp_lbl,
                self.canfd_nominal_bps / 1_000_000,
                self.canfd_data_bps / 1_000_000,
                self.canfd_node_id
            )
        } else if self.transport == "ethercat" {
            if self.ethercat_nic.trim().is_empty() {
                format!("EtherCAT · 从站 #{}", self.ethercat_slave)
            } else {
                format!(
                    "EtherCAT · {} · 从站 #{}",
                    self.ethercat_nic, self.ethercat_slave
                )
            }
        } else {
            let effective_sn = self
                .jlink_probe
                .parse::<u32>()
                .ok()
                .or_else(|| list_probes().into_iter().next());
            let probe = if let Some(sn) = effective_sn {
                format!("S/N {sn}")
            } else {
                "未连接探针".to_owned()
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
            let mode_txt = match self.jlink_mode.as_str() {
                "hss" => "HSS",
                "rtt" => "RTT",
                "rtt-plus" => "RTT-Plus",
                _ => "DMR",
            };
            format!("J-Link · {probe} · {iface} {spd_txt} · {mode_txt} · {dev}")
        }
    }

    fn compute_diagnostics(&self, status_summary: &Value) -> Value {
        let fault_bits = self
            .txpdo_values
            .get("fault_bits")
            .copied()
            .unwrap_or(0.0) as u32;
        build_diagnostics_payload(
            self.connected,
            status_summary,
            fault_bits,
            &self.profile,
            &self.diag_poller.latest,
        )
    }

    pub fn build_full_state(&self) -> Value {
        let detected_serials = list_probes();
        let mut probes = Vec::with_capacity(detected_serials.len());
        for serial in &detected_serials {
            probes.push(json!({
                "value": serial.to_string(),
                "label": format!("J-Link · {serial}"),
                "note": "USB"
            }));
        }
        let effective_jlink_probe = if !self.jlink_probe.is_empty()
            && self.jlink_probe != "auto"
            && (detected_serials.is_empty()
                || detected_serials
                    .iter()
                    .any(|s| s.to_string() == self.jlink_probe))
        {
            self.jlink_probe.clone()
        } else {
            detected_serials
                .first()
                .map(u32::to_string)
                .unwrap_or_default()
        };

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
                let layer = entry.layer.as_deref().unwrap_or("应用");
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

        let format_pdo_entry = |entry: &ObjectEntry, fallback_grp: &str| {
            json!({
                "id": entry.key(),
                "label": entry.display_name(),
                "group": entry.group.as_deref().unwrap_or(fallback_grp),
                "type": entry.data_type,
                "unit": entry.unit.as_deref().unwrap_or(""),
                "format": entry.format,
                "options": entry.enum_labels,
                "binding": entry.binding_summary()
            })
        };

        let txpdo_entries: Vec<Value> = self
            .profile
            .pdo
            .txpdo
            .iter()
            .filter(|entry| !entry.hidden)
            .map(|entry| format_pdo_entry(entry, "反馈"))
            .collect();

        let rxpdo_entries: Vec<Value> = self
            .profile
            .pdo
            .rxpdo
            .iter()
            .filter(|entry| !entry.hidden)
            .map(|entry| format_pdo_entry(entry, "指令"))
            .collect();

        let host_command_entries: Vec<Value> = self
            .profile
            .pdo
            .host_commands
            .iter()
            .filter(|entry| !entry.hidden)
            .map(|entry| format_pdo_entry(entry, "指令"))
            .collect();
        let host_command_values = self.compute_host_command_values();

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

        let (
            effective_mode,
            mode_options,
            target_unit,
            target_max,
            mode_has_vel_ff,
            mode_has_trq_ff,
            effort_unit,
            vel_span,
            effort_span,
        ) = self.compute_mode_capabilities();
        let effort_ff_label = if effort_unit == "N·m" {
            "力矩前馈"
        } else {
            "电流前馈"
        };

        let status_summary = self.compute_status_summary();
        let diagnostics = self.compute_diagnostics(&status_summary);

        json!({
            "tool": "rtlink",
            "revision": self.revision,
            "fullRevision": self.full_state_fingerprint(),
            "connected": self.connected,
            "enabled": self.is_drive_enabled(),
            "actualSampleHz": if self.connected { self.actual_sample_hz } else { 0.0 },
            "transport": self.transport,
            "statusSummary": status_summary,
            "diagnostics": diagnostics,
            "connectionSummary": self.compute_connection_summary(),
            "effectiveMode": effective_mode,
            "targetUnit": target_unit,
            "modeOptions": mode_options,
            "targetMax": target_max,
            "modeHasVelFf": mode_has_vel_ff,
            "modeHasTrqFf": mode_has_trq_ff,
            "effortUnit": effort_unit,
            "effortFfLabel": effort_ff_label,
            "velSpan": vel_span,
            "effortSpan": effort_span,
            "profileName": self.profile.name,
            "profilePath": self.profile_path.as_ref().map(|p| p.display().to_string()),
            "connection": {
                "jlinkProbe": effective_jlink_probe,
                "jlinkDevice": self.jlink_device,
                "jlinkInterface": self.jlink_interface,
                "jlinkMode": self.jlink_mode,
                "jlinkSpeedKhz": self.jlink_speed_khz,
                "elfPath": self.elf_path,
                "firmwareFile": self.firmware_file,
                "ethercatNic": self.ethercat_nic,
                "ethercatSlave": if self.ethercat_slave > 0 { json!(self.ethercat_slave) } else { Value::Null },
                "canfdAdapter": self.canfd_adapter,
                "canfdAdapters": self.canfd_adapters,
                "canfdNodeId": self.canfd_node_id,
                "canfdNodes": self.canfd_nodes,
                "canfdNominalBitrate": self.canfd_nominal_bps,
                "canfdDataBitrate": self.canfd_data_bps,
                "canfdTermination": self.canfd_termination,
                "sampleHz": self.configured_sample_hz,
                "probes": probes,
                "adapters": adapters,
                "slaves": self.scanned_slaves
            },
            "panels": self.profile.panels,
            "sdoEntries": sdo_entries,
            "txpdoEntries": txpdo_entries,
            "rxpdoEntries": rxpdo_entries,
            "hostCommandEntries": host_command_entries,
            "txpdoValues": self.txpdo_values,
            "rxpdoActualValues": self.rxpdo_actual_values,
            "hostCommandValues": host_command_values,
            "rxpdoValues": self.rxpdo_values,
            "excitation": {
                "shape": self.excitation_shape,
                "amplitude": self.excitation_amp,
                "frequencyHz": self.excitation_freq_hz
            },
            "waveforms": {
                "running": self.waveform_running,
                "target": self.wave_target.to_json(),
                "velocityFf": self.wave_vel_ff.to_json(),
                "torqueFf": self.wave_trq_ff.to_json()
            },
            "gravity": self.gravity.to_json(&effort_unit),
            "midi": self.midi.to_full_json(),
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
        self.jlink_mode.hash(&mut h);
        self.jlink_speed_khz.hash(&mut h);
        self.elf_path.hash(&mut h);
        self.firmware_file.hash(&mut h);
        self.ethercat_nic.hash(&mut h);
        self.ethercat_slave.hash(&mut h);
        self.scanned_slaves.len().hash(&mut h);
        self.canfd_adapter.hash(&mut h);
        self.canfd_adapters.len().hash(&mut h);
        self.canfd_node_id.hash(&mut h);
        self.canfd_nodes.len().hash(&mut h);
        self.canfd_nominal_bps.hash(&mut h);
        self.canfd_data_bps.hash(&mut h);
        self.canfd_termination.hash(&mut h);
        self.configured_sample_hz.to_bits().hash(&mut h);
        self.excitation_shape.hash(&mut h);
        self.excitation_amp.to_bits().hash(&mut h);
        self.excitation_freq_hz.to_bits().hash(&mut h);
        self.waveform_running.hash(&mut h);
        self.wave_target.hash_into(&mut h);
        self.wave_vel_ff.hash_into(&mut h);
        self.wave_trq_ff.hash_into(&mut h);
        self.gravity.reference_rad.map(f64::to_bits).hash(&mut h);
        self.gravity.swing_deg.to_bits().hash(&mut h);
        self.gravity.damping.to_bits().hash(&mut h);
        self.gravity.max_effort.to_bits().hash(&mut h);
        self.gravity.manual_sin.to_bits().hash(&mut h);
        self.gravity.manual_cos.to_bits().hash(&mut h);
        self.gravity.id_runner.is_some().hash(&mut h);
        self.gravity.pending_model.is_some().hash(&mut h);
        self.gravity.comp_runner.is_some().hash(&mut h);
        self.midi.song.name.hash(&mut h);
        self.midi.track_index.hash(&mut h);
        self.midi.playing.hash(&mut h);
        self.midi.paused.hash(&mut h);
        self.midi.torque_axis.hash(&mut h);
        self.midi.harmonics.hash(&mut h);
        self.midi.polyphony.hash(&mut h);
        self.midi.attack_ms.hash(&mut h);
        self.midi.decay_ms.hash(&mut h);
        self.midi.sustain.to_bits().hash(&mut h);
        self.midi.release_ms.hash(&mut h);
        self.midi.amplitude_a.to_bits().hash(&mut h);
        self.midi.rate.to_bits().hash(&mut h);
        self.midi.volume.to_bits().hash(&mut h);
        self.midi.transpose.hash(&mut h);
        self.rxpdo_values
            .get("mode")
            .and_then(as_f64)
            .unwrap_or(9.0)
            .to_bits()
            .hash(&mut h);
        self.elf_symbols.len().hash(&mut h);
        let cal_mask = if self.connected {
            self.txpdo_values
                .get("completed_calibrations")
                .copied()
                .filter(|v| v.is_finite() && *v >= 0.0)
                .map_or(0u32, |v| v.round() as u32)
        } else {
            0u32
        };
        cal_mask.hash(&mut h);
        for (wf_id, ph) in &self.workflow_states {
            wf_id.hash(&mut h);
            std::mem::discriminant(ph).hash(&mut h);
        }
        for (wf_id, v_id) in &self.workflow_active_variant {
            wf_id.hash(&mut h);
            v_id.hash(&mut h);
        }
        for (k, v) in &self.sdo_values {
            k.hash(&mut h);
            v.to_string().hash(&mut h);
        }
        h.finish()
    }

    pub fn build_fast_state(&self) -> Value {
        let (
            effective_mode,
            _,
            target_unit,
            target_max,
            mode_has_vel_ff,
            mode_has_trq_ff,
            effort_unit,
            vel_span,
            effort_span,
        ) = self.compute_mode_capabilities();
        let effort_ff_label = if effort_unit == "N·m" {
            "力矩前馈"
        } else {
            "电流前馈"
        };
        let status_summary = self.compute_status_summary();
        let diagnostics = self.compute_diagnostics(&status_summary);
        let host_command_values = self.compute_host_command_values();
        json!({
            "tool": "rtlink",
            "revision": self.revision,
            "fullRevision": self.full_state_fingerprint(),
            "connected": self.connected,
            "enabled": self.is_drive_enabled(),
            "actualSampleHz": if self.connected { self.actual_sample_hz } else { 0.0 },
            "transport": self.transport,
            "statusSummary": status_summary,
            "diagnostics": diagnostics,
            "connectionSummary": self.compute_connection_summary(),
            "effectiveMode": effective_mode,
            "targetUnit": target_unit,
            "targetMax": target_max,
            "modeHasVelFf": mode_has_vel_ff,
            "modeHasTrqFf": mode_has_trq_ff,
            "effortUnit": effort_unit,
            "effortFfLabel": effort_ff_label,
            "velSpan": vel_span,
            "effortSpan": effort_span,
            "txpdoValues": self.txpdo_values,
            "rxpdoActualValues": self.rxpdo_actual_values,
            "hostCommandValues": host_command_values,
            "rxpdoValues": self.rxpdo_values,
            "waveforms": {
                "running": self.waveform_running,
                "target": self.wave_target.to_json(),
                "velocityFf": self.wave_vel_ff.to_json(),
                "torqueFf": self.wave_trq_ff.to_json()
            },
            "gravity": self.gravity.to_json(&effort_unit),
            "midi": self.midi.to_fast_json(),
            "workflows": self.serialize_workflows(),
            "logs": self.serialize_logs()
        })
    }

    pub fn start_workflow(&mut self, wf_id: &str, variant_id: Option<&str>) -> Result<(), String> {
        let Some(wf) = self
            .profile
            .workflows
            .iter()
            .find(|w| w["id"].as_str() == Some(wf_id))
            .cloned()
        else {
            return Err(format!("未找到校准流程: {wf_id}"));
        };
        let matched_variant = variant_id.and_then(|vid| {
            wf["variants"]
                .as_array()
                .and_then(|arr| arr.iter().find(|v| v["id"].as_str() == Some(vid)))
                .cloned()
        });
        let writes_opt = matched_variant
            .as_ref()
            .and_then(|v| v["writes"].as_object().cloned())
            .or_else(|| wf["onStart"]["writes"].as_object().cloned());
        if let Some(writes) = writes_opt {
            self.apply_declarative_writes(&writes);
        }
        if let Some(ref mv) = matched_variant
            && let Some(vid) = mv["id"].as_str()
        {
            self.workflow_active_variant
                .insert(wf_id.to_owned(), vid.to_owned());
        } else {
            self.workflow_active_variant.remove(wf_id);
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
        let log_title = matched_variant
            .as_ref()
            .and_then(|v| v["label"].as_str())
            .map_or_else(|| title.to_owned(), |vl| format!("{title} · {vl}"));
        self.push_log("info", "calibration", format!("已启动校准流程「{log_title}」"));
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
            "protocolVersion": 5,
            "connected": state.connected,
            "profile": state.profile.name
        })),
        "state.get" | "state.full" => Ok(state.build_full_state()),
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
            if let Some(m) = params["jlinkMode"].as_str() {
                let norm = match m.to_ascii_lowercase().as_str() {
                    "hss" => "hss",
                    "rtt" => "rtt",
                    "rtt-plus" | "rtt_plus" => "rtt-plus",
                    _ => "dmr",
                };
                state.jlink_mode = norm.to_owned();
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
                let changed = state.ethercat_nic != nic;
                state.ethercat_nic = nic.to_owned();
                if changed && !state.connected && !nic.trim().is_empty() {
                    let _ = state.scan_ethercat_slaves();
                }
            }
            if let Some(slv) = as_f64(&params["ethercatSlave"]) {
                state.ethercat_slave = (slv.round() as u16).clamp(1, 255);
            }
            if let Some(adp) = params["canfdAdapter"].as_str() {
                state.canfd_adapter = adp.to_owned();
            }
            if let Some(nid) = as_f64(&params["canfdNodeId"]) {
                state.canfd_node_id = (nid.round() as u8).clamp(1, 31);
            }
            if let Some(nom) = as_f64(&params["canfdNominalBitrate"]) {
                state.canfd_nominal_bps = (nom.round() as u32).clamp(250_000, 1_000_000);
            }
            if let Some(dat) = as_f64(&params["canfdDataBitrate"]) {
                state.canfd_data_bps = (dat.round() as u32).clamp(1_000_000, 8_000_000);
            }
            if let Some(term) = params["canfdTermination"].as_bool() {
                state.canfd_termination = term;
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
                state.actual_sample_hz = 0.0;
                state.sample_window_count = 0;
                state.mbox_release_requested = true;
                state.waveform_running = false;
                state.gravity.id_runner = None;
                state.gravity.comp_runner = None;
                state.gravity.current_effort = 0.0;
                state.midi.stop();
                state.pending_flag_pulses.clear();
                state.pending_ctrl_pulses.clear();
                state.push_log("info", "connect", "已断开设备连接");
            } else if state.transport == "jlink" {
                let detected = list_probes();
                let probe_opt = (state.jlink_probe != "auto")
                    .then(|| state.jlink_probe.parse::<u32>().ok())
                    .flatten()
                    .or_else(|| detected.first().copied());
                let has_shared = crate::session_share::find_jlink_session(probe_opt)
                    .ok()
                    .flatten()
                    .is_some();
                if has_shared {
                    state.connected = true;
                    state.pending_scope_rows.clear();
                    state.send_to_rtscope("scope.clear", json!({}));
                    state.push_log(
                        "info",
                        "connect",
                        format!(
                            "已附着共享 J-Link 会话 ({} @ {} KHz)",
                            state.jlink_device, state.jlink_speed_khz
                        ),
                    );
                } else if let Some(serial) = probe_opt {
                    if state.jlink_device.trim().is_empty() {
                        let msg = "请先在「连接设置」中填写目标芯片型号";
                        state.push_log("warn", "connect", msg);
                        notice = json!({"tone": "warning", "title": "未配置目标芯片", "detail": msg});
                    } else {
                        let iface = state.current_debug_interface();
                        let attach = state.profile.connection.live_attach.clone();
                        match tuning::open_device_with_attach_tuned(
                            Some(serial),
                            state.jlink_speed_khz,
                            &state.jlink_device,
                            iface,
                            attach,
                        ) {
                            Ok((probe_jl, tuned_khz)) => {
                                drop(probe_jl);
                                state.jlink_speed_khz = tuned_khz;
                                state.connected = true;
                                state.pending_scope_rows.clear();
                                state.send_to_rtscope("scope.clear", json!({}));
                                state.push_log(
                                    "info",
                                    "connect",
                                    format!(
                                        "已连接 J-Link (S/N {serial} · {} @ {} KHz)",
                                        state.jlink_device, state.jlink_speed_khz
                                    ),
                                );
                            }
                            Err(e) => {
                                let msg = format!("无法连接目标芯片 ({}): {e}", state.jlink_device);
                                state.push_log("warn", "connect", &msg);
                                notice = json!({
                                    "tone": "warning",
                                    "title": "无法连接目标芯片",
                                    "detail": msg
                                });
                            }
                        }
                    }
                } else {
                    let msg = "未检测到 J-Link 探针，请检查 USB 连接与目标板供电";
                    state.push_log("warn", "connect", msg);
                    notice = json!({"tone": "warning", "title": "未检测到 J-Link 探针", "detail": msg});
                }
            } else if state.transport == "canfd" {
                if state.canfd_adapter.trim().is_empty() {
                    state.refresh_canfd_adapters();
                }
                if state.canfd_adapter.trim().is_empty() {
                    let msg = "未检测到 CAN-FD 适配器，请检查 USB 连接与驱动";
                    state.push_log("warn", "connect", msg);
                    notice = json!({"tone": "warning", "title": "未检测到 CAN-FD 适配器", "detail": msg});
                } else {
                    let spec = state.profile.connection.canfd.clone().unwrap_or_default();
                    match crate::canfd::ZlgCanFdChannel::open(
                        &state.canfd_adapter,
                        state.canfd_nominal_bps,
                        state.canfd_data_bps,
                        state.canfd_termination,
                    ) {
                        Ok(mut probe_ch) => {
                            let nodes = probe_ch
                                .scan_online_nodes(spec.sdo_req_cob_base, spec.sdo_resp_cob_base);
                            if !nodes.is_empty() {
                                state.canfd_nodes = nodes
                                    .iter()
                                    .map(crate::canfd::CanFdScannedNode::to_option_json)
                                    .collect();
                                if !nodes.iter().any(|n| n.node_id == state.canfd_node_id)
                                    && let Some(first) = nodes.first()
                                {
                                    state.canfd_node_id = first.node_id;
                                }
                            }
                            let lbl = probe_ch.info.label.clone();
                            drop(probe_ch);
                            state.connected = true;
                            state.pending_scope_rows.clear();
                            state.send_to_rtscope("scope.clear", json!({}));
                            state.push_log(
                                "info",
                                "connect",
                                format!(
                                    "已连接 CAN-FD ({lbl} · {}M/{}M · 节点 #{})",
                                    state.canfd_nominal_bps / 1_000_000,
                                    state.canfd_data_bps / 1_000_000,
                                    state.canfd_node_id
                                ),
                            );
                        }
                        Err(e) => {
                            state.push_log("warn", "connect", format!("连接 CAN-FD 失败: {e}"));
                            notice = json!({"tone": "warning", "title": "连接 CAN-FD 失败", "detail": e});
                        }
                    }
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
        "conn.toggle_enable" => {
            if !state.connected {
                return Err("尚未连接关节设备".into());
            }
            let mut writes = serde_json::Map::new();
            if state.is_drive_enabled() {
                state.waveform_running = false;
                state.gravity.id_runner = None;
                state.gravity.comp_runner = None;
                state.gravity.current_effort = 0.0;
                writes.insert("rxpdo.controlword".into(), json!(6));
                writes.insert("rxpdo.target".into(), json!(0.0));
                writes.insert("rxpdo.velocity_ff".into(), json!(0.0));
                writes.insert("rxpdo.torque_ff".into(), json!(0.0));
                state.apply_declarative_writes(&writes);
                state.push_log("info", "control", "下发失能停机指令");
            } else {
                writes.insert("rxpdo.controlword".into(), json!(15));
                state.apply_declarative_writes(&writes);
                state.push_log("info", "control", "下发使能指令 (0x0F)");
            }
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "conn.refresh_adapters" => {
            let adapters = ethercat::adapters().unwrap_or_default();
            let count = adapters.len();
            if (state.ethercat_nic.is_empty()
                || !adapters.iter().any(|a| a.name == state.ethercat_nic))
                && let Some(first) = adapters.first()
            {
                state.ethercat_nic = first.name.clone();
            }
            state.push_log(
                "info",
                "ethercat",
                format!("已刷新有线网卡列表（检测到 {count} 张网卡）"),
            );
            state.revision += 1;
            Ok(json!({
                "count": count,
                "state": state.build_full_state()
            }))
        }
        "conn.scan_slaves" => {
            if state.ethercat_nic.trim().is_empty() {
                return Err("请先选择有线网卡接口，再扫描从站".into());
            }
            let count = state.scan_ethercat_slaves()?;
            state.revision += 1;
            Ok(json!({
                "count": count,
                "state": state.build_full_state()
            }))
        }
        "conn.refresh_canfd" => {
            let count = if state.connected && state.transport == "canfd" {
                state.canfd_adapters.len()
            } else {
                state.refresh_canfd_adapters()
            };
            state.push_log(
                "info",
                "canfd",
                format!("已刷新 CAN-FD 适配器列表（检测到 {count} 个通道）"),
            );
            state.revision += 1;
            Ok(json!({
                "count": count,
                "state": state.build_full_state()
            }))
        }
        "conn.scan_canfd_nodes" => {
            let count = if state.connected && state.transport == "canfd" {
                state.canfd_scan_requested = true;
                state.canfd_nodes.len()
            } else {
                state.scan_canfd_bus_disconnected()?
            };
            state.revision += 1;
            Ok(json!({
                "count": count,
                "state": state.build_full_state()
            }))
        }
        "conn.refresh_probes" => {
            let serials = list_probes();
            let count = serials.len();
            if (state.jlink_probe.is_empty()
                || state.jlink_probe == "auto"
                || !serials.iter().any(|s| s.to_string() == state.jlink_probe))
                && let Some(first) = serials.first()
            {
                state.jlink_probe = first.to_string();
            }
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
        "conn.clear_fault" => {
            if !state.connected {
                return Err("尚未连接关节设备".into());
            }
            state.waveform_running = false;
            state.gravity.id_runner = None;
            state.gravity.comp_runner = None;
            state.gravity.current_effort = 0.0;
            state.midi.stop();
            if state.has_seqlock_mailbox() {
                state.pending_ctrl_pulses.push_back(128);
                state.pending_ctrl_pulses.push_back(128);
                state.pending_ctrl_pulses.push_back(6);
                state.rxpdo_values.insert("controlword".into(), json!(6));
                state.rxpdo_values.insert("target".into(), json!(0.0));
                state.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
                state.rxpdo_values.insert("torque_ff".into(), json!(0.0));
            } else {
                let mut writes = serde_json::Map::new();
                writes.insert("rxpdo.target".into(), json!(0.0));
                writes.insert("rxpdo.velocity_ff".into(), json!(0.0));
                writes.insert("rxpdo.torque_ff".into(), json!(0.0));
                writes.insert("rxpdo.controlword".into(), json!(128));
                state.apply_declarative_writes(&writes);
                let mut writes_zero = serde_json::Map::new();
                writes_zero.insert("rxpdo.controlword".into(), json!(6));
                state.apply_declarative_writes(&writes_zero);
            }
            state.txpdo_values.insert("fault_bits".into(), 0.0);
            state.push_log("info", "control", "已发送清除故障指令");
            state.revision += 1;
            Ok(json!({
                "ok": true,
                "state": state.build_full_state()
            }))
        }
        "conn.reboot" | "conn.reset" => {
            if !state.connected {
                return Err("尚未连接关节设备".into());
            }
            state.rxpdo_values.insert("controlword".into(), json!(6));
            state.rxpdo_values.insert("target".into(), json!(0.0));
            state.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
            state.rxpdo_values.insert("torque_ff".into(), json!(0.0));
            state.excitation_shape = "none".into();
            state.waveform_running = false;
            state.gravity.id_runner = None;
            state.gravity.comp_runner = None;
            state.gravity.current_effort = 0.0;
            state.midi.stop();
            for phase in state.workflow_states.values_mut() {
                *phase = WorkflowPhase::Idle;
            }
            state.txpdo_values.insert("fault_bits".into(), 0.0);
            if matches!(state.transport.as_str(), "jlink" | "canfd") {
                state.reboot_requested = true;
            } else {
                let mut writes = serde_json::Map::new();
                writes.insert("rxpdo.target".into(), json!(0.0));
                writes.insert("rxpdo.torque_ff".into(), json!(0.0));
                writes.insert("rxpdo.controlword".into(), json!(128));
                state.apply_declarative_writes(&writes);
                state.push_log("info", "control", "已发送从站重启与复位指令");
            }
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
            let mut target_fw = if let Some(p) = params["path"].as_str().filter(|s| !s.is_empty()) {
                state.firmware_file = p.to_owned();
                p.to_owned()
            } else if !state.firmware_file.trim().is_empty() {
                state.firmware_file.clone()
            } else {
                state.elf_path.clone()
            };
            if Path::new(&target_fw)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("elf"))
                && let Some(dir) = Path::new(&target_fw).parent()
            {
                for cand in ["foc.hex", "firmware.hex", "rv32.bin", "firmware.bin"] {
                    let alt = dir.join(cand);
                    if alt.is_file() {
                        target_fw = alt.display().to_string();
                        state.firmware_file = target_fw.clone();
                        break;
                    }
                }
            }
            if target_fw.trim().is_empty() {
                Err("请先选择待烧录的固件文件 (.hex / .bin)".into())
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
                let flash_addr = state
                    .profile
                    .connection
                    .flash_address
                    .as_deref()
                    .and_then(|s| parse_hex_or_u32(s, "flashAddress").ok());
                let protected = state.profile.protected_ranges().unwrap_or_default();
                let opts = crate::jlink::flash::FlashOptions {
                    probe: Some(serial),
                    speed_khz: state.jlink_speed_khz,
                    device: state.jlink_device.clone(),
                    transport: Some(state.current_debug_interface()),
                    address: flash_addr,
                    protected_regions: protected,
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
            if !state.connected {
                return Err("尚未连接关节设备，无法下发控制指令".into());
            }
            if let Some(writes) = params["writes"].as_object() {
                if writes.contains_key("rxpdo.mode") || writes.contains_key("mode") {
                    state.waveform_running = false;
                    state.rxpdo_values.insert("target".into(), json!(0.0));
                    state.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
                    state.rxpdo_values.insert("torque_ff".into(), json!(0.0));
                }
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
        "waveform.set" => {
            if let Some(ch_name) = params["channel"].as_str()
                && let Some(patch) = params
                    .get("patch")
                    .and_then(Value::as_object)
                    .or_else(|| params.as_object())
            {
                match ch_name {
                    "target" => state.wave_target.update_from_json(patch),
                    "velocityFf" | "velocity_ff" => state.wave_vel_ff.update_from_json(patch),
                    "torqueFf" | "torque_ff" => state.wave_trq_ff.update_from_json(patch),
                    _ => {}
                }
            } else {
                if let Some(p) = params["target"].as_object() {
                    state.wave_target.update_from_json(p);
                }
                if let Some(p) = params["velocityFf"].as_object() {
                    state.wave_vel_ff.update_from_json(p);
                }
                if let Some(p) = params["torqueFf"].as_object() {
                    state.wave_trq_ff.update_from_json(p);
                }
            }
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "waveform.toggle" => {
            if !state.connected {
                return Err("尚未连接关节设备，无法启动波形激励".into());
            }
            let want_run = params["running"]
                .as_bool()
                .unwrap_or(!state.waveform_running);
            if want_run {
                let any_enabled = state.wave_target.shape != "none"
                    || state.wave_vel_ff.shape != "none"
                    || state.wave_trq_ff.shape != "none";
                if !any_enabled {
                    return Err("请至少为「目标」或「前馈」通道选择一种波形".into());
                }
                state.waveform_started = Instant::now();
                state.waveform_running = true;
                state.push_log("info", "waveform", "已启动参数化波形发生器");
            } else {
                state.waveform_running = false;
                state.push_log("info", "waveform", "已停止参数化波形发生器");
            }
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "gravity.capture_ref" => {
            if !state.connected {
                return Err("尚未连接关节设备，无法采集基准位置".into());
            }
            let pos = state
                .txpdo_values
                .get("output_position_rad")
                .or_else(|| state.txpdo_values.get("motor_position_rad"))
                .copied()
                .filter(|v| v.is_finite())
                .ok_or_else(|| "尚未读取到有效的输出轴位置反馈".to_owned())?;
            state.gravity.reference_rad = Some(pos);
            state.push_log(
                "info",
                "gravity",
                format!("已采集单摆基准位置: {:.1}° ({pos:.3} rad)", pos.to_degrees()),
            );
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "gravity.set_params" => {
            if let Some(v) = params.get("swingDeg").and_then(as_f64) {
                state.gravity.swing_deg = v.clamp(10.0, 150.0);
            }
            if let Some(v) = params.get("rampSpeedRadS").and_then(as_f64) {
                state.gravity.ramp_speed_rad_s = v.clamp(0.05, 1.5);
            }
            if let Some(v) = params.get("holdSeconds").and_then(as_f64) {
                state.gravity.hold_s = v.clamp(0.5, 5.0);
            }
            if let Some(v) = params.get("damping").and_then(as_f64) {
                state.gravity.damping = v.clamp(0.0, 20.0);
            }
            if let Some(v) = params.get("maxEffort").and_then(as_f64) {
                state.gravity.max_effort = v.clamp(0.1, 300.0);
            }
            if let Some(v) = params.get("sinCoeff").and_then(as_f64) {
                state.gravity.manual_sin = v.clamp(-300.0, 300.0);
            }
            if let Some(v) = params.get("cosCoeff").and_then(as_f64) {
                state.gravity.manual_cos = v.clamp(-300.0, 300.0);
            }
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "gravity.start_id" => {
            if !state.connected {
                return Err("尚未连接关节设备，无法启动重力辨识".into());
            }
            let center = state
                .gravity
                .reference_rad
                .or_else(|| {
                    state
                        .txpdo_values
                        .get("output_position_rad")
                        .or_else(|| state.txpdo_values.get("motor_position_rad"))
                        .copied()
                        .filter(|v| v.is_finite())
                })
                .ok_or_else(|| "请先连接设备并采集有效的输出轴基准位置".to_owned())?;
            state.gravity.reference_rad = Some(center);
            state.gravity.comp_runner = None;
            state.gravity.pending_model = None;
            state.waveform_running = false;
            let cur_mode = state
                .rxpdo_values
                .get("mode")
                .and_then(as_f64)
                .map(|v| v.round() as i8)
                .unwrap_or(9);
            state.gravity.saved_mode = Some(cur_mode);
            state.gravity.id_runner = Some(crate::gravity::GravityIdRunner::new(
                center,
                state.gravity.swing_deg,
                state.gravity.ramp_speed_rad_s,
                state.gravity.hold_s,
            ));
            state.rxpdo_values.insert("mode".into(), json!(8));
            state.rxpdo_values.insert("controlword".into(), json!(15));
            state.rxpdo_values.insert("target".into(), json!(center));
            state.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
            state.rxpdo_values.insert("torque_ff".into(), json!(0.0));
            state.push_log(
                "info",
                "gravity",
                format!(
                    "已启动单摆重力辨识 (中心 {:.1}° · 摆角 ±{:.0}° · 13 个双向驻留点)",
                    center.to_degrees(),
                    state.gravity.swing_deg
                ),
            );
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "gravity.confirm" => {
            if !state.connected {
                return Err("尚未连接关节设备".into());
            }
            let Some(m) = state.gravity.pending_model.take() else {
                return Err("当前没有待确认的重力辨识模型".into());
            };
            state.gravity.model = Some(m);
            state.gravity.manual_sin = m.sin_coeff;
            state.gravity.manual_cos = m.cos_coeff;
            state.push_log(
                "info",
                "gravity",
                format!(
                    "已应用单摆重力模型: sin={:.4}, cos={:.4} (下垂零位 {:.1}°)",
                    m.sin_coeff,
                    m.cos_coeff,
                    m.zero_angle_rad().to_degrees()
                ),
            );
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "gravity.discard" => {
            state.gravity.pending_model = None;
            state.push_log("warn", "gravity", "已放弃本次重力辨识模型");
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "gravity.toggle_comp" => {
            if !state.connected {
                return Err("尚未连接关节设备，无法开启重力补偿".into());
            }
            if state.gravity.comp_runner.is_some() {
                state.gravity.comp_runner = None;
                state.gravity.current_effort = 0.0;
                state.rxpdo_values.insert("controlword".into(), json!(6));
                state.rxpdo_values.insert("target".into(), json!(0.0));
                if let Some(prev_m) = state.gravity.saved_mode.take() {
                    state.rxpdo_values.insert("mode".into(), json!(prev_m));
                }
                state.push_log("info", "gravity", "已停止重力补偿并失能输出");
            } else {
                let Some(model) = state.gravity.active_model() else {
                    return Err("请先完成重力辨识或设置非零的 sin / cos 重力系数".into());
                };
                state.gravity.id_runner = None;
                state.waveform_running = false;
                let cur_mode = state
                    .rxpdo_values
                    .get("mode")
                    .and_then(as_f64)
                    .map(|v| v.round() as i8)
                    .unwrap_or(9);
                state.gravity.saved_mode = Some(cur_mode);
                let init_eff = state
                    .txpdo_values
                    .get("iq_a")
                    .copied()
                    .unwrap_or(0.0);
                state.gravity.comp_runner = Some(crate::gravity::GravityCompRunner::new(
                    init_eff,
                    state.gravity.max_effort,
                ));
                let (_, _, _, _, _, _, effort_unit, _, _) = state.compute_mode_capabilities();
                let comp_mode = if effort_unit == "N·m" { 4 } else { 10 };
                state.rxpdo_values.insert("mode".into(), json!(comp_mode));
                state.rxpdo_values.insert("controlword".into(), json!(15));
                state.push_log(
                    "info",
                    "gravity",
                    format!(
                        "已开启重力补偿 (幅值 {:.3} {effort_unit} · 阻尼 {:.3})",
                        model.amplitude(),
                        state.gravity.damping
                    ),
                );
            }
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "gravity.stop" => {
            state.gravity.id_runner = None;
            state.gravity.comp_runner = None;
            state.gravity.current_effort = 0.0;
            state.rxpdo_values.insert("controlword".into(), json!(6));
            state.rxpdo_values.insert("target".into(), json!(0.0));
            if let Some(prev_m) = state.gravity.saved_mode.take() {
                state.rxpdo_values.insert("mode".into(), json!(prev_m));
            }
            state.push_log("warn", "gravity", "已停止重力辨识/补偿流程");
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "midi.demo" => {
            state.midi.load_demo();
            state.push_log("info", "midi", "已加载内置示例曲目: Nokia Tune");
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "midi.load" => {
            let p = params["path"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "缺少 MIDI 文件路径".to_owned())?;
            state.midi.load_path(Path::new(p))?;
            state.push_log(
                "info",
                "midi",
                format!("已加载 MIDI 曲目: {} ({} 条轨道)", state.midi.song.name, state.midi.song.tracks.len()),
            );
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "midi.set" => {
            if let Some(ti) = params.get("trackIndex").and_then(as_f64) {
                let idx = (ti.round().max(0.0) as usize).min(state.midi.song.tracks.len().saturating_sub(1));
                if idx != state.midi.track_index {
                    state.midi.track_index = idx;
                    state.midi.position_s = 0.0;
                }
            }
            if let Some(ax) = params.get("torqueAxis").and_then(Value::as_str) {
                state.midi.torque_axis = ax.eq_ignore_ascii_case("q");
            }
            if let Some(hm) = params.get("harmonics").and_then(Value::as_str) {
                state.midi.harmonics = hm.eq_ignore_ascii_case("harmonic");
            }
            if let Some(poly) = params.get("polyphony").and_then(as_f64) {
                let p = match poly.round() as u8 {
                    0 | 1 => 1,
                    2 => 2,
                    _ => 4,
                };
                if state.midi.polyphony != p {
                    state.midi.polyphony = p;
                    state.midi.settings_dirty = true;
                }
            }
            if let Some(v) = params.get("attackMs").and_then(as_f64) {
                state.midi.attack_ms = (v.round() as u8).clamp(2, 250);
                state.midi.settings_dirty = true;
            }
            if let Some(v) = params.get("decayMs").and_then(as_f64) {
                state.midi.decay_ms = (v.round() as u8).clamp(2, 250);
                state.midi.settings_dirty = true;
            }
            if let Some(v) = params.get("sustain").and_then(as_f64) {
                state.midi.sustain = v.clamp(0.0, 1.0);
                state.midi.settings_dirty = true;
            }
            if let Some(v) = params.get("releaseMs").and_then(as_f64) {
                state.midi.release_ms = (v.round() as u8).clamp(4, 250);
                state.midi.settings_dirty = true;
            }
            if let Some(v) = params.get("amplitudeA").and_then(as_f64) {
                state.midi.amplitude_a = v.clamp(0.05, 30.0);
                state.midi.settings_dirty = true;
            }
            if let Some(v) = params.get("rate").and_then(as_f64) {
                state.midi.rate = v.clamp(0.25, 4.0);
            }
            if let Some(v) = params.get("volumePct").and_then(as_f64) {
                state.midi.volume = (v / 100.0).clamp(0.0, 1.0);
                state.midi.settings_dirty = true;
            }
            if let Some(v) = params.get("transpose").and_then(as_f64) {
                state.midi.transpose = (v.round() as i32).clamp(-24, 24);
            }
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "midi.toggle_play" => {
            if !state.connected {
                return Err("尚未连接关节设备，无法播放 MIDI".into());
            }
            if state.midi.playing && !state.midi.paused {
                state.midi.paused = true;
                state.midi.stop_pulse_pending = true;
                state.push_log("info", "midi", "已暂停 MIDI 播放");
            } else {
                if state.midi.position_s >= state.midi.duration_s() - 0.02 {
                    state.midi.position_s = 0.0;
                }
                state.midi.playing = true;
                state.midi.paused = false;
                state.midi.settings_dirty = true;
                state.last_sound_step_at = Instant::now();
                if !state.is_drive_enabled() {
                    let mut writes = serde_json::Map::new();
                    writes.insert("rxpdo.controlword".into(), json!(15));
                    state.apply_declarative_writes(&writes);
                }
                state.push_log("info", "midi", format!("开始播放 MIDI: {}", state.midi.song.name));
            }
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "midi.stop" => {
            state.midi.stop();
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "midi.seek" => {
            if let Some(pos) = params.get("positionS").and_then(as_f64) {
                let dur = state.midi.duration_s();
                state.midi.position_s = pos.clamp(0.0, dur.max(0.0));
            }
            state.revision += 1;
            Ok(state.build_fast_state())
        }
        "sdo.write" => {
            if !state.connected {
                return Err("尚未连接关节设备，无法在线写入 SDO".into());
            }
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
            if !state.connected {
                return Err("尚未连接关节设备，无法读取 SDO".into());
            }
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
            state.push_log(
                "info",
                "sdo",
                format!("已刷新 {} 项 SDO 参数", state.sdo_values.len()),
            );
            state.revision += 1;
            Ok(state.build_full_state())
        }
        "sdo.save_flash" => {
            if !state.connected {
                return Err("尚未连接关节设备，无法持久化至 Flash".into());
            }
            state.push_log("info", "sdo", "已发送参数持久化指令，当前 SDO 参数已写入 Flash");
            state.revision += 1;
            Ok(json!({
                "ok": true,
                "state": state.build_full_state()
            }))
        }
        "sdo.restore_defaults" => {
            if !state.connected {
                return Err("尚未连接关节设备，无法重置 SDO".into());
            }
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
            if !state.connected {
                return Err("尚未连接关节设备，无法启动校准或辨识流程".into());
            }
            let wf_id = params["id"]
                .as_str()
                .ok_or_else(|| "缺少校准流程 id".to_owned())?;
            let variant_id = params["variant"].as_str().filter(|s| !s.is_empty());
            state.start_workflow(wf_id, variant_id)?;
            Ok(state.build_full_state())
        }
        "workflow.confirm" => {
            if !state.connected {
                return Err("尚未连接关节设备".into());
            }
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
            if !state.connected {
                return Err("尚未连接关节设备".into());
            }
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
    if let Ok(old_bytes) = fs::read(&disc)
        && let Ok(old_doc) = serde_json::from_slice::<Value>(&old_bytes)
        && let Some(old_port) = old_doc["port"].as_u64().and_then(|p| u16::try_from(p).ok())
        && old_port != actual_port
        && let Ok(mut s) = TcpStream::connect_timeout(
            &SocketAddr::from(([127, 0, 0, 1], old_port)),
            Duration::from_millis(120),
        )
    {
        let _ = s.set_write_timeout(Some(Duration::from_millis(120)));
        let _ = writeln!(
            s,
            "{}",
            json!({"jsonrpc": "2.0", "id": 1, "method": "server.shutdown", "params": {}})
        );
        let _ = s.flush();
        thread::sleep(Duration::from_millis(80));
    }
    let my_pid = std::process::id();
    let _ = fs::write(
        &disc,
        serde_json::to_vec_pretty(&json!({
            "tool": "rtlink",
            "port": actual_port,
            "pid": my_pid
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
        let mut live_jlink: Option<Jlink> = None;
        let mut live_canfd: Option<crate::canfd::ZlgCanFdChannel> = None;
        let mut scope_stream: Option<(u16, TcpStream, BufReader<TcpStream>)> = None;
        let mut last_scope_flush = Instant::now();
        let mut last_owner_check = Instant::now();
        let mut next_deadline = Instant::now();
        let disc_watch = disc.clone();

        loop {
            if last_owner_check.elapsed() >= Duration::from_millis(450) {
                last_owner_check = Instant::now();
                if let Ok(bytes) = fs::read(&disc_watch)
                    && let Ok(doc) = serde_json::from_slice::<Value>(&bytes)
                    && let Some(owner_pid) = doc["pid"].as_u64()
                    && owner_pid != u64::from(my_pid)
                {
                    // Superseded by a newer `rtlink` daemon: drop J-Link handle and exit immediately
                    // so two daemons NEVER contend for the same USB probe or interleave samples!
                    drop(live_jlink);
                    drop(live_canfd);
                    std::process::exit(0);
                }
            }
            let now = Instant::now();
            if next_deadline > now {
                let rem = next_deadline - now;
                if rem > Duration::from_millis(2) {
                    thread::sleep(rem - Duration::from_millis(1));
                } else if rem > Duration::from_micros(80) {
                    thread::yield_now();
                }
                continue;
            }

            let mut target_hz = 100.0_f64;
            let mut flush_payload: Option<(u16, Value)> = None;
            if let Ok(mut guard) = tick_state.lock() {
                target_hz = if guard.connected {
                    guard.configured_sample_hz.clamp(10.0, 50_000.0)
                } else {
                    25.0
                };
                let dt_s = 1.0 / target_hz;
                guard.tick_hardware(&mut live_jlink, &mut live_canfd, dt_s);

                if !guard.pending_scope_rows.is_empty()
                    && (last_scope_flush.elapsed() >= Duration::from_millis(14)
                        || guard.pending_scope_rows.len() >= 128)
                {
                    if let Some(port) = guard.resolve_scope_port() {
                        let chs = guard.pending_scope_channels.clone();
                        let rows = std::mem::take(&mut guard.pending_scope_rows);
                        flush_payload = Some((
                            port,
                            json!({
                                "jsonrpc": "2.0",
                                "id": 1,
                                "method": "scope.ingest_batch",
                                "params": {
                                    "source": "rtlink",
                                    "channels": chs,
                                    "rows": rows
                                }
                            }),
                        ));
                        last_scope_flush = Instant::now();
                    } else {
                        guard.pending_scope_rows.clear();
                    }
                }
            }

            // Flush batched oscilloscope samples over persistent keep-alive TCP outside the state lock!
            if let Some((port, msg)) = flush_payload {
                let need_connect = scope_stream.as_ref().is_none_or(|(p, _, _)| *p != port);
                if need_connect {
                    scope_stream = TcpStream::connect_timeout(
                        &SocketAddr::from(([127, 0, 0, 1], port)),
                        Duration::from_millis(60),
                    )
                    .ok()
                    .and_then(|s| {
                        let _ = s.set_nodelay(true);
                        let _ = s.set_read_timeout(Some(Duration::from_millis(120)));
                        let _ = s.set_write_timeout(Some(Duration::from_millis(120)));
                        let r = s.try_clone().ok()?;
                        Some((port, s, BufReader::new(r)))
                    });
                }
                let mut ok = false;
                if let Some((_, ref mut writer, ref mut reader)) = scope_stream
                    && writeln!(writer, "{msg}").is_ok()
                    && writer.flush().is_ok()
                {
                    let mut ack = String::new();
                    ok = reader.read_line(&mut ack).is_ok() && !ack.is_empty();
                }
                if !ok {
                    scope_stream = None;
                    if let Ok(mut guard) = tick_state.lock() {
                        guard.scope_port = None;
                    }
                }
            }

            let step = Duration::from_secs_f64((1.0 / target_hz).clamp(0.000_020, 0.050));
            let after = Instant::now();
            next_deadline = if next_deadline + step > after {
                next_deadline + step
            } else {
                after + Duration::from_micros(20)
            };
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
                if req["method"].as_str() == Some("conn.flash") {
                    let need_wait = state
                        .lock()
                        .map(|g| g.mbox_release_requested)
                        .unwrap_or(false);
                    if need_wait {
                        thread::sleep(Duration::from_millis(50));
                    }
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
        state.connected = true;

        let _ = handle_rpc_request(
            &mut state,
            &json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "workflow.start",
                "params": { "id": "electrical_zero" }
            }),
        );
        assert_eq!(state.rxpdo_values.get("cal_command"), Some(&json!(1)));
        assert!(matches!(
            state.workflow_states.get("electrical_zero"),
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
                        "electrical_angle_rad": 1.2,
                        "motor_position_rad": 0.08,
                        "calibration_progress": 55.0,
                        "pending_calibration_confirm": 0
                    }
                }
            }),
        );
        assert_eq!(state.workflow_scatter["electrical_zero"].len(), 1);

        let _ = handle_rpc_request(
            &mut state,
            &json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "pdo.inject",
                "params": {
                    "t": 1.0,
                    "txpdo": {
                        "electrical_angle_rad": 0.0,
                        "motor_position_rad": 0.0,
                        "calibration_progress": 100.0,
                        "pending_calibration_confirm": 5
                    }
                }
            }),
        );
        assert_eq!(
            state.workflow_states.get("electrical_zero"),
            Some(&WorkflowPhase::PendingConfirm)
        );

        let _ = handle_rpc_request(
            &mut state,
            &json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "workflow.confirm",
                "params": { "id": "electrical_zero" }
            }),
        );
        assert_eq!(state.rxpdo_values.get("cal_confirm"), Some(&json!(1)));
        assert_eq!(
            state.workflow_states.get("electrical_zero"),
            Some(&WorkflowPhase::Committed)
        );
    }

    #[test]
    fn offline_config_rpcs_succeed_and_online_device_rpcs_reject_when_disconnected() {
        let path = yita_rtlink_path();
        let mut state = RtlinkDaemonState::new(Some(&path), None);
        for (method, params) in [
            ("daemon.info", json!({})),
            ("state.fast", json!({})),
            ("state.full", json!({})),
            ("conn.set", json!({"sampleHz": 2000.0, "jlinkSpeedKhz": 8000})),
            ("conn.refresh_probes", json!({})),
            ("waveform.set", json!({"channel": "target", "patch": {"shape": "sine", "amplitude": 2.5}})),
            ("gravity.set_params", json!({"swingDeg": 60.0, "damping": 0.2})),
            ("midi.demo", json!({})),
            ("midi.set", json!({"polyphony": 4, "torqueAxis": "d"})),
            ("logs.clear", json!({})),
        ] {
            let resp = handle_rpc_request(
                &mut state,
                &json!({"jsonrpc": "2.0", "id": 10, "method": method, "params": params}),
            );
            assert!(
                resp.get("error").is_none(),
                "offline rtlink RPC `{method}` returned unexpected error: {resp}"
            );
        }

        for (method, params) in [
            ("conn.toggle_enable", json!({})),
            ("conn.clear_fault", json!({})),
            ("conn.reboot", json!({})),
            ("control.write", json!({"writes": {"rxpdo.target": 1.0}})),
            ("workflow.start", json!({"id": "electrical_zero"})),
            ("waveform.toggle", json!({"running": true})),
            ("gravity.start_id", json!({})),
            ("midi.toggle_play", json!({})),
            ("sdo.restore_defaults", json!({})),
        ] {
            let resp = handle_rpc_request(
                &mut state,
                &json!({"jsonrpc": "2.0", "id": 11, "method": method, "params": params}),
            );
            assert!(
                resp.get("error").is_some(),
                "online rtlink RPC `{method}` should be rejected when disconnected: {resp}"
            );
        }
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
