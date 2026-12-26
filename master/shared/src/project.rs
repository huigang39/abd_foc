use std::path::{Path, PathBuf};

pub const RTCODE_EXT: &str = ".rtcode.json";
pub const RTLINK_EXT: &str = ".rtlink.json";
pub const RTSCOPE_EXT: &str = ".rtscope.json";
pub const RTSTUDIO_EXT: &str = ".rtstudio.json";
pub const SLAVE_HEX_FILE: &str = "slave.hex";
pub const SLAVE_BIN_FILE: &str = "slave.bin";

pub fn has_suffix(path: &Path, suffix: &str) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
        n.len() > suffix.len()
            && n.split_at_checked(n.len() - suffix.len())
                .is_some_and(|(stem, ext)| !stem.is_empty() && ext.eq_ignore_ascii_case(suffix))
    })
}

pub fn is_project_file(path: &Path) -> bool {
    has_suffix(path, RTCODE_EXT)
}

pub fn is_workbench_file(path: &Path) -> bool {
    has_suffix(path, RTSTUDIO_EXT)
}

pub fn is_device_file(path: &Path) -> bool {
    has_suffix(path, RTLINK_EXT)
}

pub fn is_scope_file(path: &Path) -> bool {
    has_suffix(path, RTSCOPE_EXT)
}

pub fn clean_base_stem(path: &Path) -> Option<&str> {
    let fname = path.file_name()?.to_str()?;
    for suffix in [RTCODE_EXT, RTSTUDIO_EXT, RTLINK_EXT, RTSCOPE_EXT] {
        if let Some((stem, ext)) = fname.split_at_checked(fname.len().saturating_sub(suffix.len()))
            && !stem.is_empty()
            && ext.eq_ignore_ascii_case(suffix)
        {
            return Some(stem);
        }
    }
    None
}

pub fn sibling_tool_file(path: &Path, tool: &str) -> Option<PathBuf> {
    let stem = clean_base_stem(path)?;
    let candidate = path.with_file_name(format!("{stem}.{tool}.json"));
    candidate.is_file().then_some(candidate)
}

#[test]
fn project_names_preserve_internal_dots_and_unicode() {
    assert_eq!(clean_base_stem(Path::new("轴.1.RTCode.json")), Some("轴.1"));
    assert_eq!(clean_base_stem(Path::new("轴.1.json")), None);
    assert_eq!(clean_base_stem(Path::new(".rtstudio.json")), None);
}
