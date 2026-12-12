use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BuildPaths {
    pub codebase: Option<PathBuf>,
    pub sdks: BTreeMap<String, PathBuf>,
}

impl BuildPaths {
    pub fn file_path() -> PathBuf {
        data_directory().join("build-paths.json")
    }

    pub fn load() -> Self {
        let path = Self::file_path();
        let Ok(meta) = std::fs::metadata(&path) else {
            return Self::default();
        };
        if meta.len() > 256 * 1024 {
            return Self::default();
        }
        std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::file_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
        if let Err(err) = std::fs::rename(&tmp, &path) {
            let _ = std::fs::remove_file(&path);
            std::fs::rename(&tmp, &path).map_err(|_| err.to_string())?;
        }
        Ok(())
    }

    pub fn has_overrides(&self) -> bool {
        self.codebase.is_some() || !self.sdks.is_empty()
    }
}

pub fn normalize_codebase_dir(candidate: &Path) -> Result<PathBuf, String> {
    if candidate.join("library.json").is_file() {
        return candidate.canonicalize().map_err(|e| e.to_string());
    }
    let nested = candidate.join("codebase");
    if nested.join("library.json").is_file() {
        return nested.canonicalize().map_err(|e| e.to_string());
    }
    Err("所选目录未找到 library.json (请选择 codebase 目录或包含 codebase 的根目录)".into())
}

pub fn set_configured_codebase(dir: Option<PathBuf>) -> Result<Option<PathBuf>, String> {
    let normalized = match dir {
        Some(path) => Some(normalize_codebase_dir(&path)?),
        None => None,
    };
    let mut cfg = BuildPaths::load();
    cfg.codebase = normalized.clone();
    cfg.save()?;
    Ok(normalized)
}

pub fn set_configured_sdk(platform_id: &str, dir: Option<PathBuf>) -> Result<(), String> {
    let mut cfg = BuildPaths::load();
    if let Some(path) = dir {
        let canonical = path.canonicalize().map_err(|e| e.to_string())?;
        cfg.sdks.insert(platform_id.to_owned(), canonical);
    } else {
        cfg.sdks.remove(platform_id);
    }
    cfg.save()
}

pub fn reset_configured_build_paths() -> Result<(), String> {
    BuildPaths::default().save()
}

pub fn resolve_codebase(workspace: &Path) -> PathBuf {
    if let Some(configured) = BuildPaths::load().codebase
        && let Ok(valid) = normalize_codebase_dir(&configured)
    {
        return valid;
    }
    if let Some(env_dir) = std::env::var_os("ABD_FOC_CODEBASE")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        && let Ok(valid) = normalize_codebase_dir(&env_dir)
    {
        return valid;
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
        && let Ok(valid) = normalize_codebase_dir(exe_dir)
    {
        return valid;
    }
    let app_data_cb = data_directory().join("codebase");
    if app_data_cb.join("library.json").is_file() {
        return app_data_cb;
    }
    if let Ok(valid) = normalize_codebase_dir(workspace) {
        return valid;
    }
    workspace.join("codebase")
}

pub fn configured_sdk(platform_id: &str) -> Option<PathBuf> {
    if let Some(path) = BuildPaths::load().sdks.get(platform_id)
        && path.is_dir()
    {
        return Some(path.clone());
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        for candidate in [
            exe_dir.join("sdks").join(platform_id),
            exe_dir.join("runtime/sdks").join(platform_id),
        ] {
            if candidate.is_dir() {
                return Some(candidate);
            }
        }
    }
    let data_sdk = data_directory().join("sdks").join(platform_id);
    if data_sdk.is_dir() {
        return Some(data_sdk);
    }
    None
}

pub fn workspace_root() -> PathBuf {
    if let Some(cb) = BuildPaths::load().codebase
        && let Ok(valid) = normalize_codebase_dir(&cb)
    {
        if valid.file_name().is_some_and(|n| n == "codebase")
            && let Some(parent) = valid.parent()
        {
            return parent.to_path_buf();
        }
        return valid;
    }
    let root = std::env::var_os("ABD_FOC_ROOT")
        .filter(|value| !value.is_empty())
        .or_else(|| std::env::var_os("ADB_FOC_ROOT").filter(|value| !value.is_empty()))
        .map(PathBuf::from)
        .or_else(|| bundled_root(&std::env::current_exe().ok()?))
        .unwrap_or_else(|| {
            let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
            for candidate in [manifest.join(".."), manifest.join("../..")] {
                if candidate.join("codebase/library.json").is_file() {
                    return candidate;
                }
            }
            if let Ok(exe) = std::env::current_exe()
                && let Some(dir) = exe.parent()
            {
                return dir.to_path_buf();
            }
            let fallback = data_directory();
            let _ = std::fs::create_dir_all(&fallback);
            fallback
        });
    root.canonicalize().unwrap_or(root)
}

fn bundled_root(executable: &Path) -> Option<PathBuf> {
    let directory = executable.parent()?;
    directory
        .join("codebase/library.json")
        .is_file()
        .then(|| directory.to_path_buf())
}

pub fn renamed_directory(parent: &Path, name: &str, legacy: &str) -> PathBuf {
    let directory = parent.join(name);
    let previous = parent.join(legacy);
    if directory.exists() || !previous.is_dir() {
        return directory;
    }
    if std::fs::rename(&previous, &directory).is_err() {
        return previous;
    }

    #[cfg(unix)]
    let _ = std::os::unix::fs::symlink(name, &previous);
    directory
}

fn user_data_parent() -> Option<PathBuf> {
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(local));
    }
    if cfg!(target_os = "macos")
        && let Some(home) = std::env::var_os("HOME").filter(|value| !value.is_empty())
    {
        return Some(PathBuf::from(home).join("Library/Application Support"));
    }
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(xdg));
    }
    if let Some(home) = std::env::var_os("HOME").filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(home).join(".local/share"));
    }
    None
}

