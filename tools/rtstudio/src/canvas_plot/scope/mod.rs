use super::*;
mod bars;
mod labels;
use labels::{EndpointTag, paint_tags};

fn fitted_bounds(lo: f64, hi: f64) -> (f64, f64) {
    if !lo.is_finite() || !hi.is_finite() || lo > hi {
        return (-1., 1.);
    }
    let span = hi - lo;
    let magnitude = lo.abs().max(hi.abs());
    if span <= (magnitude * f64::EPSILON * 64.).max(f64::MIN_POSITIVE) {
        let margin = (magnitude * 0.01).max(1e-6);
        return (lo - margin, hi + margin);
    }
    let margin = span * 0.07;
    let step = 10_f64.powf(span.log10().floor()) * 0.05;
    let lower = ((lo - margin) / step).floor() * step;
    let upper = ((hi + margin) / step).ceil() * step;
    if lower.is_finite() && upper.is_finite() && lower < upper {
        (lower, upper)
    } else {
        (lo, hi)
    }
}

fn time_axis_bounds(curves: &[ScopeCurve], right: bool, start: f64, end: f64) -> (f64, f64) {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for curve in curves.iter().filter(|c| c.right_axis == right) {
        for &[x, y] in &curve.points {
            if x >= start && x <= end && y.is_finite() {
                lo = lo.min(y);
                hi = hi.max(y);
            }
        }
    }
    fitted_bounds(lo, hi)
}

fn format_tick_label(value: f64, step: f64) -> String {
    if !value.is_finite() {
        return "-".into();
    }
    if value.abs() < step.abs() * 1e-6 {
        return "0".into();
    }
    if value != 0.0 && (value.abs() >= 1e7 || value.abs() < 1e-5) {
        format!("{value:.2e}")
    } else {
        let digits = (1.0 - step.abs().max(1e-12).log10().floor()).clamp(0.0, 6.0) as usize;
        format!("{value:.digits$}")
    }
}

pub(super) fn clip_seg(
    mut a: (f32, f32),
    mut b: (f32, f32),
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
) -> Option<((f32, f32), (f32, f32))> {
    if ![a.0, a.1, b.0, b.1].iter().all(|v| v.is_finite()) {
        return None;
    }
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (mut low, mut high) = (0.0_f32, 1.0_f32);
    for (p, q) in [
        (-dx, a.0 - min_x),
        (dx, max_x - a.0),
        (-dy, a.1 - min_y),
        (dy, max_y - a.1),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                low = low.max(r);
            } else {
                high = high.min(r);
            }
            if low > high {
                return None;
            }
        }
    }
    b = (a.0 + high * dx, a.1 + high * dy);
    a = (a.0 + low * dx, a.1 + low * dy);
    Some((a, b))
}

fn simplify_poly(points: &[(f32, f32)], tol: f32) -> Vec<(f32, f32)> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;
    let mut stack = Vec::new();
    for start in (0..points.len() - 1).step_by(64) {
        let end = (start + 64).min(points.len() - 1);
        keep[end] = true;
        stack.push((start, end));
    }
    let limit = tol * tol;
    while let Some((first, last)) = stack.pop() {
        let a = points[first];
        let b = points[last];
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len_sq = dx * dx + dy * dy;
        let mut best_i = first;
        let mut best_d = limit;
        for (i, pt) in points.iter().enumerate().take(last).skip(first + 1) {
            let t = if len_sq > 0.0 {
                (((pt.0 - a.0) * dx + (pt.1 - a.1) * dy) / len_sq).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let (ex, ey) = (pt.0 - a.0 - t * dx, pt.1 - a.1 - t * dy);
            let d = ex * ex + ey * ey;
            if d > best_d {
                best_d = d;
                best_i = i;
            }
        }
        if best_i != first {
            keep[best_i] = true;
            if best_i > first + 1 {
                stack.push((first, best_i));
            }
            if last > best_i + 1 {
                stack.push((best_i, last));
            }
        }
    }
    points
        .iter()
        .zip(keep)
        .filter_map(|(&pt, k)| k.then_some(pt))
        .collect()
}

