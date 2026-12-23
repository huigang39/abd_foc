use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const MAX_RPC_LINE_BYTES: usize = 32 * 1024 * 1024;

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

pub fn read_bounded_line<R: BufRead>(
    reader: &mut R,
    out: &mut String,
    max_bytes: usize,
) -> io::Result<usize> {
    out.clear();
    let mut raw = Vec::new();
    loop {
        let buf = reader.fill_buf()?;
        if buf.is_empty() {
            break;
        }
        if let Some(pos) = buf.iter().position(|&b| b == b'\n') {
            let take = pos + 1;
            if raw.len().saturating_add(take) > max_bytes {
                reader.consume(take);
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "RPC 请求行超过大小上限",
                ));
            }
            raw.extend_from_slice(&buf[..take]);
            reader.consume(take);
            break;
        }
        let len = buf.len();
        if raw.len().saturating_add(len) > max_bytes {
            reader.consume(len);
            let mut drained = len;
            let drain_limit = max_bytes.saturating_mul(2).max(64 * 1024);
            while drained < drain_limit {
                let tail = reader.fill_buf()?;
                if tail.is_empty() {
                    break;
                }
                if let Some(pos) = tail.iter().position(|&b| b == b'\n') {
                    reader.consume(pos + 1);
                    break;
                }
                let n = tail.len();
                reader.consume(n);
                drained = drained.saturating_add(n);
            }
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "RPC 请求行超过大小上限",
            ));
        }
        raw.extend_from_slice(buf);
        reader.consume(len);
    }
    let count = raw.len();
    if count == 0 {
        return Ok(0);
    }
    let text = String::from_utf8(raw)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
    *out = text;
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn reserved_names_and_bounded_lines() {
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
        let mut cursor = Cursor::new(b"hello\nworld\n".as_slice());
        let mut line = String::new();
        assert_eq!(read_bounded_line(&mut cursor, &mut line, 16).unwrap(), 6);
        assert_eq!(line, "hello\n");
        let mut big = Cursor::new(b"0123456789abcdef\n".as_slice());
        assert!(read_bounded_line(&mut big, &mut line, 8).is_err());
    }
}
