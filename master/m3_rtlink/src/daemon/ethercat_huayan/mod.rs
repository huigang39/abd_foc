pub(super) mod catalog;
pub(super) mod diagnostics;
pub(super) mod sdo;
#[cfg(test)]
mod tests;

use crate::daemon::motion::catalog::Catalog;
use crate::ethercat;
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::f64::consts::TAU;
use std::time::Instant;

pub(super) const HUAYAN_TI_VENDOR_ID: u32 = 0x0000_001A;
pub(super) const HUAYAN_ELFIN_V2_PRODUCT_CODE: u32 = 0x5044_0200;
pub(super) const MOTOR_CPR: f64 = 131_072.0;
pub(super) const VELOCITY_RPM_FACTOR: f64 = 0.34346;
pub(super) const VEL_FF_FACTOR: f64 = 0.003_166_956;
pub(super) const HOMING_METHOD_INDEX: u16 = 0x6098;
pub(super) const HOMING_METHOD_CURRENT_POS: i8 = 35;
pub(super) const HOME_OFFSET_INDEX: u16 = 0x607C;
pub(super) const SAVE_PARAMS_INDEX: u16 = 0x1010;
pub(super) const SAVE_PARAMS_SUBINDEX: u8 = 1;
pub(super) const SAVE_PARAMS_SIGNATURE: u32 = 0x6576_6173;
pub(super) const SM_WATCHDOG_TIMEOUT_MS: u32 = 500;

const RX_PDO_ASSIGN_INDEX: u16 = 0x1C12;
const TX_PDO_ASSIGN_INDEX: u16 = 0x1C13;
const RX_PDO_DEFAULT_INDEX: u16 = 0x1600;
const TX_PDO_DEFAULT_INDEX: u16 = 0x1A00;
const PROTOCOL_MAGIC_ABDFOC: u32 = 0x4142_4431;

pub(super) const DEFAULT_RX_ENTRIES: &[u32] = &[
    0x6040_0010,
    0x6060_0008,
    0x0000_0008,
    0x607A_0020,
    0x6071_0010,
    0x3097_0010,
    0x3001_0020,
    0x3002_0020,
    0x3003_0020,
    0x3004_0020,
    0x3005_0020,
];

pub(super) const DEFAULT_TX_ENTRIES: &[u32] = &[
    0x6041_0010,
    0x6077_0010,
    0x6064_0020,
    0x606C_0020,
    0x603F_0010,
    0x6061_0008,
    0x0000_0008,
    0x3154_0010,
    0x2001_0010,
    0x6164_0020,
    0x2003_0020,
    0x2000_0020,
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct HuayanModelSpec {
    pub(super) id: u8,
    pub(super) code: &'static str,
    pub(super) label: &'static str,
    pub(super) torque_constant: f64,
    pub(super) current_scale: f64,
    pub(super) gear_ratio: f64,
    pub(super) rated_rpm: f64,
    pub(super) torque_span_nm: f64,
}

pub(super) const MODELS: &[HuayanModelSpec] = &[
    HuayanModelSpec {
        id: 1,
        code: "HUAYAN_14",
        label: "华沿 14 轴",
        torque_constant: 0.097,
        current_scale: 722.4,
        gear_ratio: 100.0,
        rated_rpm: 3000.0,
        torque_span_nm: 30.0,
    },
    HuayanModelSpec {
        id: 2,
        code: "HUAYAN_17",
        label: "华沿 17 轴",
        torque_constant: 0.108,
        current_scale: 722.4,
        gear_ratio: 100.0,
        rated_rpm: 3000.0,
        torque_span_nm: 60.0,
    },
    HuayanModelSpec {
        id: 3,
        code: "HUAYAN_20",
        label: "华沿 20 轴",
        torque_constant: 0.108,
        current_scale: 240.8,
        gear_ratio: 100.0,
        rated_rpm: 3000.0,
        torque_span_nm: 120.0,
    },
    HuayanModelSpec {
        id: 4,
        code: "HUAYAN_25",
        label: "华沿 25 轴",
        torque_constant: 0.110,
        current_scale: 240.8,
        gear_ratio: 100.0,
        rated_rpm: 2500.0,
        torque_span_nm: 200.0,
    },
];

pub(super) fn model_by_id(id: u8) -> Option<&'static HuayanModelSpec> {
    MODELS.iter().find(|m| m.id == id)
}

