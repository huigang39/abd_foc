/// This refusal happens before a parameter command is sent to the device.
pub const SDO_BUSY: &str = "设备参数正在读写，请稍后重试";
pub const FRICTION_TEMP_REFUSAL: &str = "摩擦辨识未启动";
pub const DETAIL_SEPARATOR: &str = "\n\n详情:\n";
const LEGACY_DETAIL_SEPARATORS: &[&str] = &[
    "\n\n详情：\n",
    "\n\n详情: \n",
    "\n\n技术详情：\n",
    "\n\n技术详情:\n",
    "\n\n技术详情: \n",
];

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
                    if chars.peek().is_none() {
                        break;
                    }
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

pub fn split(text: &str) -> (&str, Option<&str>) {
    for separator in
        std::iter::once(DETAIL_SEPARATOR).chain(LEGACY_DETAIL_SEPARATORS.iter().copied())
    {
        if let Some((summary, detail)) = text.split_once(separator) {
            return (summary.trim(), Some(detail.trim()));
        }
    }
    (text.trim(), None)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_output_preserves_indentation_empty_lines_and_ascii_paths() {
        assert_eq!(
            ascii_punctuation_block("  项：值，数、 量；甲。。乙。\t\n\nD:/a.b……\n"),
            "  项: 值, 数, 量; 甲. 乙\n\nD:/a.b...\n"
        );
    }

    #[test]
    fn old_details_and_new_diagnostics_share_one_separator() {
        let canonical = message("失败。", "请重试。", "错误：42");
        for separator in LEGACY_DETAIL_SEPARATORS {
            let legacy = format!(" 失败。\n请重试。{separator}错误：42。 ");
            assert_eq!(ascii_punctuation(&legacy), canonical);
        }
        assert_eq!(split(&canonical), ("失败\n请重试", Some("错误: 42")));
    }
}
