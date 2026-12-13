use crate::terminal::{tr, tr_format};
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

fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' && chars.peek() == Some(&'[') {
            let _ = chars.next();
            for next in chars.by_ref() {
                if next.is_ascii_alphabetic() {
                    break;
                }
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

pub fn render_table(
    p: Palette,
    headers: &[&str],
    rows: &[Vec<String>],
    right_align: &[bool],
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
    let mut out = String::from("  ");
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
        out.push_str(&p.dim(tr("(no entries)", "(无记录)")));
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
    let all_issues = crate::terminal::build_diagnostics::issues(value);
    let err_count = all_issues.iter().filter(|i| i.level == "error").count();
    let pending_count = all_issues
        .iter()
        .filter(|i| matches!(i.level, "pending" | "warning"))
        .count();

    let status_text = if supported && firmware_ready && err_count == 0 {
        p.green(tr(
            "Ready to generate and build firmware",
            "校验通过 - 可生成并编译固件",
        ))
    } else if source_ready && err_count == 0 {
        p.yellow(tr(
            "Sources ready, review pending items",
            "源码就绪 - 部分项待完善",
        ))
    } else {
        p.red(tr("Blocked by configuration errors", "存在阻塞配置项"))
    };

    let mut out = format!(
        "{}\n",
        section_title(
            p,
            tr(
                "Project validation (rtcode inspect)",
                "工程配置校验报告 (rtcode inspect)"
            )
        )
    );
    let mut pairs = vec![(tr("Status", "校验状态"), status_text)];
    if let Some(name) = value["projectName"]
        .as_str()
        .or_else(|| value["name"].as_str())
    {
        pairs.push((tr("Project", "工程名称"), name.to_owned()));
    }
    if let Some(mcu) = value["mcu"]
        .as_str()
        .or_else(|| value.pointer("/target/mcu").and_then(Value::as_str))
    {
        pairs.push((tr("Target MCU", "目标芯片"), mcu.to_owned()));
    }
    if let Some(fp) = value["fingerprint"].as_str() {
        pairs.push((tr("Fingerprint", "配置指纹"), truncate_cell(fp, 24)));
    }
    pairs.push((
        tr("Diagnostics", "诊断统计"),
        tr_format!(
            "Errors {} | Pending/warnings {} | Total {}",
            "错误 {} 项 | 待完善/警告 {} 项 | 总计 {} 项",
            err_count,
            pending_count,
            all_issues.len()
        ),
    ));
    out.push_str(&render_kv(p, &pairs));

    for item in all_issues {
        let level = match item.level {
            "error" => p.red(tr("Error", "错误")),
            "warning" => p.yellow(tr("Warning", "警告")),
            "pending" => p.yellow(tr("Pending", "待完善")),
            other => p.dim(other),
        };
        out.push_str(&format!("\n  {level}  {}", item.describe(crate::terminal::lang())));
    }
    out
}

fn render_rtcode_build(p: Palette, value: &Value) -> String {
    let status = value["status"].as_str().unwrap_or("built");
    let title = if status == "generated" {
        tr(
            "Firmware sources generated (rtcode generate)",
            "固件源码生成完成 (rtcode generate)",
        )
    } else {
        tr(
            "Firmware built (rtcode build)",
            "固件编译构建完成 (rtcode build)",
        )
    };
    let mut out = format!("{}\n", section_title(p, title));
    let mut pairs = vec![(tr("Status", "构建状态"), p.green(status))];
    if let Some(mcu) = value["mcu"]
        .as_str()
        .or_else(|| value.pointer("/manifest/mcu").and_then(Value::as_str))
    {
        pairs.push((tr("Target MCU", "目标芯片"), mcu.to_owned()));
    }
    if let Some(build_id) = value.pointer("/identity/buildId").and_then(Value::as_str) {
        pairs.push((tr("Build ID", "固件 Build ID"), build_id.to_owned()));
    }
    if let Some(root) = value["outputDirectory"]
        .as_str()
        .or_else(|| value["root"].as_str())
    {
        pairs.push((
            tr("Output directory", "输出目录"),
            root.trim_start_matches(r"\\?\").to_owned(),
        ));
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
            tr("Flash usage", "Flash 占用"),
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
            &[
                tr("Artifact", "产物类型"),
                tr("Size", "大小"),
                tr("Path", "文件路径"),
            ],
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
        if s.is_empty() {
            "-".into()
        } else {
            s.to_owned()
        }
    } else if let Some(b) = v.as_bool() {
        if b {
            tr("Yes", "是").into()
        } else {
            tr("No", "否").into()
        }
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

fn render_modules(p: Palette, modules: &[Value]) -> String {
    let mut headers = vec![
        tr("Layer", "分层"),
        tr("Module ID", "模块 ID"),
        tr("Name", "名称"),
    ];
    let detailed = modules.first().is_some_and(|m| m["summary"].is_string());
    if detailed {
        headers.push(tr("Description", "功能摘要"));
    }
    let mut previous = None;
    let rows: Vec<_> = modules
        .iter()
        .map(|m| {
            let layer = m["layer"].as_str().unwrap_or("");
            let section = if previous == Some(layer) {
                ""
            } else {
                previous = Some(layer);
                match layer {
                    "hw" => tr("Hardware", "硬件"),
                    "algo" => tr("Algorithm", "算法"),
                    "app" => tr("Application", "应用"),
                    _ => layer,
                }
            };
            let mut row = vec![
                p.cyan(section),
                p.bold(&fmt_val(&m["id"], 0)),
                fmt_val(&m["title"], 0),
            ];
            if detailed {
                row.push(fmt_val(&m["summary"], 0));
            }
            row
        })
        .collect();
    format!(
        "{}\n{}",
        section_title(
            p,
            &format!(
                "{} ({})",
                tr("Configuration modules", "配置模块"),
                modules.len()
            )
        ),
        render_table(p, &headers, &rows, &[])
    )
}

fn render_catalog_summary(p: Palette, value: &Value) -> String {
    let mut out = format!(
        "{}\n",
        section_title(
            p,
            tr(
                "Hardware and configuration catalog",
                "rtcode 硬件与模块目录总览 (catalog summary)"
            )
        )
    );
    let plat_cnt = value["platforms"].as_array().map_or(0, Vec::len);
    let mcu_cnt = value["mcus"].as_array().map_or(0, Vec::len);
    let brd_cnt = value["boards"].as_array().map_or(0, Vec::len);
    let act_cnt = value["actuators"].as_array().map_or(0, Vec::len);
    let mod_cnt = value["modules"].as_array().map_or(0, Vec::len);
    out.push_str(&render_kv(
        p,
        &[(
            tr("Available", "内置统计"),
            tr_format!("{plat_cnt} platforms | {mcu_cnt} MCUs | {brd_cnt} boards | {act_cnt} actuators | {mod_cnt} modules", "平台 {plat_cnt} 个 | 芯片 {mcu_cnt} 款 | 驱动板 {brd_cnt} 款 | 执行器 {act_cnt} 款 | 配置模块 {mod_cnt} 个"
            ),
        )],
    ));

    if let Some(boards) = value["boards"].as_array()
        && !boards.is_empty()
    {
        out.push_str("\n\n");
        out.push_str(&section_title(
            p,
            tr("Driver board presets (boards)", "驱动板预设 (boards)"),
        ));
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
            &["ID", tr("Name", "名称"), "MCU", tr("Vendor", "厂商")],
            &rows,
            &[false, false, false, false],
        ));
    }

    if let Some(acts) = value["actuators"].as_array()
        && !acts.is_empty()
    {
        out.push_str("\n\n");
        out.push_str(&section_title(
            p,
            tr("Actuator presets (actuators)", "执行器预设 (actuators)"),
        ));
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
                    if ratio == "-" {
                        "-".into()
                    } else {
                        format!("{ratio}:1")
                    },
                    if rated_i == "-" {
                        "-".into()
                    } else {
                        format!("{rated_i} A")
                    },
                    if peak_i == "-" {
                        "-".into()
                    } else {
                        format!("{peak_i} A")
                    },
                    if max_t == "-" {
                        "-".into()
                    } else {
                        format!("{max_t} N·m")
                    },
                ]
            })
            .collect();
        out.push_str(&render_table(
            p,
            &[
                "ID",
                tr("Name", "名称"),
                tr("Gear ratio", "减速比"),
                tr("Rated current", "额定电流"),
                tr("Peak current", "峰值电流"),
                tr("Peak torque", "峰值力矩"),
            ],
            &rows,
            &[false, false, true, true, true, true],
        ));
    }

    if let Some(mods) = value["modules"].as_array()
        && !mods.is_empty()
    {
        out.push_str("\n\n");
        out.push_str(&render_modules(p, mods));
    }
    out
}

