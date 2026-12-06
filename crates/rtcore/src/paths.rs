use std::path::{Path, PathBuf};

pub fn workspace_root() -> PathBuf {
    let root = std::env::var_os("ABD_FOC_ROOT")
        .filter(|value| !value.is_empty())
        .or_else(|| std::env::var_os("ADB_FOC_ROOT").filter(|value| !value.is_empty()))
        .map(PathBuf::from)
        .or_else(|| bundled_root(&std::env::current_exe().ok()?))
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."));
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

pub fn data_directory() -> PathBuf {
    let parent = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(workspace_root);
    renamed_directory(&parent, "ABD-FOC", "ADB-FOC")
}

pub fn project_output(name: &str, file: Option<&Path>) -> PathBuf {
    match file {
        Some(file) => file
            .parent()
            .unwrap_or(Path::new("."))
            .join(".foc-build")
            .join(project_slug(
                file.file_stem().and_then(|s| s.to_str()).unwrap_or(name),
            )),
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


