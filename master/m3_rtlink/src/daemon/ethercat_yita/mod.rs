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

pub(super) const YITA_VENDOR_ID: u32 = 0x0012_3123;
pub(super) const YITA_PRODUCT_CODE: u32 = 0x0000_0003;
pub(super) const SAVE_PARAMS_INDEX: u16 = 0x1010;
pub(super) const SAVE_PARAMS_SUBINDEX: u8 = 1;
pub(super) const SAVE_PARAMS_SIGNATURE: u32 = 0x6576_6173;
pub(super) const RESTORE_PARAMS_INDEX: u16 = 0x1011;
pub(super) const RESTORE_PARAMS_SUBINDEX: u8 = 1;
pub(super) const RESTORE_PARAMS_SIGNATURE: u32 = 0x6461_6F6C;
pub(super) const APP_CMD_INDEX: u16 = 0x2000;
pub(super) const APP_CMD_SERVO_OFF: u32 = 0xF001;
pub(super) const APP_CMD_RESET_MCU: u32 = 0x1023;
pub(super) const APP_CMD_IDENTIFY_FRICTION: u32 = 0x1025;
pub(super) const APP_CMD_IDENTIFY_FRICTION_HOT: u32 = 0x1026;
pub(super) const HOST_PID_INDEX: u16 = 0x2154;
pub(super) const HOST_PID_SAVE_FLASH_OP: u32 = 2;
pub(super) const HOST_ENCODER_CAL_INDEX: u16 = 0x2155;
pub(super) const HOST_ELECTRICAL_CAL_INDEX: u16 = 0x2156;
pub(super) const HOST_POSITION_ZERO_INDEX: u16 = 0x2157;
pub(super) const SERIAL_NUMBER_INDEX: u16 = 0x2A00;
pub(super) const FAULT_CODE_INDEX: u16 = 0x2130;
pub(super) const WARNING_CODE_INDEX: u16 = 0x2132;
pub(super) const ERROR_CODE_INDEX: u16 = 0x603F;
pub(super) const SM_WATCHDOG_TIMEOUT_MS: u32 = 500;

pub(in crate::daemon) const CAL_MASK_ELECTRICAL_ZERO: u32 = 1;
pub(in crate::daemon) const CAL_MASK_ENCODER: u32 = 2;
pub(in crate::daemon) const CAL_MASK_POSITION_ZERO: u32 = 16;
pub(in crate::daemon) const CAL_MASK_FRICTION_COLD: u32 = 256;
pub(in crate::daemon) const CAL_MASK_FRICTION_HOT: u32 = 2048;

pub(in crate::daemon) const USER_CALI_PREPARING: u32 = 1;
pub(in crate::daemon) const USER_CALI_RUNNING: u32 = 2;
pub(in crate::daemon) const USER_CALI_COMPLETED: u32 = 3;
pub(in crate::daemon) const USER_CALI_FAILED: u32 = 4;
pub(in crate::daemon) const USER_CALI_ABORTED: u32 = 5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::daemon) struct YitaCalibrationSnapshot {
    pub(in crate::daemon) request: u32,
    pub(in crate::daemon) can_start: bool,
    pub(in crate::daemon) calibrated: bool,
    pub(in crate::daemon) enabled: bool,
    pub(in crate::daemon) phase: u32,
    pub(in crate::daemon) mode: u32,
    pub(in crate::daemon) attempt: u32,
    pub(in crate::daemon) request_sequence: u32,
    pub(in crate::daemon) step: u32,
    pub(in crate::daemon) elapsed_ms: u32,
    pub(in crate::daemon) step_elapsed_ms: u32,
    pub(in crate::daemon) retry: u32,
    pub(in crate::daemon) sample_count: u32,
    pub(in crate::daemon) fault_code: u32,
    pub(in crate::daemon) fault_detail: u32,
    pub(in crate::daemon) stop_generation: u32,
}

impl YitaCalibrationSnapshot {
    pub(in crate::daemon) fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < 64 {
            return None;
        }
        let word = |idx: usize| -> u32 {
            let off = idx * 4;
            u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap())
        };
        Some(Self {
            request: word(0),
            can_start: word(1) != 0,
            calibrated: word(2) != 0,
            enabled: word(3) != 0,
            phase: word(4),
            mode: word(5),
            attempt: word(6),
            request_sequence: word(7),
            step: word(8),
            elapsed_ms: word(9),
            step_elapsed_ms: word(10),
            retry: word(11),
            sample_count: word(12),
            fault_code: word(13),
            fault_detail: word(14),
            stop_generation: word(15),
        })
    }
}

