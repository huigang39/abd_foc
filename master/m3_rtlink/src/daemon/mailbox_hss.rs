use super::*;
use crate::jlink::{ffi::HssBlock, hss::Stream as HssStream};

const HSS_RETRY_BACKOFF: Duration = Duration::from_millis(250);
const HSS_WATCHDOG_TIMEOUT: Duration = Duration::from_millis(700);
const HSS_CTRL_INTERVAL: Duration = Duration::from_millis(14);
const HSS_HIGH_RATE_CTRL_INTERVAL: Duration = Duration::from_millis(16);
const HSS_CTRL_PARAM_INTERVAL: Duration = Duration::from_millis(4);
const HSS_START_BUDGET: Duration = Duration::from_millis(35);
const HSS_MAX_CONSECUTIVE_FAILURES: u32 = 5;
const DMR_BURST_BUDGET: Duration = Duration::from_micros(1_800);
const DMR_BURST_MAX_FRAMES: u32 = 256;
const MAILBOX_PARAM_SEQ_OFFSET: u32 = 184;
const MAILBOX_PARAM_VALUES_START: u32 = 192;
const MAILBOX_ELECTRICAL_ANGLE_OFFSET: u32 = 212;
const MAILBOX_PARAM_VALUES_END: u32 = 224;
const MAILBOX_ECHO_FLAGS_OFFSET: u32 = 236;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HssSlotSource {
    TxPdo(usize),
    RxPdo(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct HssChannelSlot {
    source: HssSlotSource,
    key: String,
    payload_off: usize,
    requires_param_idle: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct HssPowerCols {
    col_vel: Option<usize>,
    col_load_trq: Option<usize>,
    col_em_trq: Option<usize>,
    col_id: Option<usize>,
    col_iq: Option<usize>,
    col_in: Option<usize>,
    col_out: Option<usize>,
    col_loss: Option<usize>,
}

impl HssPowerCols {
    fn has_any(&self) -> bool {
        self.col_in.is_some() || self.col_out.is_some() || self.col_loss.is_some()
    }
}

#[derive(Clone, Copy, Debug)]
struct HssPowerContext {
    statusword: u16,
    valid_flags: u8,
    phase_r_ohm: f64,
    has_fw_input_power: bool,
}

#[derive(Clone, Debug)]
pub(super) struct HssPlan {
    blocks: Vec<HssBlock>,
    block_ranges: Vec<(u32, usize, usize)>,
    payload_size: usize,
    slots: Vec<HssChannelSlot>,
    param_seq_payload_off: Option<usize>,
    echo_flags_payload_off: Option<usize>,
    target_hz: u32,
    speed_khz: u32,
    profile_revision: u64,
    requested_keys: Vec<String>,
}

fn hss_mailbox_offset(entry: &ObjectEntry) -> Option<u32> {
    let key = entry.key();
    if key == "completed_calibrations" {
        return None;
    }
    if let Some(off) = entry.effective_mailbox_offset() {
        return Some(off);
    }
    (key == "electrical_angle_rad").then_some(MAILBOX_ELECTRICAL_ANGLE_OFFSET)
}

fn requires_param_idle(offset: u32) -> bool {
    (MAILBOX_PARAM_VALUES_START..MAILBOX_PARAM_VALUES_END).contains(&offset)
}

fn preferred_rank(entry: &ObjectEntry, preferred: &[String]) -> Option<usize> {
    let key = entry.key();
    preferred
        .iter()
        .position(|wanted| wanted == key || wanted == &entry.name)
}

fn hss_value_plausible(key: &str, v: f64) -> bool {
    if !v.is_finite() {
        return false;
    }
    match key {
        "electrical_angle_rad" => v.abs() <= 7.0,
        "inverter_temp_c" | "motor_temp_c" => (-100.0..=500.0).contains(&v),
        "bus_voltage_v" => (-10.0..=2_000.0).contains(&v),
        "iq_a" | "id_a" | "rx_iq_a" | "rx_id_a" => v.abs() <= 10_000.0,
        "load_torque_nm" | "em_torque_nm" | "rx_torque_nm" => v.abs() <= 100_000.0,
        _ => v.abs() <= 1_000_000.0,
    }
}

pub(super) fn auto_swd_ceiling_khz(sample_hz: f64) -> u32 {
    if sample_hz > 15_000.0 {
        30_000
    } else if sample_hz > 2_000.0 {
        20_000
    } else {
        12_000
    }
}

fn hss_rate_ladder(requested_hz: u32) -> Vec<u32> {
    const STEPS: &[u32] = &[
        50_000, 40_000, 33_333, 28_571, 25_000, 20_000, 16_666, 14_285, 12_500, 10_000, 8_000,
        5_000, 4_000, 2_000, 1_000, 500, 250, 100, 50, 20, 10,
    ];
    let clamped = requested_hz.clamp(10, 50_000);
    let mut ladder = vec![clamped];
    for &step in STEPS {
        if step < *ladder.last().unwrap() {
            ladder.push(step);
        }
    }
    ladder
}

impl HssPlan {
    fn default_channel_priority(key: &str) -> usize {
        match key {
            "iq_a" => 0,
            "output_velocity_rad_s" => 1,
            "load_torque_nm" => 2,
            "em_torque_nm" => 3,
            "output_position_rad" => 4,
            "motor_position_rad" => 5,
            "motor_velocity_rpm" => 6,
            "bus_voltage_v" => 7,
            "electrical_angle_rad" => 8,
            "id_a" => 9,
            "inverter_temp_c" => 10,
            "motor_temp_c" => 11,
            _ => 100,
        }
    }

    pub(super) fn build(
        profile: &DeviceProfile,
        target_hz: u32,
        speed_khz: u32,
        profile_revision: u64,
        preferred_channels: &[String],
    ) -> Option<Self> {
        let mbox_base = profile.mailbox_base_address()?;
        let mut candidates: Vec<(HssSlotSource, u32, &str, u8, usize)> = Vec::new();
        for (idx, entry) in profile.pdo.txpdo.iter().enumerate() {
            let Some(off) = hss_mailbox_offset(entry) else {
                continue;
            };
            if off < 124 || off + 4 > 256 || !off.is_multiple_of(4) {
                continue;
            }
            if !entry.data_type.eq_ignore_ascii_case("f32") {
                continue;
            }
            let key = entry.key();
            let (tier, rank) = match preferred_rank(entry, preferred_channels) {
                Some(r) => (0u8, r),
                None => (1u8, Self::default_channel_priority(key)),
            };
            candidates.push((HssSlotSource::TxPdo(idx), off, key, tier, rank));
        }
        for (idx, entry) in profile.pdo.rxpdo.iter().enumerate() {
            if entry.writable || !entry.key().starts_with("rx_") {
                continue;
            }
            if !entry.data_type.eq_ignore_ascii_case("f32") {
                continue;
            }
            let Some(rank) = preferred_rank(entry, preferred_channels) else {
                continue;
            };
            let Some(off) = entry.effective_mailbox_offset() else {
                continue;
            };
            if off < 12 || off + 4 > 256 || !off.is_multiple_of(4) {
                continue;
            }
            candidates.push((HssSlotSource::RxPdo(idx), off, entry.key(), 0u8, rank));
        }
        if candidates.is_empty() {
            return None;
        }
        let has_power_in_or_loss = profile
            .pdo
            .txpdo
            .iter()
            .any(|e| matches!(e.key(), "input_power_w" | "loss_power_w"));
        let pref_in_or_loss = profile
            .pdo
            .txpdo
            .iter()
            .filter(|e| matches!(e.key(), "input_power_w" | "loss_power_w"))
            .filter_map(|e| preferred_rank(e, preferred_channels))
            .min();
        let pref_out_or_loss = profile
            .pdo
            .txpdo
            .iter()
            .filter(|e| matches!(e.key(), "output_power_w" | "loss_power_w"))
            .filter_map(|e| preferred_rank(e, preferred_channels))
            .min();
        if let Some(p_rank) = pref_out_or_loss {
            for cand in &mut candidates {
                if matches!(
                    cand.2,
                    "output_velocity_rad_s" | "load_torque_nm" | "em_torque_nm"
                ) && (cand.3 > 0 || cand.4 > p_rank)
                {
                    cand.3 = 0;
                    cand.4 = p_rank;
                }
            }
        }
        candidates.sort_by_key(|&(_, off, _, tier, rank)| (tier, rank, off));

        let (base_max_blocks, max_bytes): (usize, u32) = if target_hz >= 40_000 {
            (1, 12)
        } else if target_hz >= 26_500 {
            (1, 16)
        } else if target_hz >= 20_000 {
            (1, 20)
        } else if target_hz >= 14_000 {
            (1, 32)
        } else if target_hz >= 6_000 {
            (2, 40)
        } else {
            (8, 96)
        };
        let pref_max_blocks: usize = if target_hz >= 40_000 {
            2
        } else if target_hz >= 6_000 {
            4
        } else {
            8
        };

        let mut preferred_offsets = Vec::new();
        let mut fallback_offsets = Vec::new();
        for &(_, off, _, tier, _) in &candidates {
            let bucket = if tier == 0 {
                &mut preferred_offsets
            } else {
                &mut fallback_offsets
            };
            if !bucket.contains(&off) {
                bucket.push(off);
            }
        }
        if has_power_in_or_loss {
            if pref_in_or_loss.is_some() {
                if !preferred_offsets.contains(&MAILBOX_ECHO_FLAGS_OFFSET) {
                    preferred_offsets.push(MAILBOX_ECHO_FLAGS_OFFSET);
                }
            } else if !preferred_offsets.contains(&MAILBOX_ECHO_FLAGS_OFFSET)
                && !fallback_offsets.contains(&MAILBOX_ECHO_FLAGS_OFFSET)
            {
                fallback_offsets.push(MAILBOX_ECHO_FLAGS_OFFSET);
            }
        }

        let mut spans: Vec<(u32, u32)> = Vec::new();
        let mut chosen_offsets: Vec<u32> = Vec::new();
        if base_max_blocks == 1 {
            if preferred_offsets.is_empty() {
                let mut start = candidates[0].1;
                let mut end = start + 4;
                chosen_offsets.push(start);
                for &off in &fallback_offsets[1..] {
                    let new_start = start.min(off);
                    let new_end = end.max(off + 4);
                    if new_end - new_start <= max_bytes {
                        start = new_start;
                        end = new_end;
                        chosen_offsets.push(off);
                    }
                }
                spans.push((start, end));
            } else {
                for &off in &preferred_offsets {
                    let mut trial = chosen_offsets.clone();
                    trial.push(off);
                    trial.sort_unstable();
                    trial.dedup();
                    let single_len = trial.last().unwrap() + 4 - trial.first().unwrap();
                    if single_len <= max_bytes {
                        chosen_offsets = trial;
                        spans = vec![(
                            *chosen_offsets.first().unwrap(),
                            *chosen_offsets.last().unwrap() + 4,
                        )];
                        continue;
                    }
                    let merged = coalesce_spans(&trial, 8, 64);
                    let total_bytes: u32 = merged.iter().map(|(s, e)| e - s).sum();
                    if merged.len() <= pref_max_blocks && total_bytes <= max_bytes {
                        chosen_offsets = trial;
                        spans = merged;
                    }
                }
                if spans.is_empty() {
                    let first = preferred_offsets[0];
                    chosen_offsets.push(first);
                    spans.push((first, first + 4));
                } else if target_hz < 40_000 && spans.len() == 1 {
                    let (mut start, mut end) = spans[0];
                    for &off in &fallback_offsets {
                        let new_start = start.min(off);
                        let new_end = end.max(off + 4);
                        if new_end - new_start <= max_bytes {
                            start = new_start;
                            end = new_end;
                            if !chosen_offsets.contains(&off) {
                                chosen_offsets.push(off);
                            }
                        }
                    }
                    spans[0] = (start, end);
                }
            }
        } else {
            for &off in &preferred_offsets {
                let mut trial = chosen_offsets.clone();
                trial.push(off);
                trial.sort_unstable();
                trial.dedup();
                let merged = coalesce_spans(&trial, 8, 64);
                let total_bytes: u32 = merged.iter().map(|(s, e)| e - s).sum();
                if merged.len() <= pref_max_blocks && total_bytes <= max_bytes {
                    chosen_offsets = trial;
                    spans = merged;
                }
            }
            let fallback_block_limit = base_max_blocks.max(spans.len());
            for &off in &fallback_offsets {
                let mut trial = chosen_offsets.clone();
                trial.push(off);
                trial.sort_unstable();
                trial.dedup();
                let merged = coalesce_spans(&trial, 8, 64);
                let total_bytes: u32 = merged.iter().map(|(s, e)| e - s).sum();
                if merged.len() <= fallback_block_limit && total_bytes <= max_bytes {
                    chosen_offsets = trial;
                    spans = merged;
                }
            }
            if spans.is_empty() {
                let first = candidates[0].1;
                chosen_offsets.push(first);
                spans.push((first, first + 4));
            } else if chosen_offsets.iter().any(|&off| requires_param_idle(off)) {
                let mut trial = chosen_offsets;
                trial.push(MAILBOX_PARAM_SEQ_OFFSET);
                trial.sort_unstable();
                trial.dedup();
                let merged = coalesce_spans(&trial, 8, 64);
                let total_bytes: u32 = merged.iter().map(|(s, e)| e - s).sum();
                let limit = if target_hz >= 6_000 {
                    spans.len()
                } else {
                    base_max_blocks.max(spans.len())
                };
                if merged.len() <= limit && total_bytes <= max_bytes {
                    spans = merged;
                }
            }
        }

        let mut blocks = Vec::with_capacity(spans.len());
        let mut block_ranges = Vec::with_capacity(spans.len());
        let mut span_payload_offsets = Vec::with_capacity(spans.len());
        let mut payload_size = 0usize;
        for &(start, end) in &spans {
            let len = end - start;
            let addr = mbox_base.checked_add(start)?;
            blocks.push(HssBlock::new(addr, len).ok()?);
            block_ranges.push((addr, len as usize, payload_size));
            span_payload_offsets.push((start, end, payload_size));
            payload_size += len as usize;
        }

        let param_seq_payload_off = span_payload_offsets
            .iter()
            .find(|&&(s, e, _)| MAILBOX_PARAM_SEQ_OFFSET >= s && MAILBOX_PARAM_SEQ_OFFSET + 4 <= e)
            .map(|&(s, _, base)| base + (MAILBOX_PARAM_SEQ_OFFSET - s) as usize);
        let echo_flags_payload_off = span_payload_offsets
            .iter()
            .find(|&&(s, e, _)| {
                MAILBOX_ECHO_FLAGS_OFFSET >= s && MAILBOX_ECHO_FLAGS_OFFSET + 4 <= e
            })
            .map(|&(s, _, base)| base + (MAILBOX_ECHO_FLAGS_OFFSET - s) as usize);

        let mut slots = Vec::new();
        for (idx, entry) in profile.pdo.txpdo.iter().enumerate() {
            let Some(off) = hss_mailbox_offset(entry) else {
                continue;
            };
            if !entry.data_type.eq_ignore_ascii_case("f32") || !off.is_multiple_of(4) {
                continue;
            }
            if let Some(&(s, _, base_payload)) = span_payload_offsets
                .iter()
                .find(|&&(s, e, _)| off >= s && off + 4 <= e)
            {
                slots.push(HssChannelSlot {
                    source: HssSlotSource::TxPdo(idx),
                    key: entry.key().to_owned(),
                    payload_off: base_payload + (off - s) as usize,
                    requires_param_idle: requires_param_idle(off),
                });
            }
        }
        for (idx, entry) in profile.pdo.rxpdo.iter().enumerate() {
            if entry.writable || !entry.key().starts_with("rx_") {
                continue;
            }
            if !entry.data_type.eq_ignore_ascii_case("f32") {
                continue;
            }
            let Some(off) = entry.effective_mailbox_offset() else {
                continue;
            };
            if !off.is_multiple_of(4) {
                continue;
            }
            if let Some(&(s, _, base_payload)) = span_payload_offsets
                .iter()
                .find(|&&(s, e, _)| off >= s && off + 4 <= e)
            {
                slots.push(HssChannelSlot {
                    source: HssSlotSource::RxPdo(idx),
                    key: entry.key().to_owned(),
                    payload_off: base_payload + (off - s) as usize,
                    requires_param_idle: false,
                });
            }
        }
        if slots.is_empty() {
            return None;
        }
        Some(Self {
            blocks,
            block_ranges,
            payload_size,
            slots,
            param_seq_payload_off,
            echo_flags_payload_off,
            target_hz,
            speed_khz,
            profile_revision,
            requested_keys: preferred_channels.to_vec(),
        })
    }

    #[cfg(test)]
    fn has_slot(&self, key: &str) -> bool {
        self.slots.iter().any(|slot| slot.key == key)
    }

    fn same_layout(&self, other: &Self) -> bool {
        self.payload_size == other.payload_size
            && self.block_ranges == other.block_ranges
            && self.param_seq_payload_off == other.param_seq_payload_off
            && self.echo_flags_payload_off == other.echo_flags_payload_off
            && self.slots == other.slots
    }

    fn matches(
        &self,
        target_hz: u32,
        speed_khz: u32,
        profile_revision: u64,
        requested_keys: &[String],
    ) -> bool {
        self.target_hz == target_hz
            && self.speed_khz == speed_khz
            && self.profile_revision == profile_revision
            && self.requested_keys == requested_keys
    }

    fn apply_payload(
        &self,
        txpdo: &[ObjectEntry],
        rxpdo: &[ObjectEntry],
        col_map: &[(HssSlotSource, usize, usize, bool)],
        payload: &[u8],
        fallback_param_idle: bool,
        rx_trq_conv: &motion::RxTorqueConverter,
        row: &mut [f64],
    ) {
        let param_idle = self
            .param_seq_payload_off
            .and_then(|off| payload.get(off..off + 4))
            .map(|bytes| u32::from_le_bytes(bytes.try_into().unwrap()) == 0)
            .unwrap_or(fallback_param_idle);
        for &(source, payload_off, col, needs_param_idle) in col_map {
            if needs_param_idle && !param_idle {
                continue;
            }
            let entry = match source {
                HssSlotSource::TxPdo(idx) => txpdo.get(idx),
                HssSlotSource::RxPdo(idx) => rxpdo.get(idx),
            };
            if let Some(entry) = entry
                && payload_off < payload.len()
                && let Some(mut v) = entry.decode_from_slice(&payload[payload_off..])
            {
                if entry.key() == "rx_torque_nm" {
                    v = rx_trq_conv.current_to_torque(v);
                }
                if hss_value_plausible(entry.key(), v) {
                    row[col] = v;
                }
            }
        }
    }

    fn apply_power_channels(
        &self,
        payload: &[u8],
        cols: &HssPowerCols,
        ctx: &HssPowerContext,
        row: &mut [f64],
    ) {
        if !cols.has_any() {
            return;
        }
        let get = |opt: Option<usize>| opt.and_then(|c| row.get(c).copied());
        let fw_in = if ctx.has_fw_input_power {
            if let Some(off) = self.echo_flags_payload_off
                && let Some(bytes) = payload.get(off + 2..off + 4)
            {
                let raw = u16::from_le_bytes([bytes[0], bytes[1]]);
                let val = f64::from(ethercat::float16::decode(raw));
                val.is_finite().then_some(val)
            } else {
                get(cols.col_in).filter(|v| v.is_finite())
            }
        } else {
            None
        };
        let (p_in, p_out, p_loss) = mailbox::compute_power_triplet(
            ctx.statusword,
            ctx.valid_flags,
            get(cols.col_vel).unwrap_or(0.0),
            get(cols.col_load_trq),
            get(cols.col_em_trq),
            get(cols.col_id).unwrap_or(0.0),
            get(cols.col_iq).unwrap_or(0.0),
            ctx.phase_r_ohm,
            fw_in,
        );
        if let Some(c) = cols.col_in
            && c < row.len()
        {
            row[c] = p_in;
        }
        if let Some(c) = cols.col_out
            && c < row.len()
        {
            row[c] = p_out;
        }
        if let Some(c) = cols.col_loss
            && c < row.len()
        {
            row[c] = p_loss;
        }
    }
}

fn coalesce_spans(sorted_offsets: &[u32], max_gap: u32, max_block: u32) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = Vec::new();
    for &off in sorted_offsets {
        let end = off + 4;
        if let Some(last) = out.last_mut()
            && off <= last.1 + max_gap
            && end.max(last.1) - last.0 <= max_block
        {
            last.1 = last.1.max(end);
            continue;
        }
        out.push((off, end));
    }
    out
}

pub(super) struct HssMailboxSession {
    plan: HssPlan,
    stream: HssStream,
    discard_first: bool,
    base_time_s: Option<f64>,
    last_ctrl_sync: Instant,
    last_frame_at: Instant,
    active_hz: u32,
    cached_col_map: (u64, Vec<(HssSlotSource, usize, usize, bool)>, HssPowerCols),
}

pub(super) struct DmrFastSession {
    plan: HssPlan,
    last_ctrl_sync: Instant,
    cached_col_map: (u64, Vec<(HssSlotSource, usize, usize, bool)>, HssPowerCols),
}

const SWD_FALLBACK_SPEEDS: &[u32] = &[30_000, 20_000, 12_000, 8_000, 4_000, 2_000, 1_000, 400];

fn verify_swd_speed_with(
    mut read: impl FnMut(u32, &mut [u8]) -> Result<(), String>,
    mbox_base: u32,
    spec: &MailboxProtocolSpec,
) -> bool {
    let magic = mailbox::expected_magic(spec);
    let mut baseline = [0u8; 100];
    if read(mbox_base, &mut baseline).is_err() {
        return false;
    }
    let m = u32::from_le_bytes(baseline[0..4].try_into().unwrap());
    let v = u32::from_le_bytes(baseline[4..8].try_into().unwrap());
    let s = u32::from_le_bytes(baseline[8..12].try_into().unwrap());
    if m != magic || v != mailbox::PROTOCOL_VERSION || s != 256 {
        return false;
    }
    let commit = u32::from_le_bytes(baseline[12..16].try_into().unwrap());
    if commit != 0 {
        let expected_crc = u32::from_le_bytes(baseline[28..32].try_into().unwrap());
        let actual_crc = RtlinkDaemonState::seqlock_crc(&[&baseline[12..28], &baseline[32..100]]);
        if actual_crc != expected_crc {
            return false;
        }
    }
    let mut probe = [0u8; 100];
    for _ in 0..12 {
        if read(mbox_base, &mut probe).is_err() || probe != baseline {
            return false;
        }
    }
    let mut buf = [0u8; 256];
    buf[..100].copy_from_slice(&baseline);
    let mut verified = 0u32;
    for _ in 0..12 {
        if read(mbox_base + 100, &mut buf[100..]).is_err() {
            return false;
        }
        if mailbox::valid_feedback(&buf) {
            verified += 1;
            if verified >= 4 {
                return true;
            }
        } else {
            let wait_until = Instant::now() + Duration::from_micros(60);
            while Instant::now() < wait_until {
                std::hint::spin_loop();
            }
        }
    }
    false
}

pub(super) fn verify_swd_speed(link: &Jlink, mbox_base: u32, spec: &MailboxProtocolSpec) -> bool {
    verify_swd_speed_with(|addr, out| link.read(addr, out), mbox_base, spec)
}

trait SwdSpeedProbe {
    fn actual_speed_khz(&self) -> Option<u32>;
    fn set_speed_khz(&mut self, khz: u32) -> Result<(), String>;
    fn verify(&self) -> bool;
}

struct JlinkSwdProbe<'a> {
    link: &'a mut Jlink,
    mbox_base: u32,
    spec: &'a MailboxProtocolSpec,
}

impl SwdSpeedProbe for JlinkSwdProbe<'_> {
    fn actual_speed_khz(&self) -> Option<u32> {
        self.link.actual_speed_khz()
    }

    fn set_speed_khz(&mut self, khz: u32) -> Result<(), String> {
        self.link.set_speed_khz(khz)
    }

    fn verify(&self) -> bool {
        verify_swd_speed(self.link, self.mbox_base, self.spec)
    }
}

