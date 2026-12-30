use super::ethercat_pdo::{ETHERCAT_PROTOCOL_MAGIC, ETHERCAT_RX_BYTES, EthercatPdoMapping};
#[cfg(test)]
use super::ethercat_pdo::{
    RX_PDO_CONTROL, RX_PDO_TUNING, TX_PDO_DIAGNOSTICS, TX_PDO_ECHO, TX_PDO_FEEDBACK,
};
use super::motion::step_cia402_enable;
use super::*;
use rt_shared::sound::{
    AcousticCompFilter, BAND_ALL_TRACKS_MASK, BandProject, BandRole, BandSynth, DrumKind,
    SOUND_PCM_FLAG_ACTIVE, SOUND_PCM_HEADER_BYTES, SOUND_PCM_MAGIC, SOUND_PCM_PDO_MAX_BYTES,
    SOUND_PCM_RING_MASK, SOUND_PCM_RING_SIZE, SOUND_PCM_SAMPLE_RATE_HZ, SOUND_PCM_VERSION,
    SoundAxisMode, ToneSettings, VocalVowel, pack_pcm_pdo_words, ulaw_decode,
};

const ENSEMBLE_SESSION_ID: u32 = 0x5254_4C4B;
const ENSEMBLE_DEFAULT_PREFILL_SAMPLES: usize = 320;
const ENSEMBLE_JLINK_PREFILL_SAMPLES: usize = 480;
const ENSEMBLE_RX_PDO_ASSIGN_INDEX: u16 = 0x1C12;
const ENSEMBLE_TX_PDO_ASSIGN_INDEX: u16 = 0x1C13;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EnsembleTransport {
    Ethercat {
        nic: String,
        slave_pos: u16,
    },
    CanFd {
        adapter: String,
        node_id: u8,
        nominal_bps: u32,
        data_bps: u32,
        termination: bool,
    },
    Jlink {
        probe_serial: String,
        device: String,
        interface: String,
        speed_khz: u32,
        mailbox_addr: u32,
        pcm_addr: u32,
    },
    Virtual,
}

impl EnsembleTransport {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Ethercat { .. } => "ethernet",
            Self::CanFd { .. } => "can",
            Self::Jlink { .. } => "debugger",
            Self::Virtual => "virtual",
        }
    }

    pub fn badge(&self) -> String {
        match self {
            Self::Ethercat { slave_pos, .. } => format!("以太网 #{slave_pos}"),
            Self::CanFd { node_id, .. } => format!("CAN #{node_id}"),
            Self::Jlink { probe_serial, .. } => {
                if probe_serial.trim().is_empty() {
                    "调试器".into()
                } else {
                    format!("调试器 {}", probe_serial.trim())
                }
            }
            Self::Virtual => "虚拟电机".into(),
        }
    }

    pub fn default_prefill_samples(&self) -> usize {
        match self {
            Self::Jlink { .. } => ENSEMBLE_JLINK_PREFILL_SAMPLES,
            Self::Ethercat { .. } | Self::CanFd { .. } | Self::Virtual => {
                ENSEMBLE_DEFAULT_PREFILL_SAMPLES
            }
        }
    }

    pub fn to_json(&self) -> Value {
        match self {
            Self::Ethercat { nic, slave_pos } => json!({
                "transport": "ethernet",
                "nic": nic,
                "slavePos": slave_pos,
            }),
            Self::CanFd {
                adapter,
                node_id,
                nominal_bps,
                data_bps,
                termination,
            } => json!({
                "transport": "can",
                "adapter": adapter,
                "nodeId": node_id,
                "nominalBps": nominal_bps,
                "dataBps": data_bps,
                "termination": termination,
            }),
            Self::Jlink {
                probe_serial,
                device,
                interface,
                speed_khz,
                mailbox_addr,
                pcm_addr,
            } => json!({
                "transport": "debugger",
                "probeSerial": probe_serial,
                "device": device,
                "interface": interface,
                "speedKhz": speed_khz,
                "mailboxAddr": format!("0x{mailbox_addr:08X}"),
                "pcmAddr": format!("0x{pcm_addr:08X}"),
            }),
            Self::Virtual => json!({
                "transport": "virtual",
            }),
        }
    }
}

#[derive(Clone, Debug)]
pub struct EnsembleCandidate {
    pub label: String,
    pub detail: String,
    pub transport: EnsembleTransport,
}

impl EnsembleCandidate {
    pub fn to_json(&self) -> Value {
        let mut obj = self.transport.to_json();
        obj["label"] = json!(self.label);
        obj["detail"] = json!(self.detail);
        obj["badge"] = json!(self.transport.badge());
        obj
    }
}

pub struct EnsembleMember {
    pub id: u8,
    pub label: String,
    pub transport: EnsembleTransport,
    pub track_mask: u8,
    pub amplitude_a: f64,
    pub axis_mode: SoundAxisMode,
    pub latency_offset_ms: f64,
    pub enabled: bool,
    pub connected: bool,
    pub drive_enabled: bool,
    pub status: String,
    pub peak_pct: u8,
    pub packets_sent: u64,
    pub samples_sent: u64,
    pub synth: BandSynth,
    pdo_seq: u32,
    pdo_gen: u32,
    pdo_active: bool,
    pdo_needs_stop: bool,
    pdo_prefill_left: usize,
    cmd_seq: u32,
    statusword: u16,
    last_rxpdo_at: Option<Instant>,
    last_enable_step_at: Option<Instant>,
    jlink_commit: u32,
    jlink_mbox_valid: bool,
    jlink_write_pos: u32,
    jlink_stream_active: bool,
    jlink_verified_pcm: bool,
    jlink_pcm_buf: Vec<u8>,
    jlink_last_push_at: Option<Instant>,
}

impl EnsembleMember {
    pub fn new(id: u8, label: String, transport: EnsembleTransport, track_mask: u8) -> Self {
        Self {
            id,
            label,
            transport,
            track_mask: track_mask & BAND_ALL_TRACKS_MASK,
            amplitude_a: 0.45,
            axis_mode: SoundAxisMode::D,
            latency_offset_ms: 0.0,
            enabled: true,
            connected: false,
            drive_enabled: false,
            status: "待连接".into(),
            peak_pct: 0,
            packets_sent: 0,
            samples_sent: 0,
            synth: BandSynth::new(SOUND_PCM_SAMPLE_RATE_HZ),
            pdo_seq: 0,
            pdo_gen: 0,
            pdo_active: false,
            pdo_needs_stop: false,
            pdo_prefill_left: 0,
            cmd_seq: 0,
            statusword: 0,
            last_rxpdo_at: None,
            last_enable_step_at: None,
            jlink_commit: 0,
            jlink_mbox_valid: false,
            jlink_write_pos: 0,
            jlink_stream_active: false,
            jlink_verified_pcm: false,
            jlink_pcm_buf: Vec::with_capacity(512),
            jlink_last_push_at: None,
        }
    }

    fn effective_prefill_samples(&self) -> usize {
        let base = self.transport.default_prefill_samples() as f64;
        (base + self.latency_offset_ms * 16.0)
            .round()
            .clamp(64.0, 960.0) as usize
    }

    fn reset_stream_state(&mut self) {
        self.pdo_active = false;
        self.pdo_needs_stop = false;
        self.pdo_prefill_left = 0;
        self.peak_pct = 0;
        self.jlink_stream_active = false;
        self.jlink_pcm_buf.clear();
        self.jlink_last_push_at = None;
    }

    pub fn to_json(&self) -> Value {
        let mut obj = self.transport.to_json();
        obj["id"] = json!(self.id);
        obj["label"] = json!(self.label);
        obj["badge"] = json!(self.transport.badge());
        obj["trackMask"] = json!(self.track_mask);
        obj["amplitudeA"] = json!((self.amplitude_a * 1000.0).round() / 1000.0);
        obj["axisMode"] = json!(self.axis_mode.as_str());
        obj["latencyOffsetMs"] = json!((self.latency_offset_ms * 10.0).round() / 10.0);
        obj["enabled"] = json!(self.enabled);
        obj["connected"] = json!(self.connected);
        obj["driveEnabled"] = json!(self.drive_enabled);
        obj["status"] = json!(self.status);
        obj["peakPct"] = json!(self.peak_pct);
        obj["packetsSent"] = json!(self.packets_sent);
        obj["samplesSent"] = json!(self.samples_sent);
        obj
    }

    pub fn to_fast_json(&self) -> Value {
        json!({
            "id": self.id,
            "connected": self.connected,
            "driveEnabled": self.drive_enabled,
            "status": self.status,
            "peakPct": self.peak_pct,
            "packetsSent": self.packets_sent,
        })
    }
}

struct LiveEnsembleEthercatBus {
    master: ethercat::Master,
    slaves: BTreeMap<u16, (u8, EthercatPdoMapping)>,
    rx_scratch: Vec<u8>,
}

struct LiveEnsembleCanFdBus {
    channel: crate::canfd::ZlgCanFdChannel,
    nominal_bps: u32,
    data_bps: u32,
    node_members: Vec<(u8, u8)>,
}

pub struct EnsembleScanConfig {
    pub preferred_nic: String,
    pub network_adapters: Vec<Value>,
    pub skip_ethercat_nics: Vec<String>,
    pub preferred_canfd_adapter: String,
    pub skip_canfd_adapters: Vec<String>,
    pub skip_all_canfd: bool,
    pub canfd_nominal_bps: u32,
    pub canfd_data_bps: u32,
    pub canfd_termination: bool,
    pub default_jlink_device: String,
    pub default_jlink_iface: String,
    pub default_mailbox_addr: u32,
    pub default_pcm_addr: u32,
    pub known_jlink_probes: Vec<u32>,
    pub existing_candidates: Vec<EnsembleCandidate>,
}

#[derive(Default)]
pub struct DetachedEnsembleHardware {
    ethercat_buses: BTreeMap<String, LiveEnsembleEthercatBus>,
    canfd_buses: BTreeMap<String, LiveEnsembleCanFdBus>,
    jlink_conn: Option<(Option<u32>, Option<(u32, u32, u32)>, Jlink)>,
}