pub(in crate::daemon) fn encode_calibration_request(request: u32) -> [u8; 64] {
    let mut buf = [0u8; 64];
    buf[0..4].copy_from_slice(&request.to_le_bytes());
    buf
}

pub(in crate::daemon) fn describe_calibration_fault(fault_code: u32) -> &'static str {
    match fault_code {
        0xF1 => "启动指令无应答 (0xF1)",
        0xF2 => "编码器状态查询无应答 (0xF2)",
        0xF3 => "编码器内部自校准失败 (0xF3)",
        0xF4 => "整体校准超时 (0xF4)",
        0xF5 => "方向辨识失败, 请检查电机三相线与编码器连接 (0xF5)",
        0xF6 => "Flash 写入失败 (0xF6)",
        0xF7 => "前置条件不满足: 编码器自校准尚未完成 (0xF7)",
        _ => "校准执行失败",
    }
}

const RX_PDO_ASSIGN_INDEX: u16 = 0x1C12;
const TX_PDO_ASSIGN_INDEX: u16 = 0x1C13;
const RX_PDO_DEFAULT_INDEX: u16 = 0x1600;
const TX_PDO_DEFAULT_INDEX: u16 = 0x1A00;
const PROTOCOL_MAGIC_ABDFOC: u32 = 0x4142_4431;

pub(super) const DEFAULT_RX_ENTRIES: &[u32] = &[
    0x6040_0010,
    0x607A_0020,
    0x60FF_0020,
    0x6071_0020,
    0x6060_0008,
    0x0000_0008,
];

pub(super) const RX_1601_ENTRIES: &[u32] = &[0x6040_0010, 0x607A_0020];

pub(super) const DEFAULT_TX_ENTRIES: &[u32] = &[
    0x6041_0010,
    0x6064_0020,
    0x606C_0020,
    0x6077_0020,
    0x6061_0008,
    0x0000_0008,
    0x2124_0020,
    0x2140_0020,
    0x2141_0020,
    0x2142_0020,
    0x2143_0020,
    0x2120_0020,
    0x2121_0020,
    0x2122_0020,
];

pub(super) const TX_1A01_ENTRIES: &[u32] = &[0x6041_0010, 0x6064_0020, 0x0000_0010];

pub(in crate::daemon) fn is_default_yita_object_name(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "yt_objects" | "yita_objects"
    )
}

pub(super) fn is_yita_name(name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower == "yt_objects"
        || lower.starts_with("yt_objects ")
        || lower == "yita_objects"
        || lower.starts_with("yita_objects ")
}

pub(in crate::daemon) fn is_yita_slave_info(slave: &ethercat::Slave) -> bool {
    (slave.vendor == YITA_VENDOR_ID && slave.product == YITA_PRODUCT_CODE)
        || is_yita_name(&slave.name)
}

pub(in crate::daemon) fn is_abdfoc_magic_present(
    master: &mut ethercat::Master,
    slave: u16,
) -> bool {
    read_sdo_u32(master, slave, 0x2000, 0) == Some(PROTOCOL_MAGIC_ABDFOC)
}

pub(in crate::daemon) fn probe_yita_coe_signature(
    master: &mut ethercat::Master,
    slave: u16,
) -> bool {
    if is_abdfoc_magic_present(master, slave) {
        return false;
    }
    if let Some(dev_name) = read_sdo_string(master, slave, 0x1008, 0)
        && is_yita_name(&dev_name)
    {
        return true;
    }
    let has_yita_meta =
        master.sdo_read(slave, 0x29A1, 0).is_ok() || master.sdo_read(slave, 0x2985, 0).is_ok();
    let has_yita_telemetry =
        master.sdo_read(slave, 0x2122, 0).is_ok() || master.sdo_read(slave, 0x2100, 0).is_ok();
    has_yita_meta && has_yita_telemetry
}

pub(in crate::daemon) fn normalize_yita_serial(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .take_while(|&c| c != '\0')
        .filter(|&c| c != '\u{FFFD}')
        .collect();
    let trimmed = cleaned.trim();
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
    while let Some(rest) = sanitized
        .strip_prefix("YITA-")
        .or_else(|| sanitized.strip_prefix("yita-"))
        .or_else(|| sanitized.strip_prefix("YITA_"))
        .or_else(|| sanitized.strip_prefix("yita_"))
        .or_else(|| sanitized.strip_prefix("YT-"))
        .or_else(|| sanitized.strip_prefix("yt-"))
        .or_else(|| sanitized.strip_prefix("YT_"))
        .or_else(|| sanitized.strip_prefix("yt_"))
    {
        let rest = rest.trim_start_matches(['-', '_', ' ']);
        if rest.is_empty() {
            break;
        }
        sanitized = rest.to_owned();
    }
    if sanitized.is_empty() {
        return None;
    }
    let candidate = format!("YITA-{sanitized}");
    let truncated: String = candidate.chars().take(64).collect();
    rt_shared::device_sn::normalize(&truncated)
        .ok()
        .flatten()
        .map(str::to_owned)
}

