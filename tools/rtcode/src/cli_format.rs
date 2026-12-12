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
        pairs.push(("输出目录", root.trim_start_matches(r"\\?\").to_owned()));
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
                    a["path"]
                        .as_str()
                        .unwrap_or("-")
                        .trim_start_matches(r"\\?\")
                        .to_owned(),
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

fn fmt_val(v: &Value, decimals: usize) -> String {
    if v.is_null() {
        "-".into()
    } else if let Some(s) = v.as_str() {
        if s.is_empty() { "-".into() } else { s.to_owned() }
    } else if let Some(b) = v.as_bool() {
        if b { "是".into() } else { "否".into() }
    } else if let Some(i) = v.as_i64() {
        i.to_string()
    } else if let Some(u) = v.as_u64() {
        u.to_string()
    } else if let Some(f) = v.as_f64() {
        if !f.is_finite() {
            "-".into()
        } else if (f - f.round()).abs() < 1e-9 && f.abs() < 1e12 {
            format!("{:.0}", f.round())
        } else {
            let s = format!("{f:.decimals$}");
            s.trim_end_matches('0').trim_end_matches('.').to_owned()
        }
    } else if let Some(arr) = v.as_array() {
        arr.iter()
            .map(|x| fmt_val(x, 2))
            .collect::<Vec<_>>()
            .join(", ")
    } else {
        v.to_string()
    }
}

fn render_schema_help(p: Palette, value: &Value) -> String {
    let tool = value["tool"].as_str().unwrap_or("rtcode");
    let ver = value["version"].as_str().unwrap_or("");
    let desc = value["description"].as_str().unwrap_or("");

    let mut out = format!("{}\n", section_title(p, &format!("{tool} v{ver}")));
    if !desc.is_empty() {
        out.push_str(&format!("  {desc}\n"));
    }

    if let Some(flags) = value["globalFlags"].as_array()
        && !flags.is_empty()
    {
        out.push('\n');
        out.push_str(&section_title(p, "全局选项"));
        out.push('\n');
        let pairs: Vec<(&str, String)> = flags
            .iter()
            .filter_map(|f| {
                Some((
                    f["flag"].as_str()?,
                    f["description"].as_str().unwrap_or("").to_owned(),
                ))
            })
            .collect();
        out.push_str(&render_kv(p, &pairs));
        out.push('\n');
    }

    if let Some(commands) = value["commands"].as_array()
        && !commands.is_empty()
    {
        out.push('\n');
        out.push_str(&section_title(p, "可用命令"));
        out.push('\n');
        let mut rows = Vec::with_capacity(commands.len());
        for cmd in commands {
            let name = cmd["name"].as_str().unwrap_or("");
            let args = cmd["args"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_default();
            let title = if args.is_empty() {
                p.bold(name)
            } else {
                format!("{} {}", p.bold(name), p.dim(&truncate_cell(&args, 44)))
            };
            rows.push(vec![
                title,
                truncate_cell(cmd["description"].as_str().unwrap_or(""), 72),
            ]);
        }
        out.push_str(&render_table(
            p,
            &["命令", "说明"],
            &rows,
            &[false, false],
        ));
        out.push('\n');
    }

    if let Some(examples) = value["examples"].as_array()
        && !examples.is_empty()
    {
        out.push('\n');
        out.push_str(&section_title(p, "常用示例"));
        out.push('\n');
        for ex in examples.iter().filter_map(Value::as_str) {
            out.push_str(&format!("  $ {}\n", p.blue(ex)));
        }
    }
    out.trim_end().to_owned()
}

fn render_catalog_summary(p: Palette, value: &Value) -> String {
    let mut out = format!("{}\n", section_title(p, "rtcode 硬件与模块目录总览 (catalog summary)"));
    let plat_cnt = value["platforms"].as_array().map_or(0, Vec::len);
    let mcu_cnt = value["mcus"].as_array().map_or(0, Vec::len);
    let brd_cnt = value["boards"].as_array().map_or(0, Vec::len);
    let act_cnt = value["actuators"].as_array().map_or(0, Vec::len);
    let mod_cnt = value["modules"].as_array().map_or(0, Vec::len);
    out.push_str(&render_kv(
        p,
        &[(
            "内置统计",
            format!(
                "平台 {plat_cnt} 个 | 芯片 {mcu_cnt} 款 | 驱动板 {brd_cnt} 款 | 执行器 {act_cnt} 款 | 固件模块 {mod_cnt} 个"
            ),
        )],
    ));

    if let Some(boards) = value["boards"].as_array()
        && !boards.is_empty()
    {
        out.push_str("\n\n");
        out.push_str(&section_title(p, "驱动板预设 (boards)"));
        out.push('\n');
        let rows: Vec<Vec<String>> = boards
            .iter()
            .map(|b| {
                vec![
                    p.bold(&fmt_val(&b["id"], 0)),
                    fmt_val(&b["name"], 0),
                    fmt_val(&b["mcu"], 0),
                    fmt_val(&b["vendor"], 0),
                ]
            })
            .collect();
        out.push_str(&render_table(
            p,
            &["ID", "名称", "MCU", "厂商"],
            &rows,
            &[false, false, false, false],
        ));
    }

    if let Some(acts) = value["actuators"].as_array()
        && !acts.is_empty()
    {
        out.push_str("\n\n");
        out.push_str(&section_title(p, "执行器预设 (actuators)"));
        out.push('\n');
        let rows: Vec<Vec<String>> = acts
            .iter()
            .map(|a| {
                let ratio = fmt_val(&a["gearRatio"], 3);
                let rated_i = fmt_val(&a["ratedCurrentA"], 2);
                let peak_i = fmt_val(&a["peakCurrentA"], 2);
                let max_t = fmt_val(&a["maxOutputTorqueNm"], 1);
                vec![
                    p.bold(&fmt_val(&a["id"], 0)),
                    fmt_val(&a["name"], 0),
                    if ratio == "-" { "-".into() } else { format!("{ratio}:1") },
                    if rated_i == "-" { "-".into() } else { format!("{rated_i} A") },
                    if peak_i == "-" { "-".into() } else { format!("{peak_i} A") },
                    if max_t == "-" { "-".into() } else { format!("{max_t} N·m") },
                ]
            })
            .collect();
        out.push_str(&render_table(
            p,
            &["ID", "名称", "减速比", "额定电流", "峰值电流", "峰值力矩"],
            &rows,
            &[false, false, true, true, true, true],
        ));
    }

    if let Some(mods) = value["modules"].as_array()
        && !mods.is_empty()
    {
        out.push_str("\n\n");
        out.push_str(&section_title(p, "固件配置模块 (modules)"));
        out.push('\n');
        let rows: Vec<Vec<String>> = mods
            .iter()
            .map(|m| {
                vec![
                    p.bold(&fmt_val(&m["id"], 0)),
                    fmt_val(&m["layer"], 0),
                    fmt_val(&m["title"], 0),
                ]
            })
            .collect();
        out.push_str(&render_table(
            p,
            &["模块 ID", "分层", "名称"],
            &rows,
            &[false, false, false],
        ));
    }
    out
}

fn render_toolchains(p: Palette, list: &[Value], target_opt: Option<&Value>) -> String {
    let mut out = format!("{}\n", section_title(p, "交叉编译工具链检测 (rtcode toolchains)"));
    if let Some(target) = target_opt.filter(|t| t.is_object()) {
        out.push_str(&render_kv(
            p,
            &[
                ("目标芯片", fmt_val(&target["mcu"], 0)),
                ("处理器架构", fmt_val(&target["architecture"], 0)),
                ("检出工具链", format!("{} 套", list.len())),
            ],
        ));
        out.push('\n');
    } else {
        out.push_str(&render_kv(p, &[("检出工具链", format!("{} 套", list.len()))]));
        out.push('\n');
    }
    let has_match_col = list.iter().any(|t| t.get("matchesTarget").is_some());
    let rows: Vec<Vec<String>> = list
        .iter()
        .map(|t| {
            let label = t["label"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| fmt_val(&t["id"], 0));
            let fam = fmt_val(
                t.get("driver")
                    .filter(|v| v.is_string())
                    .or_else(|| t.get("compiler"))
                    .or_else(|| t.get("compilerFamily"))
                    .unwrap_or(&Value::Null),
                0,
            );
            let arch = fmt_val(
                t.get("target")
                    .or_else(|| t.get("architecture"))
                    .unwrap_or(&Value::Null),
                0,
            );
            let ver = fmt_val(&t["version"], 0);
            let lto = match t.get("ltoSupported").and_then(Value::as_bool) {
                Some(true) => p.green("支持"),
                Some(false) => p.dim("不支持"),
                None => "-".into(),
            };
            let matched = match t.get("matchesTarget").and_then(Value::as_bool) {
                Some(true) => p.green("匹配"),
                Some(false) => p.dim("-"),
                None => "-".into(),
            };
            let ready = match t
                .get("firmwareReady")
                .or_else(|| t.get("supported"))
                .and_then(Value::as_bool)
            {
                Some(true) => p.green("就绪"),
                Some(false) => p.yellow("受限"),
                None => p.green("可用"),
            };
            let bin = t
                .get("executable")
                .or_else(|| t.get("compilerPath"))
                .or_else(|| t.get("path"))
                .or_else(|| t.get("root"))
                .and_then(Value::as_str)
                .unwrap_or("-");
            if has_match_col {
                vec![
                    p.bold(&label),
                    fam,
                    arch,
                    truncate_cell(&ver, 18),
                    lto,
                    matched,
                    ready,
                    truncate_cell(bin, 50),
                ]
            } else {
                vec![
                    p.bold(&label),
                    fam,
                    arch,
                    truncate_cell(&ver, 18),
                    lto,
                    ready,
                    truncate_cell(bin, 54),
                ]
            }
        })
        .collect();
    out.push('\n');
    if has_match_col {
        out.push_str(&render_table(
            p,
            &["工具链", "驱动", "目标架构", "版本", "LTO", "目标匹配", "状态", "可执行文件"],
            &rows,
            &[false, false, false, false, false, false, false, false],
        ));
    } else {
        out.push_str(&render_table(
            p,
            &["工具链", "驱动", "目标架构", "版本", "LTO", "状态", "可执行文件"],
            &rows,
            &[false, false, false, false, false, false, false],
        ));
    }
    out
}

fn render_catalog_array(p: Palette, arr: &[Value]) -> String {
    let Some(first) = arr.first() else {
        return format!("{}\n  {}", section_title(p, "目录查询结果"), p.dim("(无记录)"));
    };
    if first.get("compiler").is_some()
        || first.get("executable").is_some()
        || first.get("compilerFamily").is_some()
        || first.get("compilerPath").is_some()
    {
        return render_toolchains(p, arr, None);
    }
    let sample = if first["asset"].is_object() {
        &first["asset"]
    } else {
        first
    };
    if sample.get("motor").is_some() && sample.get("reducer").is_some() {
        let mut out = format!(
            "{}\n",
            section_title(p, &format!("执行器预设列表 ({} 款)", arr.len()))
        );
        let rows: Vec<Vec<String>> = arr
            .iter()
            .map(|it| {
                let a = if it["asset"].is_object() { &it["asset"] } else { it };
                let ratio = fmt_val(&a["reducer"]["ratio"], 3);
                let rated_i = fmt_val(&a["motor"]["ratedCurrentA"], 2);
                let max_i = fmt_val(
                    a["motor"]
                        .get("maxCurrentA")
                        .filter(|v| !v.is_null())
                        .or_else(|| a["motor"].get("peakCurrentA"))
                        .unwrap_or(&Value::Null),
                    2,
                );
                let rated_spd = fmt_val(&a["motor"]["ratedSpeedRpm"], 0);
                let rated_t = fmt_val(
                    a["reducer"]
                        .get("ratedOutputTorqueNm")
                        .filter(|v| !v.is_null())
                        .or_else(|| a["motor"].get("ratedTorqueNm"))
                        .unwrap_or(&Value::Null),
                    1,
                );
                let max_t = fmt_val(&a["reducer"]["maxOutputTorqueNm"], 1);
                vec![
                    p.bold(&fmt_val(&a["id"], 0)),
                    fmt_val(&a["name"], 0),
                    fmt_val(&a["motor"]["polePairs"], 0),
                    format!("{ratio}:1"),
                    format!("{rated_i} / {max_i} A"),
                    if rated_spd == "-" { "-".into() } else { format!("{rated_spd} rpm") },
                    format!("{rated_t} / {max_t} N·m"),
                ]
            })
            .collect();
        out.push_str(&render_table(
            p,
            &["ID", "名称", "极对数", "减速比", "额定/峰值电流", "电机额定速度", "额定/峰值输出力矩"],
            &rows,
            &[false, false, true, true, true, true, true],
        ));
        return out;
    }
    if first.get("driver").is_some_and(Value::is_object) {
        let mut out = format!(
            "{}\n",
            section_title(p, &format!("驱动板预设列表 ({} 款)", arr.len()))
        );
        let rows: Vec<Vec<String>> = arr
            .iter()
            .map(|b| {
                let drv = &b["driver"];
                vec![
                    p.bold(&fmt_val(&b["id"], 0)),
                    fmt_val(&b["name"], 0),
                    fmt_val(&drv["mcu"], 0),
                    format!("{} V", fmt_val(&drv["busVoltageV"], 0)),
                    format!(
                        "{} / {} A",
                        fmt_val(&drv["ratedCurrentA"], 1),
                        fmt_val(&drv["maxCurrentA"], 1)
                    ),
                    format!("{} Ω", fmt_val(&drv["shuntResistanceOhm"], 5)),
                ]
            })
            .collect();
        out.push_str(&render_table(
            p,
            &["ID", "名称", "MCU", "标称母线", "额定/峰值电流", "采样电阻"],
            &rows,
            &[false, false, false, true, true, true],
        ));
        return out;
    }
    if first.get("mcu").is_some() && first.get("architecture").is_some() {
        let mut out = format!(
            "{}\n",
            section_title(p, &format!("支持芯片列表 ({} 款)", arr.len()))
        );
        let rows: Vec<Vec<String>> = arr
            .iter()
            .map(|m| {
                vec![
                    p.bold(&fmt_val(&m["mcu"], 0)),
                    fmt_val(&m["vendor"], 0),
                    fmt_val(&m["architecture"], 0),
                    fmt_val(&m["prefix"], 0),
                ]
            })
            .collect();
        out.push_str(&render_table(
            p,
            &["MCU 型号", "厂商", "架构", "系列前缀"],
            &rows,
            &[false, false, false, false],
        ));
        return out;
    }
    if first.get("backend").is_some() && first.get("mcuPrefixes").is_some() {
        let mut out = format!(
            "{}\n",
            section_title(p, &format!("硬件平台列表 ({} 个)", arr.len()))
        );
        let rows: Vec<Vec<String>> = arr
            .iter()
            .map(|pl| {
                vec![
                    p.bold(&fmt_val(&pl["id"], 0)),
                    fmt_val(&pl["name"], 0),
                    fmt_val(&pl["backend"], 0),
                    fmt_val(&pl["mcuPrefixes"], 0),
                ]
            })
            .collect();
        out.push_str(&render_table(
            p,
            &["平台 ID", "名称", "后端", "MCU 前缀"],
            &rows,
            &[false, false, false, false],
        ));
        return out;
    }
    if first.get("layer").is_some()
        && (first.get("parameters").is_some() || first.get("title").is_some())
    {
        let has_params = first.get("parameters").is_some();
        let mut out = format!(
            "{}\n",
            section_title(p, &format!("固件配置模块列表 ({} 个)", arr.len()))
        );
        let rows: Vec<Vec<String>> = arr
            .iter()
            .map(|m| {
                let title = crate::configuration::label(&m["title"]);
                if has_params {
                    let param_cnt = m["parameters"].as_array().map_or(0, Vec::len);
                    vec![
                        p.bold(&fmt_val(&m["id"], 0)),
                        fmt_val(&m["layer"], 0),
                        title.to_owned(),
                        format!("{param_cnt} 项"),
                    ]
                } else {
                    let summary = crate::configuration::label(&m["summary"]);
                    vec![
                        p.bold(&fmt_val(&m["id"], 0)),
                        fmt_val(&m["layer"], 0),
                        title.to_owned(),
                        truncate_cell(&summary, 60),
                    ]
                }
            })
            .collect();
        if has_params {
            out.push_str(&render_table(
                p,
                &["模块 ID", "分层", "模块名称", "参数项"],
                &rows,
                &[false, false, false, true],
            ));
        } else {
            out.push_str(&render_table(
                p,
                &["模块 ID", "分层", "模块名称", "功能摘要"],
                &rows,
                &[false, false, false, false],
            ));
        }
        return out;
    }

    let mut out = format!("{}\n", section_title(p, &format!("列表结果 ({} 项)", arr.len())));
    for (idx, item) in arr.iter().enumerate() {
        out.push_str(&format!("  {}. {}\n", idx + 1, truncate_cell(&fmt_val(item, 3), 96)));
    }
    out.trim_end().to_owned()
}

fn render_rtcode_profile(p: Palette, value: &Value) -> String {
    if value["status"].as_str() == Some("emitted") {
        let prof = &value["profile"];
        let sdo_cnt = prof["sdo"].as_array().map_or(0, Vec::len);
        let tx_cnt = prof["pdo"]["txpdo"].as_array().map_or(0, Vec::len);
        let rx_cnt = prof["pdo"]["rxpdo"].as_array().map_or(0, Vec::len);
        let wf_cnt = prof["workflows"].as_array().map_or(0, Vec::len);
        let mut out = format!("{}\n", section_title(p, "设备运行描述包已生成 (rtcode profile)"));
        out.push_str(&render_kv(
            p,
            &[
                ("工程名称", fmt_val(&prof["name"], 0)),
                ("工作台配置", fmt_val(&value["studioPath"], 0)),
                ("通信描述包", fmt_val(&value["path"], 0)),
                ("示波器描述包", fmt_val(&value["scopePath"], 0)),
                (
                    "对象统计",
                    format!("SDO {sdo_cnt} 项 | TxPDO {tx_cnt} 项 | RxPDO {rx_cnt} 项 | 校准流程 {wf_cnt} 项"),
                ),
            ],
        ));
        return out;
    }

    let sdo_cnt = value["sdo"].as_array().map_or(0, Vec::len);
    let tx_cnt = value["pdo"]["txpdo"].as_array().map_or(0, Vec::len);
    let rx_cnt = value["pdo"]["rxpdo"].as_array().map_or(0, Vec::len);
    let wf_cnt = value["workflows"].as_array().map_or(0, Vec::len);
    let mut out = format!("{}\n", section_title(p, "设备运行描述包摘要 (rtlink-profile/v3)"));
    out.push_str(&render_kv(
        p,
        &[
            ("名称", fmt_val(&value["name"], 0)),
            ("目标芯片", fmt_val(&value["connection"]["device"], 0)),
            ("默认通道", fmt_val(&value["connection"]["transport"], 0)),
            ("邮箱地址", fmt_val(&value["connection"]["mailboxAddress"], 0)),
            ("参数区地址", fmt_val(&value["connection"]["parametersAddress"], 0)),
            (
                "对象统计",
                format!("SDO {sdo_cnt} 项 | TxPDO {tx_cnt} 项 | RxPDO {rx_cnt} 项 | 校准流程 {wf_cnt} 项"),
            ),
        ],
    ));
    if let Some(wfs) = value["workflows"].as_array()
        && !wfs.is_empty()
    {
        out.push_str("\n\n");
        let rows: Vec<Vec<String>> = wfs
            .iter()
            .map(|w| {
                vec![
                    p.bold(&fmt_val(&w["id"], 0)),
                    fmt_val(&w["title"], 0),
                    fmt_val(&w["actionLabel"], 0),
                    truncate_cell(w["subtitle"].as_str().unwrap_or(""), 56),
                ]
            })
            .collect();
        out.push_str(&render_table(
            p,
            &["流程 ID", "名称", "动作", "说明"],
            &rows,
            &[false, false, false, false],
        ));
    }
    out
}

fn render_rtcode_migrate(p: Palette, value: &Value) -> String {
    let proj = &value["project"];
    let mut out = format!("{}\n", section_title(p, "工程配置迁移完成 (rtcode migrate)"));
    out.push_str(&render_kv(
        p,
        &[
            ("迁移状态", p.green(value["status"].as_str().unwrap_or("migrated"))),
            ("目标 Schema", fmt_val(&value["schema"], 0)),
            ("工程名称", fmt_val(&proj["name"], 0)),
            (
                "目标芯片",
                fmt_val(
                    proj.pointer("/board/mcu")
                        .or_else(|| proj.pointer("/target/mcu"))
                        .unwrap_or(&Value::Null),
                    0,
                ),
            ),
            ("配置指纹", truncate_cell(&fmt_val(&value["fingerprint"], 0), 28)),
        ],
    ));
    out
}

fn render_rtcode_bundle(p: Palette, value: &Value) -> String {
    let files = value["files"].as_array().cloned().unwrap_or_default();
    let mut out = format!(
        "{}\n",
        section_title(p, &format!("便携配置包导出完成 ({} 个文件)", files.len()))
    );
    let rows: Vec<Vec<String>> = files
        .iter()
        .map(|f| {
            let sz = f["bytes"].as_u64().map(fmt_bytes).unwrap_or_else(|| "-".into());
            vec![p.bold(&fmt_val(&f["name"], 0)), sz]
        })
        .collect();
    out.push_str(&render_table(p, &["文件名", "大小"], &rows, &[false, true]));
    out
}

fn render_generic_object(p: Palette, obj: &serde_json::Map<String, Value>) -> String {
    let mut out = format!("{}\n", section_title(p, "rtcode 执行结果"));
    let mut pairs: Vec<(&str, String)> = Vec::new();
    for (k, v) in obj {
        if v.is_null() {
            continue;
        }
        if let Some(arr) = v.as_array() {
            pairs.push((k.as_str(), format!("{} 项", arr.len())));
        } else if let Some(sub) = v.as_object() {
            let summary = sub
                .get("name")
                .or_else(|| sub.get("id"))
                .or_else(|| sub.get("mcu"))
                .and_then(Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("{} 个字段", sub.len()));
            pairs.push((k.as_str(), summary));
        } else {
            pairs.push((k.as_str(), truncate_cell(&fmt_val(v, 4), 84)));
        }
    }
    out.push_str(&render_kv(p, &pairs));
    out
}

pub fn render_cli_output(_tool: &str, value: &Value, palette: Palette) -> String {
    if value["ok"] == Value::Bool(false) && value.get("error").is_some() {
        let err = value["error"].as_str().unwrap_or("操作失败");
        if let Some(details) = value.get("details")
            && (details.get("issues").is_some() || details.get("counts").is_some())
        {
            let mut out = format!("{} {}\n\n", palette.red("[错误]"), palette.bold(err));
            out.push_str(&render_rtcode_inspect(palette, details));
            return out;
        }
        return format!("{} {}", palette.red("[错误]"), palette.bold(err));
    }
    if value.get("commands").is_some_and(Value::is_array)
        && value.get("globalFlags").is_some_and(Value::is_array)
    {
        return render_schema_help(palette, value);
    }
    if value.get("tool").and_then(Value::as_str) == Some("rtcode")
        && value.get("version").is_some_and(Value::is_string)
        && value.as_object().is_some_and(|m| m.len() <= 3)
    {
        return format!(
            "{} {}",
            palette.bold("rtcode"),
            palette.cyan(&format!("v{}", value["version"].as_str().unwrap_or("")))
        );
    }
    if value.get("platforms").is_some_and(Value::is_array)
        && value.get("mcus").is_some_and(Value::is_array)
        && value.get("actuators").is_some_and(Value::is_array)
    {
        return render_catalog_summary(palette, value);
    }
    if let Some(tc_arr) = value.get("toolchains").and_then(Value::as_array) {
        return render_toolchains(palette, tc_arr, value.get("target"));
    }
    if let Some(arr) = value.as_array() {
        return render_catalog_array(palette, arr);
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
    if value["status"].as_str() == Some("emitted")
        || value["schema"].as_str() == Some("rtlink-profile/v3")
    {
        return render_rtcode_profile(palette, value);
    }
    if value["status"].as_str() == Some("migrated") {
        return render_rtcode_migrate(palette, value);
    }
    if value["status"].as_str() == Some("bundled") {
        return render_rtcode_bundle(palette, value);
    }
    if let Some(obj) = value.as_object() {
        if obj.get("asset").is_some_and(Value::is_object) {
            return render_catalog_array(palette, std::slice::from_ref(value));
        }
        return render_generic_object(palette, obj);
    }
    fmt_val(value, 4)
}