impl DetachedEnsembleHardware {
    pub fn close(mut self) {
        for (_, mut bus) in std::mem::take(&mut self.ethercat_buses) {
            let stop_words = pack_pcm_pdo_words(
                1,
                SoundAxisMode::D,
                false,
                SOUND_PCM_SAMPLE_RATE_HZ,
                1,
                0.0,
                &[],
            );
            for (&slave_pos, (_, mapping)) in &bus.slaves {
                let cmd = build_ensemble_ethercat_cmd(6, 9, 2, Some(stop_words));
                let wire = mapping.pack_rx(&cmd);
                let _ = bus.master.write_outputs(slave_pos, &wire);
            }
            let _ = bus.master.exchange_cycle(2_000);
            let _ = bus.master.stop();
        }

        for (_, bus) in std::mem::take(&mut self.canfd_buses) {
            let brs = bus.data_bps > bus.nominal_bps;
            let stop_words = pack_pcm_pdo_words(
                1,
                SoundAxisMode::D,
                false,
                SOUND_PCM_SAMPLE_RATE_HZ,
                1,
                0.0,
                &[],
            );
            let stop_buf = encode_ensemble_canfd_pcm_frame(&stop_words);
            for (node_id, _) in bus.node_members {
                let _ = bus
                    .channel
                    .send_fd(0x220u32 + u32::from(node_id), false, brs, &stop_buf);
                let mut rel = [0u8; 24];
                rel[4..6].copy_from_slice(&6u16.to_le_bytes());
                rel[6] = 9u8;
                rel[7] = 0xFF;
                let _ = bus
                    .channel
                    .send_fd(0x200u32 + u32::from(node_id), false, brs, &rel);
            }
        }

        if let Some((pcm_addr_opt, mbox_opt, jl)) = self.jlink_conn.take() {
            if let Some(pcm_addr) = pcm_addr_opt {
                let _ = jl.write(pcm_addr + 16, &0u32.to_le_bytes());
            }
            if let Some((mailbox_addr, saved_commit, saved_seq)) = mbox_opt
                && mailbox_addr != 0
            {
                let mut fb = [0u8; 256];
                if jl.read(mailbox_addr, &mut fb).is_ok()
                    && mailbox::valid_seqlock_snapshot(&fb, mailbox::DEFAULT_MAGIC)
                    && !mailbox::has_foreign_owner(&fb, ENSEMBLE_SESSION_ID)
                {
                    let hw_commit = mailbox::word(&fb, 112);
                    let commit = (hw_commit.max(saved_commit) & !1).wrapping_add(2).max(2);
                    let seq = saved_seq.wrapping_add(1).max(1);
                    let rel = build_ensemble_jlink_release(commit, seq);
                    let _ = jl.write(mailbox_addr + 12, &(commit - 1).to_le_bytes());
                    let _ = jl.write(mailbox_addr + 16, &rel[4..88]);
                    let _ = jl.write(mailbox_addr + 12, &rel[0..4]);
                }
            }
        }
    }
}

pub struct EnsembleConnectPlan {
    ecat_groups: BTreeMap<String, Vec<(u8, u16)>>,
    canfd_groups: BTreeMap<String, (u32, u32, bool, Vec<(u8, u8)>)>,
    jlink_target: Option<(u8, String, String, String, u32, u32, u32)>,
    virtual_ids: Vec<u8>,
    member_labels: BTreeMap<u8, String>,
    initial_updates: BTreeMap<u8, MemberConnectUpdate>,
    initial_errors: Vec<String>,
}

struct MemberConnectUpdate {
    connected: bool,
    drive_enabled: bool,
    jlink_verified_pcm: bool,
    jlink_mbox_valid: bool,
    initial_jlink_commit: u32,
    status: String,
}

pub struct EnsembleConnectOutcome {
    ethercat_buses: BTreeMap<String, LiveEnsembleEthercatBus>,
    canfd_buses: BTreeMap<String, LiveEnsembleCanFdBus>,
    jlink_conn: Option<(u8, Option<u32>, Option<u32>, Jlink)>,
    updates: BTreeMap<u8, MemberConnectUpdate>,
    errors: Vec<String>,
}

impl EnsembleConnectOutcome {
    fn into_detached(self) -> DetachedEnsembleHardware {
        DetachedEnsembleHardware {
            ethercat_buses: self.ethercat_buses,
            canfd_buses: self.canfd_buses,
            jlink_conn: self
                .jlink_conn
                .map(|(_, pcm_addr, mbox_addr, jl)| (pcm_addr, mbox_addr.map(|a| (a, 0, 0)), jl)),
        }
    }
}

pub struct EnsembleHost {
    pub members: Vec<EnsembleMember>,
    pub discovered: Vec<EnsembleCandidate>,
    pub connected: bool,
    pub playing: bool,
    pub paused: bool,
    pub position_s: f64,
    pub revision: u64,
    pub last_error: Option<String>,
    next_id: u8,
    master_last_at: Option<Instant>,
    master_sample_acc: f64,
    master_sample_cursor: u64,
    ethercat_buses: BTreeMap<String, LiveEnsembleEthercatBus>,
    canfd_buses: BTreeMap<String, LiveEnsembleCanFdBus>,
    jlink_conn: Option<(u8, Jlink)>,
}

impl Default for EnsembleHost {
    fn default() -> Self {
        Self::new()
    }
}

impl EnsembleHost {
    pub fn new() -> Self {
        Self {
            members: Vec::new(),
            discovered: Vec::new(),
            connected: false,
            playing: false,
            paused: false,
            position_s: 0.0,
            revision: 1,
            last_error: None,
            next_id: 1,
            master_last_at: None,
            master_sample_acc: 0.0,
            master_sample_cursor: 0,
            ethercat_buses: BTreeMap::new(),
            canfd_buses: BTreeMap::new(),
            jlink_conn: None,
        }
    }

    pub fn is_connected(&self) -> bool {
        self.connected && self.members.iter().any(|m| m.connected)
    }

    pub fn has_stream_work(&self) -> bool {
        self.is_connected()
            && (self.playing
                || self.members.iter().any(|m| {
                    m.connected && (m.synth.is_active() || m.pdo_active || m.pdo_needs_stop)
                }))
    }

    pub fn overlaps_single_transport(&self, transport: &str) -> bool {
        self.members.iter().any(|m| {
            m.enabled
                && match (&m.transport, transport) {
                    (EnsembleTransport::Ethercat { .. }, "ethernet") => true,
                    (EnsembleTransport::CanFd { .. }, "can") => true,
                    (EnsembleTransport::Jlink { .. }, "debugger") => true,
                    _ => false,
                }
        })
    }

