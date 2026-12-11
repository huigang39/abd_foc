pub mod format;
use crate::{
    LinePattern,
    fft::{spectrum, spectrum_db},
    plot::{PlotTheme, auto_bounds, palette_color},
    svg::{FigurePanel, FigureSeries, FigureSpec, render_png, render_svg},
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    f64::consts::TAU,
    path::{Path, PathBuf},
};

pub fn schema() -> Value {
    use crate::tr;
    json!({
        "tool": "rtscope",
        "version": env!("CARGO_PKG_VERSION"),
        "description": tr(
            "Real-time waveform oscilloscope (rtstudio Desktop GUI, shared Daemon & TUI), FFT spectrum analyzer, and headless multi-panel SVG/PNG plotter CLI",
            "实时波形示波器 (rtstudio 上位机 GUI, 共享 Daemon 与 TUI 终端), FFT 频谱分析与多面板无头 SVG/PNG 绘图工具"
        ),
        "globalFlags": [
            {"flag": "--lang <en|zh>", "description": tr("CLI display language (default: en)", "命令行显示语言 (默认: en)")},
            {"flag": "--json", "description": tr("Print pretty-formatted raw JSON on stdout", "在标准输出打印格式化 JSON")},
            {"flag": "--compact", "description": tr("Print single-line JSON on stdout", "在标准输出打印单行紧凑 JSON")},
            {"flag": "--no-color", "description": tr("Disable ANSI terminal colors", "禁用终端 ANSI 颜色")},
            {"flag": "--output-file <path>", "description": tr("Write analysis output to UTF-8 file (JSON when path ends in .json)", "将分析结果写入 UTF-8 文件 (.json 后缀自动输出 JSON)")}
        ],
        "commands": [
            {
                "name": "schema",
                "aliases": ["help", "--help", "-h"],
                "description": tr("Show CLI command reference, flags, and examples", "显示命令行参数说明, 子命令列表与调用示例")
            },
            {
                "name": "inspect",
                "args": ["--input <data.csv|data.json>", "[--rate-hz <hz>]"],
                "description": tr("Inspect columns, sample count, duration, estimated sample rate, and per-channel summary statistics", "查看数据列, 采样点数, 时长, 估计采样率及各通道摘要统计")
            },
            {
                "name": "analyze",
                "args": [
                    "--input <data.csv|data.json>",
                    "[--signals <col1,col2...>]",
                    "[--from-s <t0>]",
                    "[--to-s <t1>]",
                    "[--reference <cmd_col> --measured <meas_col>]",
                    "[--fft]",
                    "[--top-peaks <n>]",
                    "[--rate-hz <hz>]"
                ],
                "description": tr("Compute time-windowed channel statistics, reference-vs-measured tracking metrics (RMSE, P95, gain, phase), and FFT dominant harmonic peaks", "计算时间窗内通道统计, 指令与反馈跟踪指标 (RMSE/P95/增益/相位) 及 FFT 主谐波峰值")
            },
            {
                "name": "plot",
                "args": [
                    "--input <data.csv|data.json>",
                    "--output <plot.png|plot.svg>",
                    "[--panel <col1,col2[:dashed|:dotted]...>...]",
                    "[--signals <col1,col2...>]",
                    "[--fft-panel <col1,col2...>...]",
                    "[--fft-db]",
                    "[--fft-max-hz <hz>]",
                    "[--from-s <t0>]",
                    "[--to-s <t1>]",
                    "[--cursor-s <t>]",
                    "[--title <text>]",
                    "[--subtitle <text>]",
                    "[--theme <dark|light>]",
                    "[--width <px>]",
                    "[--panel-height <px>]",
                    "[--scale <2.0>]",
                    "[--no-grid]",
                    "[--no-stats]",
                    "[--rate-hz <hz>]"
                ],
                "description": tr("Render publication-grade multi-panel time-domain & FFT spectrum waveforms to PNG or SVG", "渲染高分辨率多面板时域与 FFT 频谱图像到 PNG 或 SVG")
            },
            {
                "name": "gui",
                "args": [
                    "[--tail <path.csv>]",
                    "[--udp <port>]",
                    "[--stdin]",
                    "[--demo]",
                    "[--panel <col1,col2...>...]",
                    "[--widget <key:switch|slider|select|number:...>...]",
                    "[--controls <controls.json>]",
                    "[--profile <profile.json>]",
                    "[--device <chip>]",
                    "[--elf <firmware.elf>]",
                    "[--udp-tx <host:port>]",
                    "[--probe <serial>]",
                    "[--speed-khz <khz>]",
                    "[--transport <jlink|ethercat>]",
                    "[--interface <nic|SWD|JTAG>]",
                    "[--slave <pos>]",
                    "[--rate-hz <hz>]",
                    "[--window-s <10>]",
                    "[--gui-port <port>]",
                    "[--title <text>]",
                    "[--no-open]"
                ],
                "description": tr("Launch rtstudio Desktop GUI oscilloscope (or stream real-time waveforms, telemetry, statistics, and custom controls into rtstudio)", "启动 rtstudio 原生桌面示波器 GUI (或将实时波形, 统计与自定义控件推流至 rtstudio)")
            },
            {
                "name": "daemon",
                "args": ["[--port <port>]", "[--window-s <10>]"],
                "description": tr("Run shared background rtscope JSON-RPC daemon handling ring buffering, FFT, calibration characteristic curves, and pixel decimation", "运行共享后台 rtscope JSON-RPC 守护进程: 环形缓冲, FFT 频谱, 校准特性曲线拟合与屏幕像素级包络抽稀")
            },
            {
                "name": "tui",
                "args": [
                    "[--tail <path.csv>]",
                    "[--udp <port>]",
                    "[--input <data.csv|data.json>]",
                    "[--demo]",
                    "[--panel <col1,col2...>...]",
                    "[--widget <key:switch|slider|select|number:...>...]",
                    "[--controls <controls.json>]",
                    "[--device <chip>]",
                    "[--elf <firmware.elf>]",
                    "[--profile <profile.json>]",
                    "[--udp-tx <host:port>]",
                    "[--window-s <10>]"
                ],
                "description": tr("Launch interactive terminal Braille oscilloscope with multi-panel waveforms, statistics/control pane, and live writeback via rtlink", "启动终端盲文点阵实时示波器, 支持多窗口并列波形, 折叠统计/控制栏与在线改值")
            },
            {
                "name": "fault",
                "args": [
                    tr("--message <text> | --clear", "--message <故障说明> | --clear"),
                    "[--gui]",
                    "[--host <127.0.0.1>]",
                    "[--port <8088>]"
                ],
                "description": tr("Notify a running rtscope web or abd_foc GUI (--gui) instance of a fault banner or clear it with --clear", "向运行中的 rtscope web 或 abd_foc 上位机 (--gui) 推送故障告警横幅, 或使用 --clear 清除")
            }
        ],
        "examples": [
            "rtscope inspect --input samples.csv",
            "rtscope analyze --input samples.csv --reference ch1_ref --measured ch2_fb --fft",
            "rtscope plot --input samples.csv --panel ch1_ref:dashed,ch2_fb --fft-panel ch2_fb --fft-max-hz 200 --title \"Control Loop Tracking\" --output report.png",
            "rtscope web --demo",
            "rtscope gui --demo --widget \"g_enable:switch:0,1:Enable\" --widget \"g_kp:slider:0:10:0.1:Kp\"",
            "rtscope tui --demo",
            "rtscope web --tail samples.csv --panel ch1_ref,ch2_fb --window-s 10",
            tr(
                "rtscope gui --udp 9870 --elf build/fw.elf --widget \"g_enable:switch:0,1:Enable\" --widget \"g_pid.kp:slider:0:10:0.1:Kp\"",
                "rtscope gui --udp 9870 --elf build/fw.elf --widget \"g_enable:switch:0,1:使能\" --widget \"g_pid.kp:slider:0:10:0.1:Kp\""
            )
        ]
    })
}

