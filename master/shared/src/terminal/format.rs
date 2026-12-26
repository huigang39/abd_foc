use serde_json::Value;
use std::io::IsTerminal;

#[derive(Clone, Copy)]
pub struct Palette {
    pub color: bool,
}

impl Palette {
    pub fn auto(no_color_flag: bool) -> Self {
        let color = !no_color_flag
            && std::env::var_os("NO_COLOR").is_none()
            && std::io::stdout().is_terminal();
        Self { color }
    }

    fn paint(self, code: &str, text: &str) -> String {
        if self.color {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_owned()
        }
    }

    pub fn bold(self, text: &str) -> String {
        self.paint("1", text)
    }
    pub fn dim(self, text: &str) -> String {
        self.paint("2", text)
    }
    pub fn cyan(self, text: &str) -> String {
        self.paint("1;36", text)
    }
    pub fn green(self, text: &str) -> String {
        self.paint("1;32", text)
    }
    pub fn yellow(self, text: &str) -> String {
        self.paint("1;33", text)
    }
    pub fn red(self, text: &str) -> String {
        self.paint("1;31", text)
    }
    pub fn blue(self, text: &str) -> String {
        self.paint("36", text)
    }
}

fn char_width(ch: char) -> usize {
    let u = ch as u32;
    if u < 0x20 || (0x7F..0xA0).contains(&u) {
        return 0;
    }
    if (0x1100..=0x115F).contains(&u)
        || (0x2E80..=0x303E).contains(&u)
        || (0x3040..=0x33BF).contains(&u)
        || (0x3400..=0x4DBF).contains(&u)
        || (0x4E00..=0xA4CF).contains(&u)
        || (0xAC00..=0xD7A3).contains(&u)
        || (0xF900..=0xFAFF).contains(&u)
        || (0xFE10..=0xFE6F).contains(&u)
        || (0xFF01..=0xFF60).contains(&u)
        || (0xFFE0..=0xFFE6).contains(&u)
        || (0x1F300..=0x1FAFF).contains(&u)
        || (0x20000..=0x3FFFD).contains(&u)
    {
        2
    } else {
        1
    }
}

pub fn display_width(text: &str) -> usize {
    let mut width = 0;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for next in chars.by_ref() {
                if next.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            width += char_width(ch);
        }
    }
    width
}

fn pad_right(text: &str, width: usize) -> String {
    let w = display_width(text);
    if w >= width {
        text.to_owned()
    } else {
        format!("{text}{}", " ".repeat(width - w))
    }
}

fn pad_left(text: &str, width: usize) -> String {
    let w = display_width(text);
    if w >= width {
        text.to_owned()
    } else {
        format!("{}{text}", " ".repeat(width - w))
    }
}

pub fn truncate_cell(text: &str, max_width: usize) -> String {
    if display_width(text) <= max_width {
        return text.to_owned();
    }
    let mut out = String::new();
    let mut used = 0usize;
    for ch in text.chars() {
        let cw = char_width(ch);
        if used + cw + 3 > max_width {
            break;
        }
        out.push(ch);
        used += cw;
    }
    out.push_str("...");
    out
}

pub fn render_table(
    p: Palette,
    headers: &[&str],
    rows: &[Vec<String>],
    right_align: &[bool],
) -> String {
    render_table_with_empty(
        p,
        headers,
        rows,
        right_align,
        super::tr("(none)", "(无记录)"),
    )
}

pub fn render_table_with_empty(
    p: Palette,
    headers: &[&str],
    rows: &[Vec<String>],
    right_align: &[bool],
    empty: &str,
) -> String {
    let cols = headers.len();
    if cols == 0 {
        return String::new();
    }
    let mut widths: Vec<usize> = headers.iter().map(|h| display_width(h)).collect();
    for row in rows {
        for (idx, cell) in row.iter().take(cols).enumerate() {
            widths[idx] = widths[idx].max(display_width(cell));
        }
    }
    let mut out = String::new();
    out.push_str("  ");
    for (idx, header) in headers.iter().enumerate() {
        let aligned = if right_align.get(idx).copied().unwrap_or(false) {
            pad_left(header, widths[idx])
        } else if idx + 1 == cols {
            (*header).to_owned()
        } else {
            pad_right(header, widths[idx])
        };
        if idx > 0 {
            out.push_str("   ");
        }
        out.push_str(&p.dim(&aligned));
    }
    if rows.is_empty() {
        out.push_str("\n  ");
        out.push_str(&p.dim(empty));
        return out;
    }
    for row in rows {
        out.push_str("\n  ");
        for (idx, width) in widths.iter().copied().enumerate() {
            let raw = row.get(idx).map(String::as_str).unwrap_or("");
            let aligned = if right_align.get(idx).copied().unwrap_or(false) {
                pad_left(raw, width)
            } else if idx + 1 == cols {
                raw.to_owned()
            } else {
                pad_right(raw, width)
            };
            if idx > 0 {
                out.push_str("   ");
            }
            out.push_str(&aligned);
        }
    }
    out
}

