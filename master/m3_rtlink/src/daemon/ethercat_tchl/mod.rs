pub(super) mod catalog;
pub(super) mod diagnostics;
pub(super) mod sdo;
#[cfg(test)]
mod tests;

use crate::daemon::motion::catalog::Catalog;
use crate::ethercat;
use serde_json::{Map, Value};
use std::f64::consts::TAU;
use std::time::{Duration, Instant};

pub(super) const TCHL_VENDOR_ID: u32 = 0x0007_5500;
pub(super) const MOTOR_CPR: f64 = 131_072.0;
pub(super) const OUTPUT_CPR: f64 = 524_288.0;
pub(super) const HOMING_METHOD_INDEX: u16 = 0x6098;
pub(super) const HOMING_METHOD_CURRENT_POS: i8 = 35;

const RX_PDO_ASSIGN_INDEX: u16 = 0x1C12;
const TX_PDO_ASSIGN_INDEX: u16 = 0x1C13;
const RX_PDO_DEFAULT_INDEX: u16 = 0x1600;
const TX_PDO_DEFAULT_INDEX: u16 = 0x1A00;
const MAX_PDO_ENTRIES: usize = 10;

#[derive(Clone, Copy, Debug)]
pub(super) struct TchlModelSpec {
    pub(super) name: &'static str,
    pub(super) rated_current_a: f64,
    pub(super) rated_torque_nm: f64,
    pub(super) rated_rpm: f64,
}

const MODELS: &[TchlModelSpec] = &[
    TchlModelSpec {
        name: "TCHL_11",
        rated_current_a: 2.16,
        rated_torque_nm: 0.12,
        rated_rpm: 3000.0,
    },
    TchlModelSpec {
        name: "TCHL_14_TM",
        rated_current_a: 1.32,
        rated_torque_nm: 0.16,
        rated_rpm: 3000.0,
    },
    TchlModelSpec {
        name: "TCHL_14_TH",
        rated_current_a: 2.04,
        rated_torque_nm: 0.24,
        rated_rpm: 3000.0,
    },
    TchlModelSpec {
        name: "TCHL_17",
        rated_current_a: 5.40,
        rated_torque_nm: 0.60,
        rated_rpm: 3000.0,
    },
    TchlModelSpec {
        name: "TCHL_20",
        rated_current_a: 7.08,
        rated_torque_nm: 0.84,
        rated_rpm: 3000.0,
    },
    TchlModelSpec {
        name: "TCHL_25",
        rated_current_a: 18.00,
        rated_torque_nm: 1.68,
        rated_rpm: 3000.0,
    },
    TchlModelSpec {
        name: "TCHL_32",
        rated_current_a: 24.50,
        rated_torque_nm: 2.70,
        rated_rpm: 2500.0,
    },
];

pub(super) fn infer_model(
    rated_current_a: f64,
    rated_torque_nm: f64,
) -> Option<&'static TchlModelSpec> {
    if !rated_current_a.is_finite() || rated_current_a < 0.2 {
        return None;
    }
    let has_torque = rated_torque_nm.is_finite() && rated_torque_nm >= 0.05;
    let mut best: Option<(&'static TchlModelSpec, f64)> = None;
    for spec in MODELS {
        let cur_err = (rated_current_a - spec.rated_current_a).abs() / spec.rated_current_a;
        if cur_err > 0.08 {
            continue;
        }
        let score = if has_torque {
            let trq_err = (rated_torque_nm - spec.rated_torque_nm).abs() / spec.rated_torque_nm;
            cur_err + trq_err * 0.5
        } else {
            cur_err
        };
        if best.is_none_or(|(_, b)| score < b) {
            best = Some((spec, score));
        }
    }
    best.map(|(spec, _)| spec)
}

#[derive(Clone, Debug)]
pub(super) struct TchlDeviceInfo {
    pub(super) device_name: String,
    pub(super) serial_number: String,
    pub(super) model_name: Option<&'static str>,
    pub(super) gear_ratio: u16,
    pub(super) full_closed_loop: bool,
    pub(super) torque_sensor_enabled: bool,
    pub(super) mit_torque_closed_loop: bool,
    pub(super) mit_supported: bool,
    pub(super) has_mit_tx_4007: bool,
    pub(super) has_mit_tx_4008: bool,
    pub(super) dc_sync_configured: bool,
    pub(super) motor_rated_current_a: f64,
    pub(super) motor_rated_torque_nm: f64,
    pub(super) output_rated_torque_nm: f64,
    pub(super) motor_rated_rpm: f64,
    pub(super) max_output_vel_rad_s: f64,
    pub(super) pos_factor_num: u32,
    pub(super) pos_factor_den: u32,
    pub(super) enable_delay_ms: u16,
    pub(super) disable_delay_ms: u16,
    pub(super) vbus_scale: f64,
    pub(super) temp_inv_scale: f64,
    pub(super) temp_mot_scale: f64,
    pub(super) current_scale: f64,
    pub(super) initial_mode: i8,
}

impl Default for TchlDeviceInfo {
    fn default() -> Self {
        let mut info = Self {
            device_name: "TC600E".into(),
            serial_number: String::new(),
            model_name: Some("TCHL_17"),
            gear_ratio: 101,
            full_closed_loop: false,
            torque_sensor_enabled: false,
            mit_torque_closed_loop: false,
            mit_supported: true,
            has_mit_tx_4007: false,
            has_mit_tx_4008: false,
            dc_sync_configured: false,
            motor_rated_current_a: 5.40,
            motor_rated_torque_nm: 0.60,
            output_rated_torque_nm: 60.6,
            motor_rated_rpm: 3000.0,
            max_output_vel_rad_s: 3.11,
            pos_factor_num: 1,
            pos_factor_den: 1,
            enable_delay_ms: 200,
            disable_delay_ms: 200,
            vbus_scale: 0.1,
            temp_inv_scale: 1.0,
            temp_mot_scale: 1.0,
            current_scale: 0.01,
            initial_mode: 8,
        };
        info.recompute_derived();
        info
    }
}

