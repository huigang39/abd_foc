use serde::{Deserialize, Serialize};

pub const RTCODE_PROTOCOL_VERSION: u64 = 1;
pub const RTLINK_PROTOCOL_VERSION: u64 = 1;
pub const RTSCOPE_PROTOCOL_VERSION: u64 = 1;
pub const SAMPLE_BATCH_SCHEMA_VERSION: u32 = 1;
pub const WORKBENCH_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SampleChannelMeta {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub unit: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SampleBatch {
    pub schema_version: u32,
    pub channel_version: u64,
    pub seq: u64,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channels: Option<Vec<SampleChannelMeta>>,
    pub row_stride: usize,
    pub rows_b64: String,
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
