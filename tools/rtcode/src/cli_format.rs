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
    pub fn bold(self, text: &str) -> String { self.paint("1", text) }
    pub fn dim(self, text: &str) -> String { self.paint("2", text) }
    pub fn cyan(self, text: &str) -> String { self.paint("1;36", text) }
    pub fn green(self, text: &str) -> String { self.paint("1;32", text) }
    pub fn yellow(self, text: &str) -> String { self.paint("1;33", text) }
    pub fn red(self, text: &str) -> String { self.paint("1;31", text) }
    pub fn blue(self, text: &str) -> String { self.paint("36", text) }
}

fn char_width(ch: char) -> usize {
    let u = ch as u32;
    if u < 0x20 || (0x7F..0xA0).contains(&u) { return 0; }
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
    { 2 } else { 1 }
}

fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' && chars.peek() == Some(&'[') {
            let _ = chars.next();
            for next in chars.by_ref() {
                if next.is_ascii_alphabetic() { break; }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

pub fn display_width(text: &str) -> usize {
    strip_ansi(text).chars().map(char_width).sum()
}

fn pad_right(text: &str, width: usize) -> String {
    let w = display_width(text);
    if w >= width { text.to_owned() } else { format!("{text}{}", " ".repeat(width - w)) }
}

fn pad_left(text: &str, width: usize) -> String {
    let w = display_width(text);
    if w >= width { text.to_owned() } else { format!("{}{text}", " ".repeat(width - w)) }
}

pub fn render_table(
    p: Palette,
    headers: &[&str],
    rows: &[Vec<String>],
    right_align: &[bool],
) -> String {
    let cols = headers.len();
    if cols == 0 { return String::new(); }
    let mut widths: Vec<usize> = headers.iter().map(|h| display_width(h)).collect();
    for row in rows {
        for (idx, cell) in row.iter().take(cols).enumerate() {
            widths[idx] = widths[idx].max(display_width(cell));
        }
    }
    let mut out = String::from("  ");
    for (idx, header) in headers.iter().enumerate() {
        let aligned = if right_align.get(idx).copied().unwrap_or(false) {
            pad_left(header, widths[idx])
        } else if idx + 1 == cols {
            (*header).to_owned()
        } else {
            pad_right(header, widths[idx])
        };
        if idx > 0 { out.push_str("   "); }
        out.push_str(&p.dim(&aligned));
    }
    if rows.is_empty() {
        out.push_str("\n  ");
        out.push_str(&p.dim("(无记录)"));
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
            if idx > 0 { out.push_str("   "); }
            out.push_str(&aligned);
        }
    }
    out
}
use serde_json::Value;

fn render_kv(p: Palette, pairs: &[(&str, String)]) -> String {
    let label_w = pairs
        .iter()
        .map(|(k, _)| display_width(k))
        .max()
        .unwrap_or(8);
    let mut lines = Vec::with_capacity(pairs.len());
    for (key, val) in pairs {
        let w = display_width(key);
        let padded = if w >= label_w {
            (*key).to_owned()
        } else {
            format!("{key}{}", " ".repeat(label_w - w))
        };
        lines.push(format!("  {}   {}", p.dim(&padded), val));
    }
    lines.join("\n")
}

fn section_title(p: Palette, title: &str) -> String {
    format!("{} {}", p.cyan(">"), p.bold(title))
}

fn truncate_cell(text: &str, max_width: usize) -> String {
    if display_width(text) <= max_width {
        return text.to_owned();
    }
    let mut out = String::new();
    let mut used = 0usize;
    for ch in text.chars() {
        let cw = if (ch as u32) >= 0x2E80 { 2 } else { 1 };
        if used + cw + 3 > max_width {
            break;
        }
        out.push(ch);
        used += cw;
    }
    out.push_str("...");
    out
}

fn fmt_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.2} MB ({bytes} B)", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB ({bytes} B)", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn render_rtcode_inspect(p: Palette, value: &Value) -> String {
    let supported = value["supported"].as_bool().unwrap_or(false);
    let source_ready = value["sourceReady"].as_bool().unwrap_or(false);
    let firmware_ready = value["firmwareReady"].as_bool().unwrap_or(false);
    let mut all_issues: Vec<&Value> = Vec::new();
    for path in [
        value.get("issues"),
        value.pointer("/parameters/issues"),
        value.pointer("/policy/issues"),
    ]
    .into_iter()
    .flatten()
    {
        if let Some(arr) = path.as_array() {
            for item in arr {
                all_issues.push(item);
            }
        }
    }
    let err_count = all_issues
        .iter()
        .filter(|i| i["level"].as_str() == Some("error"))
        .count();
    let pending_count = all_issues
        .iter()
        .filter(|i| {
            i["level"].as_str() == Some("pending") || i["level"].as_str() == Some("warning")
        })
        .count();

    let status_text = if supported && firmware_ready && err_count == 0 {
        p.green("校验通过 - 可生成并编译固件")
    } else if source_ready && err_count == 0 {
        p.yellow("源码就绪 - 部分项待完善")
    } else {
        p.red("存在阻塞配置项")
    };

    let mut out = format!("{}\n", section_title(p, "工程配置校验报告 (rtcode inspect)"));
    let mut pairs = vec![("校验状态", status_text)];
    if let Some(name) = value["projectName"]
        .as_str()
        .or_else(|| value["name"].as_str())
    {
        pairs.push(("工程名称", name.to_owned()));
    }
    if let Some(mcu) = value["mcu"]
        .as_str()
        .or_else(|| value.pointer("/target/mcu").and_then(Value::as_str))
    {
        pairs.push(("目标芯片", mcu.to_owned()));
    }
    if let Some(fp) = value["fingerprint"].as_str() {
        pairs.push(("配置指纹", truncate_cell(fp, 24)));
    }
    pairs.push((
        "诊断统计",
        format!(
            "错误 {} 项 | 待完善/警告 {} 项 | 总计 {} 项",
            err_count,
            pending_count,
            all_issues.len()
        ),
    ));
    out.push_str(&render_kv(p, &pairs));

    if !all_issues.is_empty() {
        out.push_str("\n\n");
        let rows: Vec<Vec<String>> = all_issues
            .iter()
            .map(|item| {
                let lvl = match item["level"].as_str().unwrap_or("info") {
                    "error" => p.red("错误"),
                    "pending" | "warning" => p.yellow("待完善"),
                    other => p.dim(other),
                };
                let module = item["moduleId"]
                    .as_str()
                    .or_else(|| item["path"].as_str())
                    .unwrap_or("-")
                    .to_owned();
                let title = item["title"]
                    .as_str()
                    .or_else(|| item["code"].as_str())
                    .unwrap_or("配置检查")
                    .to_owned();
                let msg = item["message"].as_str().unwrap_or("").to_owned();
                vec![
                    lvl,
                    module,
                    truncate_cell(&title, 26),
                    truncate_cell(&msg, 68),
                ]
            })
            .collect();
        out.push_str(&render_table(
            p,
            &["级别", "模块", "项目", "说明"],
            &rows,
            &[false, false, false, false],
        ));
    }
    out
}

