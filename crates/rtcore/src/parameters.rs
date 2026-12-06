#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
pub struct ParameterKey {
    pub id: u32,
    pub instance: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub enum ParameterValue {
    Float(f32),
    Bool(bool),
}
impl ParameterValue {
    pub fn number(self) -> f64 {
        match self {
            Self::Float(v) => f64::from(v),
            Self::Bool(v) => f64::from(u8::from(v)),
        }
    }
    pub fn wire(self) -> (u32, u32) {
        match self {
            Self::Float(v) => (1, v.to_bits()),
            Self::Bool(v) => (2, u32::from(v)),
        }
    }
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Parameter {
    pub key: ParameterKey,
    pub name: String,
    pub group: String,
    pub unit: String,
    pub value: ParameterValue,
    pub saved: ParameterValue,
    pub default: ParameterValue,
    pub minimum: f64,
    pub maximum: f64,
    pub disabled_only: bool,
    pub read_only: bool,
    pub calibration_result: bool,
}

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct ParameterSnapshot {
    pub available: bool,
    pub busy: bool,
    pub writing: bool,
    pub boot: u32,
    pub revision: u32,
    pub saved_revision: u32,
    pub operation: u64,
    pub storage_available: bool,
    pub storage_readonly: bool,
    pub flash_usage: Option<ParameterFlashUsage>,
    pub backup_flash: Option<BackupFlashUsage>,
    pub backup_history: Option<std::sync::Arc<BackupHistory>>,
    pub backup_record: Option<std::sync::Arc<BackupRecord>>,
    pub backup_error: Option<String>,
    pub dirty: bool,
    pub rejected_saved_values: bool,
    pub entries: Vec<Parameter>,
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct ParameterFlashUsage {
    pub written_bytes: u32,
    pub capacity_bytes: u32,
    pub occupied_bytes: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct BackupFlashRegion {
    pub address: u32,
    pub capacity_bytes: u32,
    pub written_bytes: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct BackupFlashUsage {
    pub regions: [BackupFlashRegion; 3],
    pub parameter_valid_bytes: Option<u32>,
}

#[derive(Clone, Debug, serde::Serialize)]
pub enum ParameterAction {
    Diagnostics,
    Refresh,
    BackupRead { region: u32, slot: u32, sequence: u64 },
    Apply {
        changes: Vec<(ParameterKey, ParameterValue)>,
        revision: u32,
    },
    Write {
        key: ParameterKey,
        value: ParameterValue,
        revision: u32,
    },
    Save {
        revision: u32,
    },
    RestoreSaved {
        revision: u32,
    },
    RestoreDefaults {
        revision: u32,
    },
}

impl ParameterAction {
    pub fn is_read_only(&self) -> bool {
        matches!(self, Self::Diagnostics | Self::Refresh | Self::BackupRead { .. })
    }
}

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct BackupHistory {
    pub regions: [Vec<BackupSlot>; 3],
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct BackupSlot {
    pub slot: u32,
    pub sequence: u64,
    pub state: u32,
    pub length: u32,
    pub checksum: u32,
    pub written_bytes: Option<u32>,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct BackupRecord {
    pub region: u32,
    pub slot: u32,
    pub sequence: u64,
    pub fields: Vec<BackupField>,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct BackupField {
    pub key: ParameterKey,
    pub kind: u32,
    pub generation: u64,
    pub bytes: Vec<u8>,
}

impl BackupRecord {
    pub fn decode(region: u32, slot: u32, sequence: u64, data: &[u8]) -> Result<Self, String> {
        if region > 2 || sequence == 0 || data.len() > 4096 {
            return Err("备份记录无效。".into());
        }
        let mut record = Self { region, slot, sequence, fields: Vec::new() };
        let mut cursor = 0;
        while cursor < data.len() {
            let h = data.get(cursor..cursor + 24).ok_or("备份记录不完整。")?;
            let word = |offset| u32::from_le_bytes(h[offset..offset + 4].try_into().unwrap());
            let length = word(12) as usize;
            let end = cursor.checked_add(24).and_then(|v| v.checked_add(length)).ok_or("备份长度无效。")?;
            let bytes = data.get(cursor + 24..end).ok_or("备份记录不完整。")?.to_vec();
            let key = ParameterKey { id: word(0), instance: word(4) };
            if record.fields.iter().any(|f| f.key == key) { return Err("备份字段重复。".into()); }
            record.fields.push(BackupField { key, kind: word(8), generation: u64::from_le_bytes(h[16..24].try_into().unwrap()), bytes });
            cursor = end;
        }
        Ok(record)
    }
}
