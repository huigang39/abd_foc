use crate::{load_project, preferences::preferences_path, write_atomic};
use rtcore::Project;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize)]
struct Session {
    version: u32,
    path: Option<PathBuf>,
}

fn session_path() -> Result<PathBuf, String> {
    preferences_path()
        .map(|path| path.with_file_name("last-project.json"))
        .ok_or_else(|| "无法找到工程记录目录。".into())
}

/// Reopen the saved file, so external edits are respected and discarded changes
/// cannot reappear from an editor snapshot.
pub fn restore_last_project() -> Result<Option<(PathBuf, Project)>, String> {
    restore(&session_path()?)
}

pub fn remember_last_project(path: Option<&Path>) -> Result<(), String> {
    remember(&session_path()?, path)
}

fn restore(record: &Path) -> Result<Option<(PathBuf, Project)>, String> {
    let metadata = match fs::metadata(record) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(rtcore::diagnostics::io_error(
                "读取上次工程记录",
                record,
                &error,
            ));
        }
    };
    if metadata.len() > 64 * 1024 {
        return Err("上次工程记录过大，无法读取。".into());
    }
    let bytes = fs::read(record)
        .map_err(|error| rtcore::diagnostics::io_error("读取上次工程记录", record, &error))?;
    let session: Session = serde_json::from_slice(&bytes)
        .map_err(|error| format!("上次工程记录格式不正确：{error}"))?;
    if session.version != 1
        || session
            .path
            .as_ref()
            .is_some_and(|path| !path.is_absolute())
    {
        return Err("上次工程记录的版本或路径无效。".into());
    }
    session
        .path
        .map(|path| load_project(&path).map(|project| (path, project)))
        .transpose()
}

fn remember(record: &Path, path: Option<&Path>) -> Result<(), String> {
    if path.is_some_and(|path| path.as_os_str().is_empty()) {
        return Err("工程路径为空。".into());
    }
    let path = path
        .map(std::path::absolute)
        .transpose()
        .map_err(|error| error.to_string())?;
    let bytes = serde_json::to_vec_pretty(&Session { version: 1, path })
        .map_err(|error| error.to_string())?;
    write_atomic(record, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            Self(std::env::temp_dir().join(format!(
                "abd-project-session-{}-{stamp}",
                std::process::id()
            )))
        }
        fn record(&self) -> PathBuf {
            self.0.join("settings/last-project.json")
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn restart_reopens_the_last_closed_file_and_reads_its_saved_contents() {
        let fixture = Fixture::new();
        let record = fixture.record();
        assert!(restore(&record).unwrap().is_none());
        let first = fixture.0.join("电机 A.foc.json");
        let second = fixture.0.join("电机 B.foc.json");
        let mut a = Project::reference_new();
        a.name = "A".into();
        crate::save_project(&first, &a).unwrap();
        let mut b = a.clone();
        b.name = "B".into();
        crate::save_project(&second, &b).unwrap();
        remember(&record, Some(&first)).unwrap();
        remember(&record, Some(&second)).unwrap();
        let (path, restored) = restore(&record).unwrap().unwrap();
        assert_eq!(path, second);
        assert_eq!(restored.name, "B");

        // Changes explicitly discarded in the editor never overwrite the file.
        b.name = "unsaved edit".into();
        remember(&record, Some(&second)).unwrap();
        assert_ne!(restore(&record).unwrap().unwrap().1.name, b.name);
        b.name = "updated on disk".into();
        crate::save_project(&second, &b).unwrap();
        assert_eq!(restore(&record).unwrap().unwrap().1.name, b.name);

        // An untitled project closed without saving starts blank next time.
        remember(&record, None).unwrap();
        assert!(restore(&record).unwrap().is_none());
        assert_eq!(crate::load_project(&second).unwrap().name, b.name);
    }

    #[test]
    fn failed_restore_keeps_the_record_and_never_replaces_the_project() {
        let fixture = Fixture::new();
        let record = fixture.record();
        let path = fixture.0.join("missing.json");
        remember(&record, Some(&path)).unwrap();
        let original_record = fs::read(&record).unwrap();
        assert!(restore(&record).is_err());
        assert_eq!(fs::read(&record).unwrap(), original_record);
        fs::write(&path, b"invalid JSON").unwrap();
        assert!(restore(&record).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"invalid JSON");
        assert_eq!(fs::read(&record).unwrap(), original_record);
        crate::save_project(&path, &Project::reference_new()).unwrap();
        assert!(restore(&record).unwrap().is_some());
        for invalid in [
            b"{}".as_slice(),
            br#"{"version":1,"path":"relative.json"}"#,
            br#"{"version":2,"path":null}"#,
        ] {
            fs::write(&record, invalid).unwrap();
            assert!(restore(&record).is_err());
        }
    }
}