fn find_option(args: &[String], name: &str) -> Option<String> {
    let mut index = 0;
    while index < args.len() {
        if args[index] == name {
            return args.get(index + 1).cloned();
        }
        if let Some(rest) = args[index].strip_prefix(name)
            && let Some(value) = rest.strip_prefix('=')
        {
            return Some(value.to_owned());
        }
        index += 1;
    }
    None
}

fn required_option(args: &[String], name: &str) -> Result<String, String> {
    find_option(args, name).ok_or_else(|| {
        if crate::is_zh() {
            format!("缺少参数 {name}, 请补充后重试")
        } else {
            format!("Missing required option {name}")
        }
    })
}

fn has_flag(args: &[String], name: &str) -> bool {
    args.iter().any(|item| item == name)
}

fn collect_options(args: &[String], name: &str) -> Vec<String> {
    let mut values = Vec::new();
    let mut index = 0;
    while index < args.len() {
        if args[index] == name {
            if let Some(value) = args.get(index + 1) {
                values.push(value.clone());
                index += 2;
                continue;
            }
        } else if let Some(rest) = args[index].strip_prefix(name)
            && let Some(value) = rest.strip_prefix('=')
        {
            values.push(value.to_owned());
        }
        index += 1;
    }
    values
}

fn parse_f64(raw: &str, label: &str) -> Result<f64, String> {
    raw.trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .ok_or_else(|| {
            if crate::is_zh() {
                format!("{label}\"{raw}\"不是有效的有限数值")
            } else {
                format!("{label} \"{raw}\" is not a valid finite number")
            }
        })
}

fn parse_u32(raw: &str, label: &str) -> Result<u32, String> {
    raw.trim().parse::<u32>().map_err(|_| {
        if crate::is_zh() {
            format!("{label}\"{raw}\"不是有效的正整数")
        } else {
            format!("{label} \"{raw}\" is not a valid positive integer")
        }
    })
}

struct DataTable {
    time_s: Vec<f64>,
    rate_hz: f64,
    headers: Vec<String>,
    columns: BTreeMap<String, Vec<f64>>,
}

fn parse_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    current.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                current.push(ch);
            }
        } else if ch == '"' {
            in_quotes = true;
        } else if ch == ',' {
            fields.push(current.trim().to_owned());
            current.clear();
        } else {
            current.push(ch);
        }
    }
    fields.push(current.trim().to_owned());
    fields
}

fn load_table(path: &Path, override_rate_hz: Option<f64>) -> Result<DataTable, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("无法读取波形文件 {}: {error}", path.display()))?;
    let is_json = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        || text.trim_start().starts_with('{')
        || text.trim_start().starts_with('[');

    let (headers, raw_columns) = if is_json {
        load_json_columns(&text)?
    } else {
        load_csv_columns(&text)?
    };

    if headers.is_empty() {
        return Err("波形数据中没有任何数值列".into());
    }
    let row_count = raw_columns
        .values()
        .next()
        .map_or(0, Vec::len);
    if row_count == 0 {
        return Err("波形数据行数为 0".into());
    }

    let time_s = resolve_time_axis(&headers, &raw_columns, row_count, override_rate_hz);
    let duration = if time_s.len() >= 2 {
        (time_s[time_s.len() - 1] - time_s[0]).max(0.0)
    } else {
        0.0
    };
    let rate_hz = override_rate_hz.unwrap_or_else(|| {
        if duration > 1e-9 && time_s.len() >= 2 {
            (time_s.len() - 1) as f64 / duration
        } else {
            1000.0
        }
    });

    Ok(DataTable {
        time_s,
        rate_hz,
        headers,
        columns: raw_columns,
    })
}

type LoadedColumns = (Vec<String>, BTreeMap<String, Vec<f64>>);

