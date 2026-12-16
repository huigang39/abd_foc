use std::path::Path;

pub fn clean_base_stem(path: &Path) -> Option<&str> {
    let fname = path.file_name()?.to_str()?;
    for suffix in [
        ".rtcode.json",
        ".rtstudio.json",
        ".rtlink.json",
        ".rtscope.json",
    ] {
        if let Some((stem, ext)) = fname.split_at_checked(fname.len().saturating_sub(suffix.len()))
            && !stem.is_empty()
            && ext.eq_ignore_ascii_case(suffix)
        {
            return Some(stem);
        }
    }
    None
}

#[test]
fn project_names_preserve_internal_dots_and_unicode() {
    assert_eq!(clean_base_stem(Path::new("轴.1.RTCode.json")), Some("轴.1"));
    assert_eq!(clean_base_stem(Path::new("轴.1.json")), None);
    assert_eq!(clean_base_stem(Path::new(".rtstudio.json")), None);
}