pub(super) fn decode_serial_bytes(bytes: &[u8]) -> Option<String> {
    let end = bytes
        .iter()
        .position(|&b| b == 0 || b == 0xFF)
        .unwrap_or(bytes.len());
    let slice = &bytes[..end];
    if slice.is_empty() || slice.iter().all(|&b| b == 0 || b == 0xFF) {
        return None;
    }
    if slice.iter().all(|&b| (0x20..=0x7E).contains(&b)) {
        let ascii = String::from_utf8_lossy(slice).trim().to_owned();
        if !ascii.is_empty() && !ascii.chars().all(|c| c == '0') {
            return normalize_yita_serial(&ascii);
        }
    }
    let hex: String = slice.iter().map(|b| format!("{b:02X}")).collect();
    normalize_yita_serial(&hex)
}

pub(in crate::daemon) fn probe_yita_uid(
    master: &mut ethercat::Master,
    slave: u16,
    slave_info: &ethercat::Slave,
) -> Option<String> {
    if let Ok(raw_sn) = master.sdo_read(slave, SERIAL_NUMBER_INDEX, 0)
        && let Some(uid) = decode_serial_bytes(&raw_sn)
    {
        return Some(uid);
    }
    let coe_sn = read_sdo_u32(master, slave, 0x1018, 4).filter(|&v| v != 0 && v != u32::MAX);
    let sii_sn =
        (slave_info.serial != 0 && slave_info.serial != u32::MAX).then_some(slave_info.serial);
    let sn = coe_sn.or(sii_sn);
    match (slave_info.alias, sn) {
        (alias, Some(serial)) if alias != 0 => {
            normalize_yita_serial(&format!("{alias:04X}-{serial:08X}"))
        }
        (0, Some(serial)) => normalize_yita_serial(&format!("{serial:08X}")),
        (alias, None) if alias != 0 => normalize_yita_serial(&format!("ALIAS-{alias}")),
        _ => None,
    }
}

#[derive(Clone, Debug)]
pub(super) struct YitaDeviceInfo {
    pub(super) device_name: String,
    pub(super) sw_version: String,
    pub(super) firmware_version: Option<u16>,
    pub(super) serial_number: String,
    pub(super) active_actuator_model: Option<u32>,
    pub(super) pole_pairs: u32,
    pub(super) reduction_ratio: f64,
    pub(super) current_limit_a: f64,
    pub(super) velocity_limit_rad_s: f64,
    pub(super) pos_limit_min_rad: Option<f64>,
    pub(super) pos_limit_max_rad: Option<f64>,
    pub(super) supported_modes_mask: u32,
    pub(super) host_pid_supported: bool,
    pub(super) save_supported: bool,
    pub(super) restore_supported: bool,
    pub(super) encoder_cal_supported: bool,
    pub(super) electrical_cal_supported: bool,
    pub(super) position_zero_supported: bool,
    pub(super) app_cmd_supported: bool,
    pub(super) initial_completed_calibrations: u32,
    pub(super) initial_fault_code: u32,
    pub(super) initial_warning_code: u32,
    pub(super) output_torque_span_nm: f64,
    pub(super) max_output_vel_rad_s: f64,
    pub(super) initial_pos_rad: f64,
    pub(super) initial_mode: i8,
}

impl Default for YitaDeviceInfo {
    fn default() -> Self {
        let mut info = Self {
            device_name: "YITA_Objects".into(),
            sw_version: String::new(),
            firmware_version: None,
            serial_number: String::new(),
            active_actuator_model: None,
            pole_pairs: 14,
            reduction_ratio: 100.0,
            current_limit_a: 30.0,
            velocity_limit_rad_s: 10.0,
            pos_limit_min_rad: None,
            pos_limit_max_rad: None,
            supported_modes_mask: 0,
            host_pid_supported: true,
            save_supported: true,
            restore_supported: false,
            encoder_cal_supported: true,
            electrical_cal_supported: true,
            position_zero_supported: true,
            app_cmd_supported: true,
            initial_completed_calibrations: 0,
            initial_fault_code: 0,
            initial_warning_code: 0,
            output_torque_span_nm: 60.0,
            max_output_vel_rad_s: 10.0,
            initial_pos_rad: 0.0,
            initial_mode: 8,
        };
        info.recompute_derived();
        info
    }
}

