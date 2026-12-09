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

fn truncate_cell(text: &str, max_width: usize) -> String {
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

pub fn render_table(p: Palette, headers: &[&str], rows: &[Vec<String>], right_align: &[bool]) -> String {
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
    let border_line = |left: &str, mid: &str, right: &str| -> String {
        let parts: Vec<String> = widths.iter().map(|w| "─".repeat(w + 2)).collect();
        format!("{left}{}{right}", parts.join(mid))
    };
    out.push_str(&p.dim(&border_line("┌", "┬", "┐")));
    out.push('\n');

    out.push_str(&p.dim("│"));
    for (idx, header) in headers.iter().enumerate() {
        let padded = pad_right(header, widths[idx]);
        out.push(' ');
        out.push_str(&p.bold(&padded));
        out.push(' ');
        out.push_str(&p.dim("│"));
    }
    out.push('\n');

    out.push_str(&p.dim(&border_line("├", "┼", "┤")));
    out.push('\n');

    if rows.is_empty() {
        let total_inner: usize = widths.iter().map(|w| w + 3).sum::<usize>().saturating_sub(1);
        out.push_str(&p.dim("│"));
        out.push(' ');
        out.push_str(&p.dim(&pad_right("(无记录)", total_inner.saturating_sub(2))));
        out.push(' ');
        out.push_str(&p.dim("│"));
        out.push('\n');
    } else {
        for row in rows {
            out.push_str(&p.dim("│"));
            for idx in 0..cols {
                let raw = row.get(idx).map(String::as_str).unwrap_or("");
                let aligned = if right_align.get(idx).copied().unwrap_or(false) {
                    pad_left(raw, widths[idx])
                } else {
                    pad_right(raw, widths[idx])
                };
                out.push(' ');
                out.push_str(&aligned);
                out.push(' ');
                out.push_str(&p.dim("│"));
            }
            out.push('\n');
        }
    }
    out.push_str(&p.dim(&border_line("└", "┴", "┘")));
    out
}

fn render_kv(p: Palette, pairs: &[(&str, String)]) -> String {
    let label_w = pairs
        .iter()
        .map(|(k, _)| display_width(k))
        .max()
        .unwrap_or(8);
    let mut lines = Vec::with_capacity(pairs.len());
    for (key, val) in pairs {
        lines.push(format!("  {}  {}", p.dim(&pad_right(key, label_w)), val));
    }
    lines.join("\n")
}

fn section_title(p: Palette, title: &str) -> String {
    format!("{} {}", p.cyan("▸"), p.bold(title))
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

fn fmt_num(v: &Value, decimals: usize) -> String {
    match v {
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else if let Some(u) = n.as_u64() {
                u.to_string()
            } else if let Some(f) = n.as_f64() {
                if !f.is_finite() {
                    "—".into()
                } else if decimals == 0 {
                    format!("{f:.0}")
                } else {
                    let s = format!("{f:.decimals$}");
                    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
                    if trimmed == "-0" { "0".into() } else { trimmed.to_owned() }
                }
            } else {
                n.to_string()
            }
        }
        Value::Bool(b) => if *b { "true".into() } else { "false".into() },
        Value::String(s) => s.clone(),
        Value::Null => "—".into(),
        other => other.to_string(),
    }
}

fn fmt_fixed(v: &Value, decimals: usize, unit: &str) -> String {
    let Some(f) = v.as_f64().filter(|f| f.is_finite()) else {
        return "—".into();
    };
    if unit.is_empty() {
        format!("{f:.decimals$}")
    } else {
        format!("{f:.decimals$} {unit}")
    }
}

fn render_error(p: Palette, value: &Value) -> String {
    let err = value["error"].as_str().unwrap_or("操作失败");
    let mut out = format!("{} {}\n", p.red("✖ [错误]"), p.bold(err));
    if let Some(details) = value.get("details") {
        if details.get("issues").is_some() || details.get("counts").is_some() {
            out.push('\n');
            out.push_str(&render_rtcode_inspect(p, details));
        } else if let Some(segments) = details["segments"].as_array() {
            out.push('\n');
            let rows: Vec<Vec<String>> = segments
                .iter()
                .map(|seg| {
                    let ok = seg["matched"].as_bool().unwrap_or(false);
                    vec![
                        seg["address"].as_str().unwrap_or("—").to_owned(),
                        fmt_bytes(seg["bytes"].as_u64().unwrap_or(0)),
                        if ok { p.green("一致") } else { p.red("不一致") },
                        seg["firstMismatchAddress"]
                            .as_str()
                            .map(|addr| {
                                format!(
                                    "{} (期望 {}, 实际 {})",
                                    addr,
                                    seg["expectedByte"].as_str().unwrap_or("?"),
                                    seg["actualByte"].as_str().unwrap_or("?")
                                )
                            })
                            .unwrap_or_else(|| "—".into()),
                    ]
                })
                .collect();
            out.push_str(&render_table(
                p,
                &["段起始地址", "大小", "校验结果", "首处差异"],
                &rows,
                &[false, true, false, false],
            ));
        } else {
            out.push('\n');
            out.push_str(&render_generic(p, details));
        }
    }
    out.trim_end().to_owned()
}

fn render_schema(p: Palette, value: &Value) -> String {
    let tool = value["tool"].as_str().unwrap_or("cli");
    let version = value["version"].as_str().unwrap_or("");
    let desc = value["description"].as_str().unwrap_or("");
    let mut out = format!(
        "{} {}\n  {}\n",
        p.cyan(&format!("{tool} v{version}")),
        p.dim("(默认美化输出, 传入 --json 或 --compact 输出原始 JSON)"),
        desc
    );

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

    if let Some(conn) = value["connectionFlags"].as_object() {
        out.push('\n');
        out.push_str(&section_title(p, "连接参数"));
        out.push('\n');
        for (transport, list) in conn {
            if let Some(arr) = list.as_array() {
                out.push_str(&format!("  [{}]\n", p.blue(transport)));
                let pairs: Vec<(&str, String)> = arr
                    .iter()
                    .filter_map(|f| {
                        Some((
                            f["flag"].as_str()?,
                            f["description"].as_str().unwrap_or("").to_owned(),
                        ))
                    })
                    .collect();
                for line in render_kv(p, &pairs).lines() {
                    out.push_str("  ");
                    out.push_str(line);
                    out.push('\n');
                }
            }
        }
    }

    if let Some(commands) = value["commands"].as_array() {
        out.push('\n');
        out.push_str(&section_title(p, "可用命令"));
        out.push('\n');
        let mut rows = Vec::new();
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
                format!("{} {}", p.bold(name), p.dim(&args))
            };
            rows.push(vec![
                title,
                truncate_cell(cmd["description"].as_str().unwrap_or(""), 68),
            ]);
            if let Some(subs) = cmd["subcommands"].as_array() {
                for sub in subs {
                    let sub_name = sub["name"].as_str().unwrap_or("");
                    let sub_args = sub["args"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(Value::as_str)
                                .collect::<Vec<_>>()
                                .join(" ")
                        })
                        .unwrap_or_default();
                    let label = if sub_args.is_empty() {
                        format!("  └─ {name} {}", p.blue(sub_name))
                    } else {
                        format!(
                            "  └─ {name} {} {}",
                            p.blue(sub_name),
                            p.dim(&truncate_cell(&sub_args, 36))
                        )
                    };
                    rows.push(vec![
                        label,
                        truncate_cell(sub["description"].as_str().unwrap_or(""), 68),
                    ]);
                }
            }
        }
        out.push_str(&render_table(p, &["命令 / 子命令", "功能说明"], &rows, &[false, false]));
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