impl TchlDeviceInfo {
    pub(super) fn recompute_derived(&mut self) {
        let ratio = f64::from(self.gear_ratio.max(1));
        self.output_rated_torque_nm = self.motor_rated_torque_nm * ratio;
        self.max_output_vel_rad_s = (self.motor_rated_rpm / ratio) * (TAU / 60.0);
    }

    pub(super) fn display_model(&self) -> String {
        if let Some(model) = self.model_name {
            if self.device_name.is_empty() {
                model.to_owned()
            } else {
                format!("{model} ({})", self.device_name)
            }
        } else if !self.device_name.is_empty() {
            format!("TCHL ({})", self.device_name)
        } else {
            "TCHL 关节模组".to_owned()
        }
    }

    pub(super) fn counts_per_output_rev(&self) -> f64 {
        let base = if self.full_closed_loop {
            OUTPUT_CPR
        } else {
            MOTOR_CPR * f64::from(self.gear_ratio.max(1))
        };
        base * (f64::from(self.pos_factor_num.max(1)) / f64::from(self.pos_factor_den.max(1)))
    }

    pub(super) fn counts_per_output_rad(&self) -> f64 {
        self.counts_per_output_rev() / TAU
    }

    pub(super) fn counts_per_motor_rad(&self) -> f64 {
        self.counts_per_output_rad() / f64::from(self.gear_ratio.max(1))
    }

    pub(super) fn torque_nm_to_permille(&self, nm: f64) -> i16 {
        if !nm.is_finite() {
            return 0;
        }
        let denom = self.output_rated_torque_nm.max(0.01);
        ((nm / denom) * 1000.0)
            .round()
            .clamp(f64::from(i16::MIN), f64::from(i16::MAX)) as i16
    }

    pub(super) fn permille_to_output_torque_nm(&self, permille: i16) -> f64 {
        (f64::from(permille) / 1000.0) * self.output_rated_torque_nm
    }

    pub(super) fn permille_to_phase_current_rms_a(&self, permille: i16) -> f64 {
        (f64::from(permille) / 1000.0) * self.motor_rated_current_a
    }

    pub(super) fn apply_sdo_change(&mut self, id: &str, value: f64) -> bool {
        match id {
            "tchl.3D00" => {
                let next = value != 0.0;
                let changed = self.full_closed_loop != next;
                self.full_closed_loop = next;
                changed
            }
            "tchl.3D06" => {
                let next = value.round().clamp(1.0, 1000.0) as u16;
                let changed = self.gear_ratio != next;
                self.gear_ratio = next;
                self.recompute_derived();
                changed
            }
            "tchl.3C00" => {
                let next = value != 0.0;
                let changed = self.torque_sensor_enabled != next;
                self.torque_sensor_enabled = next;
                changed
            }
            "tchl.3C01" => {
                let next = value != 0.0;
                let changed = self.mit_torque_closed_loop != next;
                self.mit_torque_closed_loop = next;
                changed
            }
            "tchl.3136" => {
                self.enable_delay_ms = value.round().clamp(0.0, 5000.0) as u16;
                false
            }
            "tchl.3137" => {
                self.disable_delay_ms = value.round().clamp(0.0, 5000.0) as u16;
                false
            }
            _ => false,
        }
    }

    pub(super) fn probe(
        master: &mut ethercat::Master,
        slave: u16,
        slave_info: &ethercat::Slave,
    ) -> Self {
        let device_name = read_sdo_string(master, slave, 0x1008, 0)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                let trimmed = slave_info.name.trim();
                if trimmed.is_empty() {
                    "TC600E".to_owned()
                } else {
                    trimmed.to_owned()
                }
            });
        let serial_number = read_sdo_string(master, slave, 0x3040, 0).unwrap_or_default();
        let gear_ratio = read_sdo_u16(master, slave, 0x3D06, 0)
            .filter(|&v| v > 0)
            .unwrap_or(101);
        let full_closed_loop = read_sdo_u16(master, slave, 0x3D00, 0).is_some_and(|v| v != 0);
        let torque_sensor_enabled = read_sdo_u16(master, slave, 0x3C00, 0).is_some_and(|v| v != 0);
        let mit_torque_closed_loop = read_sdo_u16(master, slave, 0x3C01, 0).is_some_and(|v| v != 0);
        let mit_supported = (0x4000u16..=0x4004)
            .all(|idx| master.sdo_read(slave, idx, 0).is_ok_and(|b| b.len() >= 4));
        let has_mit_tx_4007 = mit_supported
            && master
                .sdo_read(slave, 0x4007, 0)
                .is_ok_and(|b| b.len() >= 4);
        let has_mit_tx_4008 = mit_supported
            && master
                .sdo_read(slave, 0x4008, 0)
                .is_ok_and(|b| b.len() >= 4);
        let dc_sync_configured = read_sdo_u16(master, slave, 0x3709, 0).is_some_and(|v| v != 0);

        let raw_6075 = read_sdo_u32(master, slave, 0x6075, 0).unwrap_or(0);
        let rated_current_a = if raw_6075 >= 100 {
            f64::from(raw_6075) * 0.001
        } else if let Some(raw_302f) = read_sdo_u16(master, slave, 0x302F, 0).filter(|&v| v > 0) {
            if raw_302f > 500 {
                f64::from(raw_302f) * 0.001
            } else if raw_302f > 50 {
                f64::from(raw_302f) * 0.01
            } else {
                f64::from(raw_302f) * 0.1
            }
        } else {
            5.40
        };

        let raw_6076 = read_sdo_u32(master, slave, 0x6076, 0).unwrap_or(0);
        let raw_torque_nm = if raw_6076 >= 50 {
            f64::from(raw_6076) * 0.001
        } else {
            0.0
        };
        let inferred = infer_model(rated_current_a, raw_torque_nm);
        let motor_rated_torque_nm = if raw_torque_nm >= 0.05 {
            raw_torque_nm
        } else if let Some(spec) = inferred {
            spec.rated_torque_nm
        } else {
            0.60
        };
        let motor_rated_rpm = inferred.map_or(3000.0, |spec| spec.rated_rpm);

        let (pos_factor_num, pos_factor_den) = read_pos_factor(master, slave);
        let enable_delay_ms = read_sdo_u16(master, slave, 0x3136, 0).unwrap_or(200);
        let disable_delay_ms = read_sdo_u16(master, slave, 0x3137, 0).unwrap_or(200);

        let vbus_mv = read_sdo_u32(master, slave, 0x6079, 0);
        let vbus_300b = read_sdo_u16(master, slave, 0x300B, 0);
        let vbus_scale = calibrate_vbus_scale(vbus_mv, vbus_300b);

        let temp_inv_raw = read_sdo_u16(master, slave, 0x300F, 0).unwrap_or(0);
        let temp_inv_scale = if temp_inv_raw > 200 { 0.1 } else { 1.0 };

        let temp_mot_raw = read_sdo_i16(master, slave, 0x3009, 0)
            .or_else(|| read_sdo_i16(master, slave, 0x3008, 0))
            .unwrap_or(0);
        let temp_mot_scale = if temp_mot_raw > 1200 {
            0.01
        } else if temp_mot_raw > 150 {
            0.1
        } else {
            1.0
        };

        let raw_mode = read_sdo_i8(master, slave, 0x6061, 0)
            .or_else(|| read_sdo_i8(master, slave, 0x6060, 0))
            .unwrap_or(8);
        let initial_mode = match raw_mode {
            1 | 3 | 4 | 8 | 9 | 10 => raw_mode,
            -1 if torque_sensor_enabled => -1,
            _ => 8,
        };

        let mut info = Self {
            device_name,
            serial_number,
            model_name: inferred.map(|s| s.name),
            gear_ratio,
            full_closed_loop,
            torque_sensor_enabled,
            mit_torque_closed_loop,
            mit_supported,
            has_mit_tx_4007,
            has_mit_tx_4008,
            dc_sync_configured,
            motor_rated_current_a: rated_current_a,
            motor_rated_torque_nm,
            output_rated_torque_nm: 0.0,
            motor_rated_rpm,
            max_output_vel_rad_s: 0.0,
            pos_factor_num,
            pos_factor_den,
            enable_delay_ms,
            disable_delay_ms,
            vbus_scale,
            temp_inv_scale,
            temp_mot_scale,
            current_scale: 0.01,
            initial_mode,
        };
        info.recompute_derived();
        info
    }
}

