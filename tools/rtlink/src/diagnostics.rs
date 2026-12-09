use std::{io, path::Path};

pub const DETAIL_SEPARATOR: &str = "\n\n详情:\n";
const LEGACY_DETAIL_SEPARATORS: &[&str] = &[
    "\n\n详情：\n",
    "\n\n详情: \n",
    "\n\n技术详情：\n",
    "\n\n技术详情:\n",
    "\n\n技术详情: \n",
];

fn ascii_punctuation_line(line: &str) -> String {
    let trimmed = line.trim_end_matches([' ', '\t']);
    let mut chars = trimmed.chars().peekable();
    let mut out = String::with_capacity(trimmed.len() + 8);
    while let Some(ch) = chars.next() {
        match ch {
            '，' | '、' => {
                out.push(',');
                if chars.peek().is_some_and(|next| !next.is_whitespace()) {
                    out.push(' ');
                }
            }
            '：' => {
                out.push(':');
                if chars.peek().is_some_and(|next| !next.is_whitespace()) {
                    out.push(' ');
                }
            }
            '；' => {
                out.push(';');
                if chars.peek().is_some_and(|next| !next.is_whitespace()) {
                    out.push(' ');
                }
            }
            '。' => {
                while chars.peek() == Some(&'。') {
                    chars.next();
                }
                if chars.peek().is_some() {
                    out.push('.');
                    if chars.peek().is_some_and(|next| !next.is_whitespace()) {
                        out.push(' ');
                    }
                }
            }
            '！' => out.push('!'),
            '？' => out.push('?'),
            '（' => out.push('('),
            '）' => out.push(')'),
            '【' => out.push('['),
            '】' => out.push(']'),
            '“' | '”' | '「' | '」' => out.push('"'),
            '‘' | '’' => out.push('\''),
            '…' => {
                while chars.peek() == Some(&'…') {
                    chars.next();
                }
                out.push_str("...");
            }
            _ => out.push(ch),
        }
    }
    out
}

fn ascii_punctuation_block(block: &str) -> String {
    block
        .split('\n')
        .map(ascii_punctuation_line)
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn ascii_punctuation(text: &str) -> String {
    match split(text) {
        (summary, Some(detail)) => format!(
            "{}{DETAIL_SEPARATOR}{}",
            ascii_punctuation_block(summary),
            ascii_punctuation_block(detail)
        ),
        (summary, None) => ascii_punctuation_block(summary),
    }
}

pub fn split(text: &str) -> (&str, Option<&str>) {
    for separator in std::iter::once(DETAIL_SEPARATOR).chain(LEGACY_DETAIL_SEPARATORS.iter().copied()) {
        if let Some((summary, detail)) = text.split_once(separator) {
            return (summary.trim(), Some(detail.trim()));
        }
    }
    (text.trim(), None)
}

pub fn message(summary: impl AsRef<str>, action: impl AsRef<str>, detail: impl AsRef<str>) -> String {
    let summary = ascii_punctuation_block(summary.as_ref().trim());
    let action = ascii_punctuation_block(action.as_ref().trim());
    let detail = ascii_punctuation_block(detail.as_ref().trim());
    let mut text = if action.is_empty() {
        summary
    } else if summary.is_empty() {
        action
    } else {
        format!("{summary}\n{action}")
    };
    if !detail.is_empty() {
        text.push_str(DETAIL_SEPARATOR);
        text.push_str(&detail);
    }
    text
}

pub fn io_error(action: &str, path: &Path, error: &io::Error) -> String {
    let hint = match error.kind() {
        io::ErrorKind::NotFound => "请确认文件或目录仍然存在。",
        io::ErrorKind::PermissionDenied => "请检查读写权限，或关闭占用该文件的程序后重试。",
        _ => "请检查磁盘空间和路径权限后重试。",
    };
    message(
        format!("{action}失败。"),
        hint,
        format!("路径：{}\n系统错误：{error}", path.display()),
    )
}

pub fn drive_fault(bits: u32) -> String {
    if bits == 0 {
        return "无故障".into();
    }
    format!("设备故障 (0x{bits:08X})")
}