pub(super) fn match_preset_id(gear_ratio: f64, torque_constant: f64, current_scale: f64) -> u8 {
    MODELS
        .iter()
        .find(|m| {
            (m.gear_ratio - gear_ratio).abs() < 1e-3
                && (m.torque_constant - torque_constant).abs() < 5e-4
                && (m.current_scale - current_scale).abs() < 0.05
        })
        .map_or(0, |m| m.id)
}

#[derive(Clone, Copy, Debug)]
pub(in crate::daemon) struct HuayanScalingConfig {
    pub(in crate::daemon) model_preset: u8,
    pub(in crate::daemon) gear_ratio: f64,
    pub(in crate::daemon) torque_constant: f64,
    pub(in crate::daemon) current_scale: f64,
}

impl Default for HuayanScalingConfig {
    fn default() -> Self {
        Self {
            model_preset: 2,
            gear_ratio: 100.0,
            torque_constant: 0.108,
            current_scale: 722.4,
        }
    }
}

pub(super) fn is_huayan_name(name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.contains("华沿") || trimmed.contains("大族") {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower.contains("hans robot")
        || lower.contains("hans_robot")
        || lower.contains("hansrobot")
        || lower.contains("han's robot")
        || lower.contains("huayan")
        || lower.contains("elfin")
}

pub(in crate::daemon) fn is_huayan_slave_info(slave: &ethercat::Slave) -> bool {
    (slave.vendor == HUAYAN_TI_VENDOR_ID && slave.product == HUAYAN_ELFIN_V2_PRODUCT_CODE)
        || is_huayan_name(&slave.name)
}

fn pdo_assign_maps_index(
    master: &mut ethercat::Master,
    slave: u16,
    assign_index: u16,
    target_obj: u16,
) -> bool {
    let Ok(entries) = readback_pdo_entries(master, slave, assign_index) else {
        return false;
    };
    entries
        .into_iter()
        .any(|raw| ((raw >> 16) as u16) == target_obj)
}

pub(in crate::daemon) fn probe_huayan_coe_signature(
    master: &mut ethercat::Master,
    slave: u16,
) -> bool {
    if let Some(dev_name) = read_sdo_string(master, slave, 0x1008, 0)
        && is_huayan_name(&dev_name)
    {
        return true;
    }
    if read_sdo_u32(master, slave, 0x2000, 0) == Some(PROTOCOL_MAGIC_ABDFOC) {
        return false;
    }
    let has_vel_ff = master.sdo_read(slave, 0x3097, 0).is_ok()
        || pdo_assign_maps_index(master, slave, RX_PDO_ASSIGN_INDEX, 0x3097);
    let has_huayan_ext = master.sdo_read(slave, 0x3200, 1).is_ok()
        || master.sdo_read(slave, 0x6164, 0).is_ok()
        || pdo_assign_maps_index(master, slave, TX_PDO_ASSIGN_INDEX, 0x6164);
    has_vel_ff && has_huayan_ext
}

pub(in crate::daemon) fn normalize_huayan_serial(raw: &str) -> Option<String> {
    let trimmed = raw.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return None;
    }
    let mut sanitized: String = trimmed
        .chars()
        .map(|c| if r#"\/:*?"<>|"#.contains(c) { '_' } else { c })
        .collect();
    while sanitized.ends_with('.') {
        sanitized.pop();
    }
    if sanitized.is_empty() {
        return None;
    }
    let candidate = format!("HUAYAN-{sanitized}");
    let truncated: String = candidate.chars().take(64).collect();
    rt_shared::device_sn::normalize(&truncated)
        .ok()
        .flatten()
        .map(str::to_owned)
}

pub(in crate::daemon) fn probe_huayan_uid(
    master: &mut ethercat::Master,
    slave: u16,
    slave_info: &ethercat::Slave,
) -> Option<String> {
    let coe_sn = read_sdo_u32(master, slave, 0x1018, 4).filter(|&v| v != 0 && v != u32::MAX);
    let sii_sn =
        (slave_info.serial != 0 && slave_info.serial != u32::MAX).then_some(slave_info.serial);
    let sn = coe_sn.or(sii_sn);
    match (slave_info.alias, sn) {
        (alias, Some(serial)) if alias != 0 => {
            normalize_huayan_serial(&format!("{alias:04X}-{serial:08X}"))
        }
        (0, Some(serial)) => normalize_huayan_serial(&format!("{serial:08X}")),
        (alias, None) if alias != 0 => normalize_huayan_serial(&format!("ALIAS-{alias}")),
        _ => None,
    }
}

pub(super) fn infer_preset_from_name(name: &str) -> Option<u8> {
    let bytes = name.as_bytes();
    for &(digits, id) in &[(b"14" as &[u8], 1u8), (b"17", 2), (b"20", 3), (b"25", 4)] {
        let mut pos = 0;
        while pos + 2 <= bytes.len() {
            if &bytes[pos..pos + 2] == digits {
                let prev_digit = pos > 0 && bytes[pos - 1].is_ascii_digit();
                let next_digit = pos + 2 < bytes.len() && bytes[pos + 2].is_ascii_digit();
                if !prev_digit && !next_digit {
                    return Some(id);
                }
            }
            pos += 1;
        }
    }
    None
}

#[derive(Clone, Debug)]
pub(super) struct HuayanDeviceInfo {
    pub(super) device_name: String,
    pub(super) serial_number: String,
    pub(super) model_preset: u8,
    pub(super) gear_ratio: f64,
    pub(super) torque_constant: f64,
    pub(super) current_scale: f64,
    pub(super) motor_rated_rpm: f64,
    pub(super) output_torque_span_nm: f64,
    pub(super) max_output_vel_rad_s: f64,
    pub(super) initial_pos_counts: i32,
    pub(super) initial_mode: i8,
}

impl Default for HuayanDeviceInfo {
    fn default() -> Self {
        let mut info = Self {
            device_name: "Hans Robot".into(),
            serial_number: String::new(),
            model_preset: 2,
            gear_ratio: 100.0,
            torque_constant: 0.108,
            current_scale: 722.4,
            motor_rated_rpm: 3000.0,
            output_torque_span_nm: 60.0,
            max_output_vel_rad_s: 3.14,
            initial_pos_counts: 0,
            initial_mode: 8,
        };
        info.recompute_derived();
        info
    }
}

impl HuayanDeviceInfo {
    pub(super) fn recompute_derived(&mut self) {
        let ratio = self.gear_ratio.max(1.0);
        if let Some(spec) = model_by_id(self.model_preset) {
            self.motor_rated_rpm = spec.rated_rpm;
            self.output_torque_span_nm = spec.torque_span_nm * (ratio / spec.gear_ratio.max(1.0));
        } else {
            self.motor_rated_rpm = 3000.0;
            let max_current_a = (32_767.0 / self.current_scale.max(1.0)).clamp(1.0, 200.0);
            self.output_torque_span_nm =
                (max_current_a * 0.35 * self.torque_constant * ratio).clamp(1.0, 500.0);
        }
        self.max_output_vel_rad_s = (self.motor_rated_rpm / ratio) * (TAU / 60.0);
    }

    pub(super) fn scaling_config(&self) -> HuayanScalingConfig {
        HuayanScalingConfig {
            model_preset: self.model_preset,
            gear_ratio: self.gear_ratio,
            torque_constant: self.torque_constant,
            current_scale: self.current_scale,
        }
    }

    pub(super) fn apply_scaling_config(&mut self, cfg: HuayanScalingConfig) {
        self.model_preset = cfg.model_preset;
        self.gear_ratio = cfg.gear_ratio.clamp(1.0, 500.0);
        self.torque_constant = cfg.torque_constant.clamp(0.001, 10.0);
        self.current_scale = cfg.current_scale.clamp(1.0, 100_000.0);
        self.recompute_derived();
    }

    pub(super) fn display_model(&self) -> String {
        let base = model_by_id(self.model_preset).map_or("华沿关节模组", |m| m.label);
        let trimmed = self.device_name.trim();
        if trimmed.is_empty() || trimmed == base {
            base.to_owned()
        } else {
            format!("{base} ({trimmed})")
        }
    }

    pub(super) fn gear_ratio_display(&self) -> String {
        if (self.gear_ratio - self.gear_ratio.round()).abs() < 1e-3 {
            format!("{}:1", self.gear_ratio.round() as u32)
        } else {
            format!("{:.2}:1", self.gear_ratio)
        }
    }

    pub(super) fn counts_per_output_rev(&self) -> f64 {
        MOTOR_CPR * self.gear_ratio.max(1.0)
    }

    pub(super) fn counts_per_output_rad(&self) -> f64 {
        self.counts_per_output_rev() / TAU
    }

    pub(super) fn counts_per_motor_rad(&self) -> f64 {
        MOTOR_CPR / TAU
    }

    pub(super) fn output_rad_to_counts(&self, rad: f64) -> i32 {
        if !rad.is_finite() {
            return 0;
        }
        (rad * self.counts_per_output_rad())
            .round()
            .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
    }

    pub(super) fn raw_vel_to_motor_rpm(&self, raw_606c: i32) -> f64 {
        f64::from(raw_606c) * VELOCITY_RPM_FACTOR
    }

    pub(super) fn raw_vel_to_output_rad_s(&self, raw_606c: i32) -> f64 {
        (self.raw_vel_to_motor_rpm(raw_606c) / self.gear_ratio.max(1.0)) * (TAU / 60.0)
    }

    pub(super) fn vel_rad_s_to_feedforward_counts(&self, vel_rad_s: f64) -> i16 {
        if !vel_rad_s.is_finite() {
            return 0;
        }
        let cmd_vel_deg_s = vel_rad_s.to_degrees();
        let raw = cmd_vel_deg_s * MOTOR_CPR * self.gear_ratio.max(1.0) / 360.0 * VEL_FF_FACTOR;
        raw.round().clamp(f64::from(i16::MIN), f64::from(i16::MAX)) as i16
    }

    pub(super) fn raw_current_to_iq_a(&self, raw_6077: i16) -> f64 {
        f64::from(raw_6077) / self.current_scale.max(1e-6)
    }

    pub(super) fn raw_current_to_output_torque_nm(&self, raw_6077: i16) -> f64 {
        self.raw_current_to_iq_a(raw_6077) * self.torque_constant * self.gear_ratio.max(1.0)
    }

    pub(super) fn output_torque_nm_to_raw_current(&self, torque_nm: f64) -> i16 {
        if !torque_nm.is_finite() {
            return 0;
        }
        let denom = (self.torque_constant * self.gear_ratio.max(1.0)).max(1e-6);
        ((torque_nm / denom) * self.current_scale)
            .round()
            .clamp(f64::from(i16::MIN), f64::from(i16::MAX)) as i16
    }

    pub(super) fn apply_virtual_sdo(&mut self, id: &str, value: f64) -> Result<String, String> {
        if !value.is_finite() {
            return Err("参数须为有效数值".into());
        }
        match id {
            "huayan.model" => {
                if value.fract() != 0.0 || !(0.0..=4.0).contains(&value) {
                    return Err("关节型号预设无效".into());
                }
                let preset = value as u8;
                if let Some(spec) = model_by_id(preset) {
                    self.model_preset = spec.id;
                    self.gear_ratio = spec.gear_ratio;
                    self.torque_constant = spec.torque_constant;
                    self.current_scale = spec.current_scale;
                    self.recompute_derived();
                    Ok(format!(
                        "已切换华沿关节型号预设为 {} (Kt={}, Scale={}, 减速比 {})",
                        spec.label,
                        spec.torque_constant,
                        spec.current_scale,
                        self.gear_ratio_display()
                    ))
                } else {
                    self.model_preset = 0;
                    self.recompute_derived();
                    Ok("已切换为华沿关节自定义换算参数".into())
                }
            }
            "huayan.gear_ratio" => {
                if !(1.0..=500.0).contains(&value) {
                    return Err("减速机减速比超出范围 [1, 500]".into());
                }
                self.gear_ratio = (value * 10_000.0).round() / 10_000.0;
                self.model_preset =
                    match_preset_id(self.gear_ratio, self.torque_constant, self.current_scale);
                self.recompute_derived();
                Ok(format!("已更新华沿减速机减速比为 {}", self.gear_ratio))
            }
            "huayan.torque_constant" => {
                if !(0.001..=10.0).contains(&value) {
                    return Err("电机力矩常数 Kt 超出范围 [0.001, 10]".into());
                }
                self.torque_constant = (value * 10_000.0).round() / 10_000.0;
                self.model_preset =
                    match_preset_id(self.gear_ratio, self.torque_constant, self.current_scale);
                self.recompute_derived();
                Ok(format!(
                    "已更新华沿电机力矩常数 Kt = {} N·m/A",
                    self.torque_constant
                ))
            }
            "huayan.current_scale" => {
                if !(1.0..=100_000.0).contains(&value) {
                    return Err("电流 PDO 比例 Scale 超出范围 [1, 100000]".into());
                }
                self.current_scale = (value * 10_000.0).round() / 10_000.0;
                self.model_preset =
                    match_preset_id(self.gear_ratio, self.torque_constant, self.current_scale);
                self.recompute_derived();
                Ok(format!(
                    "已更新华沿电流 PDO 比例 Scale = {} count/A",
                    self.current_scale
                ))
            }
            _ => Err(format!("未知华沿换算参数: {id}")),
        }
    }

    pub(super) fn probe(
        master: &mut ethercat::Master,
        slave: u16,
        slave_info: &ethercat::Slave,
        saved_scaling: Option<HuayanScalingConfig>,
    ) -> Self {
        let device_name = read_sdo_string(master, slave, 0x1008, 0)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                let trimmed = slave_info.name.trim();
                if trimmed.is_empty() {
                    "Hans Robot".to_owned()
                } else {
                    trimmed.to_owned()
                }
            });
        let serial_number = probe_huayan_uid(master, slave, slave_info)
            .and_then(|u| u.strip_prefix("HUAYAN-").map(str::to_owned))
            .unwrap_or_default();
        let initial_pos_counts = read_sdo_i32(master, slave, 0x6064, 0).unwrap_or(0);
        let raw_mode = read_sdo_i8(master, slave, 0x6061, 0)
            .or_else(|| read_sdo_i8(master, slave, 0x6060, 0))
            .unwrap_or(8);
        let initial_mode = match raw_mode {
            8 | 10 | 11 => raw_mode,
            _ => 8,
        };

        let mut info = Self {
            device_name: device_name.clone(),
            serial_number,
            initial_pos_counts,
            initial_mode,
            ..Default::default()
        };

        if let Some(cfg) = saved_scaling {
            info.apply_scaling_config(cfg);
        } else if let Some(inferred_id) = infer_preset_from_name(&device_name)
            && let Some(spec) = model_by_id(inferred_id)
        {
            info.model_preset = spec.id;
            info.gear_ratio = spec.gear_ratio;
            info.torque_constant = spec.torque_constant;
            info.current_scale = spec.current_scale;
        }
        if saved_scaling.is_none()
            && let (Some(num), Some(den)) = (
                read_sdo_u32(master, slave, 0x6091, 1).filter(|&v| v > 0),
                read_sdo_u32(master, slave, 0x6091, 2).filter(|&v| v > 0),
            )
        {
            let ratio = f64::from(num) / f64::from(den);
            if (2.0..=500.0).contains(&ratio) {
                info.gear_ratio = ratio;
                info.model_preset =
                    match_preset_id(info.gear_ratio, info.torque_constant, info.current_scale);
            }
        }
        info.recompute_derived();
        info
    }
}