impl YitaDeviceInfo {
    pub(super) fn recompute_derived(&mut self) {
        if !self.reduction_ratio.is_finite() || self.reduction_ratio <= 0.01 {
            self.reduction_ratio = 100.0;
        }
        self.max_output_vel_rad_s =
            if self.velocity_limit_rad_s.is_finite() && self.velocity_limit_rad_s > 0.1 {
                self.velocity_limit_rad_s.clamp(0.5, 100.0)
            } else {
                10.0
            };
        self.output_torque_span_nm =
            if self.current_limit_a.is_finite() && self.current_limit_a > 0.5 {
                (self.current_limit_a * 2.0).clamp(5.0, 500.0)
            } else {
                60.0
            };
    }

    pub(super) fn display_model(&self) -> String {
        let trimmed = self.device_name.trim();
        let base = if let Some(model_id) = self.active_actuator_model.filter(|&m| m > 0) {
            format!("YITA 关节模组 (Model #{model_id})")
        } else {
            "YITA 关节模组".to_owned()
        };
        if trimmed.is_empty() || is_default_yita_object_name(trimmed) {
            base
        } else {
            format!("{base} · {trimmed}")
        }
    }

    pub(super) fn reduction_ratio_display(&self) -> String {
        if (self.reduction_ratio - self.reduction_ratio.round()).abs() < 1e-3 {
            format!("{}:1", self.reduction_ratio.round() as u32)
        } else {
            format!("{:.2}:1", self.reduction_ratio)
        }
    }

    pub(super) fn mode_supported_by_mask(&self, mode: i8) -> bool {
        if self.supported_modes_mask == 0 {
            return matches!(mode, 1 | 3 | 4 | 8 | 9 | 10);
        }
        let bit: u32 = match mode {
            1 => 1 << 0,
            3 => 1 << 2,
            4 => 1 << 3,
            6 => 1 << 5,
            8 => 1 << 7,
            9 => 1 << 8,
            10 => 1 << 9,
            _ => 0,
        };
        bit != 0 && (self.supported_modes_mask & bit) != 0
    }

