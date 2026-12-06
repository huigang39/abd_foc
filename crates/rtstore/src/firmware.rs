use rtcore::Project;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FirmwareRecord {
    pub version: u32,
    pub id: String,
    pub name: String,
    pub fingerprint: Option<String>,
    pub compiled_at: String,
    pub build_id: String,
    pub sha256: String,
}

pub fn directory() -> PathBuf {
    rtcore::paths::data_directory().join("firmware")
}
pub fn fingerprint(project: &Project) -> String {
    let mut project = project.clone();
    project.ensure_configuration();
    project.sync_configuration();
    let mut value = project.document().clone();
    if let Some(value) = value.as_object_mut() {
        value.remove("revision");
        value.remove("updatedAt");
    }
    format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&value).unwrap_or_default())
    )
}
fn checksum(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|e| format!("无法读取固件：{e}"))?;
    let mut digest = Sha256::new();
    let mut buffer = [0; 65536];
    loop {
        let n = file.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        digest.update(&buffer[..n]);
    }
    Ok(format!("{digest:x}", digest = digest.finalize()))
}
impl FirmwareRecord {
    pub fn mcu(&self, root: &Path) -> Result<Option<String>, String> {
        let path = self.folder(root)?.join("manifest.json");
        let manifest: Value = serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        Ok(manifest["mcu"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned))
    }
    pub fn folder(&self, root: &Path) -> Result<PathBuf, String> {
        if self.version != 1
            || self.id.is_empty()
            || !self.id.bytes().all(|b| b.is_ascii_digit() || b == b'-')
        {
            return Err("固件历史记录格式无效。".into());
        }
        Ok(root.join(&self.id))
    }
    pub fn hex(&self, root: &Path) -> Result<PathBuf, String> {
        Ok(self.folder(root)?.join("foc.hex"))
    }
    pub fn verify(&self, root: &Path) -> Result<PathBuf, String> {
        let path = self.hex(root)?;
        if !path.is_file() {
            return Err("历史固件文件已丢失，请选择其他记录。".into());
        }
        if checksum(&path)? != self.sha256 {
            return Err("历史固件校验失败，请选择其他记录或重新编译。".into());
        }
        Ok(path)
    }
}
pub struct Catalog {
    pub records: Vec<FirmwareRecord>,
    pub warnings: Vec<String>,
}
pub fn list(root: &Path) -> Result<Vec<FirmwareRecord>, String> {
    Ok(scan(root)?.records)
}
pub fn scan(root: &Path) -> Result<Catalog, String> {
    let mut catalog = Catalog {
        records: Vec::new(),
        warnings: Vec::new(),
    };
    if !root.try_exists().map_err(|e| e.to_string())? {
        return Ok(catalog);
    }
    for entry in fs::read_dir(root).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path().join("record.json");
        if !path.is_file() {
            continue;
        }
        let result = (|| -> Result<FirmwareRecord, String> {
            let record: FirmwareRecord =
                serde_json::from_slice(&fs::read(&path).map_err(|e| e.to_string())?)
                    .map_err(|_| format!("固件历史记录损坏：{}", path.display()))?;
            if record.folder(root)? != entry.path() {
                return Err("固件历史路径不匹配。".into());
            }
            Ok(record)
        })();
        match result {
            Ok(record) => catalog.records.push(record),
            Err(error) => catalog.warnings.push(error),
        }
    }
    catalog.records.sort_by(|a, b| {
        b.compiled_at
            .cmp(&a.compiled_at)
            .then_with(|| b.id.cmp(&a.id))
    });
    Ok(catalog)
}
pub fn archive(
    root: &Path,
    report: &Value,
    project: Option<&Project>,
) -> Result<FirmwareRecord, String> {
    if report["status"] != "built" || report["firmwareReady"] != true {
        return Err("只有成功编译的固件可以归档。".into());
    }
    let artifacts = report["artifacts"].as_array().ok_or("缺少固件产物记录。")?;
    let hex = artifacts
        .iter()
        .find(|a| a["kind"] == "hex")
        .and_then(|a| a["path"].as_str())
        .ok_or("没有找到 HEX 固件。")?;
    let hash = checksum(Path::new(hex))?;
    if let Some(expected) = artifacts
        .iter()
        .find(|a| a["kind"] == "hex")
        .and_then(|a| a["sha256"].as_str())
        && expected != hash
    {
        return Err("编译产物已变化，不能归档。".into());
    }
    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let record = FirmwareRecord {
        version: 1,
        id: format!("{stamp}-{}", std::process::id()),
        name: project
            .map(|p| p.name.clone())
            .unwrap_or_else(|| report["profile"].as_str().unwrap_or("历史固件").into()),
        fingerprint: project.map(fingerprint),
        compiled_at: report["compiledAt"].as_str().unwrap_or("").into(),
        build_id: report["identity"]["buildId"].as_str().unwrap_or("").into(),
        sha256: hash,
    };
    let folder = record.folder(root)?;
    fs::create_dir(&folder).map_err(|e| e.to_string())?;
    fs::copy(hex, folder.join("foc.hex")).map_err(|e| e.to_string())?;
    record.verify(root)?;
    let mut archived = report.clone();
    archived["originalBuildRoot"] = archived["root"].clone();
    archived["root"] = Value::String(folder.display().to_string());
    if let Some(artifacts) = archived["artifacts"].as_array_mut() {
        for (i, artifact) in artifacts.iter_mut().enumerate() {
            let Some(source) = artifact["path"].as_str().map(PathBuf::from) else {
                continue;
            };
            let kind = artifact["kind"].as_str().unwrap_or("");
            let target = if kind == "hex" {
                Some(folder.join("foc.hex"))
            } else if kind == "manifest" {
                Some(folder.join("manifest.json"))
            } else if matches!(kind, "bin" | "elf") && source.is_file() {
                let target = folder.join(format!("{i}.{kind}"));
                fs::copy(&source, &target).map_err(|e| e.to_string())?;
                Some(target)
            } else {
                None
            };
            if let Some(target) = target {
                artifact["path"] = Value::String(target.display().to_string());
            }
        }
    }
    crate::write_atomic(
        &folder.join("manifest.json"),
        &serde_json::to_vec_pretty(&archived).map_err(|e| e.to_string())?,
    )?;
    if let Some(project) = project {
        crate::save_project(&folder.join("project.json"), project)?;
    } else {
        archive_configuration(&folder, Path::new(hex))?;
    }
    crate::write_atomic(
        &folder.join("record.json"),
        &serde_json::to_vec_pretty(&record).map_err(|e| e.to_string())?,
    )?;
    Ok(record)
}
fn archive_configuration(folder: &Path, hex: &Path) -> Result<(), String> {
    let snapshot = hex
        .parent()
        .unwrap_or(Path::new("."))
        .join("reports/project.json");
    let destination = folder.join("configuration.json");
    if snapshot.is_file() && !destination.is_file() {
        crate::write_atomic(
            &destination,
            &fs::read(snapshot).map_err(|e| e.to_string())?,
        )?;
    }
    Ok(())
}

pub fn import_previous(root: &Path, output: &Path) -> Result<Option<FirmwareRecord>, String> {
    let path = output.join("manifest.json");
    if !path.is_file() {
        return Ok(None);
    }
    let report: Value = serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    if report["status"] != "built" || report["firmwareReady"] != true {
        return Ok(None);
    }
    let hex = report["artifacts"]
        .as_array()
        .and_then(|a| a.iter().find(|a| a["kind"] == "hex"))
        .and_then(|a| a["path"].as_str());
    if hex.is_none_or(|path| !Path::new(path).is_file()) {
        return Ok(None);
    }
    let id = report["identity"]["buildId"].as_str().unwrap_or("");
    let hash = checksum(Path::new(hex.unwrap()))?;
    if let Some(record) = list(root)?
        .iter()
        .find(|r| r.build_id == id && r.sha256 == hash)
    {
        archive_configuration(&record.folder(root)?, Path::new(hex.unwrap()))?;
        return Ok(None);
    }
    archive(root, &report, None).map(Some)
}