fn load_csv_columns(text: &str) -> Result<LoadedColumns, String> {
    let mut lines = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty());
    let header_line = lines.next().ok_or("CSV 文件为空")?;
    let headers: Vec<String> = parse_csv_line(header_line.trim_start_matches('\u{feff}'))
        .into_iter()
        .enumerate()
        .map(|(index, name)| {
            if name.is_empty() {
                format!("column_{index}")
            } else {
                name
            }
        })
        .collect();
    let mut columns: Vec<Vec<f64>> = vec![Vec::new(); headers.len()];
    for line in lines {
        let cells = parse_csv_line(line);
        for (index, bucket) in columns.iter_mut().enumerate() {
            let value = cells
                .get(index)
                .and_then(|cell| cell.parse::<f64>().ok())
                .unwrap_or(f64::NAN);
            bucket.push(value);
        }
    }
    let mut map = BTreeMap::new();
    let mut kept_headers = Vec::new();
    for (header, values) in headers.into_iter().zip(columns) {
        if values.iter().any(|v| v.is_finite()) {
            kept_headers.push(header.clone());
            map.insert(header, values);
        }
    }
    Ok((kept_headers, map))
}

fn load_json_columns(text: &str) -> Result<LoadedColumns, String> {
    let parsed: Value =
        serde_json::from_str(text).map_err(|error| format!("JSON 解析失败: {error}"))?;
    let mut map = BTreeMap::new();
    let mut headers = Vec::new();
    if let Some(rows) = parsed
        .as_array()
        .or_else(|| parsed.get("samples").and_then(Value::as_array))
    {
        for (row_idx, row) in rows.iter().enumerate() {
            let Some(obj) = row.as_object() else {
                continue;
            };
            for (key, val) in obj {
                if let Some(num) = val.as_f64() {
                    let col = map.entry(key.clone()).or_insert_with(|| {
                        headers.push(key.clone());
                        vec![f64::NAN; row_idx]
                    });
                    if col.len() < row_idx {
                        col.resize(row_idx, f64::NAN);
                    }
                    col.push(num);
                }
            }
        }
        let max_len = map.values().map(Vec::len).max().unwrap_or(0);
        for col in map.values_mut() {
            col.resize(max_len, f64::NAN);
        }
    } else if let Some(obj) = parsed
        .get("columns")
        .and_then(Value::as_object)
        .or_else(|| parsed.as_object())
    {
        for (key, val) in obj {
            if let Some(arr) = val.as_array() {
                let nums: Vec<f64> = arr
                    .iter()
                    .map(|item| item.as_f64().unwrap_or(f64::NAN))
                    .collect();
                if nums.iter().any(|v| v.is_finite()) {
                    headers.push(key.clone());
                    map.insert(key.clone(), nums);
                }
            }
        }
    }
    Ok((headers, map))
}

fn resolve_time_axis(
    headers: &[String],
    columns: &BTreeMap<String, Vec<f64>>,
    row_count: usize,
    override_rate_hz: Option<f64>,
) -> Vec<f64> {
    for candidate in ["seconds", "time_s", "time", "t", "elapsed_s"] {
        if let Some(col) = headers
            .iter()
            .find(|h| h.eq_ignore_ascii_case(candidate))
            .and_then(|h| columns.get(h))
            && col.iter().filter(|v| v.is_finite()).count() >= 2
        {
            let first = col.iter().copied().find(|v| v.is_finite()).unwrap_or(0.0);
            let monotonic = col
                .windows(2)
                .all(|pair| !pair[0].is_finite() || !pair[1].is_finite() || pair[1] >= pair[0]);
            if monotonic {
                return col
                    .iter()
                    .enumerate()
                    .map(|(idx, v)| if v.is_finite() { *v } else { first + idx as f64 * 0.001 })
                    .collect();
            }
        }
    }
    for us_col in ["device_time_us", "time_us", "timestamp_us"] {
        if let Some(col) = headers
            .iter()
            .find(|h| h.eq_ignore_ascii_case(us_col))
            .and_then(|h| columns.get(h))
            && let Some(first) = col.iter().copied().find(|v| v.is_finite())
        {
            let mut unwrapped = Vec::with_capacity(col.len());
            let mut wrap_offset = 0.0;
            let mut prev = first;
            for &val in col {
                if !val.is_finite() {
                    unwrapped.push((prev - first + wrap_offset) * 1e-6);
                    continue;
                }
                if val + 2_000_000_000.0 < prev {
                    wrap_offset += 4_294_967_296.0;
                }
                prev = val;
                unwrapped.push((val - first + wrap_offset) * 1e-6);
            }
            return unwrapped;
        }
    }
    let dt = 1.0 / override_rate_hz.unwrap_or(1000.0).max(1e-6);
    (0..row_count).map(|idx| idx as f64 * dt).collect()
}

fn infer_unit(column_name: &str) -> &'static str {
    let lower = column_name.to_ascii_lowercase();
    if lower.ends_with("_nm") || lower.contains("torque") {
        "N·m"
    } else if lower.ends_with("_rad_s") || lower.contains("rads") {
        "rad/s"
    } else if lower.ends_with("_rpm") || lower.contains("rpm") {
        "rpm"
    } else if lower.ends_with("_rad") || lower.contains("angle") || lower.contains("position") {
        "rad"
    } else if lower.ends_with("_deg") {
        "deg"
    } else if lower.ends_with("_a") || lower.contains("current") {
        "A"
    } else if lower.ends_with("_v") || lower.contains("voltage") {
        "V"
    } else if lower.ends_with("_c") || lower.contains("temp") {
        "°C"
    } else if lower.ends_with("_hz") {
        "Hz"
    } else if lower.ends_with("_us") {
        "μs"
    } else if lower.ends_with("_ms") {
        "ms"
    } else {
        ""
    }
}

struct ChannelMetrics {
    count: usize,
    mean: f64,
    rms: f64,
    std_dev: f64,
    min: f64,
    max: f64,
    peak_to_peak: f64,
    p95_abs: f64,
}