    pub fn add_member(
        &mut self,
        label: String,
        transport: EnsembleTransport,
        track_mask: Option<u8>,
        amplitude_a: Option<f64>,
        axis_mode: Option<SoundAxisMode>,
        latency_offset_ms: Option<f64>,
    ) -> u8 {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1).max(1);
        let mask = track_mask
            .map(|m| m & BAND_ALL_TRACKS_MASK)
            .unwrap_or(BAND_ALL_TRACKS_MASK);
        let mut member = EnsembleMember::new(id, label, transport, mask);
        if let Some(a) = amplitude_a.filter(|v| v.is_finite()) {
            member.amplitude_a = a.clamp(0.02, 3.0);
        }
        if let Some(ax) = axis_mode {
            member.axis_mode = ax;
        }
        if let Some(lat) = latency_offset_ms.filter(|v| v.is_finite()) {
            member.latency_offset_ms = lat.clamp(-40.0, 40.0);
        }
        self.members.push(member);
        self.revision += 1;
        id
    }

    pub fn active_ethercat_nics(&self) -> Vec<String> {
        self.ethercat_buses.keys().cloned().collect()
    }

    pub fn active_canfd_adapters(&self) -> Vec<String> {
        self.canfd_buses.keys().cloned().collect()
    }

    pub fn has_active_canfd(&self) -> bool {
        !self.canfd_buses.is_empty()
    }

    pub fn set_discovered(&mut self, found: Vec<EnsembleCandidate>) -> usize {
        let count = found.len();
        self.discovered = found;
        self.revision += 1;
        count
    }

    pub fn remove_member(&mut self, id: u8) -> bool {
        let (removed, detached) = self.remove_member_detached(id);
        if let Some(hw) = detached {
            hw.close();
        }
        removed
    }

    pub fn remove_member_detached(&mut self, id: u8) -> (bool, Option<DetachedEnsembleHardware>) {
        let before = self.members.len();
        self.members.retain(|m| m.id != id);
        if self.members.len() != before {
            let detached = if self.members.is_empty() && self.connected {
                Some(self.detach_hardware())
            } else {
                None
            };
            self.revision += 1;
            (true, detached)
        } else {
            (false, None)
        }
    }

    pub fn update_member(
        &mut self,
        id: u8,
        label: Option<String>,
        track_mask: Option<u8>,
        amplitude_a: Option<f64>,
        axis_mode: Option<SoundAxisMode>,
        latency_offset_ms: Option<f64>,
        enabled: Option<bool>,
    ) -> Result<(), String> {
        let member = self
            .members
            .iter_mut()
            .find(|m| m.id == id)
            .ok_or_else(|| format!("未找到合奏电机 #{id}"))?;
        if let Some(l) = label.filter(|s| !s.trim().is_empty()) {
            member.label = l.trim().to_owned();
        }
        if let Some(mask) = track_mask {
            member.track_mask = mask & BAND_ALL_TRACKS_MASK;
        }
        if let Some(a) = amplitude_a.filter(|v| v.is_finite()) {
            member.amplitude_a = a.clamp(0.02, 3.0);
        }
        if let Some(ax) = axis_mode {
            member.axis_mode = ax;
        }
        if let Some(lat) = latency_offset_ms.filter(|v| v.is_finite()) {
            member.latency_offset_ms = lat.clamp(-40.0, 40.0);
        }
        if let Some(en) = enabled {
            member.enabled = en;
        }
        self.revision += 1;
        Ok(())
    }

    pub fn auto_assign_tracks(&mut self, project: &mut BandProject) {
        let active_indices: Vec<usize> = self
            .members
            .iter()
            .enumerate()
            .filter(|(_, m)| m.enabled)
            .map(|(i, _)| i)
            .collect();
        let n = active_indices.len();
        if n == 0 {
            for tr in &mut project.tracks {
                tr.motor_target = None;
            }
            return;
        }
        let masks: Vec<u8> = match n {
            1 => vec![0b1_1111],
            2 => vec![0b0_0011, 0b1_1100],
            3 => vec![0b0_0011, 0b0_1100, 0b1_0000],
            4 => vec![0b0_0001, 0b0_0010, 0b0_1100, 0b1_0000],
            _ => (0..n)
                .map(|i| if i < 5 { 1u8 << i } else { 1u8 << (i % 5) })
                .collect(),
        };
        for (&member_idx, &mask) in active_indices.iter().zip(masks.iter()) {
            self.members[member_idx].track_mask = mask;
        }
        self.sync_project_motor_targets(project);
        self.revision += 1;
    }

    pub fn sync_project_motor_targets(&self, project: &mut BandProject) {
        for role in BandRole::ALL {
            let bit = 1u8 << role.index();
            let assigned = self
                .members
                .iter()
                .find(|m| m.enabled && (m.track_mask & bit) != 0)
                .map(|m| m.id);
            project.track_mut(role).motor_target = assigned;
        }
    }

    pub fn sync_project(
        &mut self,
        project: &BandProject,
        loop_enabled: bool,
        rate: f64,
        transpose: i32,
        tone: ToneSettings,
    ) {
        for member in &mut self.members {
            member.synth.set_tone(tone);
            member.synth.set_project(project.clone());
            member
                .synth
                .set_playback_params(rate, transpose, loop_enabled);
        }
    }

    pub fn set_live_bpm(&mut self, bpm: f64) {
        for member in &mut self.members {
            member.synth.set_live_bpm(bpm);
        }
    }

    pub fn set_live_track_volume(&mut self, role: BandRole, volume: f64) {
        for member in &mut self.members {
            member.synth.set_live_track_volume(role, volume);
        }
    }

    pub fn set_acoustic_comp(
        &mut self,
        default_filter: Option<&AcousticCompFilter>,
        per_key: &BTreeMap<String, AcousticCompFilter>,
    ) {
        for member in &mut self.members {
            let member_key = format!("ensemble:{}", member.transport.badge());
            let filter = per_key.get(&member_key).or(default_filter);
            member.synth.set_acoustic_comp(filter);
        }
    }

    pub fn start_or_resume(&mut self, position_s: f64) {
        self.playing = true;
        self.paused = false;
        self.position_s = position_s.max(0.0);
        self.master_last_at = Some(Instant::now());
        self.master_sample_acc = 0.0;
        self.master_sample_cursor = 0;
        for member in &mut self.members {
            member.synth.seek(self.position_s);
            member.synth.start_or_resume();
            member.pdo_needs_stop = false;
            member.pdo_active = false;
            member.pdo_prefill_left = member.effective_prefill_samples();
            member.jlink_stream_active = false;
            member.jlink_pcm_buf.clear();
        }
        self.revision += 1;
    }

    pub fn pause(&mut self) {
        self.playing = false;
        self.paused = true;
        self.master_last_at = None;
        for member in &mut self.members {
            member.synth.pause();
            if member.pdo_active {
                member.pdo_needs_stop = true;
            }
            member.peak_pct = 0;
        }
        self.revision += 1;
    }

    pub fn stop(&mut self) {
        self.playing = false;
        self.paused = false;
        self.position_s = 0.0;
        self.master_last_at = None;
        self.master_sample_acc = 0.0;
        self.master_sample_cursor = 0;
        for member in &mut self.members {
            member.synth.stop();
            if member.pdo_active {
                member.pdo_needs_stop = true;
            }
            member.peak_pct = 0;
            member.jlink_pcm_buf.clear();
        }
        self.revision += 1;
    }

    pub fn seek(&mut self, position_s: f64) {
        self.position_s = position_s.max(0.0);
        for member in &mut self.members {
            member.synth.seek(self.position_s);
            if member.pdo_active {
                member.pdo_active = false;
                member.pdo_prefill_left = member.effective_prefill_samples();
            }
            member.jlink_stream_active = false;
            member.jlink_pcm_buf.clear();
        }
        self.revision += 1;
    }

    pub fn live_note_on(&mut self, role: BandRole, pitch: u8, velocity: u8, vowel: VocalVowel) {
        let bit = 1u8 << role.index();
        for member in &mut self.members {
            if member.connected && (member.track_mask & bit) != 0 {
                member.synth.live_note_on(role, pitch, velocity, vowel);
            }
        }
    }

    pub fn live_note_off(&mut self, role: BandRole, pitch: u8) {
        let bit = 1u8 << role.index();
        for member in &mut self.members {
            if member.connected && (member.track_mask & bit) != 0 {
                member.synth.live_note_off(role, pitch);
            }
        }
    }

    pub fn live_drum(&mut self, kind: DrumKind, velocity: u8) {
        let bit = 1u8 << BandRole::Drums.index();
        for member in &mut self.members {
            if member.connected && (member.track_mask & bit) != 0 {
                member.synth.live_drum(kind, velocity);
            }
        }
    }

    pub fn probe_candidates(cfg: &EnsembleScanConfig) -> Vec<EnsembleCandidate> {
        let mut found: Vec<EnsembleCandidate> = Vec::new();
        let mut push_unique = |cand: EnsembleCandidate| {
            if !found
                .iter()
                .any(|existing| existing.transport == cand.transport)
            {
                found.push(cand);
            }
        };
        for cand in &cfg.existing_candidates {
            push_unique(cand.clone());
        }

        let mut nics_to_probe: Vec<String> = Vec::new();
        if !cfg.preferred_nic.trim().is_empty() {
            nics_to_probe.push(cfg.preferred_nic.clone());
        }
        for adapter in &cfg.network_adapters {
            if let Some(val) = adapter["value"].as_str()
                && !val.trim().is_empty()
                && !nics_to_probe.iter().any(|n| n == val)
            {
                nics_to_probe.push(val.to_owned());
            }
        }
        for nic in &nics_to_probe {
            if cfg.skip_ethercat_nics.iter().any(|s| s == nic) {
                continue;
            }
            if let Ok(master) = ethercat::Master::open(nic) {
                for s in &master.slaves {
                    let raw_name = s.name.trim();
                    let label = if raw_name.is_empty() {
                        format!("EtherCAT #{}", s.position)
                    } else {
                        raw_name.to_owned()
                    };
                    let detail = format!(
                        "从站 #{} · Vendor 0x{:04X} · Product 0x{:04X}",
                        s.position, s.vendor, s.product
                    );
                    push_unique(EnsembleCandidate {
                        label,
                        detail,
                        transport: EnsembleTransport::Ethercat {
                            nic: nic.clone(),
                            slave_pos: s.position,
                        },
                    });
                }
                break;
            }
        }

        if !cfg.skip_all_canfd {
            let mut canfd_adapters: Vec<String> = Vec::new();
            if !cfg.preferred_canfd_adapter.trim().is_empty() {
                canfd_adapters.push(cfg.preferred_canfd_adapter.clone());
            }
            for info in crate::canfd::list_adapters() {
                if !canfd_adapters.iter().any(|a| a == &info.id) {
                    canfd_adapters.push(info.id);
                }
            }
            for adapter in &canfd_adapters {
                if cfg.skip_canfd_adapters.iter().any(|s| s == adapter) {
                    continue;
                }
                if let Ok(mut ch) = crate::canfd::ZlgCanFdChannel::open(
                    adapter,
                    cfg.canfd_nominal_bps,
                    cfg.canfd_data_bps,
                    cfg.canfd_termination,
                ) {
                    let nodes = ch.scan_online_nodes(0x600, 0x580);
                    for node in nodes {
                        let detail = format!(
                            "CAN-FD 节点 #{} · {} / {} Mbps",
                            node.node_id,
                            cfg.canfd_nominal_bps / 1_000_000,
                            cfg.canfd_data_bps / 1_000_000
                        );
                        push_unique(EnsembleCandidate {
                            label: format!("YITA CAN-FD #{}", node.node_id),
                            detail,
                            transport: EnsembleTransport::CanFd {
                                adapter: adapter.clone(),
                                node_id: node.node_id,
                                nominal_bps: cfg.canfd_nominal_bps,
                                data_bps: cfg.canfd_data_bps,
                                termination: cfg.canfd_termination,
                            },
                        });
                    }
                }
            }
        }

        let mut probes = list_probes();
        if probes.is_empty() {
            probes = cfg.known_jlink_probes.clone();
        }
        for serial in probes {
            push_unique(EnsembleCandidate {
                label: format!("J-Link {serial}"),
                detail: format!("{} · {}", cfg.default_jlink_device, cfg.default_jlink_iface),
                transport: EnsembleTransport::Jlink {
                    probe_serial: serial.to_string(),
                    device: cfg.default_jlink_device.clone(),
                    interface: cfg.default_jlink_iface.clone(),
                    speed_khz: 12_000,
                    mailbox_addr: cfg.default_mailbox_addr,
                    pcm_addr: cfg.default_pcm_addr,
                },
            });
        }

        found
    }

    pub fn scan_candidates(
        &mut self,
        preferred_nic: &str,
        network_adapters: &[Value],
        preferred_canfd_adapter: &str,
        canfd_nominal_bps: u32,
        canfd_data_bps: u32,
        canfd_termination: bool,
        default_jlink_device: &str,
        default_jlink_iface: &str,
        default_mailbox_addr: u32,
        default_pcm_addr: u32,
    ) -> Vec<EnsembleCandidate> {
        let cfg = EnsembleScanConfig {
            preferred_nic: preferred_nic.to_owned(),
            network_adapters: network_adapters.to_vec(),
            skip_ethercat_nics: self.active_ethercat_nics(),
            preferred_canfd_adapter: preferred_canfd_adapter.to_owned(),
            skip_canfd_adapters: self.active_canfd_adapters(),
            skip_all_canfd: !self.canfd_buses.is_empty(),
            canfd_nominal_bps,
            canfd_data_bps,
            canfd_termination,
            default_jlink_device: default_jlink_device.to_owned(),
            default_jlink_iface: default_jlink_iface.to_owned(),
            default_mailbox_addr,
            default_pcm_addr,
            known_jlink_probes: Vec::new(),
            existing_candidates: Vec::new(),
        };
        let found = Self::probe_candidates(&cfg);
        self.set_discovered(found.clone());
        found
    }

    pub fn prepare_connect(
        &mut self,
    ) -> Result<(DetachedEnsembleHardware, EnsembleConnectPlan, u64), String> {
        let old_hw = self.detach_hardware();
        if !self.members.iter().any(|m| m.enabled) {
            return Err("合奏列表中没有已启用的电机, 请先扫描或添加电机".into());
        }
        self.last_error = None;

        let mut ecat_groups: BTreeMap<String, Vec<(u8, u16)>> = BTreeMap::new();
        let mut canfd_groups: BTreeMap<String, (u32, u32, bool, Vec<(u8, u8)>)> = BTreeMap::new();
        let mut jlink_target: Option<(u8, String, String, String, u32, u32, u32)> = None;
        let mut virtual_ids: Vec<u8> = Vec::new();
        let mut member_labels: BTreeMap<u8, String> = BTreeMap::new();
        let mut initial_updates: BTreeMap<u8, MemberConnectUpdate> = BTreeMap::new();
        let mut initial_errors: Vec<String> = Vec::new();

        for m in &mut self.members {
            m.connected = false;
            m.drive_enabled = false;
            m.reset_stream_state();
            member_labels.insert(m.id, m.label.clone());
            if !m.enabled {
                m.status = "已停用".into();
                continue;
            }
            m.status = "连接中...".into();
            match &m.transport {
                EnsembleTransport::Ethercat { nic, slave_pos } => {
                    ecat_groups
                        .entry(nic.clone())
                        .or_default()
                        .push((m.id, *slave_pos));
                }
                EnsembleTransport::CanFd {
                    adapter,
                    node_id,
                    nominal_bps,
                    data_bps,
                    termination,
                } => {
                    let entry = canfd_groups.entry(adapter.clone()).or_insert((
                        *nominal_bps,
                        *data_bps,
                        *termination,
                        Vec::new(),
                    ));
                    entry.3.push((*node_id, m.id));
                }
                EnsembleTransport::Jlink {
                    probe_serial,
                    device,
                    interface,
                    speed_khz,
                    mailbox_addr,
                    pcm_addr,
                } => {
                    if jlink_target.is_none() {
                        jlink_target = Some((
                            m.id,
                            probe_serial.clone(),
                            device.clone(),
                            interface.clone(),
                            *speed_khz,
                            *mailbox_addr,
                            *pcm_addr,
                        ));
                    } else {
                        let status =
                            "单进程仅支持 1 路 J-Link, 请改用 EtherCAT / CAN-FD".to_owned();
                        initial_errors.push(format!("{}: {status}", m.label));
                        initial_updates.insert(
                            m.id,
                            MemberConnectUpdate {
                                connected: false,
                                drive_enabled: false,
                                jlink_verified_pcm: false,
                                jlink_mbox_valid: false,
                                initial_jlink_commit: 0,
                                status,
                            },
                        );
                    }
                }
                EnsembleTransport::Virtual => {
                    virtual_ids.push(m.id);
                }
            }
        }
        self.revision += 1;
        let expected_rev = self.revision;
        let plan = EnsembleConnectPlan {
            ecat_groups,
            canfd_groups,
            jlink_target,
            virtual_ids,
            member_labels,
            initial_updates,
            initial_errors,
        };
        Ok((old_hw, plan, expected_rev))
    }

    pub fn open_plan(plan: EnsembleConnectPlan) -> EnsembleConnectOutcome {
        let mut ethercat_buses = BTreeMap::new();
        let mut canfd_buses = BTreeMap::new();
        let mut jlink_conn = None;
        let mut updates = plan.initial_updates;
        let mut errors = plan.initial_errors;

        for (nic, slave_list) in plan.ecat_groups {
            match Self::open_ethercat_bus(&nic, &slave_list) {
                Ok(bus) => {
                    for &(member_id, slave_pos) in &slave_list {
                        if bus.slaves.contains_key(&slave_pos) {
                            updates.insert(
                                member_id,
                                MemberConnectUpdate {
                                    connected: true,
                                    drive_enabled: false,
                                    jlink_verified_pcm: false,
                                    jlink_mbox_valid: false,
                                    initial_jlink_commit: 0,
                                    status: format!("EtherCAT #{slave_pos} 在线"),
                                },
                            );
                        } else {
                            let status = format!("从站 #{slave_pos} 不支持 ABD-FOC PCM PDO");
                            let label = plan
                                .member_labels
                                .get(&member_id)
                                .map(String::as_str)
                                .unwrap_or("电机");
                            errors.push(format!("{label}: {status}"));
                            updates.insert(
                                member_id,
                                MemberConnectUpdate {
                                    connected: false,
                                    drive_enabled: false,
                                    jlink_verified_pcm: false,
                                    jlink_mbox_valid: false,
                                    initial_jlink_commit: 0,
                                    status,
                                },
                            );
                        }
                    }
                    if !bus.slaves.is_empty() {
                        ethercat_buses.insert(nic, bus);
                    }
                }
                Err(e) => {
                    for &(member_id, _) in &slave_list {
                        updates.insert(
                            member_id,
                            MemberConnectUpdate {
                                connected: false,
                                drive_enabled: false,
                                jlink_verified_pcm: false,
                                jlink_mbox_valid: false,
                                initial_jlink_commit: 0,
                                status: format!("连接失败: {e}"),
                            },
                        );
                    }
                    errors.push(format!("EtherCAT ({nic}): {e}"));
                }
            }
        }

        for (adapter, (nominal_bps, data_bps, termination, nodes)) in plan.canfd_groups {
            match crate::canfd::ZlgCanFdChannel::open(&adapter, nominal_bps, data_bps, termination)
            {
                Ok(ch) => {
                    for &(node_id, member_id) in &nodes {
                        updates.insert(
                            member_id,
                            MemberConnectUpdate {
                                connected: true,
                                drive_enabled: true,
                                jlink_verified_pcm: false,
                                jlink_mbox_valid: false,
                                initial_jlink_commit: 0,
                                status: format!("CAN-FD #{node_id} 在线"),
                            },
                        );
                    }
                    canfd_buses.insert(
                        adapter,
                        LiveEnsembleCanFdBus {
                            channel: ch,
                            nominal_bps,
                            data_bps,
                            node_members: nodes,
                        },
                    );
                }
                Err(e) => {
                    for &(_, member_id) in &nodes {
                        updates.insert(
                            member_id,
                            MemberConnectUpdate {
                                connected: false,
                                drive_enabled: false,
                                jlink_verified_pcm: false,
                                jlink_mbox_valid: false,
                                initial_jlink_commit: 0,
                                status: format!("CAN-FD 打开失败: {e}"),
                            },
                        );
                    }
                    errors.push(format!("CAN-FD ({adapter}): {e}"));
                }
            }
        }

        if let Some((
            member_id,
            probe_serial,
            device,
            interface,
            speed_khz,
            mailbox_addr,
            pcm_addr,
        )) = plan.jlink_target
        {
            let probe = probe_serial.trim().parse::<u32>().ok();
            let iface = if interface.eq_ignore_ascii_case("jtag") {
                DebugInterface::Jtag
            } else {
                DebugInterface::Swd
            };
            let open_res = Jlink::open_device(probe, speed_khz.clamp(100, 50_000), &device, iface)
                .and_then(|jl| {
                    let mut mbox_valid = false;
                    let mut init_commit = 0u32;
                    if mailbox_addr != 0 {
                        let mut fb = [0u8; 256];
                        jl.read(mailbox_addr, &mut fb)
                            .map_err(|e| format!("读取主邮箱失败 (0x{mailbox_addr:08X}): {e}"))?;
                        if mailbox::word(&fb, 0) != mailbox::DEFAULT_MAGIC
                            || mailbox::word(&fb, 4) != mailbox::PROTOCOL_VERSION
                            || mailbox::word(&fb, 8) != 256
                        {
                            return Err(format!(
                                "设备主邮箱不可用 (0x{mailbox_addr:08X}), 请核对工程与固件"
                            ));
                        }
                        let mut valid_seen = mailbox::valid_feedback(&fb);
                        if !valid_seen {
                            for _ in 0..8 {
                                thread::sleep(Duration::from_millis(2));
                                if jl.read(mailbox_addr + 100, &mut fb[100..]).is_ok()
                                    && mailbox::valid_feedback(&fb)
                                {
                                    valid_seen = true;
                                    break;
                                }
                            }
                        }
                        if !valid_seen {
                            return Err(format!("未读到校验有效的实时反馈 (0x{mailbox_addr:08X})"));
                        }
                        if mailbox::has_foreign_owner(&fb, ENSEMBLE_SESSION_ID) {
                            return Err("设备已有其他控制会话".into());
                        }
                        let accepted = mailbox::word(&fb, 112);
                        let claim_commit = (accepted & !1).wrapping_add(2).max(2);
                        let claim = build_ensemble_jlink_frame(claim_commit, 1, 1, 0, 9);
                        jl.write(mailbox_addr + 12, &(claim_commit - 1).to_le_bytes())?;
                        jl.write(mailbox_addr + 16, &claim[4..88])?;
                        jl.write(mailbox_addr + 12, &claim[0..4])?;
                        mbox_valid = true;
                        init_commit = claim_commit;
                    }
                    Ok((jl, mbox_valid, init_commit))
                });
            match open_res {
                Ok((jl, mbox_valid, init_commit)) => {
                    let mut verified = false;
                    if pcm_addr != 0 {
                        let mut hdr = [0u8; 12];
                        if jl.read(pcm_addr, &mut hdr).is_ok() {
                            let magic = u32::from_le_bytes(hdr[0..4].try_into().unwrap_or([0; 4]));
                            let ver = u32::from_le_bytes(hdr[4..8].try_into().unwrap_or([0; 4]));
                            let cap = u32::from_le_bytes(hdr[8..12].try_into().unwrap_or([0; 4]));
                            verified = magic == SOUND_PCM_MAGIC
                                && ver == SOUND_PCM_VERSION
                                && cap as usize == SOUND_PCM_RING_SIZE;
                        }
                    }
                    updates.insert(
                        member_id,
                        MemberConnectUpdate {
                            connected: true,
                            drive_enabled: false,
                            jlink_verified_pcm: verified,
                            jlink_mbox_valid: mbox_valid,
                            initial_jlink_commit: init_commit,
                            status: if verified {
                                "J-Link PCM 在线".into()
                            } else {
                                "J-Link 在线 (未检出 PCM 地址)".into()
                            },
                        },
                    );
                    let verified_addr = (verified && pcm_addr != 0).then_some(pcm_addr);
                    let mbox_opt = (mbox_valid && mailbox_addr != 0).then_some(mailbox_addr);
                    jlink_conn = Some((member_id, verified_addr, mbox_opt, jl));
                }
                Err(e) => {
                    updates.insert(
                        member_id,
                        MemberConnectUpdate {
                            connected: false,
                            drive_enabled: false,
                            jlink_verified_pcm: false,
                            jlink_mbox_valid: false,
                            initial_jlink_commit: 0,
                            status: format!("J-Link 失败: {e}"),
                        },
                    );
                    errors.push(format!("J-Link: {e}"));
                }
            }
        }

        for member_id in plan.virtual_ids {
            updates.insert(
                member_id,
                MemberConnectUpdate {
                    connected: true,
                    drive_enabled: true,
                    jlink_verified_pcm: false,
                    jlink_mbox_valid: false,
                    initial_jlink_commit: 0,
                    status: "虚拟合奏就绪".into(),
                },
            );
        }

        EnsembleConnectOutcome {
            ethercat_buses,
            canfd_buses,
            jlink_conn,
            updates,
            errors,
        }
    }

    pub fn commit_connect(
        &mut self,
        expected_rev: u64,
        outcome: EnsembleConnectOutcome,
    ) -> Result<usize, (String, DetachedEnsembleHardware)> {
        if self.revision != expected_rev {
            return Err(("合奏配置已变化, 请重试连接".into(), outcome.into_detached()));
        }
        self.ethercat_buses = outcome.ethercat_buses;
        self.canfd_buses = outcome.canfd_buses;
        self.jlink_conn = outcome.jlink_conn.map(|(id, _, _, jl)| (id, jl));
        for (member_id, upd) in outcome.updates {
            if let Some(m) = self.members.iter_mut().find(|m| m.id == member_id) {
                m.connected = upd.connected;
                m.drive_enabled = upd.drive_enabled;
                m.jlink_verified_pcm = upd.jlink_verified_pcm;
                m.jlink_mbox_valid = upd.jlink_mbox_valid;
                m.jlink_commit = upd.initial_jlink_commit;
                m.status = upd.status;
            }
        }
        let connected_count = self.members.iter().filter(|m| m.connected).count();
        self.connected = connected_count > 0;
        if !outcome.errors.is_empty() {
            self.last_error = Some(outcome.errors.join("; "));
        }
        self.revision += 1;
        if connected_count == 0 {
            Err((
                self.last_error
                    .clone()
                    .unwrap_or_else(|| "没有成功连接任何合奏电机".into()),
                DetachedEnsembleHardware::default(),
            ))
        } else {
            Ok(connected_count)
        }
    }

    pub fn connect(&mut self) -> Result<usize, String> {
        let (old_hw, plan, expected_rev) = self.prepare_connect()?;
        old_hw.close();
        let outcome = Self::open_plan(plan);
        match self.commit_connect(expected_rev, outcome) {
            Ok(count) => Ok(count),
            Err((err, hw)) => {
                hw.close();
                Err(err)
            }
        }
    }

    fn open_ethercat_bus(
        nic: &str,
        slave_list: &[(u8, u16)],
    ) -> Result<LiveEnsembleEthercatBus, String> {
        let mut master = ethercat::Master::open(nic)?;
        let desired = EthercatPdoMapping::standard();
        let mut valid_positions: Vec<(u8, u16)> = Vec::new();
        for &(member_id, slave_pos) in slave_list {
            if !master.slaves.iter().any(|s| s.position == slave_pos) {
                continue;
            }
            if let Ok(magic) = master.sdo_read(slave_pos, 0x2000, 0)
                && magic.len() >= 4
                && u32::from_le_bytes(magic[..4].try_into().unwrap()) != ETHERCAT_PROTOCOL_MAGIC
            {
                continue;
            }
            let _ = write_ensemble_pdo_assign(
                &mut master,
                slave_pos,
                ENSEMBLE_RX_PDO_ASSIGN_INDEX,
                &desired.rx_groups,
            );
            let _ = write_ensemble_pdo_assign(
                &mut master,
                slave_pos,
                ENSEMBLE_TX_PDO_ASSIGN_INDEX,
                &desired.tx_groups,
            );
            valid_positions.push((member_id, slave_pos));
        }
        if valid_positions.is_empty() {
            return Err("该网卡上未找到支持 ABD-FOC PCM-over-PDO 的从站".into());
        }
        master.map()?;
        let mut mapped_slaves = BTreeMap::new();
        for (member_id, slave_pos) in valid_positions {
            let Some(info) = master.slaves.iter().find(|s| s.position == slave_pos) else {
                continue;
            };
            let out_bytes = info.output_bits.div_ceil(8);
            let in_bytes = info.input_bits.div_ceil(8);
            let rx_read =
                read_ensemble_pdo_assign(&mut master, slave_pos, ENSEMBLE_RX_PDO_ASSIGN_INDEX);
            let tx_read =
                read_ensemble_pdo_assign(&mut master, slave_pos, ENSEMBLE_TX_PDO_ASSIGN_INDEX);
            if let Some(mapping) = EthercatPdoMapping::resolve(
                rx_read.as_deref(),
                tx_read.as_deref(),
                out_bytes,
                in_bytes,
            ) && mapping.has_rx_tuning()
            {
                let init_cmd = build_ensemble_ethercat_cmd(0, 9, 1, None);
                let wire = mapping.pack_rx(&init_cmd);
                let _ = master.set_watchdog(slave_pos, 200);
                master.write_outputs(slave_pos, &wire)?;
                mapped_slaves.insert(slave_pos, (member_id, mapping));
            }
        }
        if mapped_slaves.is_empty() {
            return Err("EtherCAT 从站未映射 RxPdoTuning 发声槽位".into());
        }
        master.safe_op()?;
        master.start()?;
        let _ = master.exchange_cycle(2_000);
        Ok(LiveEnsembleEthercatBus {
            master,
            slaves: mapped_slaves,
            rx_scratch: vec![0u8; 512],
        })
    }

    pub fn detach_hardware(&mut self) -> DetachedEnsembleHardware {
        self.playing = false;
        self.paused = false;
        self.master_last_at = None;
        self.master_sample_acc = 0.0;

        let ethercat_buses = std::mem::take(&mut self.ethercat_buses);
        let canfd_buses = std::mem::take(&mut self.canfd_buses);
        let jlink_conn = self.jlink_conn.take().map(|(member_id, jl)| {
            let (pcm_addr, mbox_info) =
                self.members
                    .iter()
                    .find(|m| m.id == member_id)
                    .map_or((None, None), |m| match m.transport {
                        EnsembleTransport::Jlink {
                            mailbox_addr,
                            pcm_addr,
                            ..
                        } => {
                            let p = (pcm_addr != 0 && m.jlink_verified_pcm).then_some(pcm_addr);
                            let mb = (mailbox_addr != 0 && m.jlink_mbox_valid).then_some((
                                mailbox_addr,
                                m.jlink_commit,
                                m.cmd_seq,
                            ));
                            (p, mb)
                        }
                        _ => (None, None),
                    });
            (pcm_addr, mbox_info, jl)
        });

        for m in &mut self.members {
            m.connected = false;
            m.drive_enabled = false;
            m.reset_stream_state();
            m.synth.stop();
            m.status = if m.enabled {
                "已断开".into()
            } else {
                "已停用".into()
            };
        }
        self.connected = false;
        self.revision += 1;
        DetachedEnsembleHardware {
            ethercat_buses,
            canfd_buses,
            jlink_conn,
        }
    }

    pub fn disconnect(&mut self) {
        self.detach_hardware().close();
    }

    pub fn tick(&mut self, now: Instant, master_volume: f64, current_limit_a: f64) -> bool {
        if !self.is_connected() {
            return false;
        }
        let any_synth_active = self
            .members
            .iter()
            .any(|m| m.connected && m.synth.is_active());
        let step_samples = if any_synth_active {
            let dt_s = self
                .master_last_at
                .map_or(0.001, |t| now.saturating_duration_since(t).as_secs_f64())
                .clamp(0.0, 0.015);
            self.master_last_at = Some(now);
            self.master_sample_acc += dt_s * f64::from(SOUND_PCM_SAMPLE_RATE_HZ);
            let want = self.master_sample_acc.floor() as usize;
            self.master_sample_acc -= want as f64;
            if want > SOUND_PCM_PDO_MAX_BYTES {
                let overflow = (want - SOUND_PCM_PDO_MAX_BYTES) as f64;
                self.master_sample_acc = (self.master_sample_acc + overflow).min(48.0);
                SOUND_PCM_PDO_MAX_BYTES
            } else {
                want
            }
        } else {
            self.master_last_at = None;
            self.master_sample_acc = 0.0;
            0
        };
        self.master_sample_cursor = self
            .master_sample_cursor
            .saturating_add(step_samples as u64);

        let mut member_packets: BTreeMap<u8, [u32; 9]> = BTreeMap::new();
        let mut any_still_playing = false;
        let mut pos_sample: Option<f64> = None;

        for m in &mut self.members {
            if !m.connected {
                continue;
            }
            if m.synth.is_active() {
                if m.synth.playing() {
                    any_still_playing = true;
                    if pos_sample.is_none() {
                        pos_sample = Some(m.synth.position_s());
                    }
                }
                let just_started = !m.pdo_active;
                if just_started {
                    m.pdo_active = true;
                    m.pdo_needs_stop = false;
                    m.pdo_gen = m.pdo_gen.wrapping_add(1).max(1);
                    if m.pdo_prefill_left == 0 {
                        m.pdo_prefill_left = m.effective_prefill_samples();
                    }
                }
                let extra = m
                    .pdo_prefill_left
                    .min(SOUND_PCM_PDO_MAX_BYTES.saturating_sub(step_samples));
                m.pdo_prefill_left = m.pdo_prefill_left.saturating_sub(extra);
                let mut want = step_samples + extra;
                if just_started && want == 0 {
                    want = SOUND_PCM_PDO_MAX_BYTES;
                    m.pdo_prefill_left = m.pdo_prefill_left.saturating_sub(want);
                }
                if want > 0 {
                    let mut bytes = Vec::with_capacity(want);
                    m.synth.render_ulaw(want, m.track_mask, &mut bytes);
                    let peak = bytes
                        .iter()
                        .map(|&u| ulaw_decode(u).abs())
                        .fold(0.0f32, f32::max);
                    m.peak_pct = (peak * 100.0).round().clamp(0.0, 100.0) as u8;
                    if !bytes.is_empty() {
                        m.samples_sent = m.samples_sent.saturating_add(bytes.len() as u64);
                        m.packets_sent = m.packets_sent.saturating_add(1);
                        let amp_a = (m.amplitude_a * master_volume)
                            .clamp(0.0, current_limit_a.max(0.05))
                            as f32;
                        if matches!(m.transport, EnsembleTransport::Jlink { .. }) {
                            m.jlink_pcm_buf.extend_from_slice(&bytes);
                        } else {
                            m.pdo_seq = (m.pdo_seq % 16_000_000) + 1;
                            let words = pack_pcm_pdo_words(
                                m.pdo_seq,
                                m.axis_mode,
                                true,
                                SOUND_PCM_SAMPLE_RATE_HZ,
                                (m.pdo_gen & 0xFF) as u8,
                                amp_a,
                                &bytes,
                            );
                            member_packets.insert(m.id, words);
                        }
                    }
                }
            } else if m.pdo_active || m.pdo_needs_stop {
                m.pdo_active = false;
                m.pdo_needs_stop = false;
                m.pdo_prefill_left = 0;
                m.peak_pct = 0;
                if matches!(m.transport, EnsembleTransport::Jlink { .. }) {
                    m.jlink_pcm_buf.clear();
                } else {
                    m.pdo_seq = (m.pdo_seq % 16_000_000) + 1;
                    let words = pack_pcm_pdo_words(
                        m.pdo_seq,
                        m.axis_mode,
                        false,
                        SOUND_PCM_SAMPLE_RATE_HZ,
                        (m.pdo_gen & 0xFF) as u8,
                        0.0,
                        &[],
                    );
                    member_packets.insert(m.id, words);
                }
            } else {
                m.peak_pct = 0;
            }
        }

        if let Some(pos) = pos_sample {
            self.position_s = pos;
        }
        let playback_ended = self.playing && !self.paused && !any_still_playing;
        if playback_ended {
            self.playing = false;
            self.paused = false;
            self.revision += 1;
        }

        let want_enable = any_synth_active || self.playing;
        self.flush_ethercat_buses(now, want_enable, &member_packets);
        self.flush_canfd_buses(now, want_enable, &member_packets);
        self.flush_jlink_member(now, want_enable, master_volume, current_limit_a);

        playback_ended
    }

    fn flush_ethercat_buses(
        &mut self,
        now: Instant,
        want_enable: bool,
        member_packets: &BTreeMap<u8, [u32; 9]>,
    ) {
        let mut failed_nics = Vec::new();
        for (nic, bus) in &mut self.ethercat_buses {
            for (&slave_pos, (member_id, mapping)) in &bus.slaves {
                let mut cur_sw = 0u16;
                if let Ok(Some(slice)) = bus.master.inputs_slice(slave_pos, &mut bus.rx_scratch)
                    && let Some(full) = mapping.unpack_tx(slice)
                {
                    cur_sw = u16::from_le_bytes([full[0], full[1]]);
                }
                let Some(m) = self.members.iter_mut().find(|m| m.id == *member_id) else {
                    continue;
                };
                m.statusword = cur_sw;
                m.drive_enabled = (cur_sw & 0x0004) != 0 && (cur_sw & 0x0008) == 0;
                let want_cw = if want_enable { 15u16 } else { 6u16 };
                let step_due = m
                    .last_enable_step_at
                    .is_none_or(|t| now.saturating_duration_since(t) >= Duration::from_millis(20));
                let eff_cw = if step_due {
                    m.last_enable_step_at = Some(now);
                    step_cia402_enable(want_cw, cur_sw, &[6, 7, 15])
                } else if m.drive_enabled && want_enable {
                    15u16
                } else {
                    6u16
                };
                m.cmd_seq = m.cmd_seq.wrapping_add(1).max(1);
                let pcm = member_packets.get(&m.id).copied();
                let cmd = build_ensemble_ethercat_cmd(eff_cw, 9, m.cmd_seq, pcm);
                let wire = mapping.pack_rx(&cmd);
                if bus.master.write_outputs(slave_pos, &wire).is_err() {
                    m.connected = false;
                    m.status = "EtherCAT 写输出失败".into();
                }
            }
            if let Err(e) = bus.master.exchange_periodic(2_000) {
                for (_, (member_id, _)) in &bus.slaves {
                    if let Some(m) = self.members.iter_mut().find(|m| m.id == *member_id) {
                        m.connected = false;
                        m.drive_enabled = false;
                        m.status = format!("EtherCAT 中断: {e}");
                    }
                }
                self.last_error = Some(format!("EtherCAT ({nic}): {e}"));
                failed_nics.push(nic.clone());
            }
        }
        for nic in failed_nics {
            self.ethercat_buses.remove(&nic);
        }
    }

    fn flush_canfd_buses(
        &mut self,
        now: Instant,
        want_enable: bool,
        member_packets: &BTreeMap<u8, [u32; 9]>,
    ) {
        let mut failed_adapters = Vec::new();
        for (adapter, bus) in &mut self.canfd_buses {
            let brs = bus.data_bps > bus.nominal_bps;
            if let Ok(frames) = bus.channel.receive_batch(0) {
                for f in frames {
                    for &(node_id, member_id) in &bus.node_members {
                        if f.id == 0x180u32 + u32::from(node_id) && f.data.len() >= 10 {
                            let sw = u16::from_le_bytes([f.data[8], f.data[9]]);
                            if let Some(m) = self.members.iter_mut().find(|m| m.id == member_id) {
                                m.statusword = sw;
                                m.drive_enabled = (sw & 0x0004) != 0 && (sw & 0x0008) == 0;
                            }
                        }
                    }
                }
            }
            let mut bus_ok = true;
            for &(node_id, member_id) in &bus.node_members {
                let Some(m) = self.members.iter_mut().find(|m| m.id == member_id) else {
                    continue;
                };
                let rx_due = m
                    .last_rxpdo_at
                    .is_none_or(|t| now.saturating_duration_since(t) >= Duration::from_millis(8));
                if rx_due {
                    m.last_rxpdo_at = Some(now);
                    m.cmd_seq = m.cmd_seq.wrapping_add(1).max(1);
                    let want_cw = if want_enable { 15u16 } else { 6u16 };
                    let eff_cw = if m.statusword != 0 {
                        step_cia402_enable(want_cw, m.statusword, &[6, 7, 15])
                    } else {
                        want_cw
                    };
                    let mut rx_buf = [0u8; 24];
                    rx_buf[0..4].copy_from_slice(&m.cmd_seq.to_le_bytes());
                    rx_buf[4..6].copy_from_slice(&eff_cw.to_le_bytes());
                    rx_buf[6] = 9u8;
                    if bus
                        .channel
                        .send_fd(0x200u32 + u32::from(node_id), false, brs, &rx_buf)
                        .is_err()
                    {
                        bus_ok = false;
                        break;
                    }
                }
                if let Some(words) = member_packets.get(&member_id) {
                    let pcm_buf = encode_ensemble_canfd_pcm_frame(words);
                    if bus
                        .channel
                        .send_fd(0x220u32 + u32::from(node_id), false, brs, &pcm_buf)
                        .is_err()
                    {
                        bus_ok = false;
                        break;
                    }
                }
            }
            if !bus_ok {
                for &(_, member_id) in &bus.node_members {
                    if let Some(m) = self.members.iter_mut().find(|m| m.id == member_id) {
                        m.connected = false;
                        m.drive_enabled = false;
                        m.status = "CAN-FD 发送中断".into();
                    }
                }
                failed_adapters.push(adapter.clone());
            }
        }
        for adapter in failed_adapters {
            self.canfd_buses.remove(&adapter);
        }
    }

    fn flush_jlink_member(
        &mut self,
        now: Instant,
        want_enable: bool,
        master_volume: f64,
        current_limit_a: f64,
    ) {
        let Some((member_id, jl)) = self.jlink_conn.as_ref() else {
            return;
        };
        let Some(m) = self.members.iter_mut().find(|m| m.id == *member_id) else {
            return;
        };
        let EnsembleTransport::Jlink {
            mailbox_addr,
            pcm_addr,
            ..
        } = m.transport
        else {
            return;
        };
        let rx_due = m
            .last_rxpdo_at
            .is_none_or(|t| now.saturating_duration_since(t) >= Duration::from_millis(10));
        if rx_due && mailbox_addr != 0 && m.jlink_mbox_valid {
            m.last_rxpdo_at = Some(now);
            let mut fb = [0u8; 256];
            if jl.read(mailbox_addr, &mut fb).is_ok()
                && mailbox::valid_seqlock_snapshot(&fb, mailbox::DEFAULT_MAGIC)
                && !mailbox::has_foreign_owner(&fb, ENSEMBLE_SESSION_ID)
            {
                let sw = mailbox::word(&fb, 124) as u16;
                let accepted_commit = mailbox::word(&fb, 112);
                m.statusword = sw;
                m.drive_enabled = (sw & 0x0004) != 0 && (sw & 0x0008) == 0;
                let want_cw = if want_enable { 15u16 } else { 6u16 };
                let eff_cw = step_cia402_enable(want_cw, sw, &[6, 7, 15]);
                m.jlink_commit = (m.jlink_commit.max(accepted_commit) & !1)
                    .wrapping_add(2)
                    .max(2);
                m.cmd_seq = m.cmd_seq.wrapping_add(1).max(1);
                let req = build_ensemble_jlink_request(m.jlink_commit, m.cmd_seq, eff_cw, 9);
                let _ = jl.write(mailbox_addr + 12, &(m.jlink_commit - 1).to_le_bytes());
                let _ = jl.write(mailbox_addr + 16, &req[4..88]);
                let _ = jl.write(mailbox_addr + 12, &req[0..4]);
            }
        }
        if !m.jlink_verified_pcm || pcm_addr == 0 {
            return;
        }
        if !m.synth.is_active() {
            if m.jlink_stream_active {
                let _ = jl.write(pcm_addr + 16, &0u32.to_le_bytes());
                m.jlink_stream_active = false;
            }
            m.jlink_pcm_buf.clear();
            return;
        }
        let push_due = !m.jlink_stream_active
            || m.jlink_pcm_buf.len() >= 128
            || m.jlink_last_push_at
                .is_none_or(|t| now.saturating_duration_since(t) >= Duration::from_millis(6));
        if !push_due || m.jlink_pcm_buf.is_empty() {
            return;
        }
        m.jlink_last_push_at = Some(now);
        let amp_a = (m.amplitude_a * master_volume).clamp(0.0, current_limit_a.max(0.05)) as f32;
        let flags = SOUND_PCM_FLAG_ACTIVE | m.axis_mode.pcm_flags();
        if !m.jlink_stream_active {
            let take = m.jlink_pcm_buf.len().min(SOUND_PCM_RING_SIZE - 1);
            let chunk: Vec<u8> = m.jlink_pcm_buf.drain(..take).collect();
            m.pdo_gen = m.pdo_gen.wrapping_add(1).max(1);
            m.jlink_write_pos = 0;
            let _ = jl.write(pcm_addr + 16, &0u32.to_le_bytes());
            if write_ensemble_jlink_ring(jl, pcm_addr, 0, &chunk).is_ok() {
                m.jlink_write_pos = chunk.len() as u32;
                let mut tail_hdr = [0u8; 12];
                tail_hdr[0..4].copy_from_slice(&amp_a.to_le_bytes());
                tail_hdr[4..8].copy_from_slice(&0u32.to_le_bytes());
                tail_hdr[8..12].copy_from_slice(&0u32.to_le_bytes());
                let mut head_hdr = [0u8; 16];
                head_hdr[0..4].copy_from_slice(&SOUND_PCM_SAMPLE_RATE_HZ.to_le_bytes());
                head_hdr[4..8].copy_from_slice(&0u32.to_le_bytes());
                head_hdr[8..12].copy_from_slice(&m.pdo_gen.to_le_bytes());
                head_hdr[12..16].copy_from_slice(&m.jlink_write_pos.to_le_bytes());
                if jl.write(pcm_addr + 32, &tail_hdr).is_ok()
                    && jl.write(pcm_addr + 12, &head_hdr).is_ok()
                    && jl.write(pcm_addr + 16, &flags.to_le_bytes()).is_ok()
                {
                    m.jlink_stream_active = true;
                }
            }
        } else {
            let mut rp_buf = [0u8; 4];
            let free = if jl.read(pcm_addr + 28, &mut rp_buf).is_ok() {
                let read_pos = u32::from_le_bytes(rp_buf);
                let buffered = (m.jlink_write_pos.wrapping_sub(read_pos) as usize)
                    .min(SOUND_PCM_RING_SIZE - 1);
                (SOUND_PCM_RING_SIZE - 1).saturating_sub(buffered)
            } else {
                SOUND_PCM_RING_SIZE / 2
            };
            let take = m.jlink_pcm_buf.len().min(free);
            if take > 0 {
                let chunk: Vec<u8> = m.jlink_pcm_buf.drain(..take).collect();
                if write_ensemble_jlink_ring(jl, pcm_addr, m.jlink_write_pos, &chunk).is_ok() {
                    m.jlink_write_pos = m.jlink_write_pos.wrapping_add(chunk.len() as u32);
                    let _ = jl.write(pcm_addr + 32, &amp_a.to_le_bytes());
                    let _ = jl.write(pcm_addr + 16, &flags.to_le_bytes());
                    let _ = jl.write(pcm_addr + 24, &m.jlink_write_pos.to_le_bytes());
                }
            }
            if m.jlink_pcm_buf.len() > SOUND_PCM_RING_SIZE {
                let excess = m.jlink_pcm_buf.len() - SOUND_PCM_RING_SIZE;
                m.jlink_pcm_buf.drain(..excess);
            }
        }
    }

    pub fn to_full_json(&self) -> Value {
        json!({
            "connected": self.is_connected(),
            "playing": self.playing,
            "paused": self.paused,
            "positionS": (self.position_s * 1000.0).round() / 1000.0,
            "revision": self.revision,
            "error": self.last_error,
            "members": self.members.iter().map(EnsembleMember::to_json).collect::<Vec<_>>(),
            "discovered": self.discovered.iter().map(EnsembleCandidate::to_json).collect::<Vec<_>>(),
        })
    }

    pub fn to_fast_json(&self) -> Value {
        json!({
            "connected": self.is_connected(),
            "playing": self.playing,
            "paused": self.paused,
            "positionS": (self.position_s * 1000.0).round() / 1000.0,
            "revision": self.revision,
            "members": self.members.iter().map(EnsembleMember::to_fast_json).collect::<Vec<_>>(),
        })
    }
}