fn fallback_verified_swd_speed_with(
    probe: &mut impl SwdSpeedProbe,
    ceiling_khz: u32,
) -> Option<u32> {
    for &cand in SWD_FALLBACK_SPEEDS {
        if cand > ceiling_khz {
            continue;
        }
        if probe.set_speed_khz(cand).is_err() {
            continue;
        }
        let actual = probe.actual_speed_khz().unwrap_or(cand);
        if probe.verify() {
            return Some(actual);
        }
    }
    None
}

pub(super) fn fallback_verified_swd_speed(
    link: &mut Jlink,
    mbox_base: u32,
    spec: &MailboxProtocolSpec,
    ceiling_khz: u32,
) -> Option<u32> {
    let mut probe = JlinkSwdProbe {
        link,
        mbox_base,
        spec,
    };
    fallback_verified_swd_speed_with(&mut probe, ceiling_khz)
}

fn negotiate_best_swd_speed_with(
    probe: &mut impl SwdSpeedProbe,
    initial_khz: u32,
    max_khz: u32,
) -> u32 {
    let mut best_khz = probe.actual_speed_khz().unwrap_or(initial_khz);
    if !probe.verify() {
        if let Some(safe) = fallback_verified_swd_speed_with(probe, best_khz.min(max_khz)) {
            return safe;
        }
        let _ = probe.set_speed_khz(best_khz);
        return probe.actual_speed_khz().unwrap_or(best_khz);
    }
    const CANDIDATES: &[u32] = &[8_000, 12_000, 20_000, 30_000];
    for &cand in CANDIDATES {
        if cand <= best_khz || cand > max_khz {
            continue;
        }
        if probe.set_speed_khz(cand).is_err() {
            break;
        }
        let actual = probe.actual_speed_khz().unwrap_or(cand);
        if actual <= best_khz {
            if actual < best_khz {
                let _ = probe.set_speed_khz(best_khz);
            }
            break;
        }
        if probe.verify() {
            best_khz = actual;
        } else {
            let _ = probe.set_speed_khz(best_khz);
            break;
        }
    }
    best_khz
}

