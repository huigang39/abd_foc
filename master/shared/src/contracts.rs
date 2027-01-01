use serde::{Deserialize, Serialize};

pub const RTCODE_PROTOCOL_VERSION: u64 = 1;
pub const RTLINK_PROTOCOL_VERSION: u64 = 2;
pub const RTSCOPE_PROTOCOL_VERSION: u64 = 1;
pub const SAMPLE_BATCH_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SampleChannelMeta {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub unit: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis_group: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dashed: Option<bool>,
}

impl SampleChannelMeta {
    pub fn named(name: impl Into<String>, unit: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            unit: unit.into(),
            ..Default::default()
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceCapabilities {
    pub can_pdo_read: bool,
    pub can_pdo_write: bool,
    pub can_sdo_read: bool,
    pub can_sdo_write: bool,
    pub can_sdo_save: bool,
    pub can_sdo_restore: bool,
    pub can_update_transfer: bool,
    pub is_external: bool,
}

pub fn classify_pdo_channel_dashed(
    id: &str,
    group: Option<&str>,
    label: Option<&str>,
) -> Option<bool> {
    if let Some(grp) = group.map(str::trim).filter(|s| !s.is_empty()) {
        if grp.starts_with("TxPDO") {
            return Some(false);
        }
        if grp.starts_with("RxPDO") || grp.contains("下发") {
            return Some(true);
        }
    }
    if let Some(lbl) = label.map(str::trim).filter(|s| !s.is_empty()) {
        if lbl.starts_with("Tx ") {
            return Some(false);
        }
        if lbl.starts_with("Rx ") || lbl.starts_with("下发") {
            return Some(true);
        }
    }
    if id.starts_with("rx_")
        || id.starts_with("cmd_")
        || id.ends_with("_ref")
        || id.contains("_ref_")
        || matches!(
            id,
            "controlword"
                | "mode"
                | "target"
                | "velocity_ff"
                | "torque_ff"
                | "cal_command"
                | "cal_confirm"
                | "pd_kp"
                | "pd_kd"
                | "velocity_kp"
                | "velocity_ki"
                | "position_kp"
                | "torque_kt"
                | "torque_ks"
                | "torque_kv"
                | "torque_limit"
                | "sensor_streaming"
        )
    {
        return Some(true);
    }
    if id.starts_with("zhifang_target_") {
        return Some(true);
    }
    if id.starts_with("tx_") || id.starts_with("zhifang_") {
        return Some(false);
    }
    None
}

pub fn is_default_dashed_channel(id: &str, group: Option<&str>, label: Option<&str>) -> bool {
    classify_pdo_channel_dashed(id, group, label).unwrap_or(false)
}
