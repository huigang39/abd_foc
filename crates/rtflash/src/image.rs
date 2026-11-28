use std::path::Path;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Segment {
    pub address: u32,
    pub bytes: Vec<u8>,
}

pub(crate) struct FirmwareImage {
    pub bytes: Vec<u8>,
    pub segments: Vec<Segment>,
    pub binary: bool,
}

pub(crate) fn read(path: &Path, address: Option<u32>) -> Result<FirmwareImage, String> {
    let metadata =
        std::fs::metadata(path).map_err(|e| rtcore::diagnostics::io_error("读取固件", path, &e))?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > 64 * 1024 * 1024 {
        return Err("固件文件为空或过大，请选择有效的 HEX/BIN 文件。".into());
    }
    let bytes =
        std::fs::read(path).map_err(|e| rtcore::diagnostics::io_error("读取固件", path, &e))?;
    let binary = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("bin"));
    let segments = match path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("hex") => parse_hex(&bytes)?,
        Some("bin") => {
            let address = address.ok_or("BIN 文件需要填写烧录地址。")?;
            checked_end(address, bytes.len())?;
            vec![Segment {
                address,
                bytes: bytes.clone(),
            }]
        }
        _ => return Err("请选择 HEX 或 BIN 固件文件。".into()),
    };
    Ok(FirmwareImage {
        bytes,
        segments,
        binary,
    })
}

fn checked_end(address: u32, size: usize) -> Result<u64, String> {
    let end = address as u64 + size as u64;
    if end > u32::MAX as u64 + 1 {
        return Err("固件地址超出 32 位范围。".into());
    }
    Ok(end)
}

fn parse_hex(bytes: &[u8]) -> Result<Vec<Segment>, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "HEX 文件不是有效文本。")?;
    let mut base = 0u32;
    let mut eof = false;
    let mut records = Vec::new();
    for (line_number, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let invalid = || format!("HEX 第 {} 行无效，请重新导出固件。", line_number + 1);
        let encoded = line.strip_prefix(':').ok_or_else(invalid)?;
        if eof
            || !encoded.len().is_multiple_of(2)
            || encoded.len() < 10
            || encoded.len() > 520
            || !encoded.is_ascii()
        {
            return Err(invalid());
        }
        let record: Vec<u8> = (0..encoded.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&encoded[i..i + 2], 16).map_err(|_| invalid()))
            .collect::<Result<_, _>>()?;
        let count = record[0] as usize;
        if record.len() != count + 5 || record.iter().fold(0u8, |sum, b| sum.wrapping_add(*b)) != 0
        {
            return Err(format!("HEX 第 {} 行长度或校验和错误。", line_number + 1));
        }
        let offset = u16::from_be_bytes([record[1], record[2]]) as u32;
        let data = &record[4..4 + count];
        match (record[3], count, offset) {
            (0, _, _) => {
                if !data.is_empty() {
                    let address = base.checked_add(offset).ok_or_else(invalid)?;
                    checked_end(address, data.len())?;
                    records.push(Segment {
                        address,
                        bytes: data.to_vec(),
                    });
                }
            }
            (1, 0, 0) => eof = true,
            (2, 2, 0) => base = u16::from_be_bytes([data[0], data[1]]) as u32 * 16,
            (4, 2, 0) => base = (u16::from_be_bytes([data[0], data[1]]) as u32) << 16,
            (3 | 5, 4, 0) => {}
            _ => return Err(invalid()),
        }
    }
    if !eof || records.is_empty() {
        return Err("HEX 文件不完整或没有固件数据。".into());
    }
    records.sort_by_key(|s| s.address);
    let mut segments: Vec<Segment> = Vec::new();
    for record in records {
        if let Some(last) = segments.last_mut() {
            let end = checked_end(last.address, last.bytes.len())?;
            if (record.address as u64) < end {
                return Err("HEX 文件包含重叠地址，请重新导出固件。".into());
            }
            if record.address as u64 == end {
                last.bytes.extend(record.bytes);
                continue;
            }
        }
        segments.push(record);
    }
    if segments.len() > 1024 {
        return Err("固件分段过多，请重新导出连续地址的 HEX。".into());
    }
    Ok(segments)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn record(kind: u8, address: u16, data: &[u8]) -> String {
        let mut bytes = vec![data.len() as u8, (address >> 8) as u8, address as u8, kind];
        bytes.extend_from_slice(data);
        bytes.push(
            0u8.wrapping_sub(
                bytes
                    .iter()
                    .fold(0u8, |sum, value| sum.wrapping_add(*value)),
            ),
        );
        format!(
            ":{}\n",
            bytes.iter().map(|b| format!("{b:02X}")).collect::<String>()
        )
    }
    #[test]
    fn dual_core_hex_keeps_addresses_and_data_without_companion_bins() {
        let hex = record(4, 0, &[8, 0])
            + &record(0, 2, &[3, 4])
            + &record(0, 0, &[1, 2])
            + &record(4, 0, &[8, 16])
            + &record(0, 0, &[5, 6])
            + &record(1, 0, &[]);
        assert_eq!(
            parse_hex(hex.as_bytes()).unwrap(),
            vec![
                Segment {
                    address: 0x08000000,
                    bytes: vec![1, 2, 3, 4]
                },
                Segment {
                    address: 0x08100000,
                    bytes: vec![5, 6]
                },
            ]
        );
    }
    #[test]
    fn corrupt_truncated_and_overlapping_hex_are_rejected() {
        assert!(parse_hex(b":0100000001FF\n:00000001FF\n").is_err());
        assert!(parse_hex(record(0, 0, &[1]).as_bytes()).is_err());
        let overlap = record(0, 0, &[1, 2]) + &record(0, 1, &[3]) + &record(1, 0, &[]);
        assert!(parse_hex(overlap.as_bytes()).is_err());
        assert!(parse_hex(b":00000001FF\n:0000000000").is_err());
        assert!(parse_hex(b":00000001FF").is_err());
        assert!(checked_end(u32::MAX, 2).is_err());
    }
}
