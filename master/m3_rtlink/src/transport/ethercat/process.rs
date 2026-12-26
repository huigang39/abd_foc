use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataType {
    Bool,
    Unsigned,
    Signed,
    Real16,
    Real32,
    Real64,
    Bytes,
}
impl DataType {
    pub fn from_esi(name: &str) -> Self {
        match name.trim().to_ascii_uppercase().as_str() {
            "BOOL" | "BOOLEAN" => Self::Bool,
            "SINT" | "INT" | "DINT" | "LINT" | "INTEGER8" | "INTEGER16" | "INTEGER24"
            | "INTEGER32" | "INTEGER64" => Self::Signed,
            "USINT" | "UINT" | "UDINT" | "ULINT" | "BYTE" | "WORD" | "DWORD" | "LWORD"
            | "UNSIGNED8" | "UNSIGNED16" | "UNSIGNED24" | "UNSIGNED32" | "UNSIGNED64" | "BIT" => {
                Self::Unsigned
            }
            "REAL16" | "FLOAT16" | "F16" => Self::Real16,
            "REAL" | "REAL32" => Self::Real32,
            "LREAL" | "REAL64" => Self::Real64,
            _ => Self::Bytes,
        }
    }
}
impl fmt::Display for DataType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self)
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub index: u16,
    pub subindex: u8,
    pub name: String,
    pub bit_offset: usize,
    pub bit_length: usize,
    pub data_type: DataType,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    pub entries: Vec<Entry>,
    pub bits: usize,
}
impl Layout {
    pub fn edited(&self, current: &[u8], changes: &[(usize, String)]) -> Result<Vec<u8>, String> {
        if current.len() != self.bytes() {
            return Err("PDO 输出长度与映射不匹配".into());
        }
        let mut bytes = current.to_vec();
        for (index, value) in changes {
            let entry = self
                .entries
                .get(*index)
                .filter(|e| e.index != 0)
                .ok_or("输出对象已变化, 请重新启动通信")?;
            entry.write(&mut bytes, value)?;
        }
        Ok(bytes)
    }
    pub fn bytes(&self) -> usize {
        self.bits.div_ceil(8)
    }
    pub fn append(&mut self, mut entry: Entry) -> Result<(), String> {
        if entry.bit_length == 0 || entry.bit_length > 65535 || self.bits + entry.bit_length > 65535
        {
            return Err("PDO 数据长度超出支持范围".into());
        }
        entry.bit_offset = self.bits;
        self.bits += entry.bit_length;
        self.entries.push(entry);
        Ok(())
    }
}
impl Entry {
    fn check(&self, data: &[u8]) -> Result<(), String> {
        if self.bit_length == 0
            || self
                .bit_offset
                .checked_add(self.bit_length)
                .is_none_or(|end| end > data.len() * 8)
        {
            return Err(format!("{} 的 PDO 数据不完整", self.name));
        }
        Ok(())
    }
    fn bytes(&self, data: &[u8]) -> Result<Vec<u8>, String> {
        self.check(data)?;
        let n_bytes = self.bit_length.div_ceil(8);
        if self.bit_offset.is_multiple_of(8) && self.bit_length.is_multiple_of(8) {
            let start = self.bit_offset / 8;
            return Ok(data[start..start + n_bytes].to_vec());
        }
        let mut value = vec![0; n_bytes];
        for i in 0..self.bit_length {
            let bit = self.bit_offset + i;
            value[i / 8] |= ((data[bit / 8] >> (bit % 8)) & 1) << (i % 8);
        }
        Ok(value)
    }
    pub fn read(&self, data: &[u8]) -> Result<String, String> {
        if self.bit_length > 64 || self.data_type == DataType::Bytes {
            let bytes = self.bytes(data)?;
            return Ok(hex(&bytes));
        }
        self.check(data)?;
        let mut full = [0u8; 8];
        if self.bit_offset.is_multiple_of(8) && self.bit_length.is_multiple_of(8) {
            let start = self.bit_offset / 8;
            let len = self.bit_length / 8;
            full[..len].copy_from_slice(&data[start..start + len]);
        } else {
            for i in 0..self.bit_length {
                let bit = self.bit_offset + i;
                full[i / 8] |= ((data[bit / 8] >> (bit % 8)) & 1) << (i % 8);
            }
        }
        let value = u64::from_le_bytes(full);
        Ok(match self.data_type {
            DataType::Bool => (value != 0).to_string(),
            DataType::Unsigned => value.to_string(),
            DataType::Signed => {
                (((value << (64 - self.bit_length)) as i64) >> (64 - self.bit_length)).to_string()
            }
            DataType::Real16 if self.bit_length == 16 => {
                super::float16::decode(value as u16).to_string()
            }
            DataType::Real32 if self.bit_length == 32 => f32::from_bits(value as u32).to_string(),
            DataType::Real64 if self.bit_length == 64 => f64::from_bits(value).to_string(),
            _ => return Err("数据类型与位宽不匹配".into()),
        })
    }
    pub fn write(&self, data: &mut [u8], text: &str) -> Result<(), String> {
        self.check(data)?;
        let text = text.trim();
        let invalid = || format!("{} 的数值无效 ({} 位)", self.name, self.bit_length);
        let bytes = if self.data_type == DataType::Bytes || self.bit_length > 64 {
            let bytes = parse_hex(text)?;
            if bytes.len() != self.bit_length.div_ceil(8)
                || (!self.bit_length.is_multiple_of(8)
                    && bytes
                        .last()
                        .is_some_and(|b| b >> (self.bit_length % 8) != 0))
            {
                return Err(invalid());
            }
            bytes
        } else {
            let value = match self.data_type {
                DataType::Bool => match text {
                    "1" | "true" => 1,
                    "0" | "false" => 0,
                    _ => return Err(invalid()),
                },
                DataType::Unsigned => {
                    let value = number(text).ok_or_else(invalid)?;
                    if self.bit_length < 64 && value >= (1u64 << self.bit_length) {
                        return Err(invalid());
                    }
                    value
                }
                DataType::Signed => {
                    let value = text.parse::<i64>().map_err(|_| invalid())?;
                    if self.bit_length < 64 {
                        let bound = 1i64 << (self.bit_length - 1);
                        if value < -bound || value >= bound {
                            return Err(invalid());
                        }
                    }
                    value as u64
                }
                DataType::Real16 if self.bit_length == 16 => {
                    let value = text.parse::<f32>().map_err(|_| invalid())?;
                    let encoded = super::float16::encode(value);
                    if !value.is_finite() || !super::float16::decode(encoded).is_finite() {
                        return Err(invalid());
                    }
                    u64::from(encoded)
                }
                DataType::Real32 if self.bit_length == 32 => {
                    let value = text.parse::<f32>().map_err(|_| invalid())?;
                    if !value.is_finite() {
                        return Err(invalid());
                    }
                    u64::from(value.to_bits())
                }
                DataType::Real64 if self.bit_length == 64 => {
                    let value = text.parse::<f64>().map_err(|_| invalid())?;
                    if !value.is_finite() {
                        return Err(invalid());
                    }
                    value.to_bits()
                }
                _ => return Err(invalid()),
            };
            value.to_le_bytes().to_vec()
        };
        for i in 0..self.bit_length {
            let bit = self.bit_offset + i;
            let mask = 1 << (bit % 8);
            data[bit / 8] =
                (data[bit / 8] & !mask) | (((bytes[i / 8] >> (i % 8)) & 1) << (bit % 8));
        }
        Ok(())
    }

