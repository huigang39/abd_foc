use std::path::PathBuf;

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

fn directories() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(path) = std::env::var_os("JLINK_PATH") {
        dirs.push(path.into());
    }
    if let Ok(executable) = std::env::current_exe()
        && let Some(directory) = executable.parent()
    {
        dirs.push(directory.join("runtime").join("jlink"));
    }
    dirs.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    dirs.extend(
        [
            "C:/Program Files/SEGGER/JLink",
            "C:/Program Files (x86)/SEGGER/JLink",
            "D:/Program Files/SEGGER/JLink",
            "/Applications/SEGGER/JLink",
            "/opt/SEGGER/JLink",
        ]
        .map(PathBuf::from),
    );
    for root in [
        "C:/Program Files/SEGGER",
        "C:/Program Files (x86)/SEGGER",
        "/Applications/SEGGER",
    ] {
        if let Ok(entries) = std::fs::read_dir(root) {
            let mut versions: Vec<_> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name()
                        .is_some_and(|name| name.to_string_lossy().starts_with("JLink"))
                })
                .collect();
            versions.sort();
            dirs.extend(versions.into_iter().rev());
        }
    }
    dirs
}

pub(crate) fn jlink_library() -> Option<PathBuf> {
    directories()
        .into_iter()
        .flat_map(|dir| library_names().iter().map(move |name| dir.join(name)))
        .find(|path| path.is_file())
}

pub fn jlink_executable() -> Option<PathBuf> {
    directories()
        .into_iter()
        .flat_map(|dir| [dir.join("JLink.exe"), dir.join("JLinkExe")])
        .find(|path| path.is_file())
}
