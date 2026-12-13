mod canfd;
mod flash_progress;
mod hardware;
mod mailbox;
mod motion;
mod rpc;
mod snapshot;
mod telemetry;
mod workflow;
pub use rpc::handle_rpc_request;
mod server;
pub use server::run_daemon;
#[cfg(test)]
mod tests;

mod parameters;
mod scope_stream;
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

const ELECTRICAL_OFFSET: u32 = 0x0800;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkflowPhase {
    Idle,
    Running {
        started: Instant,
        progress_tenths: u16,
        feedback_seen: bool,
    },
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
                self.offset
                    + if u < duty {
                        self.amplitude
                    } else {
                        -self.amplitude
                    }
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
        (String::new(), format!("{h:02}:{m:02}:{s:02}.{ms:03}"))
    }
}

pub struct RtlinkDaemonState {
    pub revision: u64,
    pub started: Instant,
    pub profile: DeviceProfile,
    pub profile_path: Option<PathBuf>,
    pub transport: String,
    pub connected: bool,
    probe_serials: Vec<u32>,
    live_jlink: Option<Jlink>,
    network_adapters: Vec<Value>,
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
    parameters: parameters::Client,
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
        let mut state = Self::initialize(profile_path, scope_port);
        HardwareOptions::detect().apply(&mut state);
        state
    }
    fn initialize(profile_path: Option<&Path>, scope_port: Option<u16>) -> Self {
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
            probe_serials: Vec::new(),
            live_jlink: None,
            network_adapters: Vec::new(),
            jlink_probe: String::new(),
            jlink_device: String::new(),
            jlink_interface: "swd".into(),
            jlink_mode: "dmr".into(),
            jlink_speed_khz: 4000,
            elf_path: String::new(),
            firmware_file: String::new(),
            ethercat_nic: String::new(),
            ethercat_slave: 0,
            scanned_slaves: Vec::new(),
            canfd_adapter: String::new(),
            canfd_adapters: Vec::new(),
            canfd_node_id: 1,
            canfd_nodes: vec![
                json!({ "value": 1, "label": "节点 #1 · CAN-FD 从站", "note": "默认" }),
            ],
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
            parameters: parameters::Client::default(),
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
        s.push_log("info", "rtlink", "rtlink 通信服务已就绪");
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
            prof.base_dir = path
                .as_ref()
                .and_then(|p| p.parent().map(Path::to_path_buf));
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
            let init = entry.default_value.as_ref().and_then(as_f64).unwrap_or(0.0);
            self.txpdo_values.insert(entry.key().to_owned(), init);
        }

        self.rxpdo_actual_values.clear();
        for entry in &prof.pdo.rxpdo {
            let init = entry.default_value.as_ref().and_then(as_f64).unwrap_or(0.0);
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
        self.workflow_active_variant.clear();
        self.workflow_scatter.clear();
        self.diag_poller.reset();
        self.parameters.reset();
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
        if (self.canfd_adapter.is_empty() || !list.iter().any(|a| a.id == self.canfd_adapter))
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
        let spec = self.profile.connection.canfd.clone().unwrap_or_default();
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

struct HardwareOptions {
    probes: Vec<u32>,
    network: Vec<Value>,
    canfd: Vec<Value>,
}

impl HardwareOptions {
    fn network_list() -> Vec<Value> {
        ethercat::adapters()
            .unwrap_or_default()
            .into_iter()
            .map(|nic| {
                json!({
                    "value":nic.name,"label":nic.description,"note":nic.name
                })
            })
            .collect()
    }
    fn detect() -> Self {
        Self {
            probes: list_probes(),
            network: Self::network_list(),
            canfd: crate::canfd::list_adapters()
                .iter()
                .map(crate::canfd::CanFdAdapterInfo::to_option_json)
                .collect(),
        }
    }
    fn apply(self, state: &mut RtlinkDaemonState) {
        if state.probe_serials.is_empty() {
            if state.jlink_probe.is_empty()
                && let Some(first) = self.probes.first()
            {
                state.jlink_probe = first.to_string();
            }
            state.probe_serials = self.probes;
        }
        if state.canfd_adapters.is_empty() {
            if state.canfd_adapter.is_empty()
                && let Some(id) = self.canfd.first().and_then(|v| v["value"].as_str())
            {
                state.canfd_adapter = id.to_owned();
            }
            state.canfd_adapters = self.canfd;
        }
        if state.network_adapters.is_empty() {
            state.network_adapters = self.network;
        }
    }
}