    pub fn read_f64(&self, data: &[u8]) -> Result<f64, String> {
        self.check(data)?;
        if self.bit_length > 64 || self.data_type == DataType::Bytes {
            return Err(format!("{} 位宽不支持数值采样", self.name));
        }
        let mut raw = 0u64;
        for i in 0..self.bit_length {
            let bit = self.bit_offset + i;
            raw |= u64::from((data[bit / 8] >> (bit % 8)) & 1) << i;
        }
        Ok(match self.data_type {
            DataType::Bool => {
                if raw != 0 {
                    1.0
                } else {
                    0.0
                }
            }
            DataType::Unsigned => raw as f64,
            DataType::Signed => {
                let shift = 64 - self.bit_length;
                (((raw << shift) as i64) >> shift) as f64
            }
            DataType::Real16 if self.bit_length == 16 => {
                f64::from(super::float16::decode(raw as u16))
            }
            DataType::Real32 if self.bit_length == 32 => f64::from(f32::from_bits(raw as u32)),
            DataType::Real64 if self.bit_length == 64 => f64::from_bits(raw),
            _ => return Err("PDO 数据类型与位宽不匹配".into()),
        })
    }

    pub fn write_f64(&self, data: &mut [u8], val: f64) -> Result<(), String> {
        self.check(data)?;
        if !val.is_finite() || self.bit_length > 64 || self.data_type == DataType::Bytes {
            return Err(format!("{} 无法写入数值", self.name));
        }
        let raw: u64 = match self.data_type {
            DataType::Bool => u64::from(val != 0.0),
            DataType::Unsigned => {
                let max = if self.bit_length == 64 {
                    u64::MAX as f64
                } else {
                    ((1u64 << self.bit_length) - 1) as f64
                };
                val.round().clamp(0.0, max) as u64
            }
            DataType::Signed => {
                let (min, max) = if self.bit_length == 64 {
                    (i64::MIN as f64, i64::MAX as f64)
                } else {
                    let b = 1i64 << (self.bit_length - 1);
                    ((-b) as f64, (b - 1) as f64)
                };
                (val.round().clamp(min, max) as i64) as u64
            }
            DataType::Real16 if self.bit_length == 16 => {
                u64::from(super::float16::encode(val as f32))
            }
            DataType::Real32 if self.bit_length == 32 => u64::from((val as f32).to_bits()),
            DataType::Real64 if self.bit_length == 64 => val.to_bits(),
            _ => return Err("PDO 数据类型与位宽不匹配".into()),
        };
        for i in 0..self.bit_length {
            let bit = self.bit_offset + i;
            let mask = 1 << (bit % 8);
            data[bit / 8] = (data[bit / 8] & !mask) | ((((raw >> i) & 1) as u8) << (bit % 8));
        }
        Ok(())
    }
}
pub fn number(text: &str) -> Option<u64> {
    let value = text.trim();
    if let Some(value) = value
        .strip_prefix("#x")
        .or_else(|| value.strip_prefix("#X"))
        .or_else(|| value.strip_prefix("0x"))
        .or_else(|| value.strip_prefix("0X"))
    {
        u64::from_str_radix(value, 16).ok()
    } else {
        value.parse().ok()
    }
}
pub fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}
pub fn parse_hex(text: &str) -> Result<Vec<u8>, String> {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.is_empty() || !compact.len().is_multiple_of(2) || !compact.is_ascii() {
        return Err("请输入十六进制字节, 如 01 00".into());
    }
    (0..compact.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&compact[i..i + 2], 16).map_err(|_| "十六进制数据无效".into()))
        .collect()
}
