pub const SDO_BUSY: &str = "设备参数正在读写, 请稍后重试";
pub const FRICTION_TEMP_REFUSAL: &str = "\"摩擦辨识\"未启动";
pub const DETAIL_SEPARATOR: &str = "\n\n详情:\n";

pub fn ascii_punctuation_block(block: &str) -> String {
    let mut out = String::with_capacity(block.len());
    for (index, line) in block.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        let mut chars = line.trim_end_matches([' ', '\t']).chars().peekable();
        while let Some(ch) = chars.next() {
            let converted = match ch {
                '，' | '、' => ',',
                '：' => ':',
                '；' => ';',
                '。' => {
                    while chars.next_if_eq(&'。').is_some() {}
                    '.'
                }
                '！' => '!',
                '？' => '?',
                '（' => '(',
                '）' => ')',
                '【' => '[',
                '】' => ']',
                '《' => '<',
                '》' => '>',
                '“' | '”' | '「' | '」' | '『' | '』' => '"',
                '‘' | '’' => '\'',
                '～' => '~',
                '／' => '/',
                '＋' => '+',
                '…' => {
                    while chars.next_if_eq(&'…').is_some() {}
                    out.push_str("...");
                    continue;
                }
                _ => ch,
            };
            out.push(converted);
            if matches!(ch, '，' | '、' | '：' | '；' | '。')
                && chars.peek().is_some_and(|next| !next.is_whitespace())
            {
                out.push(' ');
            }
        }
    }
    out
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

fn ensure_period(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.ends_with(['.', '!', '?']) {
        trimmed.to_owned()
    } else {
        format!("{trimmed}.")
    }
}

pub fn log_message(text: &str) -> String {
    let normalized = ascii_punctuation(text);
    match split(&normalized) {
        (summary, Some(detail)) => {
            format!("{}{DETAIL_SEPARATOR}{detail}", ensure_period(summary))
        }
        (summary, None) => ensure_period(summary),
    }
}

pub fn split(text: &str) -> (&str, Option<&str>) {
    match text.split_once(DETAIL_SEPARATOR) {
        Some((summary, detail)) => (summary.trim(), Some(detail.trim())),
        None => (text.trim(), None),
    }
}

pub fn message(
    summary: impl AsRef<str>,
    action: impl AsRef<str>,
    detail: impl AsRef<str>,
) -> String {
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

pub fn with_detail(summary: impl AsRef<str>, detail: impl std::fmt::Display) -> String {
    let detail_text = detail.to_string();
    let (head, existing_detail) = split(&detail_text);
    match existing_detail {
        Some(rest) if !head.is_empty() => message(summary, "", format!("{head}\n{rest}")),
        _ => message(summary, "", detail_text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_output_preserves_indentation_empty_lines_and_ascii_paths() {
        assert_eq!(
            ascii_punctuation_block("  项：值，数、 量；甲。。乙。\t\n\nD:/a.b……\n"),
            "  项: 值, 数, 量; 甲. 乙.\n\nD:/a.b...\n"
        );
    }

    #[test]
    fn canonical_details_split_and_normalize_punctuation() {
        let canonical = message("失败。", "请重试。", "错误：42");
        let raw = format!(" 失败。\n请重试。{DETAIL_SEPARATOR}错误：42 ");
        assert_eq!(ascii_punctuation(&raw), canonical);
        assert_eq!(split(&canonical), ("失败.\n请重试.", Some("错误: 42")));
    }

    #[test]
    fn log_message_normalizes_punctuation_and_appends_single_period() {
        assert_eq!(
            log_message("rtlink 通信服务已就绪"),
            "rtlink 通信服务已就绪."
        );
        assert_eq!(
            log_message("已连接 J-Link (S/N 175070328 · STM32H745II @ 36364 kHz)"),
            "已连接 J-Link (S/N 175070328 · STM32H745II @ 36364 kHz)."
        );
        assert_eq!(log_message("已完成."), "已完成.");
        assert_eq!(log_message("打开失败：权限不足。"), "打开失败: 权限不足.");
        assert_eq!(log_message("是否继续?"), "是否继续?");
        assert_eq!(log_message("   "), "");
        assert_eq!(
            log_message("未收到从站应答，请确认所选网卡和链路状态\n\n详情：\nDiscovery BRD WKC=-1"),
            "未收到从站应答, 请确认所选网卡和链路状态.\n\n详情:\nDiscovery BRD WKC=-1"
        );
    }
}
