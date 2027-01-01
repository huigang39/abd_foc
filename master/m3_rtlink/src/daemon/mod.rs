mod acoustic_cal;
mod archive;
mod audio_stream;
mod bench;
mod canfd;
mod canopen;
mod diagnostics;
mod ensemble;
mod ethercat_common;
mod ethercat_huayan;
mod ethercat_pdo;
mod ethercat_tchl;
mod ethercat_yita;
mod ethernet_fsa;
mod external_device;
mod fault_reset;
mod flash_progress;
mod hardware;
mod identify;
mod mailbox;
mod mailbox_hss;
mod mic_capture;
mod motion;
mod prefs;
mod programming;
mod records;
pub use records::{recording_history, recordings, recordings_to};
mod actions;
mod realtime;
pub mod remote;
mod snapshot;
mod system_volume;
mod telemetry;
mod virtual_device;
mod workflow;
pub use actions::execute_state_action;
pub(crate) use diagnostics::poll_complete_once;
use motion::step_cia402_enable;
pub(crate) use virtual_device::VirtualActuator;
mod server;
use server::StateMutex;
pub use server::{LinkEngine, LinkEngineOptions, daemon_shm_file, run_shm_daemon};
#[cfg(test)]
mod tests;

mod scope_sink;
mod sdo;
use crate::{
    DebugInterface, TransportKind, ethercat,
    jlink::{DebuggerProbeInfo, ffi::Jlink, list_debugger_probes, list_probes, symbols, tuning},
    profile::{DeviceProfile, MailboxProtocolSpec, ObjectEntry, ObjectIo, parse_hex_or_u32},
    session::share,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

const ELECTRICAL_OFFSET_SLOT: usize = rt_shared::drive_error::DEFAULT_ELECTRICAL_OFFSET_SLOT;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkflowPhase {
    Idle,
    Running {
        started: Instant,
        progress_tenths: u16,
        feedback_seen: bool,
        prior_error: u16,
    },
    PendingConfirm,
    Committed,
}

pub use motion::CommandShaft;
pub use motion::waveform::ParametricWaveChannel;
use records::log::format_local_wall_clock;
pub use records::log::{LogEntry, LogSource};

pub struct RtlinkDaemonState {
    pub revision: u64,
    pub started: Instant,
    pub profile: DeviceProfile,
    pub(super) project_scope_profile: Option<Value>,
    motion_catalog: motion::catalog::Catalog,
    pub profile_path: Option<PathBuf>,
    pub transport: String,
    pub(super) transport_user_set: bool,
    pub connected: bool,
    probe_serials: Vec<u32>,
    pub(super) detected_probes: Vec<DebuggerProbeInfo>,
    pub(super) jlink_probe_user_set: bool,
    live_jlink: Option<Jlink>,
    live_ethercat: Option<ethercat_pdo::LiveEthercatSession>,
    shared_jlink: Option<share::ActiveSessionInfo>,
    virtual_device: Option<Arc<virtual_device::VirtualActuator>>,
    network_adapters: Vec<Value>,
    pub jlink_probe: String,
    pub jlink_device: String,
    pub jlink_interface: String,
    pub jlink_mode: String,
    pub jlink_speed_khz: u32,
    jlink_speed_user_set: bool,
    pub elf_path: String,
    pub firmware_file: String,
    pub flash_overwrite_parameters: bool,
    pub flash_clear_calibration: bool,
    pub flash_clear_logs: bool,
    pub ethernet_protocol: String,
    pub ethernet_host: String,
    pub ethernet_devices: Vec<Value>,
    pub fsa_current_version: String,
    pub fsa_v3_ota_version: String,
    pub fsa_v3_ota_versions: Vec<Value>,
    pub fsa_v2_comm_ota_version: String,
    pub fsa_v2_comm_ota_versions: Vec<Value>,
    pub fsa_v2_driver_ota_version: String,
    pub fsa_v2_driver_ota_versions: Vec<Value>,
    pub fsa_ota_file: String,
    pub ethercat_nic: String,
    pub ethercat_slave: u16,
    pub ethercat_pdo_profile: String,
    pub ethercat_pdo_active: bool,
    pub ethercat_has_rx_tuning: bool,
    pub ethercat_has_tx_echo: bool,
    pub ethercat_session_claimed: bool,
    pub ethercat_claim_started: Option<Instant>,
    pub ethercat_claim_cycles: u16,
    pub ethercat_claim_warned: bool,
    pub ethercat_fsaneo_cal_flags: Option<u8>,
    pub ethercat_fsaneo_tuning: bool,
    pub ethercat_fsaneo_torque_bank: bool,
    pub ethercat_fsaneo_tuning_refresh: bool,
    pub ethercat_fsaneo_tuning_refresh_cursor: u8,
    pub ethercat_pdo_unsupported: bool,
    pub ethercat_last_cmd: [u8; ethercat_pdo::ETHERCAT_RX_BYTES],
    pub(in crate::daemon) tchl_active: Option<ethercat_tchl::TchlRuntimeState>,
    pub(in crate::daemon) huayan_active: Option<ethercat_huayan::HuayanRuntimeState>,
    pub(in crate::daemon) huayan_scaling: Option<ethercat_huayan::HuayanScalingConfig>,
    pub(in crate::daemon) yita_active: Option<ethercat_yita::YitaRuntimeState>,
    pub(in crate::daemon) fsa_active: Option<ethernet_fsa::FsaRuntimeState>,
    pub(in crate::daemon) canopen_active: Option<canopen::CanopenRuntimeState>,
    pub(in crate::daemon) external_device: Option<Box<dyn external_device::ExternalDevice>>,
    pub(in crate::daemon) external_diagnostic_profile: Option<Value>,
    pub(in crate::daemon) serial_settings: external_device::ExternalDeviceSettings,
    pub(in crate::daemon) serial_ports: Vec<Value>,
    pub scanned_slaves: Vec<Value>,
    pub can_protocol: String,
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
    profile_revision: u64,
    pub canfd_diag_slice: u8,
    pub configured_sample_hz: f64,
    pub realtime_mode: realtime::RealtimeMode,
    pub realtime_core: Option<usize>,
    pub(in crate::daemon) command_shm_path: Option<PathBuf>,
    pub actual_sample_hz: f64,
    pub sample_window_count: u32,
    pub sample_window_started: Instant,
    pub sdo_values: BTreeMap<String, Value>,
    pub txpdo_values: telemetry::batch::TrackedValueMap,
    pub rxpdo_actual_values: telemetry::batch::TrackedValueMap,
    pub rxpdo_values: BTreeMap<String, Value>,
    pub excitation_shape: String,
    pub excitation_amp: f64,
    pub excitation_freq_hz: f64,
    pub waveform_running: bool,
    pub command_shaft: motion::CommandShaft,
    pub(super) host_capabilities: Option<u32>,
    pub(super) host_features: Option<u8>,
    motion_reset_revision: u64,
    jog_deadline: Option<Instant>,
    pp_setpoint: motion::PpSetpoint,
    pub waveform_started: Instant,
    pub wave_target: ParametricWaveChannel,
    pub wave_vel_ff: ParametricWaveChannel,
    pub wave_trq_ff: ParametricWaveChannel,
    pub manual_ramp: motion::ramp::ManualRamp,
    pub trajectory: motion::trajectory::TrajectoryRuntime,
    pub gravity: rt_shared::gravity::GravityRuntime,
    gravity_link: motion::gravity::GravityLink,
    pub sysid: rt_shared::sysid::SysIdRuntime,
    sysid_link: motion::sysid::SysIdLink,
    motion_feedback: motion::MotionFeedback,
    pub midi: rt_shared::sound::MidiRuntime,
    pub band: rt_shared::sound::BandRuntime,
    pub ensemble: ensemble::EnsembleHost,
    pub audio: audio_stream::AudioStreamHost,
    pub acoustic: acoustic_cal::AcousticCalHost,
    pub system_volume: system_volume::SystemVolumeMonitor,
    pub midi_preview_auto_disable: bool,
    pub pending_sound_frame: Option<[f32; 5]>,
    pub sound_frame_dirty: bool,
    pub last_sound_step_at: Instant,
    pub pending_tuning_mask: u32,
    pub pending_tuning_values: [f32; motion::tuning::SLOT_COUNT],
    pub workflow_states: BTreeMap<String, WorkflowPhase>,
    pub workflow_active_variant: BTreeMap<String, String>,
    pub workflow_scatter: BTreeMap<String, Vec<[f64; 2]>>,
    archive: archive::Archive,
    pub(in crate::daemon) bench: bench::BenchRigController,
    device_session: Option<records::DeviceSession>,
    pub(super) active_mcu_uid: Option<String>,
    pub(super) active_device_label: Option<String>,
    pub(super) active_device_model_override: Option<String>,
    scope_session_dir: Option<PathBuf>,
    last_recording_error: Option<String>,
    last_device_faults: (
        rt_shared::drive_error::FaultWords,
        rt_shared::drive_error::FaultWords,
        u16,
    ),
    last_gw_cal_seq: Option<u32>,
    gw_cal_armed: bool,
    pub elf_symbols: Vec<(String, u32, String)>,
    pub elf_pcm_stream_addr: Option<u32>,
    pub logs: VecDeque<LogEntry>,
    pub(in crate::daemon) logs_json: VecDeque<Value>,
    pub scope_shm_path: Option<PathBuf>,
    pub last_hw_error_at: Option<Instant>,
    sdo: sdo::Client,
    diagnostics: diagnostics::DeviceDiagnostics,
    pub mbox_commit: u32,
    pub mbox_sequence: u32,
    last_mbox_feedback: Option<(u32, Instant)>,
    mbox_storage_busy: bool,
    pub(super) mbox_reclaim_needed: bool,
    pub(super) mbox_recovery_since: Option<Instant>,
    pub(super) last_session_loss_log_at: Option<Instant>,
    mbox_header: [u8; 12],
    mbox_header_valid: bool,
    mbox_request_cache: [u8; 88],
    mbox_request_valid: bool,
    mbox_request_refreshed_at: Option<Instant>,
    last_mbox_statusword: u16,
    last_mbox_accepted_commit: u32,
    last_mbox_param_seq: u32,
    pub(super) last_mbox_status: Option<u32>,
    pub(super) last_mbox_source: Option<u32>,
    pub(super) last_mbox_echo_flags: u32,
    pub(super) mbox_owned: bool,
    pub(super) mbox_foreign_owner: bool,
    pub(super) comm_timeout_count: u32,
    pub(super) comm_invalid_count: u32,
    pub(super) comm_reclaim_count: u32,
    pub(super) last_comm_fault_status: Option<u32>,
    last_scope_t_s: f64,
    hss_session: Option<mailbox_hss::HssMailboxSession>,
    dmr_fast_session: Option<mailbox_hss::DmrFastSession>,
    hss_retry_after: Option<Instant>,
    hss_failures: u32,
    scope_preferred_channels: Vec<String>,
    pub mbox_release_requested: bool,
    pub reboot_requested: bool,
    pub(super) reboot_cooldown_until: Option<Instant>,
    pub(super) flashing_in_progress: bool,
    cached_mailbox_spec: Option<(u64, Option<Arc<MailboxProtocolSpec>>)>,
    cached_canfd_spec: Option<(u64, Arc<crate::canfd::CanFdProfileSpec>)>,
    fault_reset: Option<fault_reset::Pending>,
    pub pending_flag_pulses: VecDeque<u8>,
    pub pending_ctrl_pulses: VecDeque<u16>,
    pub last_pulse_step_at: Option<Instant>,
    pub last_cmd_write_at: Option<Instant>,
    pub last_cmd_signature: u64,
    pub last_diag_poll_at: Option<Instant>,
    pub(super) keepalive_paused_until: Option<Instant>,
    scope_layout: telemetry::batch::Layout,
    scope_channel_version: u64,
    scope_batch_seq: u64,
    pending_scope_rows: telemetry::batch::Rows,
    pending_scope_actions: VecDeque<(&'static str, Value)>,
    pub(super) prefs_path: Option<PathBuf>,
    pub(super) prefs: prefs::PersistedSettings,
    pub(super) prefs_dirty: bool,
    pub(super) last_prefs_save_at: Option<Instant>,
    pub(super) remote_status: Arc<remote::SharedRemoteStatus>,
}

impl Drop for RtlinkDaemonState {
    fn drop(&mut self) {
        self.bench.release_all(&self.virtual_device);
        self.ensemble.disconnect();
        self.flush_prefs();
    }
}

impl RtlinkDaemonState {
    pub(in crate::daemon) fn dut_safety_snapshot(&self) -> crate::ts1000::DutSafetySnapshot {
        let vel_rad_s = self
            .txpdo_values
            .get("output_velocity_rad_s")
            .copied()
            .or_else(|| self.txpdo_values.get("motor_velocity_rad_s").copied())
            .unwrap_or(0.0);
        let vel_rpm = vel_rad_s * 60.0 / std::f64::consts::TAU;
        let enabled = self.connected && (self.is_drive_enabled() || self.disable_available());
        crate::ts1000::DutSafetySnapshot {
            connected: self.connected,
            enabled,
            stationary: vel_rpm.abs() <= 1.5,
            velocity_rpm: vel_rpm,
        }
    }

    pub(in crate::daemon) fn active_motion_catalog(&self) -> &motion::catalog::Catalog {
        if let Some(f) = &self.fsa_active {
            return &f.motion_catalog;
        }
        if let Some(c) = &self.canopen_active {
            return &c.motion_catalog;
        }
        if let Some(t) = &self.tchl_active {
            return &t.motion_catalog;
        }
        if let Some(h) = &self.huayan_active {
            return &h.motion_catalog;
        }
        if let Some(yita) = &self.yita_active {
            return &yita.motion_catalog;
        }
        &self.motion_catalog
    }

    pub(in crate::daemon) fn active_diagnostics_profile(&self) -> &Value {
        if let Some(profile) = &self.external_diagnostic_profile {
            return profile;
        }
        if let Some(f) = &self.fsa_active {
            return &f.diagnostic_profile;
        }
        if let Some(c) = &self.canopen_active {
            return &c.diagnostic_profile;
        }
        if let Some(t) = &self.tchl_active {
            return &t.diagnostic_profile;
        }
        if let Some(h) = &self.huayan_active {
            return &h.diagnostic_profile;
        }
        if let Some(yita) = &self.yita_active {
            return &yita.diagnostic_profile;
        }
        &self.profile.diagnostics
    }

    pub(in crate::daemon) fn active_device_kind(&self) -> &'static str {
        if let Some(dev) = &self.external_device {
            dev.descriptor().category
        } else if self.transport == "serial" {
            external_device::descriptor(&self.serial_settings.device_id)
                .map_or("sensor", |d| d.category)
        } else {
            "joint"
        }
    }

    pub(in crate::daemon) fn device_capabilities(
        &self,
    ) -> rt_shared::contracts::DeviceCapabilities {
        if let Some(dev) = &self.external_device {
            external_device::device_capabilities(dev.descriptor())
        } else if self.transport == "serial" {
            let desc = external_device::descriptor(&self.serial_settings.device_id)
                .unwrap_or(&external_device::CATALOG[0]);
            external_device::device_capabilities(desc)
        } else if self.fsa_active.is_some()
            || (self.transport == "ethernet"
                && matches!(self.ethernet_protocol.as_str(), "fsa_v3" | "fsa_v2"))
        {
            ethernet_fsa::catalog::fsa_device_capabilities()
        } else if self.canopen_active.is_some()
            || (self.transport == "can" && self.can_protocol == "canopen")
        {
            canopen::canopen_device_capabilities()
        } else if self.tchl_active.is_some() {
            external_device::tchl_device_capabilities()
        } else if self.huayan_active.is_some() {
            external_device::huayan_device_capabilities()
        } else if let Some(yita) = &self.yita_active {
            external_device::yita_device_capabilities(
                yita.info.save_supported,
                yita.info.restore_supported,
            )
        } else {
            self.profile
                .capabilities
                .clone()
                .unwrap_or_else(external_device::joint_device_capabilities)
        }
    }

    pub(in crate::daemon) fn active_device_capabilities(&self) -> Value {
        if let Some(dev) = &self.external_device {
            external_device::capabilities_json(dev.descriptor())
        } else if self.transport == "serial" {
            external_device::preview_for(&self.serial_settings).capabilities
        } else if let Some(f) = &self.fsa_active {
            ethernet_fsa::catalog::fsa_capabilities_json(
                f.protocol == crate::transport::ethernet::EthernetProtocol::FsaV3,
            )
        } else if self.transport == "ethernet"
            && matches!(self.ethernet_protocol.as_str(), "fsa_v3" | "fsa_v2")
        {
            ethernet_fsa::catalog::fsa_capabilities_json(self.ethernet_protocol == "fsa_v3")
        } else if self.canopen_active.is_some()
            || (self.transport == "can" && self.can_protocol == "canopen")
        {
            canopen::canopen_capabilities_json()
        } else if self.tchl_active.is_some() {
            external_device::tchl_capabilities_json()
        } else if self.huayan_active.is_some() {
            external_device::huayan_capabilities_json()
        } else if let Some(yita) = &self.yita_active {
            external_device::yita_capabilities_json(
                yita.info.save_supported,
                yita.info.restore_supported,
            )
        } else {
            external_device::joint_capabilities_json(&self.device_capabilities())
        }
    }

    pub(in crate::daemon) fn active_device_panel(&self) -> Value {
        if let Some(dev) = &self.external_device {
            dev.panel_snapshot(self.actual_sample_hz)
        } else if self.transport == "serial" {
            external_device::preview_for(&self.serial_settings).panel
        } else {
            Value::Null
        }
    }

    pub(in crate::daemon) fn active_external_scope_profile(&self) -> Option<Value> {
        if let Some(dev) = &self.external_device {
            Some(dev.scope_profile())
        } else if let Some(f) = &self.fsa_active {
            Some(f.scope_profile.clone())
        } else if let Some(c) = &self.canopen_active {
            Some(c.scope_profile.clone())
        } else if let Some(t) = &self.tchl_active {
            Some(t.scope_profile.clone())
        } else if let Some(h) = &self.huayan_active {
            Some(h.scope_profile.clone())
        } else if let Some(yita) = &self.yita_active {
            Some(yita.scope_profile.clone())
        } else if self
            .live_ethercat
            .as_ref()
            .is_some_and(|s| matches!(s.protocol, ethercat_pdo::EthercatProtocol::Fsaneo))
        {
            Some(ethercat_pdo::build_fsaneo_scope_profile())
        } else if !self.connected && self.transport == "serial" {
            Some(external_device::preview_for(&self.serial_settings).scope_profile)
        } else {
            None
        }
    }

    pub(in crate::daemon) fn sync_scope_profile(&mut self) {
        if let Some(prof) = self.active_external_scope_profile() {
            self.send_to_rtscope(
                "scope.configure",
                json!({ "action": "apply_profile", "profile": prof }),
            );
        } else if let Some(prof) = self.project_scope_profile.clone() {
            self.send_to_rtscope(
                "scope.configure",
                json!({ "action": "apply_profile", "profile": prof }),
            );
        } else if let (Some(base), Some(comp)) =
            (&self.profile.base_dir, &self.profile.companion_scope)
        {
            let comp_path = base.join(comp);
            if comp_path.is_file() {
                self.send_to_rtscope(
                    "scope.configure",
                    json!({ "action": "load_profile", "path": comp_path.display().to_string() }),
                );
            }
        }
    }

    pub(super) fn supports_pcm_over_pdo(&self) -> bool {
        self.connected
            && ((self.transport == "ethernet"
                && self.ethernet_protocol == "ethercat"
                && self.ethercat_pdo_active
                && self.ethercat_has_rx_tuning)
                || (self.transport == "can" && self.can_protocol == "canfd"))
    }

    pub(super) fn supports_pcm_audio(&self) -> bool {
        self.connected
            && ((self.has_seqlock_mailbox() && self.pcm_stream_addr().is_some())
                || self.supports_pcm_over_pdo())
    }

    pub(super) fn transport_supports_pcm_audio(&self) -> bool {
        !self.connected
            || self.has_seqlock_mailbox()
            || (self.transport == "ethernet"
                && self.ethernet_protocol == "ethercat"
                && self.ethercat_pdo_active
                && self.ethercat_has_rx_tuning)
            || (self.transport == "can" && self.can_protocol == "canfd")
    }

    pub(super) fn tick_ensemble(&mut self) {
        if !self.ensemble.is_connected() {
            return;
        }
        let master_vol = self.midi.volume * self.system_volume.gain();
        let curr_lim = self.midi_current_limit_a();
        let ended = self.ensemble.tick(Instant::now(), master_vol, curr_lim);
        if self.band.playing && !self.band.paused {
            self.band.position_s = self.ensemble.position_s;
            if ended {
                self.band.playing = false;
                self.band.paused = false;
                self.band.active_hz = 0.0;
                self.revision += 1;
            }
        }
    }

    pub(super) fn sync_band_runtime_from_audio(&mut self) {
        if self.band.playing && !self.band.paused {
            self.band.position_s = self.audio.band_position_s();
            self.band.active_hz = self.audio.band_active_hz();
            if !self.audio.band_playing() && !self.band.loop_enabled {
                self.band.playing = false;
                self.band.paused = false;
                self.band.active_hz = 0.0;
                self.revision += 1;
            }
        } else if self.audio.is_band_active() {
            self.band.active_hz = self.audio.band_active_hz();
        } else {
            self.band.active_hz = 0.0;
        }
    }

    pub(super) fn apply_serial_ports(&mut self, list: Vec<crate::serial::SerialPortInfo>) -> usize {
        let count = list.len();
        self.serial_ports = list
            .iter()
            .map(crate::serial::SerialPortInfo::to_option_json)
            .collect();
        if (self.serial_settings.port.is_empty()
            || !list
                .iter()
                .any(|p| p.port.eq_ignore_ascii_case(&self.serial_settings.port)))
            && let Some(first) = list.first()
        {
            self.serial_settings.port = first.port.clone();
        }
        count
    }

    pub fn refresh_serial_ports(&mut self) -> usize {
        self.apply_serial_ports(crate::serial::list_ports())
    }

    pub(super) fn apply_debugger_probes(&mut self, probes: Vec<DebuggerProbeInfo>) -> usize {
        let count = probes.len();
        self.probe_serials = probes.iter().filter_map(|p| p.serial).collect();
        let has_current = !self.jlink_probe.is_empty()
            && self.jlink_probe != "auto"
            && (probes.iter().any(|p| p.id == self.jlink_probe)
                || self
                    .probe_serials
                    .iter()
                    .any(|s| s.to_string() == self.jlink_probe));
        self.detected_probes = probes;
        if !has_current {
            self.jlink_probe = self
                .detected_probes
                .first()
                .map(|p| p.id.clone())
                .unwrap_or_default();
            self.jlink_probe_user_set = false;
        }
        count
    }

    pub(in crate::daemon) fn fault_slot(&self, id: &str, fallback: usize) -> usize {
        rt_shared::drive_error::fault_slot(self.active_diagnostics_profile(), id, fallback)
    }

    pub(in crate::daemon) fn electrical_offset_slot(&self) -> usize {
        self.fault_slot("encoder_electrical_offset", ELECTRICAL_OFFSET_SLOT)
    }

    pub(in crate::daemon) fn txpdo_fault_words(&self) -> rt_shared::drive_error::FaultWords {
        let mut out = [0u32; rt_shared::drive_error::FAULT_WORD_COUNT];
        for (i, id) in rt_shared::drive_error::FAULT_WORD_SIGNAL_IDS
            .iter()
            .enumerate()
        {
            out[i] = self
                .txpdo_values
                .get(*id)
                .copied()
                .filter(|v| v.is_finite())
                .map_or(0, |v| v as u32);
        }
        out
    }

    pub(in crate::daemon) fn effective_fault_and_warning_masks(
        &self,
    ) -> (
        rt_shared::drive_error::FaultWords,
        rt_shared::drive_error::FaultWords,
    ) {
        if !self.connected {
            return (
                [0; rt_shared::drive_error::FAULT_WORD_COUNT],
                [0; rt_shared::drive_error::FAULT_WORD_COUNT],
            );
        }
        let sw = self
            .txpdo_values
            .get("statusword")
            .copied()
            .filter(|v| v.is_finite())
            .map(|v| v as u16);
        let sw_fault_free = sw.is_some_and(|w| (w & 0x0008) == 0);
        let error_code = self
            .txpdo_values
            .get("error_code")
            .copied()
            .filter(|v| v.is_finite())
            .map_or(0, |v| v as u16);
        let (diag_faults, mut warnings) = self.diagnostics.active_masks();
        if let Some(fsa) = &self.fsa_active {
            warnings = rt_shared::drive_error::words_or(warnings, fsa.warning_words);
        }
        let mut faults = [0u32; rt_shared::drive_error::FAULT_WORD_COUNT];
        for (i, id) in rt_shared::drive_error::FAULT_WORD_SIGNAL_IDS
            .iter()
            .enumerate()
        {
            if let Some(val) = self
                .txpdo_values
                .get(*id)
                .copied()
                .filter(|v| v.is_finite())
            {
                faults[i] = val as u32;
            } else if !sw_fault_free {
                faults[i] = diag_faults[i];
            }
        }
        if let Some(reset) = &self.fault_reset
            && !rt_shared::drive_error::words_any(&faults)
            && error_code == 0
            && sw.is_none_or(|w| (w & 0x0088) == 0)
        {
            warnings = self
                .diagnostics
                .active_masks_after(reset.started_generation)
                .1;
        }
        (faults, warnings)
    }

    pub(in crate::daemon) fn update_fault_words_txpdo(
        &mut self,
        words: &rt_shared::drive_error::FaultWords,
    ) {
        for (i, id) in rt_shared::drive_error::FAULT_WORD_SIGNAL_IDS
            .iter()
            .enumerate()
        {
            mailbox::update_value(&mut self.txpdo_values, id, f64::from(words[i]));
        }
    }

    pub fn new(profile_path: Option<&Path>, scope_shm_path: Option<PathBuf>) -> Self {
        let mut state = Self::initialize(profile_path, scope_shm_path);
        HardwareOptions::detect().apply(&mut state);
        state
    }
    fn initialize(profile_path: Option<&Path>, scope_shm_path: Option<PathBuf>) -> Self {
        Self::initialize_with_prefs(profile_path, scope_shm_path, prefs::default_prefs_path())
    }

    pub(super) fn initialize_with_prefs(
        profile_path: Option<&Path>,
        scope_shm_path: Option<PathBuf>,
        prefs_path: Option<PathBuf>,
    ) -> Self {
        let mut s = Self {
            revision: 1,
            started: Instant::now(),
            profile: DeviceProfile {
                name: "未加载设备描述包".into(),
                ..DeviceProfile::default()
            },
            project_scope_profile: None,
            motion_catalog: motion::catalog::Catalog::from_profile(&DeviceProfile::default()),
            profile_path: None,
            transport: "debugger".into(),
            transport_user_set: false,
            connected: false,
            probe_serials: Vec::new(),
            detected_probes: Vec::new(),
            jlink_probe_user_set: false,
            live_jlink: None,
            live_ethercat: None,
            shared_jlink: None,
            virtual_device: None,
            network_adapters: Vec::new(),
            jlink_probe: String::new(),
            jlink_device: String::new(),
            jlink_interface: "swd".into(),
            jlink_mode: "dmr".into(),
            jlink_speed_khz: 4000,
            jlink_speed_user_set: false,
            elf_path: String::new(),
            firmware_file: String::new(),
            flash_overwrite_parameters: true,
            flash_clear_calibration: false,
            flash_clear_logs: false,
            ethernet_protocol: "ethercat".into(),
            ethernet_host: String::new(),
            ethernet_devices: Vec::new(),
            fsa_current_version: String::new(),
            fsa_v3_ota_version: String::new(),
            fsa_v3_ota_versions: Vec::new(),
            fsa_v2_comm_ota_version: String::new(),
            fsa_v2_comm_ota_versions: Vec::new(),
            fsa_v2_driver_ota_version: String::new(),
            fsa_v2_driver_ota_versions: Vec::new(),
            fsa_ota_file: String::new(),
            ethercat_nic: String::new(),
            ethercat_slave: 0,
            ethercat_pdo_profile: "auto".into(),
            ethercat_pdo_active: false,
            ethercat_has_rx_tuning: false,
            ethercat_has_tx_echo: false,
            ethercat_session_claimed: false,
            ethercat_claim_started: None,
            ethercat_claim_cycles: 0,
            ethercat_claim_warned: false,
            ethercat_fsaneo_cal_flags: None,
            ethercat_fsaneo_tuning: false,
            ethercat_fsaneo_torque_bank: bool::default(),
            ethercat_fsaneo_tuning_refresh: false,
            ethercat_fsaneo_tuning_refresh_cursor: 0,
            ethercat_pdo_unsupported: false,
            ethercat_last_cmd: [0u8; ethercat_pdo::ETHERCAT_RX_BYTES],
            tchl_active: None,
            huayan_active: None,
            huayan_scaling: None,
            yita_active: None,
            fsa_active: None,
            canopen_active: None,
            external_device: None,
            external_diagnostic_profile: None,
            serial_settings: external_device::ExternalDeviceSettings::default(),
            serial_ports: Vec::new(),
            scanned_slaves: Vec::new(),
            can_protocol: "canfd".into(),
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
            profile_revision: 0,
            canfd_diag_slice: 0,
            configured_sample_hz: 1000.0,
            realtime_mode: realtime::RealtimeMode::Normal,
            realtime_core: None,
            command_shm_path: None,
            actual_sample_hz: 0.0,
            sample_window_count: 0,
            sample_window_started: Instant::now(),
            sdo_values: BTreeMap::new(),
            txpdo_values: telemetry::batch::TrackedValueMap::new(),
            rxpdo_actual_values: telemetry::batch::TrackedValueMap::new(),
            rxpdo_values: BTreeMap::new(),
            excitation_shape: "none".into(),
            excitation_amp: 2.0,
            excitation_freq_hz: 1.0,
            waveform_running: false,
            command_shaft: motion::CommandShaft::Output,
            host_capabilities: None,
            host_features: None,
            motion_reset_revision: 0,
            jog_deadline: None,
            pp_setpoint: Default::default(),
            waveform_started: Instant::now(),
            wave_target: ParametricWaveChannel {
                shape: "sine".into(),
                amplitude: 1.0,
                ..ParametricWaveChannel::default()
            },
            wave_vel_ff: ParametricWaveChannel::default(),
            wave_trq_ff: ParametricWaveChannel::default(),
            manual_ramp: motion::ramp::ManualRamp::default(),
            trajectory: motion::trajectory::TrajectoryRuntime::default(),
            gravity: rt_shared::gravity::GravityRuntime::default(),
            gravity_link: motion::gravity::GravityLink::default(),
            sysid: rt_shared::sysid::SysIdRuntime::new(),
            sysid_link: motion::sysid::SysIdLink::default(),
            motion_feedback: motion::MotionFeedback::default(),
            midi: rt_shared::sound::MidiRuntime::default(),
            band: rt_shared::sound::BandRuntime::default(),
            ensemble: ensemble::EnsembleHost::new(),
            audio: audio_stream::AudioStreamHost::default(),
            acoustic: acoustic_cal::AcousticCalHost::new(),
            system_volume: if cfg!(test) {
                system_volume::SystemVolumeMonitor::fixed(1.0)
            } else {
                system_volume::SystemVolumeMonitor::new_live()
            },
            midi_preview_auto_disable: false,
            pending_sound_frame: None,
            sound_frame_dirty: false,
            last_sound_step_at: Instant::now(),
            pending_tuning_mask: 0,
            pending_tuning_values: [0.0; motion::tuning::SLOT_COUNT],
            workflow_states: BTreeMap::new(),
            workflow_active_variant: BTreeMap::new(),
            workflow_scatter: BTreeMap::new(),
            archive: archive::Archive::default(),
            bench: bench::BenchRigController::default(),
            device_session: None,
            active_mcu_uid: None,
            active_device_label: None,
            active_device_model_override: None,
            scope_session_dir: None,
            last_recording_error: None,
            last_device_faults: (
                [0; rt_shared::drive_error::FAULT_WORD_COUNT],
                [0; rt_shared::drive_error::FAULT_WORD_COUNT],
                0,
            ),
            last_gw_cal_seq: None,
            gw_cal_armed: false,
            elf_symbols: Vec::new(),
            elf_pcm_stream_addr: None,
            logs: VecDeque::with_capacity(256),
            logs_json: VecDeque::with_capacity(256),
            scope_shm_path,
            last_hw_error_at: None,
            sdo: sdo::Client::default(),
            diagnostics: diagnostics::DeviceDiagnostics::default(),
            mbox_commit: 0,
            mbox_sequence: 0,
            last_mbox_feedback: None,
            mbox_storage_busy: false,
            mbox_reclaim_needed: false,
            mbox_recovery_since: None,
            last_session_loss_log_at: None,
            mbox_header: [0u8; 12],
            mbox_header_valid: false,
            mbox_request_cache: [0u8; 88],
            mbox_request_valid: false,
            mbox_request_refreshed_at: None,
            last_mbox_statusword: 0,
            last_mbox_accepted_commit: 0,
            last_mbox_param_seq: 0,
            last_mbox_status: None,
            last_mbox_source: None,
            last_mbox_echo_flags: 0,
            mbox_owned: false,
            mbox_foreign_owner: false,
            comm_timeout_count: 0,
            comm_invalid_count: 0,
            comm_reclaim_count: 0,
            last_comm_fault_status: None,
            last_scope_t_s: 0.0,
            hss_session: None,
            dmr_fast_session: None,
            hss_retry_after: None,
            hss_failures: 0,
            scope_preferred_channels: Vec::new(),
            mbox_release_requested: false,
            reboot_requested: false,
            reboot_cooldown_until: None,
            flashing_in_progress: false,
            cached_mailbox_spec: None,
            cached_canfd_spec: None,
            fault_reset: None,
            pending_flag_pulses: VecDeque::new(),
            pending_ctrl_pulses: VecDeque::new(),
            last_pulse_step_at: None,
            last_cmd_write_at: None,
            last_cmd_signature: 0,
            last_diag_poll_at: None,
            keepalive_paused_until: None,
            scope_layout: Default::default(),
            scope_channel_version: 0,
            scope_batch_seq: 0,
            pending_scope_rows: Default::default(),
            pending_scope_actions: VecDeque::new(),
            prefs_path,
            prefs: prefs::PersistedSettings::default(),
            prefs_dirty: false,
            last_prefs_save_at: None,
            remote_status: Arc::new(remote::SharedRemoteStatus::default()),
        };

        s.load_and_apply_global_prefs();
        if let Some(p) = profile_path
            && let Err(e) = s.load_profile_file(p)
        {
            s.push_log(
                "warn",
                LogSource::Rtlink,
                format!("加载设备描述包失败: {e}"),
            );
        }
        s.push_log("info", LogSource::Rtlink, "rtlink 通信服务已就绪");
        s
    }

    pub fn load_profile_file(&mut self, path: &Path) -> Result<(), String> {
        let prof = DeviceProfile::load_from_path(path)?;
        self.apply_profile(prof, Some(path.to_path_buf()));
        Ok(())
    }

    pub fn apply_profile(&mut self, raw_prof: DeviceProfile, path: Option<PathBuf>) {
        self.apply_profile_with_symbols(raw_prof, path, None);
    }

    pub(super) fn apply_profile_with_symbols(
        &mut self,
        raw_prof: DeviceProfile,
        path: Option<PathBuf>,
        preloaded_elf: Option<PreloadedElfSymbols>,
    ) {
        let mut prof = raw_prof.normalized();
        if prof.base_dir.is_none() {
            prof.base_dir = path
                .as_ref()
                .and_then(|p| p.parent().map(Path::to_path_buf));
        }

        let first_save_of_unsaved =
            self.profile.project_unsaved && !prof.project_unsaved && self.profile.name == prof.name;
        let changed_project = !first_save_of_unsaved
            && (normalized_project_dir(self.profile.base_dir.as_deref())
                != normalized_project_dir(prof.base_dir.as_deref())
                || self.profile.name != prof.name);
        let same_live_target = self.connected
            && (self.active_external_scope_profile().is_some()
                || (!changed_project
                    && self.profile.mailbox_base_address() == prof.mailbox_base_address()
                    && sdo::address(&self.profile).is_some()
                    && sdo::address(&self.profile) == sdo::address(&prof)));

        if !self.connected
            && let Some(t) = &prof.connection.transport
        {
            let keep_user_transport = self.transport_user_set
                && matches!(
                    self.transport.as_str(),
                    "ethernet" | "can" | "virtual" | "debugger" | "serial"
                );
            if !keep_user_transport {
                if matches!(
                    t.as_str(),
                    "ethernet" | "can" | "virtual" | "debugger" | "serial"
                ) {
                    self.transport = t.clone();
                }
                self.transport_user_set = false;
            }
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
        if !same_live_target && let Some(spd) = prof.connection.speed_khz {
            self.jlink_speed_khz = spd;
            self.jlink_speed_user_set = false;
        }
        if !same_live_target && let Some(ref m) = prof.pdo.mode {
            let norm = match m.to_ascii_lowercase().as_str() {
                "hss" => "hss",
                "rtt" => "rtt",
                "rtt-plus" | "rtt_plus" => "rtt-plus",
                _ => "dmr",
            };
            self.jlink_mode = norm.to_owned();
        }
        if !same_live_target && let Some(hz) = prof.pdo.default_hz.filter(|h| *h > 0.0) {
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
        self.firmware_file.clear();
        if let Some(img) = prof
            .firmware_image
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            let resolved = prof
                .base_dir
                .as_ref()
                .map(|b| b.join(img))
                .unwrap_or_else(|| PathBuf::from(img));
            if resolved.is_file() {
                self.firmware_file = resolved
                    .display()
                    .to_string()
                    .trim_start_matches(r"\\?\")
                    .to_owned();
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
            if let Some(loaded) = preloaded_elf {
                self.apply_preloaded_elf_symbols(loaded);
            } else if resolved.is_file() {
                self.reload_elf_symbols(&resolved);
            }
            if self.firmware_file.is_empty()
                && let Some(build_dir) = resolved.parent()
            {
                for cand in [
                    rt_shared::project::SLAVE_HEX_FILE,
                    rt_shared::project::SLAVE_BIN_FILE,
                    "firmware.hex",
                    "rv32.bin",
                    "firmware.bin",
                ] {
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

        if !same_live_target {
            self.sdo_values.clear();
        }
        for entry in &prof.sdo {
            let init_val = entry.default_value.clone().unwrap_or_else(|| json!(0.0));
            if same_live_target {
                self.sdo_values
                    .entry(entry.key().to_owned())
                    .or_insert(init_val);
            } else {
                self.sdo_values.insert(entry.key().to_owned(), init_val);
            }
        }

        if !same_live_target {
            self.txpdo_values.clear();
        }
        for entry in &prof.pdo.txpdo {
            let init = entry.default_value.as_ref().and_then(as_f64).unwrap_or(0.0);
            if same_live_target {
                self.txpdo_values.insert_if_absent(entry.key(), init);
            } else {
                self.txpdo_values.insert(entry.key().to_owned(), init);
            }
        }

        if !same_live_target {
            self.rxpdo_actual_values.clear();
        }
        for entry in &prof.pdo.rxpdo {
            let init = entry.default_value.as_ref().and_then(as_f64).unwrap_or(0.0);
            if same_live_target {
                self.rxpdo_actual_values.insert_if_absent(entry.key(), init);
            } else {
                self.rxpdo_actual_values
                    .insert(entry.key().to_owned(), init);
            }
        }

        if !same_live_target {
            self.rxpdo_values.clear();
        }
        for entry in &prof.pdo.rxpdo {
            let init = entry.default_value.clone().unwrap_or_else(|| json!(0));
            if same_live_target {
                self.rxpdo_values
                    .entry(entry.key().to_owned())
                    .or_insert(init);
            } else {
                self.rxpdo_values.insert(entry.key().to_owned(), init);
            }
        }
        for entry in &prof.pdo.host_commands {
            let init = entry.default_value.clone().unwrap_or_else(|| json!(0));
            self.rxpdo_values
                .entry(entry.key().to_owned())
                .or_insert(init);
        }

        if changed_project {
            self.project_scope_profile = None;
        }
        if !same_live_target
            && self.active_external_scope_profile().is_none()
            && let (Some(base), Some(comp)) = (&prof.base_dir, &prof.companion_scope)
        {
            let comp_path = base.join(comp);
            if comp_path.is_file() {
                self.send_to_rtscope(
                    "scope.configure",
                    json!({ "action": "load_profile", "path": comp_path.display().to_string() }),
                );
            }
        }

        let configured_default_mode = prof
            .sdo
            .iter()
            .find(|e| {
                e.id.as_deref() == Some("sdo.B102")
                    || e.name == "sdo.B102"
                    || e.binding
                        .as_ref()
                        .and_then(|b| b.index.as_deref())
                        .is_some_and(|idx| {
                            idx.eq_ignore_ascii_case("0xB102")
                                || idx.starts_with("0xB102:")
                                || idx.starts_with("0xb102:")
                        })
            })
            .and_then(|e| e.default_value.as_ref())
            .and_then(as_f64)
            .map(|v| v.round() as i64)
            .unwrap_or(0);
        let name = prof.name.clone();
        self.motion_catalog = motion::catalog::Catalog::from_profile(&prof);
        if !same_live_target {
            if configured_default_mode != 0
                && self.motion_catalog.supports_mode(configured_default_mode)
            {
                self.rxpdo_values
                    .insert("mode".into(), json!(configured_default_mode));
            } else if self.motion_catalog.supports_mode(-124) {
                self.rxpdo_values.insert("mode".into(), json!(-124));
            }
            if self.motion_mode() == -124 {
                self.rxpdo_values.insert("target".into(), json!(100.0));
            }
        }
        self.profile = prof;
        self.profile_revision = self.profile_revision.wrapping_add(1);
        self.cached_mailbox_spec = None;
        self.cached_canfd_spec = None;
        self.profile_path = path;
        if changed_project && !same_live_target {
            self.scope_session_dir = None;
            if let Some(previous) = self.device_session.take()
                && self.connected
            {
                match self.begin_records(&json!(previous.sn)) {
                    Ok(()) => self.mark_connected(),
                    Err(e) => {
                        self.last_recording_error = Some(e.clone());
                        self.push_log("error", LogSource::Rtlink, e);
                    }
                }
            }
        }
        let effort_span = self.motion_catalog.effort_span;
        self.gravity.max_effort = effort_span.clamp(0.5, 200.0);
        if !same_live_target {
            self.reset_motion_session();
            self.waveform_running = false;
            self.manual_ramp.stop();
            self.trajectory.running = false;
            self.sync_trajectory_for_mode();
            self.midi.stop();
            if !self.band.playing {
                self.audio.stop();
            }
            self.workflow_states.clear();
            self.apply_prefs_for_loaded_profile(changed_project);
            self.workflow_active_variant.clear();
            self.workflow_scatter.clear();
            self.archive.cancel();
            self.diagnostics.reset();
            self.last_gw_cal_seq = None;
            self.gw_cal_armed = false;
            self.sdo.reset_with_reason("设备配置已切换, 请重新读取参数");
            self.finish_fault_reset(Err("设备配置已切换".into()));
            self.pending_flag_pulses.clear();
            self.pending_ctrl_pulses.clear();
            self.pending_tuning_mask = 0;
            self.pending_tuning_values = [0.0; motion::tuning::SLOT_COUNT];
            self.sync_tuning_pdo_from_sdo();
            self.last_cmd_write_at = None;
            self.last_cmd_signature = 0;
            self.last_diag_poll_at = None;
        } else if !self.trajectory.running {
            self.sync_trajectory_for_mode();
        }
        self.scope_layout = Default::default();
        self.pending_scope_rows.clear();
        self.revision += 1;
        self.push_log(
            "info",
            LogSource::Rtlink,
            format!("已加载设备描述包: {name}"),
        );
    }

    pub(super) fn pcm_stream_addr(&self) -> Option<u32> {
        self.sdo
            .startup_sound
            .get("pcmStreamAddr")
            .and_then(Value::as_u64)
            .map(|v| v as u32)
            .filter(|&a| a != 0)
            .or(self.elf_pcm_stream_addr)
    }

    pub(super) fn apply_preloaded_elf_symbols(&mut self, loaded: PreloadedElfSymbols) {
        self.elf_pcm_stream_addr = loaded.pcm_stream_addr;
        self.elf_symbols = loaded.symbols;
        self.push_log(
            "info",
            LogSource::Rtlink,
            format!(
                "从 {} 解析到 {} 个全局符号",
                loaded.path.display(),
                self.elf_symbols.len()
            ),
        );
        self.revision += 1;
    }

    fn reload_elf_symbols(&mut self, path: &Path) {
        if let Some(loaded) = preload_elf_symbols(path) {
            self.apply_preloaded_elf_symbols(loaded);
        }
    }

    pub fn push_log(
        &mut self,
        level: impl Into<String>,
        source: LogSource,
        message: impl Into<String>,
    ) {
        if self.logs.len() >= 250 {
            self.logs.pop_front();
            self.logs_json.pop_front();
        }
        let (date, timestamp) = format_local_wall_clock();
        let message = message.into();
        let entry = LogEntry {
            time_s: self.started.elapsed().as_secs_f64(),
            date,
            timestamp,
            level: level.into(),
            source: source.as_str().to_owned(),
            message: rt_shared::diagnostics::log_message(&message),
        };
        if let Some(session) = &self.device_session {
            session.record(&entry);
        }
        self.logs_json.push_back(json!(&entry));
        self.logs.push_back(entry);
    }

    pub fn clear_logs(&mut self) {
        self.logs.clear();
        self.logs_json.clear();
    }

    fn current_transport_kind(&self) -> TransportKind {
        match self.transport.as_str() {
            "ethernet" => TransportKind::Ethernet,
            "can" => TransportKind::Can,
            "serial" => TransportKind::Serial,
            _ => TransportKind::Debugger,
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
        matches!(self.transport.as_str(), "debugger" | "virtual")
            && self
                .profile
                .connection
                .mailbox
                .as_ref()
                .is_some_and(|m| m.protocol == "seqlock-v1")
            && self.profile.mailbox_base_address().is_some()
    }

    pub(super) fn cached_mailbox_spec(&mut self) -> Option<Arc<MailboxProtocolSpec>> {
        if let Some((rev, ref cached)) = self.cached_mailbox_spec
            && rev == self.profile_revision
        {
            return cached.clone();
        }
        let spec = self.profile.connection.mailbox.clone().map(Arc::new);
        self.cached_mailbox_spec = Some((self.profile_revision, spec.clone()));
        spec
    }

    pub(super) fn cached_canfd_spec(&mut self) -> Arc<crate::canfd::CanFdProfileSpec> {
        if let Some((rev, ref cached)) = self.cached_canfd_spec
            && rev == self.profile_revision
        {
            return Arc::clone(cached);
        }
        let spec = Arc::new(self.profile.connection.canfd.clone().unwrap_or_default());
        self.cached_canfd_spec = Some((self.profile_revision, Arc::clone(&spec)));
        spec
    }

    pub(super) fn ensure_virtual_device(
        &mut self,
    ) -> Result<Arc<virtual_device::VirtualActuator>, String> {
        let mbox_base = self.profile.mailbox_base_address().unwrap_or(0x2000_0000);
        let params_base = sdo::address(&self.profile).unwrap_or(0x2000_0200);
        let uid_spec = self.profile.uid_spec();
        if let Some(existing) = &self.virtual_device {
            existing.reconfigure(mbox_base, params_base);
            existing.set_uid_mapping(uid_spec.map(|(a, _)| a), uid_spec.map(|(_, n)| n));
            return Ok(Arc::clone(existing));
        }
        let dev = Arc::new(virtual_device::VirtualActuator::new(mbox_base, params_base));
        dev.set_uid_mapping(uid_spec.map(|(a, _)| a), uid_spec.map(|(_, n)| n));
        self.virtual_device = Some(Arc::clone(&dev));
        Ok(dev)
    }

    fn has_canfd_pdo(&self) -> bool {
        self.transport == "can"
            && self.can_protocol == "canfd"
            && self.profile.connection.canfd.is_some()
    }

    pub(super) fn should_skip_background_profile(
        &self,
        raw_prof: &DeviceProfile,
        path: Option<&Path>,
    ) -> bool {
        let first_save_of_unsaved = self.profile.project_unsaved
            && !raw_prof.project_unsaved
            && self.profile.name == raw_prof.name;
        let incoming_dir = raw_prof
            .base_dir
            .as_deref()
            .or_else(|| path.and_then(Path::parent));
        let current_dir = self.profile.base_dir.as_deref();
        if !first_save_of_unsaved
            && current_dir.is_some()
            && normalized_project_dir(current_dir) != normalized_project_dir(incoming_dir)
        {
            return true;
        }
        if self.band.playing || self.ensemble.is_connected() {
            return true;
        }
        if self.connected
            && (self.has_active_or_pending_workflow()
                || self.disable_available()
                || matches!(self.desired_controlword(), 7 | 15)
                || self.pp_setpoint.handshake_active()
                || self.jog_deadline.is_some()
                || self.waveform_running
                || self.manual_ramp.running
                || self.trajectory.running
                || self.gravity_running()
                || self.sysid_running()
                || self.acoustic.running
                || self.midi.playing
                || self.midi.is_live_active()
                || self.audio.is_active()
                || self.audio.mic_active
                || self.sdo.running()
                || self.fault_reset.is_some()
                || !self.pending_flag_pulses.is_empty()
                || !self.pending_ctrl_pulses.is_empty()
                || self.pending_tuning_mask != 0)
        {
            return true;
        }
        false
    }

    pub(super) fn auto_select_ethercat_nic(&mut self) -> bool {
        if !self.ethercat_nic.trim().is_empty() {
            return false;
        }
        let Some(id) = single_ethercat_adapter(&self.network_adapters) else {
            return false;
        };
        self.ethercat_nic = id.to_owned();
        true
    }

    pub(super) fn has_ethercat_pdo(&self) -> bool {
        self.transport == "ethernet"
            && self.ethernet_protocol == "ethercat"
            && !self.ethercat_nic.trim().is_empty()
            && !self.ethercat_pdo_unsupported
    }

    pub(super) fn has_cyclic_pdo_session(&self) -> bool {
        self.has_seqlock_mailbox()
            || self.has_canfd_pdo()
            || self.has_ethercat_pdo()
            || self.fsa_active.is_some()
            || self.canopen_active.is_some()
            || self.external_device.is_some()
    }

    pub(super) fn apply_canfd_adapters(
        &mut self,
        list: Vec<crate::canfd::CanFdAdapterInfo>,
    ) -> usize {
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

    pub(super) fn has_active_canfd_session(&self) -> bool {
        (self.connected && self.transport == "can")
            || self.ensemble.has_active_canfd()
            || crate::canfd::has_open_channels()
    }

    pub fn refresh_canfd_adapters(&mut self) -> usize {
        let list = if self.has_active_canfd_session() {
            crate::canfd::cached_or_active_adapters()
        } else {
            crate::canfd::list_adapters()
        };
        if list.is_empty() && self.has_active_canfd_session() {
            return self.canfd_adapters.len();
        }
        self.apply_canfd_adapters(list)
    }

    pub(in crate::daemon) fn apply_discovered_fsa_devices(
        &mut self,
        list: Vec<crate::transport::ethernet::FsaDiscoveredDevice>,
        quiet: bool,
    ) -> usize {
        let prev_devices = self.ethernet_devices.clone();
        self.ethernet_devices = list
            .iter()
            .map(|d| {
                json!({
                    "value": d.endpoint,
                    "label": d.display_label(),
                    "note": d.version_summary(),
                    "protocol": d.protocol,
                    "firmwareVersion": d.firmware_version,
                    "driverVersion": d.driver_version
                })
            })
            .collect();
        if let Some(matched) = list
            .iter()
            .find(|d| d.endpoint == self.ethernet_host || d.ip == self.ethernet_host)
            .or_else(|| list.first())
        {
            if self.ethernet_host.trim().is_empty() {
                self.ethernet_host = matched.endpoint.clone();
            }
            self.fsa_current_version = matched.version_summary();
        }
        let count = list.len();
        if !quiet || (count > 0 && self.ethernet_devices != prev_devices) {
            self.push_log(
                "info",
                LogSource::Connect,
                format!("以太网执行器扫描完成: 发现 {count} 台在线 FSA 设备"),
            );
        }
        count
    }

    pub fn discover_fsa_ethernet_devices(&mut self) -> usize {
        let filter =
            crate::transport::ethernet::EthernetProtocol::try_parse(&self.ethernet_protocol)
                .filter(|p| p.is_fsa());
        let hint = (!self.ethernet_host.trim().is_empty()).then_some(self.ethernet_host.as_str());
        let list = crate::transport::ethernet::discover_fsa_devices(
            hint,
            filter,
            Duration::from_millis(320),
        );
        self.apply_discovered_fsa_devices(list, false)
    }

    pub fn apply_ota_version_catalog(
        &mut self,
        catalog: crate::transport::ethernet::ota::FsaCloudVersionCatalog,
    ) -> usize {
        let total = catalog.v3_versions.len()
            + catalog.v2_comm_versions.len()
            + catalog.v2_driver_versions.len();
        self.fsa_v3_ota_versions = catalog
            .v3_versions
            .iter()
            .map(|v| json!({ "value": v.value, "label": v.label }))
            .collect();
        if (self.fsa_v3_ota_version.trim().is_empty()
            || !catalog
                .v3_versions
                .iter()
                .any(|v| v.value == self.fsa_v3_ota_version))
            && let Some(first) = catalog.v3_versions.first()
        {
            self.fsa_v3_ota_version = first.value.clone();
        }

        self.fsa_v2_comm_ota_versions = catalog
            .v2_comm_versions
            .iter()
            .map(
                |v| json!({ "value": v.value, "label": v.label, "companion": v.companion_version }),
            )
            .collect();
        if (self.fsa_v2_comm_ota_version.trim().is_empty()
            || !catalog
                .v2_comm_versions
                .iter()
                .any(|v| v.value == self.fsa_v2_comm_ota_version))
            && let Some(first) = catalog.v2_comm_versions.first()
        {
            self.fsa_v2_comm_ota_version = first.value.clone();
        }

        self.fsa_v2_driver_ota_versions = catalog
            .v2_driver_versions
            .iter()
            .map(
                |v| json!({ "value": v.value, "label": v.label, "companion": v.companion_version }),
            )
            .collect();
        if (self.fsa_v2_driver_ota_version.trim().is_empty()
            || !catalog
                .v2_driver_versions
                .iter()
                .any(|v| v.value == self.fsa_v2_driver_ota_version))
            && let Some(first) = catalog.v2_driver_versions.first()
        {
            self.fsa_v2_driver_ota_version = first.value.clone();
        }

        self.push_log(
            "info",
            LogSource::Flash,
            format!(
                "已从云端拉取 OTA 版本列表: FSA v3 {} 个版本, FSA v2 通信芯片 {} 个版本, 驱动芯片 {} 个版本",
                catalog.v3_versions.len(),
                catalog.v2_comm_versions.len(),
                catalog.v2_driver_versions.len()
            ),
        );
        total
    }

    pub fn scan_canfd_bus_disconnected(&mut self) -> Result<usize, String> {
        if self.canfd_adapter.trim().is_empty() {
            self.refresh_canfd_adapters();
        }
        if self.canfd_adapter.trim().is_empty() {
            return Err("未检测到可用的 CAN 适配器, 请检查 USB 连接".into());
        }
        if self.can_protocol == "canopen" {
            let ch = crate::canfd::ZlgCanFdChannel::open_classic(
                &self.canfd_adapter,
                self.canfd_nominal_bps,
                self.canfd_termination,
            )?;
            let label = ch.info.label.clone();
            let nodes = crate::canfd::canopen::scan_canopen_nodes(ch, Some(self.canfd_node_id));
            let count = nodes.len();
            if !nodes.is_empty() {
                self.canfd_nodes = nodes
                    .iter()
                    .map(crate::canfd::canopen::CanopenScannedNode::to_option_json)
                    .collect();
                if !nodes.iter().any(|n| n.node_id == self.canfd_node_id)
                    && let Some(first) = nodes.first()
                {
                    self.canfd_node_id = first.node_id;
                }
            }
            self.push_log(
                "info",
                LogSource::Connect,
                format!(
                    "CANopen 总线扫描完成 ({label} @ {} kbps): 发现 {count} 个在线节点",
                    self.canfd_nominal_bps / 1_000
                ),
            );
            return Ok(count);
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
            LogSource::Connect,
            format!(
                "CAN-FD 总线扫描完成 ({} @ {} / {} Mbps): 发现 {count} 个在线节点",
                ch.info.label,
                self.canfd_nominal_bps / 1_000_000,
                self.canfd_data_bps / 1_000_000
            ),
        );
        Ok(count)
    }

    pub(in crate::daemon) fn scan_canfd_bus_quiet(&mut self) {
        if self.canfd_adapter.trim().is_empty() || self.has_active_canfd_session() {
            return;
        }
        let prev_nodes = self.canfd_nodes.clone();
        if self.can_protocol == "canopen" {
            let Ok(ch) = crate::canfd::ZlgCanFdChannel::open_classic(
                &self.canfd_adapter,
                self.canfd_nominal_bps,
                self.canfd_termination,
            ) else {
                return;
            };
            let label = ch.info.label.clone();
            let nodes = crate::canfd::canopen::scan_canopen_nodes(ch, Some(self.canfd_node_id));
            if !nodes.is_empty() {
                self.canfd_nodes = nodes
                    .iter()
                    .map(crate::canfd::canopen::CanopenScannedNode::to_option_json)
                    .collect();
                if !nodes.iter().any(|n| n.node_id == self.canfd_node_id)
                    && let Some(first) = nodes.first()
                {
                    self.canfd_node_id = first.node_id;
                }
                if self.canfd_nodes != prev_nodes {
                    self.push_log(
                        "info",
                        LogSource::Connect,
                        format!(
                            "CANopen 总线自动扫描完成 ({label} @ {} kbps): 发现 {} 个在线节点",
                            self.canfd_nominal_bps / 1_000,
                            nodes.len()
                        ),
                    );
                }
            }
            return;
        }
        let spec = self.profile.connection.canfd.clone().unwrap_or_default();
        let Ok(mut ch) = crate::canfd::ZlgCanFdChannel::open(
            &self.canfd_adapter,
            self.canfd_nominal_bps,
            self.canfd_data_bps,
            self.canfd_termination,
        ) else {
            return;
        };
        let nodes = ch.scan_online_nodes(spec.sdo_req_cob_base, spec.sdo_resp_cob_base);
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
            if self.canfd_nodes != prev_nodes {
                self.push_log(
                    "info",
                    LogSource::Connect,
                    format!(
                        "CAN-FD 总线自动扫描完成 ({} @ {} / {} Mbps): 发现 {} 个在线节点",
                        ch.info.label,
                        self.canfd_nominal_bps / 1_000_000,
                        self.canfd_data_bps / 1_000_000,
                        nodes.len()
                    ),
                );
            }
        }
    }
}
fn as_f64(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
        .filter(|n| n.is_finite())
}

pub(super) struct PreloadedElfSymbols {
    pub path: PathBuf,
    pub pcm_stream_addr: Option<u32>,
    pub symbols: Vec<(String, u32, String)>,
}

pub(super) fn preload_elf_symbols(path: &Path) -> Option<PreloadedElfSymbols> {
    let table = symbols::load(path).ok()?;
    let pcm_stream_addr = table
        .variables
        .iter()
        .find(|v| v.name == "sound_pcm_stream.magic")
        .map(|v| v.address);
    let symbols = table
        .variables
        .into_iter()
        .take(600)
        .map(|v| (v.name.clone(), v.address, v.scalar.label().to_owned()))
        .collect();
    Some(PreloadedElfSymbols {
        path: path.to_path_buf(),
        pcm_stream_addr,
        symbols,
    })
}

pub(super) fn preload_profile_elf(
    prof: &DeviceProfile,
    profile_path: Option<&Path>,
) -> Option<PreloadedElfSymbols> {
    let elf = prof.connection.elf.as_deref()?;
    let base_dir = prof
        .base_dir
        .as_deref()
        .or_else(|| profile_path.and_then(Path::parent));
    let resolved = base_dir
        .map(|b| b.join(elf))
        .unwrap_or_else(|| PathBuf::from(elf));
    resolved
        .is_file()
        .then(|| preload_elf_symbols(&resolved))
        .flatten()
}

struct HardwareOptions {
    probes: Vec<DebuggerProbeInfo>,
    network: Vec<Value>,
    canfd: Vec<Value>,
    serial: Vec<Value>,
}

impl HardwareOptions {
    fn network_list() -> Vec<Value> {
        ethercat::adapters()
            .unwrap_or_default()
            .into_iter()
            .map(|nic| {
                let label = nic.display_name();
                let note = match nic.link_up {
                    Some(true) => "已连接",
                    Some(false) => "未连接",
                    None => "",
                };
                json!({
                    "value": nic.name,
                    "label": label,
                    "note": note,
                    "hideNoteInTrigger": true
                })
            })
            .collect()
    }
    fn detect() -> Self {
        Self {
            probes: list_debugger_probes(),
            network: Self::network_list(),
            canfd: crate::canfd::list_adapters()
                .iter()
                .map(crate::canfd::CanFdAdapterInfo::to_option_json)
                .collect(),
            serial: crate::serial::list_ports()
                .iter()
                .map(crate::serial::SerialPortInfo::to_option_json)
                .collect(),
        }
    }
    fn apply(self, state: &mut RtlinkDaemonState) {
        if state.detected_probes.is_empty() && state.probe_serials.is_empty() {
            state.apply_debugger_probes(self.probes);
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
            state.auto_select_ethercat_nic();
        }
        if state.serial_ports.is_empty() {
            if state.serial_settings.port.is_empty()
                && let Some(port) = self.serial.first().and_then(|v| v["value"].as_str())
            {
                state.serial_settings.port = port.to_owned();
            }
            state.serial_ports = self.serial;
        }
    }
}

pub(super) fn single_ethercat_adapter(adapters: &[Value]) -> Option<&str> {
    if adapters.len() == 1 {
        return adapters[0]["value"]
            .as_str()
            .map(str::trim)
            .filter(|v| !v.is_empty());
    }
    let connected: Vec<&str> = adapters
        .iter()
        .filter(|a| a["note"].as_str() == Some("已连接"))
        .filter_map(|a| a["value"].as_str().map(str::trim).filter(|v| !v.is_empty()))
        .collect();
    if connected.len() == 1 {
        Some(connected[0])
    } else {
        None
    }
}

fn normalized_project_dir(path: Option<&Path>) -> Option<String> {
    let path = path?;
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let raw = resolved.display().to_string();
    let trimmed = raw
        .trim_start_matches(r"\\?\")
        .trim_end_matches(['\\', '/']);
    #[cfg(windows)]
    {
        Some(trimmed.replace('/', "\\").to_ascii_lowercase())
    }
    #[cfg(not(windows))]
    {
        Some(trimmed.to_owned())
    }
}