pub(super) fn calibrate_vbus_scale(vbus_mv: Option<u32>, vbus_300b: Option<u16>) -> f64 {
    if let (Some(mv), Some(raw)) = (vbus_mv, vbus_300b)
        && mv > 5_000
        && raw > 0
    {
        let volts = f64::from(mv) * 0.001;
        let mut best = 0.1;
        let mut best_err = f64::MAX;
        for scale in [0.01, 0.1, 1.0] {
            let err = (f64::from(raw) * scale - volts).abs();
            if err < best_err {
                best_err = err;
                best = scale;
            }
        }
        return best;
    }
    match vbus_300b {
        Some(raw) if raw > 1000 => 0.01,
        Some(raw) if raw > 120 => 0.1,
        _ => 1.0,
    }
}

pub(super) fn decode_coe_string(bytes: &[u8]) -> Option<String> {
    let end = bytes
        .iter()
        .position(|&b| b == 0 || b == 0xFF)
        .unwrap_or(bytes.len());
    let cleaned: String = String::from_utf8_lossy(&bytes[..end])
        .chars()
        .filter(|&c| c != '\u{FFFD}' && !c.is_control())
        .collect();
    let text = cleaned.trim().to_owned();
    (!text.is_empty()).then_some(text)
}

fn read_sdo_string(
    master: &mut ethercat::Master,
    slave: u16,
    index: u16,
    sub: u8,
) -> Option<String> {
    let bytes = master.sdo_read(slave, index, sub).ok()?;
    decode_coe_string(&bytes)
}