    pub(super) fn apply_sdo_change(&mut self, id: &str, value: f64) -> bool {
        if !value.is_finite() {
            return false;
        }
        match id {
            "yita.29A1" if value > 0.01 => {
                let changed = (self.reduction_ratio - value).abs() > 1e-4;
                self.reduction_ratio = value;
                self.recompute_derived();
                changed
            }
            "yita.29A2" if value > 0.1 => {
                let changed = (self.current_limit_a - value).abs() > 1e-4;
                self.current_limit_a = value;
                self.recompute_derived();
                changed
            }
            "yita.29A4" if value > 0.1 => {
                let changed = (self.velocity_limit_rad_s - value).abs() > 1e-4;
                self.velocity_limit_rad_s = value;
                self.recompute_derived();
                changed
            }
            "yita.607D.01" => {
                let changed = self
                    .pos_limit_min_rad
                    .is_none_or(|v| (v - value).abs() > 1e-4);
                self.pos_limit_min_rad = Some(value);
                changed
            }
            "yita.607D.02" => {
                let changed = self
                    .pos_limit_max_rad
                    .is_none_or(|v| (v - value).abs() > 1e-4);
                self.pos_limit_max_rad = Some(value);
                changed
            }
            "yita.29CC" if value >= 1.0 => {
                let next = (value.round() as u32).clamp(1, 128);
                let changed = self.pole_pairs != next;
                self.pole_pairs = next;
                changed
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
                    "YITA_Objects".to_owned()
                } else {
                    trimmed.to_owned()
                }
            });
        let sw_version = read_sdo_string(master, slave, 0x100A, 0).unwrap_or_default();
        let firmware_version = read_sdo_u16(master, slave, 0x2985, 0);
        let serial_number = probe_yita_uid(master, slave, slave_info)
            .and_then(|u| {
                u.strip_prefix("YITA-")
                    .or_else(|| u.strip_prefix("YT-"))
                    .map(str::to_owned)
            })
            .unwrap_or_default();
        let active_actuator_model = read_sdo_u32(master, slave, 0x29CB, 0)
            .filter(|&v| v > 0)
            .or_else(|| read_sdo_u32(master, slave, 0x29C9, 0).filter(|&v| v > 0));
        let pole_pairs = read_sdo_u32(master, slave, 0x29CC, 0)
            .filter(|&v| (1..=128).contains(&v))
            .unwrap_or(14);
        let reduction_ratio = read_sdo_f32(master, slave, 0x29A1, 0)
            .map(f64::from)
            .filter(|v| v.is_finite() && *v > 0.01)
            .unwrap_or(100.0);
        let current_limit_a = read_sdo_f32(master, slave, 0x29A2, 0)
            .map(f64::from)
            .filter(|v| v.is_finite() && *v > 0.1)
            .unwrap_or(30.0);
        let velocity_limit_rad_s = read_sdo_f32(master, slave, 0x29A4, 0)
            .map(f64::from)
            .filter(|v| v.is_finite() && *v > 0.1)
            .unwrap_or(10.0);
        let pos_limit_min_rad = read_sdo_f32(master, slave, 0x607D, 1)
            .map(f64::from)
            .filter(|v| v.is_finite());
        let pos_limit_max_rad = read_sdo_f32(master, slave, 0x607D, 2)
            .map(f64::from)
            .filter(|v| v.is_finite());
        let supported_modes_mask = read_sdo_u32(master, slave, 0x6502, 0).unwrap_or(0);
        let host_pid_supported = master
            .sdo_read(slave, HOST_PID_INDEX, 0)
            .is_ok_and(|b| b.len() >= 24);
        let save_supported = host_pid_supported
            || master
                .sdo_read(slave, SAVE_PARAMS_INDEX, SAVE_PARAMS_SUBINDEX)
                .is_ok();
        let restore_supported = master
            .sdo_read(slave, RESTORE_PARAMS_INDEX, RESTORE_PARAMS_SUBINDEX)
            .is_ok();
        let mut initial_completed_calibrations = 0u32;
        let encoder_cal_supported = match master.sdo_read(slave, HOST_ENCODER_CAL_INDEX, 0) {
            Ok(bytes) => {
                if let Some(snap) = YitaCalibrationSnapshot::decode(&bytes)
                    && snap.calibrated
                {
                    initial_completed_calibrations |= CAL_MASK_ENCODER;
                }
                bytes.len() >= 64
            }
            Err(_) => false,
        };
        let electrical_cal_supported = match master.sdo_read(slave, HOST_ELECTRICAL_CAL_INDEX, 0) {
            Ok(bytes) => {
                if let Some(snap) = YitaCalibrationSnapshot::decode(&bytes)
                    && snap.calibrated
                {
                    initial_completed_calibrations |= CAL_MASK_ELECTRICAL_ZERO;
                }
                bytes.len() >= 64
            }
            Err(_) => false,
        };
        let position_zero_supported = match read_sdo_u32(master, slave, HOST_POSITION_ZERO_INDEX, 0)
        {
            Some(res) => {
                if res == 1 {
                    initial_completed_calibrations |= CAL_MASK_POSITION_ZERO;
                }
                true
            }
            None => false,
        };
        let app_cmd_supported = master.sdo_read(slave, APP_CMD_INDEX, 0).is_ok();
        let initial_fault_code = read_sdo_u32(master, slave, FAULT_CODE_INDEX, 0).unwrap_or(0);
        let initial_warning_code = read_sdo_u32(master, slave, WARNING_CODE_INDEX, 0).unwrap_or(0);
        let initial_pos_rad = read_sdo_f32(master, slave, 0x6064, 0)
            .map(f64::from)
            .filter(|v| v.is_finite())
            .unwrap_or(0.0);
        let raw_mode = read_sdo_i8(master, slave, 0x6061, 0)
            .or_else(|| read_sdo_i8(master, slave, 0x6060, 0))
            .unwrap_or(8);