pub(super) fn negotiate_best_swd_speed_with_keepalive(
    link: &mut Jlink,
    mbox_base: u32,
    spec: &MailboxProtocolSpec,
    initial_khz: u32,
    max_khz: u32,
    mut keepalive: impl FnMut(&Jlink),
) -> u32 {
    let mut best_khz = link.actual_speed_khz().unwrap_or(initial_khz);
    if !verify_swd_speed(link, mbox_base, spec) {
        if let Some(safe) =
            fallback_verified_swd_speed(link, mbox_base, spec, best_khz.min(max_khz))
        {
            keepalive(link);
            return safe;
        }
        let _ = link.set_speed_khz(best_khz);
        return link.actual_speed_khz().unwrap_or(best_khz);
    }
    keepalive(link);
    const CANDIDATES: &[u32] = &[8_000, 12_000, 20_000, 30_000];
    for &cand in CANDIDATES {
        if cand <= best_khz || cand > max_khz {
            continue;
        }
        if link.set_speed_khz(cand).is_err() {
            break;
        }
        let actual = link.actual_speed_khz().unwrap_or(cand);
        if actual <= best_khz {
            if actual < best_khz {
                let _ = link.set_speed_khz(best_khz);
            }
            break;
        }
        if verify_swd_speed(link, mbox_base, spec) {
            best_khz = actual;
            keepalive(link);
        } else {
            let _ = link.set_speed_khz(best_khz);
            keepalive(link);
            break;
        }
    }
    best_khz
}

