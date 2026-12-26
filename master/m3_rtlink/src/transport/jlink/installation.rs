use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};

#[cfg(windows)]
mod windows;

type Version = [u16; 4];

pub(crate) fn library_names() -> &'static [&'static str] {
    if cfg!(windows) {
        if cfg!(target_pointer_width = "64") {
            &["JLink_x64.dll"]
        } else {
            &["JLinkARM.dll"]
        }
    } else if cfg!(target_os = "macos") {
        &["libjlinkarm.dylib"]
    } else {
        &["libjlinkarm.so"]
    }
}

#[derive(Default)]
struct Installation {
    library: Option<PathBuf>,
    executable: Option<PathBuf>,
    version: Option<Version>,
}

fn folder_version(dir: &Path) -> Option<Version> {
    let name = dir.file_name()?.to_str()?.to_ascii_lowercase();
    let version = name.strip_prefix("jlink_v")?;
    let digits = version.trim_end_matches(|c: char| c.is_ascii_lowercase());
    let suffix = match &version.as_bytes()[digits.len()..] {
        [] => 0,
        [letter] => u16::from(letter - b'a' + 1),
        _ => return None,
    };
    let (major, minor) = if let Some(pair) = digits.split_once('.') {
        pair
    } else {
        digits.split_at_checked(digits.len().checked_sub(2)?)?
    };
    Some([major.parse().ok()?, minor.parse().ok()?, suffix, 0])
}

fn version_label([major, minor, patch, revision]: Version) -> String {
    match (patch, revision) {
        (0, 0) => format!("{major}.{minor:02}"),
        (1..=26, 0) => format!("{major}.{minor:02}{}", char::from(b'a' + patch as u8 - 1)),
        _ => format!("{major}.{minor:02}.{patch}.{revision}"),
    }
}

fn find(dir: &Path, names: &[&str]) -> Option<PathBuf> {
    names.iter().map(|name| dir.join(name)).find(|p| {
        #[cfg(windows)]
        {
            p.is_file() && windows::compatible(p)
        }
        #[cfg(not(windows))]
        {
            p.is_file()
        }
    })
}

fn inspect(dir: &Path) -> Option<Installation> {
    let library = find(dir, library_names());
    let executable = find(
        dir,
        if cfg!(windows) {
            &["JLink.exe"]
        } else {
            &["JLinkExe"]
        },
    );
    if library.is_none() && executable.is_none() {
        return None;
    }
    #[cfg(windows)]
    let resource = library
        .as_deref()
        .and_then(windows::version)
        .or_else(|| executable.as_deref().and_then(windows::version));
    #[cfg(not(windows))]
    let resource = None;
    let version = resource.or_else(|| folder_version(dir));
    Some(Installation {
        library,
        executable,
        version,
    })
}

fn directories() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        dirs.push(dir.join("runtime/jlink"));
    }
    let mut roots = Vec::new();
    if cfg!(windows) {
        for key in ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(base) = std::env::var_os(key) {
                roots.push(PathBuf::from(base).join("SEGGER"));
            }
        }
        roots.extend(
            [
                "C:/Program Files/SEGGER",
                "C:/Program Files (x86)/SEGGER",
                "D:/Program Files/SEGGER",
            ]
            .map(PathBuf::from),
        );
    } else {
        roots.extend(["/Applications/SEGGER", "/opt/SEGGER"].map(PathBuf::from));
    }
    roots.sort();
    roots.dedup();
    for root in roots {
        if let Ok(entries) = std::fs::read_dir(root) {
            dirs.extend(
                entries
                    .flatten()
                    .filter(|e| {
                        e.file_name()
                            .to_string_lossy()
                            .to_ascii_lowercase()
                            .starts_with("jlink")
                    })
                    .map(|e| e.path()),
            );
        }
    }
    dirs.extend(
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .filter(|p| p.is_absolute()),
    );
    dirs
}

fn select(explicit: Option<&Path>, candidates: impl IntoIterator<Item = PathBuf>) -> Installation {
    if let Some(path) = explicit.filter(|p| !p.as_os_str().is_empty()) {
        let dir = if path.is_file() {
            path.parent().unwrap_or(path)
        } else {
            path
        };
        return dir
            .canonicalize()
            .ok()
            .and_then(|dir| inspect(&dir))
            .unwrap_or_default();
    }
    let mut seen = std::collections::HashSet::new();
    candidates
        .into_iter()
        .enumerate()
        .filter(|(_, dir)| seen.insert(dir.clone()))
        .filter_map(|(i, dir)| inspect(&dir).map(|candidate| (i, candidate)))
        .max_by_key(|(i, item)| {
            (
                item.library.is_some(),
                item.executable.is_some(),
                item.version,
                std::cmp::Reverse(*i),
            )
        })
        .map(|(_, item)| item)
        .unwrap_or_default()
}

fn selected() -> &'static Installation {
    static SELECTED: OnceLock<Installation> = OnceLock::new();
    SELECTED.get_or_init(|| {
        let explicit = std::env::var_os("JLINK_PATH").map(PathBuf::from);
        select(explicit.as_deref(), directories())
    })
}

pub fn jlink_library() -> Option<PathBuf> {
    selected().library.clone()
}

pub fn jlink_executable() -> Option<PathBuf> {
    selected().executable.clone()
}

pub fn jlink_version() -> Option<String> {
    selected().version.map(version_label)
}

#[cfg(test)]
mod tests;
