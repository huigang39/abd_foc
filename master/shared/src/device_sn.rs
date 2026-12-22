pub const SCOPE_DIR: &str = "scope";
pub const UNASSIGNED: &str = "_unassigned";

pub fn normalize(input: &str) -> Result<Option<&str>, &'static str> {
    let sn = input.trim();
    if sn.is_empty() {
        return Ok(None);
    }
    if sn.chars().count() > 64 {
        return Err("设备 SN 最多 64 个字符");
    }
    if sn.ends_with('.')
        || sn
            .chars()
            .any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c))
    {
        return Err("设备 SN 不能含路径分隔符, 文件名特殊字符或以点结尾");
    }
    if sn.eq_ignore_ascii_case(UNASSIGNED) || crate::fs_util::is_windows_reserved_name(sn) {
        return Err("此名称为保留目录名, 请更换设备 SN");
    }
    Ok(Some(sn))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sn_is_an_optional_safe_directory_component() {
        assert_eq!(normalize(" \t"), Ok(None));
        assert_eq!(normalize(" 轴-001.2 "), Ok(Some("轴-001.2")));
        assert_eq!(normalize("000013"), Ok(Some("000013")));
        for value in [
            "..",
            "a.",
            "../a",
            r"a\b",
            "C:foo",
            "a*b",
            "a\nb",
            "COM1.txt",
            "con",
            "lpt²",
            UNASSIGNED,
            &"X".repeat(65),
        ] {
            assert!(normalize(value).is_err(), "{value}");
        }
    }
}