fn render_rtlink_status(p: Palette, value: &Value) -> String {
    let mut out = format!("{}\n", section_title(p, "设备实时状态 (rtlink status)"));
    let report = &value["report"];
    let enabled = report["operationEnabled"].as_bool().unwrap_or(false);
    let faults_raw = report["faultsRaw"].as_u64().unwrap_or(0) as u32;
    let calibrating = report["calibrating"].as_bool().unwrap_or(false);
    let calibrated = report["calibrated"].as_bool().unwrap_or(false);

    let state_badge = if faults_raw != 0 {
        p.red("故障锁存 (FAULT)")
    } else if calibrating {
        p.yellow(&format!(
            "校准中 ({:.1}%)",
            report["calibrationProgress"].as_f64().unwrap_or(0.0) * 100.0
        ))
    } else if enabled {
        p.green("已使能 (ENABLED)")
    } else if calibrated {
        p.cyan("已就绪 · 失能 (READY)")
    } else {
        p.yellow("已连接 · 未校准")
    };

    let fault_text = if faults_raw == 0 {
        p.green("0x00000000 (无故障)")
    } else {
        let summary = crate::diagnostics::split(&crate::diagnostics::drive_fault(faults_raw))
            .0
            .to_owned();
        p.red(&format!("0x{faults_raw:08X} ({summary})"))
    };

    let modes = report["supportedModes"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", ")
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "—".into());

    let mut pairs = vec![
        ("连接会话", value["source"].as_str().unwrap_or("—").to_owned()),
        ("运行状态", state_badge),
        (
            "固件 Build ID",
            value["firmwareBuildId"].as_str().unwrap_or("—").to_owned(),
        ),
        (
            "CiA-402 状态字",
            format!(
                "{} (模式码 {})",
                report["statusword"].as_str().unwrap_or("—"),
                fmt_num(&report["modeCode"], 0)
            ),
        ),
        ("故障状态", fault_text),
        ("支持模式", modes),
        (
            "附加能力",
            format!(
                "无感={} | MIDI={}",
                if value["sensorlessSupported"].as_bool().unwrap_or(false) { "支持" } else { "关闭" },
                if value["soundSupported"].as_bool().unwrap_or(false) { "支持" } else { "关闭" }
            ),
        ),
    ];
    if let Some(timing) = value["diagnostics"]["focTiming"].as_object() {
        pairs.push((
            "FOC 中断耗时",
            format!(
                "当前 {:.2} us / 峰值 {:.2} us / 预算 {:.1} us (超时 {} 次)",
                timing.get("latestUs").and_then(Value::as_f64).unwrap_or(0.0),
                timing.get("maximumUs").and_then(Value::as_f64).unwrap_or(0.0),
                timing.get("budgetUs").and_then(Value::as_f64).unwrap_or(0.0),
                timing.get("overruns").and_then(Value::as_u64).unwrap_or(0)
            ),
        ));
    }
    out.push_str(&render_kv(p, &pairs));

    let tel = &value["telemetry"];
    if tel.is_object() {
        out.push_str("\n\n");
        out.push_str(&section_title(p, "实时遥测采样"));
        out.push('\n');
        let rows = vec![
            vec![
                "母线电压".into(),
                fmt_fixed(&tel["busV"], 3, "V"),
                "q 轴电流 Iq".into(),
                fmt_fixed(&tel["iqA"], 3, "A"),
            ],
            vec![
                "当前转速".into(),
                format!(
                    "{} ({})",
                    fmt_fixed(&tel["speedRpm"], 2, "rpm"),
                    fmt_fixed(&tel["speedRadS"], 3, "rad/s")
                ),
                "负载 / 电磁力矩".into(),
                format!(
                    "{} / {}",
                    fmt_fixed(&tel["loadTorqueNm"], 3, "N*m"),
                    fmt_fixed(&tel["electromagneticTorqueNm"], 3, "N*m")
                ),
            ],
            vec![
                "电机 / 输出轴位置".into(),
                format!(
                    "{} / {}",
                    fmt_fixed(&tel["motorPositionRad"], 4, "rad"),
                    fmt_fixed(&tel["outputPositionRad"], 4, "rad")
                ),
                "逆变器 / 电机温度".into(),
                format!(
                    "{} / {}",
                    fmt_fixed(&tel["inverterTemperatureC"], 1, "°C"),
                    fmt_fixed(&tel["motorTemperatureC"], 1, "°C")
                ),
            ],
        ];
        out.push_str(&render_table(
            p,
            &["指标", "当前读数", "指标", "当前读数"],
            &rows,
            &[false, true, false, true],
        ));
    }
    out
}

