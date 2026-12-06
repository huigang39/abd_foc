use super::ImageInfo;
const M7: u32 = 0x0808_0000;
const M4: u32 = 0x0810_0000;
const INFO: u32 = 0x081e_0000;
fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}
fn crc_valid(bytes: &[u8]) -> bool {
    bytes.len() >= 4 && word(bytes, 0) == crc32fast::hash(&bytes[4..])
}
pub(super) fn inspect(bytes: &[u8], remote_name: &str) -> Result<ImageInfo, String> {
    if !matches!(remote_name, "ota.bin" | "ota_m4.bin" | "ota_m7.bin") {
        return Err("此 NEO 的目标文件名须为 ota.bin、ota_m4.bin 或 ota_m7.bin。".into());
    }
    if !(24..=2 * 1024 * 1024).contains(&bytes.len()) {
        return Err("NEO 升级包大小无效，请选择完整 OTA 包。".into());
    }
    if word(bytes, 4) != 1 || word(bytes, 8) != 40401 || word(bytes, 12) as usize != bytes.len() {
        return Err("文件不是此 NEO 支持的 OTA 包，请勿使用单核裸 bin。".into());
    }
    if !crc_valid(bytes) {
        return Err("升级包 CRC 校验失败，请重新生成或获取文件。".into());
    }
    let mut segments = Vec::new();
    let mut offset = 16;
    while offset < bytes.len() {
        if bytes.len() - offset < 8 {
            return Err("升级包分段头不完整。".into());
        }
        let address = word(bytes, offset);
        let length = word(bytes, offset + 4) as usize;
        offset += 8;
        let limit = match address {
            M7 => 0x80000,
            M4 => 0xe0000,
            INFO => 0x20000,
            _ => return Err("升级包包含不允许写入的地址。".into()),
        };
        if length == 0
            || length > limit
            || length > bytes.len() - offset
            || segments.iter().any(|(a, _)| *a == address)
        {
            return Err("升级包分段大小无效或地址重复。".into());
        }
        let data = &bytes[offset..offset + length];
        if address != INFO {
            if length < 8 {
                return Err("升级包缺少有效的启动向量。".into());
            }
            let sp = word(data, 0);
            let reset = word(data, 4);
            let ram = (0x2000_0000 < sp && sp <= 0x2002_0000)
                || (0x2400_0000 < sp && sp <= 0x2408_0000)
                || (0x3000_0000 < sp && sp <= 0x3004_8000)
                || (0x3800_0000 < sp && sp <= 0x3801_0000);
            if !ram
                || !sp.is_multiple_of(4)
                || reset & 1 == 0
                || !(address..address + length as u32).contains(&(reset & !1))
            {
                return Err("升级包启动地址无效，请检查 M4 / M7 固件。".into());
            }
        }
        segments.push((address, data));
        offset += length;
    }
    let m7 = segments.iter().find(|(a, _)| *a == M7).map(|(_, b)| *b);
    let m4 = segments.iter().find(|(a, _)| *a == M4).map(|(_, b)| *b);
    if m7.is_none() && m4.is_none() {
        return Err("升级包不含 M4 或 M7 程序。".into());
    }
    if (remote_name == "ota_m4.bin" && (m4.is_none() || m7.is_some()))
        || (remote_name == "ota_m7.bin" && (m7.is_none() || m4.is_some()))
    {
        return Err("目标文件名与包内固件不符；双核包请使用 ota.bin。".into());
    }
    let mut description = "NEO OTA 包".to_string();
    let mut details = String::new();
    for (address, data) in &segments {
        use std::fmt::Write;
        let _ = writeln!(details, "0x{address:08X}：{} 字节", data.len());
    }
    if let Some((_, info)) = segments.iter().find(|(a, _)| *a == INFO) {
        if info.len() != 296 || word(info, 4) != 296 || word(info, 8) != 0 || !crc_valid(info) {
            return Err("升级包版本信息损坏或格式不支持。".into());
        }
        for (data, base, address) in [(m7, 144, M7), (m4, 284, M4)] {
            if let Some(data) = data
                && (word(info, base) != address
                    || word(info, base + 4) as usize != data.len()
                    || word(info, base + 8) != crc32fast::hash(data))
            {
                return Err("升级包版本信息与程序内容不一致。".into());
            }
        }
        let label = |offset| {
            String::from_utf8_lossy(&info[offset..offset + 124])
                .trim_end_matches('\0')
                .to_string()
        };
        description = format!("NEO · M7 {} · M4 {}", word(info, 16), word(info, 156));
        details.push_str(&format!("M7：{}\nM4：{}", label(20), label(160)));
    }
    Ok(ImageInfo {
        description,
        details,
    })
}