fn compute_metrics(values: &[f64]) -> Option<ChannelMetrics> {
    let finite: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if finite.is_empty() {
        return None;
    }
    let count = finite.len();
    let mean = finite.iter().sum::<f64>() / count as f64;
    let sq_mean = finite.iter().map(|v| v * v).sum::<f64>() / count as f64;
    let variance = (finite
        .iter()
        .map(|v| {
            let d = *v - mean;
            d * d
        })
        .sum::<f64>()
        / count as f64)
        .max(0.0);
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    let mut abs_vals = Vec::with_capacity(count);
    for &v in &finite {
        min = min.min(v);
        max = max.max(v);
        abs_vals.push(v.abs());
    }
    abs_vals.sort_by(f64::total_cmp);
    let p95_idx = ((count - 1) * 95) / 100;
    Some(ChannelMetrics {
        count,
        mean,
        rms: sq_mean.sqrt(),
        std_dev: variance.sqrt(),
        min,
        max,
        peak_to_peak: max - min,
        p95_abs: abs_vals[p95_idx],
    })
}

fn metrics_to_json(metrics: &ChannelMetrics, unit: &str) -> Value {
    json!({
        "count": metrics.count,
        "unit": unit,
        "mean": metrics.mean,
        "rms": metrics.rms,
        "std": metrics.std_dev,
        "min": metrics.min,
        "max": metrics.max,
        "peakToPeak": metrics.peak_to_peak,
        "p95Abs": metrics.p95_abs
    })
}

fn slice_window(time_s: &[f64], from_s: Option<f64>, to_s: Option<f64>) -> (usize, usize) {
    let start = match from_s {
        Some(t0) => time_s.partition_point(|t| *t < t0),
        None => 0,
    };
    let end = match to_s {
        Some(t1) => time_s.partition_point(|t| *t <= t1),
        None => time_s.len(),
    };
    (start.min(time_s.len()), end.max(start).min(time_s.len()))
}

fn dominant_fft_peaks(values: &[f64], rate_hz: f64, top_n: usize) -> Value {
    let clean: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    let Some(spec) = spectrum(&clean, rate_hz) else {
        return json!([]);
    };
    let mut bins: Vec<(f64, f64)> = spec
        .freqs
        .into_iter()
        .zip(spec.mags)
        .skip(1)
        .filter(|(f, m)| *f > 0.0 && m.is_finite())
        .collect();
    bins.sort_by(|a, b| b.1.total_cmp(&a.1));
    Value::Array(
        bins.into_iter()
            .take(top_n.max(1))
            .map(|(freq, mag)| {
                json!({
                    "freqHz": freq,
                    "amplitude": mag,
                    "amplitudeDb": if mag > 0.0 { 20.0 * mag.log10() } else { -160.0 }
                })
            })
            .collect(),
    )
}

fn compute_tracking(reference: &[f64], measured: &[f64], time_s: &[f64], rate_hz: f64) -> Value {
    let mut errors = Vec::new();
    let mut ref_clean = Vec::new();
    let mut meas_clean = Vec::new();
    let mut t_clean = Vec::new();
    for ((&r, &m), &t) in reference.iter().zip(measured).zip(time_s) {
        if r.is_finite() && m.is_finite() && t.is_finite() {
            errors.push(r - m);
            ref_clean.push(r);
            meas_clean.push(m);
            t_clean.push(t);
        }
    }
    let Some(err_metrics) = compute_metrics(&errors) else {
        return Value::Null;
    };
    let mut result = json!({
        "samples": err_metrics.count,
        "rmse": err_metrics.rms,
        "meanError": err_metrics.mean,
        "p95AbsError": err_metrics.p95_abs,
        "maxAbsError": err_metrics.min.abs().max(err_metrics.max.abs())
    });

    if let Some(ref_spec) = spectrum(&ref_clean, rate_hz)
        && let Some((peak_idx, &peak_amp)) = ref_spec
            .mags
            .iter()
            .enumerate()
            .skip(1)
            .max_by(|a, b| a.1.total_cmp(b.1))
        && peak_amp > 1e-6
    {
        let freq = ref_spec.freqs[peak_idx];
        let ref_mean = ref_clean.iter().sum::<f64>() / ref_clean.len() as f64;
        let meas_mean = meas_clean.iter().sum::<f64>() / meas_clean.len() as f64;
        let (mut r_cos, mut r_sin, mut m_cos, mut m_sin) = (0.0, 0.0, 0.0, 0.0);
        let t0 = t_clean[0];
        for ((&r, &m), &t) in ref_clean.iter().zip(&meas_clean).zip(&t_clean) {
            let phase = TAU * freq * (t - t0);
            let (s, c) = phase.sin_cos();
            r_cos += (r - ref_mean) * c;
            r_sin += (r - ref_mean) * s;
            m_cos += (m - meas_mean) * c;
            m_sin += (m - meas_mean) * s;
        }
        let r_mag = r_cos.hypot(r_sin);
        let m_mag = m_cos.hypot(m_sin);
        if r_mag > 1e-9 {
            let gain = m_mag / r_mag;
            let gain_db = if gain > 0.0 { 20.0 * gain.log10() } else { -160.0 };
            let r_angle = r_sin.atan2(r_cos);
            let m_angle = m_sin.atan2(m_cos);
            let mut phase_deg = -(r_angle - m_angle).to_degrees();
            while phase_deg > 180.0 {
                phase_deg -= 360.0;
            }
            while phase_deg < -180.0 {
                phase_deg += 360.0;
            }
            result["fundamentalHz"] = json!(freq);
            result["gainRatio"] = json!(gain);
            result["gainDb"] = json!(gain_db);
            result["phaseDeg"] = json!(phase_deg);
        }
    }
    result
}

fn default_signal_columns(headers: &[String]) -> Vec<String> {
    let skip = ["seconds", "time", "time_s", "t", "device_time_us", "device_sequence"];
    headers
        .iter()
        .filter(|h| !skip.iter().any(|s| h.eq_ignore_ascii_case(s)))
        .take(6)
        .cloned()
        .collect()
}

fn parse_series_token(token: &str) -> (&str, Option<LinePattern>) {
    if let Some((col, style)) = token.rsplit_once(':') {
        match style.to_ascii_lowercase().as_str() {
            "dashed" | "dash" => return (col.trim(), Some(LinePattern::Dashed)),
            "dotted" | "dot" => return (col.trim(), Some(LinePattern::Dotted)),
            "solid" => return (col.trim(), Some(LinePattern::Solid)),
            _ => {}
        }
    }
    (token.trim(), None)
}

