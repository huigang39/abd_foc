use super::mailbox::{feedback_error, update_value, word};
use super::*;

pub(super) const ETHERCAT_PROTOCOL_MAGIC: u32 = 0x4142_4431;
pub(super) const ETHERCAT_RX_BYTES: usize = 244;
pub(super) const ETHERCAT_TX_BYTES: usize = 468;
pub(super) const FSANEO_VENDOR_ID: u32 = 0x4649_4946;
pub(super) const FSANEO_PRODUCT_CODE: u32 = 0x4143_4341;
pub(super) const FSANEO_PROTOCOL_MAGIC: u32 = 0x4142_4432;
pub(super) const FSANEO_RX_BYTES: usize = 28;
pub(super) const FSANEO_TX_BYTES: usize = 64;
const ETHERCAT_RESTART_INDEX: u16 = 0x2002;
const ETHERCAT_RESTART_SIGNATURE: u32 = 0x5253_5431;
use super::diagnostics::DIAG_MAGIC;
const ETHERCAT_PULSE_HOLD: Duration = Duration::from_millis(20);
const ETHERCAT_CLAIM_INTERVAL: Duration = Duration::from_millis(10);
const ETHERCAT_CLAIM_FALLBACK_HOLD: Duration = Duration::from_millis(40);
const ETHERCAT_CLAIM_FALLBACK_CYCLES: u16 = 10;
const ETHERCAT_CLAIM_WARN_AFTER: Duration = Duration::from_millis(1500);
const FSANEO_EXT_VALID_BIT: u32 = 0x8000_0000;
const FSANEO_EXT_ERROR_BIT: u32 = 0x0100_0000;

const RX_PDO_ASSIGN_INDEX: u16 = 0x1C12;
const TX_PDO_ASSIGN_INDEX: u16 = 0x1C13;

pub(super) const RX_PDO_CONTROL: u16 = 0x1600;
pub(super) const RX_PDO_TUNING: u16 = 0x1601;
pub(super) const RX_PDO_MONITOR: u16 = 0x1602;

pub(super) const TX_PDO_FEEDBACK: u16 = 0x1A00;
pub(super) const TX_PDO_ECHO: u16 = 0x1A01;
pub(super) const TX_PDO_DIAGNOSTICS: u16 = 0x1A02;
pub(super) const TX_PDO_MONITOR: u16 = 0x1A03;

fn rx_group_slice(index: u16) -> Option<(usize, usize)> {
    match index {
        RX_PDO_CONTROL => Some((0, 32)),
        RX_PDO_TUNING => Some((32, 36)),
        RX_PDO_MONITOR => Some((68, 176)),
        _ => None,
    }
}

fn tx_group_slice(index: u16) -> Option<(usize, usize)> {
    match index {
        TX_PDO_FEEDBACK => Some((0, 60)),
        TX_PDO_ECHO => Some((60, 72)),
        TX_PDO_DIAGNOSTICS => Some((132, 188)),
        TX_PDO_MONITOR => Some((320, 148)),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct EthercatPdoMapping {
    pub(super) rx_groups: Vec<u16>,
    pub(super) tx_groups: Vec<u16>,
    pub(super) rx_bytes: usize,
    pub(super) tx_bytes: usize,
}

impl EthercatPdoMapping {
    pub(super) fn full() -> Self {
        Self::from_assigned(
            &[RX_PDO_CONTROL, RX_PDO_TUNING, RX_PDO_MONITOR],
            &[
                TX_PDO_FEEDBACK,
                TX_PDO_ECHO,
                TX_PDO_DIAGNOSTICS,
                TX_PDO_MONITOR,
            ],
        )
        .expect("built-in full PDO mapping")
    }

    pub(super) fn standard() -> Self {
        Self::from_assigned(
            &[RX_PDO_CONTROL, RX_PDO_TUNING],
            &[TX_PDO_FEEDBACK, TX_PDO_ECHO, TX_PDO_DIAGNOSTICS],
        )
        .expect("built-in standard PDO mapping")
    }

    pub(super) fn compact() -> Self {
        Self::from_assigned(&[RX_PDO_CONTROL], &[TX_PDO_FEEDBACK])
            .expect("built-in compact PDO mapping")
    }

    pub(super) fn from_assigned(rx: &[u16], tx: &[u16]) -> Option<Self> {
        let mut rx_seen = Vec::with_capacity(rx.len());
        let mut rx_bytes = 0usize;
        for &idx in rx {
            let (_, len) = rx_group_slice(idx)?;
            if rx_seen.contains(&idx) {
                return None;
            }
            rx_seen.push(idx);
            rx_bytes += len;
        }
        if !rx_seen.contains(&RX_PDO_CONTROL) {
            return None;
        }

        let mut tx_seen = Vec::with_capacity(tx.len());
        let mut tx_bytes = 0usize;
        for &idx in tx {
            let (_, len) = tx_group_slice(idx)?;
            if tx_seen.contains(&idx) {
                return None;
            }
            tx_seen.push(idx);
            tx_bytes += len;
        }
        if !tx_seen.contains(&TX_PDO_FEEDBACK) {
            return None;
        }

        Some(Self {
            rx_groups: rx_seen,
            tx_groups: tx_seen,
            rx_bytes,
            tx_bytes,
        })
    }

    pub(super) fn resolve(
        rx_read: Option<&[u16]>,
        tx_read: Option<&[u16]>,
        out_bytes: usize,
        in_bytes: usize,
    ) -> Option<Self> {
        if let (Some(rx), Some(tx)) = (rx_read, tx_read)
            && let Some(mapped) = Self::from_assigned(rx, tx)
            && mapped.rx_bytes == out_bytes
            && mapped.tx_bytes == in_bytes
        {
            return Some(mapped);
        }
        if out_bytes == ETHERCAT_RX_BYTES && in_bytes == ETHERCAT_TX_BYTES {
            return Some(Self::full());
        }
        None
    }

    pub(super) fn for_profile(profile: &str) -> Option<Self> {
        match profile {
            "compact" => Some(Self::compact()),
            "full" => Some(Self::full()),
            "slave" => None,
            _ => Some(Self::standard()),
        }
    }

    pub(super) fn has_rx_tuning(&self) -> bool {
        self.rx_groups.contains(&RX_PDO_TUNING)
    }

    pub(super) fn has_tx_echo(&self) -> bool {
        self.tx_groups.contains(&TX_PDO_ECHO)
    }

    pub(super) fn has_tx_diagnostics(&self) -> bool {
        self.tx_groups.contains(&TX_PDO_DIAGNOSTICS)
    }

    pub(super) fn pack_rx_into<'a>(
        &self,
        full: &[u8; ETHERCAT_RX_BYTES],
        out: &'a mut [u8; ETHERCAT_RX_BYTES],
    ) -> &'a [u8] {
        let mut cursor = 0usize;
        for &idx in &self.rx_groups {
            if let Some((off, len)) = rx_group_slice(idx) {
                out[cursor..cursor + len].copy_from_slice(&full[off..off + len]);
                cursor += len;
            }
        }
        &out[..cursor]
    }

    pub(super) fn pack_rx(&self, full: &[u8; ETHERCAT_RX_BYTES]) -> Vec<u8> {
        let mut buf = [0u8; ETHERCAT_RX_BYTES];
        self.pack_rx_into(full, &mut buf).to_vec()
    }

    pub(super) fn unpack_tx(&self, wire: &[u8]) -> Option<[u8; ETHERCAT_TX_BYTES]> {
        if wire.len() < self.tx_bytes {
            return None;
        }
        let mut full = [0u8; ETHERCAT_TX_BYTES];
        let mut cursor = 0usize;
        for &idx in &self.tx_groups {
            let (off, len) = tx_group_slice(idx)?;
            full[off..off + len].copy_from_slice(&wire[cursor..cursor + len]);
            cursor += len;
        }
        Some(full)
    }
}