fn read_sdo_u16(master: &mut ethercat::Master, slave: u16, index: u16, sub: u8) -> Option<u16> {
    let bytes = master.sdo_read(slave, index, sub).ok()?;
    (bytes.len() >= 2).then(|| u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_sdo_i16(master: &mut ethercat::Master, slave: u16, index: u16, sub: u8) -> Option<i16> {
    let bytes = master.sdo_read(slave, index, sub).ok()?;
    (bytes.len() >= 2).then(|| i16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_sdo_u32(master: &mut ethercat::Master, slave: u16, index: u16, sub: u8) -> Option<u32> {
    let bytes = master.sdo_read(slave, index, sub).ok()?;
    Some(u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?))
}

fn read_sdo_i8(master: &mut ethercat::Master, slave: u16, index: u16, sub: u8) -> Option<i8> {
    let bytes = master.sdo_read(slave, index, sub).ok()?;
    bytes.first().map(|&b| b as i8)
}

fn read_pos_factor(master: &mut ethercat::Master, slave: u16) -> (u32, u32) {
    for idx in [0x6091, 0x6093] {
        if let (Some(num), Some(den)) = (
            read_sdo_u32(master, slave, idx, 1).filter(|&v| v > 0),
            read_sdo_u32(master, slave, idx, 2).filter(|&v| v > 0),
        ) {
            return (num, den);
        }
    }
    (1, 1)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TchlPdoSlot {
    pub(super) index: u16,
    pub(super) subindex: u8,
    pub(super) bit_offset: usize,
    pub(super) bit_length: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct TchlPdoLayout {
    pub(super) rx_slots: Vec<TchlPdoSlot>,
    pub(super) tx_slots: Vec<TchlPdoSlot>,
    pub(super) rx_bits: usize,
    pub(super) tx_bits: usize,
    pub(super) rx_bytes: usize,
    pub(super) tx_bytes: usize,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct TchlRxCommand {
    pub(super) controlword: u16,
    pub(super) mode: i8,
    pub(super) target_pos_counts: i32,
    pub(super) target_vel_counts: i32,
    pub(super) target_torque_permille: i16,
    pub(super) vel_offset_counts: i32,
    pub(super) torque_offset_permille: i16,
    pub(super) sensor_torque_nm: f32,
    pub(super) mit_pos_rad: f32,
    pub(super) mit_vel_rad_s: f32,
    pub(super) mit_torque_nm: f32,
    pub(super) mit_kp: f32,
    pub(super) mit_kd: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct TchlTxDecoded {
    pub(super) statusword: u16,
    pub(super) mode_display: i8,
    pub(super) error_code: u16,
    pub(super) output_position_rad: Option<f64>,
    pub(super) output_velocity_rad_s: Option<f64>,
    pub(super) motor_position_rad: Option<f64>,
    pub(super) motor_velocity_rpm: Option<f64>,
    pub(super) em_torque_nm: Option<f64>,
    pub(super) load_torque_nm: Option<f64>,
    pub(super) phase_current_rms_a: Option<f64>,
    pub(super) bus_voltage_v: Option<f64>,
    pub(super) inverter_temp_c: Option<f64>,
    pub(super) motor_temp_c: Option<f64>,
}

impl TchlPdoLayout {
    pub(super) fn from_entries(rx_raw: &[u32], tx_raw: &[u32]) -> Self {
        let (rx_slots, rx_bits) = build_slots(rx_raw);
        let (tx_slots, tx_bits) = build_slots(tx_raw);
        Self {
            rx_slots,
            tx_slots,
            rx_bits,
            tx_bits,
            rx_bytes: rx_bits.div_ceil(8),
            tx_bytes: tx_bits.div_ceil(8),
        }
    }

    pub(super) fn has_rx(&self, index: u16, subindex: u8) -> bool {
        self.rx_slots
            .iter()
            .any(|s| s.index == index && s.subindex == subindex)
    }

    pub(super) fn has_tx(&self, index: u16, subindex: u8) -> bool {
        self.tx_slots
            .iter()
            .any(|s| s.index == index && s.subindex == subindex)
    }

    pub(super) fn is_mit_mapped(&self) -> bool {
        self.has_rx(0x4000, 0)
            && self.has_rx(0x4001, 0)
            && self.has_rx(0x4002, 0)
            && self.has_rx(0x4003, 0)
            && self.has_rx(0x4004, 0)
    }

    pub(super) fn configure_and_readback(
        master: &mut ethercat::Master,
        slave: u16,
        info: &TchlDeviceInfo,
        mit_mode: bool,
    ) -> Result<Self, String> {
        let use_mit_tx_float = mit_mode && (info.has_mit_tx_4007 || info.has_mit_tx_4008);
        Self::configure_and_readback_with_opts(master, slave, info, mit_mode, use_mit_tx_float)
    }

    pub(super) fn configure_and_readback_with_opts(
        master: &mut ethercat::Master,
        slave: u16,
        info: &TchlDeviceInfo,
        mit_mode: bool,
        use_mit_tx_float: bool,
    ) -> Result<Self, String> {
        let rx_ok = configure_rx_pdo(master, slave, info, mit_mode);
        if mit_mode && let Err(err) = rx_ok {
            return Err(format!("配置 TCHL MIT RxPDO 映射失败: {err}"));
        }
        let tx_ok = configure_tx_pdo(master, slave, info, mit_mode && use_mit_tx_float);
        if tx_ok.is_err() && mit_mode && use_mit_tx_float {
            let _ = configure_tx_pdo(master, slave, info, false);
        }
        let rx_raw = readback_pdo_entries(master, slave, RX_PDO_ASSIGN_INDEX)?;
        let tx_raw = readback_pdo_entries(master, slave, TX_PDO_ASSIGN_INDEX)?;
        let layout = Self::from_entries(&rx_raw, &tx_raw);
        if !layout.has_rx(0x6040, 0) || !layout.has_tx(0x6041, 0) {
            return Err("TCHL PDO 映射缺少必需的控制字 (0x6040) 或状态字 (0x6041)".into());
        }
        if mit_mode && !layout.is_mit_mapped() {
            return Err("TCHL 从站未接受 MIT RxPDO (0x4000..0x4004) 映射".into());
        }
        Ok(layout)
    }

    pub(super) fn pack_rx(&self, cmd: &TchlRxCommand) -> Vec<u8> {
        let mut buf = vec![0u8; self.rx_bytes];
        self.encode_rx_slots(cmd, &mut buf);
        buf
    }

    pub(super) fn pack_rx_into<'a>(
        &self,
        cmd: &TchlRxCommand,
        scratch: &'a mut [u8; 64],
    ) -> &'a [u8] {
        debug_assert!(self.rx_bytes <= scratch.len());
        let len = self.rx_bytes.min(scratch.len());
        let slice = &mut scratch[..len];
        slice.fill(0);
        self.encode_rx_slots(cmd, slice);
        slice
    }

    fn encode_rx_slots(&self, cmd: &TchlRxCommand, buf: &mut [u8]) {
        for slot in &self.rx_slots {
            let raw: Option<u64> = match (slot.index, slot.subindex) {
                (0x6040, 0) => Some(u64::from(cmd.controlword)),
                (0x6060, 0) => Some(u64::from(cmd.mode as u8)),
                (0x607A, 0) => Some(u64::from(cmd.target_pos_counts as u32)),
                (0x60FF, 0) => Some(u64::from(cmd.target_vel_counts as u32)),
                (0x6071, 0) => Some(u64::from(cmd.target_torque_permille as u16)),
                (0x60B1, 0) => Some(u64::from(cmd.vel_offset_counts as u32)),
                (0x60B2, 0) => Some(u64::from(cmd.torque_offset_permille as u16)),
                (0x3C18, 0) => Some(u64::from(cmd.sensor_torque_nm.to_bits())),
                (0x4000, 0) => Some(u64::from(cmd.mit_pos_rad.to_bits())),
                (0x4001, 0) => Some(u64::from(cmd.mit_vel_rad_s.to_bits())),
                (0x4002, 0) => Some(u64::from(cmd.mit_torque_nm.to_bits())),
                (0x4003, 0) => Some(u64::from(cmd.mit_kp.to_bits())),
                (0x4004, 0) => Some(u64::from(cmd.mit_kd.to_bits())),
                _ => None,
            };
            if let Some(val) = raw {
                write_bits_u64(buf, slot.bit_offset, slot.bit_length, val);
            }
        }
    }

    pub(super) fn decode_tx(&self, data: &[u8], info: &TchlDeviceInfo) -> Option<TchlTxDecoded> {
        if data.len() < self.tx_bytes {
            return None;
        }
        let mut out = TchlTxDecoded::default();
        let mut raw_pos_6064: Option<i32> = None;
        let mut raw_vel_606c: Option<i32> = None;
        let mut raw_trq_6077: Option<i16> = None;
        let mut raw_pos_4007: Option<f64> = None;
        let mut raw_vel_4008: Option<f64> = None;
        let mut load_3c1a: Option<f64> = None;
        let mut load_303a: Option<f64> = None;
        let mut cur_300c: Option<f64> = None;
        let mut vbus_6079: Option<f64> = None;
        let mut vbus_300b: Option<f64> = None;
        let mut mot_temp_3009: Option<f64> = None;
        let mut mot_temp_3008: Option<f64> = None;
        let mut has_status = false;

        for slot in &self.tx_slots {
            match (slot.index, slot.subindex) {
                (0x6041, 0) => {
                    if let Some(v) = read_bits_u64(data, slot.bit_offset, slot.bit_length) {
                        out.statusword = v as u16;
                        has_status = true;
                    }
                }
                (0x6061, 0) => {
                    if let Some(v) = read_bits_i64(data, slot.bit_offset, slot.bit_length) {
                        out.mode_display = v as i8;
                    }
                }
                (0x603F, 0) => {
                    if let Some(v) = read_bits_u64(data, slot.bit_offset, slot.bit_length) {
                        out.error_code = v as u16;
                    }
                }
                (0x6064, 0) => {
                    if let Some(v) = read_bits_i64(data, slot.bit_offset, slot.bit_length) {
                        raw_pos_6064 = Some(v as i32);
                    }
                }
                (0x606C, 0) => {
                    if let Some(v) = read_bits_i64(data, slot.bit_offset, slot.bit_length) {
                        raw_vel_606c = Some(v as i32);
                    }
                }
                (0x6077, 0) => {
                    if let Some(v) = read_bits_i64(data, slot.bit_offset, slot.bit_length) {
                        raw_trq_6077 = Some(v as i16);
                    }
                }
                (0x4007, 0) => {
                    if let Some(v) = read_bits_f32(data, slot.bit_offset, slot.bit_length)
                        && v.is_finite()
                    {
                        raw_pos_4007 = Some(f64::from(v));
                    }
                }
                (0x4008, 0) => {
                    if let Some(v) = read_bits_f32(data, slot.bit_offset, slot.bit_length)
                        && v.is_finite()
                    {
                        raw_vel_4008 = Some(f64::from(v));
                    }
                }
                (0x3C1A, 0) => {
                    if let Some(v) = read_bits_f32(data, slot.bit_offset, slot.bit_length)
                        && v.is_finite()
                    {
                        load_3c1a = Some(f64::from(v));
                    }
                }
                (0x303A, 0) => {
                    if let Some(v) = read_bits_i64(data, slot.bit_offset, slot.bit_length) {
                        load_303a = Some(v as f64 * 0.01);
                    }
                }
                (0x300C, 0) => {
                    if let Some(v) = read_bits_i64(data, slot.bit_offset, slot.bit_length) {
                        cur_300c = Some(v as f64 * info.current_scale);
                    }
                }
                (0x6079, 0) => {
                    if let Some(v) = read_bits_u64(data, slot.bit_offset, slot.bit_length) {
                        vbus_6079 = Some(v as f64 * 0.001);
                    }
                }
                (0x300B, 0) => {
                    if let Some(v) = read_bits_u64(data, slot.bit_offset, slot.bit_length) {
                        vbus_300b = Some(v as f64 * info.vbus_scale);
                    }
                }
                (0x300F, 0) => {
                    if let Some(v) = read_bits_u64(data, slot.bit_offset, slot.bit_length) {
                        out.inverter_temp_c = Some(v as f64 * info.temp_inv_scale);
                    }
                }
                (0x3009, 0) => {
                    if let Some(v) = read_bits_i64(data, slot.bit_offset, slot.bit_length) {
                        mot_temp_3009 = Some(v as f64 * info.temp_mot_scale);
                    }
                }
                (0x3008, 0) => {
                    if let Some(v) = read_bits_i64(data, slot.bit_offset, slot.bit_length) {
                        mot_temp_3008 = Some(v as f64 * info.temp_mot_scale);
                    }
                }
                _ => {}
            }
        }
        if !has_status {
            return None;
        }
        let cpr_out = info.counts_per_output_rad();
        let cpr_mot = info.counts_per_motor_rad();
        let ratio = f64::from(info.gear_ratio.max(1));

        out.output_position_rad =
            raw_pos_4007.or_else(|| raw_pos_6064.map(|c| f64::from(c) / cpr_out));
        out.output_velocity_rad_s =
            raw_vel_4008.or_else(|| raw_vel_606c.map(|c| f64::from(c) / cpr_out));
        out.motor_position_rad = raw_pos_6064
            .map(|c| f64::from(c) / cpr_mot)
            .or_else(|| out.output_position_rad.map(|p| p * ratio));
        out.motor_velocity_rpm = out.output_velocity_rad_s.map(|w| w * ratio * (60.0 / TAU));
        out.em_torque_nm = raw_trq_6077.map(|p| info.permille_to_output_torque_nm(p));
        out.load_torque_nm = load_3c1a.or(load_303a);
        out.phase_current_rms_a =
            cur_300c.or_else(|| raw_trq_6077.map(|p| info.permille_to_phase_current_rms_a(p)));
        out.bus_voltage_v = vbus_6079.or(vbus_300b);
        out.motor_temp_c = mot_temp_3009.or(mot_temp_3008);
        Some(out)
    }
}

fn build_slots(raw: &[u32]) -> (Vec<TchlPdoSlot>, usize) {
    let mut slots = Vec::with_capacity(raw.len());
    let mut bit_offset = 0usize;
    for &entry in raw {
        let index = (entry >> 16) as u16;
        let subindex = ((entry >> 8) & 0xFF) as u8;
        let bit_length = (entry & 0xFF) as usize;
        if bit_length == 0 {
            continue;
        }
        slots.push(TchlPdoSlot {
            index,
            subindex,
            bit_offset,
            bit_length,
        });
        bit_offset += bit_length;
    }
    (slots, bit_offset)
}

fn sdo_write_count(
    master: &mut ethercat::Master,
    slave: u16,
    index: u16,
    count: u8,
) -> Result<(), String> {
    master
        .sdo_write(slave, index, 0, &[count])
        .or_else(|_| master.sdo_write(slave, index, 0, &u16::from(count).to_le_bytes()))
}

fn sdo_object_exists(master: &mut ethercat::Master, slave: u16, pdo_entry: u32) -> bool {
    let idx = (pdo_entry >> 16) as u16;
    let sub = ((pdo_entry >> 8) & 0xFF) as u8;
    let min_bytes = ((pdo_entry & 0xFF) as usize).div_ceil(8);
    master
        .sdo_read(slave, idx, sub)
        .is_ok_and(|bytes| bytes.len() >= min_bytes.max(1))
}

fn configure_rx_pdo(
    master: &mut ethercat::Master,
    slave: u16,
    info: &TchlDeviceInfo,
    mit_mode: bool,
) -> Result<(), String> {
    let pdo_idx = RX_PDO_DEFAULT_INDEX;
    sdo_write_count(master, slave, RX_PDO_ASSIGN_INDEX, 0)?;
    sdo_write_count(master, slave, pdo_idx, 0)?;
    let mut mapped = 0u8;
    if mit_mode {
        let mit_entries: &[u32] = &[
            0x6040_0010,
            0x6060_0008,
            0x4000_0020,
            0x4001_0020,
            0x4002_0020,
            0x4003_0020,
            0x4004_0020,
        ];
        for &entry in mit_entries {
            master.sdo_write(slave, pdo_idx, mapped + 1, &entry.to_le_bytes())?;
            mapped += 1;
        }
    } else {
        let required: &[u32] = &[
            0x6040_0010,
            0x6060_0008,
            0x607A_0020,
            0x60FF_0020,
            0x6071_0010,
        ];
        for &entry in required {
            master.sdo_write(slave, pdo_idx, mapped + 1, &entry.to_le_bytes())?;
            mapped += 1;
        }
        let mut optional = vec![0x60B1_0020u32, 0x60B2_0010u32];
        if info.torque_sensor_enabled {
            optional.push(0x3C18_0020u32);
        }
        for entry in optional {
            if usize::from(mapped) >= MAX_PDO_ENTRIES {
                break;
            }
            if sdo_object_exists(master, slave, entry)
                && master
                    .sdo_write(slave, pdo_idx, mapped + 1, &entry.to_le_bytes())
                    .is_ok()
            {
                mapped += 1;
            }
        }
    }
    sdo_write_count(master, slave, pdo_idx, mapped)?;
    master.sdo_write(slave, RX_PDO_ASSIGN_INDEX, 1, &pdo_idx.to_le_bytes())?;
    sdo_write_count(master, slave, RX_PDO_ASSIGN_INDEX, 1)
}

fn configure_tx_pdo(
    master: &mut ethercat::Master,
    slave: u16,
    info: &TchlDeviceInfo,
    use_mit_tx_float: bool,
) -> Result<(), String> {
    let pdo_idx = TX_PDO_DEFAULT_INDEX;
    sdo_write_count(master, slave, TX_PDO_ASSIGN_INDEX, 0)?;
    sdo_write_count(master, slave, pdo_idx, 0)?;
    let mut mapped = 0u8;
    let try_group = |master: &mut ethercat::Master, mapped: &mut u8, candidates: &[u32]| -> bool {
        if usize::from(*mapped) >= MAX_PDO_ENTRIES {
            return false;
        }
        for &entry in candidates {
            if sdo_object_exists(master, slave, entry)
                && master
                    .sdo_write(slave, pdo_idx, *mapped + 1, &entry.to_le_bytes())
                    .is_ok()
            {
                *mapped += 1;
                return true;
            }
        }
        false
    };
    for &entry in &[0x6041_0010u32, 0x6061_0008, 0x603F_0010] {
        master.sdo_write(slave, pdo_idx, mapped + 1, &entry.to_le_bytes())?;
        mapped += 1;
    }
    if use_mit_tx_float && info.has_mit_tx_4007 {
        try_group(master, &mut mapped, &[0x4007_0020, 0x6064_0020]);
    } else {
        try_group(master, &mut mapped, &[0x6064_0020]);
    }
    if use_mit_tx_float && info.has_mit_tx_4008 {
        try_group(master, &mut mapped, &[0x4008_0020, 0x606C_0020]);
    } else {
        try_group(master, &mut mapped, &[0x606C_0020]);
    }
    try_group(master, &mut mapped, &[0x6077_0010]);
    if info.torque_sensor_enabled {
        try_group(
            master,
            &mut mapped,
            &[0x3C1A_0020, 0x303A_0020, 0x300C_0010],
        );
    } else {
        try_group(master, &mut mapped, &[0x300C_0010]);
    }
    try_group(master, &mut mapped, &[0x6079_0020, 0x300B_0010]);
    try_group(master, &mut mapped, &[0x300F_0010]);
    try_group(master, &mut mapped, &[0x3009_0010, 0x3008_0010]);
    sdo_write_count(master, slave, pdo_idx, mapped)?;
    master.sdo_write(slave, TX_PDO_ASSIGN_INDEX, 1, &pdo_idx.to_le_bytes())?;
    sdo_write_count(master, slave, TX_PDO_ASSIGN_INDEX, 1)
}

fn readback_pdo_entries(
    master: &mut ethercat::Master,
    slave: u16,
    assign_index: u16,
) -> Result<Vec<u32>, String> {
    let count_bytes = master.sdo_read(slave, assign_index, 0)?;
    let count = usize::from(*count_bytes.first().ok_or("PDO 分配表为空")?);
    if count == 0 || count > 16 {
        return Err(format!(
            "PDO 分配表 0x{assign_index:04X} 条目数无效 ({count})"
        ));
    }
    let mut entries = Vec::new();
    for i in 1..=count {
        let pdo_bytes = master.sdo_read(slave, assign_index, i as u8)?;
        let pdo_idx = u16::from_le_bytes(
            pdo_bytes
                .get(..2)
                .ok_or("PDO 分配表不完整")?
                .try_into()
                .unwrap(),
        );
        let map_count_bytes = master.sdo_read(slave, pdo_idx, 0)?;
        let map_count = usize::from(*map_count_bytes.first().ok_or("PDO 映射表为空")?);
        if map_count > 32 {
            return Err(format!(
                "PDO 映射表 0x{pdo_idx:04X} 条目数超限 ({map_count})"
            ));
        }
        for sub in 1..=map_count {
            let raw_bytes = master.sdo_read(slave, pdo_idx, sub as u8)?;
            let val = u32::from_le_bytes(
                raw_bytes
                    .get(..4)
                    .ok_or("PDO 映射项长度不足")?
                    .try_into()
                    .unwrap(),
            );
            entries.push(val);
        }
    }
    Ok(entries)
}

pub(super) fn read_bits_u64(data: &[u8], bit_offset: usize, bit_length: usize) -> Option<u64> {
    if bit_length == 0
        || bit_length > 64
        || bit_offset
            .checked_add(bit_length)
            .is_none_or(|end| end > data.len() * 8)
    {
        return None;
    }
    if bit_offset.is_multiple_of(8) && bit_length.is_multiple_of(8) {
        let start = bit_offset / 8;
        let len = bit_length / 8;
        let mut raw = [0u8; 8];
        raw[..len].copy_from_slice(&data[start..start + len]);
        return Some(u64::from_le_bytes(raw));
    }
    let mut out = 0u64;
    for i in 0..bit_length {
        let bit = bit_offset + i;
        out |= u64::from((data[bit / 8] >> (bit % 8)) & 1) << i;
    }
    Some(out)
}

pub(super) fn read_bits_i64(data: &[u8], bit_offset: usize, bit_length: usize) -> Option<i64> {
    let raw = read_bits_u64(data, bit_offset, bit_length)?;
    let shift = 64 - bit_length;
    Some(((raw << shift) as i64) >> shift)
}

pub(super) fn read_bits_f32(data: &[u8], bit_offset: usize, bit_length: usize) -> Option<f32> {
    if bit_length != 32 {
        return None;
    }
    let raw = read_bits_u64(data, bit_offset, 32)?;
    Some(f32::from_bits(raw as u32))
}

pub(super) fn write_bits_u64(data: &mut [u8], bit_offset: usize, bit_length: usize, val: u64) {
    if bit_length == 0
        || bit_length > 64
        || bit_offset
            .checked_add(bit_length)
            .is_none_or(|end| end > data.len() * 8)
    {
        return;
    }
    if bit_offset.is_multiple_of(8) && bit_length.is_multiple_of(8) {
        let start = bit_offset / 8;
        let len = bit_length / 8;
        let bytes = val.to_le_bytes();
        data[start..start + len].copy_from_slice(&bytes[..len]);
        return;
    }
    for i in 0..bit_length {
        let bit = bit_offset + i;
        let mask = 1u8 << (bit % 8);
        data[bit / 8] = (data[bit / 8] & !mask) | ((((val >> i) & 1) as u8) << (bit % 8));
    }
}

pub(super) fn dc_period_for_hz(sample_hz: f64) -> u32 {
    if sample_hz >= 750.0 {
        1_000
    } else if sample_hz >= 400.0 {
        2_000
    } else {
        3_000
    }
}

pub(super) const SM_WATCHDOG_TIMEOUT_MS: u32 = 500;

fn try_start_tchl_op(
    master: &mut ethercat::Master,
    slave: u16,
    init_wire: &[u8],
    sample_hz: f64,
    use_dc: bool,
) -> Result<(bool, u32), String> {
    if let Some(delay) = read_sdo_u16(master, slave, 0x3708, 0)
        && delay < 10
    {
        let _ = master.sdo_write(slave, 0x3708, 0, &10u16.to_le_bytes());
    }
    let period_us = dc_period_for_hz(sample_hz);
    let _ = master.set_watchdog(slave, SM_WATCHDOG_TIMEOUT_MS);
    if use_dc {
        master.dc(slave, period_us, true)?;
    }
    master.write_outputs(slave, init_wire)?;
    master.safe_op()?;
    master.start()?;
    let cycle = if use_dc { period_us } else { 2_000 };
    let _ = master.exchange_cycle(cycle);
    let _ = master.exchange_cycle(cycle);
    Ok((use_dc, if use_dc { period_us } else { 0 }))
}

pub(super) fn start_with_dc_preference(
    master: &mut ethercat::Master,
    slave: u16,
    init_wire: &[u8],
    sample_hz: f64,
    prefer_dc: bool,
) -> Result<(bool, u32), String> {
    let first_err = match try_start_tchl_op(master, slave, init_wire, sample_hz, prefer_dc) {
        Ok(res) => return Ok(res),
        Err(err) => err,
    };
    master.enter_preop()?;
    master.map()?;
    match try_start_tchl_op(master, slave, init_wire, sample_hz, !prefer_dc) {
        Ok(res) => Ok(res),
        Err(second_err) => Err(if prefer_dc { first_err } else { second_err }),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct TchlSession {
    pub(super) layout: TchlPdoLayout,
    pub(super) mit_mapped: bool,
    pub(super) dc_enabled: bool,
    pub(super) dc_period_us: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum PpEdge {
    #[default]
    Idle,
    Clear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HomingPhase {
    WaitingMethodWrite,
    Enabling,
    Triggering,
    Finishing { started_finish: Instant },
}

#[derive(Clone, Debug)]
pub(super) struct TchlHomingState {
    pub(super) phase: HomingPhase,
    pub(super) prev_mode: i8,
    pub(super) started: Instant,
}

#[derive(Clone, Debug)]
pub(super) struct TchlSdoWorkflow {
    pub(super) wf_id: String,
    pub(super) command: u16,
    pub(super) written: bool,
    pub(super) started: Instant,
    pub(super) last_poll: Instant,
}

pub(super) struct TchlRuntimeState {
    pub(super) info: TchlDeviceInfo,
    pub(super) layout: TchlPdoLayout,
    pub(super) mit_mapped: bool,
    pub(super) mapped_torque_sensor: bool,
    pub(super) dc_enabled: bool,
    pub(super) dc_period_us: u32,
    pub(super) sdo: sdo::TchlSdoState,
    pub(super) mode_options: Vec<Value>,
    pub(super) mode_labels: Map<String, Value>,
    pub(super) motion_catalog: Catalog,
    pub(super) txpdo_entries: Vec<Value>,
    pub(super) rxpdo_entries: Vec<Value>,
    pub(super) host_command_entries: Vec<Value>,
    pub(super) tuning_groups: Vec<Value>,
    pub(super) diagnostic_profile: Value,
    pub(super) scope_profile: Value,
    pub(super) workflows: Vec<Value>,
    pub(super) last_disabled_at: Option<Instant>,
    pub(super) was_enabled: bool,
    pub(super) pp_last_target: Option<i32>,
    pub(super) pp_edge: PpEdge,
    pub(super) homing: Option<TchlHomingState>,
    pub(super) sdo_workflow: Option<TchlSdoWorkflow>,
    pub(super) last_rx: TchlRxCommand,
    pub(super) last_rx_phys: (f64, f64, f64),
    pub(super) metadata_generation: u64,
}

impl TchlRuntimeState {
    pub(super) fn new(
        info: TchlDeviceInfo,
        layout: TchlPdoLayout,
        mit_mapped: bool,
        dc_enabled: bool,
        dc_period_us: u32,
        sdo: sdo::TchlSdoState,
    ) -> Self {
        let mapped_torque_sensor = info.torque_sensor_enabled;
        let mut state = Self {
            info,
            layout,
            mit_mapped,
            mapped_torque_sensor,
            dc_enabled,
            dc_period_us,
            sdo,
            mode_options: Vec::new(),
            mode_labels: Map::new(),
            motion_catalog: Catalog::from_profile(&crate::profile::DeviceProfile::default()),
            txpdo_entries: Vec::new(),
            rxpdo_entries: Vec::new(),
            host_command_entries: Vec::new(),
            tuning_groups: Vec::new(),
            diagnostic_profile: Value::Null,
            scope_profile: Value::Null,
            workflows: Vec::new(),
            last_disabled_at: None,
            was_enabled: false,
            pp_last_target: None,
            pp_edge: PpEdge::Idle,
            homing: None,
            sdo_workflow: None,
            last_rx: TchlRxCommand::default(),
            last_rx_phys: (0.0, 0.0, 0.0),
            metadata_generation: 0,
        };
        state.rebuild_metadata();
        state
    }

    pub(super) fn rebuild_metadata(&mut self) {
        let has_3c18 = self.layout.has_rx(0x3C18, 0) || self.mit_mapped;
        let (mode_options, mode_labels, motion_catalog) =
            catalog::build_modes(&self.info, has_3c18);
        self.txpdo_entries = catalog::build_txpdo_entries(&self.info, &self.layout, &mode_labels);
        self.rxpdo_entries = catalog::build_rxpdo_entries(self.mit_mapped, &mode_labels);
        self.host_command_entries = catalog::build_host_command_entries(&mode_labels);
        self.tuning_groups = catalog::build_tuning_groups(&self.info);
        self.diagnostic_profile = diagnostics::build_profile(&self.info);
        self.scope_profile =
            catalog::build_scope_profile(&self.info, &self.layout, self.mit_mapped);
        self.workflows = catalog::build_workflows(&self.info);
        self.mode_options = mode_options;
        self.mode_labels = mode_labels;
        self.motion_catalog = motion_catalog;
        self.metadata_generation = self.metadata_generation.wrapping_add(1);
    }

    pub(super) fn brake_cooldown_active(&self, now: Instant) -> bool {
        let cooldown = Duration::from_millis(u64::from(self.info.disable_delay_ms));
        !cooldown.is_zero()
            && self
                .last_disabled_at
                .is_some_and(|t| now.saturating_duration_since(t) < cooldown)
    }

    pub(super) fn observe_enable_transition(&mut self, enabled: bool, now: Instant) {
        if self.was_enabled && !enabled {
            self.last_disabled_at = Some(now);
        }
        self.was_enabled = enabled;
    }

    pub(super) fn step_pp_controlword(
        &mut self,
        base_cw: u16,
        statusword: u16,
        mode: i8,
        target_counts: i32,
        external_raise: bool,
    ) -> u16 {
        let enabled_pp = mode == 1 && base_cw == 15 && (statusword & 0x006F) == 0x27;
        if !enabled_pp {
            self.pp_last_target = None;
            self.pp_edge = PpEdge::Idle;
            return base_cw;
        }
        if external_raise {
            self.pp_last_target = Some(target_counts);
            self.pp_edge = PpEdge::Clear;
            return base_cw | 0x30;
        }
        match self.pp_edge {
            PpEdge::Clear => {
                self.pp_edge = PpEdge::Idle;
                base_cw
            }
            PpEdge::Idle => {
                if self.pp_last_target.is_none() {
                    self.pp_last_target = Some(target_counts);
                    base_cw
                } else if self.pp_last_target != Some(target_counts) {
                    self.pp_last_target = Some(target_counts);
                    self.pp_edge = PpEdge::Clear;
                    base_cw | 0x30
                } else {
                    base_cw
                }
            }
        }
    }
}
