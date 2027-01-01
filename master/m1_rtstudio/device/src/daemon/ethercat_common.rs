use crate::ethercat;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::daemon) enum SdoDataType {
    U8,
    I8,
    U16,
    I16,
    U32,
    I32,
    F32,
    BoolU16,
}

impl SdoDataType {
    pub(in crate::daemon) fn decode_raw(self, bytes: &[u8]) -> Option<f64> {
        match self {
            Self::U8 if !bytes.is_empty() => Some(f64::from(bytes[0])),
            Self::I8 if !bytes.is_empty() => Some(f64::from(bytes[0] as i8)),
            Self::U16 | Self::BoolU16 if bytes.len() >= 2 => {
                Some(f64::from(u16::from_le_bytes([bytes[0], bytes[1]])))
            }
            Self::I16 if bytes.len() >= 2 => {
                Some(f64::from(i16::from_le_bytes([bytes[0], bytes[1]])))
            }
            Self::U32 if bytes.len() >= 4 => {
                Some(f64::from(u32::from_le_bytes(bytes[..4].try_into().ok()?)))
            }
            Self::I32 if bytes.len() >= 4 => {
                Some(f64::from(i32::from_le_bytes(bytes[..4].try_into().ok()?)))
            }
            Self::F32 if bytes.len() >= 4 => {
                let val = f32::from_le_bytes(bytes[..4].try_into().ok()?);
                val.is_finite().then(|| f64::from(val))
            }
            _ => None,
        }
    }