fn render_toolchains(p: Palette, list: &[Value], target_opt: Option<&Value>) -> String {
    let mut out = format!(
        "{}\n",
        section_title(
            p,
            tr(
                "Cross-compilers (rtcode toolchains)",
                "交叉编译工具链检测 (rtcode toolchains)"
            )
        )
    );
    if let Some(target) = target_opt.filter(|t| t.is_object()) {
        out.push_str(&render_kv(
            p,
            &[
                (tr("Target MCU", "目标芯片"), fmt_val(&target["mcu"], 0)),
                (
                    tr("Architecture", "处理器架构"),
                    fmt_val(&target["architecture"], 0),
                ),
                (
                    tr("Toolchains found", "检出工具链"),
                    tr_format!("{}", "{} 套", list.len()),
                ),
            ],
        ));
        out.push('\n');
    } else {
        out.push_str(&render_kv(
            p,
            &[(
                tr("Toolchains found", "检出工具链"),
                tr_format!("{}", "{} 套", list.len()),
            )],
        ));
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
                Some(true) => p.green(tr("Yes", "支持")),
                Some(false) => p.dim(tr("No", "不支持")),
                None => "-".into(),
            };
            let matched = match t.get("matchesTarget").and_then(Value::as_bool) {
                Some(true) => p.green(tr("Yes", "匹配")),
                Some(false) => p.dim("-"),
                None => "-".into(),
            };
            let ready = match t
                .get("firmwareReady")
                .or_else(|| t.get("supported"))
                .and_then(Value::as_bool)
            {
                Some(true) => p.green(tr("Ready", "就绪")),
                Some(false) => p.yellow(tr("Limited", "受限")),
                None => p.green(tr("Available", "可用")),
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
            &[
                tr("Toolchain", "工具链"),
                tr("Driver", "驱动"),
                tr("Target", "目标架构"),
                tr("Version", "版本"),
                "LTO",
                tr("Match", "目标匹配"),
                tr("Status", "状态"),
                tr("Executable", "可执行文件"),
            ],
            &rows,
            &[false, false, false, false, false, false, false, false],
        ));
    } else {
        out.push_str(&render_table(
            p,
            &[
                tr("Toolchain", "工具链"),
                tr("Driver", "驱动"),
                tr("Target", "目标架构"),
                tr("Version", "版本"),
                "LTO",
                tr("Status", "状态"),
                tr("Executable", "可执行文件"),
            ],
            &rows,
            &[false, false, false, false, false, false, false],
        ));
    }
    out
}