pub(super) fn negotiate_best_swd_speed(
    link: &mut Jlink,
    mbox_base: u32,
    spec: &MailboxProtocolSpec,
    initial_khz: u32,
    max_khz: u32,
) -> u32 {
    let mut probe = JlinkSwdProbe {
        link,
        mbox_base,
        spec,
    };
    negotiate_best_swd_speed_with(&mut probe, initial_khz, max_khz)
}

impl RtlinkDaemonState {
    pub(super) fn stop_hss_session(&mut self, live_jlink: Option<&mut Jlink>) {
        if let Some(link) = live_jlink
            && link.hss_is_running()
        {
            let _ = link.hss_stop();
        }
        self.hss_session = None;
        self.dmr_fast_session = None;
    }

    pub(super) fn hss_is_active(&self) -> bool {
        self.connected
            && self.transport == "debugger"
            && self.jlink_mode == "hss"
            && self.hss_session.is_some()
    }

    pub(super) fn dmr_fast_is_active(&self) -> bool {
        self.connected
            && self.transport == "debugger"
            && self.jlink_mode != "hss"
            && self.dmr_fast_session.is_some()
    }

    pub(super) fn high_rate_burst_active(&self) -> bool {
        self.hss_is_active() || self.dmr_fast_is_active()
    }

    pub(super) fn wants_hss(&self) -> bool {
        self.connected
            && self.transport == "debugger"
            && self.jlink_mode == "hss"
            && self.has_seqlock_mailbox()
            && self.shared_jlink.is_none()
            && !self.audio.is_active()
            && !self.audio.mic_active
            && self.hss_failures < HSS_MAX_CONSECUTIVE_FAILURES
    }

    pub(super) fn wants_dmr_fast(&self) -> bool {
        self.connected
            && self.transport == "debugger"
            && self.jlink_mode != "hss"
            && self.configured_sample_hz > 1_000.0
            && self.has_seqlock_mailbox()
            && self.shared_jlink.is_none()
            && !self.audio.is_active()
            && !self.audio.mic_active
    }

    fn electrical_zero_active(&self) -> bool {
        if matches!(
            self.workflow_states.get("electrical_zero"),
            Some(WorkflowPhase::Running { .. })
        ) {
            return true;
        }
        let other_running = self.workflow_states.iter().any(|(id, phase)| {
            id != "electrical_zero" && matches!(phase, WorkflowPhase::Running { .. })
        });
        !other_running
            && self.feedback_calibrating()
            && self
                .txpdo_values
                .get("pending_calibration_confirm")
                .copied()
                .is_some_and(|stage| (1.0..=4.0).contains(&stage))
    }

    fn effective_preferred_channels(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.electrical_zero_active() {
            out.push("electrical_angle_rad".to_owned());
            out.push("id_a".to_owned());
        }
        for ch in self.sysid_preferred_channels() {
            if !out.iter().any(|existing| existing == &ch) {
                out.push(ch);
            }
        }
        for ch in &self.scope_preferred_channels {
            if !out.iter().any(|existing| existing == ch) {
                out.push(ch.clone());
            }
        }
        out
    }

    fn fast_ctrl_interval(&self, target_hz: u32) -> Duration {
        if self.sysid_running() {
            return Duration::from_millis(1);
        }
        if self.sdo.running()
            || self.sdo.has_pending_probe()
            || self.fault_reset.is_some()
            || self.pp_setpoint.handshake_active()
        {
            return HSS_CTRL_PARAM_INTERVAL;
        }
        let base = if target_hz >= 20_000 {
            HSS_HIGH_RATE_CTRL_INTERVAL
        } else {
            HSS_CTRL_INTERVAL
        };
        self.profile
            .connection
            .mailbox
            .as_ref()
            .map(|spec| base.min(mailbox::command_refresh_interval(spec)))
            .unwrap_or(base)
    }

    fn fast_cmd_urgent(&self) -> bool {
        let refresh_due = self
            .profile
            .connection
            .mailbox
            .as_ref()
            .is_some_and(|spec| {
                self.last_cmd_write_at
                    .is_none_or(|t| t.elapsed() >= mailbox::command_refresh_interval(spec))
            });
        let midi_due = self.midi.stop_pulse_pending
            || (self.midi.playing
                && !self.midi.paused
                && (self.midi.has_urgent_frame()
                    || self.last_sound_step_at.elapsed() >= Duration::from_millis(4)))
            || (self.midi.is_live_active()
                && (self.midi.has_live_urgent()
                    || self.last_sound_step_at.elapsed() >= Duration::from_millis(4)));
        let sysid_due = self.sysid_running()
            && self
                .last_cmd_write_at
                .is_none_or(|t| t.elapsed() >= Duration::from_millis(1));
        refresh_due
            || midi_due
            || sysid_due
            || self.pending_tuning_mask != 0
            || self.sound_frame_dirty
            || !self.pending_ctrl_pulses.is_empty()
            || !self.pending_flag_pulses.is_empty()
            || self
                .profile
                .connection
                .mailbox
                .as_ref()
                .is_some_and(|spec| {
                    self.desired_command_signature(self.last_mbox_statusword, spec)
                        != self.last_cmd_signature
                })
    }

    fn build_col_map(&self, plan: &HssPlan) -> Vec<(HssSlotSource, usize, usize, bool)> {
        plan.slots
            .iter()
            .filter_map(|slot| {
                let col = self
                    .scope_layout
                    .channels
                    .iter()
                    .position(|c| c == &slot.key)?;
                Some((slot.source, slot.payload_off, col, slot.requires_param_idle))
            })
            .collect()
    }

    fn build_power_cols(&self) -> HssPowerCols {
        let col_of = |key: &str| self.scope_layout.channels.iter().position(|c| c == key);
        HssPowerCols {
            col_vel: col_of("output_velocity_rad_s"),
            col_load_trq: col_of("load_torque_nm"),
            col_em_trq: col_of("em_torque_nm"),
            col_id: col_of("id_a"),
            col_iq: col_of("iq_a"),
            col_in: col_of("input_power_w"),
            col_out: col_of("output_power_w"),
            col_loss: col_of("loss_power_w"),
        }
    }

    fn hss_power_context(&self) -> HssPowerContext {
        let valid_flags = self
            .txpdo_values
            .get("valid_flags")
            .copied()
            .filter(|v| v.is_finite())
            .unwrap_or(0.0) as u8;
        HssPowerContext {
            statusword: self.last_mbox_statusword,
            valid_flags,
            phase_r_ohm: self.phase_resistance_ohm_hint(),
            has_fw_input_power: (self.host_features.unwrap_or(0) & 0x20) != 0,
        }
    }

    fn commit_fast_slot_values(
        &mut self,
        col_map: &[(HssSlotSource, usize, usize, bool)],
        power_cols: &HssPowerCols,
        row: &[f64],
    ) {
        let pdo = &self.profile.pdo;
        let tx_vals = &mut self.txpdo_values;
        let rx_vals = &mut self.rxpdo_actual_values;
        for &(source, _, col, _) in col_map {
            let v = row[col];
            if !v.is_finite() {
                continue;
            }
            match source {
                HssSlotSource::TxPdo(idx) => {
                    if let Some(entry) = pdo.txpdo.get(idx) {
                        tx_vals.set_or_insert(entry.key(), v);
                    }
                }
                HssSlotSource::RxPdo(idx) => {
                    if let Some(entry) = pdo.rxpdo.get(idx) {
                        rx_vals.set_or_insert(entry.key(), v);
                    }
                }
            }
        }
        for (opt_col, key) in [
            (power_cols.col_in, "input_power_w"),
            (power_cols.col_out, "output_power_w"),
            (power_cols.col_loss, "loss_power_w"),
        ] {
            if let Some(col) = opt_col
                && let Some(&v) = row.get(col)
                && v.is_finite()
            {
                tx_vals.set_or_insert(key, v);
            }
        }
    }

