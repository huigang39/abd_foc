use std::path::{Path, PathBuf};

pub fn workspace_root() -> PathBuf {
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
            manifest.join("../..")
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

pub fn project_output(name: &str, file: Option<&Path>) -> PathBuf {
    match file {
        Some(file) => {
            let parent = file.parent().unwrap_or(Path::new("."));
            let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or(name);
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