fn render_catalog_array(p: Palette, arr: &[Value]) -> String {
    let Some(first) = arr.first() else {
        return format!(
            "{}\n  {}",
            section_title(p, tr("Catalog results", "目录查询结果")),
            p.dim(tr("(no entries)", "(无记录)"))
        );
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
            section_title(
                p,
                &tr_format!("Actuator presets ({})", "执行器预设列表 ({} 款)", arr.len())
            )
        );
        let rows: Vec<Vec<String>> = arr
            .iter()
            .map(|it| {
                let a = if it["asset"].is_object() {
                    &it["asset"]
                } else {
                    it
                };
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
                    if rated_spd == "-" {
                        "-".into()
                    } else {
                        format!("{rated_spd} rpm")
                    },
                    format!("{rated_t} / {max_t} N·m"),
                ]
            })
            .collect();
        out.push_str(&render_table(
            p,
            &[
                "ID",
                tr("Name", "名称"),
                tr("Pole pairs", "极对数"),
                tr("Gear ratio", "减速比"),
                tr("Rated/peak current", "额定/峰值电流"),
                tr("Rated speed", "电机额定速度"),
                tr("Rated/peak torque", "额定/峰值输出力矩"),
            ],
            &rows,
            &[false, false, true, true, true, true, true],
        ));
        return out;
    }
    if first.get("driver").is_some_and(Value::is_object) {
        let mut out = format!(
            "{}\n",
            section_title(
                p,
                &tr_format!(
                    "Driver board presets ({})",
                    "驱动板预设列表 ({} 款)",
                    arr.len()
                )
            )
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
            &[
                "ID",
                tr("Name", "名称"),
                "MCU",
                tr("Nominal bus", "标称母线"),
                tr("Rated/peak current", "额定/峰值电流"),
                tr("Shunt", "采样电阻"),
            ],
            &rows,
            &[false, false, false, true, true, true],
        ));
        return out;
    }
    if first.get("mcu").is_some() && first.get("architecture").is_some() {
        let mut out = format!(
            "{}\n",
            section_title(
                p,
                &tr_format!("Supported MCUs ({})", "支持芯片列表 ({} 款)", arr.len())
            )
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
            &[
                tr("MCU", "MCU 型号"),
                tr("Vendor", "厂商"),
                tr("Architecture", "架构"),
                tr("Series prefix", "系列前缀"),
            ],
            &rows,
            &[false, false, false, false],
        ));
        return out;
    }
    if first.get("backend").is_some() && first.get("mcuPrefixes").is_some() {
        let mut out = format!(
            "{}\n",
            section_title(
                p,
                &tr_format!("Hardware platforms ({})", "硬件平台列表 ({} 个)", arr.len())
            )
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
            &[
                tr("Platform ID", "平台 ID"),
                tr("Name", "名称"),
                tr("Backend", "后端"),
                tr("MCU prefixes", "MCU 前缀"),
            ],
            &rows,
            &[false, false, false, false],
        ));
        return out;
    }
    if first.get("layer").is_some() && first.get("title").is_some() {
        return render_modules(p, arr);
    }

    let mut out = format!(
        "{}\n",
        section_title(
            p,
            &tr_format!("Results ({})", "列表结果 ({} 项)", arr.len())
        )
    );
    for (idx, item) in arr.iter().enumerate() {
        out.push_str(&format!(
            "  {}. {}\n",
            idx + 1,
            truncate_cell(&fmt_val(item, 3), 96)
        ));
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
        let mut out = format!(
            "{}\n",
            section_title(
                p,
                tr(
                    "Device profiles generated (rtcode profile)",
                    "设备运行描述包已生成 (rtcode profile)"
                )
            )
        );
        out.push_str(&render_kv(
            p,
            &[
                (tr("Project", "工程名称"), fmt_val(&prof["name"], 0)),
                (tr("Workspace", "工作台配置"), fmt_val(&value["studioPath"], 0)),
                (tr("RTLink profile", "通信描述包"), fmt_val(&value["path"], 0)),
                (tr("RTScope profile", "示波器描述包"), fmt_val(&value["scopePath"], 0)),
                (
                    tr("Objects", "对象统计"),
                    tr_format!("SDO {sdo_cnt} | TxPDO {tx_cnt} | RxPDO {rx_cnt} | Workflows {wf_cnt}", "SDO {sdo_cnt} 项 | TxPDO {tx_cnt} 项 | RxPDO {rx_cnt} 项 | 校准流程 {wf_cnt} 项"),
                ),
            ],
        ));
        return out;
    }

    let sdo_cnt = value["sdo"].as_array().map_or(0, Vec::len);
    let tx_cnt = value["pdo"]["txpdo"].as_array().map_or(0, Vec::len);
    let rx_cnt = value["pdo"]["rxpdo"].as_array().map_or(0, Vec::len);
    let wf_cnt = value["workflows"].as_array().map_or(0, Vec::len);
    let mut out = format!(
        "{}\n",
        section_title(
            p,
            tr(
                "Device profile (rtlink-profile/v3)",
                "设备运行描述包摘要 (rtlink-profile/v3)"
            )
        )
    );
    out.push_str(&render_kv(
        p,
        &[
            (tr("Name","名称"), fmt_val(&value["name"], 0)),
            (tr("Target MCU", "目标芯片"), fmt_val(&value["connection"]["device"], 0)),
            (tr("Transport", "默认通道"), fmt_val(&value["connection"]["transport"], 0)),
            (tr("Mailbox address", "邮箱地址"), fmt_val(&value["connection"]["mailboxAddress"], 0)),
            (tr("Parameter address", "参数区地址"), fmt_val(&value["connection"]["parametersAddress"], 0)),
            (
                tr("Objects", "对象统计"),
                tr_format!("SDO {sdo_cnt} | TxPDO {tx_cnt} | RxPDO {rx_cnt} | Workflows {wf_cnt}", "SDO {sdo_cnt} 项 | TxPDO {tx_cnt} 项 | RxPDO {rx_cnt} 项 | 校准流程 {wf_cnt} 项"),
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
            &[
                tr("Workflow ID", "流程 ID"),
                tr("Name", "名称"),
                tr("Action", "动作"),
                tr("Description", "说明"),
            ],
            &rows,
            &[false, false, false, false],
        ));
    }
    out
}

