use super::*;

fn x_range(tab: &Value) -> (f64, f64) {
    let series = tab["series"].as_array();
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
    (x_min, x_max)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CurvePattern {
    Solid,
    Dashed,
    Dotted,
}

#[derive(PartialEq)]
pub struct ScopeCurve {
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
pub struct ScopePlot {
    pub axes: Value,
    pub curves: Vec<ScopeCurve>,
}

impl ScopePlot {
    pub(crate) fn x_range(&self) -> (f64, f64) {
        x_range(&self.axes)
    }
}

pub(crate) fn scope_color(hex: Option<&str>, is_dark: bool, index: usize) -> [u8; 3] {
    parse_hex_or_palette(hex, is_dark, index)
}

pub(super) fn parse_explicit_hex(hex: &str) -> Option<[u8; 3]> {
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
            let pts = channel_points(&s["points"]);
            let ov = channel_points(&s["overview"]);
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

    let (min, max) = x_range(tab);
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

fn channel_points(value: &Value) -> Vec<[f64; 2]> {
    let Some(samples) = value.as_array() else {
        return Vec::new();
    };
    let mut points = Vec::with_capacity(samples.len());
    for sample in samples {
        if let (Some(x), Some(y)) = (
            sample.get(0).and_then(Value::as_f64),
            sample.get(1).and_then(Value::as_f64),
        ) && x.is_finite()
            && y.is_finite()
        {
            points.push([x, y]);
        }
    }
    points
}
