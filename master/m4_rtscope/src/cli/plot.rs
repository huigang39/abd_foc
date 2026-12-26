use super::{args::*, load_input, window};
use crate::{
    analysis::{
        metrics::{compute_metrics, metrics_to_json, spectrum_peaks},
        spectrum, spectrum_db,
    },
    input::table::{default_signal_columns, infer_unit, resolve_column},
    render::{
        LinePattern,
        plot::{PlotTheme, auto_bounds, palette_color},
        svg::{FigurePanel, FigureSeries, FigureSpec, render_png, render_svg},
    },
};
use serde_json::{Value, json};
use std::path::PathBuf;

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

pub(super) fn run_plot(args: &[String]) -> Result<Value, String> {
    let (input_path, table) = load_input(args)?;
    let output_path = PathBuf::from(required_option(args, "--output")?);
    let (start_idx, end_idx) = window(args, &table.time_s)?;
    let window_time = &table.time_s[start_idx..end_idx];

    let dark =
        !find_option(args, "--theme").is_some_and(|theme| theme.eq_ignore_ascii_case("light"));
    let theme = if dark {
        PlotTheme::dark()
    } else {
        PlotTheme::light()
    };
    let width = match find_option(args, "--width") {
        Some(raw) => parse_u32(&raw, "--width")?.clamp(320, 4096),
        None => 1280,
    };
    let panel_height =
        match find_option(args, "--panel-height").or_else(|| find_option(args, "--height")) {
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
            let ch_unit = infer_unit(col_name);
            if unit.is_empty() {
                unit = ch_unit;
            }
            let pattern = explicit_pattern.unwrap_or_default();
            let color = palette_color(dark, color_counter);
            color_counter += 1;
            let raw_points: Vec<[f64; 2]> = window_time
                .iter()
                .copied()
                .zip(slice.iter().copied())
                .filter(|(t, y)| t.is_finite() && y.is_finite())
                .map(|(t, y)| [t, y])
                .collect();
            let points =
                crate::daemon::decimate_minmax(&raw_points, (width as usize).clamp(400, 4096));
            let badge = if show_stats {
                compute_metrics(slice).map(|m| {
                    stats_json.insert(col_name.to_owned(), metrics_to_json(&m, ch_unit));
                    let u_sfx = if ch_unit.is_empty() {
                        String::new()
                    } else {
                        format!(" {ch_unit}")
                    };
                    if crate::is_zh() {
                        format!(
                            "有效值 {:.4}{u_sfx} | 峰峰值 {:.4}{u_sfx}",
                            m.rms, m.peak_to_peak
                        )
                    } else {
                        format!(
                            "RMS {:.4}{u_sfx} | Pk-Pk {:.4}{u_sfx}",
                            m.rms, m.peak_to_peak
                        )
                    }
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
            let slice = &col_values[start_idx..end_idx];
            if unit.is_empty() {
                unit = if fft_db { "dB" } else { infer_unit(col_name) };
            }
            let Some(spec) = spectrum(slice, table.rate_hz) else {
                continue;
            };
            peaks_report.insert(col_name.to_owned(), spectrum_peaks(&spec, 5));
            let mags = if fft_db {
                spectrum_db(&spec)
            } else {
                spec.mags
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
            title: crate::tr("FFT Spectrum", "FFT 频谱").into(),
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
        return Err(crate::tr(
            "No valid waveform panels to plot",
            "没有可绘制的有效波形面板",
        )
        .into());
    }

    let subtitle = find_option(args, "--subtitle").or_else(|| {
        let file_name = input_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("waveform");
        let t0 = window_time.first().copied().unwrap_or(0.0);
        let t1 = window_time.last().copied().unwrap_or(0.0);
        Some(if crate::is_zh() {
            format!(
                "{file_name} | {} 点 @ {:.1} Hz | 窗口 {t0:.3} s ~ {t1:.3} s",
                window_time.len(),
                table.rate_hz
            )
        } else {
            format!(
                "{file_name} | {} samples @ {:.1} Hz | window {t0:.3} s ~ {t1:.3} s",
                window_time.len(),
                table.rate_hz
            )
        })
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