pub fn render_kv(p: Palette, pairs: &[(&str, String)]) -> String {
    let label_w = pairs
        .iter()
        .map(|(k, _)| display_width(k))
        .max()
        .unwrap_or(8);
    let mut lines = Vec::with_capacity(pairs.len());
    for (key, val) in pairs {
        lines.push(format!("  {}   {}", p.dim(&pad_right(key, label_w)), val));
    }
    lines.join("\n")
}

pub fn section_title(p: Palette, title: &str) -> String {
    format!("{} {}", p.cyan(">"), p.bold(title))
}

pub fn fmt_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.2} MB ({bytes} B)", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB ({bytes} B)", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

pub fn fmt_num(v: &Value, decimals: usize) -> String {
    match v {
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else if let Some(u) = n.as_u64() {
                u.to_string()
            } else if let Some(f) = n.as_f64() {
                if !f.is_finite() {
                    "-".into()
                } else if decimals == 0 {
                    format!("{f:.0}")
                } else {
                    let s = format!("{f:.decimals$}");
                    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
                    if trimmed == "-0" {
                        "0".into()
                    } else {
                        trimmed.to_owned()
                    }
                }
            } else {
                n.to_string()
            }
        }
        Value::Bool(b) => {
            if *b {
                "true".into()
            } else {
                "false".into()
            }
        }
        Value::String(s) => s.clone(),
        Value::Null => "-".into(),
        other => other.to_string(),
    }
}

fn render_array_of_objects(
    p: Palette,
    arr: &[Value],
    key_priority: fn(&str) -> usize,
) -> Option<String> {
    if arr.is_empty() {
        return Some(p.dim(super::tr("  (empty)", "  (空)")));
    }
    if !arr.iter().all(Value::is_object) {
        return None;
    }
    let mut keys: Vec<String> = Vec::new();
    for item in arr.iter().take(20) {
        if let Some(obj) = item.as_object() {
            for (k, v) in obj {
                if !matches!(v, Value::Object(_) | Value::Array(_)) && !keys.contains(k) {
                    keys.push(k.clone());
                }
            }
        }
    }
    keys.sort_by(|a, b| key_priority(a).cmp(&key_priority(b)).then_with(|| a.cmp(b)));
    keys.truncate(8);
    if keys.is_empty() {
        return None;
    }
    let header_refs: Vec<&str> = keys.iter().map(String::as_str).collect();
    let right_align: Vec<bool> = keys
        .iter()
        .map(|k| arr.iter().any(|item| item[k].is_number()))
        .collect();
    let rows: Vec<Vec<String>> = arr
        .iter()
        .map(|item| {
            keys.iter()
                .map(|k| truncate_cell(&fmt_num(&item[k], 4), 56))
                .collect()
        })
        .collect();
    Some(render_table(p, &header_refs, &rows, &right_align))
}

pub fn render_generic(p: Palette, value: &Value, key_priority: fn(&str) -> usize) -> String {
    match value {
        Value::Array(arr) => {
            if let Some(table) = render_array_of_objects(p, arr, key_priority) {
                return table;
            }
            arr.iter()
                .map(|v| format!("  - {}", fmt_num(v, 4)))
                .collect::<Vec<_>>()
                .join("\n")
        }
        Value::Object(map) => {
            let mut scalars: Vec<(&str, String)> = Vec::new();
            let mut nested: Vec<(&str, &Value)> = Vec::new();
            for (k, v) in map {
                match v {
                    Value::Null => {}
                    Value::Array(arr) if arr.is_empty() => {
                        scalars.push((k.as_str(), "[]".into()));
                    }
                    Value::Array(arr)
                        if arr.iter().all(|x| !x.is_object() && !x.is_array())
                            && arr.len() <= 12 =>
                    {
                        let joined = arr
                            .iter()
                            .map(|x| fmt_num(x, 4))
                            .collect::<Vec<_>>()
                            .join(", ");
                        scalars.push((k.as_str(), joined));
                    }
                    Value::Object(_) | Value::Array(_) => nested.push((k.as_str(), v)),
                    _ => scalars.push((k.as_str(), fmt_num(v, 4))),
                }
            }
            let mut sections = Vec::new();
            if !scalars.is_empty() {
                sections.push(render_kv(p, &scalars));
            }
            for (k, v) in nested {
                let mut block = format!("{}\n", section_title(p, k));
                block.push_str(&render_generic(p, v, key_priority));
                sections.push(block);
            }
            sections.join("\n\n")
        }
        other => fmt_num(other, 4),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colored_cjk_cells_align_with_plain_headers() {
        let p = Palette { color: true };
        assert_eq!(display_width(&p.red("A波B")), 4);
        let rows = vec![
            vec![p.cyan("压力"), "5".into()],
            vec!["b".into(), "13".into()],
        ];
        let table = render_table(p, &["Name", "No"], &rows, &[false, true]);
        assert!(table.lines().all(|line| display_width(line) == 11));
        assert_eq!(truncate_cell("压力指标", 7), "压力...");
        assert!(render_table_with_empty(p, &["A"], &[], &[], "empty").contains("empty"));
    }
}