fn render_rtlink_params(p: Palette, value: &Value) -> String {
    let mut out = format!("{}\n", section_title(p, "设备在线参数"));
    let mut meta = Vec::new();
    if let Some(src) = value["source"].as_str() {
        meta.push(("连接会话", src.to_owned()));
    }
    if let Some(status) = value["status"].as_str() {
        let label = match status {
            "applied_and_saved" => p.green("已写入 RAM 并保存至 Flash"),
            "applied" => p.cyan("已写入 RAM (未保存至 Flash)"),
            "saved" => p.green("已保存至 Flash"),
            "restored_saved" => p.cyan("已从 Flash 恢复"),
            "restored_defaults" => p.yellow("已恢复固件默认值"),
            "exported" => p.green("已导出参数预设文件"),
            other => other.to_owned(),
        };
        meta.push(("操作结果", label));
    }
    if !value["revision"].is_null() {
        let dirty = value["dirty"].as_bool().unwrap_or(false);
        meta.push((
            "参数版本",
            format!(
                "rev {} {}",
                fmt_num(&value["revision"], 0),
                if dirty {
                    p.yellow("(存在未保存 RAM 修改)")
                } else {
                    p.green("(与 Flash 一致)")
                }
            ),
        ));
    }
    if let Some(usage) = value["flashUsage"].as_object() {
        meta.push((
            "Flash 占用",
            format!(
                "有效 {} B / 已用 {} B / 容量 {} B",
                usage.get("written_bytes").and_then(Value::as_u64).unwrap_or(0),
                usage.get("occupied_bytes").and_then(Value::as_u64).unwrap_or(0),
                usage.get("capacity_bytes").and_then(Value::as_u64).unwrap_or(0)
            ),
        ));
    }
    if let Some(output) = value["output"].as_str() {
        meta.push(("输出文件", output.to_owned()));
    }
    if !value["count"].is_null() {
        meta.push(("参数数量", fmt_num(&value["count"], 0)));
    }
    if !meta.is_empty() {
        out.push_str(&render_kv(p, &meta));
    }

    if let Some(params) = value["parameters"].as_array() {
        out.push('\n');
        let rows: Vec<Vec<String>> = params
            .iter()
            .map(|item| {
                let id = match item["instance"].as_u64().unwrap_or(0) {
                    0 => item["id"].as_str().unwrap_or("—").to_owned(),
                    inst => format!("{}:{inst}", item["id"].as_str().unwrap_or("—")),
                };
                let unit = item["unit"].as_str().unwrap_or("");
                let fmt_v = |v: &Value| {
                    let s = fmt_num(v, 4);
                    if unit.is_empty() || s == "—" {
                        s
                    } else {
                        format!("{s} {unit}")
                    }
                };
                let modified = item["modifiedFromSaved"].as_bool().unwrap_or(false);
                let val_str = if modified {
                    p.yellow(&format!("* {}", fmt_v(&item["value"])))
                } else {
                    fmt_v(&item["value"])
                };
                let range = if item["type"].as_str() == Some("bool") {
                    "bool".into()
                } else {
                    format!(
                        "[{}, {}]",
                        fmt_num(&item["minimum"], 3),
                        fmt_num(&item["maximum"], 3)
                    )
                };
                let mut flags = Vec::new();
                if item["readOnly"].as_bool().unwrap_or(false) {
                    flags.push("只读");
                } else if item["disabledOnly"].as_bool().unwrap_or(false) {
                    flags.push("失能可改");
                } else {
                    flags.push("在线可改");
                }
                if item["calibrationResult"].as_bool().unwrap_or(false) {
                    flags.push("校准值");
                }
                vec![
                    id,
                    item["group"].as_str().unwrap_or("—").to_owned(),
                    item["name"].as_str().unwrap_or("—").to_owned(),
                    val_str,
                    fmt_v(&item["saved"]),
                    fmt_v(&item["default"]),
                    truncate_cell(&range, 24),
                    flags.join("·"),
                ]
            })
            .collect();
        out.push_str(&render_table(
            p,
            &["ID", "参数组", "名称", "当前值 (RAM)", "保存值 (Flash)", "默认值", "允许范围", "属性"],
            &rows,
            &[false, false, false, true, true, true, false, false],
        ));
    }
    out
}

