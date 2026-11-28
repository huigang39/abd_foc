use std::path::{Path, PathBuf};

pub fn workspace_root() -> PathBuf {
    let root = std::env::var_os("ABD_FOC_ROOT")
        .filter(|value| !value.is_empty())
        .or_else(|| std::env::var_os("ADB_FOC_ROOT").filter(|value| !value.is_empty()))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."));
    root.canonicalize().unwrap_or(root)
}

/// Move the old spelling without replacing existing data. If migration is not
/// possible, keep using the original directory so saved data remains available.
pub fn renamed_directory(parent: &Path, name: &str, legacy: &str) -> PathBuf {
    let directory = parent.join(name);
    let previous = parent.join(legacy);
    if directory.exists() || !previous.is_dir() {
        return directory;
    }
    if std::fs::rename(&previous, &directory).is_err() {
        return previous;
    }
    // A previous app instance may still be open. Its paths must remain usable.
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
        None => workspace_root()
            .join("target/firmware")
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rename_preserves_data_and_never_replaces_a_new_directory() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("abd-rename-{}-{stamp}", std::process::id()));
        let previous = root.join("old");
        std::fs::create_dir_all(&previous).unwrap();
        std::fs::write(previous.join("saved.json"), b"saved settings").unwrap();
        let current = renamed_directory(&root, "new", "old");
        assert_eq!(current, root.join("new"));
        assert_eq!(
            std::fs::read(current.join("saved.json")).unwrap(),
            b"saved settings"
        );
        #[cfg(unix)]
        assert_eq!(
            previous.canonicalize().unwrap(),
            current.canonicalize().unwrap()
        );
        let other = root.join("other-old");
        std::fs::create_dir(&other).unwrap();
        std::fs::write(other.join("saved.json"), b"different settings").unwrap();
        assert_eq!(renamed_directory(&root, "new", "other-old"), current);
        assert_eq!(
            std::fs::read(current.join("saved.json")).unwrap(),
            b"saved settings"
        );
        assert_eq!(
            std::fs::read(other.join("saved.json")).unwrap(),
            b"different settings"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn output_cannot_escape_or_replace_the_project_directory() {
        let file = Path::new("projects/demo.foc.json");
        let output = project_output("../../CON", Some(file));
        assert_eq!(output, Path::new("projects/.foc-build/project-demo-foc"));
        for name in ["../../CON", "", "NUL", "电机 A / B"] {
            let slug = project_slug(name);
            assert_eq!(Path::new(&slug).components().count(), 1);
            assert!(slug.starts_with("project-"));
        }
    }
}