fn read_sdo_string(
    master: &mut ethercat::Master,
    slave: u16,
    index: u16,
    sub: u8,
) -> Option<String> {
    let bytes = master.sdo_read(slave, index, sub).ok()?;
    let end = bytes
        .iter()
        .position(|&b| b == 0 || b == 0xFF)
        .unwrap_or(bytes.len());
    let text = String::from_utf8_lossy(&bytes[..end]).trim().to_owned();
    (!text.is_empty()).then_some(text)
}

fn read_sdo_u32(master: &mut ethercat::Master, slave: u16, index: u16, sub: u8) -> Option<u32> {
    let bytes = master.sdo_read(slave, index, sub).ok()?;
    Some(u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?))
}

pub(super) fn read_sdo_i32(
    master: &mut ethercat::Master,
    slave: u16,
    index: u16,
    sub: u8,
) -> Option<i32> {
    let bytes = master.sdo_read(slave, index, sub).ok()?;
    Some(i32::from_le_bytes(bytes.get(..4)?.try_into().ok()?))
}

pub(super) fn read_sdo_i8(
    master: &mut ethercat::Master,
    slave: u16,
    index: u16,
    sub: u8,
) -> Option<i8> {
    let bytes = master.sdo_read(slave, index, sub).ok()?;
    bytes.first().map(|&b| b as i8)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct HuayanPdoSlot {
    pub(super) index: u16,
    pub(super) subindex: u8,
    pub(super) bit_offset: usize,
    pub(super) bit_length: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct HuayanPdoLayout {
    pub(super) rx_slots: Vec<HuayanPdoSlot>,
    pub(super) tx_slots: Vec<HuayanPdoSlot>,
    pub(super) rx_bits: usize,
    pub(super) tx_bits: usize,
    pub(super) rx_bytes: usize,
    pub(super) tx_bytes: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct HuayanRxCommand {
    pub(super) controlword: u16,
    pub(super) mode: i8,
    pub(super) target_pos_counts: i32,
    pub(super) target_torque_counts: i16,
    pub(super) vel_ff_counts: i16,
    pub(super) target_joint_torque_raw: i32,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct HuayanTxDecoded {
    pub(super) statusword: u16,
    pub(super) mode_display: i8,
    pub(super) error_code: u16,
    pub(super) raw_position_counts: Option<i32>,
    pub(super) raw_velocity_counts: Option<i32>,
    pub(super) raw_torque_counts: Option<i16>,
    pub(super) accelerometer_raw: Option<i16>,
    pub(super) multi_position_counts: Option<i32>,
    pub(super) joint_torque_raw: Option<i32>,
    pub(super) output_position_rad: Option<f64>,
    pub(super) output_velocity_rad_s: Option<f64>,
    pub(super) motor_position_rad: Option<f64>,
    pub(super) motor_velocity_rpm: Option<f64>,
    pub(super) em_torque_nm: Option<f64>,
    pub(super) iq_a: Option<f64>,
}

impl HuayanPdoLayout {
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

    pub(super) fn default_v1_1_9() -> Self {
        Self::from_entries(DEFAULT_RX_ENTRIES, DEFAULT_TX_ENTRIES)
    }

    pub(super) fn default_with_wire_sizes(rx_bytes: usize, tx_bytes: usize) -> Self {
        let mut layout = Self::default_v1_1_9();
        layout.rx_bytes = rx_bytes.max(layout.rx_bytes);
        layout.tx_bytes = tx_bytes.max(layout.tx_bytes);
        layout.rx_bits = layout.rx_bytes * 8;
        layout.tx_bits = layout.tx_bytes * 8;
        layout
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

    pub(super) fn configure_and_map(
        master: &mut ethercat::Master,
        slave: u16,
    ) -> Result<Self, String> {
        let _ = try_assign_single_pdo(master, slave, RX_PDO_ASSIGN_INDEX, RX_PDO_DEFAULT_INDEX);
        let _ = try_assign_single_pdo(master, slave, TX_PDO_ASSIGN_INDEX, TX_PDO_DEFAULT_INDEX);
        let rx_read = readback_pdo_entries(master, slave, RX_PDO_ASSIGN_INDEX).ok();
        let tx_read = readback_pdo_entries(master, slave, TX_PDO_ASSIGN_INDEX).ok();

        master.map()?;
        let Some(mapped) = master.slaves.iter().find(|s| s.position == slave) else {
            return Err("华沿关节模组 EtherCAT 从站映射后丢失".into());
        };
        let out_bytes = mapped.output_bits.div_ceil(8);
        let in_bytes = mapped.input_bits.div_ceil(8);

        if let (Some(rx_raw), Some(tx_raw)) = (rx_read, tx_read) {
            let layout = Self::from_entries(&rx_raw, &tx_raw);
            if layout.rx_bytes == out_bytes
                && layout.tx_bytes == in_bytes
                && layout.has_rx(0x6040, 0)
                && layout.has_tx(0x6041, 0)
            {
                return Ok(layout);
            }
        }

        if out_bytes >= 32 && in_bytes >= 32 {
            return Ok(Self::default_with_wire_sizes(out_bytes, in_bytes));
        }

        Err(format!(
            "华沿关节模组 PDO 长度不匹配 (映射 Rx {out_bytes}B / Tx {in_bytes}B, 预期 >= 32B / 32B)"
        ))
    }

    pub(super) fn pack_rx(&self, cmd: &HuayanRxCommand) -> Vec<u8> {
        let mut buf = vec![0u8; self.rx_bytes];
        self.encode_rx_slots(cmd, &mut buf);
        buf
    }

    pub(super) fn pack_rx_into<'a>(
        &self,
        cmd: &HuayanRxCommand,
        scratch: &'a mut [u8; 64],
    ) -> &'a [u8] {
        debug_assert!(self.rx_bytes <= scratch.len());
        let len = self.rx_bytes.min(scratch.len());
        let slice = &mut scratch[..len];
        slice.fill(0);
        self.encode_rx_slots(cmd, slice);
        slice
    }

    fn encode_rx_slots(&self, cmd: &HuayanRxCommand, buf: &mut [u8]) {
        let mut seen = HashSet::new();
        for slot in &self.rx_slots {
            if slot.index == 0 || !seen.insert((slot.index, slot.subindex)) {
                continue;
            }
            let raw: Option<u64> = match (slot.index, slot.subindex) {
                (0x6040, 0) => Some(u64::from(cmd.controlword)),
                (0x6060, 0) => Some(u64::from(cmd.mode as u8)),
                (0x607A, 0) => Some(u64::from(cmd.target_pos_counts as u32)),
                (0x6071, 0) => Some(u64::from(cmd.target_torque_counts as u16)),
                (0x3097, 0) => Some(u64::from(cmd.vel_ff_counts as u16)),
                (0x3001, 0) => Some(u64::from(cmd.target_joint_torque_raw as u32)),
                _ => None,
            };
            if let Some(val) = raw {
                write_bits_u64(buf, slot.bit_offset, slot.bit_length, val);
            }
        }
    }

    pub(super) fn decode_tx(
        &self,
        data: &[u8],
        info: &HuayanDeviceInfo,
    ) -> Option<HuayanTxDecoded> {
        if data.len() < self.tx_bytes {
            return None;
        }
        let mut out = HuayanTxDecoded::default();
        let mut has_status = false;
        let mut seen = HashSet::new();

        for slot in &self.tx_slots {
            if slot.index == 0 || !seen.insert((slot.index, slot.subindex)) {
                continue;
            }
            match (slot.index, slot.subindex) {
                (0x6041, 0) => {
                    if let Some(v) = read_bits_u64(data, slot.bit_offset, slot.bit_length) {
                        out.statusword = v as u16;
                        has_status = true;
                    }
                }
                (0x6077, 0) => {
                    if let Some(v) = read_bits_i64(data, slot.bit_offset, slot.bit_length) {
                        out.raw_torque_counts = Some(v as i16);
                    }
                }
                (0x6064, 0) => {
                    if let Some(v) = read_bits_i64(data, slot.bit_offset, slot.bit_length) {
                        out.raw_position_counts = Some(v as i32);
                    }
                }
                (0x606C, 0) => {
                    if let Some(v) = read_bits_i64(data, slot.bit_offset, slot.bit_length) {
                        out.raw_velocity_counts = Some(v as i32);
                    }
                }
                (0x603F, 0) => {
                    if let Some(v) = read_bits_u64(data, slot.bit_offset, slot.bit_length) {
                        out.error_code = v as u16;
                    }
                }
                (0x6061, 0) => {
                    if let Some(v) = read_bits_i64(data, slot.bit_offset, slot.bit_length) {
                        out.mode_display = v as i8;
                    }
                }
                (0x3154, 0) => {
                    if let Some(v) = read_bits_i64(data, slot.bit_offset, slot.bit_length) {
                        out.accelerometer_raw = Some(v as i16);
                    }
                }
                (0x6164, 0) => {
                    if let Some(v) = read_bits_i64(data, slot.bit_offset, slot.bit_length) {
                        out.multi_position_counts = Some(v as i32);
                    }
                }
                (0x2003, 0) => {
                    if let Some(v) = read_bits_i64(data, slot.bit_offset, slot.bit_length) {
                        out.joint_torque_raw = Some(v as i32);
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

        out.output_position_rad = out.raw_position_counts.map(|c| f64::from(c) / cpr_out);
        out.motor_position_rad = out.raw_position_counts.map(|c| f64::from(c) / cpr_mot);
        out.motor_velocity_rpm = out
            .raw_velocity_counts
            .map(|c| info.raw_vel_to_motor_rpm(c));
        out.output_velocity_rad_s = out
            .raw_velocity_counts
            .map(|c| info.raw_vel_to_output_rad_s(c));
        out.iq_a = out.raw_torque_counts.map(|c| info.raw_current_to_iq_a(c));
        out.em_torque_nm = out
            .raw_torque_counts
            .map(|c| info.raw_current_to_output_torque_nm(c));
        Some(out)
    }
}

fn build_slots(raw: &[u32]) -> (Vec<HuayanPdoSlot>, usize) {
    let mut slots = Vec::with_capacity(raw.len());
    let mut bit_offset = 0usize;
    for &entry in raw {
        let index = (entry >> 16) as u16;
        let subindex = ((entry >> 8) & 0xFF) as u8;
        let bit_length = (entry & 0xFF) as usize;
        if bit_length == 0 {
            continue;
        }
        slots.push(HuayanPdoSlot {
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

fn try_assign_single_pdo(
    master: &mut ethercat::Master,
    slave: u16,
    assign_index: u16,
    pdo_index: u16,
) -> Result<(), String> {
    sdo_write_count(master, slave, assign_index, 0)?;
    master.sdo_write(slave, assign_index, 1, &pdo_index.to_le_bytes())?;
    sdo_write_count(master, slave, assign_index, 1)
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

fn read_bits_u64(data: &[u8], bit_offset: usize, bit_length: usize) -> Option<u64> {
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

fn read_bits_i64(data: &[u8], bit_offset: usize, bit_length: usize) -> Option<i64> {
    let raw = read_bits_u64(data, bit_offset, bit_length)?;
    let shift = 64 - bit_length;
    Some(((raw << shift) as i64) >> shift)
}

fn write_bits_u64(data: &mut [u8], bit_offset: usize, bit_length: usize, val: u64) {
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
        4_000
    }
}

pub(super) fn start_with_dc_fallback(
    master: &mut ethercat::Master,
    slave: u16,
    init_wire: &[u8],
    sample_hz: f64,
) -> Result<(bool, u32), String> {
    let _ = master.set_watchdog(slave, SM_WATCHDOG_TIMEOUT_MS);
    master.write_outputs(slave, init_wire)?;
    if master.safe_op().is_ok() && master.start().is_ok() {
        let _ = master.exchange_cycle(2_000);
        let _ = master.exchange_cycle(2_000);
        return Ok((false, 0));
    }
    master.enter_preop()?;
    let period_us = dc_period_for_hz(sample_hz);
    master.map()?;
    let _ = master.set_watchdog(slave, SM_WATCHDOG_TIMEOUT_MS);
    master.dc(slave, period_us, true)?;
    master.write_outputs(slave, init_wire)?;
    master.safe_op()?;
    master.start()?;
    let _ = master.exchange_cycle(period_us);
    let _ = master.exchange_cycle(period_us);
    Ok((true, period_us))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct HuayanSession {
    pub(super) layout: HuayanPdoLayout,
    pub(super) dc_enabled: bool,
    pub(super) dc_period_us: u32,
}

#[derive(Clone, Debug)]
pub(super) struct HuayanZeroWorkflow {
    pub(super) written: bool,
    pub(super) started: Instant,
    pub(super) last_poll: Instant,
}

pub(super) struct HuayanRuntimeState {
    pub(super) info: HuayanDeviceInfo,
    pub(super) layout: HuayanPdoLayout,
    pub(super) dc_enabled: bool,
    pub(super) dc_period_us: u32,
    pub(super) sdo: sdo::HuayanSdoState,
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
    pub(super) latched_1f: bool,
    pub(super) last_raw_pos_counts: Option<i32>,
    pub(super) zeroing: Option<HuayanZeroWorkflow>,
    pub(super) last_rx: HuayanRxCommand,
    pub(super) last_rx_phys: (f64, f64, f64),
    pub(super) metadata_generation: u64,
}

impl HuayanRuntimeState {
    pub(super) fn new(
        info: HuayanDeviceInfo,
        layout: HuayanPdoLayout,
        dc_enabled: bool,
        dc_period_us: u32,
        sdo: sdo::HuayanSdoState,
    ) -> Self {
        let initial_pos = info.initial_pos_counts;
        let mut state = Self {
            info,
            layout,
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
            latched_1f: false,
            last_raw_pos_counts: Some(initial_pos),
            zeroing: None,
            last_rx: HuayanRxCommand {
                controlword: 6,
                mode: 8,
                target_pos_counts: initial_pos,
                ..Default::default()
            },
            last_rx_phys: (0.0, 0.0, 0.0),
            metadata_generation: 0,
        };
        state.rebuild_metadata();
        state
    }

    pub(super) fn rebuild_metadata(&mut self) {
        let has_joint_trq = self.layout.has_rx(0x3001, 0);
        let (mode_options, mode_labels, motion_catalog) =
            catalog::build_modes(&self.info, has_joint_trq);
        self.txpdo_entries = catalog::build_txpdo_entries(&self.layout, &mode_labels);
        self.rxpdo_entries = catalog::build_rxpdo_entries(&self.layout, &mode_labels);
        self.host_command_entries = catalog::build_host_command_entries(&mode_labels);
        self.tuning_groups = catalog::build_tuning_groups(&self.sdo.entries);
        self.diagnostic_profile = diagnostics::build_profile(&self.info);
        self.scope_profile = catalog::build_scope_profile(&self.info, &self.layout);
        self.workflows = catalog::build_workflows();
        self.mode_options = mode_options;
        self.mode_labels = mode_labels;
        self.motion_catalog = motion_catalog;
        self.metadata_generation = self.metadata_generation.wrapping_add(1);
    }

    pub(super) fn step_enable_controlword(&mut self, want_cw: u16, statusword: u16) -> u16 {
        if want_cw != 15 {
            self.latched_1f = false;
            return want_cw;
        }
        if (statusword & 0x0008) != 0 {
            self.latched_1f = false;
            return 6;
        }
        match statusword & 0x006F {
            0x21 => {
                self.latched_1f = false;
                7
            }
            0x23 => {
                self.latched_1f = false;
                0x0F
            }
            0x27 => {
                if self.latched_1f
                    || self.last_rx.controlword == 0x0F
                    || self.last_rx.controlword == 0x1F
                {
                    self.latched_1f = true;
                    0x1F
                } else {
                    0x0F
                }
            }
            _ => {
                self.latched_1f = false;
                6
            }
        }
    }
}