fn render_sample_or_waveform(p: Palette, value: &Value) -> String {
    let status = value["status"].as_str().unwrap_or("completed");
    let title = if status == "captured" {
        "实时波形采样统计 (rtlink sample)"
    } else {
        "控制激励与采样结果 (rtlink control)"
    };
    let mut out = format!("{}\n", section_title(p, title));
    let badge = match status {
        "captured" | "completed" => p.green(status),
        "guard_stopped" => p.red("安全护栏触发停机 (guard_stopped)"),
        other => p.cyan(other),
    };
    let summary = &value["summary"];
    let mut pairs = vec![("执行状态", badge)];
    if let Some(src) = value["source"].as_str() {
        pairs.push(("连接会话", src.to_owned()));
    }
    if let Some(mode) = value["mode"].as_str() {
        pairs.push(("控制模式", mode.to_owned()));
    }
    if !value["requestedHz"].is_null() {
        pairs.push((
            "采样频率",
            format!(
                "请求 {} Hz / 实际 {:.1} Hz (HSS={})",
                fmt_num(&value["requestedHz"], 0),
                value["actualHz"].as_f64().unwrap_or(0.0),
                value["highSpeed"].as_bool().unwrap_or(false)
            ),
        ));
    } else if !value["hssHz"].is_null() {
        pairs.push(("HSS 采样率", format!("{} Hz", fmt_num(&value["hssHz"], 0))));
    }
    if summary.is_object() {
        pairs.push((
            "样本统计",
            format!(
                "{} 点 (时长 {:.3} s)",
                fmt_num(&summary["sampleCount"], 0),
                summary["durationS"].as_f64().unwrap_or(0.0)
            ),
        ));
    }
    if let Some(reason) = value["guardTripped"].as_str() {
        pairs.push(("护栏原因", p.red(reason)));
    }
    if let Some(csv) = value["csv"].as_str() {
        pairs.push(("CSV 导出", csv.to_owned()));
    }
    out.push_str(&render_kv(p, &pairs));

    if summary.is_object() {
        let channels = [
            ("busV", "母线电压", "V"),
            ("iqA", "q 轴电流 Iq", "A"),
            ("speedRadS", "输出轴转速", "rad/s"),
            ("loadTorqueNm", "负载力矩", "N*m"),
            ("electromagneticTorqueNm", "电磁力矩", "N*m"),
            ("commandTorqueNm", "力矩指令", "N*m"),
        ];
        let mut rows = Vec::new();
        for (key, label, unit) in channels {
            let ch = &summary[key];
            if ch.is_object() && ch["count"].as_u64().unwrap_or(0) > 0 {
                rows.push(vec![
                    label.to_owned(),
                    fmt_fixed(&ch["mean"], 4, unit),
                    fmt_fixed(&ch["rms"], 4, unit),
                    fmt_fixed(&ch["min"], 4, unit),
                    fmt_fixed(&ch["max"], 4, unit),
                    fmt_fixed(&ch["peakToPeak"], 4, unit),
                ]);
            }
        }
        if let Some(watches) = value["watchSummary"].as_object() {
            for (name, ch) in watches {
                if ch.is_object() && ch["count"].as_u64().unwrap_or(0) > 0 {
                    rows.push(vec![
                        format!("watch:{name}"),
                        fmt_fixed(&ch["mean"], 4, ""),
                        fmt_fixed(&ch["rms"], 4, ""),
                        fmt_fixed(&ch["min"], 4, ""),
                        fmt_fixed(&ch["max"], 4, ""),
                        fmt_fixed(&ch["peakToPeak"], 4, ""),
                    ]);
                }
            }
        }
        if !rows.is_empty() {
            out.push_str("\n\n");
            out.push_str(&render_table(
                p,
                &["通道", "平均值", "有效值", "最小值", "最大值", "峰峰值"],
                &rows,
                &[false, true, true, true, true, true],
            ));
        }
    }
    out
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
        .filter(|i| i["level"].as_str() == Some("pending") || i["level"].as_str() == Some("warning"))
        .count();

    let status_text = if supported && firmware_ready && err_count == 0 {
        p.green("校验通过 · 可生成并编译固件")
    } else if source_ready && err_count == 0 {
        p.yellow("源码就绪 · 部分项待完善")
    } else {
        p.red("存在阻塞配置项")
    };

    let mut out = format!("{}\n", section_title(p, "工程配置校验报告 (rtcode inspect)"));
    let mut pairs = vec![("校验状态", status_text)];
    if let Some(name) = value["projectName"].as_str().or_else(|| value["name"].as_str()) {
        pairs.push(("工程名称", name.to_owned()));
    }
    if let Some(mcu) = value["mcu"].as_str().or_else(|| value.pointer("/target/mcu").and_then(Value::as_str)) {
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
                    .unwrap_or("—")
                    .to_owned();
                let title = item["title"]
                    .as_str()
                    .or_else(|| item["code"].as_str())
                    .unwrap_or("配置检查")
                    .to_owned();
                let msg = item["message"].as_str().unwrap_or("").to_owned();
                vec![lvl, module, truncate_cell(&title, 26), truncate_cell(&msg, 64)]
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
        let cap = flash.get("capacityBytes").and_then(Value::as_u64).unwrap_or(0);
        let pct = if cap > 0 { used as f64 * 100.0 / cap as f64 } else { 0.0 };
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
                    .unwrap_or_else(|| "—".into());
                vec![
                    a["kind"].as_str().unwrap_or("file").to_owned(),
                    size,
                    a["path"].as_str().unwrap_or("—").to_owned(),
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

fn render_rtscope_analysis(p: Palette, value: &Value) -> String {
    let is_analyze = value.get("windowSamples").is_some();
    let title = if is_analyze {
        "波形窗口与频谱分析 (rtscope analyze)"
    } else {
        "波形数据概览 (rtscope inspect)"
    };
    let mut out = format!("{}\n", section_title(p, title));
    let mut pairs = vec![(
        "数据文件",
        value["input"].as_str().unwrap_or("—").to_owned(),
    )];
    if is_analyze {
        pairs.push((
            "分析时间窗",
            format!(
                "{:.4} s ~ {:.4} s ({} 点 @ {:.1} Hz)",
                value["windowStartS"].as_f64().unwrap_or(0.0),
                value["windowEndS"].as_f64().unwrap_or(0.0),
                fmt_num(&value["windowSamples"], 0),
                value["rateHz"].as_f64().unwrap_or(0.0)
            ),
        ));
    } else {
        pairs.push((
            "采样总览",
            format!(
                "{} 行 | 时长 {:.4} s ({:.4} s ~ {:.4} s) | 采样率 {:.1} Hz",
                fmt_num(&value["rows"], 0),
                value["durationS"].as_f64().unwrap_or(0.0),
                value["timeStartS"].as_f64().unwrap_or(0.0),
                value["timeEndS"].as_f64().unwrap_or(0.0),
                value["estimatedRateHz"].as_f64().unwrap_or(0.0)
            ),
        ));
    }
    out.push_str(&render_kv(p, &pairs));

    if let Some(channels) = value["channels"].as_object()
        && !channels.is_empty()
    {
        out.push_str("\n\n");
        out.push_str(&section_title(p, "通道统计表"));
        out.push('\n');
        let mut rows = Vec::new();
        let mut fft_sections = Vec::new();
        for (name, stats) in channels {
            let unit = stats["unit"].as_str().unwrap_or("");
            rows.push(vec![
                name.clone(),
                fmt_fixed(&stats["mean"], 4, unit),
                fmt_fixed(&stats["rms"], 4, unit),
                fmt_fixed(&stats["min"], 4, unit),
                fmt_fixed(&stats["max"], 4, unit),
                fmt_fixed(&stats["peakToPeak"], 4, unit),
            ]);
            if let Some(peaks) = stats["fftPeaks"].as_array()
                && !peaks.is_empty()
            {
                let peak_rows: Vec<Vec<String>> = peaks
                    .iter()
                    .enumerate()
                    .map(|(i, pk)| {
                        let freq_val = if !pk["freqHz"].is_null() {
                            &pk["freqHz"]
                        } else {
                            &pk["frequencyHz"]
                        };
                        vec![
                            format!("#{}", i + 1),
                            fmt_fixed(freq_val, 2, "Hz"),
                            fmt_fixed(&pk["amplitude"], 5, unit),
                            fmt_fixed(&pk["amplitudeDb"], 2, "dB"),
                        ]
                    })
                    .collect();
                fft_sections.push((name.clone(), peak_rows));
            }
        }
        out.push_str(&render_table(
            p,
            &["通道", "平均值", "有效值", "最小值", "最大值", "峰峰值"],
            &rows,
            &[false, true, true, true, true, true],
        ));
        for (ch_name, peak_rows) in fft_sections {
            out.push_str("\n\n");
            out.push_str(&section_title(p, &format!("FFT 主频峰值 · {ch_name}")));
            out.push('\n');
            out.push_str(&render_table(
                p,
                &["阶次", "频率", "幅值", "幅值 (dB)"],
                &peak_rows,
                &[false, true, true, true],
            ));
        }
    }

    if let Some(tracking) = value.get("tracking").filter(|t| t.is_object()) {
        out.push_str("\n\n");
        out.push_str(&section_title(p, "指令跟踪误差分析"));
        out.push('\n');
        let mut t_pairs = vec![
            ("均方根误差 (RMSE)", fmt_num(&tracking["rmse"], 5)),
            ("最大绝对误差", fmt_num(&tracking["maxAbsError"], 5)),
            ("P95 绝对误差", fmt_num(&tracking["p95AbsError"], 5)),
            (
                "平均偏差",
                fmt_num(
                    if !tracking["meanError"].is_null() {
                        &tracking["meanError"]
                    } else {
                        &tracking["meanBias"]
                    },
                    5,
                ),
            ),
        ];
        if !tracking["gainRatio"].is_null() {
            t_pairs.push((
                "幅值增益比",
                format!(
                    "{} ({} dB)",
                    fmt_num(&tracking["gainRatio"], 4),
                    fmt_num(&tracking["gainDb"], 2)
                ),
            ));
        }
        if !tracking["phaseLagDeg"].is_null() {
            t_pairs.push((
                "相位滞后 / 延迟",
                format!(
                    "{} deg ({} ms)",
                    fmt_num(&tracking["phaseLagDeg"], 2),
                    fmt_num(&tracking["lagMs"], 3)
                ),
            ));
        }
        out.push_str(&render_kv(p, &t_pairs));
    }
    out
}

fn render_array_of_objects(p: Palette, arr: &[Value]) -> Option<String> {
    if arr.is_empty() {
        return Some(p.dim("  (空列表)"));
    }
    if !arr.iter().all(Value::is_object) {
        return None;
    }
    let mut keys: Vec<String> = Vec::new();
    for item in arr.iter().take(20) {
        if let Some(obj) = item.as_object() {
            for (k, v) in obj {
                if !matches!(v, Value::Object(_) | Value::Array(_))
                    && !keys.contains(k)
                    && keys.len() < 8
                {
                    keys.push(k.clone());
                }
            }
        }
    }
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
                .map(|k| truncate_cell(&fmt_num(&item[k], 4), 48))
                .collect()
        })
        .collect();
    Some(render_table(p, &header_refs, &rows, &right_align))
}

fn render_generic(p: Palette, value: &Value) -> String {
    match value {
        Value::Array(arr) => {
            if let Some(table) = render_array_of_objects(p, arr) {
                return table;
            }
            arr.iter()
                .map(|v| format!("  • {}", fmt_num(v, 4)))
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
                        if arr.iter().all(|x| !x.is_object() && !x.is_array()) && arr.len() <= 12 =>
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
                match v {
                    Value::Array(arr) => {
                        if let Some(table) = render_array_of_objects(p, arr) {
                            block.push_str(&table);
                        } else {
                            block.push_str(&render_generic(p, v));
                        }
                    }
                    _ => block.push_str(&render_generic(p, v)),
                }
                sections.push(block);
            }
            sections.join("\n\n")
        }
        other => fmt_num(other, 4),
    }
}

