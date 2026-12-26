mod geometry;
pub use geometry::clip_seg;
mod pdo;
mod scope;
mod slider;
mod waveform;

pub use pdo::*;
pub use scope::*;
pub use slider::*;
pub use waveform::*;

use crate::ui::theme::pal;
use nsh_core::{
    Rgba,
    canvas::{CanvasTextAlign, CanvasTextBaseline, LineCap, LineJoin},
    element::Painter,
    geometry::{Bounds, Point, Size, px},
};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct SeriesReadoutItem {
    pub label: String,
    pub color: String,
    pub value_text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChartHoverReadout {
    pub x_text: String,
    pub items: Vec<SeriesReadoutItem>,
}

pub fn format_eng_num(v: f64, span: f64) -> String {
    if !v.is_finite() {
        return "-".into();
    }
    let abs_v = v.abs();
    if abs_v < 1e-12 {
        return "0".into();
    }
    let ref_scale = span.abs().max(abs_v);
    if ref_scale >= 10_000.0 || ref_scale < 0.001 {
        format!("{v:.2e}")
    } else if span.abs() < 0.02 {
        format!("{v:.4}")
    } else if span.abs() < 0.2 {
        format!("{v:.3}")
    } else if span.abs() < 20.0 {
        format!("{v:.2}")
    } else if span.abs() < 200.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.0}")
    }
}

pub fn rgb_c(r: u8, g: u8, b: u8) -> Rgba {
    Rgba {
        r: f32::from(r) / 255.0,
        g: f32::from(g) / 255.0,
        b: f32::from(b) / 255.0,
        a: 1.0,
    }
}

pub fn rgba_c(r: u8, g: u8, b: u8, a: f32) -> Rgba {
    Rgba {
        r: f32::from(r) / 255.0,
        g: f32::from(g) / 255.0,
        b: f32::from(b) / 255.0,
        a: a.clamp(0.0, 1.0),
    }
}

fn mix_rgb(a: [u8; 3], b: [u8; 3], t_b: f32) -> [u8; 3] {
    let t = t_b.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    [
        (f32::from(a[0]) * inv + f32::from(b[0]) * t).round() as u8,
        (f32::from(a[1]) * inv + f32::from(b[1]) * t).round() as u8,
        (f32::from(a[2]) * inv + f32::from(b[2]) * t).round() as u8,
    ]
}

pub fn rect_bounds(x: f32, y: f32, w: f32, h: f32) -> Bounds<nsh_core::geometry::Points> {
    Bounds::new(
        Point::new(px(x), px(y)),
        Size::new(px(w.max(0.0)), px(h.max(0.0))),
    )
}

fn parse_hex_or_palette(hex: Option<&str>, is_dark: bool, idx: usize) -> [u8; 3] {
    if let Some(s) = hex.map(str::trim)
        && s.len() == 7
        && s.starts_with('#')
        && !matches!(
            s.to_ascii_uppercase().as_str(),
            "#2563EB" | "#3B82F6" | "#D97706" | "#F59E0B" | "#16A34A" | "#10B981"
        )
        && let Ok(v) = u32::from_str_radix(&s[1..], 16)
    {
        return [
            ((v >> 16) & 0xFF) as u8,
            ((v >> 8) & 0xFF) as u8,
            (v & 0xFF) as u8,
        ];
    }
    pal::scope_rgb(is_dark, idx)
}

fn minimum_sparkline_span(unit: &str) -> f64 {
    match unit {
        "rad" => 0.02,
        "A" => 0.2,
        "N·m" | "Nm" => 0.5,
        _ => 1.0,
    }
}
