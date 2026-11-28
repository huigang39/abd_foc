mod neo;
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
        return Err("设备未声明支持 FoE。".into());
    }
    if is_neo(slave) {
        if !options.bootstrap {
            return Err("此 NEO 固件必须在 BOOT 状态传输，请勾选该选项。".into());
        }
        neo::inspect(&firmware.bytes, &options.remote_name)
    } else {
        Ok(ImageInfo {
            description: "厂商升级文件".into(),
            details: "文件将原样传输；格式和安装结果由设备确认。".into(),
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
            return Self::Unavailable("设备版本不是有效文本。".into());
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
            return Self::Unavailable("设备未提供有效的软件版本（0x100A）。".into());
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
            return "传输未完成，升级未确认";
        }
        if self.transfer_error.is_some() {
            return "已传输，设备状态异常";
        }
        if self.check_error.is_some() {
            return "版本核对失败，升级未确认";
        }
        match self.verification() {
            Verification::Pending => "已传输，升级未确认",
            Verification::Changed => "版本已变化，请核对目标版本",
            Verification::Unchanged => "版本未变，升级未确认",
            Verification::Unavailable => "版本无法核对，升级未确认",
        }
    }
    pub fn matches_device(&self, other: &Slave) -> bool {
        let mut expected = self.slave.clone();
        expected.revision = other.revision;
        expected.same_device(other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn placeholders_and_invalid_sdo_text_are_not_version_evidence() {
        for bytes in [b"0".as_slice(), b"00.00\0", b"", b"\xff", b"1\n2", b"N/A"] {
            assert!(matches!(
                SoftwareVersion::from_sdo(Ok(bytes.to_vec())),
                SoftwareVersion::Unavailable(_)
            ));
        }
        assert_eq!(
            SoftwareVersion::from_sdo(Ok(b"1.2.3\0".to_vec())),
            SoftwareVersion::Value("1.2.3".into())
        );
    }
    #[test]
    fn other_vendors_do_not_inherit_neo_file_rules() {
        let slave = Slave {
            vendor: 2,
            product: 3,
            mailbox_protocols: 8,
            ..Slave::default()
        };
        let firmware = foe::Firmware::from_bytes(vec![1, 2, 3]).unwrap();
        let options = foe::Options {
            remote_name: "vendor.efw".into(),
            bootstrap: false,
            ..Default::default()
        };
        assert!(preflight(&slave, &firmware, &options).is_ok());
        let neo = Slave {
            vendor: 0x4649_4946,
            product: 0x4143_4341,
            ..slave
        };
        assert!(
            preflight(&neo, &firmware, &options)
                .unwrap_err()
                .contains("BOOT")
        );
    }
}