fn render_rtcode_migrate(p: Palette, value: &Value) -> String {
    let proj = &value["project"];
    let mut out = format!(
        "{}\n",
        section_title(
            p,
            tr(
                "Project migrated (rtcode migrate)",
                "工程配置迁移完成 (rtcode migrate)"
            )
        )
    );
    out.push_str(&render_kv(
        p,
        &[
            (
                tr("Status", "迁移状态"),
                p.green(value["status"].as_str().unwrap_or("migrated")),
            ),
            (
                tr("Target schema", "目标 Schema"),
                fmt_val(&value["schema"], 0),
            ),
            (tr("Project", "工程名称"), fmt_val(&proj["name"], 0)),
            (
                tr("Target MCU", "目标芯片"),
                fmt_val(
                    proj.pointer("/board/mcu")
                        .or_else(|| proj.pointer("/target/mcu"))
                        .unwrap_or(&Value::Null),
                    0,
                ),
            ),
            (
                tr("Fingerprint", "配置指纹"),
                truncate_cell(&fmt_val(&value["fingerprint"], 0), 28),
            ),
        ],
    ));
    out
}

fn render_rtcode_bundle(p: Palette, value: &Value) -> String {
    let files = value["files"].as_array().cloned().unwrap_or_default();
    let mut out = format!(
        "{}\n",
        section_title(
            p,
            &tr_format!(
                "Bundle exported ({} files)",
                "便携配置包导出完成 ({} 个文件)",
                files.len()
            )
        )
    );
    let rows: Vec<Vec<String>> = files
        .iter()
        .map(|f| {
            let sz = f["bytes"]
                .as_u64()
                .map(fmt_bytes)
                .unwrap_or_else(|| "-".into());
            vec![p.bold(&fmt_val(&f["name"], 0)), sz]
        })
        .collect();
    out.push_str(&render_table(
        p,
        &[tr("File", "文件名"), tr("Size", "大小")],
        &rows,
        &[false, true],
    ));
    out
}