pub fn scope_plot_x_bounds(tab: &Value, width: f64) -> (f64, f64, f64, f64) {
    let w = width.max(260.0);
    let series = tab["series"].as_array();
    let has_right =
        series.is_some_and(|arr| arr.iter().any(|s| s["yAxis"].as_str() == Some("right")));
    let pad_l = 66.0;
    let pad_r = if has_right { 62.0 } else { 14.0 };
    let plot_w = (w - pad_l - pad_r).max(60.0);

    let mut x_min = tab["xMin"].as_f64().unwrap_or(f64::INFINITY);
    let mut x_max = tab["xMax"].as_f64().unwrap_or(f64::NEG_INFINITY);
    if !x_min.is_finite() || !x_max.is_finite() {
        if let Some(arr) = series {
            for s in arr {
                if let Some(pts) = s["points"].as_array() {
                    for pt in pts {
                        if let Some(x) = pt.get(0).and_then(Value::as_f64)
                            && x.is_finite()
                        {
                            x_min = x_min.min(x);
                            x_max = x_max.max(x);
                        }
                    }
                }
            }
        }
    }
    if !x_min.is_finite() || !x_max.is_finite() {
        x_min = 0.0;
        x_max = 2.0;
    } else if (x_max - x_min).abs() < 1e-6 {
        x_min -= 0.5;
        x_max += 0.5;
    }
    (pad_l, plot_w, x_min, x_max)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CurvePattern {
    Solid,
    Dashed,
    Dotted,
}

#[derive(PartialEq)]
pub(crate) struct ScopeCurve {
    pub source_col: usize,
    pub normalization: Option<(f64, f64)>,
    pub label: String,
    pub unit: String,
    pub rgb: [u8; 3],
    pub right_axis: bool,
    pub pattern: CurvePattern,
    pub line_width: f32,
    pub point_size: f32,
    pub points: Vec<[f64; 2]>,
    pub overview: Vec<[f64; 2]>,
    pub latest: Option<String>,
}

#[derive(PartialEq)]
pub(crate) struct ScopePlot {
    pub axes: Value,
    pub curves: Vec<ScopeCurve>,
}

impl ScopePlot {
    fn label_space(&self, width: f64) -> f64 {
        if self.curves.iter().any(|curve| curve.latest.is_some()) {
            (width * 0.22).clamp(58.0, 102.0)
        } else {
            0.0
        }
    }

    pub fn x_bounds(&self, width: f64) -> (f64, f64, f64, f64) {
        let width = width.max(260.0);
        let (left, _, min, max) = scope_plot_x_bounds(&self.axes, width);
        let compact = self.axes["compact"] == true;
        let left = if compact { 50.0 } else { left };
        let right = if self.curves.iter().any(|curve| curve.right_axis) {
            if compact { 50.0 } else { 62.0 }
        } else if compact {
            6.0
        } else {
            14.0
        };
        (
            left,
            (width - left - right - self.label_space(width)).max(60.0),
            min,
            max,
        )
    }
}

pub(crate) fn scope_color(hex: Option<&str>, is_dark: bool, index: usize) -> [u8; 3] {
    parse_hex_or_palette(hex, is_dark, index)
}

fn parse_explicit_hex(hex: &str) -> Option<[u8; 3]> {
    let s = hex.trim();
    if s.len() == 7
        && s.starts_with('#')
        && let Ok(v) = u32::from_str_radix(&s[1..], 16)
    {
        Some([
            ((v >> 16) & 0xFF) as u8,
            ((v >> 8) & 0xFF) as u8,
            (v & 0xFF) as u8,
        ])
    } else {
        None
    }
}

pub fn paint_oscilloscope_canvas(
    tab: &Value,
    width: f64,
    height: f64,
    is_dark: bool,
    hover_px_x: Option<f64>,
) -> (Painter, Option<ChartHoverReadout>) {
    let mut curves = Vec::new();
    if let Some(arr) = tab["series"].as_array() {
        for (i, s) in arr.iter().enumerate() {
            let c_idx = s["colorIndex"].as_u64().map(|v| v as usize).unwrap_or(i);
            let rgb = s["customColor"]
                .as_str()
                .and_then(parse_explicit_hex)
                .unwrap_or_else(|| parse_hex_or_palette(s["color"].as_str(), is_dark, c_idx));
            let right_axis = s["yAxis"].as_str() == Some("right");
            let pattern = match s["linePattern"].as_str() {
                Some("dashed") => CurvePattern::Dashed,
                Some("dotted") => CurvePattern::Dotted,
                Some("solid") => CurvePattern::Solid,
                _ if s["dashed"].as_bool() == Some(true) => CurvePattern::Dashed,
                _ => CurvePattern::Solid,
            };
            let line_width = s["lineWidth"]
                .as_f64()
                .map(|w| (w as f32).clamp(0.5, 5.0))
                .unwrap_or(1.85);
            let point_size = s["pointSize"]
                .as_f64()
                .map(|d| (d as f32).clamp(0.0, 12.0))
                .unwrap_or(0.0);
            let short = s["shortLabel"]
                .as_str()
                .or_else(|| s["label"].as_str())
                .unwrap_or("CH")
                .to_owned();
            let unit = s["unit"].as_str().unwrap_or("").to_owned();
            let mut pts = Vec::new();
            if let Some(pa) = s["points"].as_array() {
                for p in pa {
                    if let (Some(x), Some(y)) = (
                        p.get(0).and_then(Value::as_f64),
                        p.get(1).and_then(Value::as_f64),
                    ) && x.is_finite()
                        && y.is_finite()
                    {
                        pts.push([x, y]);
                    }
                }
            }
            let mut ov = Vec::new();
            if let Some(oa) = s["overview"].as_array() {
                for p in oa {
                    if let (Some(x), Some(y)) = (
                        p.get(0).and_then(Value::as_f64),
                        p.get(1).and_then(Value::as_f64),
                    ) && x.is_finite()
                        && y.is_finite()
                    {
                        ov.push([x, y]);
                    }
                }
            }
            curves.push(ScopeCurve {
                source_col: 0,
                normalization: None,
                latest: None,
                label: short,
                unit,
                rgb,
                right_axis,
                pattern,
                line_width,
                point_size,
                points: pts,
                overview: ov,
            });
        }
    }

    let (_, _, min, max) = scope_plot_x_bounds(tab, width);
    let mut axes: Value = tab
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(k, _)| *k != "series")
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect::<serde_json::Map<_, _>>()
        .into();
    axes["xMin"] = min.into();
    axes["xMax"] = max.into();
    let plot = ScopePlot { axes, curves };
    paint_scope_plot(&plot, width, height, is_dark, hover_px_x, None)
}

