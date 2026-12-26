use std::path::{Path, PathBuf};
use std::process::Command;

pub fn is_windows_reserved_name(name: &str) -> bool {
    let stem = name
        .trim_start_matches('.')
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    if stem.is_empty() {
        return true;
    }
    if matches!(
        stem.as_str(),
        "CON" | "AUX" | "PRN" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return true;
    }
    stem.strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n))
}

pub fn validate_safe_component(name: &str, label: &str) -> Result<(), String> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.ends_with('.')
        || trimmed
            .chars()
            .any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c))
    {
        return Err(format!("{label}包含非法路径字符或为空"));
    }
    if is_windows_reserved_name(trimmed) {
        return Err(format!("{label}为系统保留名称, 请更换"));
    }
    Ok(())
}

pub fn strip_unc_prefix(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let raw = path.to_string_lossy();
        if let Some(stripped) = raw.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{stripped}"));
        }
        if let Some(stripped) = raw.strip_prefix(r"\\?\") {
            return PathBuf::from(stripped);
        }
    }
    path.to_path_buf()
}

pub fn hide_console_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserved_names_validation() {
        for bad in [
            "CON", "con .txt", "NUL", "COM1", "LPT²", "CONIN$", "", ".", "..", "...",
        ] {
            assert!(is_windows_reserved_name(bad), "{bad}");
        }
        for good in [
            "COM10",
            "motor",
            "NEO_75H_LD",
            "config.json",
            ".clang-format",
            ".gitignore",
        ] {
            assert!(!is_windows_reserved_name(good), "{good}");
        }
    }
}
