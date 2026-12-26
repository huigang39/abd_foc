use std::path::PathBuf;

pub fn find_rtstudio_executable() -> Option<PathBuf> {
    let bin_name = if cfg!(windows) {
        "rtstudio.exe"
    } else {
        "rtstudio"
    };
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join(bin_name);
        if sibling.is_file() {
            return Some(sibling);
        }
        for anc in dir.ancestors().take(4) {
            let rel = anc.join("target").join("release").join(bin_name);
            if rel.is_file() {
                return Some(rel);
            }
            let dbg = anc.join("target").join("debug").join(bin_name);
            if dbg.is_file() {
                return Some(dbg);
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        for anc in cwd.ancestors().take(3) {
            let rel = anc.join("target").join("release").join(bin_name);
            if rel.is_file() {
                return Some(rel);
            }
            let dbg = anc.join("target").join("debug").join(bin_name);
            if dbg.is_file() {
                return Some(dbg);
            }
        }
    }
    Some(PathBuf::from(bin_name))
}