fn render_rtcode_build(p: Palette, value: &Value) -> String {
    let status = value["status"].as_str().unwrap_or("built");
    let title = if status == "generated" {
        "固件源码生成完成 (rtcode generate)"
    } else {
        "固件编译构建完成 (rtcode build)"
    };
    let mut out = format!("{}\n", section_title(p, title));
    let mut pairs = vec![("构建状态", p.green(status))];
    if let Some(mcu) = value["mcu"]
        .as_str()
        .or_else(|| value.pointer("/manifest/mcu").and_then(Value::as_str))
    {
        pairs.push(("目标芯片", mcu.to_owned()));
    }
    if let Some(build_id) = value.pointer("/identity/buildId").and_then(Value::as_str) {
        pairs.push(("固件 Build ID", build_id.to_owned()));
    }
    if let Some(root) = value["outputDirectory"]
        .as_str()
        .or_else(|| value["root"].as_str())
    {
        pairs.push(("输出目录", root.to_owned()));
    }
    if let Some(flash) = value["flashUsage"].as_object() {
        let used = flash.get("usedBytes").and_then(Value::as_u64).unwrap_or(0);
        let cap = flash
            .get("capacityBytes")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let pct = if cap > 0 {
            used as f64 * 100.0 / cap as f64
        } else {
            0.0
        };
        pairs.push((
            "Flash 占用",
            format!("{} / {} ({pct:.1}%)", fmt_bytes(used), fmt_bytes(cap)),
        ));
    }
    out.push_str(&render_kv(p, &pairs));

    if let Some(artifacts) = value["artifacts"].as_array()
        && !artifacts.is_empty()
    {
        out.push_str("\n\n");
        let rows: Vec<Vec<String>> = artifacts
            .iter()
            .map(|a| {
                let size = a["size"]
                    .as_u64()
                    .or_else(|| a["bytes"].as_u64())
                    .map(fmt_bytes)
                    .unwrap_or_else(|| "-".into());
                vec![
                    a["kind"].as_str().unwrap_or("file").to_owned(),
                    size,
                    a["path"].as_str().unwrap_or("-").to_owned(),
                ]
            })
            .collect();
        out.push_str(&render_table(
            p,
            &["产物类型", "大小", "文件路径"],
            &rows,
            &[false, true, false],
        ));
    }
    out
}

pub fn render_cli_output(tool: &str, value: &Value, palette: Palette) -> String {
    if value["ok"] == Value::Bool(false)
        && value.get("error").is_some()
        && let Some(details) = value.get("details")
        && (details.get("issues").is_some() || details.get("counts").is_some())
    {
        let err = value["error"].as_str().unwrap_or("操作失败");
        let mut out = format!("{} {}\n\n", palette.red("[错误]"), palette.bold(err));
        out.push_str(&render_rtcode_inspect(palette, details));
        return out;
    }
    if value.get("supported").is_some_and(Value::is_boolean)
        && value.get("sourceReady").is_some_and(Value::is_boolean)
    {
        return render_rtcode_inspect(palette, value);
    }
    if value.get("artifacts").is_some_and(Value::is_array)
        && (value.get("manifest").is_some() || value.get("identity").is_some())
    {
        return render_rtcode_build(palette, value);
    }
    let _ = tool;
    let _ = palette;
    serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
}