    pub(in crate::daemon) fn encode_raw(self, raw: f64) -> Result<Vec<u8>, String> {
        if !raw.is_finite() {
            return Err("参数数值无效".into());
        }
        if self == Self::F32 {
            let val = raw as f32;
            if !val.is_finite() {
                return Err("浮点参数超出 32 位表示范围".into());
            }
            return Ok(val.to_le_bytes().to_vec());
        }
        let rounded = raw.round();
        Ok(match self {
            Self::BoolU16 => {
                let v = if rounded != 0.0 { 1u16 } else { 0u16 };
                v.to_le_bytes().to_vec()
            }
            Self::U8 => {
                if rounded < 0.0 || rounded > f64::from(u8::MAX) {
                    return Err("参数超出 8 位无符号范围".into());
                }
                vec![rounded as u8]
            }
            Self::I8 => {
                if rounded < f64::from(i8::MIN) || rounded > f64::from(i8::MAX) {
                    return Err("参数超出 8 位有符号范围".into());
                }
                vec![(rounded as i8) as u8]
            }
            Self::U16 => {
                if rounded < 0.0 || rounded > f64::from(u16::MAX) {
                    return Err("参数超出 16 位无符号范围".into());
                }
                (rounded as u16).to_le_bytes().to_vec()
            }
            Self::I16 => {
                if rounded < f64::from(i16::MIN) || rounded > f64::from(i16::MAX) {
                    return Err("参数超出 16 位有符号范围".into());
                }
                (rounded as i16).to_le_bytes().to_vec()
            }
            Self::U32 => {
                if rounded < 0.0 || rounded > f64::from(u32::MAX) {
                    return Err("参数超出 32 位无符号范围".into());
                }
                (rounded as u32).to_le_bytes().to_vec()
            }
            Self::I32 => {
                if rounded < f64::from(i32::MIN) || rounded > f64::from(i32::MAX) {
                    return Err("参数超出 32 位有符号范围".into());
                }
                (rounded as i32).to_le_bytes().to_vec()
            }
            Self::F32 => unreachable!(),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::daemon) struct PdoSlot {
    pub(in crate::daemon) index: u16,
    pub(in crate::daemon) subindex: u8,
    pub(in crate::daemon) bit_offset: usize,
    pub(in crate::daemon) bit_length: usize,
}

pub(in crate::daemon) fn build_pdo_slots(raw: &[u32]) -> (Vec<PdoSlot>, usize) {
    let mut slots = Vec::with_capacity(raw.len());
    let mut bit_offset = 0usize;
    for &entry in raw {
        let index = (entry >> 16) as u16;
        let subindex = ((entry >> 8) & 0xFF) as u8;
        let bit_length = (entry & 0xFF) as usize;
        if bit_length == 0 {
            continue;
        }
        slots.push(PdoSlot {
            index,
            subindex,
            bit_offset,
            bit_length,
        });
        bit_offset += bit_length;
    }
    (slots, bit_offset)
}

pub(in crate::daemon) fn decode_coe_string(bytes: &[u8]) -> Option<String> {
    let end = bytes
        .iter()
        .position(|&b| b == 0 || b == 0xFF)
        .unwrap_or(bytes.len());
    let cleaned: String = String::from_utf8_lossy(&bytes[..end])
        .chars()
        .filter(|&c| c != '\u{FFFD}' && !c.is_control())
        .collect();
    let text = cleaned.trim().to_owned();
    (!text.is_empty()).then_some(text)
}

pub(in crate::daemon) fn read_sdo_string(
    master: &mut ethercat::Master,
    slave: u16,
    index: u16,
    sub: u8,
) -> Option<String> {
    let bytes = master.sdo_read(slave, index, sub).ok()?;
    decode_coe_string(&bytes)
}

pub(in crate::daemon) fn read_sdo_u16(
    master: &mut ethercat::Master,
    slave: u16,
    index: u16,
    sub: u8,
) -> Option<u16> {
    let bytes = master.sdo_read(slave, index, sub).ok()?;
    (bytes.len() >= 2).then(|| u16::from_le_bytes([bytes[0], bytes[1]]))
}

pub(in crate::daemon) fn read_sdo_i16(
    master: &mut ethercat::Master,
    slave: u16,
    index: u16,
    sub: u8,
) -> Option<i16> {
    let bytes = master.sdo_read(slave, index, sub).ok()?;
    (bytes.len() >= 2).then(|| i16::from_le_bytes([bytes[0], bytes[1]]))
}

pub(in crate::daemon) fn read_sdo_u32(
    master: &mut ethercat::Master,
    slave: u16,
    index: u16,
    sub: u8,
) -> Option<u32> {
    let bytes = master.sdo_read(slave, index, sub).ok()?;
    Some(u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?))
}

pub(in crate::daemon) fn read_sdo_i32(
    master: &mut ethercat::Master,
    slave: u16,
    index: u16,
    sub: u8,
) -> Option<i32> {
    let bytes = master.sdo_read(slave, index, sub).ok()?;
    Some(i32::from_le_bytes(bytes.get(..4)?.try_into().ok()?))
}

pub(in crate::daemon) fn read_sdo_f32(
    master: &mut ethercat::Master,
    slave: u16,
    index: u16,
    sub: u8,
) -> Option<f32> {
    let bits = read_sdo_u32(master, slave, index, sub)?;
    let val = f32::from_bits(bits);
    val.is_finite().then_some(val)
}

pub(in crate::daemon) fn read_sdo_i8(
    master: &mut ethercat::Master,
    slave: u16,
    index: u16,
    sub: u8,
) -> Option<i8> {
    let bytes = master.sdo_read(slave, index, sub).ok()?;
    bytes.first().map(|&b| b as i8)
}

pub(in crate::daemon) fn sdo_write_count(
    master: &mut ethercat::Master,
    slave: u16,
    index: u16,
    count: u8,
) -> Result<(), String> {
    master
        .sdo_write(slave, index, 0, &[count])
        .or_else(|_| master.sdo_write(slave, index, 0, &u16::from(count).to_le_bytes()))
}

pub(in crate::daemon) fn try_assign_single_pdo(
    master: &mut ethercat::Master,
    slave: u16,
    assign_index: u16,
    pdo_index: u16,
) -> Result<(), String> {
    sdo_write_count(master, slave, assign_index, 0)?;
    master.sdo_write(slave, assign_index, 1, &pdo_index.to_le_bytes())?;
    sdo_write_count(master, slave, assign_index, 1)
}

pub(in crate::daemon) fn readback_pdo_entries(
    master: &mut ethercat::Master,
    slave: u16,
    assign_index: u16,
) -> Result<Vec<u32>, String> {
    let count_bytes = master.sdo_read(slave, assign_index, 0)?;
    let count = usize::from(*count_bytes.first().ok_or("PDO 分配表为空")?);
    if count == 0 || count > 16 {
        return Err(format!(
            "PDO 分配表 0x{assign_index:04X} 条目数无效 ({count})"
        ));
    }
    let mut entries = Vec::new();
    for i in 1..=count {
        let pdo_bytes = master.sdo_read(slave, assign_index, i as u8)?;
        let pdo_idx = u16::from_le_bytes(
            pdo_bytes
                .get(..2)
                .ok_or("PDO 分配表不完整")?
                .try_into()
                .unwrap(),
        );
        let map_count_bytes = master.sdo_read(slave, pdo_idx, 0)?;
        let map_count = usize::from(*map_count_bytes.first().ok_or("PDO 映射表为空")?);
        if map_count > 32 {
            return Err(format!(
                "PDO 映射表 0x{pdo_idx:04X} 条目数超限 ({map_count})"
            ));
        }
        for sub in 1..=map_count {
            let raw_bytes = master.sdo_read(slave, pdo_idx, sub as u8)?;
            let val = u32::from_le_bytes(
                raw_bytes
                    .get(..4)
                    .ok_or("PDO 映射项长度不足")?
                    .try_into()
                    .unwrap(),
            );
            entries.push(val);
        }
    }
    Ok(entries)
}

pub(in crate::daemon) fn read_bits_u64(
    data: &[u8],
    bit_offset: usize,
    bit_length: usize,
) -> Option<u64> {
    if bit_length == 0
        || bit_length > 64
        || bit_offset
            .checked_add(bit_length)
            .is_none_or(|end| end > data.len() * 8)
    {
        return None;
    }
    if bit_offset.is_multiple_of(8) && bit_length.is_multiple_of(8) {
        let start = bit_offset / 8;
        let len = bit_length / 8;
        let mut raw = [0u8; 8];
        raw[..len].copy_from_slice(&data[start..start + len]);
        return Some(u64::from_le_bytes(raw));
    }
    let mut out = 0u64;
    for i in 0..bit_length {
        let bit = bit_offset + i;
        out |= u64::from((data[bit / 8] >> (bit % 8)) & 1) << i;
    }
    Some(out)
}

pub(in crate::daemon) fn read_bits_i64(
    data: &[u8],
    bit_offset: usize,
    bit_length: usize,
) -> Option<i64> {
    let raw = read_bits_u64(data, bit_offset, bit_length)?;
    let shift = 64 - bit_length;
    Some(((raw << shift) as i64) >> shift)
}

pub(in crate::daemon) fn read_bits_f32(
    data: &[u8],
    bit_offset: usize,
    bit_length: usize,
) -> Option<f32> {
    if bit_length != 32 {
        return None;
    }
    let bits = read_bits_u64(data, bit_offset, 32)? as u32;
    Some(f32::from_bits(bits))
}

pub(in crate::daemon) fn write_bits_u64(
    data: &mut [u8],
    bit_offset: usize,
    bit_length: usize,
    val: u64,
) {
    if bit_length == 0
        || bit_length > 64
        || bit_offset
            .checked_add(bit_length)
            .is_none_or(|end| end > data.len() * 8)
    {
        return;
    }
    if bit_offset.is_multiple_of(8) && bit_length.is_multiple_of(8) {
        let start = bit_offset / 8;
        let len = bit_length / 8;
        let bytes = val.to_le_bytes();
        data[start..start + len].copy_from_slice(&bytes[..len]);
        return;
    }
    for i in 0..bit_length {
        let bit = bit_offset + i;
        let mask = 1u8 << (bit % 8);
        data[bit / 8] = (data[bit / 8] & !mask) | ((((val >> i) & 1) as u8) << (bit % 8));
    }
}
