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
        out.push_str(&p.dim(crate::tr("(none)", "(无记录)")));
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

fn render_kv(p: Palette, pairs: &[(&str, String)]) -> String {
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

fn section_title(p: Palette, title: &str) -> String {
    format!("{} {}", p.cyan(">"), p.bold(title))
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

fn render_error(p: Palette, value: &Value) -> String {
    use crate::tr;
    let err = value["error"].as_str().unwrap_or(tr("Operation failed", "操作失败"));
    let mut out = format!("{} {}\n", p.red(tr("[ERROR]", "[错误]")), p.bold(err));
    if let Some(details) = value.get("details") {
        if let Some(segments) = details["segments"].as_array() {
            out.push('\n');
            let rows: Vec<Vec<String>> = segments
                .iter()
                .map(|seg| {
                    let ok = seg["matched"].as_bool().unwrap_or(false);
                    vec![
                        seg["address"].as_str().unwrap_or("-").to_owned(),
                        fmt_bytes(seg["bytes"].as_u64().unwrap_or(0)),
                        if ok {
                            p.green(tr("MATCH", "一致"))
                        } else {
                            p.red(tr("MISMATCH", "不一致"))
                        },
                        seg["firstMismatchAddress"]
                            .as_str()
                            .map(|addr| {
                                if crate::is_zh() {
                                    format!(
                                        "{} (期望 {}, 实际 {})",
                                        addr,
                                        seg["expectedByte"].as_str().unwrap_or("?"),
                                        seg["actualByte"].as_str().unwrap_or("?")
                                    )
                                } else {
                                    format!(
                                        "{} (expected {}, actual {})",
                                        addr,
                                        seg["expectedByte"].as_str().unwrap_or("?"),
                                        seg["actualByte"].as_str().unwrap_or("?")
                                    )
                                }
                            })
                            .unwrap_or_else(|| "-".into()),
                    ]
                })
                .collect();
            out.push_str(&render_table(
                p,
                &[
                    tr("Address", "段起始地址"),
                    tr("Size", "大小"),
                    tr("Verify", "校验结果"),
                    tr("First Diff", "首处差异"),
                ],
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
    use crate::tr;
    let tool = value["tool"].as_str().unwrap_or("rtlink");
    let version = value["version"].as_str().unwrap_or("");
    let desc = value["description"].as_str().unwrap_or("");
    let mut out = format!(
        "{}\n  {}\n",
        p.cyan(&format!("{tool} v{version}")),
        desc
    );

    if let Some(flags) = value["globalFlags"].as_array()
        && !flags.is_empty()
    {
        out.push('\n');
        out.push_str(&section_title(p, tr("Global Options", "全局选项")));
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
        out.push_str(&section_title(p, tr("Connection Options", "连接参数")));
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
        out.push_str(&section_title(p, tr("Commands", "可用命令")));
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
                format!("{} {}", p.bold(name), p.dim(&truncate_cell(&args, 42)))
            };
            rows.push(vec![
                title,
                truncate_cell(cmd["description"].as_str().unwrap_or(""), 72),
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
                        format!("  {name} {}", p.blue(sub_name))
                    } else {
                        format!(
                            "  {name} {} {}",
                            p.blue(sub_name),
                            p.dim(&truncate_cell(&sub_args, 36))
                        )
                    };
                    rows.push(vec![
                        label,
                        truncate_cell(sub["description"].as_str().unwrap_or(""), 72),
                    ]);
                }
            }
        }
        out.push_str(&render_table(
            p,
            &[tr("Command", "命令"), tr("Description", "说明")],
            &rows,
            &[false, false],
        ));
        out.push('\n');
    }

    if let Some(examples) = value["examples"].as_array()
        && !examples.is_empty()
    {
        out.push('\n');
        out.push_str(&section_title(p, tr("Examples", "示例")));
        out.push('\n');
        for ex in examples.iter().filter_map(Value::as_str) {
            out.push_str(&format!("  $ {}\n", p.blue(ex)));
        }
    }
    out.trim_end().to_owned()
}

fn render_pdo_snapshot(p: Palette, value: &Value) -> String {
    use crate::tr;
    let profile = value["profile"].as_str().unwrap_or("adhoc");
    let count = fmt_num(&value["count"], 0);
    let title = if crate::is_zh() {
        format!("TxPDO 过程数据快照 ({profile}, {count} 项)")
    } else {
        format!("TxPDO Snapshot ({profile}, {count} items)")
    };
    let mut out = format!("{}\n", section_title(p, &title));
    if let Some(items) = value["txpdo"].as_array() {
        let rows: Vec<Vec<String>> = items
            .iter()
            .map(|item| {
                let unit = item["unit"].as_str().unwrap_or("");
                let val = fmt_num(&item["value"], 4);
                let val_with_unit = if unit.is_empty() || val == "-" {
                    val
                } else {
                    format!("{val} {unit}")
                };
                let note = item["enumLabel"]
                    .as_str()
                    .map(|s| p.cyan(s))
                    .unwrap_or_else(|| item["type"].as_str().unwrap_or("-").to_owned());
                vec![
                    item["id"].as_str().unwrap_or("-").to_owned(),
                    item["group"].as_str().unwrap_or("-").to_owned(),
                    item["name"].as_str().unwrap_or("-").to_owned(),
                    item["binding"].as_str().unwrap_or("-").to_owned(),
                    p.bold(&val_with_unit),
                    note,
                ]
            })
            .collect();
        out.push_str(&render_table(
            p,
            &[
                "ID",
                tr("Group", "分组"),
                tr("Name", "名称"),
                tr("Binding", "绑定"),
                tr("Value", "当前值"),
                tr("Type/State", "状态/类型"),
            ],
            &rows,
            &[false, false, false, false, true, false],
        ));
    }
    out
}

fn render_pdo_map(p: Palette, value: &Value) -> String {
    use crate::tr;
    let profile = value["profile"].as_str().unwrap_or("default");
    let title = if crate::is_zh() {
        format!(
            "PDO 映射定义 ({profile}, 默认 {} Hz, 模式 {})",
            fmt_num(&value["defaultHz"], 0),
            value["mode"].as_str().unwrap_or("hss")
        )
    } else {
        format!(
            "PDO Mapping ({profile}, default {} Hz, mode {})",
            fmt_num(&value["defaultHz"], 0),
            value["mode"].as_str().unwrap_or("hss")
        )
    };
    let mut out = format!("{}\n", section_title(p, &title));
    let fmt_list = |items: &[Value]| -> String {
        let rows: Vec<Vec<String>> = items
            .iter()
            .map(|item| {
                vec![
                    item["id"].as_str().unwrap_or("-").to_owned(),
                    item["group"].as_str().unwrap_or("-").to_owned(),
                    item["name"].as_str().unwrap_or("-").to_owned(),
                    item["type"].as_str().unwrap_or("-").to_owned(),
                    item["jlink"].as_str().unwrap_or("-").to_owned(),
                    item["bus"].as_str().unwrap_or("-").to_owned(),
                    fmt_num(&item["hz"], 0),
                ]
            })
            .collect();
        render_table(
            p,
            &[
                "ID",
                tr("Group", "分组"),
                tr("Name", "名称"),
                tr("Type", "类型"),
                tr("J-Link Binding", "J-Link 绑定"),
                tr("Bus Index", "总线索引"),
                "Hz",
            ],
            &rows,
            &[false, false, false, false, false, false, true],
        )
    };
    if let Some(tx) = value["txpdo"].as_array() {
        out.push('\n');
        out.push_str(&section_title(
            p,
            tr("TxPDO (Device -> Host)", "TxPDO (设备 -> 主机)"),
        ));
        out.push('\n');
        out.push_str(&fmt_list(tx));
    }
    if let Some(rx) = value["rxpdo"].as_array()
        && !rx.is_empty()
    {
        out.push_str("\n\n");
        out.push_str(&section_title(
            p,
            tr("RxPDO (Host -> Device)", "RxPDO (主机 -> 设备)"),
        ));
        out.push('\n');
        out.push_str(&fmt_list(rx));
    }
    out
}

fn render_sdo_objects(p: Palette, value: &Value) -> String {
    use crate::tr;
    let profile = value["profile"].as_str().unwrap_or("adhoc");
    let title = if crate::is_zh() {
        format!("SDO 对象字典 ({profile})")
    } else {
        format!("SDO Dictionary ({profile})")
    };
    let mut out = format!("{}\n", section_title(p, &title));
    let mut meta = Vec::new();
    if let Some(status) = value["status"].as_str() {
        let label = match status {
            "applied" => p.green(tr("Applied to target device", "已写入目标设备")),
            "exported" => p.green(tr("Exported SDO preset file", "已导出 SDO 预设文件")),
            other => p.cyan(other),
        };
        meta.push((tr("Status", "状态"), label));
    }
    if let Some(output) = value["output"].as_str() {
        meta.push((tr("Output File", "输出文件"), output.to_owned()));
    }
    if !value["count"].is_null() {
        meta.push((tr("Count", "对象数量"), fmt_num(&value["count"], 0)));
    } else if !value["appliedCount"].is_null() {
        meta.push((tr("Applied", "写入数量"), fmt_num(&value["appliedCount"], 0)));
    }
    if !meta.is_empty() {
        out.push_str(&render_kv(p, &meta));
    }

    let list = value["sdo"]
        .as_array()
        .or_else(|| value["applied"].as_array());
    if let Some(params) = list {
        if !meta.is_empty() {
            out.push_str("\n\n");
        }
        let rows: Vec<Vec<String>> = params
            .iter()
            .map(|item| {
                let unit = item["unit"].as_str().unwrap_or("");
                let val = fmt_num(&item["value"], 4);
                let val_str = if unit.is_empty() || val == "-" {
                    val
                } else {
                    format!("{val} {unit}")
                };
                let val_display = if let Some(lbl) = item["enumLabel"].as_str() {
                    format!("{val_str} ({lbl})")
                } else {
                    val_str
                };
                let range = if item["min"].is_null() && item["max"].is_null() {
                    "-".into()
                } else {
                    format!("[{}, {}]", fmt_num(&item["min"], 3), fmt_num(&item["max"], 3))
                };
                let rw = if item["writable"].as_bool().unwrap_or(true) {
                    p.green(tr("RW", "读写"))
                } else {
                    p.dim(tr("RO", "只读"))
                };
                vec![
                    item["id"].as_str().unwrap_or("-").to_owned(),
                    item["group"].as_str().unwrap_or("-").to_owned(),
                    item["name"].as_str().unwrap_or("-").to_owned(),
                    item["binding"].as_str().unwrap_or("-").to_owned(),
                    p.bold(&val_display),
                    item["type"].as_str().unwrap_or("-").to_owned(),
                    truncate_cell(&range, 24),
                    rw,
                ]
            })
            .collect();
        out.push_str(&render_table(
            p,
            &[
                "ID",
                tr("Group", "分组"),
                tr("Name", "名称"),
                tr("Binding", "绑定"),
                tr("Value", "当前值"),
                tr("Type", "类型"),
                tr("Range", "范围"),
                tr("Access", "权限"),
            ],
            &rows,
            &[false, false, false, false, true, false, false, false],
        ));
    }
    out
}

fn render_communication_capture(p: Palette, value: &Value) -> String {
    use crate::tr;
    let mode_label = value["communicationMode"].as_str().unwrap_or(tr("capture", "采样"));
    let title = if crate::is_zh() {
        format!("实时采样 ({mode_label})")
    } else {
        format!("Live Capture ({mode_label})")
    };
    let mut out = format!("{}\n", section_title(p, &title));
    let mut pairs = vec![
        (
            tr("Target", "目标设备"),
            format!(
                "{} ({}, probe {})",
                value["device"].as_str().unwrap_or("-"),
                value["interface"].as_str().unwrap_or("SWD"),
                fmt_num(&value["probe"], 0)
            ),
        ),
        (
            tr("Frames & Rate", "帧数与速率"),
            if crate::is_zh() {
                format!(
                    "{} 帧 @ {:.1} Hz ({} B)",
                    fmt_num(&value["frames"], 0),
                    value["actualHz"].as_f64().unwrap_or(0.0),
                    fmt_num(&value["receivedBytes"], 0)
                )
            } else {
                format!(
                    "{} frames @ {:.1} Hz ({} B)",
                    fmt_num(&value["frames"], 0),
                    value["actualHz"].as_f64().unwrap_or(0.0),
                    fmt_num(&value["receivedBytes"], 0)
                )
            },
        ),
    ];
    if let Some(note) = value["fallbackNote"].as_str() {
        pairs.push((tr("Fallback", "通信回退"), p.yellow(note)));
    }
    if let Some(ch_name) = value["rttChannelName"].as_str() {
        pairs.push((tr("RTT Channel", "RTT 通道"), ch_name.to_owned()));
    }
    if let Some(csv) = value["csv"].as_str() {
        pairs.push((tr("CSV Output", "CSV 输出"), csv.to_owned()));
    }
    out.push_str(&render_kv(p, &pairs));
    if let Some(channels) = value["channels"].as_object()
        && !channels.is_empty()
    {
        out.push_str("\n\n");
        let rows: Vec<Vec<String>> = channels
            .iter()
            .map(|(name, st)| {
                vec![
                    name.clone(),
                    fmt_num(&st["count"], 0),
                    fmt_num(&st["latest"], 4),
                    fmt_num(&st["mean"], 4),
                    fmt_num(&st["max"], 4),
                    fmt_num(&st["min"], 4),
                    fmt_num(&st["rms"], 4),
                    fmt_num(&st["peakToPeak"], 4),
                ]
            })
            .collect();
        out.push_str(&render_table(
            p,
            &[
                tr("Channel", "变量"),
                tr("Count", "点数"),
                tr("Latest", "最新"),
                tr("Mean", "平均值"),
                tr("Max", "最大值"),
                tr("Min", "最小值"),
                tr("RMS", "有效值"),
                tr("Peak-to-Peak", "峰峰值"),
            ],
            &rows,
            &[false, true, true, true, true, true, true, true],
        ));
    }
    out
}

fn render_stream_completed(p: Palette, value: &Value) -> String {
    use crate::tr;
    let mut out = format!(
        "{}\n",
        section_title(
            p,
            tr(
                "PDO Cyclic Process Data Exchange (rtlink pdo)",
                "PDO 周期过程数据交换 (rtlink pdo)"
            )
        )
    );
    let mut pairs = vec![
        (
            tr("Duration & Rows", "时长与行数"),
            if crate::is_zh() {
                format!(
                    "{:.3} s / {} 行 ({})",
                    value["elapsedS"].as_f64().unwrap_or(0.0),
                    fmt_num(&value["timelineRows"], 0),
                    if value["holdValues"].as_bool().unwrap_or(false) {
                        "保持填充"
                    } else {
                        "稀疏对齐"
                    }
                )
            } else {
                format!(
                    "{:.3} s / {} rows ({})",
                    value["elapsedS"].as_f64().unwrap_or(0.0),
                    fmt_num(&value["timelineRows"], 0),
                    if value["holdValues"].as_bool().unwrap_or(false) {
                        "sample-and-hold"
                    } else {
                        "sparse"
                    }
                )
            },
        ),
        (
            tr("PDO Channels", "PDO 通道"),
            if crate::is_zh() {
                format!(
                    "TxPDO {} 个 + RxPDO {} 个",
                    fmt_num(&value["rxChannels"], 0),
                    fmt_num(&value["txChannels"], 0)
                )
            } else {
                format!(
                    "TxPDO {} + RxPDO {}",
                    fmt_num(&value["rxChannels"], 0),
                    fmt_num(&value["txChannels"], 0)
                )
            },
        ),
    ];
    if let Some(csv) = value["csv"].as_str() {
        pairs.push((tr("CSV Output", "CSV 输出"), csv.to_owned()));
    }
    if let Some(udp) = value["udp"].as_str() {
        pairs.push((tr("UDP Target", "UDP 转发"), udp.to_owned()));
    }
    out.push_str(&render_kv(p, &pairs));
    if let Some(channels) = value["channels"].as_object()
        && !channels.is_empty()
    {
        out.push_str("\n\n");
        let rows: Vec<Vec<String>> = channels
            .iter()
            .map(|(name, st)| {
                let req = st["requestedHz"]
                    .as_f64()
                    .map(|v| format!("{v:.1}"))
                    .unwrap_or_else(|| "target".into());
                vec![
                    name.clone(),
                    if st["direction"].as_str() == Some("tx") {
                        "RxPDO".to_owned()
                    } else {
                        "TxPDO".to_owned()
                    },
                    st["mode"].as_str().unwrap_or("-").to_owned(),
                    req,
                    fmt_num(&st["actualHz"], 1),
                    fmt_num(&st["count"], 0),
                    fmt_num(&st["latest"], 4),
                    fmt_num(&st["mean"], 4),
                    fmt_num(&st["max"], 4),
                    fmt_num(&st["min"], 4),
                ]
            })
            .collect();
        out.push_str(&render_table(
            p,
            &[
                tr("Channel", "通道"),
                tr("Direction", "方向"),
                tr("Mode", "模式"),
                tr("Target Hz", "目标Hz"),
                tr("Actual Hz", "实测Hz"),
                tr("Frames", "帧数"),
                tr("Latest", "最新"),
                tr("Mean", "平均值"),
                tr("Max", "最大值"),
                tr("Min", "最小值"),
            ],
            &rows,
            &[
                false, false, false, true, true, true, true, true, true, true,
            ],
        ));
    }
    out
}

fn render_capabilities(p: Palette, value: &Value) -> String {
    use crate::tr;
    let mut out = format!(
        "{}\n",
        section_title(p, tr("Transport Capabilities", "通信驱动能力"))
    );
    if let Some(arr) = value["transports"].as_array() {
        let rows: Vec<Vec<String>> = arr
            .iter()
            .map(|item| {
                let avail = item["available"].as_bool().unwrap_or(false);
                let reason = item["reason"].as_str().unwrap_or("");
                vec![
                    p.bold(item["name"].as_str().unwrap_or("-")),
                    if avail {
                        p.green(tr("yes", "可用"))
                    } else {
                        p.dim(tr("no", "不可用"))
                    },
                    if reason.is_empty() {
                        "-".into()
                    } else {
                        reason.to_owned()
                    },
                ]
            })
            .collect();
        out.push_str(&render_table(
            p,
            &[
                tr("Name", "名称"),
                tr("Available", "状态"),
                tr("Note", "说明"),
            ],
            &rows,
            &[false, false, false],
        ));
    }
    let mut meta = Vec::new();
    if let Some(exe) = value["jlinkExecutable"].as_str() {
        meta.push((tr("J-Link CLI", "J-Link 工具"), exe.to_owned()));
    }
    if let Some(modes) = value["jlinkCommunicationModes"].as_array() {
        let joined = modes
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        meta.push((tr("J-Link Modes", "J-Link 采样模式"), joined));
    }
    if !meta.is_empty() {
        out.push_str("\n\n");
        out.push_str(&render_kv(p, &meta));
    }
    out
}

fn key_priority(key: &str) -> usize {
    match key {
        "name" => 0,
        "id" => 1,
        "position" => 2,
        "probe" => 3,
        "device" => 4,
        "owner" => 5,
        "channel" => 6,
        "index" => 7,
        "subindex" => 8,
        "address" => 9,
        "endAddress" => 10,
        "type" => 11,
        "bytes" => 12,
        "available" => 13,
        "matched" => 14,
        "stateName" => 15,
        "description" => 90,
        "reason" => 95,
        _ => 50,
    }
}

fn render_array_of_objects(p: Palette, arr: &[Value]) -> Option<String> {
    if arr.is_empty() {
        return Some(p.dim(crate::tr("  (empty)", "  (空)")));
    }
    if !arr.iter().all(Value::is_object) {
        return None;
    }
    let mut all_keys: Vec<String> = Vec::new();
    for item in arr.iter().take(20) {
        if let Some(obj) = item.as_object() {
            for (k, v) in obj {
                if !matches!(v, Value::Object(_) | Value::Array(_)) && !all_keys.contains(k) {
                    all_keys.push(k.clone());
                }
            }
        }
    }
    all_keys.sort_by(|a, b| key_priority(a).cmp(&key_priority(b)).then_with(|| a.cmp(b)));
    all_keys.truncate(8);
    let keys = all_keys;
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

fn render_generic(p: Palette, value: &Value) -> String {
    match value {
        Value::Array(arr) => {
            if let Some(table) = render_array_of_objects(p, arr) {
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
    if value.get("transports").is_some_and(Value::is_array)
        && value.get("jlinkCommunicationModes").is_some()
    {
        return render_capabilities(palette, value);
    }
    if value.get("txpdo").is_some_and(Value::is_array) && value.get("rxpdo").is_some_and(Value::is_array) {
        return render_pdo_map(palette, value);
    }
    if value.get("txpdo").is_some_and(Value::is_array) {
        return render_pdo_snapshot(palette, value);
    }
    if value.get("sdo").is_some_and(Value::is_array)
        || value.get("applied").is_some_and(Value::is_array)
        || (value.get("profile").is_some() && value["status"].as_str() == Some("exported"))
    {
        return render_sdo_objects(palette, value);
    }
    if value.get("status").and_then(Value::as_str) == Some("stream_completed") {
        return render_stream_completed(palette, value);
    }
    if value.get("communicationMode").is_some_and(Value::is_string)
        && value.get("channels").is_some_and(Value::is_object)
    {
        return render_communication_capture(palette, value);
    }
    let mut header = format!("{}\n", section_title(palette, tool));
    header.push_str(&render_generic(palette, value));
    header.trim_end().to_owned()
}