fn resolve_column<'a>(table: &'a DataTable, query: &str) -> Result<(&'a str, &'a [f64]), String> {
    if let Some((key, vals)) = table.columns.get_key_value(query) {
        return Ok((key.as_str(), vals.as_slice()));
    }
    if let Some(found) = table
        .headers
        .iter()
        .find(|h| h.eq_ignore_ascii_case(query))
        && let Some((key, vals)) = table.columns.get_key_value(found)
    {
        return Ok((key.as_str(), vals.as_slice()));
    }
    Err(format!(
        "在输入数据中未找到信号列\"{query}\". 可用列: {}",
        table.headers.join(", ")
    ))
}

fn run_inspect(args: &[String]) -> Result<Value, String> {
    let input_path = PathBuf::from(required_option(args, "--input")?);
    let override_rate = match find_option(args, "--rate-hz") {
        Some(raw) => Some(parse_f64(&raw, "--rate-hz")?),
        None => None,
    };
    let table = load_table(&input_path, override_rate)?;
    let mut channels = serde_json::Map::new();
    for header in &table.headers {
        if let Some(values) = table.columns.get(header)
            && let Some(metrics) = compute_metrics(values)
        {
            channels.insert(header.clone(), metrics_to_json(&metrics, infer_unit(header)));
        }
    }
    Ok(json!({
        "input": input_path.display().to_string(),
        "rows": table.time_s.len(),
        "timeStartS": table.time_s.first().copied().unwrap_or(0.0),
        "timeEndS": table.time_s.last().copied().unwrap_or(0.0),
        "durationS": table.time_s.last().zip(table.time_s.first()).map_or(0.0, |(b, a)| b - a),
        "estimatedRateHz": table.rate_hz,
        "columns": table.headers,
        "channels": channels
    }))
}

fn run_analyze(args: &[String]) -> Result<Value, String> {
    let input_path = PathBuf::from(required_option(args, "--input")?);
    let override_rate = match find_option(args, "--rate-hz") {
        Some(raw) => Some(parse_f64(&raw, "--rate-hz")?),
        None => None,
    };
    let table = load_table(&input_path, override_rate)?;
    let from_s = match find_option(args, "--from-s") {
        Some(raw) => Some(parse_f64(&raw, "--from-s")?),
        None => None,
    };
    let to_s = match find_option(args, "--to-s") {
        Some(raw) => Some(parse_f64(&raw, "--to-s")?),
        None => None,
    };
    let (start_idx, end_idx) = slice_window(&table.time_s, from_s, to_s);
    if end_idx <= start_idx {
        return Err("所选时间窗口内没有任何采样点".into());
    }
    let window_time = &table.time_s[start_idx..end_idx];

    let selected: Vec<String> = match find_option(args, "--signals") {
        Some(spec) => spec
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect(),
        None => default_signal_columns(&table.headers),
    };
    let with_fft = has_flag(args, "--fft");
    let top_peaks = match find_option(args, "--top-peaks") {
        Some(raw) => parse_u32(&raw, "--top-peaks")? as usize,
        None => 5,
    };

    let mut channel_reports = serde_json::Map::new();
    for col_query in &selected {
        let (name, values) = resolve_column(&table, col_query)?;
        let slice = &values[start_idx..end_idx];
        if let Some(metrics) = compute_metrics(slice) {
            let mut report = metrics_to_json(&metrics, infer_unit(name));
            if with_fft {
                report["fftPeaks"] = dominant_fft_peaks(slice, table.rate_hz, top_peaks);
            }
            channel_reports.insert(name.to_owned(), report);
        }
    }

    let tracking = if let (Some(ref_q), Some(meas_q)) = (
        find_option(args, "--reference"),
        find_option(args, "--measured"),
    ) {
        let (_, ref_vals) = resolve_column(&table, &ref_q)?;
        let (_, meas_vals) = resolve_column(&table, &meas_q)?;
        compute_tracking(
            &ref_vals[start_idx..end_idx],
            &meas_vals[start_idx..end_idx],
            window_time,
            table.rate_hz,
        )
    } else {
        Value::Null
    };

    Ok(json!({
        "input": input_path.display().to_string(),
        "windowStartS": window_time.first().copied().unwrap_or(0.0),
        "windowEndS": window_time.last().copied().unwrap_or(0.0),
        "windowSamples": window_time.len(),
        "rateHz": table.rate_hz,
        "channels": channel_reports,
        "tracking": tracking
    }))
}

