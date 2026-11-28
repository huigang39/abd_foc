#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ParameterKey {
    pub id: u32,
    pub instance: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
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

#[derive(Clone, Debug)]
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
}

#[derive(Clone, Debug, Default)]
pub struct ParameterSnapshot {
    pub available: bool,
    pub busy: bool,
    pub boot: u32,
    pub revision: u32,
    pub saved_revision: u32,
    pub operation: u64,
    pub storage_available: bool,
    pub storage_readonly: bool,
    pub dirty: bool,
    pub rejected_saved_values: bool,
    pub entries: Vec<Parameter>,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub enum ParameterAction {
    Refresh,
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
