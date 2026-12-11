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

fn fmt_fixed(v: &Value, decimals: usize, unit: &str) -> String {
    let Some(f) = v.as_f64().filter(|f| f.is_finite()) else {
        return "-".into();
    };
    if unit.is_empty() {
        format!("{f:.decimals$}")
    } else {
        format!("{f:.decimals$} {unit}")
    }
}

fn render_error(p: Palette, value: &Value) -> String {
    use crate::tr;
    let err = value["error"].as_str().unwrap_or(tr("Operation failed", "操作失败"));
    let mut out = format!("{} {}\n", p.red(tr("[ERROR]", "[错误]")), p.bold(err));
    if let Some(details) = value.get("details") {
        out.push('\n');
        out.push_str(&render_generic(p, details));
    }
    out.trim_end().to_owned()
}

fn render_schema(p: Palette, value: &Value) -> String {
    use crate::tr;
    let tool = value["tool"].as_str().unwrap_or("rtscope");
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

fn render_rtscope_analysis(p: Palette, value: &Value) -> String {
    use crate::tr;
    let is_analyze = value.get("windowSamples").is_some();
    let title = if is_analyze {
        tr(
            "Waveform Window & Spectrum Analysis (rtscope analyze)",
            "波形窗口与频谱分析 (rtscope analyze)",
        )
    } else {
        tr(
            "Waveform Dataset Overview (rtscope inspect)",
            "波形数据概览 (rtscope inspect)",
        )
    };
    let mut out = format!("{}\n", section_title(p, title));
    let mut pairs = vec![(
        tr("Input File", "数据文件"),
        value["input"].as_str().unwrap_or("-").to_owned(),
    )];
    if is_analyze {
        pairs.push((
            tr("Time Window", "分析时间窗"),
            if crate::is_zh() {
                format!(
                    "{:.4} s ~ {:.4} s ({} 点 @ {:.1} Hz)",
                    value["windowStartS"].as_f64().unwrap_or(0.0),
                    value["windowEndS"].as_f64().unwrap_or(0.0),
                    fmt_num(&value["windowSamples"], 0),
                    value["rateHz"].as_f64().unwrap_or(0.0)
                )
            } else {
                format!(
                    "{:.4} s ~ {:.4} s ({} samples @ {:.1} Hz)",
                    value["windowStartS"].as_f64().unwrap_or(0.0),
                    value["windowEndS"].as_f64().unwrap_or(0.0),
                    fmt_num(&value["windowSamples"], 0),
                    value["rateHz"].as_f64().unwrap_or(0.0)
                )
            },
        ));
    } else {
        pairs.push((
            tr("Summary", "采样总览"),
            if crate::is_zh() {
                format!(
                    "{} 行 | 时长 {:.4} s ({:.4} s ~ {:.4} s) | 采样率 {:.1} Hz",
                    fmt_num(&value["rows"], 0),
                    value["durationS"].as_f64().unwrap_or(0.0),
                    value["timeStartS"].as_f64().unwrap_or(0.0),
                    value["timeEndS"].as_f64().unwrap_or(0.0),
                    value["estimatedRateHz"].as_f64().unwrap_or(0.0)
                )
            } else {
                format!(
                    "{} rows | duration {:.4} s ({:.4} s ~ {:.4} s) | rate {:.1} Hz",
                    fmt_num(&value["rows"], 0),
                    value["durationS"].as_f64().unwrap_or(0.0),
                    value["timeStartS"].as_f64().unwrap_or(0.0),
                    value["timeEndS"].as_f64().unwrap_or(0.0),
                    value["estimatedRateHz"].as_f64().unwrap_or(0.0)
                )
            },
        ));
    }
    out.push_str(&render_kv(p, &pairs));

    if let Some(channels) = value["channels"].as_object()
        && !channels.is_empty()
    {
        out.push_str("\n\n");
        out.push_str(&section_title(p, tr("Channel Statistics", "通道统计")));
        out.push('\n');
        let mut rows = Vec::new();
        let mut fft_sections = Vec::new();
        for (name, stats) in channels {
            let unit = stats["unit"].as_str().unwrap_or("");
            rows.push(vec![
                name.clone(),
                fmt_fixed(&stats["mean"], 4, unit),
                fmt_fixed(&stats["max"], 4, unit),
                fmt_fixed(&stats["min"], 4, unit),
                fmt_fixed(&stats["rms"], 4, unit),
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
            &[
                tr("Channel", "通道"),
                tr("Mean", "平均值"),
                tr("Max", "最大值"),
                tr("Min", "最小值"),
                tr("RMS", "有效值"),
                tr("Peak-to-Peak", "峰峰值"),
            ],
            &rows,
            &[false, true, true, true, true, true],
        ));
        for (ch_name, peak_rows) in fft_sections {
            out.push_str("\n\n");
            let fft_title = if crate::is_zh() {
                format!("FFT 主频峰值 - {ch_name}")
            } else {
                format!("FFT Dominant Peaks - {ch_name}")
            };
            out.push_str(&section_title(p, &fft_title));
            out.push('\n');
            out.push_str(&render_table(
                p,
                &[
                    tr("Rank", "阶次"),
                    tr("Frequency", "频率"),
                    tr("Amplitude", "幅值"),
                    tr("Amplitude (dB)", "幅值 (dB)"),
                ],
                &peak_rows,
                &[false, true, true, true],
            ));
        }
    }

    if let Some(tracking) = value.get("tracking").filter(|t| t.is_object()) {
        out.push_str("\n\n");
        out.push_str(&section_title(
            p,
            tr("Tracking Error Analysis", "跟踪误差分析"),
        ));
        out.push('\n');
        let mut t_pairs = vec![
            (tr("RMSE", "均方根误差 (RMSE)"), fmt_num(&tracking["rmse"], 5)),
            (
                tr("Max Abs Error", "最大绝对误差"),
                fmt_num(&tracking["maxAbsError"], 5),
            ),
            (
                tr("P95 Abs Error", "P95 绝对误差"),
                fmt_num(&tracking["p95AbsError"], 5),
            ),
            (
                tr("Mean Error", "平均偏差"),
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
                tr("Amplitude Gain", "幅值增益比"),
                format!(
                    "{} ({} dB)",
                    fmt_num(&tracking["gainRatio"], 4),
                    fmt_num(&tracking["gainDb"], 2)
                ),
            ));
        }
        if !tracking["phaseDeg"].is_null() {
            t_pairs.push((
                tr("Phase Lag", "相位差"),
                format!("{} deg", fmt_num(&tracking["phaseDeg"], 2)),
            ));
        }
        out.push_str(&render_kv(p, &t_pairs));
    }
    out
}

fn render_plotted(p: Palette, value: &Value) -> String {
    use crate::tr;
    let mut out = format!(
        "{}\n",
        section_title(
            p,
            tr("Waveform Plot Rendered (rtscope plot)", "波形图像渲染完成 (rtscope plot)")
        )
    );
    let pairs = vec![
        (
            tr("Output File", "输出文件"),
            value["output"].as_str().unwrap_or("-").to_owned(),
        ),
        (
            tr("Format & Size", "格式与大小"),
            format!(
                "{} / {}",
                value["format"].as_str().unwrap_or("png").to_uppercase(),
                fmt_bytes(value["bytes"].as_u64().unwrap_or(0))
            ),
        ),
        (tr("Panels", "面板数量"), fmt_num(&value["panelCount"], 0)),
    ];
    out.push_str(&render_kv(p, &pairs));
    out
}

fn key_priority(key: &str) -> usize {
    match key {
        "name" => 0,
        "id" => 1,
        "channel" => 2,
        "panel" => 3,
        "type" => 4,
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
    if value["status"].as_str() == Some("plotted") {
        return render_plotted(palette, value);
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