fn run_plot(args: &[String]) -> Result<Value, String> {
    let input_path = PathBuf::from(required_option(args, "--input")?);
    let output_path = PathBuf::from(required_option(args, "--output")?);
    let override_rate = match find_option(args, "--rate-hz") {
        Some(raw) => Some(parse_f64(&raw, "--rate-hz")?),
        None => None,
    };
    let table = load_table(&input_path, override_rate)?;
    let from_s = match find_option(args, "--from-s") {
        Some(raw) => Some(parse_f64(&raw, "--from-s")?),
        None => None,
    };
    let to_s = match find_option(args, "--to-s") {
        Some(raw) => Some(parse_f64(&raw, "--to-s")?),
        None => None,
    };
    let (start_idx, end_idx) = slice_window(&table.time_s, from_s, to_s);
    if end_idx <= start_idx {
        return Err("所选时间窗口内没有任何采样点".into());
    }
    let window_time = &table.time_s[start_idx..end_idx];

    let dark = !find_option(args, "--theme")
        .is_some_and(|theme| theme.eq_ignore_ascii_case("light"));
    let theme = if dark {
        PlotTheme::dark()
    } else {
        PlotTheme::light()
    };
    let width = match find_option(args, "--width") {
        Some(raw) => parse_u32(&raw, "--width")?.clamp(320, 4096),
        None => 1280,
    };
    let panel_height = match find_option(args, "--panel-height").or_else(|| find_option(args, "--height")) {
        Some(raw) => parse_u32(&raw, "--panel-height")?.clamp(160, 1600),
        None => 260,
    };
    let scale = match find_option(args, "--scale") {
        Some(raw) => parse_f64(&raw, "--scale")? as f32,
        None => 2.0,
    };
    let grid = !has_flag(args, "--no-grid");
    let show_stats = !has_flag(args, "--no-stats");
    let cursor = match find_option(args, "--cursor-s") {
        Some(raw) => Some(parse_f64(&raw, "--cursor-s")?),
        None => None,
    };

    let mut panel_specs = collect_options(args, "--panel");
    if panel_specs.is_empty() {
        if let Some(sig_list) = find_option(args, "--signals") {
            panel_specs.push(sig_list);
        } else if collect_options(args, "--fft-panel").is_empty() {
            let defaults = default_signal_columns(&table.headers);
            for col in defaults.into_iter().take(3) {
                panel_specs.push(col);
            }
        }
    }
    let fft_specs = collect_options(args, "--fft-panel");
    let fft_db = has_flag(args, "--fft-db");
    let fft_max_hz = match find_option(args, "--fft-max-hz") {
        Some(raw) => Some(parse_f64(&raw, "--fft-max-hz")?),
        None => None,
    };

    let mut color_counter = 0usize;
    let mut figure_panels = Vec::new();
    let mut panel_reports = Vec::new();

    for spec_str in &panel_specs {
        let mut series_list = Vec::new();
        let mut unit = "";
        let mut stats_json = serde_json::Map::new();

        for raw_token in spec_str.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let (col_query, explicit_pattern) = parse_series_token(raw_token);
            let (col_name, col_values) = resolve_column(&table, col_query)?;
            let slice = &col_values[start_idx..end_idx];
            if unit.is_empty() {
                unit = infer_unit(col_name);
            }
            let pattern = explicit_pattern.unwrap_or_else(|| {
                if col_name.to_ascii_lowercase().contains("command")
                    || col_name.to_ascii_lowercase().contains("target")
                {
                    LinePattern::Dashed
                } else {
                    LinePattern::Solid
                }
            });
            let color = palette_color(dark, color_counter);
            color_counter += 1;
            let points: Vec<[f64; 2]> = window_time
                .iter()
                .copied()
                .zip(slice.iter().copied())
                .filter(|(t, y)| t.is_finite() && y.is_finite())
                .map(|(t, y)| [t, y])
                .collect();
            let badge = if show_stats {
                compute_metrics(slice).map(|m| {
                    stats_json.insert(col_name.to_owned(), metrics_to_json(&m, infer_unit(col_name)));
                    format!("RMS {:.4} | 峰峰值 {:.4}", m.rms, m.peak_to_peak)
                })
            } else {
                None
            };
            series_list.push(FigureSeries {
                label: col_name.to_owned(),
                summary_badge: badge,
                points,
                color,
                width: 1.6,
                pattern,
                point_size: None,
                spectrum: false,
            });
        }
        if series_list.is_empty() {
            continue;
        }
        let (x_range, y_range) = auto_bounds(
            series_list.iter().flat_map(|s| s.points.iter().copied()),
            false,
        );
        panel_reports.push(json!({
            "kind": "time",
            "xRange": [x_range.0, x_range.1],
            "yRange": [y_range.0, y_range.1],
            "yUnit": unit,
            "channels": stats_json
        }));
        figure_panels.push(FigurePanel {
            title: String::new(),
            x_unit: "s".into(),
            y_unit: unit.into(),
            x_range,
            y_range,
            cursor,
            grid,
            series: series_list,
        });
    }

    for fft_str in &fft_specs {
        let mut series_list = Vec::new();
        let mut unit = "";
        let mut peaks_report = serde_json::Map::new();
        let max_hz = fft_max_hz.unwrap_or(table.rate_hz * 0.5);

        for raw_token in fft_str.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let (col_query, explicit_pattern) = parse_series_token(raw_token);
            let (col_name, col_values) = resolve_column(&table, col_query)?;
            let slice: Vec<f64> = col_values[start_idx..end_idx]
                .iter()
                .copied()
                .filter(|v| v.is_finite())
                .collect();
            if unit.is_empty() {
                unit = if fft_db { "dB" } else { infer_unit(col_name) };
            }
            let Some(spec) = spectrum(&slice, table.rate_hz) else {
                continue;
            };
            peaks_report.insert(
                col_name.to_owned(),
                dominant_fft_peaks(&slice, table.rate_hz, 5),
            );
            let mags = if fft_db {
                spectrum_db(&spec)
            } else {
                spec.mags.clone()
            };
            let points: Vec<[f64; 2]> = spec
                .freqs
                .into_iter()
                .zip(mags)
                .skip(1)
                .filter(|(f, m)| *f <= max_hz && m.is_finite() && *m > -140.0)
                .map(|(f, m)| [f, m])
                .collect();
            let color = palette_color(dark, color_counter);
            color_counter += 1;
            series_list.push(FigureSeries {
                label: format!("{col_name} [FFT]"),
                summary_badge: None,
                points,
                color,
                width: 1.5,
                pattern: explicit_pattern.unwrap_or(LinePattern::Solid),
                point_size: None,
                spectrum: true,
            });
        }
        if series_list.is_empty() {
            continue;
        }
        let (_, y_range) = auto_bounds(
            series_list.iter().flat_map(|s| s.points.iter().copied()),
            !fft_db,
        );
        let x_range = (0.0, max_hz.max(1.0));
        panel_reports.push(json!({
            "kind": "fft",
            "xRange": [x_range.0, x_range.1],
            "yRange": [y_range.0, y_range.1],
            "yUnit": unit,
            "dominantPeaks": peaks_report
        }));
        figure_panels.push(FigurePanel {
            title: "FFT 频谱".into(),
            x_unit: "Hz".into(),
            y_unit: unit.into(),
            x_range,
            y_range,
            cursor: None,
            grid,
            series: series_list,
        });
    }

    if figure_panels.is_empty() {
        return Err("没有可绘制的有效波形面板".into());
    }

    let subtitle = find_option(args, "--subtitle").or_else(|| {
        Some(format!(
            "{} | {} 点 @ {:.1} Hz | 窗口 {:.3}s – {:.3}s",
            input_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("waveform"),
            window_time.len(),
            table.rate_hz,
            window_time.first().copied().unwrap_or(0.0),
            window_time.last().copied().unwrap_or(0.0)
        ))
    });

    let figure = FigureSpec {
        title: find_option(args, "--title"),
        subtitle,
        width,
        panel_height,
        theme,
        panels: figure_panels,
    };
    let svg_markup = render_svg(&figure);

    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }

    let is_svg = output_path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("svg"));
    let (format_name, written_bytes) = if is_svg {
        std::fs::write(&output_path, svg_markup.as_bytes()).map_err(|error| error.to_string())?;
        ("svg", svg_markup.len())
    } else {
        let png_bytes = render_png(&svg_markup, scale)?;
        std::fs::write(&output_path, &png_bytes).map_err(|error| error.to_string())?;
        ("png", png_bytes.len())
    };

    Ok(json!({
        "status": "plotted",
        "format": format_name,
        "output": output_path.display().to_string(),
        "bytes": written_bytes,
        "panelCount": panel_reports.len(),
        "scale": if is_svg { 1.0 } else { scale },
        "panels": panel_reports
    }))
}