    fn tick_jlink_dmr_fast(&mut self, link: &mut Jlink, now_s: f64) -> Result<(), String> {
        if self.hss_session.is_some() || link.hss_is_running() {
            if link.hss_is_running() {
                let _ = link.hss_stop();
            }
            self.hss_session = None;
        }
        if self.txpdo_values.is_empty() || !self.mbox_header_valid {
            self.dmr_fast_session = None;
            let direct = mailbox::Link::Direct(link);
            return self.tick_seqlock_mailbox(&direct, now_s);
        }

        let target_hz = (self.configured_sample_hz.round() as u32).clamp(1_001, 50_000);
        let speed_khz = self.jlink_speed_khz;
        let profile_rev = self.profile_revision;
        let preferred = self.effective_preferred_channels();

        let need_rebuild = match self.dmr_fast_session.as_mut() {
            Some(session)
                if session
                    .plan
                    .matches(target_hz, speed_khz, profile_rev, &preferred) =>
            {
                false
            }
            Some(session)
                if session.plan.target_hz == target_hz
                    && session.plan.speed_khz == speed_khz
                    && session.plan.profile_revision == profile_rev =>
            {
                if let Some(next_plan) =
                    HssPlan::build(&self.profile, target_hz, speed_khz, profile_rev, &preferred)
                {
                    if next_plan.same_layout(&session.plan) {
                        session.plan.requested_keys = preferred.clone();
                        false
                    } else {
                        session.plan = next_plan;
                        session.cached_col_map.0 = 0;
                        false
                    }
                } else {
                    true
                }
            }
            _ => true,
        };
        if need_rebuild {
            let last_ctrl_sync = self
                .last_mbox_feedback
                .map(|(_, at)| at)
                .unwrap_or_else(Instant::now);
            self.dmr_fast_session =
                HssPlan::build(&self.profile, target_hz, speed_khz, profile_rev, &preferred).map(
                    |plan| DmrFastSession {
                        plan,
                        last_ctrl_sync,
                        cached_col_map: (0, Vec::new(), HssPowerCols::default()),
                    },
                );
        }
        let Some(mut session) = self.dmr_fast_session.take() else {
            let direct = mailbox::Link::Direct(link);
            return self.tick_seqlock_mailbox(&direct, now_s);
        };

        let mut row_buf = self.snapshot_scope_row_template(now_s);
        let fallback_param_idle = self.last_mbox_param_seq == 0;
        if session.cached_col_map.0 != self.scope_channel_version || self.scope_channel_version == 0
        {
            session.cached_col_map = (
                self.scope_channel_version,
                self.build_col_map(&session.plan),
                self.build_power_cols(),
            );
        }
        let power_ctx = self.hss_power_context();
        let mut stack_payload = [0u8; 96];
        let mut heap_payload = (session.plan.payload_size > stack_payload.len())
            .then(|| vec![0u8; session.plan.payload_size]);
        let period = Duration::from_secs_f64(1.0 / f64::from(target_hz));
        let burst_budget = if self.sysid_sweeping() {
            Duration::from_micros(750)
        } else {
            DMR_BURST_BUDGET
        };
        let burst_started = Instant::now();
        let mut next_sample = burst_started;
        let mut batch_frames: u32 = 0;

        while batch_frames == 0
            || (batch_frames < DMR_BURST_MAX_FRAMES && burst_started.elapsed() < burst_budget)
        {
            if batch_frames > 0 {
                let now = Instant::now();
                if next_sample > now {
                    let rem = next_sample - now;
                    let budget_left = burst_budget.saturating_sub(burst_started.elapsed());
                    if rem > budget_left || rem > Duration::from_micros(250) {
                        break;
                    }
                    while Instant::now() < next_sample {
                        std::hint::spin_loop();
                    }
                }
            }
            let payload: &mut [u8] = if let Some(ref mut v) = heap_payload {
                v.as_mut_slice()
            } else {
                &mut stack_payload[..session.plan.payload_size]
            };
            for &(addr, len, pay_off) in &session.plan.block_ranges {
                if let Err(err) = link.read(addr, &mut payload[pay_off..pay_off + len]) {
                    self.dmr_fast_session = None;
                    return Err(err);
                }
            }
            let wall = self.started.elapsed().as_secs_f64();
            let frame_t_s = self.clamp_monotonic_scope_time(wall, wall, 1e-6);
            if let Some(ref mut row) = row_buf {
                let rx_trq_conv = self.rx_torque_converter();
                session.plan.apply_payload(
                    &self.profile.pdo.txpdo,
                    &self.profile.pdo.rxpdo,
                    &session.cached_col_map.1,
                    payload,
                    fallback_param_idle,
                    &rx_trq_conv,
                    row,
                );
                session.plan.apply_power_channels(
                    payload,
                    &session.cached_col_map.2,
                    &power_ctx,
                    row,
                );
                self.queue_scope_row_fast(frame_t_s, row);
            }
            batch_frames += 1;
            let after = Instant::now();
            next_sample = if next_sample + period > after {
                next_sample + period
            } else {
                after
            };
        }

        if batch_frames > 0 {
            if let Some(ref row) = row_buf {
                self.commit_fast_slot_values(
                    &session.cached_col_map.1,
                    &session.cached_col_map.2,
                    row,
                );
            }
            self.record_hardware_samples(batch_frames);
        }

        let ctrl_interval = self.fast_ctrl_interval(target_hz);
        let feedback_due = self
            .last_mbox_feedback
            .is_none_or(|(_, at)| at.elapsed() >= ctrl_interval);
        let need_ctrl = self.fast_cmd_urgent()
            || feedback_due
            || session.last_ctrl_sync.elapsed() >= ctrl_interval;
        let ctrl_res = if need_ctrl {
            session.last_ctrl_sync = Instant::now();
            let direct = mailbox::Link::Direct(link);
            self.tick_seqlock_mailbox_inner(&direct, now_s, false)
        } else {
            Ok(())
        };

        self.dmr_fast_session = Some(session);
        ctrl_res
    }