pub(crate) fn paint_scope_plot(
    plot: &ScopePlot,
    width: f64,
    height: f64,
    is_dark: bool,
    hover_px_x: Option<f64>,
    read_sample: Option<&dyn Fn(&ScopeCurve, f64) -> Option<(f64, String)>>,
) -> (Painter, Option<ChartHoverReadout>) {
    paint_chart(plot, width, height, is_dark, hover_px_x, read_sample, None)
}

pub(crate) fn paint_spectrum(
    plot: &ScopePlot,
    width: f64,
    height: f64,
    is_dark: bool,
    hover: Option<f64>,
    range: Option<(f64, f64)>,
) -> Painter {
    paint_chart(plot, width, height, is_dark, hover, None, range).0
}

fn paint_chart(
    plot: &ScopePlot,
    width: f64,
    height: f64,
    is_dark: bool,
    hover_px_x: Option<f64>,
    read_sample: Option<&dyn Fn(&ScopeCurve, f64) -> Option<(f64, String)>>,
    range: Option<(f64, f64)>,
) -> (Painter, Option<ChartHoverReadout>) {
    let curves = &plot.curves;
    let tab = &plot.axes;
    let w = (width as f32).max(260.0);
    let h = (height as f32).max(100.0);

    let surface = if is_dark {
        [22, 27, 37]
    } else {
        [255, 255, 255]
    };
    let plot_bg = if is_dark {
        [15, 19, 27]
    } else {
        [246, 248, 251]
    };
    let border = if is_dark {
        [44, 52, 66]
    } else {
        [220, 224, 230]
    };
    let fg = if is_dark {
        [227, 232, 240]
    } else {
        [40, 48, 59]
    };
    let muted = if is_dark {
        [142, 152, 170]
    } else {
        [107, 116, 130]
    };
    let accent = if is_dark {
        [179, 150, 239]
    } else {
        [124, 82, 204]
    };

    let has_right = curves.iter().any(|c| c.right_axis);
    let has_points = curves.iter().any(|c| !c.points.is_empty());
    let compact = tab["compact"] == true;
    let gutter = plot.label_space(width) as f32;
    let pad_t = if compact { 12.0 } else { 30.0 };
    let pad_b = if compact { 21.0 } else { 35.0 };
    let (pad_l, pw, start, end) = plot.x_bounds(width);
    let (x_min, x_max) = range.unwrap_or((start, end));
    let bars = tab["binHz"]
        .as_f64()
        .map(|df| bars::Columns::new(x_min, x_max, df, pw as f32, curves.len()));
    let pad_l = pad_l as f32;
    let pw = pw as f32;
    let ph = (h - pad_t - pad_b).max(50.0);
    let min_x = pad_l;
    let min_y = pad_t;
    let max_x = pad_l + pw;
    let max_y = pad_t + ph;

    let x_span = (x_max - x_min).max(1e-9);

    let compute_y_range = |right: bool| -> (f64, f64) {
        if let Some(columns) = bars {
            return columns.peak_range(curves, right);
        }
        time_axis_bounds(curves, right, x_min, x_max)
    };

    let (y1_min, y1_max) = if tab["scaleMode"].as_str() == Some("normalized") {
        (-105.0, 105.0)
    } else {
        compute_y_range(false)
    };
    let (y2_min, y2_max) = compute_y_range(true);
    let y1_span = (y1_max - y1_min).max(f64::MIN_POSITIVE);
    let y2_span = (y2_max - y2_min).max(f64::MIN_POSITIVE);

    let map_x = |x: f64| -> f32 { min_x + (((x - x_min) / x_span) as f32) * pw };
    let map_y1 = |y: f64| -> f32 { max_y - (((y - y1_min) / y1_span) as f32) * ph };
    let map_y2 = |y: f64| -> f32 { max_y - (((y - y2_min) / y2_span) as f32) * ph };

    let mut p = Painter::new()
        .fill_style(rgb_c(surface[0], surface[1], surface[2]))
        .begin_path()
        .round_rect(rect_bounds(0.0, 0.0, w, h), px(7.0))
        .fill()
        .stroke_style(rgb_c(border[0], border[1], border[2]))
        .line_width(1.0)
        .begin_path()
        .round_rect(rect_bounds(0.5, 0.5, w - 1.0, h - 1.0), px(6.5))
        .stroke()
        .fill_style(rgb_c(plot_bg[0], plot_bg[1], plot_bg[2]))
        .begin_path()
        .round_rect(rect_bounds(min_x, min_y, pw, ph), px(4.0))
        .fill()
        .stroke_style(rgb_c(border[0], border[1], border[2]))
        .line_width(1.0)
        .begin_path()
        .round_rect(rect_bounds(min_x, min_y, pw, ph), px(4.0))
        .stroke();

    let y1_lbl = tab["yLabel"].as_str().unwrap_or("").trim();
    if !y1_lbl.is_empty() {
        p = p
            .font("600 11px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif")
            .text_baseline(CanvasTextBaseline::Middle)
            .text_align(CanvasTextAlign::Left)
            .fill_style(rgb_c(muted[0], muted[1], muted[2]))
            .fill_text(&format!("◀ {y1_lbl}"), 10.0, 15.0);
    }

    let y2_lbl_opt = tab["y2Label"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if has_right && let Some(y2_lbl) = y2_lbl_opt {
        p = p
            .font("600 11px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif")
            .text_baseline(CanvasTextBaseline::Middle)
            .text_align(CanvasTextAlign::Right)
            .fill_style(rgb_c(muted[0], muted[1], muted[2]))
            .fill_text(&format!("{y2_lbl} ▶"), w - 10.0, 15.0);
    }

    if !compact {
        let mut leg_x = if y1_lbl.is_empty() {
            min_x + 4.0
        } else {
            (min_x + 36.0).max(108.0)
        };
        let leg_max_x = if has_right && y2_lbl_opt.is_some() {
            w - 120.0
        } else {
            w - 16.0
        };
        for c in curves {
            let tag = if c.right_axis {
                format!("{} [右]", c.label)
            } else {
                c.label.clone()
            };
            let char_px: f32 = tag
                .chars()
                .map(|ch| if ch.is_ascii() { 7.2 } else { 12.4 })
                .sum();
            let est_w = 22.0 + char_px + 16.0;
            if leg_x + est_w > leg_max_x {
                break;
            }
            p = p
                .stroke_style(rgb_c(c.rgb[0], c.rgb[1], c.rgb[2]))
                .line_width(c.line_width.clamp(1.2, 3.2))
                .line_cap(LineCap::Round);
            match c.pattern {
                CurvePattern::Solid => {}
                CurvePattern::Dashed => {
                    p = p.line_dash(&[px(4.5), px(3.0)]);
                }
                CurvePattern::Dotted => {
                    p = p.line_dash(&[px(1.2), px(3.2)]);
                }
            }
            p = p
                .begin_path()
                .move_to(leg_x, 15.0)
                .line_to(leg_x + 15.0, 15.0)
                .stroke()
                .line_dash(&[])
                .font("600 11px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif")
                .text_align(CanvasTextAlign::Left)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_style(rgb_c(fg[0], fg[1], fg[2]))
                .fill_text(&tag, leg_x + 20.0, 15.0);
            leg_x += est_w;
        }
    }

    p = p.font("400 11px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif");
    let y_ticks = ((ph / 42.0).floor() as usize).clamp(2, 8);
    for i in 0..=y_ticks {
        let frac = i as f64 / y_ticks as f64;
        let gy = max_y - (frac as f32) * ph;
        if i > 0 && i < y_ticks {
            p = p
                .stroke_style(rgba_c(border[0], border[1], border[2], 0.65))
                .line_width(0.75)
                .line_dash(&[px(3.0), px(4.0)])
                .begin_path()
                .move_to(min_x, gy)
                .line_to(max_x, gy)
                .stroke()
                .line_dash(&[]);
        }
        let v1 = y1_min + frac * y1_span;
        let lbl1 = format_tick_label(v1, y1_span / y_ticks as f64);
        p = p
            .text_align(CanvasTextAlign::Right)
            .text_baseline(CanvasTextBaseline::Middle)
            .fill_style(rgb_c(muted[0], muted[1], muted[2]))
            .fill_text(&lbl1, min_x - 7.0, gy);

        if has_right {
            let v2 = y2_min + frac * y2_span;
            let lbl2 = format_tick_label(v2, y2_span / y_ticks as f64);
            p = p
                .text_align(CanvasTextAlign::Left)
                .fill_style(rgb_c(muted[0], muted[1], muted[2]))
                .fill_text(&lbl2, max_x + gutter + 7.0, gy);
        }
    }

    let x_unit_lbl = tab["xLabel"].as_str().unwrap_or("").trim();
    let hover_px_x = hover_px_x.map(|x| {
        if let Some(columns) = bars
            && x >= min_x as f64
            && x <= max_x as f64
        {
            let hz = x_min + (x - min_x as f64) / pw as f64 * x_span;
            return f64::from(map_x(columns.snap(hz, curves, [y1_span, y2_span])));
        }
        x
    });
    let hover_axis = hover_px_x.map(|x| x as f32).filter(|x| {
        has_points && *x >= min_x && *x <= max_x && (compact || x_unit_lbl.contains("Hz"))
    });
    let x_ticks = ((pw / 115.0).floor() as usize).clamp(2, 10);
    for i in 0..=x_ticks {
        let frac = i as f64 / x_ticks as f64;
        let gx = min_x + (frac as f32) * pw;
        if i > 0 && i < x_ticks {
            p = p
                .stroke_style(rgba_c(border[0], border[1], border[2], 0.65))
                .line_width(0.75)
                .line_dash(&[px(3.0), px(4.0)])
                .begin_path()
                .move_to(gx, min_y)
                .line_to(gx, max_y)
                .stroke()
                .line_dash(&[]);
        }
        if hover_axis.is_some_and(|hx| (gx - hx).abs() < 72.0) {
            continue;
        }
        let xv = x_min + frac * x_span;
        let xlbl = format_tick_label(xv, x_span / x_ticks as f64);
        let align = if i == 0 {
            CanvasTextAlign::Left
        } else if i == x_ticks {
            CanvasTextAlign::Right
        } else {
            CanvasTextAlign::Center
        };
        p = p
            .text_align(align)
            .text_baseline(CanvasTextBaseline::Top)
            .fill_style(rgb_c(muted[0], muted[1], muted[2]))
            .fill_text(&xlbl, gx, max_y + 4.0);
    }

    if !x_unit_lbl.is_empty() {
        p = p
            .font("500 10.5px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif")
            .text_align(CanvasTextAlign::Center)
            .text_baseline(CanvasTextBaseline::Bottom)
            .fill_style(rgb_c(muted[0], muted[1], muted[2]))
            .fill_text(x_unit_lbl, min_x + pw * 0.5, h - 2.0);
    }

    if y1_min < 0.0 && y1_max > 0.0 {
        let zy = map_y1(0.0);
        p = p
            .stroke_style(rgba_c(muted[0], muted[1], muted[2], 0.35))
            .line_width(1.0)
            .begin_path()
            .move_to(min_x, zy)
            .line_to(max_x, zy)
            .stroke();
    }

    if !has_points {
        if let Some(hint) = tab["emptyHint"].as_str() {
            p = p
                .font("500 12px 'Microsoft YaHei', sans-serif")
                .text_align(CanvasTextAlign::Center)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_style(rgb_c(muted[0], muted[1], muted[2]))
                .fill_text(hint, min_x + pw * 0.5, min_y + ph * 0.5);
        }
        return (p, None);
    }

    if let Some(trig) = tab.get("triggerMarker").filter(|v| v.is_object()) {
        if let Some(lvl) = trig["level"].as_f64() {
            let trig_right = has_right && trig["yAxis"].as_str() == Some("right");
            let ty = if trig_right { map_y2(lvl) } else { map_y1(lvl) };
            if ty >= min_y && ty <= max_y {
                let badge_x = if trig_right {
                    max_x - 16.0
                } else {
                    min_x + 2.0
                };
                p = p
                    .stroke_style(rgba_c(245, 190, 56, 0.8))
                    .line_width(1.0)
                    .line_dash(&[px(4.0), px(3.0)])
                    .begin_path()
                    .move_to(min_x, ty)
                    .line_to(max_x, ty)
                    .stroke()
                    .line_dash(&[])
                    .fill_style(rgb_c(245, 190, 56))
                    .begin_path()
                    .round_rect(rect_bounds(badge_x, ty - 7.0, 14.0, 14.0), px(3.0))
                    .fill()
                    .font("700 9.5px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif")
                    .text_align(CanvasTextAlign::Center)
                    .text_baseline(CanvasTextBaseline::Middle)
                    .fill_style(rgb_c(24, 24, 27))
                    .fill_text("T", badge_x + 7.0, ty);
            }
        }
        if trig["locked"].as_bool() == Some(true)
            && let Some(tt) = trig["t"].as_f64()
        {
            let tx = map_x(tt);
            if tx >= min_x && tx <= max_x {
                p = p
                    .stroke_style(rgba_c(245, 190, 56, 0.7))
                    .line_width(1.0)
                    .line_dash(&[px(2.5), px(2.5)])
                    .begin_path()
                    .move_to(tx, min_y)
                    .line_to(tx, max_y)
                    .stroke()
                    .line_dash(&[]);
            }
        }
    }

    if let Some(columns) = bars {
        p = columns.draw(p, curves, [min_x, min_y, max_x, max_y], |right, y| {
            if right { map_y2(y) } else { map_y1(y) }
        });
    } else {
        for c in curves {
            if c.points.is_empty() {
                continue;
            }
            let projected: Vec<(f32, f32)> = c
                .points
                .iter()
                .map(|&[x, y]| (map_x(x), if c.right_axis { map_y2(y) } else { map_y1(y) }))
                .collect();
            if projected.len() >= 2 && c.line_width > 0.0 {
                let dec = simplify_poly(&projected, 0.3);
                p = p
                    .stroke_style(rgb_c(c.rgb[0], c.rgb[1], c.rgb[2]))
                    .line_width(c.line_width)
                    .line_cap(LineCap::Round)
                    .line_join(LineJoin::Round);
                match c.pattern {
                    CurvePattern::Solid => {}
                    CurvePattern::Dashed => {
                        p = p.line_dash(&[px(7.0), px(4.0)]);
                    }
                    CurvePattern::Dotted => {
                        p = p.line_dash(&[px(1.6), px(4.2)]);
                    }
                }
                p = p.begin_path();
                let mut prev_end: Option<(f32, f32)> = None;
                for pair in dec.windows(2) {
                    if let Some((a, b)) = clip_seg(pair[0], pair[1], min_x, min_y, max_x, max_y) {
                        let cont = prev_end.is_some_and(|pe| {
                            (pe.0 - a.0).abs() < 0.25 && (pe.1 - a.1).abs() < 0.25
                        });
                        if !cont {
                            p = p.move_to(a.0, a.1);
                        }
                        p = p.line_to(b.0, b.1);
                        prev_end = Some(b);
                    } else {
                        prev_end = None;
                    }
                }
                p = p.stroke().line_dash(&[]);
            }

            if c.point_size >= 1.0 {
                let step = (projected.len() / 512).max(1);
                let d = c.point_size;
                let r = d * 0.5;
                p = p.fill_style(rgb_c(c.rgb[0], c.rgb[1], c.rgb[2]));
                for &(sx, sy) in projected.iter().step_by(step) {
                    if sx >= min_x && sx <= max_x && sy >= min_y && sy <= max_y {
                        p = p
                            .begin_path()
                            .round_rect(rect_bounds(sx - r, sy - r, d, d), px(r))
                            .fill();
                    }
                }
            }
        }
    }

    for (slot_key, tag, col_rgb, y_off) in [
        ("cursorA", "A", [124, 82, 204], 12.0_f32),
        ("cursorB", "B", [217, 119, 6], 30.0_f32),
    ] {
        if let Some(cx_val) = tab[slot_key].as_f64() {
            let cx = map_x(cx_val);
            if cx >= min_x && cx <= max_x {
                let badge_txt = format!("{tag}: {}s", format_eng_num(cx_val, x_span));
                let bw = 58.0_f32.max(badge_txt.len() as f32 * 6.8 + 10.0);
                let bx = (cx + 4.0).min(max_x - bw - 3.0);
                p = p
                    .stroke_style(rgb_c(col_rgb[0], col_rgb[1], col_rgb[2]))
                    .line_width(1.3)
                    .line_dash(&[px(5.0), px(3.0)])
                    .begin_path()
                    .move_to(cx, min_y)
                    .line_to(cx, max_y)
                    .stroke()
                    .line_dash(&[])
                    .fill_style(rgb_c(col_rgb[0], col_rgb[1], col_rgb[2]))
                    .begin_path()
                    .round_rect(rect_bounds(bx, min_y + y_off - 8.0, bw, 16.0), px(3.5))
                    .fill()
                    .font("600 10px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif")
                    .text_align(CanvasTextAlign::Center)
                    .text_baseline(CanvasTextBaseline::Middle)
                    .fill_style(rgb_c(255, 255, 255))
                    .fill_text(&badge_txt, bx + bw * 0.5, min_y + y_off);
            }
        }
    }

    let mut hover_readout = None;
    if let Some(hx_raw) = hover_px_x {
        let hx = hx_raw as f32;
        if hx >= min_x && hx <= max_x {
            let norm = f64::from(((hx - min_x) / pw).clamp(0.0, 1.0));
            let x_val = x_min + norm * x_span;

            p = p
                .stroke_style(rgba_c(muted[0], muted[1], muted[2], 0.65))
                .line_width(1.0)
                .line_dash(&[px(3.0), px(3.0)])
                .begin_path()
                .move_to(hx, min_y)
                .line_to(hx, max_y)
                .stroke()
                .line_dash(&[]);

            let mut items = Vec::new();
            for c in curves {
                let point = if let Some(read) = read_sample {
                    read(c, x_val).map(|(y, value)| (x_val, y, value))
                } else {
                    let idx = c.points.partition_point(|point| point[0] < x_val);
                    let neighbors = &c.points[idx.saturating_sub(1)..(idx + 1).min(c.points.len())];
                    neighbors
                        .iter()
                        .min_by(|a, b| (a[0] - x_val).abs().total_cmp(&(b[0] - x_val).abs()))
                        .map(|&[x, sy_v]| {
                            let y_sp = if c.right_axis { y2_span } else { y1_span };
                            let val_txt = if bars.is_some() {
                                bars::units(sy_v, &c.unit)
                            } else if c.line_width == 0.
                                && let Some(unit) = tab["xUnit"].as_str()
                            {
                                format!(
                                    "{} {} @ {} {unit}",
                                    format_eng_num(sy_v, y_sp),
                                    c.unit,
                                    format_eng_num(x, x_span)
                                )
                            } else if c.unit.is_empty() {
                                format_eng_num(sy_v, y_sp)
                            } else {
                                format!("{} {}", format_eng_num(sy_v, y_sp), c.unit)
                            };
                            (x, sy_v, val_txt)
                        })
                };
                if let Some((sx_v, sy_v, val_txt)) = point {
                    let dx = map_x(sx_v);
                    let dy = if c.right_axis {
                        map_y2(sy_v)
                    } else {
                        map_y1(sy_v)
                    };
                    if dx >= min_x && dx <= max_x && dy >= min_y && dy <= max_y {
                        p = p
                            .fill_style(rgb_c(surface[0], surface[1], surface[2]))
                            .begin_path()
                            .round_rect(rect_bounds(dx - 4.2, dy - 4.2, 8.4, 8.4), px(4.2))
                            .fill()
                            .fill_style(rgb_c(c.rgb[0], c.rgb[1], c.rgb[2]))
                            .begin_path()
                            .round_rect(rect_bounds(dx - 2.6, dy - 2.6, 5.2, 5.2), px(2.6))
                            .fill();
                    }
                    let color = format!("#{:02X}{:02X}{:02X}", c.rgb[0], c.rgb[1], c.rgb[2]);
                    if bars.is_some()
                        && matches!(c.unit.as_str(), "°C" | "℃")
                        && let Some(mean) = tab["means"][c.source_col.to_string()].as_f64()
                    {
                        items.push(SeriesReadoutItem {
                            label: format!("{}均值", c.label),
                            color: color.clone(),
                            value_text: bars::units(mean, &c.unit),
                        });
                    }
                    items.push(SeriesReadoutItem {
                        label: if bars.is_some() {
                            format!("{}幅值", c.label)
                        } else {
                            c.label.clone()
                        },
                        color,
                        value_text: val_txt,
                    });
                }
            }
            if !items.is_empty() {
                let x_txt = if let Some(columns) = bars {
                    let hz = if columns.bin > 0. {
                        (x_val / columns.bin).round() * columns.bin
                    } else {
                        x_val
                    };
                    format!("f = {}", bars::units(hz, "Hz"))
                } else if x_unit_lbl.contains("Hz") {
                    format!("f = {} Hz", format_eng_num(x_val, x_span))
                } else if let Some(unit) = tab["xUnit"].as_str() {
                    format!("ω = {} {unit}", format_eng_num(x_val, x_span))
                } else {
                    format!("t = {} s", format_eng_num(x_val, x_span))
                };
                if compact || x_unit_lbl.contains("Hz") {
                    let badge_w = ((x_txt.chars().count() as f32) * 6.8 + 14.0).min(pw);
                    if badge_w >= 62.0 {
                        let x = (hx - badge_w * 0.5).clamp(min_x, (max_x - badge_w).max(min_x));
                        p = p
                            .fill_style(rgb_c(fg[0], fg[1], fg[2]))
                            .begin_path()
                            .round_rect(rect_bounds(x, max_y + 1.0, badge_w, 17.0), px(4.0))
                            .fill()
                            .font("500 11px 'Consolas', monospace")
                            .text_align(CanvasTextAlign::Center)
                            .text_baseline(CanvasTextBaseline::Middle)
                            .fill_style(rgb_c(surface[0], surface[1], surface[2]))
                            .fill_text(&x_txt, x + badge_w * 0.5, max_y + 9.5);
                    }
                }
                hover_readout = Some(ChartHoverReadout {
                    x_text: x_txt,
                    items,
                });
            }
        }
    }

    let has_overview = curves.iter().any(|c| c.overview.len() >= 2);
    if has_overview && w > 420.0 && h > 195.0 {
        let mut ox = (
            tab["fullXMin"].as_f64().unwrap_or(f64::INFINITY),
            tab["fullXMax"].as_f64().unwrap_or(f64::NEG_INFINITY),
        );
        let mut oy1 = (f64::INFINITY, f64::NEG_INFINITY);
        let mut oy2 = (f64::INFINITY, f64::NEG_INFINITY);
        for c in curves {
            for &[tx, ty] in &c.overview {
                ox.0 = ox.0.min(tx);
                ox.1 = ox.1.max(tx);
                if c.right_axis {
                    oy2.0 = oy2.0.min(ty);
                    oy2.1 = oy2.1.max(ty);
                } else {
                    oy1.0 = oy1.0.min(ty);
                    oy1.1 = oy1.1.max(ty);
                }
            }
        }
        if ox.1 > ox.0 + 1e-6 {
            let qy1 = fitted_bounds(oy1.0, oy1.1);
            let qy2 = fitted_bounds(oy2.0, oy2.1);
            let mw = 144.0_f32;
            let mh = 50.0_f32;
            let mx = max_x - mw - 10.0;
            let my = max_y - mh - 10.0;

            p = p
                .fill_style(rgba_c(surface[0], surface[1], surface[2], 0.92))
                .begin_path()
                .round_rect(rect_bounds(mx, my, mw, mh), px(4.0))
                .fill()
                .stroke_style(rgb_c(border[0], border[1], border[2]))
                .line_width(1.0)
                .begin_path()
                .round_rect(rect_bounds(mx, my, mw, mh), px(4.0))
                .stroke();

            let ox_span = (ox.1 - ox.0).max(1e-9);
            let qy1_span = (qy1.1 - qy1.0).max(f64::MIN_POSITIVE);
            let qy2_span = (qy2.1 - qy2.0).max(f64::MIN_POSITIVE);

            for c in curves {
                if c.overview.len() < 2 {
                    continue;
                }
                let (ylo, ysp) = if c.right_axis {
                    (qy2.0, qy2_span)
                } else {
                    (qy1.0, qy1_span)
                };
                let pts: Vec<(f32, f32)> = c
                    .overview
                    .iter()
                    .map(|&[tx, ty]| {
                        (
                            mx + (((tx - ox.0) / ox_span).clamp(0.0, 1.0) as f32) * mw,
                            my + mh
                                - 3.0
                                - (((ty - ylo) / ysp).clamp(0.0, 1.0) as f32) * (mh - 6.0),
                        )
                    })
                    .collect();
                p = p
                    .stroke_style(rgba_c(c.rgb[0], c.rgb[1], c.rgb[2], 0.82))
                    .line_width(0.95)
                    .begin_path();
                for (i, &(px_x, px_y)) in simplify_poly(&pts, 0.35).iter().enumerate() {
                    if i == 0 {
                        p = p.move_to(px_x, px_y);
                    } else {
                        p = p.line_to(px_x, px_y);
                    }
                }
                p = p.stroke();
            }

            let vl =
                (mx + (((x_min - ox.0) / ox_span).clamp(0.0, 1.0) as f32) * mw).clamp(mx, mx + mw);
            let vr =
                (mx + (((x_max - ox.0) / ox_span).clamp(0.0, 1.0) as f32) * mw).clamp(mx, mx + mw);
            let vw = (vr - vl).max(3.0);
            p = p
                .fill_style(rgba_c(accent[0], accent[1], accent[2], 0.15))
                .fill_rect(vl, my, vw, mh)
                .stroke_style(rgb_c(accent[0], accent[1], accent[2]))
                .line_width(1.0)
                .begin_path()
                .move_to(vl, my)
                .line_to(vl, my + mh)
                .move_to((vl + vw).min(mx + mw), my)
                .line_to((vl + vw).min(mx + mw), my + mh)
                .stroke();
        }
    }

    if gutter > 0.0 {
        let mut tags = Vec::with_capacity(curves.len());
        for curve in curves {
            if let (Some(text), Some(&[x, value])) = (&curve.latest, curve.points.last()) {
                let y = if curve.right_axis {
                    map_y2(value)
                } else {
                    map_y1(value)
                };
                tags.push(EndpointTag {
                    text,
                    color: curve.rgb,
                    x: map_x(x),
                    y: y.clamp(min_y, max_y),
                });
            }
        }
        p = paint_tags(p, tags, max_x, min_y, max_y, gutter, is_dark);
    }
    if let (Some(readout), Some(hx)) = (&hover_readout, hover_axis)
        && pw > 194.
        && ph >= 54.
    {
        let width = (pw - 14.).min(230.);
        let x = if hx + 12. + width <= max_x - 5. {
            hx + 12.
        } else {
            (hx - width - 12.).max(min_x + 5.)
        };
        p = labels::paint_readout(p, &readout.items, x, min_y + 6., width, ph, is_dark);
    }
    (p, hover_readout)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn curve(right_axis: bool, points: Vec<[f64; 2]>) -> ScopeCurve {
        ScopeCurve {
            right_axis,
            points,
            unit: "rad".into(),
            label: String::new(),
            rgb: [0; 3],
            source_col: 0,
            pattern: CurvePattern::Solid,
            line_width: 1.,
            point_size: 0.,
            overview: vec![[0., -100.], [1., 100.]],
            normalization: None,
            latest: None,
        }
    }

    #[test]
    fn axis_fits_the_visible_encoder_signal_without_the_other_axis_or_history() {
        let curves = [
            curve(false, vec![[0., -3.], [1., 0.2188], [2., 0.2201], [3., 3.]]),
            curve(true, vec![[1., 48.], [2., 48.002]]),
            curve(false, vec![[1., f64::NAN], [2., f64::INFINITY]]),
        ];
        let (lo, hi) = time_axis_bounds(&curves, false, 1., 2.);
        assert!(lo < 0.2188 && hi > 0.2201);
        assert!((0.8..0.9).contains(&(0.0013 / (hi - lo))));
        let (low, high) = time_axis_bounds(&curves, true, 1., 2.);
        assert!(low < 48. && high > 48.002 && high - low < 0.0025);
        let (low, high) = time_axis_bounds(&curves, false, 0., 3.);
        assert!(low < -3. && high > 3.);
    }

    #[test]
    fn auto_range_handles_empty_flat_and_small_signals() {
        assert_eq!(time_axis_bounds(&[], false, 0., 1.), (-1., 1.));
        for value in [0., -3., 1e6] {
            let (lo, hi) = fitted_bounds(value, value);
            assert!(lo.is_finite() && lo < value && value < hi && hi.is_finite());
        }
        let (lo, hi) = fitted_bounds(-1e-8, 1e-8);
        assert!(lo < -1e-8 && hi > 1e-8 && hi - lo < 2.5e-8);
    }
}