fn read_pdo_assign(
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

fn write_pdo_assign(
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum EthercatProtocol {
    AbdFoc(EthercatPdoMapping),
    Fsaneo,
    Tchl(Box<ethercat_tchl::TchlSession>),
}

impl EthercatProtocol {
    pub(super) fn has_rx_tuning(&self) -> bool {
        match self {
            Self::AbdFoc(mapping) => mapping.has_rx_tuning(),
            Self::Fsaneo | Self::Tchl(_) => false,
        }
    }

    pub(super) fn has_tx_echo(&self) -> bool {
        match self {
            Self::AbdFoc(mapping) => mapping.has_tx_echo(),
            Self::Fsaneo => true,
            Self::Tchl(_) => false,
        }
    }

    pub(super) fn uses_pdo_profile(&self) -> bool {
        matches!(self, Self::AbdFoc(_))
    }

    pub(super) fn sizes(&self) -> (usize, usize) {
        match self {
            Self::AbdFoc(mapping) => (mapping.rx_bytes, mapping.tx_bytes),
            Self::Fsaneo => (FSANEO_RX_BYTES, FSANEO_TX_BYTES),
            Self::Tchl(session) => (session.layout.rx_bytes, session.layout.tx_bytes),
        }
    }
}

fn fsaneo_special_cmd(flags: u8) -> u8 {
    match flags {
        0 => 0,
        1 => 9,
        2 => 0,
        8 => 8,
        16 => 2,
        24 => 7,
        32 => 5,
        128 => 10,
        129 => 11,
        130 => 12,
        131 => 13,
        132 => 14,
        136 => 6,
        144 => 15,
        145 => 16,
        146 => 17,
        147 => 18,
        148 => 19,
        _ => 0,
    }
}

fn fsaneo_is_calibration_flag(flags: u8) -> bool {
    matches!(flags, 1 | 8 | 24 | 32 | 128 | 129 | 136 | 144..=148)
}

pub(super) fn pack_fsaneo_rx(
    eff_ctrl: u16,
    desired_mode: i8,
    eff_flags: u8,
    sequence: u32,
    eff_target: f32,
    vel_ff: f32,
    trq_ff: f32,
) -> [u8; FSANEO_RX_BYTES] {
    let seq = sequence.max(1);
    let special = fsaneo_special_cmd(eff_flags);
    let is_pos_mode = matches!(desired_mode, 1 | 8 | -128);
    let is_trq_mode = matches!(desired_mode, 4 | 10 | -124);
    let is_ff_mode = matches!(desired_mode, 1 | 3 | 8 | 9 | -128);

    let pos = if is_pos_mode && eff_target.is_finite() {
        eff_target
    } else {
        0.0
    };
    let vel = if !is_pos_mode && !is_trq_mode && eff_target.is_finite() {
        eff_target
    } else {
        0.0
    };
    let ff_effort = if is_ff_mode && trq_ff.is_finite() {
        trq_ff
    } else {
        0.0
    };
    let trq_target = if is_trq_mode && eff_target.is_finite() {
        eff_target
    } else {
        0.0
    };
    let v_ff_val = if is_pos_mode && vel_ff.is_finite() {
        vel_ff
    } else {
        0.0
    };

    let mut values = [0u8; 16];
    values[0..4].copy_from_slice(&pos.to_le_bytes());
    values[4..6].copy_from_slice(&ethercat::float16::encode(vel).to_le_bytes());
    values[6..8].copy_from_slice(&ethercat::float16::encode(ff_effort).to_le_bytes());
    values[8..10].copy_from_slice(&ethercat::float16::encode(trq_target).to_le_bytes());
    values[10..12].copy_from_slice(&ethercat::float16::encode(trq_target).to_le_bytes());
    values[12..14].copy_from_slice(&ethercat::float16::encode(v_ff_val).to_le_bytes());
    values[14..16].copy_from_slice(&ethercat::float16::encode(ff_effort).to_le_bytes());

    let mut payload = [0u8; 24];
    payload[0..4].copy_from_slice(&seq.to_le_bytes());
    payload[4..6].copy_from_slice(&eff_ctrl.to_le_bytes());
    payload[6] = desired_mode as u8;
    payload[7..23].copy_from_slice(&values);
    payload[23] = special;
    let checksum = crc32fast::hash(&payload);

    let mut wire = [0u8; FSANEO_RX_BYTES];
    wire[0..2].copy_from_slice(&eff_ctrl.to_le_bytes());
    wire[2..6].copy_from_slice(&checksum.to_le_bytes());
    wire[6..10].copy_from_slice(&seq.to_le_bytes());
    wire[10] = desired_mode as u8;
    wire[11..27].copy_from_slice(&values);
    wire[27] = special;
    wire
}

pub struct LiveEthercatSession {
    pub(super) master: ethercat::Master,
    pub(super) nic: String,
    pub(super) slave: u16,
    pub(super) pdo_profile: String,
    pub(super) protocol: EthercatProtocol,
}

impl LiveEthercatSession {
    pub(super) fn stop_safely(mut self, sequence: u32) {
        let wire = match &self.protocol {
            EthercatProtocol::AbdFoc(mapping) => {
                let mut safe = [0u8; ETHERCAT_RX_BYTES];
                safe[4..8].copy_from_slice(&sequence.to_le_bytes());
                mapping.pack_rx(&safe)
            }
            EthercatProtocol::Fsaneo => pack_fsaneo_rx(0, 9, 0, sequence, 0.0, 0.0, 0.0).to_vec(),
            EthercatProtocol::Tchl(session) => {
                let safe = ethercat_tchl::TchlRxCommand {
                    controlword: 6,
                    mode: 8,
                    ..Default::default()
                };
                session.layout.pack_rx(&safe)
            }
        };
        let _ = self.master.write_outputs(self.slave, &wire);
        let _ = self.master.exchange_cycle(2_000);
        let _ = self.master.stop();
    }
}

impl RtlinkDaemonState {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn build_ethercat_command(
        &self,
        eff_ctrl: u16,
        desired_mode: i8,
        eff_flags: u8,
        sequence: u32,
        eff_target: f32,
        vel_ff: f32,
        trq_ff: f32,
        sound: Option<[f32; 5]>,
        tuning: Option<(u32, [f32; motion::tuning::SLOT_COUNT])>,
    ) -> [u8; ETHERCAT_RX_BYTES] {
        let mut cmd = [0u8; ETHERCAT_RX_BYTES];
        let eff_ctrl = if eff_flags == 0 && tuning.is_some_and(|(m, _)| m != 0) {
            eff_ctrl | motion::tuning::CONTROLWORD_TUNING_WRITE
        } else {
            eff_ctrl
        };
        cmd[0..2].copy_from_slice(&eff_ctrl.to_le_bytes());
        cmd[2] = desired_mode as u8;
        cmd[3] = eff_flags;
        cmd[4..8].copy_from_slice(&sequence.to_le_bytes());

        let routed_off = self
            .profile
            .connection
            .mailbox
            .as_ref()
            .and_then(|spec| {
                spec.target_routing
                    .iter()
                    .find(|r| r.modes.contains(&i64::from(desired_mode)))
                    .map(|r| r.offset.saturating_sub(32))
            })
            .unwrap_or(match desired_mode {
                1 | 8 | -128 => 8,
                10 | -124 => 16,
                _ => 12,
            });
        if (8..=64).contains(&routed_off) && eff_target.is_finite() {
            cmd[routed_off..routed_off + 4].copy_from_slice(&eff_target.to_le_bytes());
        }
        if routed_off != 12 && vel_ff.is_finite() {
            cmd[12..16].copy_from_slice(&vel_ff.to_le_bytes());
        }
        let eff_trq_ff = if matches!(desired_mode, -126 | -125) {
            0.0f32
        } else {
            trq_ff
        };
        if routed_off != 16 && eff_trq_ff.is_finite() {
            cmd[16..20].copy_from_slice(&eff_trq_ff.to_le_bytes());
        }
        if let Some(kp) = self
            .rxpdo_values
            .get("pd_kp")
            .and_then(as_f64)
            .filter(|v| v.is_finite())
        {
            cmd[24..28].copy_from_slice(&(kp as f32).to_le_bytes());
        }
        if let Some(kd) = self
            .rxpdo_values
            .get("pd_kd")
            .and_then(as_f64)
            .filter(|v| v.is_finite())
        {
            cmd[28..32].copy_from_slice(&(kd as f32).to_le_bytes());
        }
        if eff_flags == 0
            && let Some((mask, values)) = tuning.filter(|(m, _)| *m != 0)
        {
            for (i, &val) in values.iter().enumerate() {
                if i < 8 {
                    let off = 24 + i * 4;
                    cmd[off..off + 4].copy_from_slice(&val.to_le_bytes());
                } else if (mask & motion::tuning::TUNING_TORQUE_LIMIT) != 0 {
                    cmd[60..64].copy_from_slice(&val.to_le_bytes());
                }
            }
            cmd[56..60].copy_from_slice(&mask.to_le_bytes());
        } else if eff_flags == 0
            && let Some(snd) = sound
        {
            for (i, &val) in snd.iter().enumerate() {
                let off = 48 + i * 4;
                cmd[off..off + 4].copy_from_slice(&val.to_le_bytes());
            }
        }
        cmd
    }

    #[cfg(test)]
    pub(super) fn decode_ethercat_feedback(&mut self, inputs: &[u8]) -> bool {
        self.decode_ethercat_feedback_mapped(inputs, &EthercatPdoMapping::full())
            .is_some()
    }

    pub(super) fn decode_ethercat_feedback_mapped(
        &mut self,
        inputs: &[u8],
        mapping: &EthercatPdoMapping,
    ) -> Option<(u16, u32, Option<bool>)> {
        let full = mapping.unpack_tx(inputs)?;
        let has_echo = mapping.has_tx_echo();

        let mut buf = [0u8; 256];
        buf[32..100].copy_from_slice(&self.ethercat_last_cmd[0..68]);
        buf[124..256].copy_from_slice(&full[0..132]);

        update_value(&mut self.txpdo_values, "valid_flags", f64::from(buf[127]));
        let mut got_any = false;
        for entry in &self.profile.pdo.txpdo {
            if has_echo && word(&buf, 184) != 0 && entry.key() == "completed_calibrations" {
                continue;
            }
            if let Some(off) = entry.effective_mailbox_offset() {
                let off_usize = off as usize;
                if !has_echo && off_usize >= 184 {
                    continue;
                }
                if off_usize < buf.len()
                    && let Some(val) = entry.decode_from_slice(&buf[off_usize..])
                {
                    update_value(&mut self.txpdo_values, entry.key(), val);
                    got_any = true;
                } else {
                    self.txpdo_values.remove(entry.key());
                }
            }
        }
        let mut echo_fault_words = false;
        let echo_owned = if has_echo {
            update_value(
                &mut self.txpdo_values,
                "rx_controlword",
                f64::from(u16::from_le_bytes([buf[248], buf[249]])),
            );
            update_value(
                &mut self.txpdo_values,
                "error_code",
                f64::from(feedback_error(&buf)),
            );
            got_any |= self.decode_mailbox_readback(&buf, true);
            if word(&buf, 184) == 0 {
                for (i, id) in rt_shared::drive_error::FAULT_WORD_SIGNAL_IDS[1..]
                    .iter()
                    .enumerate()
                {
                    update_value(
                        &mut self.txpdo_values,
                        id,
                        f64::from(word(&buf, 192 + i * 4)),
                    );
                }
                echo_fault_words = true;
                let angle = f32::from_bits(word(&buf, 212));
                if angle.is_finite() {
                    update_value(
                        &mut self.txpdo_values,
                        "electrical_angle_rad",
                        f64::from(angle),
                    );
                }
            }
            Some((word(&buf, 236) & 2) != 0)
        } else {
            None
        };
        if mapping.has_tx_diagnostics()
            && u32::from_le_bytes(full[132..136].try_into().unwrap()) == DIAG_MAGIC
        {
            self.diagnostics.receive_ethercat(&full[132..320]);
            if !echo_fault_words {
                let (diag_faults, _) = self.diagnostics.active_masks();
                for (i, id) in rt_shared::drive_error::FAULT_WORD_SIGNAL_IDS[1..]
                    .iter()
                    .enumerate()
                {
                    update_value(&mut self.txpdo_values, id, f64::from(diag_faults[i + 1]));
                }
            }
        }
        if got_any {
            let statusword = u16::from_le_bytes([full[0], full[1]]);
            let fb_seq = u32::from_le_bytes([full[8], full[9], full[10], full[11]]);
            Some((statusword, fb_seq, echo_owned))
        } else {
            None
        }
    }

    fn infer_fsaneo_legacy_stage(&self, valid: u8, raw_progress: u32) -> u32 {
        let active = (valid & 16) != 0;
        let Some((wf_id, phase)) = self
            .workflow_states
            .iter()
            .find(|(_, p)| matches!(p, WorkflowPhase::Running { .. }))
        else {
            return 0;
        };
        let feedback_seen = matches!(
            phase,
            WorkflowPhase::Running {
                feedback_seen: true,
                ..
            }
        );
        if !active && feedback_seen && raw_progress == 1000 {
            return self
                .profile
                .workflows
                .iter()
                .find(|w| w["id"].as_str() == Some(wf_id.as_str()))
                .and_then(|w| w["poll"].get("readyValue"))
                .and_then(as_f64)
                .map_or(0, |v| v.round().clamp(0.0, 255.0) as u32);
        }
        if active && wf_id == "electrical_zero" {
            return if raw_progress < 30 {
                1
            } else if raw_progress < 500 {
                2
            } else if raw_progress < 975 {
                3
            } else {
                4
            };
        }
        0
    }

    pub(super) fn decode_fsaneo_feedback(
        &mut self,
        inputs: &[u8],
    ) -> Option<(u16, u32, Option<bool>)> {
        if inputs.len() < FSANEO_TX_BYTES {
            return None;
        }
        let u16_at = |off: usize| u16::from_le_bytes([inputs[off], inputs[off + 1]]);
        let u32_at = |off: usize| u32::from_le_bytes(inputs[off..off + 4].try_into().unwrap());
        let f16_at = |off: usize| ethercat::float16::decode(u16_at(off));

        let statusword = u16_at(0);
        let mode = inputs[10];
        let pos = f32::from_le_bytes(inputs[11..15].try_into().unwrap());
        let vel = f16_at(15);
        let iq = f16_at(17);
        let load_torque = f16_at(19);
        let em_torque = f16_at(21);
        let inv_temp = f16_at(23);
        let mot_temp = f16_at(25);
        let vbus = f16_at(27);
        let faults = u32_at(29);
        let echo_word = u32_at(33);
        let valid_and_progress = u32_at(37);
        let capabilities = u32_at(41);
        let protocol_magic = u32_at(45);
        let fb_seq = u32_at(49);
        let sample_us = u32_at(53);
        let ext_word = u32_at(57);
        let is_abd2 = protocol_magic == FSANEO_PROTOCOL_MAGIC;
        self.ethercat_has_tx_echo = is_abd2;
        let valid = if is_abd2 {
            (valid_and_progress & 0xFF) as u8
        } else {
            0x02 | 0x20 | 0x40
        };
        let raw_progress = if is_abd2 {
            (valid_and_progress >> 8) & 0xFFFF
        } else {
            0
        };
        let has_ext = is_abd2 && (ext_word & FSANEO_EXT_VALID_BIT) != 0;
        let (cal_stage, ext_error_code, ext_completed, ext_features) = if has_ext {
            let stage = ext_word & 0xFF;
            let has_err = (ext_word & FSANEO_EXT_ERROR_BIT) != 0;
            let payload16 = ((ext_word >> 8) & 0xFFFF) as u16;
            let feats = ((ext_word >> 25) & 0x3F) as u8;
            if has_err {
                (stage, payload16, None, feats)
            } else {
                (stage, 0u16, Some(payload16), feats)
            }
        } else if is_abd2 {
            let stage = self.infer_fsaneo_legacy_stage(valid, raw_progress);
            let closed_loop = matches!(mode as i8, 1 | 3 | 4 | 8 | 9 | 10 | -128);
            let sensorless = (((echo_word & 0xFFFF) as u16) & 0x0800) != 0;
            let aligned = (valid & 8) != 0 && closed_loop && !sensorless;
            (stage, 0u16, Some(u16::from(aligned)), 0u8)
        } else {
            (0, 0u16, None, 0u8)
        };
        let cal_progress = raw_progress | ((cal_stage & 0xFF) << 16);

        let mut buf = [0u8; 256];
        buf[32..100].copy_from_slice(&self.ethercat_last_cmd[0..68]);
        buf[124..126].copy_from_slice(&statusword.to_le_bytes());
        buf[126] = mode;
        buf[127] = valid;
        buf[128..132].copy_from_slice(&faults.to_le_bytes());
        buf[132..136].copy_from_slice(&fb_seq.to_le_bytes());
        buf[136..140].copy_from_slice(&sample_us.to_le_bytes());
        buf[140..144].copy_from_slice(&f32::NAN.to_le_bytes());
        buf[144..148].copy_from_slice(&f32::NAN.to_le_bytes());
        buf[148..152].copy_from_slice(&pos.to_le_bytes());
        buf[152..156].copy_from_slice(&vel.to_le_bytes());
        buf[156..160].copy_from_slice(&iq.to_le_bytes());
        buf[160..164].copy_from_slice(&em_torque.to_le_bytes());
        buf[164..168].copy_from_slice(&load_torque.to_le_bytes());
        buf[168..172].copy_from_slice(&vbus.to_le_bytes());
        buf[172..176].copy_from_slice(&inv_temp.to_le_bytes());
        buf[176..180].copy_from_slice(&mot_temp.to_le_bytes());
        buf[180..184].copy_from_slice(&cal_progress.to_le_bytes());
        buf[190..192].copy_from_slice(&ext_error_code.to_le_bytes());
        buf[212..216].copy_from_slice(&f32::NAN.to_le_bytes());
        if let Some(mask) = ext_completed {
            buf[216..220].copy_from_slice(&f32::from(mask).to_le_bytes());
        } else {
            buf[216..220].copy_from_slice(&f32::NAN.to_le_bytes());
        }
        buf[220..224].copy_from_slice(&f32::NAN.to_le_bytes());
        buf[240..244].copy_from_slice(&self.ethercat_last_cmd[12..16]);
        buf[244..248].copy_from_slice(&self.ethercat_last_cmd[16..20]);
        let echo_owned = if is_abd2 {
            let echo_cw = (echo_word & 0xFFFF) as u16;
            let echo_flags = ((echo_word >> 24) & 0xFF) as u8;
            buf[236..240].copy_from_slice(&u32::from(echo_flags).to_le_bytes());
            buf[248..250].copy_from_slice(&echo_cw.to_le_bytes());
            buf[250] = ((echo_word >> 16) & 0xFF) as u8;
            buf[251] = ext_features;
            buf[252..256].copy_from_slice(&capabilities.to_le_bytes());
            update_value(&mut self.txpdo_values, "rx_controlword", f64::from(echo_cw));
            update_value(
                &mut self.txpdo_values,
                "error_code",
                f64::from(ext_error_code),
            );
            Some((echo_flags & 2) != 0)
        } else {
            buf[248..250].copy_from_slice(&self.ethercat_last_cmd[0..2]);
            buf[250] = self.ethercat_last_cmd[2];
            None
        };

        update_value(&mut self.txpdo_values, "valid_flags", f64::from(buf[127]));
        let mut got_any = false;
        for entry in &self.profile.pdo.txpdo {
            if ext_completed.is_none() && entry.key() == "completed_calibrations" {
                continue;
            }
            if let Some(off) = entry.effective_mailbox_offset() {
                let off_usize = off as usize;
                if off_usize < buf.len()
                    && let Some(val) = entry.decode_from_slice(&buf[off_usize..])
                {
                    update_value(&mut self.txpdo_values, entry.key(), val);
                    got_any = true;
                } else {
                    self.txpdo_values.remove(entry.key());
                }
            }
        }
        got_any |= self.decode_mailbox_readback(&buf, true);
        got_any.then_some((statusword, fb_seq, echo_owned))
    }

    pub(super) fn close_ethercat_session(&mut self, live: &mut Option<LiveEthercatSession>) {
        if let Some(session) = live.take() {
            self.mbox_sequence = self.mbox_sequence.wrapping_add(1).max(1);
            session.stop_safely(self.mbox_sequence);
        }
        self.ethercat_pdo_active = false;
        self.ethercat_has_rx_tuning = false;
        self.ethercat_has_tx_echo = false;
        self.ethercat_session_claimed = false;
        self.ethercat_claim_started = None;
        self.ethercat_claim_cycles = 0;
        self.ethercat_claim_warned = false;
        self.ethercat_fsaneo_cal_flags = None;
        self.ethercat_last_cmd = [0u8; ETHERCAT_RX_BYTES];
        if let Some(mut tchl) = self.tchl_active.take() {
            tchl.sdo.fail_all("EtherCAT 会话已关闭");
        }
    }

    pub(super) fn reboot_ethercat_slave(&mut self, live: &mut Option<LiveEthercatSession>) {
        self.reboot_requested = false;
        self.sdo.reset();
        self.pending_flag_pulses.clear();
        self.pending_ctrl_pulses.clear();
        let is_fsaneo = live
            .as_ref()
            .is_some_and(|s| matches!(s.protocol, EthercatProtocol::Fsaneo));
        let is_tchl = live
            .as_ref()
            .is_some_and(|s| matches!(s.protocol, EthercatProtocol::Tchl(_)))
            || self.tchl_active.is_some();
        let slave = live
            .as_ref()
            .map(|s| s.slave)
            .unwrap_or_else(|| self.ethercat_slave.max(1));
        let mut master_opt = live.take().map(|mut s| {
            let _ = s.master.stop();
            s.master
        });
        self.ethercat_pdo_active = false;
        self.ethercat_has_rx_tuning = false;
        self.ethercat_has_tx_echo = false;
        self.ethercat_session_claimed = false;
        self.ethercat_claim_started = None;
        self.ethercat_claim_cycles = 0;
        self.ethercat_claim_warned = false;
        self.ethercat_fsaneo_cal_flags = None;
        self.ethercat_last_cmd = [0u8; ETHERCAT_RX_BYTES];
        if let Some(mut tchl) = self.tchl_active.take() {
            tchl.sdo.fail_all("设备正在重启");
        }

        if is_fsaneo {
            drop(master_opt);
            self.push_log(
                "warn",
                "ethercat",
                "FSANeo 外部 CM4 固件不支持 EtherCAT 远程重启",
            );
            self.revision += 1;
            return;
        }

        let (idx, payload): (u16, Vec<u8>) = if is_tchl {
            (
                ethercat_tchl::sdo::PR8_00_SOFTWARE_RESET_INDEX,
                1u16.to_le_bytes().to_vec(),
            )
        } else {
            (
                ETHERCAT_RESTART_INDEX,
                ETHERCAT_RESTART_SIGNATURE.to_le_bytes().to_vec(),
            )
        };
        let reboot_res = if let Some(master) = master_opt.as_mut() {
            master.sdo_write(slave, idx, 0, &payload)
        } else if !self.ethercat_nic.trim().is_empty() {
            ethercat::Master::open(&self.ethercat_nic)
                .and_then(|mut master| master.sdo_write(slave, idx, 0, &payload))
        } else {
            Err("未选择 EtherCAT 网卡".into())
        };
        drop(master_opt);
        self.started = Instant::now();
        self.pending_scope_rows.clear();
        self.send_to_rtscope("scope.configure", json!({"action": "clear"}));
        match reboot_res {
            Ok(()) => self.push_log("info", "ethercat", "已通过 EtherCAT 重启目标设备"),
            Err(e) => self.push_log("warn", "ethercat", format!("EtherCAT 重启命令失败: {e}")),
        }
        self.revision += 1;
        thread::sleep(Duration::from_millis(120));
    }

    pub(super) fn open_ethercat_session(&mut self) -> Result<Option<LiveEthercatSession>, String> {
        self.open_ethercat_session_with_identity(&Value::Null, None, false)
    }

    pub(super) fn open_ethercat_session_with_identity(
        &mut self,
        sn_param: &Value,
        explicit_label: Option<Option<String>>,
        use_uid_identity: bool,
    ) -> Result<Option<LiveEthercatSession>, String> {
        if crate::session_share::find_ethercat_session_any(Some(&self.ethercat_nic))
            .ok()
            .flatten()
            .is_some()
        {
            self.ethercat_pdo_unsupported = true;
            let (root, model, target_name, _) = self.active_device_target();
            self.ensure_records_for(sn_param, &root, &model, &target_name)?;
            self.push_log(
                "info",
                "ethercat",
                "检测到外部共享 EtherCAT 会话, 保持 SDO 兼容模式",
            );
            return Ok(None);
        }
        let mut master = match ethercat::Master::open(&self.ethercat_nic) {
            Ok(master) => master,
            Err(e) => {
                if !self.connected {
                    self.scanned_slaves.clear();
                    self.ethercat_slave = 0;
                }
                return Err(e);
            }
        };
        self.scanned_slaves = Self::format_ethercat_slaves(&master.slaves);
        let slave = if self.ethercat_slave > 0
            && master
                .slaves
                .iter()
                .any(|s| s.position == self.ethercat_slave)
        {
            self.ethercat_slave
        } else if let Some(first) = master.slaves.first() {
            self.ethercat_slave = first.position;
            first.position
        } else {
            return Err("未检测到任何 EtherCAT 从站".into());
        };
        let Some(slave_info) = master.slaves.iter().find(|s| s.position == slave).cloned() else {
            return Err("未检测到任何 EtherCAT 从站".into());
        };
        if slave_info.vendor == ethercat_tchl::TCHL_VENDOR_ID {
            return self.open_tchl_session(
                master,
                slave,
                &slave_info,
                sn_param,
                explicit_label,
                use_uid_identity,
            );
        }
        let is_fsaneo =
            slave_info.vendor == FSANEO_VENDOR_ID && slave_info.product == FSANEO_PRODUCT_CODE;
        let probed_uid = if is_fsaneo {
            None
        } else {
            Self::read_ethercat_uid_from_master(&mut master, slave, &slave_info)
        };

        let (rx_read, tx_read) = if is_fsaneo {
            (None, None)
        } else {
            if let Ok(magic) = master.sdo_read(slave, 0x2000, 0)
                && magic.len() >= 4
                && u32::from_le_bytes(magic[..4].try_into().unwrap()) != ETHERCAT_PROTOCOL_MAGIC
            {
                self.ethercat_pdo_unsupported = true;
                let ext_root = self.external_devices_base().join("ethercat");
                let ext_name = if slave_info.name.trim().is_empty() {
                    "EtherCAT 从站"
                } else {
                    slave_info.name.trim()
                };
                self.ensure_records_for(sn_param, &ext_root, "ethercat", ext_name)?;
                self.remember_active_uid(probed_uid, explicit_label, use_uid_identity);
                self.push_log(
                    "info",
                    "ethercat",
                    "该 EtherCAT 从站未使用 ABD-FOC 周期协议, 保持 SDO 模式",
                );
                return Ok(None);
            }
            if let Some(desired) = EthercatPdoMapping::for_profile(&self.ethercat_pdo_profile) {
                let _ =
                    write_pdo_assign(&mut master, slave, RX_PDO_ASSIGN_INDEX, &desired.rx_groups);
                let _ =
                    write_pdo_assign(&mut master, slave, TX_PDO_ASSIGN_INDEX, &desired.tx_groups);
            }
            (
                read_pdo_assign(&mut master, slave, RX_PDO_ASSIGN_INDEX),
                read_pdo_assign(&mut master, slave, TX_PDO_ASSIGN_INDEX),
            )
        };

        master.map()?;
        let Some(info) = master.slaves.iter().find(|s| s.position == slave) else {
            return Err("EtherCAT 从站映射后丢失".into());
        };
        let out_bytes = info.output_bits.div_ceil(8);
        let in_bytes = info.input_bits.div_ceil(8);
        let protocol = if is_fsaneo {
            if out_bytes == FSANEO_RX_BYTES && in_bytes == FSANEO_TX_BYTES {
                EthercatProtocol::Fsaneo
            } else {
                self.ethercat_pdo_unsupported = true;
                let fsaneo_root = self.external_devices_base().join("FSANeo");
                self.ensure_records_for(sn_param, &fsaneo_root, "FSANeo", "FSANeo")?;
                self.push_log(
                    "info",
                    "ethercat",
                    format!(
                        "FSANeo 从站 PDO 长度 ({out_bytes}/{in_bytes} B) 与预期 ({FSANEO_RX_BYTES}/{FSANEO_TX_BYTES} B) 不符, 保持 SDO 模式"
                    ),
                );
                return Ok(None);
            }
        } else if let Some(mapping) =
            EthercatPdoMapping::resolve(rx_read.as_deref(), tx_read.as_deref(), out_bytes, in_bytes)
        {
            EthercatProtocol::AbdFoc(mapping)
        } else {
            self.ethercat_pdo_unsupported = true;
            let ext_root = self.external_devices_base().join("ethercat");
            let ext_name = if slave_info.name.trim().is_empty() {
                "EtherCAT 从站"
            } else {
                slave_info.name.trim()
            };
            self.ensure_records_for(sn_param, &ext_root, "ethercat", ext_name)?;
            self.remember_active_uid(probed_uid, explicit_label, use_uid_identity);
            self.push_log(
                "info",
                "ethercat",
                format!(
                    "EtherCAT 从站 PDO 长度 ({out_bytes}/{in_bytes} B) 非 ABD-FOC 协议, 保持 SDO 模式"
                ),
            );
            return Ok(None);
        };

        if matches!(protocol, EthercatProtocol::Fsaneo) {
            let fsaneo_root = self.external_devices_base().join("FSANeo");
            self.ensure_records_for(sn_param, &fsaneo_root, "FSANeo", "FSANeo")?;
        } else {
            let root = self.project_device_root();
            let model = self.project_model_key();
            let project_name = self.profile.name.clone();
            self.ensure_records_for(sn_param, &root, &model, &project_name)?;
            self.remember_active_uid(probed_uid, explicit_label, use_uid_identity);
        }

        let desired_mode = self
            .rxpdo_values
            .get("mode")
            .and_then(as_f64)
            .map(|v| v.round() as i64)
            .unwrap_or(9)
            .clamp(-128, 127) as i8;
        self.mbox_sequence = self.mbox_sequence.wrapping_add(1).max(1);
        let init_cmd = self.build_ethercat_command(
            0,
            desired_mode,
            0,
            self.mbox_sequence,
            0.0,
            0.0,
            0.0,
            None,
            None,
        );
        let init_wire = match &protocol {
            EthercatProtocol::AbdFoc(mapping) => mapping.pack_rx(&init_cmd),
            EthercatProtocol::Fsaneo => {
                pack_fsaneo_rx(0, desired_mode, 0, self.mbox_sequence, 0.0, 0.0, 0.0).to_vec()
            }
            EthercatProtocol::Tchl(_) => unreachable!(),
        };
        let _ = master.set_watchdog(slave, ethercat_tchl::SM_WATCHDOG_TIMEOUT_MS);
        master.write_outputs(slave, &init_wire)?;
        self.ethercat_last_cmd = init_cmd;
        master.safe_op()?;
        master.start()?;
        let _ = master.exchange_cycle(2_000);

        self.ethercat_pdo_active = true;
        self.ethercat_has_rx_tuning = protocol.has_rx_tuning();
        self.ethercat_has_tx_echo = protocol.has_tx_echo();
        self.ethercat_session_claimed = false;
        self.ethercat_claim_started = Some(Instant::now());
        self.ethercat_claim_cycles = 0;
        self.ethercat_claim_warned = false;
        self.ethercat_fsaneo_cal_flags = None;
        self.last_hw_error_at = None;
        self.last_cmd_write_at = None;
        self.last_cmd_signature = 0;
        let (rx_bytes, tx_bytes) = protocol.sizes();
        let nic_lbl = self
            .network_adapters
            .iter()
            .find(|a| a["value"].as_str() == Some(self.ethercat_nic.as_str()))
            .and_then(|a| a["label"].as_str())
            .unwrap_or(self.ethercat_nic.as_str());
        let mode_tag = match &protocol {
            EthercatProtocol::AbdFoc(_) => "ABD-FOC",
            EthercatProtocol::Fsaneo => "FSANeo 外部 CM4",
            EthercatProtocol::Tchl(_) => unreachable!(),
        };
        self.push_log(
            "info",
            "ethercat",
            format!(
                "EtherCAT 周期 PDO 已就绪 ({mode_tag} · {nic_lbl} · 从站 #{slave} · Rx {rx_bytes}B / Tx {tx_bytes}B)"
            ),
        );
        self.revision += 1;
        Ok(Some(LiveEthercatSession {
            master,
            nic: self.ethercat_nic.clone(),
            slave,
            pdo_profile: self.ethercat_pdo_profile.clone(),
            protocol,
        }))
    }

    pub(super) fn has_active_or_pending_workflow(&self) -> bool {
        self.feedback_calibrating()
            || self.workflow_states.values().any(|phase| {
                matches!(
                    phase,
                    WorkflowPhase::Running { .. } | WorkflowPhase::PendingConfirm
                )
            })
    }

    pub(super) fn observe_ethercat_ownership(&mut self, echo_owned: Option<bool>, now: Instant) {
        match echo_owned {
            Some(true) => {
                if !self.ethercat_session_claimed {
                    if self.comm_timeout_count > 0 {
                        self.comm_reclaim_count = self.comm_reclaim_count.saturating_add(1);
                    }
                    self.ethercat_session_claimed = true;
                    self.ethercat_claim_warned = false;
                }
            }
            Some(false) => {
                if self.ethercat_session_claimed {
                    self.comm_timeout_count = self.comm_timeout_count.saturating_add(1);
                    self.last_comm_fault_status = Some(4);
                    self.ethercat_session_claimed = false;
                    self.ethercat_claim_started = Some(now);
                    self.ethercat_claim_cycles = 0;
                    self.ethercat_claim_warned = false;
                    if !self.can_auto_reclaim_idle() {
                        self.reset_motion_commands();
                        self.workflow_states.clear();
                        self.archive.cancel();
                        if self
                            .last_session_loss_log_at
                            .is_none_or(|t| t.elapsed() >= Duration::from_millis(1500))
                        {
                            self.last_session_loss_log_at = Some(Instant::now());
                            self.push_log(
                                "error",
                                "ethercat",
                                "EtherCAT 控制会话已超时, 已撤销使能并保持在线自动重握",
                            );
                        }
                        self.revision += 1;
                    }
                } else if self.ethercat_claim_started.is_none() {
                    self.ethercat_claim_started = Some(now);
                }
            }
            None => {
                self.ethercat_claim_cycles = self.ethercat_claim_cycles.saturating_add(1);
                let started = *self.ethercat_claim_started.get_or_insert(now);
                if !self.ethercat_session_claimed
                    && self.ethercat_claim_cycles >= ETHERCAT_CLAIM_FALLBACK_CYCLES
                    && now.saturating_duration_since(started) >= ETHERCAT_CLAIM_FALLBACK_HOLD
                {
                    self.ethercat_session_claimed = true;
                    self.ethercat_claim_warned = false;
                }
            }
        }
    }

    pub(super) fn step_ethercat_tx(
        &mut self,
        protocol: &EthercatProtocol,
        now: Instant,
        now_s: f64,
        write_outputs: impl FnOnce(&[u8]) -> Result<(), String>,
    ) -> Result<bool, String> {
        if let EthercatProtocol::Tchl(session) = protocol {
            return self.step_tchl_tx(session, now, now_s, write_outputs);
        }
        self.step_midi();
        let is_fsaneo = matches!(protocol, EthercatProtocol::Fsaneo);
        let cur_statusword = self.txpdo_values.get("statusword").copied().unwrap_or(0.0) as u16;
        let desired_mode = self
            .rxpdo_values
            .get("mode")
            .and_then(as_f64)
            .map(|v| v.round() as i64)
            .unwrap_or(9)
            .clamp(-128, 127) as i8;

        let last_cw = u16::from_le_bytes([self.ethercat_last_cmd[0], self.ethercat_last_cmd[1]]);
        let last_flags = self.ethercat_last_cmd[3];
        let pulse_ready = self
            .last_pulse_step_at
            .is_none_or(|t| now.saturating_duration_since(t) >= ETHERCAT_PULSE_HOLD);
        if pulse_ready && self.pending_ctrl_pulses.is_empty() && self.pending_flag_pulses.is_empty()
        {
            self.last_pulse_step_at = None;
        }
        let waiting_echo = self.can_waiting_for_echo();
        let holding_pulse = self.last_pulse_step_at.is_some() && !pulse_ready;
        let unclaimed = !self.ethercat_session_claimed;

        if unclaimed
            && !self.ethercat_claim_warned
            && self
                .ethercat_claim_started
                .is_some_and(|t| now.saturating_duration_since(t) >= ETHERCAT_CLAIM_WARN_AFTER)
        {
            self.ethercat_claim_warned = true;
            self.push_log(
                "warn",
                "ethercat",
                "EtherCAT 尚未获得设备控制权, 请确认未同时占用 J-Link 或 CAN-FD 会话",
            );
            self.revision += 1;
        }

        let (raw_t, eff_v, eff_q) = if unclaimed {
            (0.0, 0.0, 0.0)
        } else {
            self.compute_effective_motion_commands(cur_statusword, now_s)
        };
        let (eff_ctrl, eff_flags, force_tx, eff_t, next_pp) = if unclaimed {
            (0u16, 0u8, false, raw_t, None)
        } else if waiting_echo || holding_pulse {
            (last_cw, last_flags, false, raw_t, None)
        } else if let Some(&pulse_cw) = self.pending_ctrl_pulses.front() {
            (pulse_cw, 0u8, true, raw_t, None)
        } else {
            if is_fsaneo && self.ethercat_fsaneo_cal_flags.is_some() {
                while self.pending_flag_pulses.front() == Some(&0) {
                    self.pending_flag_pulses.pop_front();
                }
            }
            if let Some(&pulse_fl) = self.pending_flag_pulses.front() {
                (6u16, pulse_fl, true, raw_t, None)
            } else {
                if is_fsaneo
                    && self.ethercat_fsaneo_cal_flags.is_some()
                    && !self.has_active_or_pending_workflow()
                {
                    self.ethercat_fsaneo_cal_flags = None;
                }
                if is_fsaneo && let Some(held) = self.ethercat_fsaneo_cal_flags {
                    (6u16, held, false, raw_t, None)
                } else {
                    let enable_seq = self
                        .profile
                        .connection
                        .mailbox
                        .as_ref()
                        .map(|m| m.enable_sequence.as_slice())
                        .filter(|s| !s.is_empty())
                        .unwrap_or(&[6, 7, 15]);
                    let want_cw = self.desired_controlword();
                    let stepped_cw = step_cia402_enable(want_cw, cur_statusword, enable_seq);
                    let (pp_cw, pp_target, next_pp) = self.plan_pp_command(
                        stepped_cw,
                        cur_statusword,
                        desired_mode,
                        raw_t as f32,
                        now,
                    );
                    let eff_t = if desired_mode == 1 {
                        f64::from(pp_target)
                    } else {
                        raw_t
                    };
                    (pp_cw, 0u8, false, eff_t, Some(next_pp))
                }
            }
        };

        let mut sig_h = std::collections::hash_map::DefaultHasher::new();
        use std::hash::{Hash, Hasher};
        eff_ctrl.hash(&mut sig_h);
        desired_mode.hash(&mut sig_h);
        eff_flags.hash(&mut sig_h);
        eff_t.to_bits().hash(&mut sig_h);
        eff_v.to_bits().hash(&mut sig_h);
        eff_q.to_bits().hash(&mut sig_h);
        if desired_mode == -128 {
            if let Some(kp) = self.rxpdo_values.get("pd_kp").and_then(as_f64) {
                kp.to_bits().hash(&mut sig_h);
            }
            if let Some(kd) = self.rxpdo_values.get("pd_kd").and_then(as_f64) {
                kd.to_bits().hash(&mut sig_h);
            }
        }
        if !unclaimed
            && eff_flags == 0
            && let Some(snd) = self.pending_sound_frame
        {
            for v in snd {
                v.to_bits().hash(&mut sig_h);
            }
        }
        let cmd_sig = sig_h.finish();

        let keepalive_interval = if unclaimed {
            ETHERCAT_CLAIM_INTERVAL
        } else {
            self.profile
                .connection
                .mailbox
                .as_ref()
                .map(mailbox::command_refresh_interval)
                .unwrap_or(Duration::from_millis(16))
        };
        let keepalive_due = self
            .last_cmd_write_at
            .is_none_or(|t| now.saturating_duration_since(t) >= keepalive_interval);
        let send_tuning = !unclaimed
            && !holding_pulse
            && eff_flags == 0
            && self.pending_tuning_mask != 0
            && protocol.has_rx_tuning();
        let due_tx = if waiting_echo {
            keepalive_due
        } else {
            force_tx
                || send_tuning
                || (!unclaimed && !holding_pulse && self.sound_frame_dirty)
                || cmd_sig != self.last_cmd_signature
                || keepalive_due
        };

        if !due_tx {
            return Ok(false);
        }

        self.mbox_sequence = self.mbox_sequence.wrapping_add(1).max(1);
        let tuning_arg =
            send_tuning.then_some((self.pending_tuning_mask, self.pending_tuning_values));
        let sound_arg = (!unclaimed && !holding_pulse)
            .then_some(self.pending_sound_frame)
            .flatten();
        let cmd = self.build_ethercat_command(
            eff_ctrl,
            desired_mode,
            eff_flags,
            self.mbox_sequence,
            eff_t as f32,
            eff_v as f32,
            eff_q as f32,
            sound_arg,
            tuning_arg,
        );
        let mut rx_buf = [0u8; ETHERCAT_RX_BYTES];
        let fsa_buf: [u8; FSANEO_RX_BYTES];
        let wire: &[u8] = match protocol {
            EthercatProtocol::AbdFoc(mapping) => mapping.pack_rx_into(&cmd, &mut rx_buf),
            EthercatProtocol::Fsaneo => {
                fsa_buf = pack_fsaneo_rx(
                    eff_ctrl,
                    desired_mode,
                    eff_flags,
                    self.mbox_sequence,
                    eff_t as f32,
                    eff_v as f32,
                    eff_q as f32,
                );
                &fsa_buf
            }
            EthercatProtocol::Tchl(_) => unreachable!(),
        };
        write_outputs(wire)?;
        self.ethercat_last_cmd = cmd;
        if !unclaimed && let Some(next_pp) = next_pp {
            self.pp_setpoint = next_pp;
        }
        if force_tx {
            let was_ctrl = !self.pending_ctrl_pulses.is_empty();
            self.can_pulse_sent(now);
            if is_fsaneo {
                if was_ctrl {
                    self.ethercat_fsaneo_cal_flags = None;
                } else if fsaneo_is_calibration_flag(eff_flags) {
                    self.ethercat_fsaneo_cal_flags = Some(eff_flags);
                } else if matches!(eff_flags, 2 | 130 | 131) {
                    self.ethercat_fsaneo_cal_flags = None;
                }
            }
        }
        if send_tuning {
            self.pending_tuning_mask = 0;
        } else if !unclaimed
            && !holding_pulse
            && eff_flags == 0
            && self.pending_sound_frame.is_some()
        {
            self.sound_frame_dirty = false;
            if (!self.midi.playing || self.midi.paused) && !self.midi.is_live_active() {
                self.pending_sound_frame = None;
            }
        }
        self.last_cmd_signature = cmd_sig;
        self.last_cmd_write_at = Some(now);
        Ok(true)
    }

    pub(super) fn ingest_ethercat_rx(
        &mut self,
        protocol: &EthercatProtocol,
        inputs: &[u8],
        now: Instant,
        now_s: f64,
    ) -> bool {
        let decoded = match protocol {
            EthercatProtocol::AbdFoc(mapping) => {
                self.decode_ethercat_feedback_mapped(inputs, mapping)
            }
            EthercatProtocol::Fsaneo => self.decode_fsaneo_feedback(inputs),
            EthercatProtocol::Tchl(session) => self.decode_tchl_feedback(session, inputs),
        };
        if let Some((statusword, fb_seq, echo_owned)) = decoded {
            let (fb_mode, echo_cw) = match protocol {
                EthercatProtocol::AbdFoc(mapping) => mapping
                    .unpack_tx(inputs)
                    .map(|full| {
                        let echo = mapping
                            .has_tx_echo()
                            .then(|| u16::from_le_bytes([full[124], full[125]]));
                        (Some(full[2] as i8), echo)
                    })
                    .unwrap_or((None, None)),
                EthercatProtocol::Fsaneo => {
                    let mode = inputs.get(10).map(|&b| b as i8);
                    let echo = (self.ethercat_has_tx_echo && inputs.len() >= 35)
                        .then(|| u16::from_le_bytes([inputs[33], inputs[34]]));
                    (mode, echo)
                }
                EthercatProtocol::Tchl(_) => (
                    self.txpdo_values
                        .get("feedback_mode")
                        .copied()
                        .filter(|v| v.is_finite())
                        .map(|v| v.round() as i8),
                    None,
                ),
            };
            self.observe_ethercat_ownership(echo_owned, now);
            self.observe_pp_feedback(statusword, fb_mode, echo_cw, now);
            self.revoke_faulted_enable(statusword);
            self.can_echo_received();
            self.record_hardware_sample();
            self.observe_motion_feedback(now, Some(fb_seq));
            self.queue_scope_sample(now_s);
            true
        } else {
            false
        }
    }

    pub(super) fn tick_ethercat_session(&mut self, live: &mut Option<LiveEthercatSession>) {
        if let Some(session) = live.as_ref()
            && (session.nic != self.ethercat_nic
                || (self.ethercat_slave > 0 && session.slave != self.ethercat_slave)
                || (session.protocol.uses_pdo_profile()
                    && session.pdo_profile != self.ethercat_pdo_profile))
        {
            self.close_ethercat_session(live);
        }
        let backed_off = self
            .last_hw_error_at
            .is_some_and(|t| t.elapsed() < Duration::from_millis(600));
        if backed_off {
            return;
        }
        if live.is_none() {
            match self.open_ethercat_session() {
                Ok(Some(session)) => *live = Some(session),
                Ok(None) => return,
                Err(e) => {
                    if self.last_hw_error_at.is_none() {
                        self.push_log(
                            "warn",
                            "ethercat",
                            format!("启动 EtherCAT 周期 PDO 失败: {e}"),
                        );
                    }
                    self.last_hw_error_at = Some(Instant::now());
                    return;
                }
            }
        }

        let Some(mut session) = live.take() else {
            return;
        };
        if matches!(session.protocol, EthercatProtocol::Tchl(_)) {
            let need_remap = self.tchl_active.as_ref().and_then(|tchl| {
                let want_mit = self.motion_mode() == -6 && tchl.info.mit_supported;
                (want_mit != tchl.mit_mapped
                    && !self.is_drive_enabled()
                    && tchl.homing.is_none()
                    && !tchl.sdo.busy())
                .then_some(want_mit)
            });
            if let Some(want_mit) = need_remap
                && let Err(e) = self.remap_tchl_pdo(&mut session, want_mit)
            {
                *live = Some(session);
                self.lost_ethercat(live, e);
                return;
            }
        }
        let now = Instant::now();
        let now_s = self.started.elapsed().as_secs_f64();

        {
            let protocol = &session.protocol;
            let master = &mut session.master;
            let slave = session.slave;
            if let Err(e) = self.step_ethercat_tx(protocol, now, now_s, |wire| {
                master.write_outputs(slave, wire)
            }) {
                *live = Some(session);
                self.lost_ethercat(live, e);
                return;
            }
        }

        let cycle_us = match &session.protocol {
            EthercatProtocol::Tchl(tchl_sess) => {
                if tchl_sess.dc_enabled && tchl_sess.dc_period_us > 0 {
                    tchl_sess.dc_period_us.clamp(1_000, 3_000)
                } else {
                    (1_000_000.0 / self.configured_sample_hz.clamp(100.0, 1_000.0)).round() as u32
                }
            }
            _ => (1_000_000.0 / self.configured_sample_hz.clamp(50.0, 2_000.0)).round() as u32,
        };
        if let Err(e) = session.master.exchange_cycle(cycle_us) {
            *live = Some(session);
            self.lost_ethercat(live, e);
            return;
        }
        let mut rx_stack = [0u8; 512];
        let rx_heap;
        let inputs: &[u8] = match session.master.inputs_slice(session.slave, &mut rx_stack) {
            Ok(Some(slice)) => slice,
            Ok(None) => match session.master.inputs(session.slave) {
                Ok(data) => {
                    rx_heap = data;
                    &rx_heap
                }
                Err(e) => {
                    *live = Some(session);
                    self.lost_ethercat(live, e);
                    return;
                }
            },
            Err(e) => {
                *live = Some(session);
                self.lost_ethercat(live, e);
                return;
            }
        };
        self.ingest_ethercat_rx(&session.protocol, inputs, Instant::now(), now_s);
        if matches!(session.protocol, EthercatProtocol::Tchl(_)) {
            self.tick_tchl_sdo(&mut session);
        }
        *live = Some(session);
    }

    fn open_tchl_session(
        &mut self,
        mut master: ethercat::Master,
        slave: u16,
        slave_info: &ethercat::Slave,
        sn_param: &Value,
        explicit_label: Option<Option<String>>,
        use_uid_identity: bool,
    ) -> Result<Option<LiveEthercatSession>, String> {
        if !slave_info.coe() {
            return Err("TCHL EtherCAT 从站不支持 CoE 协议".into());
        }
        let info = ethercat_tchl::TchlDeviceInfo::probe(&mut master, slave, slave_info);
        let kp = self
            .rxpdo_values
            .get("pd_kp")
            .and_then(as_f64)
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(50.0);
        let kd = self
            .rxpdo_values
            .get("pd_kd")
            .and_then(as_f64)
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(1.0);
        self.rxpdo_values.insert("pd_kp".into(), json!(kp));
        self.rxpdo_values.insert("pd_kd".into(), json!(kd));

        let mut sdo = ethercat_tchl::sdo::TchlSdoState::default();
        sdo.read_all_preop(&mut master, slave, info.mit_supported, kp, kd);

        let layout =
            ethercat_tchl::TchlPdoLayout::configure_and_readback(&mut master, slave, &info, false)?;
        master.map()?;
        let Some(mapped) = master.slaves.iter().find(|s| s.position == slave) else {
            return Err("TCHL EtherCAT 从站映射后丢失".into());
        };
        let out_bytes = mapped.output_bits.div_ceil(8);
        let in_bytes = mapped.input_bits.div_ceil(8);
        if out_bytes != layout.rx_bytes || in_bytes != layout.tx_bytes {
            return Err(format!(
                "TCHL PDO 长度不匹配 (映射 {out_bytes}/{in_bytes} B, 预期 {}/{} B)",
                layout.rx_bytes, layout.tx_bytes
            ));
        }

        let sdo_count = sdo.entries.len();
        let mut tchl_state = ethercat_tchl::TchlRuntimeState::new(
            info.clone(),
            layout.clone(),
            false,
            false,
            0,
            sdo,
        );
        let tchl_root = self.external_devices_base().join("TCHL");
        let display_model = info.display_model();
        self.ensure_records_for(sn_param, &tchl_root, "TCHL", &display_model)?;
        self.remember_active_uid(
            identify::normalize_tchl_serial(&info.serial_number),
            explicit_label,
            use_uid_identity,
        );
        self.record_parameter_entries("sdo.read", "coe", &tchl_state.sdo.entries);

        let init_cmd = ethercat_tchl::TchlRxCommand {
            controlword: 6,
            mode: info.initial_mode,
            ..Default::default()
        };
        let init_wire = layout.pack_rx(&init_cmd);
        let (dc_enabled, dc_period_us) = ethercat_tchl::start_with_dc_fallback(
            &mut master,
            slave,
            &init_wire,
            self.configured_sample_hz,
        )?;

        self.ethercat_pdo_active = true;
        self.ethercat_has_rx_tuning = false;
        self.ethercat_has_tx_echo = false;
        self.ethercat_session_claimed = true;
        self.ethercat_claim_started = Some(Instant::now());
        self.ethercat_claim_cycles = 0;
        self.ethercat_claim_warned = false;
        self.ethercat_fsaneo_cal_flags = None;
        self.last_hw_error_at = None;
        self.last_cmd_write_at = None;
        self.last_cmd_signature = 0;
        self.txpdo_values.clear();
        self.rxpdo_actual_values.clear();
        self.rxpdo_values.insert("controlword".into(), json!(6));
        self.rxpdo_values
            .insert("mode".into(), json!(info.initial_mode));
        self.rxpdo_values.insert("target".into(), json!(0.0));
        self.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
        self.rxpdo_values.insert("torque_ff".into(), json!(0.0));

        tchl_state.dc_enabled = dc_enabled;
        tchl_state.dc_period_us = dc_period_us;
        tchl_state.last_rx = init_cmd;
        self.gravity.max_effort = tchl_state.motion_catalog.effort_span.clamp(0.5, 500.0);
        self.tchl_active = Some(tchl_state);

        let sync_desc = if dc_enabled {
            format!("DC Sync0 {} ms", dc_period_us / 1_000)
        } else {
            "FreeRun".to_owned()
        };
        let loop_desc = if info.full_closed_loop {
            "全闭环"
        } else {
            "半闭环"
        };
        let torque_desc = if info.torque_sensor_enabled {
            "含力矩传感器"
        } else {
            "无外置力矩传感器"
        };
        self.push_log(
            "info",
            "ethercat",
            format!(
                "TCHL EtherCAT 已就绪 ({display_model} · {}:1 · {loop_desc} · {torque_desc} · {sync_desc} · 从站 #{slave} · Rx {}B / Tx {}B · CoE SDO {sdo_count} 项)",
                info.gear_ratio,
                layout.rx_bytes,
                layout.tx_bytes
            ),
        );
        self.connected = true;
        self.revision += 1;

        Ok(Some(LiveEthercatSession {
            master,
            nic: self.ethercat_nic.clone(),
            slave,
            pdo_profile: self.ethercat_pdo_profile.clone(),
            protocol: EthercatProtocol::Tchl(Box::new(ethercat_tchl::TchlSession {
                layout,
                mit_mapped: false,
                dc_enabled,
                dc_period_us,
            })),
        }))
    }

    fn remap_tchl_pdo(
        &mut self,
        session: &mut LiveEthercatSession,
        want_mit: bool,
    ) -> Result<(), String> {
        let Some(info) = self.tchl_active.as_ref().map(|t| t.info.clone()) else {
            return Ok(());
        };
        session.master.stop()?;
        let layout_res = ethercat_tchl::TchlPdoLayout::configure_and_readback(
            &mut session.master,
            session.slave,
            &info,
            want_mit,
        );
        let (layout, actual_mit) = match layout_res {
            Ok(layout) => (layout, want_mit),
            Err(err) if want_mit => {
                self.push_log(
                    "warn",
                    "ethercat",
                    format!("切换 TCHL MIT PDO 映射失败, 已回退至 CSP 模式: {err}"),
                );
                self.rxpdo_values.insert("mode".into(), json!(8));
                let fallback = ethercat_tchl::TchlPdoLayout::configure_and_readback(
                    &mut session.master,
                    session.slave,
                    &info,
                    false,
                )?;
                (fallback, false)
            }
            Err(err) => return Err(err),
        };
        session.master.map()?;
        let Some(mapped) = session
            .master
            .slaves
            .iter()
            .find(|s| s.position == session.slave)
        else {
            return Err("TCHL 重映射后从站丢失".into());
        };
        let out_bytes = mapped.output_bits.div_ceil(8);
        let in_bytes = mapped.input_bits.div_ceil(8);
        if out_bytes != layout.rx_bytes || in_bytes != layout.tx_bytes {
            return Err(format!(
                "TCHL 重映射 PDO 长度不匹配 (映射 {out_bytes}/{in_bytes} B, 预期 {}/{} B)",
                layout.rx_bytes, layout.tx_bytes
            ));
        }
        let init_mode = if actual_mit {
            -6
        } else {
            self.motion_mode().clamp(-128, 127) as i8
        };
        let init_cmd = ethercat_tchl::TchlRxCommand {
            controlword: 6,
            mode: init_mode,
            ..Default::default()
        };
        if let Some(tchl) = self.tchl_active.as_mut() {
            tchl.layout = layout.clone();
            tchl.mit_mapped = actual_mit;
            tchl.last_rx = init_cmd;
            tchl.rebuild_metadata();
        }
        let init_wire = layout.pack_rx(&init_cmd);
        let (dc_enabled, dc_period_us) = ethercat_tchl::start_with_dc_fallback(
            &mut session.master,
            session.slave,
            &init_wire,
            self.configured_sample_hz,
        )?;
        session.protocol = EthercatProtocol::Tchl(Box::new(ethercat_tchl::TchlSession {
            layout: layout.clone(),
            mit_mapped: actual_mit,
            dc_enabled,
            dc_period_us,
        }));
        if let Some(tchl) = self.tchl_active.as_mut() {
            tchl.dc_enabled = dc_enabled;
            tchl.dc_period_us = dc_period_us;
        }
        self.push_log(
            "info",
            "ethercat",
            format!(
                "已切换 TCHL PDO 映射至{} (Rx {}B / Tx {}B)",
                if actual_mit {
                    "MIT 模式"
                } else {
                    "标准 CiA 402 模式"
                },
                layout.rx_bytes,
                layout.tx_bytes
            ),
        );
        self.revision += 1;
        Ok(())
    }

    pub(super) fn step_tchl_tx(
        &mut self,
        session: &ethercat_tchl::TchlSession,
        now: Instant,
        now_s: f64,
        write_outputs: impl FnOnce(&[u8]) -> Result<(), String>,
    ) -> Result<bool, String> {
        let cur_sw = self.txpdo_values.get("statusword").copied().unwrap_or(0.0) as u16;
        let cur_mode_disp = self
            .txpdo_values
            .get("feedback_mode")
            .copied()
            .unwrap_or(0.0) as i8;
        let actual_pos = self
            .txpdo_values
            .get("output_position_rad")
            .copied()
            .filter(|v| v.is_finite());
        let is_enabled = (cur_sw & 0x0004) != 0 && (cur_sw & 0x0008) == 0;
        let (eff_t, eff_v, eff_q) = self.compute_effective_motion_commands(cur_sw, now_s);
        let kp = self
            .rxpdo_values
            .get("pd_kp")
            .and_then(as_f64)
            .filter(|v| v.is_finite())
            .unwrap_or(50.0);
        let kd = self
            .rxpdo_values
            .get("pd_kd")
            .and_then(as_f64)
            .filter(|v| v.is_finite())
            .unwrap_or(1.0);
        let want_cw = self
            .rxpdo_values
            .get("controlword")
            .and_then(as_f64)
            .map(|v| v.round().clamp(0.0, 65535.0) as u16)
            .unwrap_or(6);
        let mut desired_mode = self
            .rxpdo_values
            .get("mode")
            .and_then(as_f64)
            .map(|v| v.round() as i64)
            .unwrap_or(8)
            .clamp(-128, 127) as i8;
        if session.mit_mapped {
            desired_mode = -6;
        } else if desired_mode == -6 {
            desired_mode = 8;
        }

        let mut homing_finished: Option<Result<&'static str, String>> = None;
        let mut cmd = ethercat_tchl::TchlRxCommand::default();
        let mut rx_phys = (0.0, 0.0, 0.0);
        let mut consumed_pulse = false;
        let mut consumed_pp_hold = false;

        let pulse_ready = self
            .last_pulse_step_at
            .is_none_or(|t| now.saturating_duration_since(t) >= ETHERCAT_PULSE_HOLD);
        if pulse_ready && self.pending_ctrl_pulses.is_empty() {
            self.last_pulse_step_at = None;
        }
        let holding_pulse = self.last_pulse_step_at.is_some() && !pulse_ready;

        {
            let Some(tchl) = self.tchl_active.as_mut() else {
                return Ok(false);
            };
            tchl.observe_enable_transition(is_enabled, now);

            if let Some(homing) = tchl.homing.as_mut() {
                let prev_mode = homing.prev_mode;
                if homing.started.elapsed() > Duration::from_secs(10) {
                    homing_finished = Some(Err("回零模式 35 超时, 已中止".into()));
                    cmd.controlword = 6;
                    cmd.mode = prev_mode;
                } else if (cur_sw & 0x0008) != 0 {
                    homing_finished = Some(Err("驱动器故障, 已中止回零置零".into()));
                    cmd.controlword = 6;
                    cmd.mode = prev_mode;
                } else {
                    match homing.phase {
                        ethercat_tchl::HomingPhase::WaitingMethodWrite => {
                            cmd.controlword = 6;
                            cmd.mode = prev_mode;
                        }
                        ethercat_tchl::HomingPhase::Enabling => {
                            cmd.mode = 6;
                            if (cur_sw & 0x006F) == 0x27 && cur_mode_disp == 6 {
                                homing.phase = ethercat_tchl::HomingPhase::Triggering;
                                cmd.controlword = 0x1F;
                            } else if tchl.brake_cooldown_active(now)
                                || !matches!(cur_sw & 0x006F, 0x21 | 0x23 | 0x27)
                            {
                                cmd.controlword = 6;
                            } else if (cur_sw & 0x006F) == 0x21 {
                                cmd.controlword = 7;
                            } else {
                                cmd.controlword = 15;
                            }
                        }
                        ethercat_tchl::HomingPhase::Triggering => {
                            cmd.mode = 6;
                            if (cur_sw & 0x2000) != 0 {
                                homing_finished =
                                    Some(Err("回零模式 35 报错, 请检查驱动器状态".into()));
                                cmd.controlword = 6;
                                cmd.mode = prev_mode;
                            } else if (cur_sw & 0x1000) != 0 {
                                homing.phase = ethercat_tchl::HomingPhase::Finishing {
                                    started_finish: now,
                                };
                                cmd.controlword = 6;
                                cmd.mode = prev_mode;
                            } else {
                                cmd.controlword = 0x1F;
                            }
                        }
                        ethercat_tchl::HomingPhase::Finishing { started_finish } => {
                            cmd.controlword = 6;
                            cmd.mode = prev_mode;
                            if !is_enabled || started_finish.elapsed() >= Duration::from_millis(300)
                            {
                                homing_finished = Some(Ok("当前位置已通过回零模式 35 置零"));
                            }
                        }
                    }
                }
            } else {
                let eff_cw = if holding_pulse {
                    tchl.last_rx.controlword
                } else if let Some(&pulse_cw) = self.pending_ctrl_pulses.front() {
                    consumed_pulse = true;
                    pulse_cw
                } else if want_cw == 15 {
                    if (cur_sw & 0x0008) != 0
                        || tchl.brake_cooldown_active(now)
                        || !matches!(cur_sw & 0x006F, 0x21 | 0x23 | 0x27)
                    {
                        6
                    } else if (cur_sw & 0x006F) == 0x21 {
                        7
                    } else {
                        15
                    }
                } else {
                    want_cw
                };

                let cpr_out = tchl.info.counts_per_output_rad();
                let to_counts = |val: f64| -> i32 {
                    if !val.is_finite() {
                        0
                    } else {
                        (val * cpr_out)
                            .round()
                            .clamp(f64::from(i32::MIN), f64::from(i32::MAX))
                            as i32
                    }
                };
                cmd.mode = desired_mode;
                match desired_mode {
                    1 | 8 => {
                        let pos_rad = if is_enabled {
                            eff_t
                        } else {
                            actual_pos.unwrap_or(eff_t)
                        };
                        cmd.target_pos_counts = to_counts(pos_rad);
                        if desired_mode == 8 {
                            cmd.vel_offset_counts = to_counts(eff_v);
                            cmd.torque_offset_permille = tchl.info.torque_nm_to_permille(eff_q);
                            rx_phys = (pos_rad, eff_v, eff_q);
                        } else {
                            rx_phys = (pos_rad, 0.0, 0.0);
                        }
                    }
                    3 | 9 => {
                        let vel = if is_enabled { eff_t } else { 0.0 };
                        cmd.target_vel_counts = to_counts(vel);
                        if desired_mode == 9 {
                            cmd.torque_offset_permille = tchl.info.torque_nm_to_permille(eff_q);
                            rx_phys = (0.0, vel, eff_q);
                        } else {
                            rx_phys = (0.0, vel, 0.0);
                        }
                    }
                    4 | 10 => {
                        let trq = if is_enabled { eff_t } else { 0.0 };
                        cmd.target_torque_permille = tchl.info.torque_nm_to_permille(trq);
                        if desired_mode == 10 {
                            cmd.torque_offset_permille = tchl.info.torque_nm_to_permille(eff_q);
                        }
                        rx_phys = (0.0, 0.0, trq);
                    }
                    -1 => {
                        let trq = if is_enabled { eff_t } else { 0.0 };
                        cmd.sensor_torque_nm = trq as f32;
                        rx_phys = (0.0, 0.0, trq);
                    }
                    -6 => {
                        let pos_rad = if is_enabled {
                            eff_t
                        } else {
                            actual_pos.unwrap_or(eff_t)
                        };
                        let vel = if is_enabled { eff_v } else { 0.0 };
                        let trq = if is_enabled { eff_q } else { 0.0 };
                        cmd.mit_pos_rad = pos_rad as f32;
                        cmd.mit_vel_rad_s = vel as f32;
                        cmd.mit_torque_nm = trq as f32;
                        cmd.mit_kp = kp as f32;
                        cmd.mit_kd = kd as f32;
                        rx_phys = (pos_rad, vel, trq);
                    }
                    _ => {}
                }
                let tchl_enabled_pp =
                    desired_mode == 1 && eff_cw == 15 && (cur_sw & 0x006F) == 0x27;
                let ext_raise = tchl_enabled_pp
                    && self.pp_setpoint.force_trigger
                    && self.pp_setpoint.phase != motion::PpPhase::Lowering;
                cmd.controlword = tchl.step_pp_controlword(
                    eff_cw,
                    cur_sw,
                    desired_mode,
                    cmd.target_pos_counts,
                    ext_raise,
                );
                consumed_pp_hold = tchl_enabled_pp
                    && (self.pp_setpoint.force_trigger
                        || self.pp_setpoint.phase == motion::PpPhase::Lowering);
            }
            tchl.last_rx = cmd;
            tchl.last_rx_phys = rx_phys;
        }

        let wire = session.layout.pack_rx(&cmd);
        write_outputs(&wire)?;

        if consumed_pp_hold {
            let _ = self.pp_setpoint.take_tchl_raise();
        }
        if consumed_pulse {
            self.can_pulse_sent(now);
        }
        update_value(
            &mut self.rxpdo_actual_values,
            "rx_output_position_rad",
            rx_phys.0,
        );
        update_value(
            &mut self.rxpdo_actual_values,
            "rx_output_velocity_rad_s",
            rx_phys.1,
        );
        update_value(&mut self.rxpdo_actual_values, "rx_torque_nm", rx_phys.2);
        update_value(
            &mut self.rxpdo_actual_values,
            "rx_mode",
            f64::from(cmd.mode),
        );
        update_value(
            &mut self.rxpdo_actual_values,
            "rx_controlword",
            f64::from(cmd.controlword),
        );
        if session.mit_mapped {
            update_value(&mut self.rxpdo_actual_values, "rx_pd_kp", kp);
            update_value(&mut self.rxpdo_actual_values, "rx_pd_kd", kd);
        } else {
            self.rxpdo_actual_values.remove("rx_pd_kp");
            self.rxpdo_actual_values.remove("rx_pd_kd");
        }

        if let Some(outcome) = homing_finished {
            if let Some(tchl) = self.tchl_active.as_mut() {
                tchl.homing = None;
            }
            match outcome {
                Ok(msg) => {
                    self.workflow_states
                        .insert("position_zero".into(), WorkflowPhase::Committed);
                    if self
                        .active_motion_catalog()
                        .position_target(self.motion_mode())
                    {
                        self.rxpdo_values.insert("target".into(), json!(0.0));
                    }
                    self.push_log("info", "calibration", msg);
                }
                Err(err) => {
                    self.workflow_states
                        .insert("position_zero".into(), WorkflowPhase::Idle);
                    self.push_log("warn", "calibration", err);
                }
            }
            self.revision += 1;
        }
        Ok(true)
    }

    pub(super) fn decode_tchl_feedback(
        &mut self,
        session: &ethercat_tchl::TchlSession,
        inputs: &[u8],
    ) -> Option<(u16, u32, Option<bool>)> {
        let (decoded, homing_active) = {
            let tchl = self.tchl_active.as_ref()?;
            (
                session.layout.decode_tx(inputs, &tchl.info)?,
                tchl.homing.is_some(),
            )
        };
        let mut valid: u8 = 0;
        if let Some(v) = decoded.output_position_rad {
            update_value(&mut self.txpdo_values, "output_position_rad", v);
            valid |= 2;
        }
        if let Some(v) = decoded.output_velocity_rad_s {
            update_value(&mut self.txpdo_values, "output_velocity_rad_s", v);
        }
        if let Some(v) = decoded.motor_position_rad {
            update_value(&mut self.txpdo_values, "motor_position_rad", v);
        }
        if let Some(v) = decoded.motor_velocity_rpm {
            update_value(&mut self.txpdo_values, "motor_velocity_rpm", v);
        }
        if let Some(v) = decoded.em_torque_nm {
            update_value(&mut self.txpdo_values, "em_torque_nm", v);
            valid |= 128;
        }
        if let Some(v) = decoded.load_torque_nm {
            update_value(&mut self.txpdo_values, "load_torque_nm", v);
            valid |= 4;
        } else {
            self.txpdo_values.remove("load_torque_nm");
        }
        if let Some(v) = decoded.iq_a {
            update_value(&mut self.txpdo_values, "iq_a", v);
        }
        if let Some(v) = decoded.bus_voltage_v {
            update_value(&mut self.txpdo_values, "bus_voltage_v", v);
        }
        if let Some(v) = decoded.inverter_temp_c {
            update_value(&mut self.txpdo_values, "inverter_temp_c", v);
            valid |= 32;
        }
        if let Some(v) = decoded.motor_temp_c {
            update_value(&mut self.txpdo_values, "motor_temp_c", v);
            valid |= 64;
        }
        if homing_active {
            valid |= 16;
        }
        update_value(&mut self.txpdo_values, "valid_flags", f64::from(valid));
        update_value(
            &mut self.txpdo_values,
            "feedback_mode",
            f64::from(decoded.mode_display),
        );
        update_value(
            &mut self.txpdo_values,
            "statusword",
            f64::from(decoded.statusword),
        );
        update_value(
            &mut self.txpdo_values,
            "error_code",
            f64::from(decoded.error_code),
        );

        let (faults, warnings) =
            ethercat_tchl::diagnostics::decode_error_code(decoded.error_code, decoded.statusword);
        self.diagnostics.accept_aux_faults(faults, warnings);
        self.update_fault_words_txpdo(&faults);

        self.mbox_sequence = self.mbox_sequence.wrapping_add(1).max(1);
        Some((decoded.statusword, self.mbox_sequence, Some(true)))
    }

    fn tick_tchl_sdo(&mut self, session: &mut LiveEthercatSession) {
        let kp = self
            .rxpdo_values
            .get("pd_kp")
            .and_then(as_f64)
            .unwrap_or(50.0);
        let kd = self
            .rxpdo_values
            .get("pd_kd")
            .and_then(as_f64)
            .unwrap_or(1.0);
        let event = {
            let Some(tchl) = self.tchl_active.as_mut() else {
                return;
            };
            if let Some(wf) = tchl.sdo_workflow.as_mut() {
                if wf.started.elapsed() > Duration::from_secs(6) {
                    let wf_id = wf.wf_id.clone();
                    tchl.sdo_workflow = None;
                    self.workflow_states.insert(wf_id, WorkflowPhase::Idle);
                    self.push_log("warn", "calibration", "TCHL 校准操作超时, 已自动中止");
                    self.revision += 1;
                    return;
                }
                if wf.written
                    && wf.command == ethercat_tchl::sdo::PR8_01_TORQUE_SENSOR_ZERO
                    && wf.last_poll.elapsed() >= Duration::from_millis(100)
                {
                    wf.last_poll = Instant::now();
                    tchl.sdo
                        .enqueue_poll_zero_u16(ethercat_tchl::sdo::PR8_01_FAULT_ZERO_INDEX, 0);
                }
            }
            if !tchl.sdo.busy() {
                return;
            }
            let mit_supported = tchl.info.mit_supported;
            let started = Instant::now();
            let ev = tchl
                .sdo
                .step_live(&mut session.master, session.slave, mit_supported, kp, kd);
            if started.elapsed() >= Duration::from_millis(4) {
                let _ = session.master.exchange_cycle(2_000);
            }
            ev
        };
        if let Some(ev) = event {
            self.handle_tchl_sdo_event(ev);
        }
    }

    fn handle_tchl_sdo_event(&mut self, event: ethercat_tchl::sdo::SdoEvent) {
        use ethercat_tchl::sdo::SdoEvent;
        match event {
            SdoEvent::Refreshed | SdoEvent::RestoredDefaults => {
                if let Some(tchl) = self.tchl_active.as_mut() {
                    let mut changed = false;
                    for id in [
                        "tchl.3D00",
                        "tchl.3D06",
                        "tchl.3C00",
                        "tchl.3C01",
                        "tchl.3136",
                        "tchl.3137",
                    ] {
                        if let Some(val) = tchl.sdo.value_of(id) {
                            changed |= tchl.info.apply_sdo_change(id, val);
                        }
                    }
                    if changed {
                        tchl.rebuild_metadata();
                    }
                }
                self.revision += 1;
            }
            SdoEvent::Written { id, value } => {
                if let Some(tchl) = self.tchl_active.as_mut()
                    && tchl.info.apply_sdo_change(&id, value)
                {
                    tchl.rebuild_metadata();
                }
                self.revision += 1;
            }
            SdoEvent::SavedEeprom => {
                self.push_log("info", "sdo", "已保存 TCHL 参数至 EEPROM (Pr1.61=88)");
                self.revision += 1;
            }
            SdoEvent::RawWritten { index, value } => {
                if index == ethercat_tchl::HOMING_METHOD_INDEX {
                    if let Some(tchl) = self.tchl_active.as_mut()
                        && let Some(homing) = tchl.homing.as_mut()
                        && homing.phase == ethercat_tchl::HomingPhase::WaitingMethodWrite
                    {
                        homing.phase = ethercat_tchl::HomingPhase::Enabling;
                    }
                } else if index == 0x3C01 {
                    if let Some(tchl) = self.tchl_active.as_mut() {
                        tchl.info.mit_torque_closed_loop = value != 0;
                        tchl.rebuild_metadata();
                    }
                    self.revision += 1;
                } else if index == ethercat_tchl::sdo::PR8_01_FAULT_ZERO_INDEX {
                    let mut completed: Option<(String, &'static str)> = None;
                    if let Some(tchl) = self.tchl_active.as_mut()
                        && let Some(wf) = tchl.sdo_workflow.as_mut()
                    {
                        if wf.command == ethercat_tchl::sdo::PR8_01_TORQUE_SENSOR_ZERO {
                            wf.written = true;
                            wf.last_poll = Instant::now();
                            tchl.sdo.enqueue_poll_zero_u16(
                                ethercat_tchl::sdo::PR8_01_FAULT_ZERO_INDEX,
                                0,
                            );
                        } else {
                            let msg =
                                if wf.command == ethercat_tchl::sdo::PR8_01_SECOND_ENCODER_ZERO {
                                    "输出编码器零位已清零 (Pr8.01=5), 请断电重启驱动器生效"
                                } else {
                                    "已执行编码器错误复位 (Pr8.01=2)"
                                };
                            completed = Some((wf.wf_id.clone(), msg));
                            tchl.sdo_workflow = None;
                        }
                    }
                    if let Some((wf_id, msg)) = completed {
                        self.workflow_states.insert(wf_id, WorkflowPhase::Committed);
                        self.push_log("info", "calibration", msg);
                        self.revision += 1;
                    }
                }
            }
            SdoEvent::RawZeroPolled { index, cleared } => {
                if index == ethercat_tchl::sdo::PR8_01_FAULT_ZERO_INDEX && cleared {
                    let wf_id = self
                        .tchl_active
                        .as_mut()
                        .and_then(|tchl| tchl.sdo_workflow.take())
                        .map(|wf| wf.wf_id);
                    if let Some(id) = wf_id {
                        self.workflow_states.insert(id, WorkflowPhase::Committed);
                        self.push_log("info", "calibration", "内置力矩传感器置零完成 (Pr8.01=10)");
                        self.revision += 1;
                    }
                }
            }
        }
    }

    fn lost_ethercat(&mut self, live: &mut Option<LiveEthercatSession>, error: String) {
        if let Some(mut session) = live.take() {
            let _ = session.master.stop();
        }
        self.end_link();
        self.last_hw_error_at = Some(Instant::now());
        self.push_log("error", "ethercat", format!("连接已断开: {error}"));
        self.finish_records();
        self.revision += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ethercat_test_state() -> RtlinkDaemonState {
        let mut s = RtlinkDaemonState::initialize(None, None);
        s.transport = "ethercat".into();
        s.ethercat_nic = "eth0".into();
        s.ethercat_slave = 1;
        s.connected = true;
        s.profile.connection.mailbox = Some(MailboxProtocolSpec::default());
        s
    }

    #[test]
    fn ethercat_command_encodes_sound_frame_at_values_10_to_14_only_when_flags_zero() {
        let s = ethercat_test_state();
        let snd = [7.0_f32, 14_000_018.0, 440.0, 0.6, 80_000.0];
        let cmd = s.build_ethercat_command(15, 9, 0, 42, 1.5, 0.2, 0.3, Some(snd), None);
        assert_eq!(u16::from_le_bytes([cmd[0], cmd[1]]), 15);
        assert_eq!(cmd[2] as i8, 9);
        assert_eq!(cmd[3], 0);
        assert_eq!(u32::from_le_bytes(cmd[4..8].try_into().unwrap()), 42);
        assert_eq!(f32::from_le_bytes(cmd[12..16].try_into().unwrap()), 1.5);
        assert_eq!(f32::from_le_bytes(cmd[16..20].try_into().unwrap()), 0.3);
        assert_eq!(f32::from_le_bytes(cmd[20..24].try_into().unwrap()), 0.0);
        for (i, expected) in snd.iter().enumerate() {
            let off = 48 + i * 4;
            assert_eq!(
                f32::from_le_bytes(cmd[off..off + 4].try_into().unwrap()),
                *expected
            );
        }

        let flagged = s.build_ethercat_command(6, 9, 1, 43, 0.0, 0.0, 0.0, Some(snd), None);
        assert_eq!(&flagged[48..68], &[0u8; 20]);
    }

    #[test]
    fn ethercat_feedback_decodes_host_feedback_echo_and_diagnostics() {
        let mut s = ethercat_test_state();
        s.profile.pdo.txpdo = serde_json::from_value(json!([
            {"id":"statusword","name":"statusword","type":"u16","binding":{"mailboxOffset":124}},
            {"id":"iq_a","name":"iq_a","type":"f32","binding":{"mailboxOffset":156}},
            {"id":"bus_voltage_v","name":"bus_voltage_v","type":"f32","binding":{"mailboxOffset":168}}
        ]))
        .unwrap();
        s.profile.pdo.rxpdo = serde_json::from_value(json!([
            {"id":"rx_controlword","name":"rx_controlword","type":"u16","binding":{"mailboxOffset":248}}
        ]))
        .unwrap();

        let mut inputs = [0u8; ETHERCAT_TX_BYTES];
        inputs[0..2].copy_from_slice(&0x0027u16.to_le_bytes());
        inputs[3] = 0x0f;
        inputs[32..36].copy_from_slice(&1.25_f32.to_le_bytes());
        inputs[44..48].copy_from_slice(&48.5_f32.to_le_bytes());
        inputs[124..126].copy_from_slice(&15u16.to_le_bytes());
        inputs[127] = 3;
        inputs[132..136].copy_from_slice(&DIAG_MAGIC.to_le_bytes());
        inputs[140..144].copy_from_slice(&0x0004u32.to_le_bytes());

        assert!(s.decode_ethercat_feedback(&inputs));
        assert_eq!(s.txpdo_values["statusword"], 0x27 as f64);
        assert_eq!(s.txpdo_values["iq_a"], 1.25);
        assert_eq!(s.txpdo_values["bus_voltage_v"], 48.5);
        assert_eq!(s.rxpdo_actual_values["rx_controlword"], 15.0);
        assert_eq!(s.diagnostics.active_masks().0, [0x0004, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn dynamic_pdo_mapping_supports_compact_standard_reordered_and_legacy_fallback() {
        let compact = EthercatPdoMapping::compact();
        assert_eq!((compact.rx_bytes, compact.tx_bytes), (32, 60));

        let standard = EthercatPdoMapping::standard();
        assert_eq!((standard.rx_bytes, standard.tx_bytes), (68, 320));

        let legacy = EthercatPdoMapping::resolve(
            Some(&[RX_PDO_CONTROL]),
            Some(&[TX_PDO_FEEDBACK]),
            ETHERCAT_RX_BYTES,
            ETHERCAT_TX_BYTES,
        )
        .unwrap();
        assert_eq!(legacy, EthercatPdoMapping::full());

        assert!(EthercatPdoMapping::from_assigned(&[RX_PDO_TUNING], &[TX_PDO_FEEDBACK]).is_none());
        assert!(EthercatPdoMapping::from_assigned(&[RX_PDO_CONTROL], &[TX_PDO_ECHO]).is_none());
        assert!(
            EthercatPdoMapping::from_assigned(
                &[RX_PDO_CONTROL, RX_PDO_CONTROL],
                &[TX_PDO_FEEDBACK]
            )
            .is_none()
        );

        let mut s = ethercat_test_state();
        s.profile.pdo.txpdo = serde_json::from_value(json!([
            {"id":"statusword","name":"statusword","type":"u16","binding":{"mailboxOffset":124}},
            {"id":"iq_a","name":"iq_a","type":"f32","binding":{"mailboxOffset":156}},
            {"id":"bus_voltage_v","name":"bus_voltage_v","type":"f32","binding":{"mailboxOffset":168}}
        ]))
        .unwrap();
        let cmd = s.build_ethercat_command(15, 9, 0, 77, 2.5, 0.0, 0.0, None, None);
        let wire_rx = compact.pack_rx(&cmd);
        assert_eq!(wire_rx.len(), 32);
        assert_eq!(u32::from_le_bytes(wire_rx[4..8].try_into().unwrap()), 77);

        let mut wire_tx = [0u8; 60];
        wire_tx[0..2].copy_from_slice(&0x0027u16.to_le_bytes());
        wire_tx[8..12].copy_from_slice(&99u32.to_le_bytes());
        wire_tx[32..36].copy_from_slice(&3.5_f32.to_le_bytes());
        wire_tx[44..48].copy_from_slice(&50.0_f32.to_le_bytes());
        assert_eq!(
            s.decode_ethercat_feedback_mapped(&wire_tx, &compact),
            Some((0x0027, 99, None))
        );
        assert_eq!(s.txpdo_values["iq_a"], 3.5);
        assert_eq!(s.txpdo_values["bus_voltage_v"], 50.0);

        let reordered = EthercatPdoMapping::from_assigned(
            &[RX_PDO_CONTROL],
            &[TX_PDO_DIAGNOSTICS, TX_PDO_FEEDBACK],
        )
        .unwrap();
        assert_eq!(reordered.tx_bytes, 248);
        let mut reordered_wire = vec![0u8; 248];
        reordered_wire[0..4].copy_from_slice(&DIAG_MAGIC.to_le_bytes());
        reordered_wire[8..12].copy_from_slice(&0x0010u32.to_le_bytes());
        reordered_wire[188..190].copy_from_slice(&0x0021u16.to_le_bytes());
        reordered_wire[196..200].copy_from_slice(&123u32.to_le_bytes());
        reordered_wire[220..224].copy_from_slice(&(-1.75_f32).to_le_bytes());
        assert_eq!(
            s.decode_ethercat_feedback_mapped(&reordered_wire, &reordered),
            Some((0x0021, 123, None))
        );
        assert_eq!(s.txpdo_values["iq_a"], -1.75);
        assert_eq!(s.diagnostics.active_masks().0, [0x0010, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn ethercat_command_packs_tuning_mask_and_gains_with_controlword_bit() {
        let s = ethercat_test_state();
        let snd = [7.0_f32, 14_000_018.0, 440.0, 0.6, 80_000.0];
        let vals = [12.0_f32, 0.5, 8.0, 16.0, 25.0, 2.0, 0.02, 35.0, 18.5];
        let mask = 0x55u32;
        let cmd =
            s.build_ethercat_command(15, 9, 0, 88, 1.0, 0.0, 0.0, Some(snd), Some((mask, vals)));
        assert_eq!(
            u16::from_le_bytes([cmd[0], cmd[1]]),
            15 | motion::tuning::CONTROLWORD_TUNING_WRITE
        );
        for (i, expected) in vals[..8].iter().enumerate() {
            let off = 24 + i * 4;
            assert_eq!(
                f32::from_le_bytes(cmd[off..off + 4].try_into().unwrap()),
                *expected
            );
        }
        assert_eq!(u32::from_le_bytes(cmd[56..60].try_into().unwrap()), mask);
        assert_eq!(&cmd[60..68], &[0u8; 8]);

        let mask_lim = mask | motion::tuning::TUNING_TORQUE_LIMIT;
        let cmd_lim = s.build_ethercat_command(
            15,
            9,
            0,
            89,
            1.0,
            0.0,
            0.0,
            Some(snd),
            Some((mask_lim, vals)),
        );
        assert_eq!(
            u32::from_le_bytes(cmd_lim[56..60].try_into().unwrap()),
            mask_lim
        );
        assert_eq!(
            f32::from_le_bytes(cmd_lim[60..64].try_into().unwrap()),
            18.5
        );
        assert_eq!(&cmd_lim[64..68], &[0u8; 4]);
    }

    #[test]
    fn fsaneo_rx_pdo_packs_28_bytes_with_valid_shared_memory_crc32() {
        let wire = pack_fsaneo_rx(15, 9, 16, 42, 3.5, 0.0, 1.25);
        assert_eq!(wire.len(), FSANEO_RX_BYTES);
        assert_eq!(u16::from_le_bytes([wire[0], wire[1]]), 15);
        assert_eq!(u32::from_le_bytes(wire[6..10].try_into().unwrap()), 42);
        assert_eq!(wire[10] as i8, 9);
        assert_eq!(wire[27], 2);
        assert_eq!(
            ethercat::float16::decode(u16::from_le_bytes([wire[15], wire[16]])),
            3.5
        );
        assert_eq!(
            ethercat::float16::decode(u16::from_le_bytes([wire[17], wire[18]])),
            1.25
        );
        assert_eq!(
            ethercat::float16::decode(u16::from_le_bytes([wire[25], wire[26]])),
            1.25
        );

        let mut payload = [0u8; 24];
        payload[0..4].copy_from_slice(&42u32.to_le_bytes());
        payload[4..6].copy_from_slice(&15u16.to_le_bytes());
        payload[6] = 9;
        payload[7..23].copy_from_slice(&wire[11..27]);
        payload[23] = wire[27];
        assert_eq!(
            u32::from_le_bytes(wire[2..6].try_into().unwrap()),
            crc32fast::hash(&payload)
        );
    }

    #[test]
    fn fsaneo_tx_pdo_decodes_telemetry_echo_and_capabilities() {
        let mut s = ethercat_test_state();
        s.profile.pdo.txpdo = serde_json::from_value(json!([
            {"id":"statusword","name":"statusword","type":"u16","binding":{"mailboxOffset":124}},
            {"id":"feedback_mode","name":"feedback_mode","type":"i8","binding":{"mailboxOffset":126}},
            {"id":"fault_bits","name":"fault_bits","type":"u32","binding":{"mailboxOffset":128}},
            {"id":"motor_position_rad","name":"motor_position_rad","type":"f32","binding":{"mailboxOffset":140}},
            {"id":"output_position_rad","name":"output_position_rad","type":"f32","binding":{"mailboxOffset":148}},
            {"id":"output_velocity_rad_s","name":"output_velocity_rad_s","type":"f32","binding":{"mailboxOffset":152}},
            {"id":"iq_a","name":"iq_a","type":"f32","binding":{"mailboxOffset":156}},
            {"id":"em_torque_nm","name":"em_torque_nm","type":"f32","binding":{"mailboxOffset":160}},
            {"id":"load_torque_nm","name":"load_torque_nm","type":"f32","binding":{"mailboxOffset":164}},
            {"id":"bus_voltage_v","name":"bus_voltage_v","type":"f32","binding":{"mailboxOffset":168}},
            {"id":"inverter_temp_c","name":"inverter_temp_c","type":"f32","binding":{"mailboxOffset":172}},
            {"id":"motor_temp_c","name":"motor_temp_c","type":"f32","binding":{"mailboxOffset":176}}
        ]))
        .unwrap();
        s.profile.pdo.rxpdo = serde_json::from_value(json!([
            {"id":"rx_controlword","name":"rx_controlword","type":"u16","binding":{"mailboxOffset":248}},
            {"id":"rx_mode","name":"rx_mode","type":"i8","binding":{"mailboxOffset":250}}
        ]))
        .unwrap();

        let mut tx = [0u8; FSANEO_TX_BYTES];
        tx[0..2].copy_from_slice(&0x0027u16.to_le_bytes());
        tx[10] = 9;
        tx[11..15].copy_from_slice(&1.234_f32.to_le_bytes());
        tx[15..17].copy_from_slice(&ethercat::float16::encode(2.5).to_le_bytes());
        tx[17..19].copy_from_slice(&ethercat::float16::encode(-1.5).to_le_bytes());
        tx[19..21].copy_from_slice(&ethercat::float16::encode(4.0).to_le_bytes());
        tx[21..23].copy_from_slice(&ethercat::float16::encode(4.5).to_le_bytes());
        tx[23..25].copy_from_slice(&ethercat::float16::encode(36.0).to_le_bytes());
        tx[25..27].copy_from_slice(&ethercat::float16::encode(41.0).to_le_bytes());
        tx[27..29].copy_from_slice(&ethercat::float16::encode(48.0).to_le_bytes());
        tx[29..33].copy_from_slice(&0x0002u32.to_le_bytes());
        let echo_word = 15u32 | (9u32 << 16) | (3u32 << 24);
        tx[33..37].copy_from_slice(&echo_word.to_le_bytes());
        let valid_prog = 0xE7u32 | (250u32 << 8);
        tx[37..41].copy_from_slice(&valid_prog.to_le_bytes());
        tx[41..45].copy_from_slice(&0x4300_0001u32.to_le_bytes());
        tx[45..49].copy_from_slice(&FSANEO_PROTOCOL_MAGIC.to_le_bytes());
        tx[49..53].copy_from_slice(&99u32.to_le_bytes());
        tx[53..57].copy_from_slice(&123_456u32.to_le_bytes());

        assert_eq!(
            s.decode_fsaneo_feedback(&tx),
            Some((0x0027, 99, Some(true)))
        );
        assert_eq!(s.txpdo_values["statusword"], 0x27 as f64);
        assert_eq!(s.txpdo_values["feedback_mode"], 9.0);
        assert_eq!(s.txpdo_values["fault_bits"], 2.0);
        assert!((s.txpdo_values["output_position_rad"] - 1.234).abs() < 1e-4);
        assert_eq!(s.txpdo_values["output_velocity_rad_s"], 2.5);
        assert_eq!(s.txpdo_values["iq_a"], -1.5);
        assert_eq!(s.txpdo_values["load_torque_nm"], 4.0);
        assert_eq!(s.txpdo_values["em_torque_nm"], 4.5);
        assert_eq!(s.txpdo_values["inverter_temp_c"], 36.0);
        assert_eq!(s.txpdo_values["motor_temp_c"], 41.0);
        assert_eq!(s.txpdo_values["bus_voltage_v"], 48.0);
        assert!(!s.txpdo_values.contains_key("motor_position_rad"));
        assert_eq!(s.rxpdo_actual_values["rx_controlword"], 15.0);
        assert_eq!(s.rxpdo_actual_values["rx_mode"], 9.0);
        assert_eq!(s.host_capabilities, Some(0x4300_0001));
        assert_eq!(s.host_features, Some(0));
    }

    #[allow(clippy::too_many_arguments)]
    fn make_fsaneo_tx(
        statusword: u16,
        mode: i8,
        faults: u32,
        echo_cw: u16,
        echo_mode: i8,
        echo_flags: u8,
        valid: u8,
        progress_tenths: u16,
        seq: u32,
        ext_word: u32,
    ) -> [u8; FSANEO_TX_BYTES] {
        let mut tx = [0u8; FSANEO_TX_BYTES];
        tx[0..2].copy_from_slice(&statusword.to_le_bytes());
        tx[10] = mode as u8;
        tx[27..29].copy_from_slice(&ethercat::float16::encode(48.0).to_le_bytes());
        tx[29..33].copy_from_slice(&faults.to_le_bytes());
        let echo_word =
            u32::from(echo_cw) | (u32::from(echo_mode as u8) << 16) | (u32::from(echo_flags) << 24);
        tx[33..37].copy_from_slice(&echo_word.to_le_bytes());
        let valid_prog = u32::from(valid) | (u32::from(progress_tenths) << 8);
        tx[37..41].copy_from_slice(&valid_prog.to_le_bytes());
        tx[41..45].copy_from_slice(&0x4700_0003u32.to_le_bytes());
        tx[45..49].copy_from_slice(&FSANEO_PROTOCOL_MAGIC.to_le_bytes());
        tx[49..53].copy_from_slice(&seq.to_le_bytes());
        tx[53..57].copy_from_slice(&(seq * 1000).to_le_bytes());
        tx[57..61].copy_from_slice(&ext_word.to_le_bytes());
        tx
    }

    fn fsaneo_workflow_state() -> RtlinkDaemonState {
        let path = crate::project_profiles::yita_dir().join("YITA_100P.rtlink.json");
        let mut s = RtlinkDaemonState::initialize(Some(&path), None);
        s.transport = "ethercat".into();
        s.ethercat_nic = "eth0".into();
        s.ethercat_slave = 1;
        s.connected = true;
        s.ethercat_pdo_active = true;
        s.ethercat_has_tx_echo = true;
        s.ethercat_session_claimed = false;
        s.ethercat_claim_started = Some(Instant::now());
        s
    }

    #[test]
    fn fsaneo_claims_ownership_and_runs_electrical_zero_end_to_end_legacy_and_extended() {
        for use_extended in [false, true] {
            let mut s = fsaneo_workflow_state();
            let proto = EthercatProtocol::Fsaneo;
            let t0 = Instant::now();
            s.ethercat_claim_started = Some(t0);

            let mut sent: Vec<(u16, u8)> = Vec::new();
            let step = |s: &mut RtlinkDaemonState,
                        sent: &mut Vec<(u16, u8)>,
                        ms: u64,
                        tx: &[u8; FSANEO_TX_BYTES]| {
                let now = t0 + Duration::from_millis(ms);
                let now_s = ms as f64 * 1e-3;
                let mut wire_opt: Option<Vec<u8>> = None;
                let wrote = s
                    .step_ethercat_tx(&proto, now, now_s, |w| {
                        wire_opt = Some(w.to_vec());
                        Ok(())
                    })
                    .unwrap();
                if wrote && let Some(w) = wire_opt {
                    let cw = u16::from_le_bytes([w[0], w[1]]);
                    sent.push((cw, w[27]));
                }
                assert!(s.ingest_ethercat_rx(&proto, tx, now, now_s));
                s.poll_workflows();
            };

            let unclaimed_tx = make_fsaneo_tx(0x0008, 10, 0, 0, 10, 0, 0x63, 0, 1, 0);
            step(&mut s, &mut sent, 0, &unclaimed_tx);
            step(&mut s, &mut sent, 1, &unclaimed_tx);
            step(&mut s, &mut sent, 10, &unclaimed_tx);
            assert!(!s.ethercat_session_claimed);
            assert!(sent.iter().all(|&(cw, sp)| cw == 0 && sp == 0));

            let claimed_tx = make_fsaneo_tx(0x0008, 9, 0, 0, 9, 3, 0x63, 0, 2, 0);
            step(&mut s, &mut sent, 12, &claimed_tx);
            assert!(s.ethercat_session_claimed);
            sent.clear();

            step(&mut s, &mut sent, 13, &claimed_tx);
            assert_eq!(sent.last().copied(), Some((6, 0)));

            s.start_workflow("electrical_zero", None).unwrap();
            sent.clear();

            let idle_tx = make_fsaneo_tx(0x0008, 9, 0, 6, 9, 3, 0x63, 0, 3, 0);
            step(&mut s, &mut sent, 20, &idle_tx);
            assert_eq!(sent.last().copied(), Some((6, 0)));

            step(&mut s, &mut sent, 21, &idle_tx);
            assert_eq!(sent.len(), 1);

            step(&mut s, &mut sent, 40, &idle_tx);
            assert_eq!(sent.last().copied(), Some((6, 14)));
            step(&mut s, &mut sent, 41, &idle_tx);
            step(&mut s, &mut sent, 55, &idle_tx);
            assert_eq!(sent.len(), 2);

            step(&mut s, &mut sent, 60, &idle_tx);
            assert_eq!(sent.last().copied(), Some((6, 0)));

            step(&mut s, &mut sent, 80, &idle_tx);
            assert_eq!(sent.last().copied(), Some((6, 9)));
            assert_eq!(s.ethercat_fsaneo_cal_flags, Some(1));

            let cal_mid_ext = if use_extended {
                FSANEO_EXT_VALID_BIT | 2u32
            } else {
                0
            };
            let cal_mid_tx = make_fsaneo_tx(0x0040, 9, 0, 6, 9, 3, 0x73, 420, 4, cal_mid_ext);
            step(&mut s, &mut sent, 81, &cal_mid_tx);
            step(&mut s, &mut sent, 100, &cal_mid_tx);
            step(&mut s, &mut sent, 120, &cal_mid_tx);
            assert!(
                sent.iter().skip(4).all(|&(_, sp)| sp == 9),
                "FSANeo must keep special=9 held while calibrating, got {sent:?}"
            );
            assert_eq!(s.txpdo_values["pending_calibration_confirm"], 2.0);
            assert!(matches!(
                s.workflow_states.get("electrical_zero"),
                Some(WorkflowPhase::Running {
                    feedback_seen: true,
                    ..
                })
            ));

            let cal_done_ext = if use_extended {
                FSANEO_EXT_VALID_BIT | (1u32 << 8) | 5u32
            } else {
                0
            };
            let cal_done_tx = make_fsaneo_tx(0x0021, 9, 0, 6, 9, 3, 0x6B, 1000, 5, cal_done_ext);
            step(&mut s, &mut sent, 140, &cal_done_tx);
            assert_eq!(
                s.workflow_states.get("electrical_zero"),
                Some(&WorkflowPhase::PendingConfirm)
            );
            assert_eq!(s.ethercat_fsaneo_cal_flags, Some(1));

            sent.clear();
            step(&mut s, &mut sent, 160, &cal_done_tx);
            assert!(sent.iter().all(|&(_, sp)| sp == 9));

            s.confirm_workflow("electrical_zero").unwrap();
            sent.clear();
            let committed_ext = if use_extended {
                FSANEO_EXT_VALID_BIT | (1u32 << 8)
            } else {
                0
            };
            let committed_tx = make_fsaneo_tx(0x0021, 9, 0, 6, 9, 3, 0x6B, 0, 6, committed_ext);
            step(&mut s, &mut sent, 180, &committed_tx);
            assert_eq!(sent, vec![(6, 12)]);
            assert_eq!(s.ethercat_fsaneo_cal_flags, None);

            step(&mut s, &mut sent, 185, &committed_tx);
            assert_eq!(sent.len(), 1);

            step(&mut s, &mut sent, 200, &committed_tx);
            assert_eq!(sent, vec![(6, 12), (6, 0)]);

            let wf = s
                .serialize_workflows()
                .into_iter()
                .find(|w| w["id"] == "electrical_zero")
                .unwrap();
            assert_eq!(wf["phase"], "committed");
            assert_eq!(wf["calibrated"], true);
        }
    }

    #[test]
    fn fsaneo_discard_and_encoder_abort_transition_cleanly_without_spurious_zero() {
        let mut s = fsaneo_workflow_state();
        let proto = EthercatProtocol::Fsaneo;
        let t0 = Instant::now();
        s.ethercat_session_claimed = true;

        let mut sent: Vec<u8> = Vec::new();
        let tick =
            |s: &mut RtlinkDaemonState, sent: &mut Vec<u8>, ms: u64, tx: &[u8; FSANEO_TX_BYTES]| {
                let now = t0 + Duration::from_millis(ms);
                let mut sp_opt = None;
                let wrote = s
                    .step_ethercat_tx(&proto, now, ms as f64 * 1e-3, |w| {
                        sp_opt = Some(w[27]);
                        Ok(())
                    })
                    .unwrap();
                if wrote && let Some(sp) = sp_opt {
                    sent.push(sp);
                }
                s.ingest_ethercat_rx(&proto, tx, now, ms as f64 * 1e-3);
                s.poll_workflows();
            };

        let idle_tx = make_fsaneo_tx(0x0021, 9, 0, 6, 9, 3, 0x6B, 0, 1, 0);
        s.start_workflow("electrical_zero", None).unwrap();
        tick(&mut s, &mut sent, 0, &idle_tx);
        tick(&mut s, &mut sent, 20, &idle_tx);
        tick(&mut s, &mut sent, 40, &idle_tx);
        tick(&mut s, &mut sent, 60, &idle_tx);
        assert_eq!(sent, vec![0, 14, 0, 9]);
        assert_eq!(s.ethercat_fsaneo_cal_flags, Some(1));

        s.discard_workflow("electrical_zero");
        sent.clear();
        tick(&mut s, &mut sent, 80, &idle_tx);
        assert_eq!(sent, vec![13]);
        tick(&mut s, &mut sent, 100, &idle_tx);
        assert_eq!(sent, vec![13, 0]);
        assert_eq!(s.ethercat_fsaneo_cal_flags, None);

        s.start_workflow("encoder_joint", Some("motor")).unwrap();
        sent.clear();
        tick(&mut s, &mut sent, 120, &idle_tx);
        tick(&mut s, &mut sent, 140, &idle_tx);
        assert_eq!(sent, vec![0, 6]);
        assert_eq!(s.ethercat_fsaneo_cal_flags, Some(136));

        s.discard_workflow("encoder_joint");
        sent.clear();
        tick(&mut s, &mut sent, 160, &idle_tx);
        assert_eq!(sent, vec![0]);
        assert_eq!(s.ethercat_fsaneo_cal_flags, None);

        for (raw, expected) in [(144u8, 15u8), (145, 16), (146, 17), (147, 18), (148, 19)] {
            assert_eq!(fsaneo_special_cmd(raw), expected);
            assert!(fsaneo_is_calibration_flag(raw));
        }
    }

    #[test]
    fn fsaneo_extended_word_decodes_error_code_features_and_preserves_completed_mask() {
        let mut s = fsaneo_workflow_state();
        let ok_ext = FSANEO_EXT_VALID_BIT | (0x0Au32 << 25) | (0x0007u32 << 8) | 5u32;
        let ok_tx = make_fsaneo_tx(0x0021, 9, 0, 6, 9, 3, 0x6B, 1000, 10, ok_ext);
        assert_eq!(
            s.decode_fsaneo_feedback(&ok_tx),
            Some((0x0021, 10, Some(true)))
        );
        assert_eq!(s.txpdo_values["pending_calibration_confirm"], 5.0);
        assert_eq!(s.txpdo_values["completed_calibrations"], 7.0);
        assert_eq!(s.txpdo_values["error_code"], 0.0);
        assert_eq!(s.host_features, Some(0x0A));

        let err_ext = FSANEO_EXT_VALID_BIT
            | (0x0Au32 << 25)
            | FSANEO_EXT_ERROR_BIT
            | (0x060Eu32 << 8)
            | 95u32;
        let err_tx = make_fsaneo_tx(0x0008, 9, 0, 6, 9, 3, 0x6B, 0, 11, err_ext);
        assert_eq!(
            s.decode_fsaneo_feedback(&err_tx),
            Some((0x0008, 11, Some(true)))
        );
        assert_eq!(s.txpdo_values["pending_calibration_confirm"], 95.0);
        assert_eq!(s.txpdo_values["error_code"], 0x060E as f64);
        assert_eq!(s.txpdo_values["completed_calibrations"], 7.0);
    }

    #[test]
    fn ethercat_holds_pulses_reclaims_ownership_and_supports_compact_reset_and_reboot() {
        let path = crate::project_profiles::yita_dir().join("YITA_100P.rtlink.json");
        let mut s = RtlinkDaemonState::initialize(Some(&path), None);
        s.transport = "ethercat".into();
        s.ethercat_nic = "eth0".into();
        s.ethercat_slave = 1;
        s.connected = true;
        s.ethercat_pdo_active = true;

        let std_proto = EthercatProtocol::AbdFoc(EthercatPdoMapping::standard());
        s.ethercat_has_tx_echo = std_proto.has_tx_echo();
        let t0 = Instant::now();
        s.ethercat_claim_started = Some(t0);

        let std_tx = |owned: bool, seq: u32| {
            let mut full = [0u8; ETHERCAT_TX_BYTES];
            full[0..2].copy_from_slice(&0x0021u16.to_le_bytes());
            full[3] = 0x6B;
            full[8..12].copy_from_slice(&seq.to_le_bytes());
            if owned {
                full[112..116].copy_from_slice(&3u32.to_le_bytes());
            }
            full[124..126].copy_from_slice(&6u16.to_le_bytes());
            full[0..320].to_vec()
        };

        let mut sent_std: Vec<(u16, u8)> = Vec::new();
        let run_std = |s: &mut RtlinkDaemonState,
                       sent_std: &mut Vec<(u16, u8)>,
                       ms: u64,
                       owned: bool,
                       seq: u32| {
            let now = t0 + Duration::from_millis(ms);
            let mut out = None;
            if s.step_ethercat_tx(&std_proto, now, ms as f64 * 1e-3, |w| {
                out = Some((u16::from_le_bytes([w[0], w[1]]), w[3]));
                Ok(())
            })
            .unwrap()
                && let Some(v) = out
            {
                sent_std.push(v);
            }
            let wire = std_tx(owned, seq);
            s.ingest_ethercat_rx(&std_proto, &wire, now, ms as f64 * 1e-3);
        };

        run_std(&mut s, &mut sent_std, 0, false, 1);
        run_std(&mut s, &mut sent_std, 5, false, 2);
        assert!(!s.ethercat_session_claimed);
        assert_eq!(sent_std, vec![(0, 0)]);

        run_std(&mut s, &mut sent_std, 10, true, 3);
        assert!(s.ethercat_session_claimed);
        sent_std.clear();

        s.start_workflow("electrical_zero", None).unwrap();
        run_std(&mut s, &mut sent_std, 12, true, 4);
        run_std(&mut s, &mut sent_std, 13, true, 5);
        run_std(&mut s, &mut sent_std, 32, true, 6);
        run_std(&mut s, &mut sent_std, 33, true, 7);
        run_std(&mut s, &mut sent_std, 52, true, 8);
        run_std(&mut s, &mut sent_std, 72, true, 9);
        run_std(&mut s, &mut sent_std, 73, true, 10);
        run_std(&mut s, &mut sent_std, 92, true, 11);
        assert_eq!(sent_std, vec![(6, 0), (6, 132), (6, 0), (6, 1), (6, 0)]);

        run_std(&mut s, &mut sent_std, 120, false, 12);
        assert!(!s.ethercat_session_claimed);
        sent_std.clear();
        run_std(&mut s, &mut sent_std, 121, true, 13);
        assert_eq!(sent_std, vec![(0, 0)]);
        assert!(s.ethercat_session_claimed);

        let compact_proto = EthercatProtocol::AbdFoc(EthercatPdoMapping::compact());
        s.ethercat_has_tx_echo = compact_proto.has_tx_echo();
        s.ethercat_session_claimed = false;
        s.ethercat_claim_started = Some(t0);
        s.ethercat_claim_cycles = 0;
        let mut compact_wire = [0u8; 60];
        compact_wire[0..2].copy_from_slice(&0x0008u16.to_le_bytes());
        for i in 0..10u64 {
            let now = t0 + Duration::from_millis(i * 5);
            compact_wire[8..12].copy_from_slice(&((i + 1) as u32).to_le_bytes());
            s.ingest_ethercat_rx(&compact_proto, &compact_wire, now, i as f64 * 0.005);
        }
        assert!(s.ethercat_session_claimed);

        s.begin_fault_reset(None).unwrap();
        assert!(!s.can_waiting_for_echo());
        for step_idx in 0..4u64 {
            let now = t0 + Duration::from_millis(100 + step_idx * 25);
            s.step_ethercat_tx(&compact_proto, now, 0.1 + step_idx as f64 * 0.025, |_| {
                Ok(())
            })
            .unwrap();
            assert!(!s.can_waiting_for_echo());
        }
        assert!(s.pending_ctrl_pulses.is_empty());
        compact_wire[0..2].copy_from_slice(&0x0021u16.to_le_bytes());
        compact_wire[4..8].copy_from_slice(&0u32.to_le_bytes());
        compact_wire[8..12].copy_from_slice(&20u32.to_le_bytes());
        s.ingest_ethercat_rx(
            &compact_proto,
            &compact_wire,
            t0 + Duration::from_millis(200),
            0.2,
        );
        s.observe_fault_reset(t0 + Duration::from_millis(200));
        s.observe_fault_reset(t0 + Duration::from_millis(250));
        assert!(s.fault_reset.is_none());

        let reboot_resp = handle_rpc_request(&mut s, &json!({"id": 7, "method": "device.reboot"}));
        assert!(reboot_resp.get("error").is_none(), "{reboot_resp}");
        assert!(s.reboot_requested);

        let mut reset_state = RtlinkDaemonState::initialize(None, None);
        reset_state.connected = true;
        reset_state.transport = "ethercat".into();
        reset_state.ethercat_pdo_active = true;
        reset_state.ethercat_session_claimed = true;
        reset_state.ethercat_has_tx_echo = true;
        reset_state.txpdo_values.insert("statusword".into(), 8.0);
        reset_state.txpdo_values.insert("fault_bits".into(), 8.0);
        reset_state.begin_fault_reset(None).unwrap();
        let mut sent_reset = Vec::new();
        let t_reset = Instant::now();
        assert!(
            reset_state
                .step_ethercat_tx(&std_proto, t_reset, 0.0, |w| {
                    sent_reset.push(u16::from_le_bytes([w[0], w[1]]));
                    Ok(())
                })
                .unwrap()
        );
        assert_eq!(sent_reset, vec![0]);
        assert!(reset_state.can_waiting_for_echo());
        assert_eq!(reset_state.pending_ctrl_pulses, [6, 128, 6]);
        assert!(
            !reset_state
                .step_ethercat_tx(&std_proto, t_reset + Duration::from_millis(8), 0.008, |w| {
                    sent_reset.push(u16::from_le_bytes([w[0], w[1]]));
                    Ok(())
                })
                .unwrap()
        );
        assert!(
            reset_state
                .step_ethercat_tx(&std_proto, t_reset + Duration::from_millis(20), 0.02, |w| {
                    sent_reset.push(u16::from_le_bytes([w[0], w[1]]));
                    Ok(())
                })
                .unwrap()
        );
        assert_eq!(sent_reset, vec![0, 0]);
        assert_eq!(reset_state.pending_ctrl_pulses, [6, 128, 6]);
    }

    #[test]
    fn ethercat_abdfoc_pp_handshake_raises_and_clears_on_feedback_ack() {
        let mut s = RtlinkDaemonState::initialize(None, None);
        s.connected = true;
        s.transport = "ethercat".into();
        s.ethercat_pdo_active = true;
        s.ethercat_session_claimed = true;
        s.ethercat_has_tx_echo = true;
        s.profile.pdo.txpdo = serde_json::from_value(json!([
            {"id":"statusword","name":"statusword","type":"u16","binding":{"mailboxOffset":124}},
            {"id":"feedback_mode","name":"feedback_mode","type":"i8","binding":{"mailboxOffset":126}}
        ]))
        .unwrap();
        s.rxpdo_values.insert("mode".into(), json!(1));
        s.rxpdo_values.insert("controlword".into(), json!(15));
        s.rxpdo_values.insert("target".into(), json!(0.0));
        let proto = EthercatProtocol::AbdFoc(EthercatPdoMapping::standard());
        let make_tx = |sw: u16, mode: i8, echo_cw: u16, seq: u32| -> Vec<u8> {
            let mut full = [0u8; ETHERCAT_TX_BYTES];
            full[0..2].copy_from_slice(&sw.to_le_bytes());
            full[2] = mode as u8;
            full[3] = 0x0f;
            full[8..12].copy_from_slice(&seq.to_le_bytes());
            full[100..104].copy_from_slice(&0x3144_4D43u32.to_le_bytes());
            full[112..116].copy_from_slice(&3u32.to_le_bytes());
            full[124..126].copy_from_slice(&echo_cw.to_le_bytes());
            full[126] = mode as u8;
            full[..EthercatPdoMapping::standard().tx_bytes].to_vec()
        };
        let t0 = Instant::now();
        assert!(s.ingest_ethercat_rx(&proto, &make_tx(0x0027, 1, 0x000f, 1), t0, 0.0));
        let mut last = Vec::new();
        assert!(
            s.step_ethercat_tx(&proto, t0, 0.0, |w| {
                last = w.to_vec();
                Ok(())
            })
            .unwrap()
        );
        assert_eq!(u16::from_le_bytes([last[0], last[1]]), 0x000f);

        let reply = handle_rpc_request(
            &mut s,
            &json!({"method":"pdo.write","params":{"writes":{"rxpdo.target":0.75}}}),
        );
        assert!(reply["error"].is_null(), "{reply}");
        assert!(
            s.step_ethercat_tx(&proto, t0 + Duration::from_millis(2), 0.002, |w| {
                last = w.to_vec();
                Ok(())
            })
            .unwrap()
        );
        assert_eq!(u16::from_le_bytes([last[0], last[1]]), 0x003f);
        assert_eq!(f32::from_le_bytes(last[8..12].try_into().unwrap()), 0.75);

        assert!(s.ingest_ethercat_rx(
            &proto,
            &make_tx(0x1027, 1, 0x003f, 2),
            t0 + Duration::from_millis(4),
            0.004
        ));
        assert!(
            s.step_ethercat_tx(&proto, t0 + Duration::from_millis(4), 0.004, |w| {
                last = w.to_vec();
                Ok(())
            })
            .unwrap()
        );
        assert_eq!(u16::from_le_bytes([last[0], last[1]]), 0x000f);

        assert!(s.ingest_ethercat_rx(
            &proto,
            &make_tx(0x0027, 1, 0x000f, 3),
            t0 + Duration::from_millis(6),
            0.006
        ));
        assert!(
            !s.step_ethercat_tx(&proto, t0 + Duration::from_millis(6), 0.006, |_| Ok(()))
                .unwrap()
        );
    }

    #[test]
    #[ignore = "live FSANeo hardware check (safe disabled cw=0)"]
    fn live_fsaneo_pdo_smoke() {
        let nics = ethercat::adapters().expect("list adapters");
        let nic = nics.first().expect("wired ethercat nic");
        let mut master = ethercat::Master::open(&nic.name).expect("open master");
        let slave = master.slaves.first().expect("slave").clone();
        assert_eq!(slave.vendor, FSANEO_VENDOR_ID);
        assert_eq!(slave.product, FSANEO_PRODUCT_CODE);
        master.map().expect("map pdo");
        let mapped = master.slaves.first().unwrap();
        assert_eq!(mapped.output_bits.div_ceil(8), FSANEO_RX_BYTES);
        assert_eq!(mapped.input_bits.div_ceil(8), FSANEO_TX_BYTES);
        let init = pack_fsaneo_rx(0, 9, 0, 1, 0.0, 0.0, 0.0);
        master
            .write_outputs(slave.position, &init)
            .expect("write init");
        master.safe_op().expect("enter SAFEOP");
        master.start().expect("enter OP");
        let mut last = Vec::new();
        for seq in 2..=8u32 {
            let wire = pack_fsaneo_rx(0, 9, 0, seq, 0.0, 0.0, 0.0);
            master.write_outputs(slave.position, &wire).expect("write");
            master.exchange_cycle(2_000).expect("exchange");
            last = master.inputs(slave.position).expect("inputs");
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = master.stop();
        assert_eq!(last.len(), FSANEO_TX_BYTES);
        let statusword = u16::from_le_bytes([last[0], last[1]]);
        let pos = f32::from_le_bytes(last[11..15].try_into().unwrap());
        let vel = ethercat::float16::decode(u16::from_le_bytes([last[15], last[16]]));
        let iq = ethercat::float16::decode(u16::from_le_bytes([last[17], last[18]]));
        let load_t = ethercat::float16::decode(u16::from_le_bytes([last[19], last[20]]));
        let em_t = ethercat::float16::decode(u16::from_le_bytes([last[21], last[22]]));
        let mos = ethercat::float16::decode(u16::from_le_bytes([last[23], last[24]]));
        let coil = ethercat::float16::decode(u16::from_le_bytes([last[25], last[26]]));
        let vbus = ethercat::float16::decode(u16::from_le_bytes([last[27], last[28]]));
        let magic = u32::from_le_bytes(last[45..49].try_into().unwrap());
        let seq = u32::from_le_bytes(last[49..53].try_into().unwrap());
        let caps = u32::from_le_bytes(last[41..45].try_into().unwrap());
        eprintln!(
            "LIVE FSANeo TX: sw=0x{statusword:04X} pos={pos:.4} vel={vel:.3} iq={iq:.3} load_t={load_t:.3} em_t={em_t:.3} mos={mos:.1}C coil={coil:.1}C vbus={vbus:.2}V magic=0x{magic:08X} seq={seq} caps=0x{caps:08X}"
        );
        assert_eq!(magic, FSANEO_PROTOCOL_MAGIC);
        assert!(vbus > 5.0);
    }
}
