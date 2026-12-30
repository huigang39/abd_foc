use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const MAX_WATCH_VARIABLES: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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
    pub fn from_name(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "bool" | "b1" => Some(Self::Bool),
            "i8" | "int8" | "s8" | "i1" => Some(Self::I8),
            "u8" | "uint8" | "byte" | "u1" => Some(Self::U8),
            "i16" | "int16" | "s16" | "i2" => Some(Self::I16),
            "u16" | "uint16" | "u2" => Some(Self::U16),
            "i32" | "int32" | "s32" | "int" | "i4" => Some(Self::I32),
            "u32" | "uint32" | "uint" | "word" | "u4" => Some(Self::U32),
            "i64" | "int64" | "s64" | "i8_64" => Some(Self::I64),
            "u64" | "uint64" | "u8_64" => Some(Self::U64),
            "f32" | "float" | "f4" => Some(Self::F32),
            "f64" | "double" | "f8" => Some(Self::F64),
            _ => None,
        }
    }
    pub fn encode_f64(self, val: f64, little_endian: bool) -> Result<Vec<u8>, String> {
        if !val.is_finite() {
            return Err("数值必须为有限实数".into());
        }
        let mut bytes = match self {
            Self::Bool => vec![u8::from(val != 0.0)],
            Self::U8 => vec![val.round().clamp(0.0, u8::MAX as f64) as u8],
            Self::I8 => vec![(val.round().clamp(i8::MIN as f64, i8::MAX as f64) as i8) as u8],
            Self::U16 => (val.round().clamp(0.0, u16::MAX as f64) as u16)
                .to_le_bytes()
                .to_vec(),
            Self::I16 => (val.round().clamp(i16::MIN as f64, i16::MAX as f64) as i16)
                .to_le_bytes()
                .to_vec(),
            Self::U32 => (val.round().clamp(0.0, u32::MAX as f64) as u32)
                .to_le_bytes()
                .to_vec(),
            Self::I32 => (val.round().clamp(i32::MIN as f64, i32::MAX as f64) as i32)
                .to_le_bytes()
                .to_vec(),
            Self::U64 => (val.round().clamp(0.0, u64::MAX as f64) as u64)
                .to_le_bytes()
                .to_vec(),
            Self::I64 => (val.round().clamp(i64::MIN as f64, i64::MAX as f64) as i64)
                .to_le_bytes()
                .to_vec(),
            Self::F32 => (val as f32).to_le_bytes().to_vec(),
            Self::F64 => val.to_le_bytes().to_vec(),
        };
        if !little_endian && bytes.len() > 1 {
            bytes.reverse();
        }
        Ok(bytes)
    }
    pub fn encode(self, raw: &str, little_endian: bool) -> Result<Vec<u8>, String> {
        let t = rt_shared::strip_number_separators(raw);
        let parse_u64_any = |s: &str| -> Result<u64, String> {
            if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
                u64::from_str_radix(hex, 16)
                    .map_err(|_| format!("\"{raw}\"不是有效的十六进制无符号整数"))
            } else {
                s.parse::<u64>()
                    .map_err(|_| format!("\"{raw}\"不是有效的无符号整数"))
            }
        };
        let parse_i64_any = |s: &str| -> Result<i64, String> {
            if let Some(hex) = s.strip_prefix("-0x").or_else(|| s.strip_prefix("-0X")) {
                i64::from_str_radix(hex, 16)
                    .map(|v| -v)
                    .map_err(|_| format!("\"{raw}\"不是有效的有符号十六进制整数"))
            } else if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
                u64::from_str_radix(hex, 16)
                    .map(|v| v as i64)
                    .map_err(|_| format!("\"{raw}\"不是有效的十六进制整数"))
            } else {
                s.parse::<i64>()
                    .map_err(|_| format!("\"{raw}\"不是有效的有符号整数"))
            }
        };
        let mut bytes = match self {
            Self::Bool => {
                let b = match t.to_ascii_lowercase().as_str() {
                    "true" | "1" | "on" | "yes" => 1u8,
                    "false" | "0" | "off" | "no" => 0u8,
                    _ => return Err(format!("\"{raw}\" 不是有效的布尔值 (true/false/1/0)")),
                };
                vec![b]
            }
            Self::U8 => {
                let v = u8::try_from(parse_u64_any(&t)?)
                    .map_err(|_| format!("\"{raw}\"超出 uint8 范围"))?;
                vec![v]
            }
            Self::I8 => {
                let v = i8::try_from(parse_i64_any(&t)?)
                    .map_err(|_| format!("\"{raw}\"超出 int8 范围"))?;
                vec![v as u8]
            }
            Self::U16 => {
                let v = u16::try_from(parse_u64_any(&t)?)
                    .map_err(|_| format!("\"{raw}\"超出 uint16 范围"))?;
                v.to_le_bytes().to_vec()
            }
            Self::I16 => {
                let v = i16::try_from(parse_i64_any(&t)?)
                    .map_err(|_| format!("\"{raw}\"超出 int16 范围"))?;
                v.to_le_bytes().to_vec()
            }
            Self::U32 => {
                let v = u32::try_from(parse_u64_any(&t)?)
                    .map_err(|_| format!("\"{raw}\"超出 uint32 范围"))?;
                v.to_le_bytes().to_vec()
            }
            Self::I32 => {
                let v = i32::try_from(parse_i64_any(&t)?)
                    .map_err(|_| format!("\"{raw}\"超出 int32 范围"))?;
                v.to_le_bytes().to_vec()
            }
            Self::U64 => parse_u64_any(&t)?.to_le_bytes().to_vec(),
            Self::I64 => parse_i64_any(&t)?.to_le_bytes().to_vec(),
            Self::F32 => {
                let v = t
                    .parse::<f32>()
                    .ok()
                    .filter(|n| n.is_finite())
                    .ok_or_else(|| format!("\"{raw}\"不是有效的有限单精度浮点数"))?;
                v.to_le_bytes().to_vec()
            }
            Self::F64 => {
                let v = t
                    .parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite())
                    .ok_or_else(|| format!("\"{raw}\"不是有效的有限双精度浮点数"))?;
                v.to_le_bytes().to_vec()
            }
        };
        if !little_endian {
            bytes.reverse();
        }
        Ok(bytes)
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
#[serde(rename_all = "camelCase")]
pub struct MemoryVariable {
    pub id: u64,
    pub name: String,
    pub address: u32,
    pub scalar: ScalarType,
    pub little_endian: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VariableReading {
    pub variable: Arc<MemoryVariable>,
    #[serde(deserialize_with = "crate::transport::session_share::nan_f64")]
    pub value: f64,
}
