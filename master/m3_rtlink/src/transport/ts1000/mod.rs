#[cfg(windows)]
pub mod native;
#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::thread;
use std::time::{Duration, Instant};

pub const DEFAULT_ADS_NET_ID: &str = "192.168.2.100.1.1";
pub const DEFAULT_ADS_PORT: u16 = 801;
pub const ADS_STATE_RUN: u16 = 5;
pub const ADS_SYMBOL_INFO_BY_NAME: u32 = 0xF009;
pub const ADS_SYMBOL_UPLOAD: u32 = 0xF00B;
pub const ADS_SYMBOL_UPLOAD_INFO: u32 = 0xF00C;

const POS_READ_CANDIDATES: &[&str] = &[
    ".RmtInt.Read.posDisp[0]",
    ".RmtInt.Read.angleDisp[0]",
    ".RmtInt.Read.actPos[0]",
];
const MODE_WRITE_CANDIDATES: &[&str] = &[
    ".RmtInt.Write.pidMode[0]",
    ".RmtInt.Write.ctrlMode[0]",
    ".RmtInt.Write.mode[0]",
];
const POS_WRITE_CANDIDATES: &[&str] = &[
    ".RmtInt.Write.targetPos[0]",
    ".RmtInt.Write.targetAngle[0]",
    ".RmtInt.Write.posSet[0]",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZhifangControlMode {
    Position,
    #[default]
    Speed,
    Torque,
}

impl ZhifangControlMode {
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "position" | "pos" => Self::Position,
            "torque" | "trq" => Self::Torque,
            _ => Self::Speed,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Position => "位置",
            Self::Speed => "速度",
            Self::Torque => "力矩",
        }
    }

    pub fn unit(self) -> &'static str {
        match self {
            Self::Position => "deg",
            Self::Speed => "rpm",
            Self::Torque => "N.m",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZhifangTriggerKind {
    #[default]
    Pulse,
    Hold,
}

impl ZhifangTriggerKind {
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "hold" | "level" => Self::Hold,
            _ => Self::Pulse,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZhifangCylinderState {
    Released,
    Locked,
    #[default]
    Unknown,
    Conflict,
}

impl ZhifangCylinderState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Released => "已松开",
            Self::Locked => "已锁死",
            Self::Unknown => "位置未知",
            Self::Conflict => "双限位冲突",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZhifangSymbolConfig {
    pub net_id: String,
    pub ads_port: u16,
    pub timeout_ms: u32,
    pub trigger_kind: ZhifangTriggerKind,
    pub pulse_ms: u64,
    pub cylinder_active_high: bool,
    pub locked_di_index: Option<u8>,
    pub released_di_index: Option<u8>,
    pub position_mode_code: u16,
    pub speed_mode_code: u16,
    pub torque_mode_code: u16,
    pub max_position_deg: f64,
    pub max_speed_rpm: f64,
    pub max_torque_nm: f64,
    pub standstill_rpm: f64,
    pub unloaded_torque_nm: f64,
    pub sym_read_base: String,
    pub sym_load_running: String,
    pub sym_drive_running: String,
    pub sym_joint_running: String,
    pub sym_read_mode: String,
    pub sym_speed_disp: String,
    pub sym_torque_disp: String,
    pub sym_pos_disp: String,
    pub sym_axis_fault: String,
    pub sym_sys_fault: String,
    pub sym_cmd_err: String,
    pub sym_cyl_out_read: String,
    pub sym_digit_in: String,
    pub sym_start_axis: String,
    pub sym_stop_axis: String,
    pub sym_write_mode: String,
    pub sym_target_pos: String,
    pub sym_target_spd: String,
    pub sym_target_torq: String,
    pub sym_target_pct: String,
    pub sym_cyl_out_write: String,
    pub sym_reset_alarm: String,
    pub sym_in_testing: String,
    pub sym_motor_switch: String,
}

impl Default for ZhifangSymbolConfig {
    fn default() -> Self {
        Self {
            net_id: DEFAULT_ADS_NET_ID.into(),
            ads_port: DEFAULT_ADS_PORT,
            timeout_ms: 500,
            trigger_kind: ZhifangTriggerKind::Pulse,
            pulse_ms: 140,
            cylinder_active_high: true,
            locked_di_index: None,
            released_di_index: None,
            position_mode_code: 1,
            speed_mode_code: 2,
            torque_mode_code: 3,
            max_position_deg: 360.0,
            max_speed_rpm: 3000.0,
            max_torque_nm: 150.0,
            standstill_rpm: 2.5,
            unloaded_torque_nm: 2.0,
            sym_read_base: ".RmtInt.Read".into(),
            sym_load_running: ".RmtInt.Read.running[0]".into(),
            sym_drive_running: ".RmtInt.Read.running[1]".into(),
            sym_joint_running: ".RmtInt.Read.actruningMZ".into(),
            sym_read_mode: ".RmtInt.Read.pidMode[0]".into(),
            sym_speed_disp: ".RmtInt.Read.spdDisp[0]".into(),
            sym_torque_disp: ".RmtInt.Read.torqDisp[0]".into(),
            sym_pos_disp: String::new(),
            sym_axis_fault: ".RmtInt.Read.axisFault[0]".into(),
            sym_sys_fault: ".RmtInt.Read.sysFaultCode".into(),
            sym_cmd_err: ".RmtInt.Read.cmdErr".into(),
            sym_cyl_out_read: ".RmtInt.Read.digitOut[2]".into(),
            sym_digit_in: ".RmtInt.Read.digitIn".into(),
            sym_start_axis: ".RmtInt.Write.startAxis[0]".into(),
            sym_stop_axis: ".RmtInt.Write.stopAxis[0]".into(),
            sym_write_mode: String::new(),
            sym_target_pos: String::new(),
            sym_target_spd: ".RmtInt.Write.targetSpd[0]".into(),
            sym_target_torq: ".RmtInt.Write.targetTorq[0]".into(),
            sym_target_pct: ".RmtInt.Write.targetPct[0]".into(),
            sym_cyl_out_write: ".RmtInt.Write.digitOut[2]".into(),
            sym_reset_alarm: ".RmtInt.Write.resetAlarm".into(),
            sym_in_testing: ".RmtInt.Write.inTesting".into(),
            sym_motor_switch: ".Param.motorSwitch[0]".into(),
        }
    }
}

impl ZhifangSymbolConfig {
    pub fn apply_patch(&mut self, patch: &Value) {
        if let Some(v) = patch["netId"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            self.net_id = v.to_owned();
        }
        if let Some(v) = patch["adsPort"].as_u64() {
            self.ads_port = (v as u16).max(1);
        }
        if let Some(v) = patch["timeoutMs"].as_u64() {
            self.timeout_ms = (v as u32).clamp(80, 5000);
        }
        if let Some(v) = patch["triggerKind"].as_str() {
            self.trigger_kind = ZhifangTriggerKind::parse(v);
        }
        if let Some(v) = patch["pulseMs"].as_u64() {
            self.pulse_ms = v.clamp(20, 1000);
        }
        if let Some(v) = patch["cylinderActiveHigh"].as_bool() {
            self.cylinder_active_high = v;
        }
        if patch.get("lockedDiIndex").is_some() {
            self.locked_di_index = patch["lockedDiIndex"]
                .as_u64()
                .filter(|&i| i < 16)
                .map(|i| i as u8);
        }
        if patch.get("releasedDiIndex").is_some() {
            self.released_di_index = patch["releasedDiIndex"]
                .as_u64()
                .filter(|&i| i < 16)
                .map(|i| i as u8);
        }
        if let Some(v) = patch["positionModeCode"].as_u64() {
            self.position_mode_code = v as u16;
        }
        if let Some(v) = patch["speedModeCode"].as_u64() {
            self.speed_mode_code = v as u16;
        }
        if let Some(v) = patch["torqueModeCode"].as_u64() {
            self.torque_mode_code = v as u16;
        }
        if let Some(v) = patch["maxPositionDeg"]
            .as_f64()
            .filter(|x| x.is_finite() && *x > 0.0)
        {
            self.max_position_deg = v.clamp(1.0, 36000.0);
        }
        if let Some(v) = patch["maxSpeedRpm"]
            .as_f64()
            .filter(|x| x.is_finite() && *x > 0.0)
        {
            self.max_speed_rpm = v.clamp(1.0, 20000.0);
        }
        if let Some(v) = patch["maxTorqueNm"]
            .as_f64()
            .filter(|x| x.is_finite() && *x > 0.0)
        {
            self.max_torque_nm = v.clamp(0.1, 2000.0);
        }
        if let Some(v) = patch["standstillRpm"]
            .as_f64()
            .filter(|x| x.is_finite() && *x > 0.0)
        {
            self.standstill_rpm = v.clamp(0.05, 50.0);
        }
        if let Some(v) = patch["unloadedTorqueNm"]
            .as_f64()
            .filter(|x| x.is_finite() && *x > 0.0)
        {
            self.unloaded_torque_nm = v.clamp(0.02, 50.0);
        }
        if let Some(v) = patch["symReadBase"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            self.sym_read_base = v.to_owned();
        }
        if let Some(v) = patch["symLoadRunning"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            self.sym_load_running = v.to_owned();
        }
        if let Some(v) = patch["symDriveRunning"].as_str() {
            self.sym_drive_running = v.trim().to_owned();
        }
        if let Some(v) = patch["symJointRunning"].as_str() {
            self.sym_joint_running = v.trim().to_owned();
        }
        if let Some(v) = patch["symReadMode"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            self.sym_read_mode = v.to_owned();
        }
        if let Some(v) = patch["symSpeedDisp"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            self.sym_speed_disp = v.to_owned();
        }
        if let Some(v) = patch["symTorqueDisp"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            self.sym_torque_disp = v.to_owned();
        }
        if let Some(v) = patch["symPosDisp"].as_str() {
            self.sym_pos_disp = v.trim().to_owned();
        }
        if let Some(v) = patch["symAxisFault"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            self.sym_axis_fault = v.to_owned();
        }
        if let Some(v) = patch["symSysFault"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            self.sym_sys_fault = v.to_owned();
        }
        if let Some(v) = patch["symCmdErr"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            self.sym_cmd_err = v.to_owned();
        }
        if let Some(v) = patch["symCylOutRead"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            self.sym_cyl_out_read = v.to_owned();
        }
        if let Some(v) = patch["symDigitIn"].as_str() {
            self.sym_digit_in = v.trim().to_owned();
        }
        if let Some(v) = patch["symStartAxis"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            self.sym_start_axis = v.to_owned();
        }
        if let Some(v) = patch["symStopAxis"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            self.sym_stop_axis = v.to_owned();
        }
        if let Some(v) = patch["symWriteMode"].as_str() {
            self.sym_write_mode = v.trim().to_owned();
        }
        if let Some(v) = patch["symTargetPos"].as_str() {
            self.sym_target_pos = v.trim().to_owned();
        }
        if let Some(v) = patch["symTargetSpd"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            self.sym_target_spd = v.to_owned();
        }
        if let Some(v) = patch["symTargetTorq"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            self.sym_target_torq = v.to_owned();
        }
        if let Some(v) = patch["symTargetPct"].as_str() {
            self.sym_target_pct = v.trim().to_owned();
        }
        if let Some(v) = patch["symCylOutWrite"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            self.sym_cyl_out_write = v.to_owned();
        }
        if let Some(v) = patch["symResetAlarm"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            self.sym_reset_alarm = v.to_owned();
        }
        if let Some(v) = patch["symInTesting"].as_str() {
            self.sym_in_testing = v.trim().to_owned();
        }
        if let Some(v) = patch["symMotorSwitch"].as_str() {
            self.sym_motor_switch = v.trim().to_owned();
        }
    }

    pub fn mode_code_for(&self, mode: ZhifangControlMode) -> u16 {
        match mode {
            ZhifangControlMode::Position => self.position_mode_code,
            ZhifangControlMode::Speed => self.speed_mode_code,
            ZhifangControlMode::Torque => self.torque_mode_code,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdsSymbolInfo {
    pub name: String,
    pub plc_type: String,
    pub group: u32,
    pub offset: u32,
    pub size: usize,
    pub comment: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DutSafetySnapshot {
    pub connected: bool,
    pub enabled: bool,
    pub stationary: bool,
    pub velocity_rpm: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZhifangPlcFeedback {
    pub ads_state: u16,
    pub device_state: u16,
    pub plc_running: bool,
    pub load_running: bool,
    pub load_stationary: bool,
    pub drive_running: Option<bool>,
    pub joint_running: Option<bool>,
    pub unloaded: bool,
    pub load_mode_code: u16,
    pub position_deg: Option<f64>,
    pub speed_rpm: f64,
    pub torque_nm: f64,
    pub target_pos_deg: Option<f64>,
    pub target_spd_rpm: Option<f64>,
    pub target_torq_nm: Option<f64>,
    pub axis_fault: u32,
    pub system_fault: u32,
    pub command_error: bool,
    pub cylinder_output_bit: bool,
    pub cylinder_commanded_lock: bool,
    pub locked_limit: Option<bool>,
    pub released_limit: Option<bool>,
    pub cylinder_state: ZhifangCylinderState,
    pub digital_inputs: Option<u16>,
    pub in_testing: Option<bool>,
    pub motor_switch: Option<u16>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZhifangStatusSnapshot {
    pub connected: bool,
    pub virtual_transport: bool,
    pub claimed: bool,
    pub selected_mode: ZhifangControlMode,
    pub commanded_target: Option<f64>,
    pub mode_write_available: bool,
    pub position_write_available: bool,
    pub position_read_available: bool,
    pub config: ZhifangSymbolConfig,
    pub resolved_count: usize,
    pub missing_optional: Vec<String>,
    pub feedback: Option<ZhifangPlcFeedback>,
    pub dut: DutSafetySnapshot,
    pub last_action: Option<String>,
    pub last_error: Option<String>,
}

pub trait AdsTransport: Send {
    fn set_timeout(&mut self, timeout_ms: u32) -> Result<(), String>;
    fn read_state(&mut self) -> Result<(u16, u16), String>;
    fn lookup_symbol(&mut self, name: &str) -> Result<AdsSymbolInfo, String>;
    fn upload_symbols(&mut self) -> Result<Vec<AdsSymbolInfo>, String>;
    fn read_bytes(&mut self, group: u32, offset: u32, size: usize) -> Result<Vec<u8>, String>;
    fn write_bytes(&mut self, group: u32, offset: u32, data: &[u8]) -> Result<(), String>;
}

pub fn parse_ams_net_id(raw: &str) -> Result<[u8; 6], String> {
    let invalid = || format!("无效的六段 AMS Net ID ({raw}), 示例: 192.168.2.100.1.1");
    let mut out = [0u8; 6];
    let mut parts = raw.trim().split('.');
    for slot in &mut out {
        let p = parts.next().ok_or_else(invalid)?;
        if p.is_empty() || p.len() > 3 || !p.bytes().all(|b| b.is_ascii_digit()) {
            return Err(invalid());
        }
        *slot = p.parse::<u8>().map_err(|_| invalid())?;
    }
    if parts.next().is_some() || out == [0; 6] {
        return Err(invalid());
    }
    Ok(out)
}

fn c_str_bytes(slice: &[u8]) -> &[u8] {
    match slice.iter().position(|&b| b == 0) {
        Some(nul) => &slice[..nul],
        None => slice,
    }
}

pub fn parse_symbol_entry(
    data: &[u8],
    expected_name: Option<&str>,
) -> Result<AdsSymbolInfo, String> {
    let label = expected_name.unwrap_or("<symbol>");
    let invalid = || format!("ADS 符号条目格式无效: {label}");
    if data.len() < 30 {
        return Err(invalid());
    }
    let dword = |i: usize| u32::from_le_bytes(data[i..i + 4].try_into().unwrap());
    let word = |i: usize| u16::from_le_bytes(data[i..i + 2].try_into().unwrap()) as usize;
    let entry_len = dword(0) as usize;
    if entry_len < 30 || entry_len > data.len() {
        return Err(invalid());
    }
    let name_len = word(24);
    let type_len = word(26);
    let comment_len = word(28);
    let name_end = 30usize.checked_add(name_len).ok_or_else(invalid)?;
    if name_end > entry_len {
        return Err(invalid());
    }
    let name_terminated =
        (name_end < entry_len && data[name_end] == 0) || (name_len > 0 && data[name_end - 1] == 0);
    if !name_terminated {
        return Err(invalid());
    }

    let std_type_start = name_end.checked_add(1).ok_or_else(invalid)?;
    let std_type_end = std_type_start.checked_add(type_len).ok_or_else(invalid)?;
    let (type_start, type_end, comment_start, comment_end) = if std_type_end < entry_len
        && data[std_type_end] == 0
        && std_type_end
            .checked_add(1)
            .and_then(|cs| cs.checked_add(comment_len))
            .is_some_and(|ce| {
                (ce < entry_len && data[ce] == 0)
                    || (ce == entry_len && (comment_len == 0 || data[ce - 1] == 0))
            }) {
        let cs = std_type_end + 1;
        (std_type_start, std_type_end, cs, cs + comment_len)
    } else if name_len > 0 && data[name_end - 1] == 0 {
        let ts = name_end;
        let te = ts.checked_add(type_len).ok_or_else(invalid)?;
        if te > entry_len
            || (type_len > 0 && data[te - 1] != 0 && (te >= entry_len || data[te] != 0))
        {
            return Err(invalid());
        }
        let cs = if te < entry_len && (type_len == 0 || data[te - 1] != 0) {
            te + 1
        } else {
            te
        };
        let ce = cs.checked_add(comment_len).ok_or_else(invalid)?;
        if ce > entry_len {
            return Err(invalid());
        }
        (ts, te, cs, ce)
    } else {
        return Err(invalid());
    };

    let name = std::str::from_utf8(c_str_bytes(&data[30..name_end]))
        .map_err(|_| invalid())?
        .trim()
        .to_owned();
    if name.is_empty() {
        return Err(invalid());
    }
    if let Some(exp) = expected_name
        && !name.eq_ignore_ascii_case(exp.trim())
    {
        return Err(format!("ADS 符号名称不匹配: 收到 {name}, 预期 {exp}"));
    }
    let plc_type = std::str::from_utf8(c_str_bytes(&data[type_start..type_end]))
        .map_err(|_| invalid())?
        .trim()
        .to_ascii_uppercase();
    let comment =
        String::from_utf8_lossy(c_str_bytes(&data[comment_start..comment_end])).into_owned();
    Ok(AdsSymbolInfo {
        name,
        plc_type,
        group: dword(4),
        offset: dword(8),
        size: dword(12) as usize,
        comment,
    })
}

pub fn parse_uploaded_symbols(blob: &[u8]) -> Result<Vec<AdsSymbolInfo>, String> {
    let mut out = Vec::new();
    let mut cursor = 0usize;
    while cursor + 30 <= blob.len() {
        let entry_len = u32::from_le_bytes(blob[cursor..cursor + 4].try_into().unwrap()) as usize;
        if entry_len < 30 || cursor + entry_len > blob.len() {
            break;
        }
        if let Ok(sym) = parse_symbol_entry(&blob[cursor..cursor + entry_len], None) {
            out.push(sym);
        }
        cursor += entry_len;
    }
    Ok(out)
}

fn decode_bool(sym: &AdsSymbolInfo, bytes: &[u8]) -> Result<bool, String> {
    if bytes.is_empty() || (!sym.plc_type.contains("BOOL") && sym.size != 1) {
        return Err(format!(
            "符号 {} 不是有效的 BOOL ({})",
            sym.name, sym.plc_type
        ));
    }
    Ok(bytes[0] != 0)
}

fn decode_u32_any(sym: &AdsSymbolInfo, bytes: &[u8]) -> Result<u32, String> {
    let ty = sym.plc_type.as_str();
    match (ty, bytes.len()) {
        ("BYTE" | "USINT", 1) => Ok(u32::from(bytes[0])),
        ("SINT", 1) => Ok((bytes[0] as i8).max(0) as u32),
        ("UINT" | "WORD", 2) => Ok(u32::from(u16::from_le_bytes([bytes[0], bytes[1]]))),
        ("INT", 2) => Ok(i16::from_le_bytes([bytes[0], bytes[1]]).max(0) as u32),
        ("UDINT" | "DWORD", 4) => Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
        ("DINT", 4) => {
            Ok(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]).max(0) as u32)
        }
        _ => Err(format!(
            "符号 {} 整数类型或长度不受支持 ({} / {}B)",
            sym.name,
            sym.plc_type,
            bytes.len()
        )),
    }
}

fn decode_f64_any(sym: &AdsSymbolInfo, bytes: &[u8]) -> Result<f64, String> {
    let v = match (sym.plc_type.as_str(), bytes.len()) {
        ("REAL", 4) => f64::from(f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
        ("LREAL", 8) => f64::from_le_bytes(bytes[..8].try_into().unwrap()),
        ("INT", 2) => f64::from(i16::from_le_bytes([bytes[0], bytes[1]])),
        ("UINT" | "WORD", 2) => f64::from(u16::from_le_bytes([bytes[0], bytes[1]])),
        ("DINT", 4) => f64::from(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
        _ => {
            return Err(format!(
                "符号 {} 数值类型或长度不受支持 ({} / {}B)",
                sym.name,
                sym.plc_type,
                bytes.len()
            ));
        }
    };
    if !v.is_finite() {
        return Err(format!("符号 {} 返回非有限数值 (NaN/Inf)", sym.name));
    }
    Ok(v)
}

fn encode_bool(sym: &AdsSymbolInfo, value: bool) -> Result<Vec<u8>, String> {
    if !sym.plc_type.contains("BOOL") || sym.size != 1 {
        return Err(format!(
            "符号 {} 类型为 {} ({}B), 拒绝按 BOOL 写入",
            sym.name, sym.plc_type, sym.size
        ));
    }
    Ok(vec![u8::from(value)])
}

fn encode_u16_any(sym: &AdsSymbolInfo, value: u16) -> Result<Vec<u8>, String> {
    match (sym.plc_type.as_str(), sym.size) {
        ("BYTE" | "USINT", 1) => {
            let b = u8::try_from(value)
                .map_err(|_| format!("模式码 {value} 超出 {} 8 位范围", sym.name))?;
            Ok(vec![b])
        }
        ("SINT", 1) => {
            let b = i8::try_from(value)
                .map_err(|_| format!("模式码 {value} 超出 {} SINT 范围", sym.name))?;
            Ok(vec![b as u8])
        }
        ("UINT" | "WORD", 2) => Ok(value.to_le_bytes().to_vec()),
        ("INT", 2) => {
            let iv = i16::try_from(value)
                .map_err(|_| format!("模式码 {value} 超出 {} INT 范围", sym.name))?;
            Ok(iv.to_le_bytes().to_vec())
        }
        ("UDINT" | "DWORD", 4) => Ok(u32::from(value).to_le_bytes().to_vec()),
        ("DINT", 4) => Ok(i32::from(value).to_le_bytes().to_vec()),
        _ => Err(format!(
            "符号 {} 类型为 {} ({}B), 拒绝写入模式整数",
            sym.name, sym.plc_type, sym.size
        )),
    }
}

fn encode_f64_any(sym: &AdsSymbolInfo, value: f64) -> Result<Vec<u8>, String> {
    if !value.is_finite() {
        return Err("拒绝向 PLC 写入非有限目标值 (NaN/Inf)".into());
    }
    match (sym.plc_type.as_str(), sym.size) {
        ("REAL", 4) => {
            let f = value as f32;
            if !f.is_finite() {
                return Err(format!("目标值 {value} 超出 PLC REAL 范围"));
            }
            Ok(f.to_le_bytes().to_vec())
        }
        ("LREAL", 8) => Ok(value.to_le_bytes().to_vec()),
        ("DINT", 4) => Ok((value.round() as i32).to_le_bytes().to_vec()),
        ("INT", 2) => {
            let r = value.round();
            if !(f64::from(i16::MIN)..=f64::from(i16::MAX)).contains(&r) {
                return Err(format!("目标值 {value} 超出 {} INT 范围", sym.name));
            }
            Ok((r as i16).to_le_bytes().to_vec())
        }
        _ => Err(format!(
            "符号 {} 类型为 {} ({}B), 拒绝按浮点目标写入",
            sym.name, sym.plc_type, sym.size
        )),
    }
}

#[derive(Clone, Default)]
struct ResolvedPlcHandles {
    read_base: Option<AdsSymbolInfo>,
    load_running: Option<AdsSymbolInfo>,
    drive_running: Option<AdsSymbolInfo>,
    joint_running: Option<AdsSymbolInfo>,
    read_mode: Option<AdsSymbolInfo>,
    speed_disp: Option<AdsSymbolInfo>,
    torque_disp: Option<AdsSymbolInfo>,
    pos_disp: Option<AdsSymbolInfo>,
    axis_fault: Option<AdsSymbolInfo>,
    sys_fault: Option<AdsSymbolInfo>,
    cmd_err: Option<AdsSymbolInfo>,
    cyl_out_read: Option<AdsSymbolInfo>,
    digit_in: Option<AdsSymbolInfo>,
    start_axis: Option<AdsSymbolInfo>,
    stop_axis: Option<AdsSymbolInfo>,
    write_mode: Option<AdsSymbolInfo>,
    target_pos: Option<AdsSymbolInfo>,
    target_spd: Option<AdsSymbolInfo>,
    target_torq: Option<AdsSymbolInfo>,
    target_pct: Option<AdsSymbolInfo>,
    cyl_out_write: Option<AdsSymbolInfo>,
    reset_alarm: Option<AdsSymbolInfo>,
    in_testing: Option<AdsSymbolInfo>,
    motor_switch: Option<AdsSymbolInfo>,
    missing_optional: Vec<String>,
    resolved_count: usize,
}

pub struct VirtualAdsPlc {
    ads_state: u16,
    device_state: u16,
    symbols: BTreeMap<String, AdsSymbolInfo>,
    memory: Vec<u8>,
    auto_dynamics: bool,
}

impl Default for VirtualAdsPlc {
    fn default() -> Self {
        Self::new_standard(true)
    }
}

impl VirtualAdsPlc {
    pub fn new_standard(with_optional_pos_and_mode: bool) -> Self {
        let mut plc = Self {
            ads_state: ADS_STATE_RUN,
            device_state: 0,
            symbols: BTreeMap::new(),
            memory: vec![0u8; 2048],
            auto_dynamics: true,
        };
        let group = 0x4020u32;
        plc.define(".RmtInt.Read", "ST_TEST", group, 0, 256, "读状态区");
        plc.define(".RmtInt.Read.running[0]", "BOOL", group, 0, 1, "负载运行");
        plc.define(".RmtInt.Read.running[1]", "BOOL", group, 1, 1, "驱动运行");
        plc.define(".RmtInt.Read.actruningMZ", "BOOL", group, 2, 1, "关节运行");
        plc.define(".RmtInt.Read.sysFaultCode", "UINT", group, 4, 2, "系统故障");
        plc.define(
            ".RmtInt.Read.axisFault[0]",
            "UINT",
            group,
            10,
            2,
            "负载轴故障",
        );
        plc.define(".RmtInt.Read.torqDisp[0]", "REAL", group, 30, 4, "负载扭矩");
        plc.define(".RmtInt.Read.spdDisp[0]", "REAL", group, 38, 4, "负载转速");
        plc.define(".RmtInt.Read.pidMode[0]", "UINT", group, 70, 2, "负载模式");
        if with_optional_pos_and_mode {
            plc.define(".RmtInt.Read.posDisp[0]", "LREAL", group, 80, 8, "负载角度");
        }
        plc.define(".RmtInt.Read.cmdErr", "BOOL", group, 120, 1, "命令错误");
        plc.define(
            ".RmtInt.Read.digitOut[2]",
            "BOOL",
            group,
            130,
            1,
            "气缸输出回读",
        );
        plc.define(
            ".RmtInt.Read.digitIn",
            "ARRAY [0..15] OF BOOL",
            group,
            140,
            16,
            "16路数字量输入",
        );

        plc.define(
            ".RmtInt.Write.startAxis[0]",
            "BOOL",
            group,
            512,
            1,
            "负载使能",
        );
        plc.define(
            ".RmtInt.Write.stopAxis[0]",
            "BOOL",
            group,
            513,
            1,
            "负载停机",
        );
        plc.define(
            ".RmtInt.Write.digitOut[2]",
            "BOOL",
            group,
            514,
            1,
            "气缸锁死",
        );
        plc.define(
            ".RmtInt.Write.resetAlarm",
            "BOOL",
            group,
            515,
            1,
            "故障复位",
        );
        plc.define(
            ".RmtInt.Write.inTesting",
            "BOOL",
            group,
            516,
            1,
            "测试中标志",
        );
        if with_optional_pos_and_mode {
            plc.define(
                ".RmtInt.Write.pidMode[0]",
                "UINT",
                group,
                520,
                2,
                "模式设定",
            );
            plc.define(
                ".RmtInt.Write.targetPos[0]",
                "LREAL",
                group,
                528,
                8,
                "目标位置",
            );
        }
        plc.define(
            ".RmtInt.Write.targetSpd[0]",
            "REAL",
            group,
            540,
            4,
            "目标转速",
        );
        plc.define(
            ".RmtInt.Write.targetTorq[0]",
            "REAL",
            group,
            544,
            4,
            "目标扭矩",
        );
        plc.define(
            ".RmtInt.Write.targetPct[0]",
            "REAL",
            group,
            548,
            4,
            "目标开度",
        );
        plc.define(".Param.motorSwitch[0]", "UINT", group, 600, 2, "电机选择");

        plc.write_u16(".RmtInt.Read.pidMode[0]", 2);
        plc.memory[140 + 1] = 1;
        plc
    }

    pub fn define(
        &mut self,
        name: &str,
        plc_type: &str,
        group: u32,
        offset: u32,
        size: usize,
        comment: &str,
    ) {
        self.symbols.insert(
            name.to_ascii_lowercase(),
            AdsSymbolInfo {
                name: name.into(),
                plc_type: plc_type.to_ascii_uppercase(),
                group,
                offset,
                size,
                comment: comment.into(),
            },
        );
    }

    pub fn set_ads_state(&mut self, state: u16) {
        self.ads_state = state;
    }

    pub fn set_auto_dynamics(&mut self, enabled: bool) {
        self.auto_dynamics = enabled;
    }

    pub fn write_bool(&mut self, name: &str, v: bool) {
        if let Some(sym) = self.symbols.get(&name.to_ascii_lowercase()).cloned() {
            self.memory[sym.offset as usize] = u8::from(v);
        }
    }

    pub fn read_bool(&self, name: &str) -> bool {
        self.symbols
            .get(&name.to_ascii_lowercase())
            .map(|s| self.memory[s.offset as usize] != 0)
            .unwrap_or(false)
    }

    pub fn write_u16(&mut self, name: &str, v: u16) {
        if let Some(sym) = self.symbols.get(&name.to_ascii_lowercase()).cloned() {
            let off = sym.offset as usize;
            self.memory[off..off + 2].copy_from_slice(&v.to_le_bytes());
        }
    }

    pub fn write_f32(&mut self, name: &str, v: f32) {
        if let Some(sym) = self.symbols.get(&name.to_ascii_lowercase()).cloned() {
            let off = sym.offset as usize;
            self.memory[off..off + 4].copy_from_slice(&v.to_le_bytes());
        }
    }

    pub fn read_f32(&self, name: &str) -> f32 {
        self.symbols
            .get(&name.to_ascii_lowercase())
            .map(|s| {
                let off = s.offset as usize;
                f32::from_le_bytes(self.memory[off..off + 4].try_into().unwrap())
            })
            .unwrap_or(0.0)
    }

    pub fn read_f64(&self, name: &str) -> f64 {
        self.symbols
            .get(&name.to_ascii_lowercase())
            .map(|s| {
                let off = s.offset as usize;
                if s.size == 8 {
                    f64::from_le_bytes(self.memory[off..off + 8].try_into().unwrap())
                } else {
                    f64::from(f32::from_le_bytes(
                        self.memory[off..off + 4].try_into().unwrap(),
                    ))
                }
            })
            .unwrap_or(0.0)
    }

    pub fn set_digital_input(&mut self, idx: u8, active: bool) {
        if idx < 16 {
            self.memory[140 + usize::from(idx)] = u8::from(active);
        }
    }

    fn sync_plc_scan(&mut self) {
        if !self.auto_dynamics {
            return;
        }
        if self.read_bool(".RmtInt.Write.resetAlarm") {
            self.write_u16(".RmtInt.Read.axisFault[0]", 0);
            self.write_u16(".RmtInt.Read.sysFaultCode", 0);
            self.write_bool(".RmtInt.Read.cmdErr", false);
        }
        if self.read_bool(".RmtInt.Write.stopAxis[0]") {
            self.write_bool(".RmtInt.Read.running[0]", false);
        } else if self.read_bool(".RmtInt.Write.startAxis[0]") {
            let fault = {
                let af = u16::from_le_bytes([self.memory[10], self.memory[11]]);
                let sf = u16::from_le_bytes([self.memory[4], self.memory[5]]);
                af != 0 || sf != 0
            };
            if !fault {
                self.write_bool(".RmtInt.Read.running[0]", true);
            }
        }
        let cyl_cmd = self.read_bool(".RmtInt.Write.digitOut[2]");
        self.write_bool(".RmtInt.Read.digitOut[2]", cyl_cmd);
        self.set_digital_input(0, cyl_cmd);
        self.set_digital_input(1, !cyl_cmd);

        if let Some(wm) = self.symbols.get(".rmtint.write.pidmode[0]").cloned() {
            let code = u16::from_le_bytes([
                self.memory[wm.offset as usize],
                self.memory[wm.offset as usize + 1],
            ]);
            if code != 0 {
                self.write_u16(".RmtInt.Read.pidMode[0]", code);
            }
        }

        if self.read_bool(".RmtInt.Read.running[0]") {
            let spd = self.read_f32(".RmtInt.Write.targetSpd[0]");
            let trq = self.read_f32(".RmtInt.Write.targetTorq[0]");
            self.write_f32(".RmtInt.Read.spdDisp[0]", spd);
            self.write_f32(".RmtInt.Read.torqDisp[0]", trq);
            if let Some(rsym) = self.symbols.get(".rmtint.read.posdisp[0]").cloned()
                && self.symbols.contains_key(".rmtint.write.targetpos[0]")
            {
                let pos = self.read_f64(".RmtInt.Write.targetPos[0]");
                let off = rsym.offset as usize;
                self.memory[off..off + 8].copy_from_slice(&pos.to_le_bytes());
            }
        } else {
            self.write_f32(".RmtInt.Read.spdDisp[0]", 0.0);
            self.write_f32(".RmtInt.Read.torqDisp[0]", 0.0);
        }
    }
}

impl AdsTransport for VirtualAdsPlc {
    fn set_timeout(&mut self, _timeout_ms: u32) -> Result<(), String> {
        Ok(())
    }

    fn read_state(&mut self) -> Result<(u16, u16), String> {
        Ok((self.ads_state, self.device_state))
    }

    fn lookup_symbol(&mut self, name: &str) -> Result<AdsSymbolInfo, String> {
        if self.ads_state != ADS_STATE_RUN {
            return Err(format!("PLC 未处于 RUN (ADS 状态 {})", self.ads_state));
        }
        self.symbols
            .get(&name.to_ascii_lowercase())
            .cloned()
            .ok_or_else(|| format!("ADS 查询符号 {name} 失败 (0x00000710: 符号未导出)"))
    }

    fn upload_symbols(&mut self) -> Result<Vec<AdsSymbolInfo>, String> {
        if self.ads_state != ADS_STATE_RUN {
            return Err(format!("PLC 未处于 RUN (ADS 状态 {})", self.ads_state));
        }
        Ok(self.symbols.values().cloned().collect())
    }

    fn read_bytes(&mut self, group: u32, offset: u32, size: usize) -> Result<Vec<u8>, String> {
        if self.ads_state != ADS_STATE_RUN {
            return Err(format!("PLC 未处于 RUN (ADS 状态 {})", self.ads_state));
        }
        if group != 0x4020 {
            return Err(format!("未知 IndexGroup 0x{group:X}"));
        }
        let start = offset as usize;
        let end = start
            .checked_add(size)
            .filter(|&e| e <= self.memory.len())
            .ok_or("ADS 模拟内存读取越界")?;
        Ok(self.memory[start..end].to_vec())
    }

    fn write_bytes(&mut self, group: u32, offset: u32, data: &[u8]) -> Result<(), String> {
        if self.ads_state != ADS_STATE_RUN {
            return Err(format!("PLC 未处于 RUN (ADS 状态 {})", self.ads_state));
        }
        if group != 0x4020 {
            return Err(format!("未知 IndexGroup 0x{group:X}"));
        }
        let start = offset as usize;
        let end = start
            .checked_add(data.len())
            .filter(|&e| e <= self.memory.len())
            .ok_or("ADS 模拟内存写入越界")?;
        self.memory[start..end].copy_from_slice(data);
        self.sync_plc_scan();
        Ok(())
    }
}

pub struct ZhifangRig {
    config: ZhifangSymbolConfig,
    transport: Option<Box<dyn AdsTransport>>,
    virtual_transport: bool,
    handles: ResolvedPlcHandles,
    claimed: bool,
    selected_mode: ZhifangControlMode,
    commanded_target: Option<f64>,
    last_feedback: Option<ZhifangPlcFeedback>,
    last_dut: DutSafetySnapshot,
    last_action: Option<String>,
    last_error: Option<String>,
}

impl Default for ZhifangRig {
    fn default() -> Self {
        Self {
            config: ZhifangSymbolConfig::default(),
            transport: None,
            virtual_transport: false,
            handles: ResolvedPlcHandles::default(),
            claimed: false,
            selected_mode: ZhifangControlMode::Speed,
            commanded_target: None,
            last_feedback: None,
            last_dut: DutSafetySnapshot::default(),
            last_action: None,
            last_error: None,
        }
    }
}

impl ZhifangRig {
    pub fn config(&self) -> &ZhifangSymbolConfig {
        &self.config
    }

    pub fn is_connected(&self) -> bool {
        self.transport.is_some()
    }

    pub fn status(&self, dut: DutSafetySnapshot) -> ZhifangStatusSnapshot {
        ZhifangStatusSnapshot {
            connected: self.transport.is_some(),
            virtual_transport: self.virtual_transport,
            claimed: self.claimed,
            selected_mode: self.selected_mode,
            commanded_target: self.commanded_target,
            mode_write_available: self.handles.write_mode.is_some(),
            position_write_available: self.handles.target_pos.is_some(),
            position_read_available: self.handles.pos_disp.is_some(),
            config: self.config.clone(),
            resolved_count: self.handles.resolved_count,
            missing_optional: self.handles.missing_optional.clone(),
            feedback: self.last_feedback.clone(),
            dut,
            last_action: self.last_action.clone(),
            last_error: self.last_error.clone(),
        }
    }

    pub fn update_config(
        &mut self,
        patch: &Value,
        dut: DutSafetySnapshot,
    ) -> Result<ZhifangStatusSnapshot, String> {
        let prev_net = self.config.net_id.clone();
        let prev_port = self.config.ads_port;
        self.config.apply_patch(patch);
        let _ = parse_ams_net_id(&self.config.net_id)?;
        if self.transport.is_some() {
            if self.config.net_id != prev_net || self.config.ads_port != prev_port {
                self.disconnect(dut);
                self.last_action = Some("连接目标已变更, 请重新连接台架 PLC".into());
                return Ok(self.status(dut));
            }
            if let Some(tr) = self.transport.as_mut() {
                let _ = tr.set_timeout(self.config.timeout_ms);
            }
            if let Err(err) = self.resolve_symbols() {
                self.last_error = Some(err.clone());
                return Err(err);
            }
            let _ = self.poll(dut);
        }
        self.last_error = None;
        Ok(self.status(dut))
    }

    pub fn connect_with_transport(
        &mut self,
        client: Box<dyn AdsTransport>,
        is_virtual: bool,
        dut: DutSafetySnapshot,
    ) -> Result<ZhifangStatusSnapshot, String> {
        self.disconnect(dut);
        let _ = parse_ams_net_id(&self.config.net_id)?;
        self.transport = Some(client);
        self.virtual_transport = is_virtual;
        self.claimed = false;
        self.commanded_target = None;
        if let Err(err) = self
            .resolve_symbols()
            .and_then(|()| self.poll(dut).map(|_| ()))
        {
            self.transport = None;
            self.virtual_transport = false;
            self.handles = ResolvedPlcHandles::default();
            self.last_feedback = None;
            self.last_error = Some(err.clone());
            return Err(err);
        }
        self.last_error = None;
        self.last_action = Some(format!(
            "已连接台架 PLC ({}:{})",
            self.config.net_id, self.config.ads_port
        ));
        Ok(self.status(dut))
    }

    pub fn connect(
        &mut self,
        patch: Option<&Value>,
        allow_virtual_fallback: bool,
        dut: DutSafetySnapshot,
    ) -> Result<ZhifangStatusSnapshot, String> {
        if let Some(p) = patch {
            self.config.apply_patch(p);
        }
        let net_id = parse_ams_net_id(&self.config.net_id)?;
        if allow_virtual_fallback {
            let mut vplc = VirtualAdsPlc::new_standard(true);
            if self.config.locked_di_index.is_none() && self.config.released_di_index.is_none() {
                vplc.set_digital_input(0, false);
                vplc.set_digital_input(1, true);
            }
            return self.connect_with_transport(Box::new(vplc), true, dut);
        }
        #[cfg(windows)]
        {
            let client = native::NativeAdsClient::open(
                net_id,
                self.config.ads_port,
                self.config.timeout_ms,
                None,
            )?;
            self.connect_with_transport(Box::new(client), false, dut)
        }
        #[cfg(not(windows))]
        {
            let _ = (net_id, dut);
            let err = "志方台架实机 TwinCAT ADS 连接仅支持 Windows 台架上位机".to_owned();
            self.last_error = Some(err.clone());
            Err(err)
        }
    }

    pub fn disconnect(&mut self, dut: DutSafetySnapshot) -> ZhifangStatusSnapshot {
        if self.transport.is_some() && self.claimed {
            let _ = self.zero_motion_targets_raw();
            if self.last_feedback.as_ref().is_some_and(|f| f.load_running) {
                let _ = self.trigger_stop_raw();
            }
            if let Some(sym) = self.handles.in_testing.clone() {
                let _ = self.write_symbol_bool(&sym, false);
            }
        }
        self.transport = None;
        self.virtual_transport = false;
        self.claimed = false;
        self.commanded_target = None;
        self.handles = ResolvedPlcHandles::default();
        self.last_feedback = None;
        self.last_dut = dut;
        self.last_action = Some("已断开台架 PLC 连接".into());
        self.status(dut)
    }

    fn record_err<T>(&mut self, res: Result<T, String>) -> Result<T, String> {
        if let Err(ref e) = res {
            self.last_error = Some(e.clone());
        } else {
            self.last_error = None;
        }
        res
    }

    fn resolve_first_optional(
        tr: &mut dyn AdsTransport,
        explicit: &str,
        candidates: &[&str],
    ) -> Option<AdsSymbolInfo> {
        if !explicit.trim().is_empty() {
            return tr.lookup_symbol(explicit.trim()).ok();
        }
        for &cand in candidates {
            if let Ok(sym) = tr.lookup_symbol(cand) {
                return Some(sym);
            }
        }
        None
    }

    fn resolve_symbols(&mut self) -> Result<(), String> {
        let tr = self
            .transport
            .as_mut()
            .ok_or_else(|| "尚未连接台架 PLC".to_owned())?;
        let (ads, _) = tr.read_state()?;
        if ads != ADS_STATE_RUN {
            return Err(format!("台架 PLC 未处于 RUN 状态 (ADS 状态码 {ads})"));
        }

        let mut h = ResolvedPlcHandles::default();
        let mut count = 0usize;
        let mut req = |name: &str, label: &str| -> Result<AdsSymbolInfo, String> {
            let sym = tr
                .lookup_symbol(name)
                .map_err(|e| format!("缺少必需 PLC 变量 {label} ({name}): {e}"))?;
            count += 1;
            Ok(sym)
        };

        h.load_running = Some(req(&self.config.sym_load_running, "负载运行状态")?);
        h.read_mode = Some(req(&self.config.sym_read_mode, "负载模式反馈")?);
        h.speed_disp = Some(req(&self.config.sym_speed_disp, "负载速度反馈")?);
        h.torque_disp = Some(req(&self.config.sym_torque_disp, "负载力矩反馈")?);
        h.axis_fault = Some(req(&self.config.sym_axis_fault, "负载故障代码")?);
        h.sys_fault = Some(req(&self.config.sym_sys_fault, "系统故障代码")?);
        h.cmd_err = Some(req(&self.config.sym_cmd_err, "命令错误标志")?);
        h.cyl_out_read = Some(req(&self.config.sym_cyl_out_read, "气缸输出回读")?);
        h.start_axis = Some(req(&self.config.sym_start_axis, "负载使能指令")?);
        h.stop_axis = Some(req(&self.config.sym_stop_axis, "负载停机指令")?);
        h.target_spd = Some(req(&self.config.sym_target_spd, "负载目标速度")?);
        h.target_torq = Some(req(&self.config.sym_target_torq, "负载目标力矩")?);
        h.cyl_out_write = Some(req(&self.config.sym_cyl_out_write, "气缸锁死指令")?);
        h.reset_alarm = Some(req(&self.config.sym_reset_alarm, "故障复位指令")?);

        if let Ok(base) = tr.lookup_symbol(&self.config.sym_read_base)
            && (1..=8192).contains(&base.size)
        {
            h.read_base = Some(base);
        }

        let mut opt_single = |name: &str, desc: &str| -> Option<AdsSymbolInfo> {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                return None;
            }
            match tr.lookup_symbol(trimmed) {
                Ok(sym) => {
                    count += 1;
                    Some(sym)
                }
                Err(_) => {
                    h.missing_optional.push(format!("{desc} ({trimmed})"));
                    None
                }
            }
        };

        h.drive_running = opt_single(&self.config.sym_drive_running, "驱动运行状态");
        h.joint_running = opt_single(&self.config.sym_joint_running, "关节运行状态");
        h.digit_in = opt_single(&self.config.sym_digit_in, "通用数字量输入");
        h.target_pct = opt_single(&self.config.sym_target_pct, "负载目标开度");
        h.in_testing = opt_single(&self.config.sym_in_testing, "测试占用标志");
        h.motor_switch = opt_single(&self.config.sym_motor_switch, "负载电机选择");

        h.pos_disp = Self::resolve_first_optional(
            tr.as_mut(),
            &self.config.sym_pos_disp,
            POS_READ_CANDIDATES,
        );
        h.write_mode = Self::resolve_first_optional(
            tr.as_mut(),
            &self.config.sym_write_mode,
            MODE_WRITE_CANDIDATES,
        );
        h.target_pos = Self::resolve_first_optional(
            tr.as_mut(),
            &self.config.sym_target_pos,
            POS_WRITE_CANDIDATES,
        );

        if (h.pos_disp.is_none() || h.write_mode.is_none() || h.target_pos.is_none())
            && let Ok(exported) = tr.upload_symbols()
        {
            if h.pos_disp.is_none() {
                h.pos_disp = exported
                    .iter()
                    .find(|s| {
                        let low = s.name.to_ascii_lowercase();
                        low.starts_with(".rmtint.read.")
                            && (low.contains("posdisp") || low.contains("actpos"))
                            && (s.plc_type == "REAL" || s.plc_type == "LREAL")
                    })
                    .cloned();
            }
            if h.write_mode.is_none() {
                h.write_mode = exported
                    .iter()
                    .find(|s| {
                        let low = s.name.to_ascii_lowercase();
                        low.starts_with(".rmtint.write.")
                            && (low.contains("pidmode") || low.contains("ctrlmode"))
                            && matches!(s.size, 1 | 2 | 4)
                    })
                    .cloned();
            }
            if h.target_pos.is_none() {
                h.target_pos = exported
                    .iter()
                    .find(|s| {
                        let low = s.name.to_ascii_lowercase();
                        low.starts_with(".rmtint.write.")
                            && (low.contains("targetpos") || low.contains("setpos"))
                            && (s.plc_type == "REAL" || s.plc_type == "LREAL")
                    })
                    .cloned();
            }
        }

        if h.pos_disp.is_some() {
            count += 1;
        } else {
            h.missing_optional.push("负载角度反馈 (posDisp)".into());
        }
        if h.write_mode.is_some() {
            count += 1;
        } else {
            h.missing_optional.push("负载模式写入 (pidMode)".into());
        }
        if h.target_pos.is_some() {
            count += 1;
        } else {
            h.missing_optional.push("负载目标角度 (targetPos)".into());
        }

        h.resolved_count = count;
        self.handles = h;
        Ok(())
    }

    fn read_sym_bytes(
        tr: &mut dyn AdsTransport,
        base_block: Option<(&AdsSymbolInfo, &[u8])>,
        sym: &AdsSymbolInfo,
    ) -> Result<Vec<u8>, String> {
        if let Some((base, block)) = base_block
            && sym.group == base.group
            && let Some(rel) = sym.offset.checked_sub(base.offset)
        {
            let start = rel as usize;
            if let Some(end) = start.checked_add(sym.size)
                && end <= block.len()
            {
                return Ok(block[start..end].to_vec());
            }
        }
        tr.read_bytes(sym.group, sym.offset, sym.size)
    }

    pub fn poll(&mut self, dut: DutSafetySnapshot) -> Result<ZhifangStatusSnapshot, String> {
        self.last_dut = dut;
        let res = self.poll_inner();
        match res {
            Ok(fb) => {
                if !fb.plc_running && self.claimed {
                    self.claimed = false;
                    self.commanded_target = None;
                }
                self.last_feedback = Some(fb);
                self.last_error = None;
                Ok(self.status(dut))
            }
            Err(err) => {
                self.last_feedback = None;
                if self.claimed {
                    self.claimed = false;
                    self.commanded_target = None;
                }
                self.last_error = Some(err.clone());
                Err(err)
            }
        }
    }

    fn poll_inner(&mut self) -> Result<ZhifangPlcFeedback, String> {
        let start = Instant::now();
        let tr = self
            .transport
            .as_mut()
            .ok_or_else(|| "尚未连接台架 PLC".to_owned())?;
        let (ads_state, device_state) = tr.read_state()?;
        let plc_running = ads_state == ADS_STATE_RUN;
        if !plc_running {
            return Err(format!(
                "台架 PLC 未处于 RUN 状态 (ADS 状态码 {ads_state}), 已使反馈失效并撤销控制权"
            ));
        }

        let base_buf = if let Some(ref base) = self.handles.read_base {
            Some(tr.read_bytes(base.group, base.offset, base.size)?)
        } else {
            None
        };
        let base_pair = self.handles.read_base.as_ref().zip(base_buf.as_deref());

        let req_bool =
            |tr: &mut dyn AdsTransport, opt: &Option<AdsSymbolInfo>| -> Result<bool, String> {
                let sym = opt.as_ref().ok_or("符号句柄未初始化")?;
                let b = Self::read_sym_bytes(tr, base_pair, sym)?;
                decode_bool(sym, &b)
            };
        let req_u32 =
            |tr: &mut dyn AdsTransport, opt: &Option<AdsSymbolInfo>| -> Result<u32, String> {
                let sym = opt.as_ref().ok_or("符号句柄未初始化")?;
                let b = Self::read_sym_bytes(tr, base_pair, sym)?;
                decode_u32_any(sym, &b)
            };
        let req_f64 =
            |tr: &mut dyn AdsTransport, opt: &Option<AdsSymbolInfo>| -> Result<f64, String> {
                let sym = opt.as_ref().ok_or("符号句柄未初始化")?;
                let b = Self::read_sym_bytes(tr, base_pair, sym)?;
                decode_f64_any(sym, &b)
            };

        let load_running = req_bool(tr.as_mut(), &self.handles.load_running)?;
        let load_mode_code = req_u32(tr.as_mut(), &self.handles.read_mode)? as u16;
        let speed_rpm = req_f64(tr.as_mut(), &self.handles.speed_disp)?;
        let torque_nm = req_f64(tr.as_mut(), &self.handles.torque_disp)?;
        let axis_fault = req_u32(tr.as_mut(), &self.handles.axis_fault)?;
        let system_fault = req_u32(tr.as_mut(), &self.handles.sys_fault)?;
        let command_error = req_bool(tr.as_mut(), &self.handles.cmd_err)?;
        let cyl_read_bit = req_bool(tr.as_mut(), &self.handles.cyl_out_read)?;
        let cyl_write_bit = self.handles.cyl_out_write.as_ref().and_then(|s| {
            tr.read_bytes(s.group, s.offset, s.size)
                .ok()
                .and_then(|b| decode_bool(s, &b).ok())
        });
        let cylinder_output_bit = match cyl_write_bit {
            Some(wb) => {
                if self.config.cylinder_active_high {
                    wb || cyl_read_bit
                } else {
                    wb
                }
            }
            None => cyl_read_bit,
        };

        let drive_running = self.handles.drive_running.as_ref().and_then(|s| {
            Self::read_sym_bytes(tr.as_mut(), base_pair, s)
                .ok()
                .and_then(|b| decode_bool(s, &b).ok())
        });
        let joint_running = self.handles.joint_running.as_ref().and_then(|s| {
            Self::read_sym_bytes(tr.as_mut(), base_pair, s)
                .ok()
                .and_then(|b| decode_bool(s, &b).ok())
        });
        let position_deg = self.handles.pos_disp.as_ref().and_then(|s| {
            Self::read_sym_bytes(tr.as_mut(), base_pair, s)
                .ok()
                .and_then(|b| decode_f64_any(s, &b).ok())
        });

        let digital_inputs = if let Some(ref di_sym) = self.handles.digit_in
            && di_sym.size >= 16
            && let Ok(bytes) = Self::read_sym_bytes(tr.as_mut(), base_pair, di_sym)
        {
            let mut mask = 0u16;
            for (i, &byte) in bytes.iter().take(16).enumerate() {
                if byte != 0 {
                    mask |= 1u16 << i;
                }
            }
            Some(mask)
        } else {
            None
        };

        let target_spd_rpm = self.handles.target_spd.as_ref().and_then(|s| {
            tr.read_bytes(s.group, s.offset, s.size)
                .ok()
                .and_then(|b| decode_f64_any(s, &b).ok())
        });
        let target_torq_nm = self.handles.target_torq.as_ref().and_then(|s| {
            tr.read_bytes(s.group, s.offset, s.size)
                .ok()
                .and_then(|b| decode_f64_any(s, &b).ok())
        });
        let target_pos_deg = self.handles.target_pos.as_ref().and_then(|s| {
            tr.read_bytes(s.group, s.offset, s.size)
                .ok()
                .and_then(|b| decode_f64_any(s, &b).ok())
        });
        let in_testing = self.handles.in_testing.as_ref().and_then(|s| {
            tr.read_bytes(s.group, s.offset, s.size)
                .ok()
                .and_then(|b| decode_bool(s, &b).ok())
        });
        let motor_switch = self.handles.motor_switch.as_ref().and_then(|s| {
            tr.read_bytes(s.group, s.offset, s.size)
                .ok()
                .and_then(|b| decode_u32_any(s, &b).ok().map(|v| v as u16))
        });

        let (ads_after, _) = tr.read_state()?;
        if ads_after != ADS_STATE_RUN {
            return Err("ADS 采样期间 PLC 退出 RUN 状态, 已丢弃结果".into());
        }
        if start.elapsed() > Duration::from_secs(2) {
            return Err("ADS 单次采样耗时超过 2 秒, 已按过期数据丢弃".into());
        }

        let cylinder_commanded_lock = if self.config.cylinder_active_high {
            cylinder_output_bit
        } else {
            !cylinder_output_bit
        };

        let locked_limit = self
            .config
            .locked_di_index
            .and_then(|idx| digital_inputs.map(|m| (m & (1u16 << idx)) != 0));
        let released_limit = self
            .config
            .released_di_index
            .and_then(|idx| digital_inputs.map(|m| (m & (1u16 << idx)) != 0));

        let cylinder_state = match (locked_limit, released_limit) {
            (Some(true), Some(true)) => ZhifangCylinderState::Conflict,
            (Some(true), Some(false)) => ZhifangCylinderState::Locked,
            (Some(false), Some(true)) => ZhifangCylinderState::Released,
            (Some(false), Some(false)) => ZhifangCylinderState::Unknown,
            (Some(true), None) => ZhifangCylinderState::Locked,
            (None, Some(true)) => ZhifangCylinderState::Released,
            _ => ZhifangCylinderState::Unknown,
        };

        let load_stationary = speed_rpm.abs() <= self.config.standstill_rpm;
        let unloaded = torque_nm.abs() <= self.config.unloaded_torque_nm;

        Ok(ZhifangPlcFeedback {
            ads_state,
            device_state,
            plc_running,
            load_running,
            load_stationary,
            drive_running,
            joint_running,
            unloaded,
            load_mode_code,
            position_deg,
            speed_rpm,
            torque_nm,
            target_pos_deg,
            target_spd_rpm,
            target_torq_nm,
            axis_fault,
            system_fault,
            command_error,
            cylinder_output_bit,
            cylinder_commanded_lock,
            locked_limit,
            released_limit,
            cylinder_state,
            digital_inputs,
            in_testing,
            motor_switch,
        })
    }

    fn write_symbol_bool(&mut self, sym: &AdsSymbolInfo, value: bool) -> Result<(), String> {
        let tr = self
            .transport
            .as_mut()
            .ok_or_else(|| "尚未连接台架 PLC".to_owned())?;
        let bytes = encode_bool(sym, value)?;
        tr.write_bytes(sym.group, sym.offset, &bytes)
    }

    fn write_symbol_u16(&mut self, sym: &AdsSymbolInfo, value: u16) -> Result<(), String> {
        let tr = self
            .transport
            .as_mut()
            .ok_or_else(|| "尚未连接台架 PLC".to_owned())?;
        let bytes = encode_u16_any(sym, value)?;
        tr.write_bytes(sym.group, sym.offset, &bytes)
    }

    fn write_symbol_f64(&mut self, sym: &AdsSymbolInfo, value: f64) -> Result<(), String> {
        let tr = self
            .transport
            .as_mut()
            .ok_or_else(|| "尚未连接台架 PLC".to_owned())?;
        let bytes = encode_f64_any(sym, value)?;
        tr.write_bytes(sym.group, sym.offset, &bytes)
    }

    fn zero_motion_targets_raw(&mut self) -> Result<(), String> {
        if let Some(spd) = self.handles.target_spd.clone() {
            self.write_symbol_f64(&spd, 0.0)?;
        }
        if let Some(trq) = self.handles.target_torq.clone() {
            self.write_symbol_f64(&trq, 0.0)?;
        }
        self.commanded_target = None;
        Ok(())
    }

    fn trigger_stop_raw(&mut self) -> Result<(), String> {
        let start_sym = self
            .handles
            .start_axis
            .clone()
            .ok_or("缺少 startAxis 符号句柄")?;
        let stop_sym = self
            .handles
            .stop_axis
            .clone()
            .ok_or("缺少 stopAxis 符号句柄")?;
        let _ = self.zero_motion_targets_raw();
        self.write_symbol_bool(&start_sym, false)?;
        self.write_symbol_bool(&stop_sym, true)?;
        if !self.virtual_transport {
            thread::sleep(Duration::from_millis(self.config.pulse_ms));
        }
        self.write_symbol_bool(&stop_sym, false)?;
        Ok(())
    }

    fn verify_both_sides_at_rest(
        &self,
        fb: &ZhifangPlcFeedback,
        dut: DutSafetySnapshot,
        require_unloaded: bool,
    ) -> Result<(), String> {
        if fb.load_running {
            return Err("负载伺服仍处于运行/使能状态, 请先执行负载停机".into());
        }
        if !fb.load_stationary {
            return Err(format!(
                "负载轴尚未停稳 (当前速度 {:.2} rpm, 阈值 {:.2} rpm)",
                fb.speed_rpm, self.config.standstill_rpm
            ));
        }
        if fb.drive_running == Some(true) || fb.joint_running == Some(true) {
            return Err("PLC 报告驱动侧或被测关节仍在运行, 拒绝执行机械动作".into());
        }
        if dut.connected && dut.enabled {
            return Err("RTLink 连接的被测关节仍处于使能状态, 请先将关节失能".into());
        }
        if dut.connected && !dut.stationary {
            return Err(format!(
                "被测关节尚未停稳 (当前速度 {:.2} rpm)",
                dut.velocity_rpm
            ));
        }
        if require_unloaded && !fb.unloaded {
            return Err(format!(
                "轴系仍存在残余力矩 ({:.2} N.m, 阈值 {:.2} N.m)",
                fb.torque_nm, self.config.unloaded_torque_nm
            ));
        }
        Ok(())
    }

    fn verify_cylinder_clear_for_motion(&self, fb: &ZhifangPlcFeedback) -> Result<(), String> {
        if fb.cylinder_commanded_lock {
            return Err("气缸锁死输出当前处于激活状态, 请先松开气缸".into());
        }
        match fb.cylinder_state {
            ZhifangCylinderState::Locked => {
                return Err("气缸锁紧限位有效, 严禁使能或驱动负载电机".into());
            }
            ZhifangCylinderState::Conflict => {
                return Err("气缸锁紧与松开两路限位同时有效, 请检查传感器接线".into());
            }
            ZhifangCylinderState::Unknown
                if self.config.locked_di_index.is_some()
                    || self.config.released_di_index.is_some() =>
            {
                return Err("气缸未收到松开到位限位信号, 拒绝使能负载".into());
            }
            _ => {}
        }
        Ok(())
    }

    pub fn claim(&mut self, dut: DutSafetySnapshot) -> Result<ZhifangStatusSnapshot, String> {
        let res = (|| -> Result<ZhifangStatusSnapshot, String> {
            self.poll(dut)?;
            let fb = self.last_feedback.clone().ok_or("无法获取有效 PLC 反馈")?;
            if fb.axis_fault != 0 || fb.system_fault != 0 {
                return Err(format!(
                    "台架存在未清除故障 (轴故障={}, 系统故障={}), 请先核对并执行故障复位",
                    fb.axis_fault, fb.system_fault
                ));
            }
            self.verify_both_sides_at_rest(&fb, dut, false)?;
            if let Some(sym) = self.handles.in_testing.clone() {
                self.write_symbol_bool(&sym, true)?;
            }
            self.claimed = true;
            self.commanded_target = None;
            let _ = self.poll(dut);
            self.last_action = Some("已取得台架控制权".into());
            Ok(self.status(dut))
        })();
        self.record_err(res)
    }

    pub fn release_control(
        &mut self,
        dut: DutSafetySnapshot,
    ) -> Result<ZhifangStatusSnapshot, String> {
        let res = (|| -> Result<ZhifangStatusSnapshot, String> {
            if !self.claimed {
                return Err("当前未持有台架控制权".into());
            }
            self.poll(dut)?;
            let fb = self.last_feedback.clone().ok_or("无法获取有效 PLC 反馈")?;
            self.verify_both_sides_at_rest(&fb, dut, false)?;
            self.zero_motion_targets_raw()?;
            if let Some(sym) = self.handles.in_testing.clone() {
                self.write_symbol_bool(&sym, false)?;
            }
            self.claimed = false;
            let _ = self.poll(dut);
            self.last_action = Some("已交还台架控制权并清零目标".into());
            Ok(self.status(dut))
        })();
        self.record_err(res)
    }

    pub fn enable_load(&mut self, dut: DutSafetySnapshot) -> Result<ZhifangStatusSnapshot, String> {
        let res = (|| -> Result<ZhifangStatusSnapshot, String> {
            if !self.claimed {
                return Err("尚未取得台架控制权".into());
            }
            self.poll(dut)?;
            let fb = self.last_feedback.clone().ok_or("无法获取有效 PLC 反馈")?;
            if fb.axis_fault != 0 || fb.system_fault != 0 || fb.command_error {
                return Err(format!(
                    "PLC 存在故障或指令错误 (轴故障={}, 系统故障={})",
                    fb.axis_fault, fb.system_fault
                ));
            }
            self.verify_cylinder_clear_for_motion(&fb)?;
            self.verify_both_sides_at_rest(&fb, dut, true)?;

            self.zero_motion_targets_raw()?;
            let start_sym = self
                .handles
                .start_axis
                .clone()
                .ok_or("缺少 startAxis 符号句柄")?;
            let stop_sym = self
                .handles
                .stop_axis
                .clone()
                .ok_or("缺少 stopAxis 符号句柄")?;
            self.write_symbol_bool(&stop_sym, false)?;
            self.write_symbol_bool(&start_sym, false)?;
            self.write_symbol_bool(&start_sym, true)?;
            if self.config.trigger_kind == ZhifangTriggerKind::Pulse {
                if !self.virtual_transport {
                    thread::sleep(Duration::from_millis(self.config.pulse_ms));
                }
                self.write_symbol_bool(&start_sym, false)?;
            }
            self.poll(dut)?;
            self.last_action = Some("负载伺服已使能".into());
            Ok(self.status(dut))
        })();
        self.record_err(res)
    }

    pub fn stop_load(&mut self, dut: DutSafetySnapshot) -> Result<ZhifangStatusSnapshot, String> {
        let res = (|| -> Result<ZhifangStatusSnapshot, String> {
            if self.transport.is_none() {
                return Err("尚未连接台架 PLC".into());
            }
            self.trigger_stop_raw()?;
            self.poll(dut)?;
            self.last_action = Some("已下发负载停机指令并清零目标".into());
            Ok(self.status(dut))
        })();
        self.record_err(res)
    }

    pub fn select_mode(
        &mut self,
        mode: ZhifangControlMode,
        dut: DutSafetySnapshot,
    ) -> Result<ZhifangStatusSnapshot, String> {
        let res = (|| -> Result<ZhifangStatusSnapshot, String> {
            if !self.claimed {
                return Err("尚未取得台架控制权".into());
            }
            self.poll(dut)?;
            let fb = self.last_feedback.clone().ok_or("无法获取有效 PLC 反馈")?;
            self.verify_both_sides_at_rest(&fb, dut, false)?;
            if mode == ZhifangControlMode::Position && self.handles.target_pos.is_none() {
                return Err("当前台架 PLC 未导出负载目标位置变量".into());
            }
            self.zero_motion_targets_raw()?;
            if let Some(wm) = self.handles.write_mode.clone() {
                let code = self.config.mode_code_for(mode);
                self.write_symbol_u16(&wm, code)?;
            }
            self.selected_mode = mode;
            self.commanded_target = None;
            self.poll(dut)?;
            self.last_action = Some(format!("已切换为{}模式", mode.label()));
            Ok(self.status(dut))
        })();
        self.record_err(res)
    }

    pub fn set_target(
        &mut self,
        mode: ZhifangControlMode,
        value: f64,
        dut: DutSafetySnapshot,
    ) -> Result<ZhifangStatusSnapshot, String> {
        let res = (|| -> Result<ZhifangStatusSnapshot, String> {
            if !self.claimed {
                return Err("尚未取得台架控制权".into());
            }
            if !value.is_finite() {
                return Err("目标数值必须为有限实数".into());
            }
            if mode != self.selected_mode {
                return Err(format!(
                    "目标类型 ({}) 与当前已选模式 ({}) 不符",
                    mode.label(),
                    self.selected_mode.label()
                ));
            }
            self.poll(dut)?;
            let fb = self.last_feedback.clone().ok_or("无法获取有效 PLC 反馈")?;
            if !fb.load_running {
                return Err("请先点击负载使能后再下发目标".into());
            }
            if fb.axis_fault != 0 || fb.system_fault != 0 || fb.command_error {
                return Err("台架存在故障或命令错误, 拒绝下发目标".into());
            }
            self.verify_cylinder_clear_for_motion(&fb)?;

            match mode {
                ZhifangControlMode::Position => {
                    if value.abs() > self.config.max_position_deg {
                        return Err(format!(
                            "目标角度 {:.2} deg 超出限幅 (±{:.2} deg)",
                            value, self.config.max_position_deg
                        ));
                    }
                    let sym = self
                        .handles
                        .target_pos
                        .clone()
                        .ok_or("当前 PLC 未导出负载目标位置变量")?;
                    self.write_symbol_f64(&sym, value)?;
                }
                ZhifangControlMode::Speed => {
                    if value.abs() > self.config.max_speed_rpm {
                        return Err(format!(
                            "目标速度 {:.2} rpm 超出限幅 (±{:.2} rpm)",
                            value, self.config.max_speed_rpm
                        ));
                    }
                    if let Some(trq) = self.handles.target_torq.clone() {
                        self.write_symbol_f64(&trq, 0.0)?;
                    }
                    let sym = self
                        .handles
                        .target_spd
                        .clone()
                        .ok_or("缺少 targetSpd 符号句柄")?;
                    self.write_symbol_f64(&sym, value)?;
                }
                ZhifangControlMode::Torque => {
                    if value.abs() > self.config.max_torque_nm {
                        return Err(format!(
                            "目标力矩 {:.3} N.m 超出限幅 (±{:.3} N.m)",
                            value, self.config.max_torque_nm
                        ));
                    }
                    if let Some(spd) = self.handles.target_spd.clone() {
                        self.write_symbol_f64(&spd, 0.0)?;
                    }
                    let sym = self
                        .handles
                        .target_torq
                        .clone()
                        .ok_or("缺少 targetTorq 符号句柄")?;
                    self.write_symbol_f64(&sym, value)?;
                }
            }
            self.commanded_target = Some(value);
            self.poll(dut)?;
            self.last_action = Some(format!(
                "已下发{}目标: {:.3} {}",
                mode.label(),
                value,
                mode.unit()
            ));
            Ok(self.status(dut))
        })();
        self.record_err(res)
    }

    pub fn zero_target(&mut self, dut: DutSafetySnapshot) -> Result<ZhifangStatusSnapshot, String> {
        let res = (|| -> Result<ZhifangStatusSnapshot, String> {
            if self.transport.is_none() {
                return Err("尚未连接台架 PLC".into());
            }
            self.zero_motion_targets_raw()?;
            self.poll(dut)?;
            self.last_action = Some("已将目标清零".into());
            Ok(self.status(dut))
        })();
        self.record_err(res)
    }

    pub fn set_cylinder(
        &mut self,
        lock: bool,
        dut: DutSafetySnapshot,
    ) -> Result<ZhifangStatusSnapshot, String> {
        let res = (|| -> Result<ZhifangStatusSnapshot, String> {
            if lock && !self.claimed {
                return Err("尚未取得台架控制权".into());
            }
            self.poll(dut)?;
            let fb = self.last_feedback.clone().ok_or("无法获取有效 PLC 反馈")?;
            if fb.cylinder_state == ZhifangCylinderState::Conflict {
                return Err("气缸两路限位同时有效, 拒绝驱动电磁阀".into());
            }
            self.verify_both_sides_at_rest(&fb, dut, lock)?;

            let raw_bit = if self.config.cylinder_active_high {
                lock
            } else {
                !lock
            };
            let cyl_sym = self
                .handles
                .cyl_out_write
                .clone()
                .ok_or("缺少气缸输出符号句柄")?;
            self.write_symbol_bool(&cyl_sym, raw_bit)?;
            self.poll(dut)?;
            self.last_action = Some(if lock {
                "已下发气缸锁死指令".into()
            } else {
                "已下发气缸松开指令".into()
            });
            Ok(self.status(dut))
        })();
        self.record_err(res)
    }

    pub fn reset_alarm(&mut self, dut: DutSafetySnapshot) -> Result<ZhifangStatusSnapshot, String> {
        let res = (|| -> Result<ZhifangStatusSnapshot, String> {
            self.poll(dut)?;
            let fb = self.last_feedback.clone().ok_or("无法获取有效 PLC 反馈")?;
            if fb.load_running {
                return Err("负载仍处于运行状态, 请先失能后再执行复位".into());
            }
            let rst_sym = self
                .handles
                .reset_alarm
                .clone()
                .ok_or("缺少 resetAlarm 符号句柄")?;
            self.write_symbol_bool(&rst_sym, false)?;
            self.write_symbol_bool(&rst_sym, true)?;
            if !self.virtual_transport {
                thread::sleep(Duration::from_millis(self.config.pulse_ms));
            }
            self.write_symbol_bool(&rst_sym, false)?;
            self.poll(dut)?;
            self.last_action = Some("已发送 PLC 故障复位脉冲".into());
            Ok(self.status(dut))
        })();
        self.record_err(res)
    }

    pub fn scan_symbols(&mut self, filter: &str) -> Result<Value, String> {
        let tr = self
            .transport
            .as_mut()
            .ok_or_else(|| "尚未连接台架 PLC".to_owned())?;
        let needle = filter.trim().to_ascii_lowercase();
        let all = tr.upload_symbols()?;
        let total = all.len();
        let matched: Vec<AdsSymbolInfo> = all
            .into_iter()
            .filter(|s| {
                needle.is_empty()
                    || s.name.to_ascii_lowercase().contains(&needle)
                    || s.comment.to_lowercase().contains(&needle)
            })
            .take(250)
            .collect();
        Ok(json!({
            "totalExported": total,
            "returned": matched.len(),
            "symbols": matched,
        }))
    }
}