pub fn render_cli_output(tool: &str, value: &Value, palette: Palette) -> String {
    if value["ok"] == Value::Bool(false) && value.get("error").is_some() {
        return render_error(palette, value);
    }
    if value.get("commands").is_some_and(Value::is_array) && value.get("tool").is_some() {
        return render_schema(palette, value);
    }
    if value.get("version").is_some()
        && value.get("tool").is_some()
        && value.as_object().is_some_and(|m| m.len() == 2)
    {
        return format!(
            "{} v{}",
            palette.cyan(value["tool"].as_str().unwrap_or(tool)),
            value["version"].as_str().unwrap_or("")
        );
    }
    if value.get("telemetry").is_some_and(Value::is_object)
        && value.get("diagnostics").is_some_and(Value::is_object)
    {
        return render_rtlink_status(palette, value);
    }
    if value.get("parameters").is_some_and(Value::is_array)
        || matches!(
            value["status"].as_str(),
            Some("saved" | "restored_saved" | "restored_defaults" | "exported")
        )
    {
        return render_rtlink_params(palette, value);
    }
    if value.get("summary").is_some_and(Value::is_object)
        && (value.get("requestedHz").is_some()
            || value.get("hssHz").is_some()
            || value.get("mode").is_some())
    {
        return render_sample_or_waveform(palette, value);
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
    if value.get("channels").is_some_and(Value::is_object)
        && (value.get("estimatedRateHz").is_some() || value.get("windowSamples").is_some())
    {
        return render_rtscope_analysis(palette, value);
    }
    let mut header = format!("{}\n", section_title(palette, tool));
    header.push_str(&render_generic(palette, value));
    header.trim_end().to_owned()
}
