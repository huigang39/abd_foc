use super::*;

fn x_range(tab: &Value) -> (f64, f64) {
    let series = tab["series"].as_array();
    let mut x_min = tab["xMin"].as_f64().unwrap_or(f64::INFINITY);
    let mut x_max = tab["xMax"].as_f64().unwrap_or(f64::NEG_INFINITY);
    if (!x_min.is_finite() || !x_max.is_finite())
        && let Some(arr) = series
    {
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
    if !x_min.is_finite() || !x_max.is_finite() {
        x_min = 0.0;
        x_max = 2.0;
    } else if (x_max - x_min).abs() < 1e-6 {
        x_min -= 0.5;
        x_max += 0.5;
    }
    (x_min, x_max)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurvePattern {
    Solid,
    Dashed,
    Dotted,
}

#[derive(Clone, PartialEq)]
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

#[derive(Clone)]
pub struct SharedScopePlot(pub std::rc::Rc<ScopePlot>);

impl PartialEq for SharedScopePlot {
    fn eq(&self, other: &Self) -> bool {
        std::rc::Rc::ptr_eq(&self.0, &other.0) || *self.0 == *other.0
    }
}

impl std::ops::Deref for SharedScopePlot {
    type Target = ScopePlot;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl ScopePlot {
    pub fn x_range(&self) -> (f64, f64) {
        x_range(&self.axes)
    }
}

pub fn scope_color(hex: Option<&str>, is_dark: bool, index: usize) -> [u8; 3] {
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