        let mut info = Self {
            device_name,
            sw_version,
            firmware_version,
            serial_number,
            active_actuator_model,
            pole_pairs,
            reduction_ratio,
            current_limit_a,
            velocity_limit_rad_s,
            pos_limit_min_rad,
            pos_limit_max_rad,
            supported_modes_mask,
            host_pid_supported,
            save_supported,
            restore_supported,
            encoder_cal_supported,
            electrical_cal_supported,
            position_zero_supported,
            app_cmd_supported,
            initial_completed_calibrations,
            initial_fault_code,
            initial_warning_code,
            output_torque_span_nm: 60.0,
            max_output_vel_rad_s: 10.0,
            initial_pos_rad,
            initial_mode: 8,
        };
        if raw_mode == -128
            || (matches!(raw_mode, 1 | 3 | 4 | 8 | 9 | 10) && info.mode_supported_by_mask(raw_mode))
        {
            info.initial_mode = raw_mode;
        } else {
            for candidate in [8, 9, 10, 1, 3, 4] {
                if info.mode_supported_by_mask(candidate) {
                    info.initial_mode = candidate;
                    break;
                }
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
    let cleaned: String = String::from_utf8_lossy(&bytes[..end])
        .chars()
        .filter(|&c| c != '\u{FFFD}' && !c.is_control())
        .collect();
    let text = cleaned.trim().to_owned();
    (!text.is_empty()).then_some(text)
}

fn read_sdo_u16(master: &mut ethercat::Master, slave: u16, index: u16, sub: u8) -> Option<u16> {
    let bytes = master.sdo_read(slave, index, sub).ok()?;
    (bytes.len() >= 2).then(|| u16::from_le_bytes([bytes[0], bytes[1]]))
}

pub(super) fn read_sdo_u32(
    master: &mut ethercat::Master,
    slave: u16,
    index: u16,
    sub: u8,
) -> Option<u32> {
    let bytes = master.sdo_read(slave, index, sub).ok()?;
    Some(u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?))
}

fn read_sdo_f32(master: &mut ethercat::Master, slave: u16, index: u16, sub: u8) -> Option<f32> {
    let bits = read_sdo_u32(master, slave, index, sub)?;
    let val = f32::from_bits(bits);
    val.is_finite().then_some(val)
}

fn read_sdo_i8(master: &mut ethercat::Master, slave: u16, index: u16, sub: u8) -> Option<i8> {
    let bytes = master.sdo_read(slave, index, sub).ok()?;
    bytes.first().map(|&b| b as i8)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct YitaPdoSlot {
    pub(super) index: u16,
    pub(super) subindex: u8,
    pub(super) bit_offset: usize,
    pub(super) bit_length: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct YitaPdoLayout {
    pub(super) rx_slots: Vec<YitaPdoSlot>,
    pub(super) tx_slots: Vec<YitaPdoSlot>,
    pub(super) rx_bits: usize,
    pub(super) tx_bits: usize,
    pub(super) rx_bytes: usize,
    pub(super) tx_bytes: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct YitaRxCommand {
    pub(super) controlword: u16,
    pub(super) mode: i8,
    pub(super) target_pos_rad: f32,
    pub(super) target_vel_rad_s: f32,
    pub(super) target_torque_nm: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct YitaTxDecoded {
    pub(super) statusword: u16,
    pub(super) mode_display: i8,
    pub(super) error_code: Option<u16>,
    pub(super) output_position_rad: Option<f64>,
    pub(super) output_velocity_rad_s: Option<f64>,
    pub(super) motor_position_rad: Option<f64>,
    pub(super) motor_velocity_rpm: Option<f64>,
    pub(super) motor_torque_raw_nm: Option<i32>,
    pub(super) em_torque_nm: Option<f64>,
    pub(super) iq_a: Option<f64>,
    pub(super) bus_voltage_v: Option<f64>,
    pub(super) inverter_temp_c: Option<f64>,
    pub(super) motor_temp_c: Option<f64>,
    pub(super) inner_encoder_counts: Option<u32>,
    pub(super) outer_encoder_counts: Option<u32>,
}

impl YitaPdoLayout {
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

    pub(super) fn default_1600_1a00() -> Self {
        Self::from_entries(DEFAULT_RX_ENTRIES, DEFAULT_TX_ENTRIES)
    }

    pub(super) fn default_with_wire_sizes(rx_bytes: usize, tx_bytes: usize) -> Self {
        let mut layout = Self::default_1600_1a00();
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
            return Err("YITA 关节模组 EtherCAT 从站映射后丢失".into());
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

        if out_bytes >= 16 && in_bytes >= 48 {
            return Ok(Self::default_with_wire_sizes(out_bytes, in_bytes));
        }

        if out_bytes == 6 && in_bytes == 8 {
            return Ok(Self::from_entries(RX_1601_ENTRIES, TX_1A01_ENTRIES));
        }

        Err(format!(
            "YITA 关节模组 PDO 长度不匹配 (映射 Rx {out_bytes}B / Tx {in_bytes}B, 预期 16B / 48B)"
        ))
    }

    pub(super) fn pack_rx(&self, cmd: &YitaRxCommand) -> Vec<u8> {
        let mut buf = vec![0u8; self.rx_bytes];
        self.encode_rx_slots(cmd, &mut buf);
        buf
    }

    pub(super) fn pack_rx_into<'a>(
        &self,
        cmd: &YitaRxCommand,
        scratch: &'a mut [u8; 64],
    ) -> &'a [u8] {
        debug_assert!(self.rx_bytes <= scratch.len());
        let len = self.rx_bytes.min(scratch.len());
        let slice = &mut scratch[..len];
        slice.fill(0);
        self.encode_rx_slots(cmd, slice);
        slice
    }

    fn encode_rx_slots(&self, cmd: &YitaRxCommand, buf: &mut [u8]) {
        let mut seen = HashSet::new();
        for slot in &self.rx_slots {
            if slot.index == 0 || !seen.insert((slot.index, slot.subindex)) {
                continue;
            }
            let raw: Option<u64> = match (slot.index, slot.subindex) {
                (0x6040, 0) => Some(u64::from(cmd.controlword)),
                (0x6060, 0) => Some(u64::from(cmd.mode as u8)),
                (0x607A, 0) => Some(u64::from(cmd.target_pos_rad.to_bits())),
                (0x60FF, 0) => Some(u64::from(cmd.target_vel_rad_s.to_bits())),
                (0x6071, 0) => Some(u64::from(cmd.target_torque_nm.to_bits())),
                _ => None,
            };
            if let Some(val) = raw {
                write_bits_u64(buf, slot.bit_offset, slot.bit_length, val);
            }
        }
    }

    pub(super) fn decode_tx(&self, data: &[u8], info: &YitaDeviceInfo) -> Option<YitaTxDecoded> {
        if data.len() < self.tx_bytes {
            return None;
        }
        let mut out = YitaTxDecoded::default();
        let mut has_status = false;
        let mut seen = HashSet::new();
        let mut raw_motor_rpm: Option<i32> = None;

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
                (0x6061, 0) => {
                    if let Some(v) = read_bits_i64(data, slot.bit_offset, slot.bit_length) {
                        out.mode_display = v as i8;
                    }
                }
                (0x603F, 0) => {
                    if let Some(v) = read_bits_u64(data, slot.bit_offset, slot.bit_length) {
                        out.error_code = Some(v as u16);
                    }
                }
                (0x6064, 0) => {
                    if let Some(v) = read_bits_f32(data, slot.bit_offset, slot.bit_length)
                        && v.is_finite()
                    {
                        out.output_position_rad = Some(f64::from(v));
                    }
                }
                (0x606C, 0) => {
                    if let Some(v) = read_bits_f32(data, slot.bit_offset, slot.bit_length)
                        && v.is_finite()
                    {
                        out.output_velocity_rad_s = Some(f64::from(v));
                    }
                }
                (0x6077, 0) => {
                    if let Some(v) = read_bits_f32(data, slot.bit_offset, slot.bit_length)
                        && v.is_finite()
                    {
                        out.em_torque_nm = Some(f64::from(v));
                    }
                }
                (0x2124, 0) => {
                    if let Some(v) = read_bits_f32(data, slot.bit_offset, slot.bit_length)
                        && v.is_finite()
                    {
                        out.iq_a = Some(f64::from(v));
                    }
                }
                (0x2140, 0) => {
                    if let Some(v) = read_bits_u64(data, slot.bit_offset, slot.bit_length) {
                        out.inner_encoder_counts = Some(v as u32);
                    }
                }
                (0x2141, 0) => {
                    if let Some(v) = read_bits_u64(data, slot.bit_offset, slot.bit_length) {
                        out.outer_encoder_counts = Some(v as u32);
                    }
                }
                (0x2142, 0) => {
                    if let Some(v) = read_bits_i64(data, slot.bit_offset, slot.bit_length) {
                        raw_motor_rpm = Some(v as i32);
                    }
                }
                (0x2143, 0) => {
                    if let Some(v) = read_bits_i64(data, slot.bit_offset, slot.bit_length) {
                        out.motor_torque_raw_nm = Some(v as i32);
                    }
                }
                (0x2120, 0) => {
                    if let Some(v) = read_bits_f32(data, slot.bit_offset, slot.bit_length)
                        && v.is_finite()
                    {
                        out.inverter_temp_c = Some(f64::from(v));
                    }
                }
                (0x2121, 0) => {
                    if let Some(v) = read_bits_f32(data, slot.bit_offset, slot.bit_length)
                        && v.is_finite()
                    {
                        out.motor_temp_c = Some(f64::from(v));
                    }
                }
                (0x2122, 0) => {
                    if let Some(v) = read_bits_f32(data, slot.bit_offset, slot.bit_length)
                        && v.is_finite()
                    {
                        out.bus_voltage_v = Some(f64::from(v));
                    }
                }
                _ => {}
            }
        }
        if !has_status {
            return None;
        }
        let ratio = info.reduction_ratio.max(1.0);
        out.motor_position_rad = out.output_position_rad.map(|p| p * ratio);
        out.motor_velocity_rpm = raw_motor_rpm
            .map(f64::from)
            .or_else(|| out.output_velocity_rad_s.map(|w| w * ratio * (60.0 / TAU)));
        Some(out)
    }
}

fn build_slots(raw: &[u32]) -> (Vec<YitaPdoSlot>, usize) {
    let mut slots = Vec::with_capacity(raw.len());
    let mut bit_offset = 0usize;
    for &entry in raw {
        let index = (entry >> 16) as u16;
        let subindex = ((entry >> 8) & 0xFF) as u8;
        let bit_length = (entry & 0xFF) as usize;
        if bit_length == 0 {
            continue;
        }
        slots.push(YitaPdoSlot {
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

fn read_bits_f32(data: &[u8], bit_offset: usize, bit_length: usize) -> Option<f32> {
    if bit_length != 32 {
        return None;
    }
    let bits = read_bits_u64(data, bit_offset, 32)? as u32;
    Some(f32::from_bits(bits))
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::daemon) enum YitaWorkflowKind {
    EncoderCalibration,
    ElectricalZero,
    PositionZero,
    FrictionCold,
    FrictionHot,
}

pub(in crate::daemon) struct YitaActiveWorkflow {
    pub(in crate::daemon) wf_id: String,
    pub(in crate::daemon) kind: YitaWorkflowKind,
    pub(in crate::daemon) command_sent: bool,
    pub(in crate::daemon) baseline_attempt: Option<u32>,
    pub(in crate::daemon) observed_busy: bool,
    pub(in crate::daemon) start_temp_c: f64,
    pub(in crate::daemon) started: Instant,
    pub(in crate::daemon) last_poll: Instant,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct YitaSession {
    pub(super) layout: YitaPdoLayout,
    pub(super) dc_enabled: bool,
    pub(super) dc_period_us: u32,
}

pub(super) struct YitaRuntimeState {
    pub(super) info: YitaDeviceInfo,
    pub(super) layout: YitaPdoLayout,
    pub(super) dc_enabled: bool,
    pub(super) dc_period_us: u32,
    pub(super) sdo: sdo::YitaSdoState,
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
    pub(super) completed_calibrations: u32,
    pub(super) active_workflow: Option<YitaActiveWorkflow>,
    pub(super) latched_error_code: u16,
    pub(super) latched_fault_code: u32,
    pub(super) latched_warning_code: u32,
    pub(super) last_fault_poll_at: Option<Instant>,
    pub(super) last_rx: YitaRxCommand,
    pub(super) last_rx_phys: (f64, f64, f64),
    pub(super) metadata_generation: u64,
}

impl YitaRuntimeState {
    pub(super) fn new(
        info: YitaDeviceInfo,
        layout: YitaPdoLayout,
        dc_enabled: bool,
        dc_period_us: u32,
        sdo: sdo::YitaSdoState,
    ) -> Self {
        let initial_pos = info.initial_pos_rad;
        let initial_mode = info.initial_mode;
        let completed_calibrations = info.initial_completed_calibrations;
        let initial_fault_code = info.initial_fault_code;
        let initial_warning_code = info.initial_warning_code;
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
            completed_calibrations,
            active_workflow: None,
            latched_error_code: (initial_fault_code & 0xFFFF) as u16,
            latched_fault_code: initial_fault_code,
            latched_warning_code: initial_warning_code,
            last_fault_poll_at: None,
            last_rx: YitaRxCommand {
                controlword: 0,
                mode: initial_mode,
                target_pos_rad: initial_pos as f32,
                target_vel_rad_s: 0.0,
                target_torque_nm: 0.0,
            },
            last_rx_phys: (initial_pos, 0.0, 0.0),
            metadata_generation: 0,
        };
        state.rebuild_metadata();
        state
    }

    pub(super) fn rebuild_metadata(&mut self) {
        let (mode_options, mode_labels, motion_catalog) =
            catalog::build_modes(&self.info, &self.layout);
        self.txpdo_entries = catalog::build_txpdo_entries(&self.layout, &mode_labels);
        self.rxpdo_entries = catalog::build_rxpdo_entries(&self.layout, &mode_labels);
        self.host_command_entries = catalog::build_host_command_entries(&mode_labels);
        self.tuning_groups = catalog::build_tuning_groups(&self.sdo.entries);
        self.diagnostic_profile = diagnostics::build_profile(&self.info);
        self.scope_profile = catalog::build_scope_profile(&self.info, &self.layout);
        self.workflows = catalog::build_workflows(&self.info);
        self.mode_options = mode_options;
        self.mode_labels = mode_labels;
        self.motion_catalog = motion_catalog;
        self.metadata_generation = self.metadata_generation.wrapping_add(1);
    }
}
