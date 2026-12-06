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


