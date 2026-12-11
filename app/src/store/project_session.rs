use crate::store::{load_project, preferences::preferences_path, write_atomic};
use abd_core::Project;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

const MAX_RECENT_PROJECTS: usize = 12;

#[derive(Serialize, Deserialize)]
struct Session {
    version: u32,
    path: Option<PathBuf>,
    #[serde(default)]
    recent: Vec<PathBuf>,
}

fn session_path() -> Result<PathBuf, String> {
    preferences_path()
        .map(|path| path.with_file_name("last-project.json"))
        .ok_or_else(|| "无法找到工程记录目录".into())
}

fn same_path(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        a.to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy())
    } else {
        a == b
    }
}

fn push_recent(list: &mut Vec<PathBuf>, path: PathBuf) {
    list.retain(|existing| !same_path(existing, &path));
    list.insert(0, path);
    list.truncate(MAX_RECENT_PROJECTS);
}

fn read_session(record: &Path) -> Result<Option<Session>, String> {
    let metadata = match fs::metadata(record) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(abd_core::diagnostics::io_error(
                "读取上次工程记录",
                record,
                &error,
            ));
        }
    };
    if metadata.len() > 64 * 1024 {
        return Err("上次工程记录过大, 无法读取".into());
    }
    let bytes = fs::read(record)
        .map_err(|error| abd_core::diagnostics::io_error("读取上次工程记录", record, &error))?;
    let session: Session = serde_json::from_slice(&bytes)
        .map_err(|error| format!("上次工程记录格式不正确: {error}"))?;
    if session.version != 1
        || session
            .path
            .as_ref()
            .is_some_and(|path| !path.is_absolute())
    {
        return Err("上次工程记录的版本或路径无效".into());
    }
    Ok(Some(session))
}

pub fn restore_last_project() -> Result<Option<(PathBuf, Project)>, String> {
    restore(&session_path()?)
}

pub fn remember_last_project(path: Option<&Path>) -> Result<(), String> {
    remember(&session_path()?, path)
}

pub fn load_recent_projects() -> Vec<PathBuf> {
    let Ok(path) = session_path() else {
        return Vec::new();
    };
    let Ok(Some(session)) = read_session(&path) else {
        return Vec::new();
    };
    let mut recent = Vec::new();
    if let Some(current) = session.path.filter(|p| p.is_absolute() && p.is_file()) {
        recent.push(current);
    }
    for entry in session.recent {
        if entry.is_absolute()
            && entry.is_file()
            && !recent.iter().any(|existing| same_path(existing, &entry))
        {
            recent.push(entry);
            if recent.len() >= MAX_RECENT_PROJECTS {
                break;
            }
        }
    }
    recent
}

pub fn record_recent_project(path: &Path) -> Result<Vec<PathBuf>, String> {
    if path.as_os_str().is_empty() {
        return Err("工程路径为空".into());
    }
    let record = session_path()?;
    let abs = std::path::absolute(path).map_err(|e| e.to_string())?;
    let mut recent = read_session(&record)
        .ok()
        .flatten()
        .map(|s| {
            let mut list = s.recent;
            if let Some(last) = s.path
                && !list.iter().any(|p| same_path(p, &last)) {
                    list.insert(0, last);
                }
            list
        })
        .unwrap_or_default();
    recent.retain(|p| p.is_absolute() && (same_path(p, &abs) || p.is_file()));
    push_recent(&mut recent, abs.clone());
    let bytes = serde_json::to_vec_pretty(&Session {
        version: 1,
        path: Some(abs),
        recent: recent.clone(),
    })
    .map_err(|e| e.to_string())?;
    write_atomic(&record, &bytes)?;
    Ok(recent)
}

pub fn clear_recent_projects(current: Option<&Path>) -> Result<Vec<PathBuf>, String> {
    let record = session_path()?;
    let path = current
        .filter(|p| !p.as_os_str().is_empty())
        .map(std::path::absolute)
        .transpose()
        .map_err(|e| e.to_string())?;
    let bytes = serde_json::to_vec_pretty(&Session {
        version: 1,
        path,
        recent: Vec::new(),
    })
    .map_err(|e| e.to_string())?;
    write_atomic(&record, &bytes)?;
    Ok(Vec::new())
}

fn restore(record: &Path) -> Result<Option<(PathBuf, Project)>, String> {
    let Some(session) = read_session(record)? else {
        return Ok(None);
    };
    session
        .path
        .map(|path| load_project(&path).map(|project| (path, project)))
        .transpose()
}

fn remember(record: &Path, path: Option<&Path>) -> Result<(), String> {
    if path.is_some_and(|path| path.as_os_str().is_empty()) {
        return Err("工程路径为空".into());
    }
    let path = path
        .map(std::path::absolute)
        .transpose()
        .map_err(|error| error.to_string())?;
    let mut recent = read_session(record)
        .ok()
        .flatten()
        .map(|s| s.recent)
        .unwrap_or_default();
    if let Some(abs) = &path {
        push_recent(&mut recent, abs.clone());
    }
    let bytes = serde_json::to_vec_pretty(&Session {
        version: 1,
        path,
        recent,
    })
    .map_err(|error| error.to_string())?;
    write_atomic(record, &bytes)
}


