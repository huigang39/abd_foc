use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const MAX_WATCH_VARIABLES: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ScalarType {
    Bool,
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    I64,
    U64,
    F32,
    F64,
}
impl ScalarType {
    pub fn size(self) -> usize {
        match self {
            Self::Bool | Self::I8 | Self::U8 => 1,
            Self::I16 | Self::U16 => 2,
            Self::I32 | Self::U32 | Self::F32 => 4,
            _ => 8,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Bool => "bool",
            Self::I8 => "int8",
            Self::U8 => "uint8",
            Self::I16 => "int16",
            Self::U16 => "uint16",
            Self::I32 => "int32",
            Self::U32 => "uint32",
            Self::I64 => "int64",
            Self::U64 => "uint64",
            Self::F32 => "float",
            Self::F64 => "double",
        }
    }
    pub fn decode(self, bytes: &[u8], little_endian: bool) -> Option<f64> {
        let bytes = bytes.get(..self.size())?;
        let mut raw = [0; 8];
        if little_endian {
            raw[..bytes.len()].copy_from_slice(bytes);
        } else {
            for (i, b) in bytes.iter().rev().enumerate() {
                raw[i] = *b;
            }
        }
        let n = u64::from_le_bytes(raw);
        Some(match self {
            Self::Bool => f64::from(n != 0),
            Self::I8 => n as i8 as f64,
            Self::U8 => n as u8 as f64,
            Self::I16 => n as i16 as f64,
            Self::U16 => n as u16 as f64,
            Self::I32 => n as i32 as f64,
            Self::U32 => n as u32 as f64,
            Self::I64 => n as i64 as f64,
            Self::U64 => n as f64,
            Self::F32 => f32::from_bits(n as u32) as f64,
            Self::F64 => f64::from_bits(n),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MemoryImage {
    pub build: [u8; 32],
    pub core: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MemoryVariable {
    pub id: u64,
    pub name: String,
    pub address: u32,
    pub scalar: ScalarType,
    pub little_endian: bool,
    #[serde(default)]
    pub image: Option<MemoryImage>,
}

#[derive(Clone, Debug)]
pub struct VariableReading {
    pub variable: Arc<MemoryVariable>,
    pub value: f64,
}


