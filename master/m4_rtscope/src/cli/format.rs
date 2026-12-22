pub use rt_shared::terminal::format::{Palette, display_width, render_table};
use rt_shared::terminal::format::{
    fmt_bytes, fmt_num, render_generic, render_kv, section_title, truncate_cell,
};
use serde_json::Value;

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
    let err = value["error"]
        .as_str()
        .unwrap_or(tr("Operation failed", "操作失败"));
    let mut out = format!("{} {}\n", p.red(tr("[ERROR]", "[错误]")), p.bold(err));
    if let Some(details) = value.get("details") {
        out.push('\n');
        out.push_str(&render_generic(p, details, key_priority));
    }
    out.trim_end().to_owned()
}

fn render_schema(p: Palette, value: &Value) -> String {
    use crate::tr;
    let tool = value["tool"].as_str().unwrap_or("rtscope");
    let version = value["version"].as_str().unwrap_or("");
    let desc = value["description"].as_str().unwrap_or("");
    let mut out = format!("{}\n  {}\n", p.cyan(&format!("{tool} v{version}")), desc);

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
            (
                tr("RMSE", "均方根误差 (RMSE)"),
                fmt_num(&tracking["rmse"], 5),
            ),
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
            tr(
                "Waveform Plot Rendered (rtscope plot)",
                "波形图像渲染完成 (rtscope plot)"
            )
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
    header.push_str(&render_generic(palette, value, key_priority));
    header.trim_end().to_owned()
}
