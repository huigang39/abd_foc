use super::*;
use rt_shared::{
    gravity::{GravityIdMode, GravityModel},
    sound::{DrumMode, EQ_MAX_DB, EQ_MIN_DB, SoundAxisMode, SoundEffect, VelocityLinkMode},
};
use serde::{Deserialize, Serialize};

const PREFS_SAVE_THROTTLE: Duration = Duration::from_millis(250);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedSettings {
    #[serde(default)]
    pub global: GlobalPrefs,
    #[serde(default)]
    pub projects: BTreeMap<String, ProjectPrefs>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalPrefs {
    #[serde(default)]
    pub transport: Option<String>,
    #[serde(default)]
    pub realtime_mode: Option<String>,
    #[serde(default)]
    pub debugger_probe: Option<String>,
    #[serde(default)]
    pub debugger_mode: Option<String>,
    #[serde(default)]
    pub flash_overwrite_parameters: Option<bool>,
    #[serde(default)]
    pub flash_clear_calibration: Option<bool>,
    #[serde(default)]
    pub flash_clear_logs: Option<bool>,
    #[serde(default)]
    pub ethernet_protocol: Option<String>,
    #[serde(default)]
    pub ethernet_nic: Option<String>,
    #[serde(default)]
    pub ethernet_slave: Option<u16>,
    #[serde(default)]
    pub ethernet_pdo_profile: Option<String>,
    #[serde(default)]
    pub ethernet_host: Option<String>,
    #[serde(default)]
    pub fsa_v3_ota_version: Option<String>,
    #[serde(default)]
    pub fsa_v2_comm_ota_version: Option<String>,
    #[serde(default)]
    pub fsa_v2_driver_ota_version: Option<String>,
    #[serde(default)]
    pub fsa_ota_file: Option<String>,
    #[serde(default)]
    pub can_protocol: Option<String>,
    #[serde(default)]
    pub can_adapter: Option<String>,
    #[serde(default)]
    pub can_node_id: Option<u8>,
    #[serde(default)]
    pub can_nominal_bps: Option<u32>,
    #[serde(default)]
    pub can_data_bps: Option<u32>,
    #[serde(default)]
    pub can_termination: Option<bool>,
    #[serde(default)]
    pub serial_settings: Option<external_device::ExternalDeviceSettings>,
    #[serde(default)]
    pub sound: Option<SoundPrefs>,
    #[serde(default)]
    pub acoustic_comp_enabled: Option<bool>,
    #[serde(default)]
    pub acoustic_device_id: Option<String>,
    #[serde(default)]
    pub acoustic_sweep: Option<rt_shared::sound::AcousticSweepConfig>,
    #[serde(default)]
    pub acoustic_profiles: BTreeMap<String, rt_shared::sound::AcousticProfile>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundPrefs {
    #[serde(default)]
    pub torque_axis: Option<String>,
    #[serde(default)]
    pub loop_enabled: Option<bool>,
    #[serde(default)]
    pub rate: Option<f64>,
    #[serde(default)]
    pub volume_pct: Option<f64>,
    #[serde(default)]
    pub transpose: Option<i32>,
    #[serde(default)]
    pub bass_db: Option<f64>,
    #[serde(default)]
    pub mid_db: Option<f64>,
    #[serde(default)]
    pub treble_db: Option<f64>,
    #[serde(default)]
    pub effects: Option<Vec<String>>,
    #[serde(default)]
    pub voice_pitch: Option<i8>,
    #[serde(default)]
    pub drum_mode: Option<String>,
    #[serde(default)]
    pub drum_volume_pct: Option<f64>,
    #[serde(default)]
    pub velocity_link: Option<String>,
    #[serde(default)]
    pub velocity_link_bidirectional: Option<bool>,
    #[serde(default)]
    pub velocity_link_max_rad_s: Option<f64>,
    #[serde(default)]
    pub velocity_link_ref_rad_s: Option<f64>,
    #[serde(default)]
    pub mic_gain: Option<f32>,
    #[serde(default)]
    pub mic_noise_gate: Option<bool>,
    #[serde(default)]
    pub live_source: Option<String>,
    #[serde(default)]
    pub live_device_id: Option<String>,
    #[serde(default)]
    pub record_device_id: Option<String>,
    #[serde(default)]
    pub last_media_kind: Option<String>,
    #[serde(default)]
    pub last_media_path: Option<String>,
    #[serde(default)]
    pub track_index: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaveChannelPrefs {
    pub shape: String,
    pub amplitude: f64,
    pub offset: f64,
    pub frequency_hz: f64,
    pub duty_pct: f64,
    pub phase_deg: f64,
}

impl WaveChannelPrefs {
    fn from_channel(ch: &ParametricWaveChannel) -> Self {
        Self {
            shape: ch.shape.clone(),
            amplitude: ch.amplitude,
            offset: ch.offset,
            frequency_hz: ch.frequency_hz,
            duty_pct: ch.duty_pct,
            phase_deg: ch.phase_deg,
        }
    }

    fn apply_to(&self, ch: &mut ParametricWaveChannel, is_feedforward: bool) {
        let was_none = self.shape.trim().eq_ignore_ascii_case("none");
        ch.shape = ParametricWaveChannel::normalize_shape(&self.shape).to_owned();
        if was_none && is_feedforward {
            ch.amplitude = 0.0;
        } else if self.amplitude.is_finite() {
            ch.amplitude = self.amplitude.max(0.0);
        }
        if self.offset.is_finite() {
            ch.offset = self.offset;
        }
        if self.frequency_hz.is_finite() {
            ch.frequency_hz = self.frequency_hz.clamp(0.01, 500.0);
        }
        if self.duty_pct.is_finite() {
            ch.duty_pct = self.duty_pct.clamp(0.0, 100.0);
        }
        if self.phase_deg.is_finite() {
            ch.phase_deg = self.phase_deg.clamp(-360.0, 360.0);
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaveformsPrefs {
    #[serde(default)]
    pub target: Option<WaveChannelPrefs>,
    #[serde(default)]
    pub velocity_ff: Option<WaveChannelPrefs>,
    #[serde(default)]
    pub torque_ff: Option<WaveChannelPrefs>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GravityPrefs {
    #[serde(default)]
    pub id_mode: Option<String>,
    #[serde(default)]
    pub reference_rad: Option<f64>,
    #[serde(default)]
    pub swing_deg: Option<f64>,
    #[serde(default)]
    pub ramp_velocity_rad_s: Option<f64>,
    #[serde(default)]
    pub hold_seconds: Option<f64>,
    #[serde(default)]
    pub damping: Option<f64>,
    #[serde(default)]
    pub max_effort: Option<f64>,
    #[serde(default)]
    pub sin_coeff: Option<f64>,
    #[serde(default)]
    pub cos_coeff: Option<f64>,
    #[serde(default)]
    pub model: Option<GravityModel>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectPrefs {
    #[serde(default)]
    pub transport: Option<String>,
    #[serde(default)]
    pub debugger_device: Option<String>,
    #[serde(default)]
    pub debugger_interface: Option<String>,
    #[serde(default)]
    pub debugger_mode: Option<String>,
    #[serde(default)]
    pub debugger_speed_khz: Option<u32>,
    #[serde(default)]
    pub sample_hz: Option<f64>,
    #[serde(default)]
    pub elf_path: Option<String>,
    #[serde(default)]
    pub firmware_file: Option<String>,
    #[serde(default)]
    pub sound_amplitude_a: Option<f64>,
    #[serde(default)]
    pub command_shaft: Option<motion::CommandShaft>,
    #[serde(default)]
    pub waveforms: Option<WaveformsPrefs>,
    #[serde(default)]
    pub trajectory: Option<motion::trajectory::TrajectoryPrefs>,
    #[serde(default)]
    pub gravity: Option<GravityPrefs>,
    #[serde(default)]
    pub sysid: Option<rt_shared::sysid::SysIdConfig>,
}

impl PersistedSettings {
    pub fn load_from(path: &Path) -> Self {
        fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let Ok(bytes) = serde_json::to_vec_pretty(self) else {
            return;
        };
        let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
        if fs::write(&tmp, &bytes).is_ok() {
            if fs::rename(&tmp, path).is_err() {
                let _ = fs::remove_file(&tmp);
                let _ = fs::write(path, &bytes);
            }
        } else {
            let _ = fs::write(path, &bytes);
        }
    }
}

pub(super) fn default_prefs_path() -> Option<PathBuf> {
    if let Some(override_path) = std::env::var_os("RTLINK_PREFS_PATH") {
        let p = PathBuf::from(override_path);
        if !p.as_os_str().is_empty() {
            return Some(p);
        }
    }
    if cfg!(test) {
        return None;
    }
    if std::env::var_os("RTLINK_VIRTUAL")
        .is_some_and(|v| matches!(v.to_str(), Some("1" | "true" | "yes")))
    {
        return None;
    }
    let base = if cfg!(target_os = "macos") {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .map(|h| h.join("Library").join("Application Support"))
    } else if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA")
            .or_else(|| std::env::var_os("APPDATA"))
            .map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .map(|h| h.join(".config"))
            })
    };
    Some(
        base.unwrap_or_else(std::env::temp_dir)
            .join("rtstudio")
            .join("rtlink_settings.json"),
    )
}

fn active_effect_names(mask: u16) -> Vec<String> {
    rt_shared::sound::tone::ToneSettings {
        effects_mask: mask,
        ..Default::default()
    }
    .active_effect_names()
    .into_iter()
    .map(str::to_owned)
    .collect()
}

fn normalize_jlink_mode(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "hss" => "hss",
        "rtt" => "rtt",
        "rtt-plus" | "rtt_plus" => "rtt-plus",
        _ => "dmr",
    }
}

fn normalize_interface(raw: &str) -> &'static str {
    if raw.trim().eq_ignore_ascii_case("jtag") {
        "jtag"
    } else {
        "swd"
    }
}

fn transport_allowed_for_profile(transport: &str, _prof: &DeviceProfile) -> bool {
    matches!(
        transport,
        "debugger" | "ethernet" | "can" | "serial" | "virtual"
    )
}

impl RtlinkDaemonState {
    pub(super) fn current_project_prefs_key(&self) -> Option<String> {
        if let Some(dir) = normalized_project_dir(self.profile.base_dir.as_deref()) {
            return Some(dir);
        }
        if let Some(path) = self.profile_path.as_deref()
            && let Some(dir) = normalized_project_dir(path.parent())
        {
            return Some(dir);
        }
        let name = self.profile.name.trim();
        if !name.is_empty() && name != "未加载设备描述包" {
            return Some(format!("name:{name}"));
        }
        None
    }

    pub(super) fn load_and_apply_global_prefs(&mut self) {
        let Some(path) = self.prefs_path.clone() else {
            return;
        };
        self.prefs = PersistedSettings::load_from(&path);
        let global = self.prefs.global.clone();
        self.apply_global_prefs(&global, true);
    }

    fn apply_global_prefs(&mut self, g: &GlobalPrefs, load_media: bool) {
        if let Some(rt) = g.realtime_mode.as_deref() {
            let parsed = realtime::RealtimeMode::parse(rt);
            self.realtime_mode = if !cfg!(test)
                && parsed == realtime::RealtimeMode::Extreme
                && !realtime::is_process_elevated()
                && std::env::var_os("RTLINK_KEEP_EXTREME").is_none()
            {
                realtime::RealtimeMode::HighPerformance
            } else {
                parsed
            };
            if self.realtime_mode == realtime::RealtimeMode::Normal {
                self.realtime_core = None;
            }
        }
        if !self.connected
            && let Some(t) = g.transport.as_deref()
            && matches!(t, "debugger" | "ethernet" | "can" | "serial" | "virtual")
        {
            self.transport = t.to_owned();
            self.transport_user_set = true;
        }
        if let Some(p) = g.debugger_probe.as_deref()
            && !p.trim().is_empty()
        {
            self.jlink_probe = p.trim().to_owned();
            self.jlink_probe_user_set = self.jlink_probe != "auto";
        }
        if let Some(m) = g.debugger_mode.as_deref() {
            self.jlink_mode = normalize_jlink_mode(m).to_owned();
        }
        if let Some(v) = g.flash_overwrite_parameters {
            self.flash_overwrite_parameters = v;
        }
        if let Some(v) = g.flash_clear_calibration {
            self.flash_clear_calibration = v;
        }
        if let Some(v) = g.flash_clear_logs {
            self.flash_clear_logs = v;
        }
        if let Some(proto) = g.ethernet_protocol.as_deref() {
            self.ethernet_protocol = crate::ethernet::EthernetProtocol::parse(proto)
                .as_str()
                .to_owned();
        }
        if let Some(nic) = g.ethernet_nic.as_deref()
            && !nic.trim().is_empty()
        {
            self.ethercat_nic = nic.to_owned();
        }
        if let Some(slv) = g.ethernet_slave
            && (1..=255).contains(&slv)
        {
            self.ethercat_slave = slv;
        }
        if let Some(pdo) = g.ethernet_pdo_profile.as_deref() {
            self.ethercat_pdo_profile = match pdo.trim().to_ascii_lowercase().as_str() {
                "standard" => "standard",
                "compact" => "compact",
                "full" => "full",
                "slave" => "slave",
                _ => "auto",
            }
            .to_owned();
        }
        if let Some(host) = g.ethernet_host.as_deref()
            && !host.trim().is_empty()
        {
            self.ethernet_host = host.trim().to_owned();
        }
        if let Some(v) = g.fsa_v3_ota_version.as_deref() {
            self.fsa_v3_ota_version = v.trim().to_owned();
        }
        if let Some(v) = g.fsa_v2_comm_ota_version.as_deref() {
            self.fsa_v2_comm_ota_version = v.trim().to_owned();
        }
        if let Some(v) = g.fsa_v2_driver_ota_version.as_deref() {
            self.fsa_v2_driver_ota_version = v.trim().to_owned();
        }
        if let Some(v) = g.fsa_ota_file.as_deref() {
            self.fsa_ota_file = v.trim().to_owned();
        }
        if let Some(proto) = g.can_protocol.as_deref() {
            self.can_protocol = crate::transport::canfd::CanProtocol::parse(proto)
                .as_str()
                .to_owned();
        }
        if let Some(adp) = g.can_adapter.as_deref()
            && !adp.trim().is_empty()
        {
            self.canfd_adapter = adp.to_owned();
        }
        if let Some(nid) = g.can_node_id {
            let max_nid = if self.can_protocol == "canopen" {
                127
            } else {
                31
            };
            self.canfd_node_id = nid.clamp(1, max_nid);
        }
        if let Some(nom) = g.can_nominal_bps {
            let min_nom = if self.can_protocol == "canopen" {
                10_000
            } else {
                250_000
            };
            self.canfd_nominal_bps = nom.clamp(min_nom, 1_000_000);
        }
        if let Some(dat) = g.can_data_bps {
            self.canfd_data_bps = dat.clamp(1_000_000, 8_000_000);
        }
        if let Some(term) = g.can_termination {
            self.canfd_termination = term;
        }
        if let Some(serial) = &g.serial_settings {
            self.serial_settings = serial.clone();
            if !self.connected && self.transport == "serial" {
                self.external_diagnostic_profile =
                    Some(external_device::preview_for(&self.serial_settings).diagnostic_profile);
            }
        }
        if let Some(sound) = &g.sound {
            self.apply_sound_prefs(sound, load_media);
        }
        self.apply_global_acoustic_prefs();
    }

    fn apply_sound_prefs(&mut self, s: &SoundPrefs, load_media: bool) {
        if load_media {
            match s.last_media_kind.as_deref() {
                Some("midi") => {
                    if let Some(p) = s
                        .last_media_path
                        .as_deref()
                        .filter(|p| !p.trim().is_empty())
                        && Path::new(p).is_file()
                    {
                        let _ = self.midi.load_path(Path::new(p));
                        if let Some(ti) = s.track_index {
                            self.midi.track_index =
                                ti.min(self.midi.song.tracks.len().saturating_sub(1));
                        }
                    }
                }
                Some("audio") => {
                    if let Some(p) = s
                        .last_media_path
                        .as_deref()
                        .filter(|p| !p.trim().is_empty())
                        && Path::new(p).is_file()
                        && let Ok(track) = rt_shared::sound::decode_audio_file(Path::new(p))
                    {
                        self.audio.load_track(track);
                    }
                }
                Some("demo") => {
                    self.midi.load_demo();
                }
                _ => {}
            }
        }
        if let Some(ax) = s.torque_axis.as_deref().and_then(SoundAxisMode::parse) {
            self.midi.set_params(&json!({ "torqueAxis": ax.as_str() }));
        }
        if let Some(lp) = s.loop_enabled {
            self.midi.loop_enabled = lp;
        }
        if let Some(r) = s.rate.filter(|v| v.is_finite()) {
            let next = r.clamp(0.25, 4.0);
            self.midi.rate = next;
            self.midi.effective_rate = next;
        }
        if let Some(v) = s.volume_pct.filter(|v| v.is_finite()) {
            self.midi.volume = (v / 100.0).clamp(0.0, 1.0);
        }
        if let Some(tr) = s.transpose {
            self.midi.transpose = tr.clamp(-24, 24);
        }
        if let Some(v) = s.bass_db.filter(|v| v.is_finite()) {
            self.midi.tone.bass_db = v.clamp(EQ_MIN_DB, EQ_MAX_DB);
        }
        if let Some(v) = s.mid_db.filter(|v| v.is_finite()) {
            self.midi.tone.mid_db = v.clamp(EQ_MIN_DB, EQ_MAX_DB);
        }
        if let Some(v) = s.treble_db.filter(|v| v.is_finite()) {
            self.midi.tone.treble_db = v.clamp(EQ_MIN_DB, EQ_MAX_DB);
        }
        if let Some(effects) = &s.effects {
            let mut mask = 0u16;
            for name in effects {
                if let Some(fx) = SoundEffect::parse(name) {
                    mask |= fx.bit();
                }
            }
            self.midi.tone.effects_mask = mask;
        }
        if let Some(vp) = s.voice_pitch {
            self.midi.tone.voice_pitch_st = vp.clamp(
                rt_shared::sound::VOICE_PITCH_MIN_ST,
                rt_shared::sound::VOICE_PITCH_MAX_ST,
            );
        }
        if let Some(dm) = s.drum_mode.as_deref().and_then(DrumMode::parse) {
            self.midi.set_drum_mode(dm);
        }
        if let Some(dv) = s.drum_volume_pct.filter(|v| v.is_finite()) {
            self.midi.drum_volume = (dv / 100.0).clamp(0.0, 1.0);
        }
        if let Some(vl) = s.velocity_link.as_deref().and_then(VelocityLinkMode::parse) {
            self.midi.set_velocity_link(vl);
        }
        if let Some(bi) = s.velocity_link_bidirectional {
            self.midi.velocity_link_bidirectional = bi;
        }
        if let Some(v) = s.velocity_link_max_rad_s.filter(|v| v.is_finite()) {
            self.midi.velocity_link_max_rad_s = v.clamp(0.1, 20.0);
        }
        if let Some(v) = s.velocity_link_ref_rad_s.filter(|v| v.is_finite()) {
            self.midi.velocity_link_ref_rad_s = v.clamp(0.1, 20.0);
        }
        self.midi.mark_tone_dirty();
        self.midi.auto_tune_track();
        self.midi.rebuild_drums();
        self.audio.set_tone(self.midi.tone);
        let source = s
            .live_source
            .as_deref()
            .map(mic_capture::AudioSourceKind::parse);
        let gain = s.mic_gain.filter(|v| v.is_finite());
        let dev = s.live_device_id.clone();
        let _ = self
            .audio
            .set_mic_params(gain, s.mic_noise_gate, source, dev);
        if let Some(rec) = s.record_device_id.as_deref() {
            self.audio.record_device_id = rec.to_owned();
        }
        self.midi.playing = false;
        self.midi.paused = false;
        self.audio.playing = false;
        self.audio.paused = false;
        self.audio.mic_active = false;
    }

    pub(super) fn apply_global_acoustic_prefs(&mut self) {
        if let Some(cfg) = self.prefs.global.acoustic_sweep {
            self.acoustic.config = cfg.clamped();
        }
        if let Some(dev) = self.prefs.global.acoustic_device_id.as_deref() {
            self.acoustic.device_id = dev.to_owned();
        }
        self.acoustic.saved_profiles = self.prefs.global.acoustic_profiles.clone();
        self.acoustic.comp_enabled = self.prefs.global.acoustic_comp_enabled.unwrap_or(false);
        self.sync_active_acoustic_profile();
        if self.acoustic.active_profile.is_none() {
            self.acoustic.comp_enabled = false;
        }
        self.sync_acoustic_comp_to_audio();
    }

    pub(super) fn apply_prefs_for_loaded_profile(&mut self, changed_project: bool) {
        if self.prefs_path.is_none() {
            return;
        }
        if changed_project {
            self.wave_target = ParametricWaveChannel {
                shape: "sine".into(),
                amplitude: 1.0,
                ..ParametricWaveChannel::default()
            };
            self.wave_vel_ff = ParametricWaveChannel::default();
            self.wave_trq_ff = ParametricWaveChannel::default();
            self.waveform_running = false;
            self.command_shaft = motion::CommandShaft::Output;
            self.manual_ramp.reset();
            self.trajectory = motion::trajectory::TrajectoryRuntime::default();
            self.gravity = rt_shared::gravity::GravityRuntime::default();
            self.sysid = rt_shared::sysid::SysIdRuntime::new();
            self.midi.amplitude_a = 1.0;
        }

        let global = self.prefs.global.clone();
        if let Some(m) = global.debugger_mode.as_deref() {
            self.jlink_mode = normalize_jlink_mode(m).to_owned();
        }
        if let Some(proto) = global.can_protocol.as_deref() {
            self.can_protocol = crate::transport::canfd::CanProtocol::parse(proto)
                .as_str()
                .to_owned();
        }
        if let Some(nid) = global.can_node_id {
            let max_nid = if self.can_protocol == "canopen" {
                127
            } else {
                31
            };
            self.canfd_node_id = nid.clamp(1, max_nid);
        }
        if let Some(nom) = global.can_nominal_bps {
            let min_nom = if self.can_protocol == "canopen" {
                10_000
            } else {
                250_000
            };
            self.canfd_nominal_bps = nom.clamp(min_nom, 1_000_000);
        }
        if let Some(dat) = global.can_data_bps {
            self.canfd_data_bps = dat.clamp(1_000_000, 8_000_000);
        }
        if let Some(term) = global.can_termination {
            self.canfd_termination = term;
        }
        if !self.connected
            && let Some(t) = global.transport.as_deref()
            && transport_allowed_for_profile(t, &self.profile)
        {
            self.transport = t.to_owned();
            self.transport_user_set = true;
        }

        let Some(key) = self.current_project_prefs_key() else {
            return;
        };
        let Some(proj) = self.prefs.projects.get(&key).cloned() else {
            return;
        };

        if !self.connected
            && let Some(t) = proj.transport.as_deref()
            && transport_allowed_for_profile(t, &self.profile)
        {
            self.transport = t.to_owned();
            self.transport_user_set = true;
            if self.transport == "serial" {
                self.external_diagnostic_profile =
                    Some(external_device::preview_for(&self.serial_settings).diagnostic_profile);
                self.sync_scope_profile();
            } else {
                self.external_diagnostic_profile = None;
            }
        }
        if let Some(dev) = proj.debugger_device.as_deref()
            && !dev.trim().is_empty()
        {
            self.jlink_device = dev.to_owned();
        }
        if let Some(iface) = proj.debugger_interface.as_deref() {
            self.jlink_interface = normalize_interface(iface).to_owned();
        }
        if let Some(mode) = proj.debugger_mode.as_deref() {
            self.jlink_mode = normalize_jlink_mode(mode).to_owned();
        }
        if let Some(spd) = proj.debugger_speed_khz {
            self.jlink_speed_khz = spd.clamp(100, 50_000);
            self.jlink_speed_user_set = true;
        }
        if let Some(hz) = proj.sample_hz.filter(|v| v.is_finite() && *v > 0.0) {
            self.configured_sample_hz = hz.clamp(1.0, 50_000.0);
        }
        if let Some(elf) = proj.elf_path.as_deref()
            && !elf.trim().is_empty()
            && Path::new(elf).is_file()
        {
            self.elf_path = elf.to_owned();
            self.reload_elf_symbols(Path::new(elf));
        }
        if let Some(fw) = proj.firmware_file.as_deref()
            && !fw.trim().is_empty()
            && Path::new(fw).is_file()
        {
            self.firmware_file = fw.to_owned();
        }
        if let Some(amp) = proj.sound_amplitude_a.filter(|v| v.is_finite()) {
            let max_a = self.midi_current_limit_a().clamp(0.05, 30.0);
            self.midi.amplitude_a = amp.clamp(0.05, max_a);
            self.midi.settings_dirty = true;
        }
        if let Some(shaft) = proj.command_shaft {
            self.command_shaft = shaft;
        }
        if let Some(waves) = &proj.waveforms {
            if let Some(ch) = &waves.target {
                ch.apply_to(&mut self.wave_target, false);
            }
            if let Some(ch) = &waves.velocity_ff {
                ch.apply_to(&mut self.wave_vel_ff, true);
            }
            if let Some(ch) = &waves.torque_ff {
                ch.apply_to(&mut self.wave_trq_ff, true);
            }
            self.waveform_running = false;
        }
        if let Some(traj) = &proj.trajectory {
            let mode_spec = self.current_trajectory_mode_spec();
            self.trajectory.apply_prefs(traj, mode_spec);
        }
        if let Some(grav) = &proj.gravity {
            if let Some(m) = grav.id_mode.as_deref().and_then(GravityIdMode::parse) {
                self.gravity.mode = m;
            }
            if let Some(v) = grav.reference_rad.filter(|v| v.is_finite()) {
                self.gravity.reference_rad = Some(v);
            }
            if let Some(v) = grav.swing_deg.filter(|v| v.is_finite()) {
                self.gravity.swing_deg = v.clamp(10.0, 150.0);
            }
            if let Some(v) = grav.ramp_velocity_rad_s.filter(|v| v.is_finite()) {
                self.gravity.ramp_velocity_rad_s = v.clamp(0.05, 1.5);
            }
            if let Some(v) = grav.hold_seconds.filter(|v| v.is_finite()) {
                self.gravity.hold_s = v.clamp(0.5, 5.0);
            }
            if let Some(v) = grav.damping.filter(|v| v.is_finite()) {
                self.gravity.damping = v.clamp(0.0, 20.0);
            }
            if let Some(v) = grav.max_effort.filter(|v| v.is_finite()) {
                self.gravity.max_effort = v.clamp(0.1, 300.0);
            }
            if let Some(v) = grav.sin_coeff.filter(|v| v.is_finite()) {
                self.gravity.manual_sin = v.clamp(-300.0, 300.0);
            }
            if let Some(v) = grav.cos_coeff.filter(|v| v.is_finite()) {
                self.gravity.manual_cos = v.clamp(-300.0, 300.0);
            }
            if let Some(m) = grav.model.filter(|m| m.is_valid()) {
                self.gravity.model = Some(m);
            }
            self.gravity.stop();
        }
        if let Some(mut cfg) = proj.sysid.clone() {
            cfg.sanitize();
            self.sysid.config = cfg;
            self.sysid.stop(None);
        }
    }

    pub(super) fn record_device_configure_prefs(&mut self, params: &Value) {
        if self.prefs_path.is_none() {
            return;
        }
        let proj_key = self.current_project_prefs_key();
        if params.get("transport").is_some() {
            self.prefs.global.transport = Some(self.transport.clone());
            if let Some(key) = &proj_key {
                self.prefs
                    .projects
                    .entry(key.clone())
                    .or_default()
                    .transport = Some(self.transport.clone());
            }
        }
        if params.get("realtimeMode").is_some() {
            self.prefs.global.realtime_mode = Some(self.realtime_mode.as_str().to_owned());
        }
        if params.get("debuggerProbe").is_some() {
            self.prefs.global.debugger_probe = Some(self.jlink_probe.clone());
        }
        if params.get("debuggerDevice").is_some()
            && !self.jlink_device.trim().is_empty()
            && let Some(key) = &proj_key
        {
            self.prefs
                .projects
                .entry(key.clone())
                .or_default()
                .debugger_device = Some(self.jlink_device.clone());
        }
        if params.get("debuggerInterface").is_some()
            && let Some(key) = &proj_key
        {
            self.prefs
                .projects
                .entry(key.clone())
                .or_default()
                .debugger_interface = Some(self.jlink_interface.clone());
        }
        if params.get("debuggerMode").is_some() {
            self.prefs.global.debugger_mode = Some(self.jlink_mode.clone());
            if let Some(key) = &proj_key {
                self.prefs
                    .projects
                    .entry(key.clone())
                    .or_default()
                    .debugger_mode = Some(self.jlink_mode.clone());
            }
        }
        if params.get("debuggerSpeedKhz").is_some()
            && let Some(key) = &proj_key
        {
            self.prefs
                .projects
                .entry(key.clone())
                .or_default()
                .debugger_speed_khz = Some(self.jlink_speed_khz);
        }
        if params.get("sampleHz").is_some()
            && let Some(key) = &proj_key
        {
            self.prefs
                .projects
                .entry(key.clone())
                .or_default()
                .sample_hz = Some(self.configured_sample_hz);
        }
        if params.get("elfPath").is_some()
            && let Some(key) = &proj_key
        {
            self.prefs.projects.entry(key.clone()).or_default().elf_path =
                Some(self.elf_path.clone());
        }
        if params.get("firmwareFile").is_some()
            && let Some(key) = &proj_key
        {
            self.prefs
                .projects
                .entry(key.clone())
                .or_default()
                .firmware_file = Some(self.firmware_file.clone());
        }
        if params.get("flashOptions").is_some()
            || params.get("flashOverwriteParameters").is_some()
            || params.get("flashClearCalibration").is_some()
            || params.get("flashClearLogs").is_some()
        {
            self.prefs.global.flash_overwrite_parameters = Some(self.flash_overwrite_parameters);
            self.prefs.global.flash_clear_calibration = Some(self.flash_clear_calibration);
            self.prefs.global.flash_clear_logs = Some(self.flash_clear_logs);
        }
        if params.get("ethernetProtocol").is_some() {
            self.prefs.global.ethernet_protocol = Some(self.ethernet_protocol.clone());
        }
        if params.get("ethernetNic").is_some() {
            self.prefs.global.ethernet_nic = Some(self.ethercat_nic.clone());
        }
        if params.get("ethernetSlave").is_some() {
            self.prefs.global.ethernet_slave = Some(self.ethercat_slave);
        }
        if params.get("ethernetPdoProfile").is_some() {
            self.prefs.global.ethernet_pdo_profile = Some(self.ethercat_pdo_profile.clone());
        }
        if params.get("ethernetHost").is_some() {
            self.prefs.global.ethernet_host =
                (!self.ethernet_host.trim().is_empty()).then(|| self.ethernet_host.clone());
        }
        if params.get("fsaV3OtaVersion").is_some() {
            self.prefs.global.fsa_v3_ota_version = Some(self.fsa_v3_ota_version.clone());
        }
        if params.get("fsaV2CommOtaVersion").is_some() {
            self.prefs.global.fsa_v2_comm_ota_version = Some(self.fsa_v2_comm_ota_version.clone());
        }
        if params.get("fsaV2DriverOtaVersion").is_some() {
            self.prefs.global.fsa_v2_driver_ota_version =
                Some(self.fsa_v2_driver_ota_version.clone());
        }
        if params.get("fsaOtaFile").is_some() {
            self.prefs.global.fsa_ota_file = Some(self.fsa_ota_file.clone());
        }
        if params.get("canProtocol").is_some() {
            self.prefs.global.can_protocol = Some(self.can_protocol.clone());
        }
        if params.get("canAdapter").is_some() {
            self.prefs.global.can_adapter = Some(self.canfd_adapter.clone());
        }
        if params.get("canNodeId").is_some() {
            self.prefs.global.can_node_id = Some(self.canfd_node_id);
        }
        if params.get("canNominalBitrate").is_some() {
            self.prefs.global.can_nominal_bps = Some(self.canfd_nominal_bps);
        }
        if params.get("canDataBitrate").is_some() {
            self.prefs.global.can_data_bps = Some(self.canfd_data_bps);
        }
        if params.get("canTermination").is_some() {
            self.prefs.global.can_termination = Some(self.canfd_termination);
        }
        if [
            "serialDevice",
            "serialPort",
            "serialBaudRate",
            "serialDataBits",
            "serialParity",
            "serialStopBits",
            "serialAddress",
        ]
        .iter()
        .any(|k| params.get(*k).is_some())
        {
            self.prefs.global.serial_settings = Some(self.serial_settings.clone());
        }
        self.save_prefs(false);
    }

    pub(super) fn record_sound_prefs(
        &mut self,
        params: Option<&Value>,
        media: Option<(&str, Option<&str>)>,
        throttled: bool,
    ) {
        if self.prefs_path.is_none() {
            return;
        }
        let sound = self
            .prefs
            .global
            .sound
            .get_or_insert_with(SoundPrefs::default);
        sound.torque_axis = Some(self.midi.axis_mode.as_str().to_owned());
        sound.loop_enabled = Some(self.midi.loop_enabled);
        sound.rate = Some(self.midi.rate);
        sound.volume_pct = Some((self.midi.volume * 100.0).round());
        sound.transpose = Some(self.midi.transpose);
        sound.bass_db = Some(self.midi.tone.bass_db);
        sound.mid_db = Some(self.midi.tone.mid_db);
        sound.treble_db = Some(self.midi.tone.treble_db);
        sound.effects = Some(active_effect_names(self.midi.tone.effects_mask));
        sound.voice_pitch = Some(self.midi.tone.voice_pitch_st);
        sound.drum_mode = Some(self.midi.drum_mode.as_str().to_owned());
        sound.drum_volume_pct = Some((self.midi.drum_volume * 100.0).round());
        sound.velocity_link = Some(self.midi.velocity_link.as_str().to_owned());
        sound.velocity_link_bidirectional = Some(self.midi.velocity_link_bidirectional);
        sound.velocity_link_max_rad_s = Some(self.midi.velocity_link_max_rad_s);
        sound.velocity_link_ref_rad_s = Some(self.midi.velocity_link_ref_rad_s);
        sound.track_index = Some(self.midi.track_index);
        if let Some((kind, path)) = media {
            sound.last_media_kind = Some(kind.to_owned());
            sound.last_media_path = path.map(str::to_owned);
        }
        if params.is_some_and(|p| p.get("amplitudeA").is_some())
            && let Some(key) = self.current_project_prefs_key()
        {
            self.prefs
                .projects
                .entry(key)
                .or_default()
                .sound_amplitude_a = Some(self.midi.amplitude_a);
        }
        self.save_prefs(throttled);
    }

    pub(super) fn record_audio_mic_prefs(&mut self, throttled: bool) {
        if self.prefs_path.is_none() {
            return;
        }
        let sound = self
            .prefs
            .global
            .sound
            .get_or_insert_with(SoundPrefs::default);
        sound.mic_gain = Some(self.audio.mic_gain);
        sound.mic_noise_gate = Some(self.audio.mic_noise_gate);
        sound.live_source = Some(self.audio.live_source.as_str().to_owned());
        sound.live_device_id = Some(self.audio.live_device_id.clone());
        sound.record_device_id = Some(self.audio.record_device_id.clone());
        self.save_prefs(throttled);
    }

    pub(super) fn record_acoustic_prefs(&mut self, throttled: bool) {
        if self.prefs_path.is_none() {
            return;
        }
        self.prefs.global.acoustic_comp_enabled = Some(self.acoustic.comp_enabled);
        self.prefs.global.acoustic_device_id = Some(self.acoustic.device_id.clone());
        self.prefs.global.acoustic_sweep = Some(self.acoustic.config);
        self.prefs.global.acoustic_profiles = self.acoustic.saved_profiles.clone();
        self.save_prefs(throttled);
    }

    pub(super) fn record_command_shaft_prefs(&mut self) {
        if self.prefs_path.is_none() {
            return;
        }
        let Some(key) = self.current_project_prefs_key() else {
            return;
        };
        let entry = self.prefs.projects.entry(key).or_default();
        entry.command_shaft = Some(self.command_shaft);
        entry.waveforms = Some(WaveformsPrefs {
            target: Some(WaveChannelPrefs::from_channel(&self.wave_target)),
            velocity_ff: Some(WaveChannelPrefs::from_channel(&self.wave_vel_ff)),
            torque_ff: Some(WaveChannelPrefs::from_channel(&self.wave_trq_ff)),
        });
        entry.trajectory = Some(self.trajectory.to_prefs());
        self.save_prefs(false);
    }

    pub(super) fn record_waveform_prefs(&mut self) {
        if self.prefs_path.is_none() {
            return;
        }
        let Some(key) = self.current_project_prefs_key() else {
            return;
        };
        let entry = self.prefs.projects.entry(key).or_default();
        entry.command_shaft = Some(self.command_shaft);
        entry.waveforms = Some(WaveformsPrefs {
            target: Some(WaveChannelPrefs::from_channel(&self.wave_target)),
            velocity_ff: Some(WaveChannelPrefs::from_channel(&self.wave_vel_ff)),
            torque_ff: Some(WaveChannelPrefs::from_channel(&self.wave_trq_ff)),
        });
        self.save_prefs(false);
    }

    pub(super) fn record_trajectory_prefs(&mut self) {
        if self.prefs_path.is_none() {
            return;
        }
        let Some(key) = self.current_project_prefs_key() else {
            return;
        };
        let entry = self.prefs.projects.entry(key).or_default();
        entry.command_shaft = Some(self.command_shaft);
        entry.trajectory = Some(self.trajectory.to_prefs());
        self.save_prefs(false);
    }

    pub(super) fn record_gravity_prefs(&mut self, throttled: bool) {
        if self.prefs_path.is_none() {
            return;
        }
        let Some(key) = self.current_project_prefs_key() else {
            return;
        };
        self.prefs.projects.entry(key).or_default().gravity = Some(GravityPrefs {
            id_mode: Some(self.gravity.mode.as_str().to_owned()),
            reference_rad: self.gravity.reference_rad,
            swing_deg: Some(self.gravity.swing_deg),
            ramp_velocity_rad_s: Some(self.gravity.ramp_velocity_rad_s),
            hold_seconds: Some(self.gravity.hold_s),
            damping: Some(self.gravity.damping),
            max_effort: Some(self.gravity.max_effort),
            sin_coeff: Some(self.gravity.manual_sin),
            cos_coeff: Some(self.gravity.manual_cos),
            model: self.gravity.model,
        });
        self.save_prefs(throttled);
    }

    pub(super) fn record_sysid_prefs(&mut self, throttled: bool) {
        if self.prefs_path.is_none() {
            return;
        }
        let Some(key) = self.current_project_prefs_key() else {
            return;
        };
        self.prefs.projects.entry(key).or_default().sysid = Some(self.sysid.config.clone());
        self.save_prefs(throttled);
    }

    pub(super) fn save_prefs(&mut self, throttled: bool) {
        let Some(path) = self.prefs_path.clone() else {
            return;
        };
        if self.connected || self.ensemble.is_connected() {
            self.prefs_dirty = true;
            return;
        }
        if throttled
            && self
                .last_prefs_save_at
                .is_some_and(|t| t.elapsed() < PREFS_SAVE_THROTTLE)
        {
            self.prefs_dirty = true;
            return;
        }
        self.prefs.save_to(&path);
        self.prefs_dirty = false;
        self.last_prefs_save_at = Some(Instant::now());
    }

    pub(super) fn take_dirty_prefs_for_io(&mut self) -> Option<(PathBuf, PersistedSettings)> {
        if !self.prefs_dirty {
            return None;
        }
        let path = self.prefs_path.clone()?;
        self.prefs_dirty = false;
        self.last_prefs_save_at = Some(Instant::now());
        Some((path, self.prefs.clone()))
    }

    pub(super) fn flush_prefs(&mut self) {
        if self.prefs_dirty
            && let Some(path) = self.prefs_path.clone()
        {
            self.prefs.save_to(&path);
            self.prefs_dirty = false;
            self.last_prefs_save_at = Some(Instant::now());
        }
    }
}
