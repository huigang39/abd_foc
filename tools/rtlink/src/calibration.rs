use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CalibrationBackup {
    pub version: u32,
    pub chip_uid: String,
    pub firmware: String,
    pub values: [f32; 8],
}

impl CalibrationBackup {
    pub fn key(&self) -> String {
        format!("{}-{}", self.chip_uid, self.firmware)
    }
    pub fn validate(&self) -> Result<(), String> {
        let hex = |s: &str, len| {
            s.len() == len
                && s.bytes().all(|b| b.is_ascii_hexdigit())
                && s.bytes().any(|b| b != b'0')
        };
        let v = self.values;
        if self.version != 1
            || !hex(&self.chip_uid, 24)
            || !hex(&self.firmware, 64)
            || v.iter().any(|v| !v.is_finite())
            || v[0].abs() > std::f32::consts::PI
            || ![-1.0, 1.0].contains(&v[1])
            || ![-1.0, 1.0].contains(&v[2])
            || ![0.0, 1.0].contains(&v[3])
            || v[4] < 1.0
            || v[4] > 65535.0
            || v[4].fract() != 0.0
            || v[5] <= 0.0
            || v[6] != 1.0
            || v[7] != 1.0
        {
            return Err("校准备份无效，请重新校准。".into());
        }
        Ok(())
    }
}

pub trait CalibrationStore: Send + 'static {
    fn load(&self, key: &str) -> Result<Option<CalibrationBackup>, String>;
    fn save(&self, backup: &CalibrationBackup) -> Result<(), String>;
    fn load_completed(&self, _chip_uid: &str) -> u32 {
        0
    }
    fn save_completed(&self, _chip_uid: &str, _mask: u32) {}
}
