use abd_core::{CalibrationBackup, CalibrationStore};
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

#[derive(Serialize, Deserialize)]
struct CompletedRecord {
    chip_uid: String,
    mask: u32,
}

pub struct LocalCalibrationStore {
    directory: PathBuf,
}
impl Default for LocalCalibrationStore {
    fn default() -> Self {
        Self {
            directory: abd_core::paths::data_directory().join("calibration"),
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

    fn completed_path(&self, chip_uid: &str) -> Option<PathBuf> {
        (chip_uid.len() == 24
            && chip_uid.bytes().all(|b| b.is_ascii_hexdigit())
            && chip_uid.bytes().any(|b| b != b'0'))
        .then(|| self.directory.join(format!("completed-{chip_uid}.json")))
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
    fn load_completed(&self, chip_uid: &str) -> u32 {
        let Some(path) = self.completed_path(chip_uid) else {
            return 0;
        };
        std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<CompletedRecord>(&bytes).ok())
            .filter(|record| record.chip_uid == chip_uid)
            .map_or(0, |record| record.mask)
    }
    fn save_completed(&self, chip_uid: &str, mask: u32) {
        let Some(path) = self.completed_path(chip_uid) else {
            return;
        };
        let record = CompletedRecord {
            chip_uid: chip_uid.to_owned(),
            mask,
        };
        if let Ok(bytes) = serde_json::to_vec_pretty(&record) {
            let _ = crate::store::write_atomic(&path, &bytes);
        }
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
    crate::store::write_atomic(path, &bytes)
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