    pub(super) fn tick_jlink_hss_or_dmr(
        &mut self,
        link: &mut Jlink,
        now_s: f64,
    ) -> Result<(), String> {
        if self.mbox_reclaim_needed {
            self.stop_hss_session(Some(link));
            link.recover_transfer();
            if let (Some(mbox_base), Some(spec)) = (
                self.profile.mailbox_base_address(),
                self.profile
                    .connection
                    .mailbox
                    .clone()
                    .filter(|m| m.protocol == "seqlock-v1"),
            ) {
                if !verify_swd_speed(link, mbox_base, &spec)
                    && let Some(safe) =
                        fallback_verified_swd_speed(link, mbox_base, &spec, self.jlink_speed_khz)
                    && safe != self.jlink_speed_khz
                {
                    self.jlink_speed_khz = safe;
                    self.push_log(
                        "warn",
                        LogSource::Connect,
                        format!("SWD 通信自动降速至 {safe} kHz 以恢复稳定连接"),
                    );
                }
                let direct = mailbox::Link::Direct(link);
                if self
                    .claim_mailbox(
                        |addr, out| direct.read(addr, out),
                        |addr, data| direct.write(addr, data),
                    )
                    .is_ok()
                {
                    self.comm_reclaim_count = self.comm_reclaim_count.saturating_add(1);
                    self.mbox_reclaim_needed = false;
                    self.mbox_recovery_since = None;
                    self.last_cmd_write_at = Some(Instant::now());
                    self.revision += 1;
                    return self.tick_seqlock_mailbox(&direct, now_s);
                }
            }
            let started = *self.mbox_recovery_since.get_or_insert_with(Instant::now);
            if started.elapsed() >= Duration::from_secs(8) {
                return Err("连续 8 秒未能恢复 J-Link 通信, 请检查调试器接线或供电".into());
            }
            return Ok(());
        }
        if !self.wants_hss() {
            if self.wants_dmr_fast() {
                return self.tick_jlink_dmr_fast(link, now_s);
            }
            if self.hss_session.is_some()
                || self.dmr_fast_session.is_some()
                || link.hss_is_running()
            {
                self.stop_hss_session(Some(link));
            }
            let direct = mailbox::Link::Direct(link);
            return self.tick_seqlock_mailbox(&direct, now_s);
        }
        self.dmr_fast_session = None;

        if self.txpdo_values.is_empty() || !self.mbox_header_valid {
            let direct = mailbox::Link::Direct(link);
            return self.tick_seqlock_mailbox(&direct, now_s);
        }

        let target_hz = (self.configured_sample_hz.round() as u32).clamp(10, 50_000);
        let speed_khz = self.jlink_speed_khz;
        let profile_rev = self.profile_revision;
        let preferred = self.effective_preferred_channels();

        let mut pending_plan = None;
        let need_restart = match self.hss_session.as_mut() {
            Some(s)
                if s.plan
                    .matches(target_hz, speed_khz, profile_rev, &preferred) =>
            {
                false
            }
            Some(s)
                if s.plan.target_hz == target_hz
                    && s.plan.speed_khz == speed_khz
                    && s.plan.profile_revision == profile_rev =>
            {
                let next_plan =
                    HssPlan::build(&self.profile, target_hz, speed_khz, profile_rev, &preferred);
                if next_plan
                    .as_ref()
                    .is_some_and(|next| next.same_layout(&s.plan))
                {
                    s.plan.requested_keys = preferred.clone();
                    false
                } else {
                    pending_plan = next_plan;
                    true
                }
            }
            Some(_) => true,
            None => false,
        };
        if need_restart {
            self.stop_hss_session(Some(link));
            self.hss_retry_after = None;
        }

        if self.hss_session.is_none() {
            if self
                .hss_retry_after
                .is_some_and(|until| Instant::now() < until)
            {
                let direct = mailbox::Link::Direct(link);
                return self.tick_seqlock_mailbox(&direct, now_s);
            }
            let plan = pending_plan.or_else(|| {
                HssPlan::build(&self.profile, target_hz, speed_khz, profile_rev, &preferred)
            });
            if let Some(plan) = plan {
                {
                    let direct = mailbox::Link::Direct(link);
                    let _ = self.refresh_mailbox_keepalive_if_due(&direct, now_s);
                }
                let ladder = hss_rate_ladder(target_hz);
                let start_budget = self
                    .profile
                    .connection
                    .mailbox
                    .as_ref()
                    .map(|spec| (mailbox::command_deadline(spec) / 2).min(HSS_START_BUDGET))
                    .unwrap_or(HSS_START_BUDGET);
                let attempt_started = Instant::now();
                let mut started_ok = None;
                let mut last_err = String::from("无可用采样率");
                for &hz in &ladder {
                    match link.hss_start(&plan.blocks, hz) {
                        Ok(period_us) => {
                            started_ok = Some((hz, period_us));
                            break;
                        }
                        Err(err) => {
                            last_err = err;
                            let direct = mailbox::Link::Direct(link);
                            let _ = self.refresh_mailbox_keepalive_if_due(&direct, now_s);
                            if attempt_started.elapsed() >= start_budget {
                                break;
                            }
                        }
                    }
                }
                match started_ok {
                    Some((active_hz, period_us)) => {
                        match HssStream::new(plan.payload_size, period_us, Instant::now()) {
                            Ok(stream) => {
                                let now = Instant::now();
                                let last_ctrl_sync =
                                    self.last_mbox_feedback.map(|(_, at)| at).unwrap_or(now);
                                self.hss_session = Some(HssMailboxSession {
                                    plan,
                                    stream,
                                    discard_first: true,
                                    base_time_s: None,
                                    last_ctrl_sync,
                                    last_frame_at: now,
                                    active_hz,
                                    cached_col_map: (0, Vec::new(), HssPowerCols::default()),
                                });
                                self.hss_retry_after = None;
                                self.hss_failures = 0;
                            }
                            Err(_) => {
                                let _ = link.hss_stop();
                                self.hss_failures += 1;
                                self.hss_retry_after = Some(Instant::now() + HSS_RETRY_BACKOFF);
                            }
                        }
                    }
                    None => {
                        self.hss_failures += 1;
                        self.hss_retry_after = Some(Instant::now() + HSS_RETRY_BACKOFF);
                        if self.hss_failures >= HSS_MAX_CONSECUTIVE_FAILURES {
                            self.push_log(
                                "warn",
                                LogSource::Connect,
                                format!("HSS 硬件高速采样启动失败 ({last_err}), 已回退至 DMR 模式"),
                            );
                        }
                    }
                }
            }
            if self.hss_session.is_none() {
                let direct = mailbox::Link::Direct(link);
                return self.tick_seqlock_mailbox(&direct, now_s);
            }
        }

        let mut session = self.hss_session.take().unwrap();
        let drain_started = Instant::now();
        let mut hss_failed = false;
        let mut batch_frames: u32 = 0;

        let mut row_buf = self.snapshot_scope_row_template(now_s);
        let fallback_param_idle = self.last_mbox_param_seq == 0;
        if session.cached_col_map.0 != self.scope_channel_version || self.scope_channel_version == 0
        {
            session.cached_col_map = (
                self.scope_channel_version,
                self.build_col_map(&session.plan),
                self.build_power_cols(),
            );
        }
        let power_ctx = self.hss_power_context();
        let max_chunks = if target_hz >= 20_000 { 8 } else { 4 };
        let base_drain_limit = if self.sysid_sweeping() {
            Duration::from_millis(1)
        } else if target_hz >= 20_000 {
            Duration::from_millis(6)
        } else {
            Duration::from_millis(4)
        };
        let drain_limit = self
            .profile
            .connection
            .mailbox
            .as_ref()
            .and_then(|spec| {
                let remaining = mailbox::command_refresh_interval(spec)
                    .saturating_sub(self.last_cmd_write_at?.elapsed());
                Some(base_drain_limit.min(remaining.max(Duration::from_millis(1))))
            })
            .unwrap_or(base_drain_limit);

        let rx_trq_conv = self.rx_torque_converter();
        let min_step = (0.25 / f64::from(session.active_hz.max(1))).clamp(1e-7, 1e-4);
        for _ in 0..max_chunks {
            let mut chunk_frames = 0u32;
            let clock_origin = session.stream.clock.origin();
            let discard = session.discard_first;
            let base_time = &mut session.base_time_s;
            let plan_ref = &session.plan;
            let col_map_ref = &session.cached_col_map.1;
            let power_cols_ref = &session.cached_col_map.2;
            let rx_trq_ref = &rx_trq_conv;
            let read_res = session.stream.read(
                |buf| link.hss_read(buf),
                |at, payload| {
                    chunk_frames += 1;
                    if discard {
                        return Ok(());
                    }
                    let wall = self.started.elapsed().as_secs_f64();
                    let hw_s = at.saturating_duration_since(clock_origin).as_secs_f64();
                    let base = match base_time {
                        Some(b) => {
                            let drift = (*b + hw_s) - wall;
                            if drift.abs() > 1.0 {
                                *b = wall.max(self.last_scope_t_s + min_step) - hw_s;
                            } else {
                                *b -= drift * 0.0002;
                            }
                            *b
                        }
                        None => {
                            let init = if self.last_scope_t_s > 0.0 {
                                wall.max(self.last_scope_t_s + min_step) - hw_s
                            } else {
                                wall - hw_s
                            };
                            *base_time = Some(init);
                            init
                        }
                    };
                    let frame_t_s = self.clamp_monotonic_scope_time(base + hw_s, wall, min_step);
                    if let Some(ref mut row) = row_buf {
                        plan_ref.apply_payload(
                            &self.profile.pdo.txpdo,
                            &self.profile.pdo.rxpdo,
                            col_map_ref,
                            payload,
                            fallback_param_idle,
                            rx_trq_ref,
                            row,
                        );
                        plan_ref.apply_power_channels(payload, power_cols_ref, &power_ctx, row);
                        self.queue_scope_row_fast(frame_t_s, row);
                    }
                    batch_frames += 1;
                    Ok(())
                },
            );
            match read_res {
                Ok(full) => {
                    if chunk_frames > 0 {
                        session.last_frame_at = Instant::now();
                        if session.discard_first {
                            session.discard_first = false;
                            session.stream.reset_clock(Instant::now());
                            session.base_time_s = None;
                        }
                    }
                    if !full || drain_started.elapsed() >= drain_limit {
                        break;
                    }
                }
                Err(_) => {
                    hss_failed = true;
                    break;
                }
            }
        }

        if batch_frames > 0 {
            if let Some(ref row) = row_buf {
                self.commit_fast_slot_values(
                    &session.cached_col_map.1,
                    &session.cached_col_map.2,
                    row,
                );
            }
            self.record_hardware_samples(batch_frames);
            self.hss_failures = 0;
        }

        if hss_failed || session.last_frame_at.elapsed() >= HSS_WATCHDOG_TIMEOUT {
            let _ = link.hss_stop();
            self.hss_failures += 1;
            self.hss_retry_after = Some(Instant::now() + HSS_RETRY_BACKOFF);
            let direct = mailbox::Link::Direct(link);
            return self.tick_seqlock_mailbox_inner(&direct, now_s, batch_frames == 0);
        }

        let ctrl_interval = self.fast_ctrl_interval(target_hz);
        let feedback_due = self
            .last_mbox_feedback
            .is_none_or(|(_, at)| at.elapsed() >= ctrl_interval);
        let need_ctrl = self.fast_cmd_urgent()
            || feedback_due
            || session.last_ctrl_sync.elapsed() >= ctrl_interval;

        let ctrl_res = if need_ctrl {
            session.last_ctrl_sync = Instant::now();
            let direct = mailbox::Link::Direct(link);
            self.tick_seqlock_mailbox_inner(&direct, now_s, false)
        } else {
            Ok(())
        };

        let _ = session.active_hz;
        self.hss_session = Some(session);
        ctrl_res
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load_yita_profile() -> DeviceProfile {
        DeviceProfile::load_from_path(
            &crate::project_profiles::yita_dir().join("YITA_100P_C.rtlink.json"),
        )
        .unwrap()
        .normalized()
    }

    #[test]
    fn hss_plan_packs_tightest_contiguous_block_for_high_rates() {
        let profile = load_yita_profile();
        let plan_50k = HssPlan::build(&profile, 50_000, 50_000, 1, &[]).unwrap();
        assert_eq!(plan_50k.blocks.len(), 1);
        assert!(plan_50k.payload_size <= 12);
        assert!(plan_50k.has_slot("iq_a"));

        let plan_30k = HssPlan::build(&profile, 30_000, 40_000, 1, &[]).unwrap();
        assert_eq!(plan_30k.blocks.len(), 1);
        assert!(plan_30k.payload_size <= 16);
        assert!(plan_30k.has_slot("iq_a"));
        assert!(plan_30k.has_slot("output_velocity_rad_s"));

        let plan_20k = HssPlan::build(&profile, 20_000, 40_000, 1, &[]).unwrap();
        assert_eq!(plan_20k.blocks.len(), 1);
        assert!(plan_20k.payload_size <= 20);
        assert!(plan_20k.slots.len() >= 5);

        let plan_15k = HssPlan::build(&profile, 15_000, 40_000, 1, &[]).unwrap();
        assert_eq!(plan_15k.blocks.len(), 1);
        assert!(plan_15k.payload_size <= 32);
        assert!(plan_15k.slots.len() >= 6);

        let plan_10k = HssPlan::build(&profile, 10_000, 40_000, 1, &[]).unwrap();
        assert!(plan_10k.has_slot("electrical_angle_rad"));

        let plan_1k = HssPlan::build(&profile, 1_000, 40_000, 1, &[]).unwrap();
        assert!(plan_1k.slots.len() >= plan_15k.slots.len());
        assert!(plan_1k.has_slot("electrical_angle_rad"));
        assert!(plan_1k.param_seq_payload_off.is_some());
    }

    #[test]
    fn hss_plan_dynamically_tracks_selected_tx_and_rx_channels() {
        let profile = load_yita_profile();

        let single_50k = HssPlan::build(
            &profile,
            50_000,
            50_000,
            1,
            &["electrical_angle_rad".to_owned()],
        )
        .unwrap();
        assert_eq!(single_50k.blocks.len(), 1);
        assert_eq!(single_50k.payload_size, 4);
        assert!(single_50k.has_slot("electrical_angle_rad"));

        let pair_50k = HssPlan::build(
            &profile,
            50_000,
            50_000,
            1,
            &["iq_a".to_owned(), "id_a".to_owned()],
        )
        .unwrap();
        assert_eq!(pair_50k.blocks.len(), 2);
        assert_eq!(pair_50k.payload_size, 8);
        assert!(pair_50k.has_slot("iq_a"));
        assert!(pair_50k.has_slot("id_a"));

        let rx_20k = HssPlan::build(
            &profile,
            20_000,
            40_000,
            1,
            &["iq_a".to_owned(), "rx_iq_a".to_owned()],
        )
        .unwrap();
        assert!(rx_20k.has_slot("iq_a"));
        assert!(rx_20k.has_slot("rx_iq_a"));
        assert!(rx_20k.payload_size <= 20);

        let rx_1k = HssPlan::build(
            &profile,
            1_000,
            40_000,
            1,
            &[
                "rx_output_position_rad".to_owned(),
                "rx_iq_a".to_owned(),
                "electrical_angle_rad".to_owned(),
            ],
        )
        .unwrap();
        assert!(rx_1k.has_slot("rx_output_position_rad"));
        assert!(rx_1k.has_slot("rx_iq_a"));
        assert!(rx_1k.has_slot("electrical_angle_rad"));
        assert!(rx_1k.has_slot("iq_a"));
    }

    #[test]
    fn hss_plan_layout_stays_stable_when_toggling_already_covered_channels() {
        let profile = load_yita_profile();
        let a = HssPlan::build(&profile, 1_000, 40_000, 1, &["iq_a".to_owned()]).unwrap();
        let b = HssPlan::build(
            &profile,
            1_000,
            40_000,
            1,
            &[
                "electrical_angle_rad".to_owned(),
                "motor_position_rad".to_owned(),
            ],
        )
        .unwrap();
        assert!(a.same_layout(&b));

        let ladder = hss_rate_ladder(50_000);
        assert_eq!(&ladder[..5], &[50_000, 40_000, 33_333, 28_571, 25_000]);
        assert_eq!(*ladder.last().unwrap(), 10);
    }

    #[test]
    fn hss_payload_gates_multiplexed_channels_and_decodes_rx_channels() {
        let profile = load_yita_profile();
        let plan = HssPlan::build(
            &profile,
            1_000,
            40_000,
            1,
            &["electrical_angle_rad".to_owned(), "rx_iq_a".to_owned()],
        )
        .unwrap();
        let param_seq_off = plan.param_seq_payload_off.unwrap();
        let angle_slot = plan
            .slots
            .iter()
            .find(|s| s.key == "electrical_angle_rad")
            .unwrap();
        let id_slot = plan.slots.iter().find(|s| s.key == "id_a").unwrap();
        let iq_slot = plan.slots.iter().find(|s| s.key == "iq_a").unwrap();
        let rx_iq_slot = plan.slots.iter().find(|s| s.key == "rx_iq_a").unwrap();
        assert!(angle_slot.requires_param_idle);
        assert!(id_slot.requires_param_idle);
        assert!(!iq_slot.requires_param_idle);
        assert!(!rx_iq_slot.requires_param_idle);

        let col_map = vec![
            (
                iq_slot.source,
                iq_slot.payload_off,
                0,
                iq_slot.requires_param_idle,
            ),
            (
                angle_slot.source,
                angle_slot.payload_off,
                1,
                angle_slot.requires_param_idle,
            ),
            (
                id_slot.source,
                id_slot.payload_off,
                2,
                id_slot.requires_param_idle,
            ),
            (
                rx_iq_slot.source,
                rx_iq_slot.payload_off,
                3,
                rx_iq_slot.requires_param_idle,
            ),
        ];

        let mut payload = vec![0u8; plan.payload_size];
        payload[param_seq_off..param_seq_off + 4].copy_from_slice(&0u32.to_le_bytes());
        payload[iq_slot.payload_off..iq_slot.payload_off + 4]
            .copy_from_slice(&2.25f32.to_le_bytes());
        payload[angle_slot.payload_off..angle_slot.payload_off + 4]
            .copy_from_slice(&1.5f32.to_le_bytes());
        payload[id_slot.payload_off..id_slot.payload_off + 4]
            .copy_from_slice(&0.75f32.to_le_bytes());
        payload[rx_iq_slot.payload_off..rx_iq_slot.payload_off + 4]
            .copy_from_slice(&(-1.25f32).to_le_bytes());

        let rx_trq_conv = motion::RxTorqueConverter::default();
        let mut row = [0.0f64; 4];
        plan.apply_payload(
            &profile.pdo.txpdo,
            &profile.pdo.rxpdo,
            &col_map,
            &payload,
            true,
            &rx_trq_conv,
            &mut row,
        );
        assert!((row[0] - 2.25).abs() < 1e-6);
        assert!((row[1] - 1.5).abs() < 1e-6);
        assert!((row[2] - 0.75).abs() < 1e-6);
        assert!((row[3] + 1.25).abs() < 1e-6);

        payload[param_seq_off..param_seq_off + 4].copy_from_slice(&7u32.to_le_bytes());
        payload[iq_slot.payload_off..iq_slot.payload_off + 4]
            .copy_from_slice(&3.5f32.to_le_bytes());
        payload[angle_slot.payload_off..angle_slot.payload_off + 4]
            .copy_from_slice(&99.0f32.to_le_bytes());
        payload[id_slot.payload_off..id_slot.payload_off + 4]
            .copy_from_slice(&42.0f32.to_le_bytes());
        payload[rx_iq_slot.payload_off..rx_iq_slot.payload_off + 4]
            .copy_from_slice(&(-2.5f32).to_le_bytes());

        plan.apply_payload(
            &profile.pdo.txpdo,
            &profile.pdo.rxpdo,
            &col_map,
            &payload,
            true,
            &rx_trq_conv,
            &mut row,
        );
        assert!((row[0] - 3.5).abs() < 1e-6);
        assert!((row[1] - 1.5).abs() < 1e-6);
        assert!((row[2] - 0.75).abs() < 1e-6);
        assert!((row[3] + 2.5).abs() < 1e-6);
    }

    #[test]
    fn swd_ceiling_scales_with_sample_rate_and_hss_rejects_bit_flip_spikes() {
        assert_eq!(auto_swd_ceiling_khz(1_000.0), 12_000);
        assert_eq!(auto_swd_ceiling_khz(10_000.0), 20_000);
        assert_eq!(auto_swd_ceiling_khz(50_000.0), 30_000);

        assert!(hss_value_plausible("load_torque_nm", -2.865_318));
        assert!(!hss_value_plausible("load_torque_nm", 4.48e19));
        assert!(!hss_value_plausible("load_torque_nm", -4.48e19));
        assert!(hss_value_plausible(
            "electrical_angle_rad",
            std::f64::consts::PI
        ));
        assert!(!hss_value_plausible("electrical_angle_rad", 120.0));
        assert!(hss_value_plausible("motor_temp_c", 45.0));
        assert!(!hss_value_plausible("motor_temp_c", 900.0));

        let profile = load_yita_profile();
        let plan = HssPlan::build(&profile, 1_000, 12_000, 1, &[]).unwrap();
        let trq_slot = plan
            .slots
            .iter()
            .find(|s| s.key == "load_torque_nm")
            .unwrap();
        let col_map = vec![(
            trq_slot.source,
            trq_slot.payload_off,
            0,
            trq_slot.requires_param_idle,
        )];
        let mut payload = vec![0u8; plan.payload_size];
        payload[trq_slot.payload_off..trq_slot.payload_off + 4]
            .copy_from_slice(&(-2.865_318_f32).to_le_bytes());
        let rx_trq_conv = motion::RxTorqueConverter::default();
        let mut row = [0.0f64; 1];
        plan.apply_payload(
            &profile.pdo.txpdo,
            &profile.pdo.rxpdo,
            &col_map,
            &payload,
            true,
            &rx_trq_conv,
            &mut row,
        );
        assert!((row[0] + 2.865_318).abs() < 1e-4);

        payload[trq_slot.payload_off..trq_slot.payload_off + 4]
            .copy_from_slice(&4.48e19_f32.to_le_bytes());
        plan.apply_payload(
            &profile.pdo.txpdo,
            &profile.pdo.rxpdo,
            &col_map,
            &payload,
            true,
            &rx_trq_conv,
            &mut row,
        );
        assert!((row[0] + 2.865_318).abs() < 1e-4);
    }

    #[test]
    fn fast_ctrl_interval_stays_below_mailbox_command_deadline() {
        let mut state = RtlinkDaemonState::initialize(None, None);
        state.profile = load_yita_profile();
        let spec = state.profile.connection.mailbox.as_ref().unwrap();
        let deadline = mailbox::command_deadline(spec);
        let refresh = mailbox::command_refresh_interval(spec);
        assert!(state.fast_ctrl_interval(50_000) <= refresh);
        assert!(state.fast_ctrl_interval(1_000) <= refresh);
        assert!(state.fast_ctrl_interval(50_000) <= deadline / 3);
        state.last_cmd_write_at = Some(Instant::now() - refresh - Duration::from_millis(2));
        assert!(state.fast_cmd_urgent());
    }

    fn build_swd_mailbox(version: u32, commit: u32, corrupt_request_crc: bool) -> [u8; 256] {
        let mut buf = [0u8; 256];
        buf[0..4].copy_from_slice(&0x4A4C_4E4Bu32.to_le_bytes());
        buf[4..8].copy_from_slice(&version.to_le_bytes());
        buf[8..12].copy_from_slice(&256u32.to_le_bytes());
        buf[12..16].copy_from_slice(&commit.to_le_bytes());
        buf[16..20].copy_from_slice(&0x5254_4C4Bu32.to_le_bytes());
        buf[20..24].copy_from_slice(&500_000u32.to_le_bytes());
        buf[24..28].copy_from_slice(&1u32.to_le_bytes());
        let mut req_crc = RtlinkDaemonState::seqlock_crc(&[&buf[12..28], &buf[32..100]]);
        if corrupt_request_crc {
            req_crc ^= 1;
        }
        buf[28..32].copy_from_slice(&req_crc.to_le_bytes());
        buf[100..104].copy_from_slice(&2u32.to_le_bytes());
        buf[112..116].copy_from_slice(&commit.to_le_bytes());
        buf[116..120].copy_from_slice(&0x5254_4C4Bu32.to_le_bytes());
        let fb_crc = RtlinkDaemonState::seqlock_crc(&[&buf[104..120], &buf[124..]]);
        buf[120..124].copy_from_slice(&fb_crc.to_le_bytes());
        buf
    }

    #[test]
    fn verify_swd_speed_accepts_v1_mailbox_and_enforces_request_crc() {
        let spec = MailboxProtocolSpec::default();
        let base = 0x3800_7100u32;
        let read_from = |mem: [u8; 256]| {
            move |addr: u32, out: &mut [u8]| {
                let off = (addr - base) as usize;
                out.copy_from_slice(&mem[off..off + out.len()]);
                Ok(())
            }
        };

        assert!(verify_swd_speed_with(
            read_from(build_swd_mailbox(mailbox::PROTOCOL_VERSION, 0, false)),
            base,
            &spec,
        ));
        assert!(verify_swd_speed_with(
            read_from(build_swd_mailbox(mailbox::PROTOCOL_VERSION, 2, false)),
            base,
            &spec,
        ));
        assert!(!verify_swd_speed_with(
            read_from(build_swd_mailbox(mailbox::PROTOCOL_VERSION, 2, true)),
            base,
            &spec,
        ));
        assert!(!verify_swd_speed_with(
            read_from(build_swd_mailbox(3, 2, false)),
            base,
            &spec,
        ));
        assert!(!verify_swd_speed_with(
            read_from(build_swd_mailbox(4, 2, false)),
            base,
            &spec,
        ));
    }

    #[test]
    fn negotiate_swd_speed_upgrades_and_restores_initial_speed_when_fallback_fails() {
        struct FakeSwdProbe<F> {
            current: u32,
            map_speed: fn(u32) -> u32,
            is_valid: F,
        }

        impl<F: Fn(u32) -> bool> SwdSpeedProbe for FakeSwdProbe<F> {
            fn actual_speed_khz(&self) -> Option<u32> {
                Some(self.current)
            }

            fn set_speed_khz(&mut self, khz: u32) -> Result<(), String> {
                self.current = (self.map_speed)(khz);
                Ok(())
            }

            fn verify(&self) -> bool {
                (self.is_valid)(self.current)
            }
        }

        let mut probe = FakeSwdProbe {
            current: 4_000,
            map_speed: |req| if req == 8_000 { 5_575 } else { req },
            is_valid: |khz| khz <= 8_000,
        };
        let negotiated = negotiate_best_swd_speed_with(&mut probe, 4_000, 12_000);
        assert_eq!(negotiated, 5_575);
        assert_eq!(probe.current, 5_575);

        let mut failing_probe = FakeSwdProbe {
            current: 4_000,
            map_speed: |req| req,
            is_valid: |_| false,
        };
        let restored = negotiate_best_swd_speed_with(&mut failing_probe, 4_000, 12_000);
        assert_eq!(restored, 4_000);
        assert_eq!(failing_probe.current, 4_000);
    }

    #[test]
    fn hss_plan_samples_echo_power_and_derives_live_power_triplet() {
        let mut profile = load_yita_profile();
        profile.pdo.txpdo.push(
            serde_json::from_value(json!({
                "id": "input_power_w", "name": "input_power_w", "type": "f32", "unit": "W"
            }))
            .unwrap(),
        );
        profile.pdo.txpdo.push(
            serde_json::from_value(json!({
                "id": "output_power_w", "name": "output_power_w", "type": "f32", "unit": "W"
            }))
            .unwrap(),
        );
        profile.pdo.txpdo.push(
            serde_json::from_value(json!({
                "id": "loss_power_w", "name": "loss_power_w", "type": "f32", "unit": "W"
            }))
            .unwrap(),
        );
        let plan = HssPlan::build(&profile, 5_000, 20_000, 1, &[]).unwrap();
        let echo_off = plan
            .echo_flags_payload_off
            .expect("echo flags sampled at 5 kHz");
        let vel_slot = plan
            .slots
            .iter()
            .find(|s| s.key == "output_velocity_rad_s")
            .unwrap();
        let trq_slot = plan
            .slots
            .iter()
            .find(|s| s.key == "load_torque_nm")
            .unwrap();
        let col_map = vec![
            (
                vel_slot.source,
                vel_slot.payload_off,
                0,
                vel_slot.requires_param_idle,
            ),
            (
                trq_slot.source,
                trq_slot.payload_off,
                1,
                trq_slot.requires_param_idle,
            ),
        ];
        let power_cols = HssPowerCols {
            col_vel: Some(0),
            col_load_trq: Some(1),
            col_em_trq: None,
            col_id: None,
            col_iq: None,
            col_in: Some(2),
            col_out: Some(3),
            col_loss: Some(4),
        };
        let mut payload = vec![0u8; plan.payload_size];
        payload[vel_slot.payload_off..vel_slot.payload_off + 4]
            .copy_from_slice(&3.0f32.to_le_bytes());
        payload[trq_slot.payload_off..trq_slot.payload_off + 4]
            .copy_from_slice(&4.0f32.to_le_bytes());
        let packed_flags = 3u32 | (u32::from(ethercat::float16::encode(18.5)) << 16);
        payload[echo_off..echo_off + 4].copy_from_slice(&packed_flags.to_le_bytes());
        let rx_trq_conv = motion::RxTorqueConverter::default();
        let mut row = [0.0f64; 5];
        plan.apply_payload(
            &profile.pdo.txpdo,
            &profile.pdo.rxpdo,
            &col_map,
            &payload,
            true,
            &rx_trq_conv,
            &mut row,
        );
        let ctx = HssPowerContext {
            statusword: 0x0027,
            valid_flags: 4,
            phase_r_ohm: 0.25,
            has_fw_input_power: true,
        };
        plan.apply_power_channels(&payload, &power_cols, &ctx, &mut row);
        assert!((row[2] - 18.5).abs() < 1e-3);
        assert!((row[3] - 12.0).abs() < 1e-6);
        assert!((row[4] - 6.5).abs() < 1e-3);
    }
}