fn build_gui_config(args: &[String], default_title: &str) -> Result<crate::hub::WebConfig, String> {
    let host = find_option(args, "--host").unwrap_or_else(|| "127.0.0.1".into());
    let port = match find_option(args, "--port") {
        Some(raw) => {
            let p = parse_u32(&raw, "--port")?;
            u16::try_from(p).map_err(|_| format!("--port \"{raw}\"超出有效端口范围 (0-65535)"))?
        }
        None => 8088,
    };
    let tail = find_option(args, "--tail").map(PathBuf::from);
    let udp = match find_option(args, "--udp") {
        Some(raw) => {
            let p = parse_u32(&raw, "--udp")?;
            Some(
                u16::try_from(p)
                    .map_err(|_| format!("--udp \"{raw}\"超出有效端口范围 (0-65535)"))?,
            )
        }
        None => None,
    };
    let demo = has_flag(args, "--demo");
    let explicit_stdin = has_flag(args, "--stdin");
    let stdin = explicit_stdin
        || (tail.is_none() && udp.is_none() && !demo && !std::io::IsTerminal::is_terminal(&std::io::stdin()));
    let rate_hz = match find_option(args, "--rate-hz") {
        Some(raw) => Some(parse_f64(&raw, "--rate-hz")?),
        None => None,
    };
    let window_s = match find_option(args, "--window-s") {
        Some(raw) => parse_f64(&raw, "--window-s")?,
        None => 10.0,
    };
    let max_points = match find_option(args, "--max-points") {
        Some(raw) => parse_u32(&raw, "--max-points")? as usize,
        None => 20_000,
    };
    let title = find_option(args, "--title").unwrap_or_else(|| default_title.into());
    let panels: Vec<Vec<String>> = collect_options(args, "--panel")
        .into_iter()
        .map(|spec| {
            spec.split(',')
                .map(|s| s.split(':').next().unwrap_or(s).trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
        })
        .filter(|list| !list.is_empty())
        .collect();
    let open_browser = !has_flag(args, "--no-open");
    let mut controls = Vec::new();
    if let Some(ctrl_path) = find_option(args, "--controls") {
        let text = std::fs::read_to_string(&ctrl_path)
            .map_err(|e| format!("无法读取 --controls 文件 {ctrl_path}: {e}"))?;
        let parsed: Value = serde_json::from_str(&text)
            .map_err(|e| format!("--controls JSON 格式错误: {e}"))?;
        controls.extend(crate::hub::normalize_controls_json(&parsed)?);
    }
    for spec in collect_options(args, "--widget") {
        controls.push(crate::hub::parse_widget_spec(&spec)?);
    }
    let rtlink_device = find_option(args, "--device")
        .or_else(|| find_option(args, "--rtlink-device"));
    let rtlink_elf = find_option(args, "--elf");
    let rtlink_profile = find_option(args, "--profile");
    let rtlink_udp_tx = find_option(args, "--udp-tx");
    let rtlink_probe = find_option(args, "--probe")
        .or_else(|| find_option(args, "--serial"))
        .or_else(|| find_option(args, "--rtlink-probe"));
    let rtlink_speed_khz = match find_option(args, "--speed-khz")
        .or_else(|| find_option(args, "--rtlink-speed-khz"))
    {
        Some(raw) => Some(parse_f64(&raw, "--speed-khz")? as u32),
        None => None,
    };
    let rtlink_transport =
        find_option(args, "--transport").or_else(|| find_option(args, "--rtlink-transport"));
    let rtlink_interface =
        find_option(args, "--interface").or_else(|| find_option(args, "--rtlink-interface"));
    let rtlink_slave = match find_option(args, "--slave").or_else(|| find_option(args, "--rtlink-slave")) {
        Some(raw) => {
            let s = parse_u32(&raw, "--slave")?;
            Some(u16::try_from(s).map_err(|_| format!("--slave \"{raw}\"超出范围"))?)
        }
        None => None,
    };

    let theme = find_option(args, "--theme").and_then(|raw| {
        match raw.trim().to_ascii_lowercase().as_str() {
            "light" => Some("light".to_owned()),
            "dark" => Some("dark".to_owned()),
            _ => None,
        }
    });

    Ok(crate::hub::WebConfig {
        host,
        port,
        tail,
        udp,
        stdin,
        demo,
        rate_hz,
        window_s,
        max_points,
        title,
        theme,
        panels,
        controls,
        open_browser,
        rtlink_device,
        rtlink_elf,
        rtlink_profile,
        rtlink_udp_tx,
        rtlink_probe,
        rtlink_speed_khz,
        rtlink_transport,
        rtlink_interface,
        rtlink_slave,
        rtlink_confirm_core_halt: has_flag(args, "--confirm-core-halt"),
    })
}

fn run_gui_command(args: &[String]) -> Result<Value, String> {
    let has_stream_source = find_option(args, "--tail").is_some()
        || find_option(args, "--udp").is_some()
        || has_flag(args, "--stdin")
        || has_flag(args, "--demo");
    if !has_stream_source {
        if let Some(exe) = crate::gui_bridge::find_rtstudio_executable() {
            let mut cmd = std::process::Command::new(&exe);
            cmd.arg("--operate");
            if let Some(prof) = find_option(args, "--profile") {
                cmd.arg("--profile").arg(&prof);
            }
            let child = cmd
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .map_err(|e| format!("启动 rtstudio ({}) 失败: {e}", exe.display()))?;
            return Ok(json!({
                "status": "launched",
                "gui": "rtstudio",
                "pid": child.id()
            }));
        }
    }
    let explicit_gui_port = match find_option(args, "--gui-port") {
        Some(raw) => {
            let p = parse_u32(&raw, "--gui-port")?;
            Some(u16::try_from(p).map_err(|_| format!("--gui-port \"{raw}\"超出范围"))?)
        }
        None => None,
    };
    crate::hub::run_gui(build_gui_config(args, "rtscope gui")?, explicit_gui_port)
}

fn run_daemon_command(args: &[String]) -> Result<Value, String> {
    let port = match find_option(args, "--port") {
        Some(raw) => {
            let p = parse_u32(&raw, "--port")?;
            u16::try_from(p).map_err(|_| format!("--port \"{raw}\"超出有效端口范围"))?
        }
        None => 0,
    };
    let window_s = match find_option(args, "--window-s") {
        Some(raw) => parse_f64(&raw, "--window-s")?,
        None => 10.0,
    };
    crate::daemon::run_daemon(port, window_s)
}

fn run_fault_command(args: &[String], default_warning: bool) -> Result<Value, String> {
    let target_gui = has_flag(args, "--gui") || find_option(args, "--gui-port").is_some();
    let explicit_port = find_option(args, "--port").or_else(|| find_option(args, "--gui-port"));
    let host = find_option(args, "--host").unwrap_or_else(|| "127.0.0.1".into());
    let port = match &explicit_port {
        Some(raw) => {
            let p = parse_u32(raw, "--port")?;
            u16::try_from(p).map_err(|_| format!("--port \"{raw}\"超出有效端口范围 (0-65535)"))?
        }
        None => {
            if target_gui {
                crate::gui_bridge::discover_gui_port().ok_or_else(|| {
                    "未检测到正在运行的 abd_foc 上位机 GUI".to_owned()
                })?
            } else {
                8088
            }
        }
    };
    let is_warn = default_warning
        || has_flag(args, "--warning")
        || find_option(args, "--level")
            .is_some_and(|l| l.eq_ignore_ascii_case("warning") || l.eq_ignore_ascii_case("warn"));
    let level = if is_warn { "warning" } else { "fault" };
    let body = if has_flag(args, "--clear") {
        json!({"clear": true, "level": level})
    } else {
        let message = find_option(args, "--message")
            .ok_or_else(|| "请通过 --message <说明> 设置状态, 或使用 --clear 清除".to_owned())?;
        json!({"message": message, "level": level})
    };
    let endpoint = if is_warn { "/warning" } else { "/fault" };
    let response = match http_post_json(&host, port, endpoint, &body) {
        Ok(r) => r,
        Err(err) if !target_gui && explicit_port.is_none() => {
            if let Some(gui_p) = crate::gui_bridge::discover_gui_port() {
                http_post_json("127.0.0.1", gui_p, endpoint, &body)?
            } else {
                return Err(err);
            }
        }
        Err(err) => return Err(err),
    };
    if response.get("ok") == Some(&json!(false)) {
        return Err(response["error"].as_str().unwrap_or("目标示波器拒绝了请求").to_owned());
    }
    Ok(response)
}

fn http_post_json(host: &str, port: u16, path: &str, body: &Value) -> Result<Value, String> {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::time::Duration;
    let payload = body.to_string();
    let mut stream = TcpStream::connect((host, port)).map_err(|error| {
        format!("无法连接示波器服务 ({host}:{port}): {error}. 请确认 rtscope web 或 abd_foc GUI 正在运行")
    })?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: {host}:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
        payload.len()
    );
    stream.write_all(request.as_bytes()).map_err(|error| error.to_string())?;
    let mut response = String::new();
    stream.read_to_string(&mut response).map_err(|error| error.to_string())?;
    let body_text = response.split("\r\n\r\n").nth(1).unwrap_or("");
    serde_json::from_str::<Value>(body_text)
        .map_err(|error| format!("示波器服务返回了无法解析的响应: {error}"))
}

