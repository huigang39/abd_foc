use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub use crate::contracts::RTLINK_PROTOCOL_VERSION;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelStatistics {
    pub model: u8,
    pub valid_frames: u32,
    pub checksum_failures: u32,
    pub timeout_events: u32,
    pub missing_responses: Option<u32>,
    pub uart_errors: u32,
    pub last_valid_age_us: Option<u32>,
    pub present: bool,
    pub valid: bool,
    pub device_status: u32,
    pub status_supported: bool,
    pub status_received: bool,
    pub estimated_loss: bool,
    pub sample_period_us: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InterruptTiming {
    pub latest_us: f64,
    pub window_max_us: f64,
    pub maximum_us: f64,
    pub average_ns: u32,
    pub period_us: u32,
    pub budget_us: f64,
    pub samples: u32,
    pub overruns: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubsystemAlert {
    pub stage: u32,
    pub code: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageUsage {
    pub address: u32,
    pub capacity_bytes: u32,
    pub written_bytes: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub readonly: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundDiagnostics {
    pub amplitude_a: f32,
    pub available_a: f32,
    pub current_limit_a: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CpuLoadDiagnostics {
    pub background_busy_bp: u32,
    pub background_peak_us: u32,
    pub background_skipped: u32,
    pub communication_skipped: u32,
    pub communication_hz: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleProfileEntry {
    pub id: u8,
    pub key: String,
    pub label: String,
    pub domain: String,
    pub calls: u32,
    pub latest_us: f64,
    pub min_us: f64,
    pub max_us: f64,
    pub avg_us: f64,
    pub total_us: f64,
    pub budget_us: u16,
    pub overruns: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfilingDiagnostics {
    pub enabled: bool,
    pub counter_hz: u32,
    pub generation: u32,
    pub modules: Vec<ModuleProfileEntry>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeEventEntry {
    pub sequence: u32,
    pub timestamp_us: u32,
    pub domain: String,
    pub level: String,
    pub kind: String,
    pub label: String,
    pub sub: u8,
    pub code: u32,
    pub detail: u32,
    pub summary: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventLogDiagnostics {
    pub enabled: bool,
    pub capacity: u32,
    pub isr_count: u8,
    pub fg_count: u8,
    pub isr_dropped: u32,
    pub fg_dropped: u32,
    pub isr_latest_seq: u32,
    pub fg_latest_seq: u32,
    pub events: Vec<RuntimeEventEntry>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GwCalibrationAxisResult {
    pub nsin_vpp: i16,
    pub nsin_offset: i16,
    pub ncos_vpp: i16,
    pub ncos_offset: i16,
    pub msin_vpp: i16,
    pub msin_offset: i16,
    pub mcos_vpp: i16,
    pub mcos_offset: i16,
    pub err: i16,
}

impl GwCalibrationAxisResult {
    pub fn from_words(words: [u32; 5]) -> Self {
        let lo = |w: u32| (w & 0xffff) as u16 as i16;
        let hi = |w: u32| ((w >> 16) & 0xffff) as u16 as i16;
        Self {
            nsin_vpp: lo(words[0]),
            nsin_offset: hi(words[0]),
            ncos_vpp: lo(words[1]),
            ncos_offset: hi(words[1]),
            msin_vpp: lo(words[2]),
            msin_offset: hi(words[2]),
            mcos_vpp: lo(words[3]),
            mcos_offset: hi(words[3]),
            err: lo(words[4]),
        }
    }

    pub fn format_summary(&self, counts_per_rev: u32) -> String {
        let amp = |v: i16| f64::from(v) * 0.223;
        let off = |v: i16| f64::from(v) * 0.446;
        let angle = if counts_per_rev > 0 {
            format!(
                "{:.3}° (ERR={})",
                f64::from(self.err) / f64::from(counts_per_rev) * 360.0,
                self.err
            )
        } else {
            format!("ERR={}", self.err)
        };
        format!(
            "Nsin {:.1} mV (中心 {:.1} mV), Ncos {:.1} mV (中心 {:.1} mV), Msin {:.1} mV (中心 {:.1} mV), Mcos {:.1} mV (中心 {:.1} mV), 主辅码道角度差 {angle}",
            amp(self.nsin_vpp),
            off(self.nsin_offset),
            amp(self.ncos_vpp),
            off(self.ncos_offset),
            amp(self.msin_vpp),
            off(self.msin_offset),
            amp(self.mcos_vpp),
            off(self.mcos_offset),
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GwCalibrationReport {
    pub sequence: u32,
    pub target: u8,
    pub stage: u8,
    pub error: u8,
    pub flags: u8,
    pub motor_fault_sts: u8,
    pub motor_fault_val: u16,
    pub output_fault_sts: u8,
    pub output_fault_val: u16,
    pub motor_counts_per_rev: u32,
    pub output_counts_per_rev: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motor: Option<GwCalibrationAxisResult>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<GwCalibrationAxisResult>,
}

fn format_gw_fault_detail(sts: u8, val: u16) -> Option<String> {
    match sts {
        0xe1 => Some(format!("0xE1 气隙过近 (幅值需小于 {val} mV)")),
        0xe2 => Some(format!("0xE2 气隙过远 (幅值需大于 {val} mV)")),
        0xe3 => Some(format!("0xE3 正余弦比值过低 ({val}%)")),
        0xe4 => Some(format!(
            "0xE4 主辅码道相对位置偏差过大 (需小于 {:.3})",
            f64::from(val) / 1000.0
        )),
        0xe5 => Some("0xE5 主辅码道方向相反".to_owned()),
        0xe6 => Some("0xE6 转动方向未锁定".to_owned()),
        0xe7 => Some(format!("0xE7 校准超时 ({val} ms)")),
        _ => None,
    }
}

impl GwCalibrationReport {
    pub fn from_words(words: &[u32; 16]) -> Self {
        let sequence = words[0];
        let meta = words[1];
        let target = (meta & 0xff) as u8;
        let stage = ((meta >> 8) & 0xff) as u8;
        let error = ((meta >> 16) & 0xff) as u8;
        let flags = ((meta >> 24) & 0xff) as u8;
        let motor_fault_sts = (words[2] & 0xff) as u8;
        let motor_fault_val = ((words[2] >> 16) & 0xffff) as u16;
        let output_fault_sts = (words[3] & 0xff) as u8;
        let output_fault_val = ((words[3] >> 16) & 0xffff) as u16;
        let motor_counts_per_rev = words[4];
        let output_counts_per_rev = words[5];
        let motor = ((flags & 2) != 0)
            .then(|| GwCalibrationAxisResult::from_words(words[6..11].try_into().unwrap()));
        let output = ((flags & 4) != 0)
            .then(|| GwCalibrationAxisResult::from_words(words[11..16].try_into().unwrap()));
        Self {
            sequence,
            target,
            stage,
            error,
            flags,
            motor_fault_sts,
            motor_fault_val,
            output_fault_sts,
            output_fault_val,
            motor_counts_per_rev,
            output_counts_per_rev,
            motor,
            output,
        }
    }

    pub fn format_log_entries(&self) -> Vec<(&'static str, String)> {
        let mut out = Vec::new();
        if (self.flags & 1) != 0 {
            let mut parts = Vec::new();
            if let Some(d) = format_gw_fault_detail(self.motor_fault_sts, self.motor_fault_val) {
                parts.push(format!("电机端: {d}"));
            }
            if let Some(d) = format_gw_fault_detail(self.output_fault_sts, self.output_fault_val) {
                parts.push(format!("减速机端: {d}"));
            }
            if !parts.is_empty() {
                out.push((
                    "error",
                    format!("弓望编码器校准故障详情 · {}", parts.join("; ")),
                ));
            }
        }
        if let Some(motor) = &self.motor {
            out.push((
                "info",
                format!(
                    "弓望电机端校准结果 · {}",
                    motor.format_summary(self.motor_counts_per_rev)
                ),
            ));
        }
        if let Some(output) = &self.output {
            out.push((
                "info",
                format!(
                    "弓望减速机端校准结果 · {}",
                    output.format_summary(self.output_counts_per_rev)
                ),
            ));
        }
        out
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticFrame {
    pub boot: u32,
    pub faults: [u32; 6],
    pub warnings: [u32; 6],
    pub channels: Vec<ChannelStatistics>,
    pub timing: Option<InterruptTiming>,
    pub alert: Option<SubsystemAlert>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<SoundDiagnostics>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu: Option<CpuLoadDiagnostics>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub storage: BTreeMap<String, StorageUsage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profiling: Option<ProfilingDiagnostics>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_log: Option<EventLogDiagnostics>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gw_calibration: Option<GwCalibrationReport>,
}

pub fn profiler_module_meta(id: u8) -> (&'static str, &'static str, &'static str) {
    match id {
        0 => ("isr.sample", "采样读取", "isr"),
        1 => ("isr.feedback", "反馈换算", "isr"),
        2 => ("isr.observer", "无感观测", "isr"),
        3 => ("isr.friction", "摩擦补偿", "isr"),
        4 => ("current.step", "电流环", "isr"),
        5 => ("isr.modulation", "空间矢量调制", "isr"),
        6 => ("isr.apply", "PWM 输出", "isr"),
        7 => ("isr.total", "FOC 中断总计", "isr"),
        8 => ("task.diagnostics", "故障诊断", "background"),
        9 => ("task.control", "控制环", "background"),
        10 => ("task.communication", "通信服务", "background"),
        11 => ("task.calibration", "自动校准", "background"),
        12 => ("task.temperature", "温度采样", "background"),
        13 => ("task.sound", "声音合成", "background"),
        14 => ("task.sdo", "参数服务", "background"),
        15 => ("task.feedback", "反馈发布", "background"),
        _ => ("unknown", "未知模块", "background"),
    }
}

pub fn runtime_event_from_raw(
    sequence: u32,
    timestamp_us: u32,
    meta: u32,
    code: u32,
    detail: u32,
) -> RuntimeEventEntry {
    let kind_id = (meta & 0xff) as u8;
    let domain_id = ((meta >> 8) & 0xff) as u8;
    let level_id = ((meta >> 16) & 0xff) as u8;
    let sub = ((meta >> 24) & 0xff) as u8;
    let domain = if domain_id == 0 { "isr" } else { "foreground" };
    let level = match level_id {
        2 => "error",
        1 => "warn",
        _ => "info",
    };
    let (kind, label) = match kind_id {
        1 => ("boot", "系统启动"),
        2 => ("reset", "系统复位"),
        3 => ("fault_set", "故障触发"),
        4 => ("fault_clear", "故障清除"),
        5 => ("warning_set", "预警触发"),
        6 => ("warning_clear", "预警清除"),
        7 => ("enable_change", "使能变化"),
        8 => ("comm_source", "通信切换"),
        9 => ("storage_result", "存储结果"),
        10 => ("timing_overrun", "周期超限"),
        11 => ("isr_fault", "中断故障"),
        _ => ("unknown", "未知事件"),
    };
    let summary = match kind_id {
        1 => format!("启动序号 #{detail} (状态 0x{code:X})"),
        2 => format!("复位原因 0x{code:X} (详情 0x{detail:X})"),
        3..=6 => format!("W{sub}:0x{code:08X} (故障码 0x{detail:04X})"),
        7 => format!("状态 0x{code:X} → 0x{detail:X}"),
        8 => {
            let source = match code {
                1 => "J-Link",
                2 => "EtherCAT",
                3 => "CAN-FD",
                4 => "共享内存",
                _ => "无",
            };
            format!("通信源: {source} (会话 0x{detail:08X})")
        }
        9 => {
            let store = match sub {
                1 => "参数区",
                2 => "校准区",
                3 => "故障日志区",
                _ => "存储区",
            };
            format!("{store} (结果 0x{code:X}, 详情 0x{detail:X})")
        }
        10 => format!("耗时 {code} ticks (预算 {detail} ticks)"),
        11 => format!("中断故障位 0x{code:08X} (详情 0x{detail:X})"),
        _ => format!("代码 0x{code:X} (详情 0x{detail:X})"),
    };
    RuntimeEventEntry {
        sequence,
        timestamp_us,
        domain: domain.to_owned(),
        level: level.to_owned(),
        kind: kind.to_owned(),
        label: label.to_owned(),
        sub,
        code,
        detail,
        summary,
    }
}

pub const TORQUE_SENSOR_MODELS: [(u8, &str, &str); 4] = [
    (1, "LD", "蓝点"),
    (2, "SMH", "三木禾"),
    (3, "KW", "坤维"),
    (4, "XH", "星汇"),
];

pub const NTC_MODELS: [(u8, &str, &str); 4] = [
    (1, "PT5_25E2", "PT5-25E2"),
    (2, "NCP15XV103J03RC", "NCP15XV103J03RC"),
    (3, "CA_NTC24C018", "CA-NTC24C018"),
    (4, "B3900_100K", "100kΩ B3900"),
];

pub fn torque_sensor_id(model: &str) -> Option<u8> {
    let key = model.trim_start_matches("MC_TOR_SENSOR_");
    TORQUE_SENSOR_MODELS
        .iter()
        .find(|v| key.eq_ignore_ascii_case(v.1))
        .map(|v| v.0)
}

pub fn torque_sensor_label(id: u8) -> Option<&'static str> {
    TORQUE_SENSOR_MODELS.iter().find(|v| v.0 == id).map(|v| v.2)
}

pub fn ntc_model_label(id: u8) -> Option<&'static str> {
    NTC_MODELS.iter().find(|v| v.0 == id).map(|v| v.2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gw_calibration_report_formats_fault_and_success_values() {
        let fault = GwCalibrationReport {
            sequence: 1,
            flags: 1 | 16,
            motor_fault_sts: 0xe1,
            motor_fault_val: 2600,
            output_fault_sts: 0xe4,
            output_fault_val: 125,
            ..Default::default()
        };
        let logs = fault.format_log_entries();
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].0, "error");
        assert!(logs[0].1.contains("2600 mV"));
        assert!(logs[0].1.contains("0.125"));

        let success = GwCalibrationReport {
            sequence: 2,
            flags: 2 | 4 | 8,
            motor_counts_per_rev: 524_288,
            output_counts_per_rev: 524_288,
            motor: Some(GwCalibrationAxisResult {
                nsin_vpp: 8000,
                nsin_offset: 100,
                ncos_vpp: 8100,
                ncos_offset: -50,
                msin_vpp: 7900,
                msin_offset: 20,
                mcos_vpp: 7950,
                mcos_offset: -10,
                err: 128,
            }),
            output: Some(GwCalibrationAxisResult {
                nsin_vpp: 8200,
                nsin_offset: 0,
                ncos_vpp: 8200,
                ncos_offset: 0,
                msin_vpp: 8100,
                msin_offset: 0,
                mcos_vpp: 8100,
                mcos_offset: 0,
                err: -64,
            }),
            ..Default::default()
        };
        let logs = success.format_log_entries();
        assert_eq!(logs.len(), 2);
        assert!(logs[0].1.contains("1784.0 mV"));
        assert!(logs[0].1.contains("44.6 mV"));
        assert!(logs[0].1.contains("0.088° (ERR=128)"));
        assert!(logs[1].1.contains("减速机端"));
        assert!(logs[1].1.contains("-0.044° (ERR=-64)"));
    }
}