pub fn data_directory() -> PathBuf {
    match user_data_parent() {
        Some(parent) => renamed_directory(&parent, "ABD-FOC", "ADB-FOC"),
        None => workspace_root().join(".abd-foc"),
    }
}

pub fn clean_project_stem<'a>(file: &'a Path, fallback: &'a str) -> &'a str {
    if let Some(fname) = file.file_name().and_then(|s| s.to_str()) {
        for suffix in [
            ".rtcode.json",
            ".rtstudio.json",
            ".rtlink.json",
            ".rtscope.json",
            ".json",
        ] {
            if let Some(stripped) = fname.strip_suffix(suffix)
                && !stripped.is_empty()
            {
                return stripped;
            }
        }
    }
    file.file_stem().and_then(|s| s.to_str()).unwrap_or(fallback)
}

pub fn resolve_project_file(dir_or_file: &Path) -> PathBuf {
    if dir_or_file.is_dir()
        && let Some(stem) = dir_or_file.file_name().and_then(|s| s.to_str())
    {
        let rtcode_p = dir_or_file.join(format!("{stem}.rtcode.json"));
        if rtcode_p.is_file() {
            return rtcode_p;
        }
        let legacy_p = dir_or_file.join(format!("{stem}.json"));
        if legacy_p.is_file() {
            return legacy_p;
        }
    }
    if !dir_or_file.exists()
        && let Some(fname) = dir_or_file.file_name().and_then(|s| s.to_str())
        && let Some(stem) = fname.strip_suffix(".json")
        && !stem.ends_with(".rtcode")
        && let Some(parent) = dir_or_file.parent()
    {
        let rtcode_p = parent.join(format!("{stem}.rtcode.json"));
        if rtcode_p.is_file() {
            return rtcode_p;
        }
    }
    dir_or_file.to_path_buf()
}

pub fn project_output(name: &str, file: Option<&Path>) -> PathBuf {
    match file {
        Some(file) => {
            let parent = file.parent().unwrap_or(Path::new("."));
            let stem = clean_project_stem(file, name);
            let same_folder = parent
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|dir| dir.eq_ignore_ascii_case(stem));
            if same_folder {
                parent.to_path_buf()
            } else {
                parent.join(stem)
            }
        }
        None => data_directory()
            .join("build/firmware")
            .join(project_slug(name)),
    }
}

pub fn project_slug(name: &str) -> String {
    let mut slug = String::new();
    for c in name.trim().chars().take(80) {
        let c = if c.is_alphanumeric() || c == '_' {
            c
        } else {
            '-'
        };
        if c != '-' || (!slug.is_empty() && !slug.ends_with('-')) {
            slug.push(c);
        }
    }
    let slug = slug.trim_matches('-');
    format!(
        "project-{}",
        if slug.is_empty() { "untitled" } else { slug }
    )
}