fn render_generic_object(p: Palette, obj: &serde_json::Map<String, Value>) -> String {
    let mut out = format!(
        "{}\n",
        section_title(p, tr("rtcode result", "rtcode 执行结果"))
    );
    let mut pairs: Vec<(&str, String)> = Vec::new();
    for (k, v) in obj {
        if v.is_null() {
            continue;
        }
        if let Some(arr) = v.as_array() {
            pairs.push((k.as_str(), tr_format!("{} items", "{} 项", arr.len())));
        } else if let Some(sub) = v.as_object() {
            let summary = sub
                .get("name")
                .or_else(|| sub.get("id"))
                .or_else(|| sub.get("mcu"))
                .and_then(Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| tr_format!("{} fields", "{} 个字段", sub.len()));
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
        let error = crate::terminal::build_diagnostics::explain(value, crate::terminal::lang());
        return format!("{} {}", palette.red(tr("[Error]", "[错误]")), error);
    }
    if value.get("commands").is_some_and(Value::is_array)
        && value.get("globalFlags").is_some_and(Value::is_array)
    {
        return crate::terminal::help_text(value, !palette.color);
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
    if value["kind"] == "implementation-template"
        && let Some(files) = value["files"].as_array()
    {
        let title = format!(
            "{} · {} ({})",
            tr("Source files", "源码文件"),
            fmt_val(&value["moduleId"], 0),
            files.len()
        );
        let rows: Vec<_> = files
            .iter()
            .map(|file| vec![fmt_val(&file["moduleId"], 0), fmt_val(&file["path"], 0)])
            .collect();
        return format!(
            "{}\n{}",
            section_title(palette, &title),
            render_table(
                palette,
                &[tr("Module ID", "模块 ID"), tr("Path", "路径")],
                &rows,
                &[]
            )
        );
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
        if obj.get("asset").is_some_and(Value::is_object)
            || (obj.contains_key("layer") && obj.contains_key("title"))
        {
            return render_catalog_array(palette, std::slice::from_ref(value));
        }
        return render_generic_object(palette, obj);
    }
    fmt_val(value, 4)
}
