use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const RTLINK_PROTOCOL_VERSION: u64 = 7;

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
pub struct DiagnosticFrame {
    pub boot: u32,
    pub faults: [u32; 5],
    pub warnings: [u32; 5],
    pub channels: Vec<ChannelStatistics>,
    pub timing: Option<InterruptTiming>,
    pub alert: Option<SubsystemAlert>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<SoundDiagnostics>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu: Option<CpuLoadDiagnostics>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub storage: BTreeMap<String, StorageUsage>,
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
