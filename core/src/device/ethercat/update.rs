mod neo {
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
            return Err("此 NEO 的目标文件名须为 ota.bin, ota_m4.bin 或 ota_m7.bin".into());
        }
        if !(24..=2 * 1024 * 1024).contains(&bytes.len()) {
            return Err("NEO 升级包大小无效, 请选择完整 OTA 包".into());
        }
        if word(bytes, 4) != 1 || word(bytes, 8) != 40401 || word(bytes, 12) as usize != bytes.len()
        {
            return Err("文件不是此 NEO 支持的 OTA 包, 请勿使用单核裸 bin".into());
        }
        if !crc_valid(bytes) {
            return Err("升级包 CRC 校验失败, 请重新生成或获取文件".into());
        }
        let mut segments = Vec::new();
        let mut offset = 16;
        while offset < bytes.len() {
            if bytes.len() - offset < 8 {
                return Err("升级包分段头不完整".into());
            }
            let address = word(bytes, offset);
            let length = word(bytes, offset + 4) as usize;
            offset += 8;
            let limit = match address {
                M7 => 0x80000,
                M4 => 0xe0000,
                INFO => 0x20000,
                _ => return Err("升级包包含不允许写入的地址".into()),
            };
            if length == 0
                || length > limit
                || length > bytes.len() - offset
                || segments.iter().any(|(a, _)| *a == address)
            {
                return Err("升级包分段大小无效或地址重复".into());
            }
            let data = &bytes[offset..offset + length];
            if address != INFO {
                if length < 8 {
                    return Err("升级包缺少有效的启动向量".into());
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
                    return Err("升级包启动地址无效, 请检查 M4 / M7 固件".into());
                }
            }
            segments.push((address, data));
            offset += length;
        }
        let m7 = segments.iter().find(|(a, _)| *a == M7).map(|(_, b)| *b);
        let m4 = segments.iter().find(|(a, _)| *a == M4).map(|(_, b)| *b);
        if m7.is_none() && m4.is_none() {
            return Err("升级包不含 M4 或 M7 程序".into());
        }
        if (remote_name == "ota_m4.bin" && (m4.is_none() || m7.is_some()))
            || (remote_name == "ota_m7.bin" && (m7.is_none() || m4.is_some()))
        {
            return Err("目标文件名与包内固件不符; 双核包请使用 ota.bin".into());
        }
        let mut description = "NEO OTA 包".to_string();
        let mut details = String::new();
        for (address, data) in &segments {
            use std::fmt::Write;
            let _ = writeln!(details, "0x{address:08X}: {} 字节", data.len());
        }
        if let Some((_, info)) = segments.iter().find(|(a, _)| *a == INFO) {
            if info.len() != 296 || word(info, 4) != 296 || word(info, 8) != 0 || !crc_valid(info) {
                return Err("升级包版本信息损坏或格式不支持".into());
            }
            for (data, base, address) in [(m7, 144, M7), (m4, 284, M4)] {
                if let Some(data) = data
                    && (word(info, base) != address
                        || word(info, base + 4) as usize != data.len()
                        || word(info, base + 8) != crc32fast::hash(data))
                {
                    return Err("升级包版本信息与程序内容不一致".into());
                }
            }
            let label = |offset| {
                String::from_utf8_lossy(&info[offset..offset + 124])
                    .trim_end_matches('\0')
                    .to_string()
            };
            description = format!("NEO · M7 {} · M4 {}", word(info, 16), word(info, 156));
            details.push_str(&format!("M7: {}\nM4: {}", label(20), label(160)));
        }
        Ok(ImageInfo {
            description,
            details,
        })
    }
}
use crate::ethercat::{Slave, foe};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub fn is_neo(slave: &Slave) -> bool {
    slave.vendor == 0x4649_4946 && slave.product == 0x4143_4341
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageInfo {
    pub description: String,
    pub details: String,
}

pub fn preview(firmware: &foe::Firmware) -> Option<ImageInfo> {
    neo::inspect(&firmware.bytes, "ota.bin").ok()
}

pub fn preflight(
    slave: &Slave,
    firmware: &foe::Firmware,
    options: &foe::Options,
) -> Result<ImageInfo, String> {
    options.validate()?;
    if !slave.foe() {
        return Err("设备未声明支持 FoE".into());
    }
    if is_neo(slave) {
        if !options.bootstrap {
            return Err("此 NEO 固件必须在 BOOT 状态传输, 请勾选该选项".into());
        }
        neo::inspect(&firmware.bytes, &options.remote_name)
    } else {
        Ok(ImageInfo {
            description: "厂商升级文件".into(),
            details: "文件将原样传输; 格式和安装结果由设备确认".into(),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SoftwareVersion {
    Value(String),
    Unavailable(String),
}
impl SoftwareVersion {
    pub fn from_sdo(result: Result<Vec<u8>, String>) -> Self {
        let bytes = match result {
            Ok(bytes) => bytes,
            Err(error) => return Self::Unavailable(error),
        };
        let bytes = bytes.strip_suffix(&[0]).unwrap_or(&bytes);
        let Ok(value) = std::str::from_utf8(bytes) else {
            return Self::Unavailable("设备版本不是有效文本".into());
        };
        let value = value.trim_matches('\0').trim();
        if value.is_empty()
            || value.len() > 256
            || value.chars().any(char::is_control)
            || matches!(value.to_ascii_lowercase().as_str(), "n/a" | "unknown")
            || value
                .chars()
                .all(|c| matches!(c, '0' | '.' | '-' | 'x' | 'X' | ' '))
        {
            return Self::Unavailable("设备未提供有效的软件版本(0x100A)".into());
        }
        Self::Value(value.into())
    }
    pub fn label(&self) -> &str {
        match self {
            Self::Value(value) => value,
            Self::Unavailable(_) => "不可读取",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verification {
    Pending,
    Changed,
    Unchanged,
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Receipt {
    pub started_unix_secs: u64,
    pub interface: String,
    pub slave: Slave,
    pub path: PathBuf,
    pub remote_name: String,
    pub bootstrap: bool,
    pub sha256: String,
    pub total: usize,
    pub acknowledged: usize,
    pub image: ImageInfo,
    pub version_before: SoftwareVersion,
    pub version_after: Option<SoftwareVersion>,
    pub transferred: bool,
    pub transfer_error: Option<String>,
    pub check_error: Option<String>,
}
impl Receipt {
    pub fn verification(&self) -> Verification {
        match (&self.version_before, &self.version_after) {
            (_, None) => Verification::Pending,
            (SoftwareVersion::Value(before), Some(SoftwareVersion::Value(after))) => {
                if before == after {
                    Verification::Unchanged
                } else {
                    Verification::Changed
                }
            }
            _ => Verification::Unavailable,
        }
    }
    pub fn status(&self) -> &'static str {
        if !self.transferred {
            return "传输未完成, 升级未确认";
        }
        if self.transfer_error.is_some() {
            return "已传输, 设备状态异常";
        }
        if self.check_error.is_some() {
            return "版本核对失败, 升级未确认";
        }
        match self.verification() {
            Verification::Pending => "已传输, 升级未确认",
            Verification::Changed => "版本已变化, 请核对目标版本",
            Verification::Unchanged => "版本未变, 升级未确认",
            Verification::Unavailable => "版本无法核对, 升级未确认",
        }
    }
    pub fn matches_device(&self, other: &Slave) -> bool {
        let mut expected = self.slave.clone();
        expected.revision = other.revision;
        expected.same_device(other)
    }
}