pub(super) fn build_ensemble_ethercat_cmd(
    controlword: u16,
    mode: i8,
    sequence: u32,
    pcm_pdo: Option<[u32; 9]>,
) -> [u8; ETHERCAT_RX_BYTES] {
    let mut cmd = [0u8; ETHERCAT_RX_BYTES];
    cmd[0..2].copy_from_slice(&controlword.to_le_bytes());
    cmd[2] = mode as u8;
    cmd[3] = 0;
    cmd[4..8].copy_from_slice(&sequence.to_le_bytes());
    if let Some(words) = pcm_pdo {
        for (i, &w) in words.iter().enumerate() {
            let off = 32 + i * 4;
            cmd[off..off + 4].copy_from_slice(&w.to_le_bytes());
        }
    }
    cmd
}

pub(super) fn encode_ensemble_canfd_pcm_frame(words: &[u32; 9]) -> [u8; 48] {
    let mut buf = [0u8; 48];
    for (i, &w) in words.iter().enumerate() {
        buf[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
    }
    buf
}

fn build_ensemble_jlink_request(commit: u32, seq: u32, controlword: u16, mode: i8) -> [u8; 88] {
    build_ensemble_jlink_frame(commit, seq, 1, controlword, mode)
}

fn build_ensemble_jlink_release(commit: u32, seq: u32) -> [u8; 88] {
    build_ensemble_jlink_frame(commit, seq, 0, 6, 9)
}

fn build_ensemble_jlink_frame(
    commit: u32,
    seq: u32,
    request_code: u32,
    controlword: u16,
    mode: i8,
) -> [u8; 88] {
    let mut req = [0u8; 88];
    req[0..4].copy_from_slice(&commit.to_le_bytes());
    req[4..8].copy_from_slice(&ENSEMBLE_SESSION_ID.to_le_bytes());
    req[8..12].copy_from_slice(&500_000u32.to_le_bytes());
    req[12..16].copy_from_slice(&request_code.to_le_bytes());
    req[20..22].copy_from_slice(&controlword.to_le_bytes());
    req[22] = mode as u8;
    req[24..28].copy_from_slice(&seq.to_le_bytes());
    let crc = RtlinkDaemonState::seqlock_crc(&[&req[..16], &req[20..]]);
    req[16..20].copy_from_slice(&crc.to_le_bytes());
    req
}

fn write_ensemble_jlink_ring(
    jl: &Jlink,
    pcm_addr: u32,
    start_pos: u32,
    data: &[u8],
) -> Result<(), String> {
    let ring_base = pcm_addr + SOUND_PCM_HEADER_BYTES as u32;
    let mut written = 0usize;
    while written < data.len() {
        let pos = ((start_pos as usize) + written) & SOUND_PCM_RING_MASK;
        let to_end = SOUND_PCM_RING_SIZE - pos;
        let take = (data.len() - written).min(to_end).min(384);
        jl.write(ring_base + pos as u32, &data[written..written + take])?;
        written += take;
    }
    Ok(())
}

fn read_ensemble_pdo_assign(
    master: &mut ethercat::Master,
    slave: u16,
    assign_index: u16,
) -> Option<Vec<u16>> {
    let count = *master.sdo_read(slave, assign_index, 0).ok()?.first()? as usize;
    if count == 0 || count > 16 {
        return None;
    }
    let mut groups = Vec::with_capacity(count);
    for sub in 1..=count {
        let bytes = master.sdo_read(slave, assign_index, sub as u8).ok()?;
        let pdo = u16::from_le_bytes(bytes.get(..2)?.try_into().ok()?);
        groups.push(pdo);
    }
    Some(groups)
}

fn write_ensemble_pdo_assign(
    master: &mut ethercat::Master,
    slave: u16,
    assign_index: u16,
    groups: &[u16],
) -> Result<(), String> {
    master.sdo_write(slave, assign_index, 0, &[0u8])?;
    for (i, &pdo) in groups.iter().enumerate() {
        master.sdo_write(slave, assign_index, (i + 1) as u8, &pdo.to_le_bytes())?;
    }
    master.sdo_write(slave, assign_index, 0, &[groups.len() as u8])
}

#[cfg(test)]
pub(super) fn default_ethercat_standard_groups() -> ([u16; 2], [u16; 3]) {
    (
        [RX_PDO_CONTROL, RX_PDO_TUNING],
        [TX_PDO_FEEDBACK, TX_PDO_ECHO, TX_PDO_DIAGNOSTICS],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rt_shared::sound::SOUND_PCM_PDO_MAGIC_BASE;

    #[test]
    fn ensemble_auto_assign_distributes_tracks_for_1_to_5_motors() {
        for count in 1..=5usize {
            let mut host = EnsembleHost::new();
            let mut proj = BandProject::demo("rock");
            for i in 0..count {
                host.add_member(
                    format!("Motor {}", i + 1),
                    EnsembleTransport::Virtual,
                    None,
                    None,
                    None,
                    None,
                );
            }
            host.auto_assign_tracks(&mut proj);
            let union_mask: u8 = host.members.iter().fold(0u8, |acc, m| acc | m.track_mask);
            assert_eq!(union_mask, BAND_ALL_TRACKS_MASK);
            for m in &host.members {
                assert_ne!(m.track_mask, 0);
            }
            for role in BandRole::ALL {
                assert!(proj.track(role).motor_target.is_some());
            }
        }
    }

    #[test]
    fn ensemble_hybrid_multi_motor_renders_isolated_stems_in_lockstep_and_stops_cleanly() {
        let mut host = EnsembleHost::new();
        let mut proj = BandProject::demo("rock");
        let id_rhythm = host.add_member(
            "NEO EtherCAT #1".into(),
            EnsembleTransport::Virtual,
            Some(0b0_0011),
            Some(0.6),
            Some(SoundAxisMode::D),
            Some(0.0),
        );
        let id_harmony = host.add_member(
            "YITA CAN-FD #1".into(),
            EnsembleTransport::Virtual,
            Some(0b0_1100),
            Some(0.55),
            Some(SoundAxisMode::D),
            Some(4.0),
        );
        let id_vocal = host.add_member(
            "YITA EtherCAT #2".into(),
            EnsembleTransport::Virtual,
            Some(0b1_0000),
            Some(0.5),
            Some(SoundAxisMode::Q),
            Some(-4.0),
        );
        host.sync_project_motor_targets(&mut proj);
        assert_eq!(proj.track(BandRole::Drums).motor_target, Some(id_rhythm));
        assert_eq!(proj.track(BandRole::Guitar).motor_target, Some(id_harmony));
        assert_eq!(proj.track(BandRole::Vocal).motor_target, Some(id_vocal));

        assert_eq!(host.connect().unwrap(), 3);
        host.sync_project(&proj, false, 1.0, 0, ToneSettings::default());
        host.start_or_resume(0.0);

        let t0 = Instant::now();
        let mut max_peaks = [0u8; 3];
        for ms in 1..=250u64 {
            let _ = host.tick(t0 + Duration::from_millis(ms), 1.0, 2.0);
            for (i, m) in host.members.iter().enumerate() {
                max_peaks[i] = max_peaks[i].max(m.peak_pct);
            }
        }
        assert!(max_peaks[0] > 5, "rhythm stem silent");
        assert!(max_peaks[1] > 5, "harmony stem silent");
        assert!(max_peaks[2] > 5, "vocal stem silent");

        let s0 = host.members[0].samples_sent;
        let s1 = host.members[1].samples_sent;
        let s2 = host.members[2].samples_sent;
        assert_eq!(s1 - s0, 64, "latency offset +4ms should add 64 samples");
        assert_eq!(
            s0 - s2,
            64,
            "latency offset -4ms should subtract 64 samples"
        );

        host.stop();
        let _ = host.tick(t0 + Duration::from_millis(251), 1.0, 2.0);
        assert!(!host.playing);
        assert!(
            host.members
                .iter()
                .all(|m| !m.pdo_active && m.peak_pct == 0)
        );
    }

    #[test]
    fn ensemble_ethercat_and_canfd_frame_encoding_matches_firmware_protocol() {
        let (rx, tx) = default_ethercat_standard_groups();
        let mapping = EthercatPdoMapping::from_assigned(&rx, &tx).unwrap();
        assert_eq!(mapping.rx_bytes, 68);
        assert!(mapping.has_rx_tuning());

        let words = pack_pcm_pdo_words(
            42,
            SoundAxisMode::D,
            true,
            SOUND_PCM_SAMPLE_RATE_HZ,
            3,
            0.5,
            &[0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88],
        );
        let cmd = build_ensemble_ethercat_cmd(15, 9, 77, Some(words));
        let wire = mapping.pack_rx(&cmd);
        assert_eq!(wire.len(), 68);
        assert_eq!(u16::from_le_bytes([wire[0], wire[1]]), 15);
        assert_eq!(wire[2] as i8, 9);
        assert_eq!(u32::from_le_bytes(wire[4..8].try_into().unwrap()), 77);
        let magic = f32::from_bits(u32::from_le_bytes(wire[52..56].try_into().unwrap()));
        assert!((magic - SOUND_PCM_PDO_MAGIC_BASE).abs() < 0.01);
        let hdr = u32::from_le_bytes(wire[56..60].try_into().unwrap());
        assert_eq!(hdr & 0x1F, 8);
        assert_ne!(hdr & 0x20, 0);

        let canfd_buf = encode_ensemble_canfd_pcm_frame(&words);
        assert_eq!(&canfd_buf[0..36], &wire[32..68]);
        assert!(canfd_buf[36..48].iter().all(|&b| b == 0));
    }

    #[test]
    fn ensemble_scan_preserves_active_candidates_and_skips_occupied_buses() {
        let cfg = EnsembleScanConfig {
            preferred_nic: "eth-active".into(),
            network_adapters: vec![json!({"value": "eth-active"})],
            skip_ethercat_nics: vec!["eth-active".into()],
            preferred_canfd_adapter: "zlg-0".into(),
            skip_canfd_adapters: vec!["zlg-0".into()],
            skip_all_canfd: true,
            canfd_nominal_bps: 1_000_000,
            canfd_data_bps: 4_000_000,
            canfd_termination: true,
            default_jlink_device: "HPM5E3YxGNx".into(),
            default_jlink_iface: "SWD".into(),
            default_mailbox_addr: 0xF020_0000,
            default_pcm_addr: 0xF020_1000,
            known_jlink_probes: vec![609021416],
            existing_candidates: vec![
                EnsembleCandidate {
                    label: "YITA_100P_C".into(),
                    detail: "从站 #1".into(),
                    transport: EnsembleTransport::Ethercat {
                        nic: "eth-active".into(),
                        slave_pos: 1,
                    },
                },
                EnsembleCandidate {
                    label: "YITA_100P_C".into(),
                    detail: "从站 #1".into(),
                    transport: EnsembleTransport::Ethercat {
                        nic: "eth-active".into(),
                        slave_pos: 1,
                    },
                },
            ],
        };
        let found = EnsembleHost::probe_candidates(&cfg);
        assert_eq!(
            found
                .iter()
                .filter(|c| matches!(c.transport, EnsembleTransport::Ethercat { .. }))
                .count(),
            1
        );
        assert!(
            found
                .iter()
                .any(|c| matches!(c.transport, EnsembleTransport::Jlink { .. }))
        );
    }

    #[test]
    fn ensemble_prepare_open_commit_rejects_stale_revision() {
        let mut host = EnsembleHost::new();
        host.add_member(
            "Virtual #1".into(),
            EnsembleTransport::Virtual,
            None,
            None,
            None,
            None,
        );
        let (old_hw, plan, rev) = host.prepare_connect().unwrap();
        old_hw.close();
        let outcome = EnsembleHost::open_plan(plan);
        host.revision += 1;
        let err = host.commit_connect(rev, outcome);
        assert!(err.is_err());
        let (msg, leftover) = err.unwrap_err();
        leftover.close();
        assert!(msg.contains("合奏配置已变化"));
        assert!(!host.is_connected());
    }

    #[test]
    fn band_offlock_dispatch_connects_disconnects_and_roundtrips_project() {
        let state = StateMutex::new(RtlinkDaemonState::initialize(None, None));
        sdo::dispatch(
            &state,
            "band.ensemble_add",
            &json!({"transport": "virtual"}),
        )
        .unwrap();
        let conn = sdo::dispatch(&state, "band.ensemble_connect", &json!({})).unwrap();
        assert_eq!(conn["sound"]["band"]["ensemble"]["connected"], true);

        let dir = std::env::temp_dir().join("rtlink_band_offlock_test");
        let _ = std::fs::create_dir_all(&dir);
        let proj_path = dir.join("test.band.json");
        let wav_path = dir.join("test.wav");

        sdo::dispatch(&state, "band.save_project", &json!({"path": proj_path})).unwrap();
        sdo::dispatch(&state, "band.load_project", &json!({"path": proj_path})).unwrap();
        sdo::dispatch(
            &state,
            "band.export_wav",
            &json!({"path": wav_path, "sampleRateHz": 8000}),
        )
        .unwrap();
        assert!(wav_path.is_file());

        let disc = sdo::dispatch(&state, "band.ensemble_disconnect", &json!({})).unwrap();
        assert_eq!(disc["sound"]["band"]["ensemble"]["connected"], false);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