pub fn run(args: &[String]) -> Result<Value, String> {
    let command = args.first().map(String::as_str).unwrap_or("");
    match command {
        "" => {
            if std::io::IsTerminal::is_terminal(&std::io::stdin())
                && std::io::IsTerminal::is_terminal(&std::io::stdout())
            {
                crate::tui::run_cli(&[])
            } else {
                Ok(schema())
            }
        }
        "--demo" => crate::tui::run_cli(args),
        "schema" | "help" | "--help" | "-h" => Ok(schema()),
        "version" | "--version" | "-V" => Ok(json!({
            "tool": "rtscope",
            "version": env!("CARGO_PKG_VERSION")
        })),
        "inspect" => run_inspect(&args[1..]),
        "analyze" => run_analyze(&args[1..]),
        "plot" => run_plot(&args[1..]),
        "gui" => run_gui_command(&args[1..]),
        "daemon" => run_daemon_command(&args[1..]),
        "tui" => crate::tui::run_cli(&args[1..]),
        "fault" => run_fault_command(&args[1..], false),
        "warning" => run_fault_command(&args[1..], true),
        _ => Err(if crate::is_zh() {
            format!("无法识别命令\"{command}\". 运行 `rtscope schema` 查看所有可用命令与参数")
        } else {
            format!("Unknown command \"{command}\". Run `rtscope schema` for command reference")
        }),
    }
}
