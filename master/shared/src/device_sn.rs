pub const DATA_DIR: &str = "data";
pub const DB_FILE: &str = "abd_foc.sqlite3";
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
            .any(|c| c == '\u{FFFD}' || c.is_control() || r#"\/:*?"<>|"#.contains(c))
    {
        return Err("设备 SN 不能含路径分隔符, 文件名特殊字符或以点结尾");
    }
    if sn.eq_ignore_ascii_case(UNASSIGNED) || crate::fs_util::is_windows_reserved_name(sn) {
        return Err("此名称为保留目录名, 请更换设备 SN");
    }
    Ok(Some(sn))
}

pub fn is_uid_key(sn: &str) -> bool {
    let trimmed = sn.trim();
    if (trimmed.starts_with("TCHL-") && trimmed.len() > 5)
        || (trimmed.starts_with("HUAYAN-") && trimmed.len() > 7)
        || (trimmed.starts_with("YITA-") && trimmed.len() > 5)
        || (trimmed.starts_with("YT-") && trimmed.len() > 3)
    {
        return true;
    }
    (16..=64).contains(&trimmed.len())
        && trimmed.len().is_multiple_of(2)
        && trimmed.bytes().all(|b| b.is_ascii_hexdigit())
}

fn clean_uid_display(uid: &str) -> String {
    let mut text: String = uid
        .chars()
        .filter(|&c| c != '\u{FFFD}' && !c.is_control())
        .collect();
    let trimmed = text.trim();
    if trimmed.len() != text.len() {
        text = trimmed.to_owned();
    }
    while let Some(rest) = text
        .strip_prefix("TCHL-TCHL-")
        .or_else(|| text.strip_prefix("TCHL-TCHL_"))
        .or_else(|| text.strip_prefix("TCHL-TCHL"))
    {
        let rest = rest.trim_start_matches(['-', '_']);
        if rest.is_empty() {
            break;
        }
        text = format!("TCHL-{rest}");
    }
    text
}

pub fn format_uid_short(uid: &str, max_len: usize) -> String {
    let cleaned = clean_uid_display(uid);
    if cleaned.chars().count() <= max_len {
        return cleaned;
    }
    let chars: Vec<char> = cleaned.chars().collect();
    let head: String = chars.iter().take(8).collect();
    let tail: String = chars[chars.len().saturating_sub(8)..].iter().collect();
    format!("{head}..{tail}")
}

pub fn format_uid_badge(uid: &str, max_len: usize) -> String {
    let cleaned = clean_uid_display(uid);
    let short = format_uid_short(&cleaned, max_len);
    if cleaned.starts_with("TCHL-")
        || cleaned.starts_with("HUAYAN-")
        || cleaned.starts_with("YITA-")
        || cleaned.starts_with("YT-")
        || cleaned.contains(':')
    {
        short
    } else {
        format!("UID {short}")
    }
}

pub fn distinct_label<'a>(label: Option<&'a str>, mcu_uid: Option<&str>) -> Option<&'a str> {
    let lbl = label.map(str::trim).filter(|s| !s.is_empty())?;
    if let Some(uid) = mcu_uid.map(str::trim).filter(|s| !s.is_empty())
        && (lbl.eq_ignore_ascii_case(uid)
            || clean_uid_display(lbl).eq_ignore_ascii_case(&clean_uid_display(uid)))
    {
        return None;
    }
    Some(lbl)
}

pub fn format_sample_title(unit_sn: &str, label: Option<&str>, mcu_uid: Option<&str>) -> String {
    if unit_sn == UNASSIGNED {
        return "未知 SN (_unassigned)".to_owned();
    }
    let eff_uid = mcu_uid
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| is_uid_key(unit_sn).then_some(unit_sn.trim()));
    if let Some(lbl) = distinct_label(label, eff_uid) {
        return format!("编号 {lbl}");
    }
    if let Some(uid) = eff_uid {
        return format_uid_badge(uid, 18);
    }
    format!("编号 {unit_sn}")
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
            "TCHL26F02277\u{FFFD}",
            UNASSIGNED,
            &"X".repeat(65),
        ] {
            assert!(normalize(value).is_err(), "{value}");
        }
    }

    #[test]
    fn uid_formatting_distinguishes_uid_samples_and_optional_labels() {
        assert!(is_uid_key("0102030405060708090A0B0C"));
        assert!(is_uid_key("TCHL-SN42"));
        assert!(!is_uid_key("001"));
        assert!(!is_uid_key("NEO-04"));
        assert_eq!(
            format_sample_title("0102030405060708090A0B0C", None, None),
            "UID 01020304..090A0B0C"
        );
        assert_eq!(
            format_sample_title(
                "0102030405060708090A0B0C",
                Some("4"),
                Some("0102030405060708090A0B0C")
            ),
            "编号 4"
        );
        assert_eq!(format_sample_title("4", None, None), "编号 4");
        assert_eq!(
            format_sample_title(UNASSIGNED, None, None),
            "未知 SN (_unassigned)"
        );
        assert_eq!(
            format_uid_badge("TCHL-TCHL26F02277\u{FFFD}", 18),
            "TCHL-26F02277"
        );
        assert_eq!(
            format_sample_title("TCHL-TCHL26F02277\u{FFFD}", None, None),
            "TCHL-26F02277"
        );
        assert_eq!(
            distinct_label(
                Some("200037001651333532333638"),
                Some("200037001651333532333638")
            ),
            None
        );
        assert_eq!(
            format_sample_title(
                "200037001651333532333638",
                Some("200037001651333532333638"),
                Some("200037001651333532333638")
            ),
            "UID 20003700..32333638"
        );
    }
}
