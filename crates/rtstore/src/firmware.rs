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

#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let root = std::env::temp_dir().join(format!("abd-firmware-history-{stamp}"));
            fs::create_dir_all(root.join("build")).unwrap();
            Self(root)
        }
        fn report(&self, contents: &[u8], id: &str) -> Value {
            let path = self.0.join("build/foc.hex");
            fs::write(&path, contents).unwrap();
            serde_json::json!({"status":"built","firmwareReady":true,"profile":"Test","root":self.0.join("build"),"compiledAt":"2026-11-26T10:00:00Z","identity":{"buildId":id},"artifacts":[{"kind":"hex","path":path,"sha256":checksum(&path).unwrap()}]})
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn archived_target_is_preserved_independently_of_the_active_project() {
        let fixture = Fixture::new();
        let root = fixture.0.join("history");
        let mut report = fixture.report(b"hpm", "hpm-build");
        report["mcu"] = serde_json::json!("HPM5E3YIGN1");
        let record = archive(&root, &report, None).unwrap();
        assert_eq!(record.mcu(&root).unwrap().as_deref(), Some("HPM5E3YIGN1"));
        let old = archive(&root, &fixture.report(b"old", "old-build"), None).unwrap();
        assert_eq!(old.mcu(&root).unwrap(), None);
    }

    #[test]
    fn successful_builds_survive_restarts_overwrites_and_removed_build_directories() {
        let fixture = Fixture::new();
        let root = fixture.0.join("history");
        let project = Project::reference_example();
        let first = archive(&root, &fixture.report(b"first", "a"), Some(&project)).unwrap();
        let second = archive(&root, &fixture.report(b"second", "b"), Some(&project)).unwrap();
        assert_ne!(first.id, second.id);
        fs::remove_dir_all(fixture.0.join("build")).unwrap();
        let records = list(&root).unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(fs::read(first.verify(&root).unwrap()).unwrap(), b"first");
        assert_eq!(fs::read(second.verify(&root).unwrap()).unwrap(), b"second");
        let restored =
            crate::load_project(&first.folder(&root).unwrap().join("project.json")).unwrap();
        assert_eq!(
            first.fingerprint.as_deref(),
            Some(fingerprint(&restored).as_str())
        );
        fs::write(first.hex(&root).unwrap(), b"corrupted").unwrap();
        assert!(first.verify(&root).is_err());
        assert!(second.verify(&root).is_ok());
        fs::remove_file(second.hex(&root).unwrap()).unwrap();
        assert_eq!(list(&root).unwrap().len(), 2);
        assert!(second.verify(&root).unwrap_err().contains("丢失"));
    }
    #[test]
    fn failed_or_changed_builds_do_not_replace_history_and_legacy_import_is_idempotent() {
        let fixture = Fixture::new();
        let root = fixture.0.join("history");
        let mut report = fixture.report(b"old", "old-id");
        fs::create_dir_all(fixture.0.join("build/reports")).unwrap();
        fs::write(
            fixture.0.join("build/reports/project.json"),
            br#"{"name":"Test"}"#,
        )
        .unwrap();
        fs::write(
            fixture.0.join("build/manifest.json"),
            serde_json::to_vec(&report).unwrap(),
        )
        .unwrap();
        assert!(
            import_previous(&root, &fixture.0.join("build"))
                .unwrap()
                .is_some()
        );
        assert!(
            import_previous(&root, &fixture.0.join("build"))
                .unwrap()
                .is_none()
        );
        report["status"] = "generated".into();
        assert!(archive(&root, &report, None).is_err());
        report["status"] = "built".into();
        fs::write(fixture.0.join("build/foc.hex"), b"changed").unwrap();
        assert!(archive(&root, &report, None).is_err());
        assert_eq!(list(&root).unwrap().len(), 1);
        assert!(
            list(&root).unwrap()[0]
                .folder(&root)
                .unwrap()
                .join("configuration.json")
                .is_file()
        );
        fs::create_dir(root.join("12345")).unwrap();
        fs::write(root.join("12345/record.json"), b"broken").unwrap();
        let catalog = scan(&root).unwrap();
        assert_eq!(catalog.records.len(), 1);
        assert_eq!(catalog.warnings.len(), 1);
        assert!(list(&root).unwrap()[0].verify(&root).is_ok());
    }
    #[test]
    fn configuration_matching_ignores_edit_counters_but_detects_real_changes() {
        let mut project = Project::reference_example();
        let initial = fingerprint(&project);
        project.revision += 1;
        let config = project.configuration.as_mut().unwrap();
        config.0["revision"] = serde_json::json!(55);
        config.0["updatedAt"] = "tomorrow".into();
        assert_eq!(fingerprint(&project), initial);
        project.configuration.as_mut().unwrap().0["build"]["optimization"] = "different".into();
        assert_ne!(fingerprint(&project), initial);
    }
}
