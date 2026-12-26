use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BuildPaths {
    pub codebase: Option<PathBuf>,
    pub sdks: BTreeMap<String, PathBuf>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub components: BTreeMap<String, ComponentVersion>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub previous: BTreeMap<String, PreviousComponent>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub component_history: BTreeMap<String, Vec<PreviousComponent>>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviousComponent {
    pub root: PathBuf,
    pub version: Option<ComponentVersion>,
}

impl PreviousComponent {
    pub fn key(&self, component: &str) -> String {
        use sha2::{Digest, Sha256};
        let mut hash = Sha256::new();
        hash.update(component.as_bytes());
        hash.update([0]);
        hash.update(self.root.as_os_str().as_encoded_bytes());
        if let Some(v) = &self.version {
            hash.update([0]);
            hash.update(v.version.as_bytes());
            hash.update([0]);
            hash.update(v.sha256.as_bytes());
        }
        format!("{:x}", hash.finalize())
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentVersion {
    pub version: String,
    pub sha256: String,
}

impl BuildPaths {
    pub fn saved_versions(&self, id: &str) -> Vec<&PreviousComponent> {
        let active = if id == "codebase" {
            self.codebase.as_ref()
        } else {
            self.sdks.get(id)
        };
        let mut roots = std::collections::BTreeSet::new();
        let mut hashes = std::collections::BTreeSet::new();
        if let Some(path) = active.filter(|p| p.is_dir()) {
            roots.insert(path);
            if let Some(v) = self.components.get(id) {
                hashes.insert(&v.sha256);
            }
        }
        self.previous
            .get(id)
            .into_iter()
            .chain(self.component_history.get(id).into_iter().flatten())
            .filter(|item| item.root.is_dir() && roots.insert(&item.root))
            .filter(|item| {
                item.version
                    .as_ref()
                    .is_none_or(|v| v.sha256.is_empty() || hashes.insert(&v.sha256))
            })
            .collect()
    }

    pub fn activate(
        id: &str,
        root: PathBuf,
        installed: Option<ComponentVersion>,
    ) -> Result<(), String> {
        let mut config = Self::load();
        let old = if id == "codebase" {
            config.codebase.clone()
        } else {
            config.sdks.get(id).cloned()
        };
        let mut saved = config
            .saved_versions(id)
            .into_iter()
            .cloned()
            .collect::<Vec<_>>();
        if let Some(old) = old.filter(|p| p != &root && p.is_dir()) {
            saved.insert(
                0,
                PreviousComponent {
                    root: old,
                    version: config.components.get(id).cloned(),
                },
            );
        }
        saved.retain(|item| {
            item.root != root
                && !installed.as_ref().is_some_and(|new| {
                    !new.sha256.is_empty()
                        && item
                            .version
                            .as_ref()
                            .is_some_and(|v| v.sha256 == new.sha256)
                })
        });
        if saved.is_empty() {
            config.previous.remove(id);
        } else {
            config.previous.insert(id.to_owned(), saved.remove(0));
        }
        if saved.is_empty() {
            config.component_history.remove(id);
        } else {
            config.component_history.insert(id.to_owned(), saved);
        }
        if id == "codebase" {
            config.codebase = Some(root);
        } else {
            config.sdks.insert(id.to_owned(), root);
        }
        if let Some(version) = installed {
            config.components.insert(id.to_owned(), version);
        } else {
            config.components.remove(id);
        }
        config.save()
    }

    pub fn file_path() -> PathBuf {
        data_directory().join("build-paths.json")
    }

    fn cache() -> &'static std::sync::RwLock<
        Option<(PathBuf, Option<(std::time::SystemTime, u64)>, BuildPaths)>,
    > {
        type Stamp = Option<(std::time::SystemTime, u64)>;
        static CACHE: std::sync::LazyLock<std::sync::RwLock<Option<(PathBuf, Stamp, BuildPaths)>>> =
            std::sync::LazyLock::new(|| std::sync::RwLock::new(None));
        &CACHE
    }

    pub fn load() -> Self {
        let path = Self::file_path();
        let meta = std::fs::metadata(&path).ok();
        let stamp = meta
            .as_ref()
            .and_then(|m| Some((m.modified().ok()?, m.len())));
        if let Some((cached_path, cached_stamp, cached)) = Self::cache()
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            && *cached_path == path
            && *cached_stamp == stamp
            && (meta.is_none() || stamp.is_some())
        {
            return cached.clone();
        }
        let loaded = match meta {
            None => Self::default(),
            Some(m) if m.len() > 256 * 1024 => Self::default(),
            Some(_) => std::fs::read(&path)
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .unwrap_or_default(),
        };
        *Self::cache().write().unwrap_or_else(|e| e.into_inner()) =
            Some((path, stamp, loaded.clone()));
        loaded
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::file_path();
        let parent = path.parent().ok_or("构建路径配置目录无效")?;
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        if bytes.len() > 256 * 1024 {
            return Err("组件配置超过大小限制, 保留原有配置".into());
        }
        let mut tmp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
        std::io::Write::write_all(&mut tmp, &bytes).map_err(|e| e.to_string())?;
        tmp.persist(path).map_err(|e| e.to_string())?;
        *Self::cache().write().unwrap_or_else(|e| e.into_inner()) = None;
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
    let nested = candidate.join("slave");
    if nested.join("library.json").is_file() {
        return nested.canonicalize().map_err(|e| e.to_string());
    }
    Err("所选目录未找到 library.json (请选择 slave 目录或包含 slave 的根目录)".into())
}

pub fn set_configured_codebase(dir: Option<PathBuf>) -> Result<Option<PathBuf>, String> {
    let normalized = match dir {
        Some(path) => Some(normalize_codebase_dir(&path)?),
        None => None,
    };
    let mut cfg = BuildPaths::load();
    cfg.components.remove("codebase");
    cfg.codebase = normalized.clone();
    cfg.save()?;
    Ok(normalized)
}

pub fn set_configured_sdk(platform_id: &str, dir: Option<PathBuf>) -> Result<(), String> {
    let mut cfg = BuildPaths::load();
    cfg.components.remove(platform_id);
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
    if let Some(env_dir) = std::env::var_os("RTCODE_CODEBASE")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        && let Ok(valid) = normalize_codebase_dir(&env_dir)
    {
        return valid;
    }
    if let Some(configured) = BuildPaths::load().codebase
        && let Ok(valid) = normalize_codebase_dir(&configured)
    {
        return valid;
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
        && let Ok(valid) = normalize_codebase_dir(exe_dir)
    {
        return valid;
    }
    let app_data_cb = data_directory().join("slave");
    if app_data_cb.join("library.json").is_file() {
        return app_data_cb;
    }
    if let Ok(valid) = normalize_codebase_dir(workspace) {
        return valid;
    }
    workspace.join("slave")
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

fn has_catalog(dir: &Path) -> bool {
    dir.join("master/m2_rtcode/catalog/project_options.json")
        .is_file()
        || (dir.join("catalog/project_options.json").is_file() && !dir.join("Cargo.toml").is_file())
}

pub fn workspace_root() -> PathBuf {
    let root = std::env::var_os("RTCODE_ROOT")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| bundled_root(&std::env::current_exe().ok()?))
        .unwrap_or_else(|| {
            if let Ok(exe) = std::env::current_exe()
                && let Some(dir) = exe.parent()
            {
                if let Some(repo) = dir
                    .ancestors()
                    .take(7)
                    .find(|p| p.join("Cargo.lock").is_file() && has_catalog(p))
                {
                    return repo.to_owned();
                }
                #[cfg(debug_assertions)]
                {
                    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
                    if has_catalog(&repo) {
                        return repo;
                    }
                }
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
    if has_catalog(directory) {
        return Some(directory.to_path_buf());
    }
    let resources = directory.parent()?.join("Resources");
    has_catalog(&resources).then_some(resources)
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
        Some(parent) => parent.join("ABD-FOC"),
        None => workspace_root().join(".abd-foc"),
    }
}

pub fn resolve_project_file(dir_or_file: &Path) -> PathBuf {
    if dir_or_file.is_dir()
        && let Some(stem) = dir_or_file.file_name().and_then(|s| s.to_str())
    {
        return dir_or_file.join(format!("{stem}.rtcode.json"));
    }
    dir_or_file.to_path_buf()
}

pub fn projects_directory(root: &Path) -> PathBuf {
    let in_app_bundle = root
        .components()
        .any(|c| c.as_os_str().to_string_lossy().ends_with(".app"));
    if rt_shared::updates::installed_base().is_some() || in_app_bundle {
        data_directory().join("projects")
    } else {
        root.join("projects")
    }
}

pub fn seed_bundled_projects(root: &Path) {
    let bundled = root.join("catalog/projects");
    if !bundled.is_dir() {
        return;
    }
    let target_root = projects_directory(root);
    let Ok(entries) = std::fs::read_dir(&bundled) else {
        return;
    };
    for entry in entries.flatten() {
        let src_dir = entry.path();
        if !src_dir.is_dir() {
            continue;
        }
        let Some(name) = src_dir.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let src_file = src_dir.join(format!("{name}.rtcode.json"));
        if !src_file.is_file() {
            continue;
        }
        let dst_dir = target_root.join(name);
        let dst_file = dst_dir.join(format!("{name}.rtcode.json"));
        if dst_file.exists() {
            continue;
        }
        if std::fs::create_dir_all(&dst_dir).is_ok() {
            let _ = std::fs::copy(&src_file, &dst_file);
        }
    }
}

pub fn devices_directory(root: &Path) -> PathBuf {
    let projects = projects_directory(root);
    projects
        .parent()
        .map(|parent| parent.join("devices"))
        .unwrap_or_else(|| root.join("devices"))
}

pub fn storage_directory(root: &Path) -> PathBuf {
    let projects = projects_directory(root);
    projects
        .parent()
        .map(|parent| parent.join(rt_shared::device_sn::DATA_DIR))
        .unwrap_or_else(|| root.join(rt_shared::device_sn::DATA_DIR))
}

pub fn project_output(name: &str, file: Option<&Path>) -> PathBuf {
    match file {
        Some(file) => {
            let parent = file.parent().unwrap_or(Path::new("."));
            let stem = rt_shared::project::clean_base_stem(file)
                .or_else(|| file.file_stem()?.to_str())
                .unwrap_or(name);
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
