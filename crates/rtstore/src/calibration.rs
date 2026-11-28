use rtcore::{CalibrationBackup, CalibrationStore};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileBackup {
    calibration: CalibrationBackup,
    sha256: String,
}

pub struct LocalCalibrationStore {
    directory: PathBuf,
}
impl Default for LocalCalibrationStore {
    fn default() -> Self {
        Self {
            directory: rtcore::paths::data_directory().join("calibration"),
        }
    }
}
impl LocalCalibrationStore {
    fn path(&self, key: &str) -> Result<PathBuf, String> {
        if key.len() != 89
            || key.as_bytes()[24] != b'-'
            || !key
                .bytes()
                .enumerate()
                .all(|(i, b)| i == 24 || b.is_ascii_hexdigit())
        {
            return Err("校准备份身份无效。".into());
        }
        Ok(self.directory.join(format!("{key}.json")))
    }
}
impl CalibrationStore for LocalCalibrationStore {
    fn load(&self, key: &str) -> Result<Option<CalibrationBackup>, String> {
        let path = self.path(key)?;
        if !path.try_exists().map_err(|e| e.to_string())? {
            return Ok(None);
        }
        let backup = load(&path)?;
        if backup.key() != key {
            return Err("校准备份身份不匹配。".into());
        }
        Ok(Some(backup))
    }
    fn save(&self, backup: &CalibrationBackup) -> Result<(), String> {
        save(&self.path(&backup.key())?, backup)
    }
}

fn digest(backup: &CalibrationBackup) -> Result<String, String> {
    let data = serde_json::to_vec(backup).map_err(|e| e.to_string())?;
    Ok(format!("{:x}", Sha256::digest(data)))
}
pub fn save(path: &Path, backup: &CalibrationBackup) -> Result<(), String> {
    backup.validate()?;
    let envelope = FileBackup {
        calibration: backup.clone(),
        sha256: digest(backup)?,
    };
    let bytes = serde_json::to_vec_pretty(&envelope).map_err(|e| e.to_string())?;
    crate::write_atomic(path, &bytes)
}
pub fn load(path: &Path) -> Result<CalibrationBackup, String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(|e| format!("无法打开校准备份：{e}"))?
        .take(65537)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("无法读取校准备份：{e}"))?;
    if bytes.len() > 65536 {
        return Err("校准备份文件过大。".into());
    }
    let envelope: FileBackup =
        serde_json::from_slice(&bytes).map_err(|_| "校准备份格式不正确。")?;
    envelope.calibration.validate()?;
    if digest(&envelope.calibration)? != envelope.sha256 {
        return Err("校准备份校验失败，文件可能已损坏。".into());
    }
    Ok(envelope.calibration)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn backups_roundtrip_and_reject_corruption_or_wrong_identity() {
        let directory = std::env::temp_dir().join(format!(
            "abd-calibration-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let store = LocalCalibrationStore {
            directory: directory.clone(),
        };
        let backup = CalibrationBackup {
            version: 1,
            chip_uid: "a".repeat(24),
            firmware: "b".repeat(64),
            values: [0.75, -1.0, -1.0, 1.0, 10.0, 51.0, 1.0, 1.0],
        };
        store.save(&backup).unwrap();
        assert_eq!(store.load(&backup.key()).unwrap(), Some(backup.clone()));
        let mut other = backup.clone();
        other.chip_uid = "c".repeat(24);
        assert!(store.load(&other.key()).unwrap().is_none());
        assert!(store.path("../calibration.json").is_err());
        let path = store.path(&backup.key()).unwrap();
        let mut json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        json["calibration"]["values"][0] = serde_json::json!(1.5);
        std::fs::write(&path, serde_json::to_vec(&json).unwrap()).unwrap();
        assert!(load(&path).unwrap_err().contains("校验失败"));
        other.values[1] = 0.0;
        assert!(store.save(&other).is_err());
        std::fs::remove_dir_all(directory).unwrap();
    }
}
