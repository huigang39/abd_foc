use crate::{
    svg_canvas::{ChartHoverReadout, SeriesReadoutItem, format_eng_num},
    theme::pal,
};
use nsh_core::{
    Rgba,
    canvas::{CanvasTextAlign, CanvasTextBaseline, LineCap, LineJoin},
    element::Painter,
    geometry::{Bounds, Point, Size, px},
};
use serde_json::Value;

fn rgb_c(r: u8, g: u8, b: u8) -> Rgba {
    Rgba {
        r: f32::from(r) / 255.0,
        g: f32::from(g) / 255.0,
        b: f32::from(b) / 255.0,
        a: 1.0,
    }
}

fn rgba_c(r: u8, g: u8, b: u8, a: f32) -> Rgba {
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

fn rect_bounds(x: f32, y: f32, w: f32, h: f32) -> Bounds<nsh_core::geometry::Points> {
    Bounds::new(Point::new(px(x), px(y)), Size::new(px(w.max(0.0)), px(h.max(0.0))))
}

fn parse_hex_or_palette(hex: Option<&str>, is_dark: bool, idx: usize) -> [u8; 3] {
    // Prefer GPUI `abd_foc`'s signature 9-channel scope palette for coherent light/dark contrast,
    // unless a custom non-default hex was explicitly specified.
    if let Some(s) = hex.map(str::trim)
        && s.len() == 7
        && s.starts_with('#')
        && !matches!(
            s.to_ascii_uppercase().as_str(),
            "#2563EB" | "#3B82F6" | "#D97706" | "#F59E0B" | "#16A34A" | "#10B981"
        )
        && let Ok(v) = u32::from_str_radix(&s[1..], 16)
    {
        return [((v >> 16) & 0xFF) as u8, ((v >> 8) & 0xFF) as u8, (v & 0xFF) as u8];
    }
    pal::scope_rgb(is_dark, idx)
}

/// Measures a 7-segment LCD string using GPUI `abd_foc`'s exact character metrics (`toolkit/paint.rs:125`).
fn measure_digital_lcd(size: f32, text: &str) -> f32 {
    text.chars()
        .map(|c| if c == '.' { size * 0.34 } else { size * 0.816 })
        .sum()
}

/// Draws a right-aligned 7-segment `Digital-7 Mono` numeric readout with tight circular decimal dots
/// and subtle unlit `8` ghost segments, keeping decimal points aligned across rows.
fn draw_digital_lcd_text_right(
    mut p: Painter,
    right_x: f32,
    min_left_x: f32,
    center_y: f32,
    size: f32,
    value: &str,
    fg: [u8; 3],
    ghost_alpha: f32,
) -> Painter {
    let total_w = measure_digital_lcd(size, value);
    let mut x = (right_x - total_w).max(min_left_x);
    let font_px = (size * 1.66).clamp(11.0, 36.0);
    let font_spec =
        format!("400 {font_px:.1}px Digital-7, 'Digital-7 Mono', -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif");

    p = p
        .font(&font_spec)
        .text_align(CanvasTextAlign::Center)
        .text_baseline(CanvasTextBaseline::Middle);

    for ch in value.chars() {
        if ch == '.' {
            let d = (size * 0.21).max(2.2);
            let dot_x = x + size * 0.17 - d * 0.5;
            let dot_y = center_y + size * 0.44 - d * 0.5;
            p = p
                .fill_style(rgb_c(fg[0], fg[1], fg[2]))
                .begin_path()
                .round_rect(rect_bounds(dot_x, dot_y, d, d), px(d * 0.5))
                .fill();
            x += size * 0.34;
            continue;
        }
        let cell_w = size * 0.816;
        let cx = x + cell_w * 0.5;
        if ghost_alpha > 0.005 && (ch.is_ascii_digit() || ch == '-') {
            p = p
                .fill_style(rgba_c(fg[0], fg[1], fg[2], ghost_alpha))
                .fill_text("8", cx, center_y + 0.5);
        }
        let s = ch.to_ascii_uppercase().to_string();
        p = p
            .fill_style(rgb_c(fg[0], fg[1], fg[2]))
            .fill_text(&s, cx, center_y + 0.5);
        x += cell_w;
    }
    p
}

fn minimum_sparkline_span(unit: &str) -> f64 {
    match unit {
        "rad" => 0.02,
        "A" => 0.2,
        "N·m" | "Nm" => 0.5,
        _ => 1.0,
    }
}

/// Renders one GPUI `abd_foc` PDO row (`baa1227:app/src/views/operation/telemetry.rs:368-460`):
/// Left tinted 7-segment LCD digital readout tile + Right live mini-waveform sparkline!
pub fn paint_lcd_pdo_row(
    width: f32,
    height: f32,
    value_text: &str,
    unit: &str,
    points: &[[f64; 2]],
    color_idx: usize,
    color_hex: Option<&str>,
    active_on_scope: bool,
    is_dark: bool,
) -> Painter {
    let w = width.max(150.0);
    let h = height.max(32.0);
    let surface = if is_dark { [22, 27, 37] } else { [255, 255, 255] };
    let bg = if is_dark { [15, 19, 27] } else { [243, 245, 248] };
    let border = if is_dark { [44, 52, 66] } else { [220, 224, 230] };
    let fg = if is_dark { [227, 232, 240] } else { [40, 48, 59] };

    let ch_rgb = parse_hex_or_palette(color_hex, is_dark, color_idx);
    let tile_bg = mix_rgb(ch_rgb, surface, if is_dark { 0.72 } else { 0.74 });
    let tile_w = (w * 0.47).clamp(88.0, 140.0).min(w * 0.58);

    let mut p = Painter::new();

    // 1. Left tinted LCD readout tile
    p = p
        .fill_style(rgb_c(tile_bg[0], tile_bg[1], tile_bg[2]))
        .begin_path()
        .round_rect(rect_bounds(0.0, 0.0, tile_w, h), px(5.0))
        .fill();

    if active_on_scope {
        p = p
            .stroke_style(rgba_c(ch_rgb[0], ch_rgb[1], ch_rgb[2], 0.55))
            .line_width(1.0)
            .begin_path()
            .round_rect(rect_bounds(0.5, 0.5, tile_w - 1.0, h - 1.0), px(4.5))
            .stroke();
    }

    let is_digital = !value_text.is_empty()
        && value_text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'));

    if is_digital {
        let unit_w = measure_digital_lcd(1.0, value_text).max(1.0);
        let size = 18.8_f32.min((tile_w - 13.5) / unit_w).max(10.5);
        p = draw_digital_lcd_text_right(
            p,
            tile_w - 7.5,
            6.0,
            h * 0.5,
            size,
            value_text,
            fg,
            if is_dark { 0.07 } else { 0.055 },
        );
    } else {
        let size = 13.0_f32
            .min((tile_w - 12.0) / (value_text.chars().count().max(1) as f32 * 0.65))
            .max(10.0);
        p = p
            .font(&format!("600 {size:.1}px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif"))
            .text_align(CanvasTextAlign::Right)
            .text_baseline(CanvasTextBaseline::Middle)
            .fill_style(rgb_c(fg[0], fg[1], fg[2]))
            .fill_text(value_text, tile_w - 8.0, h * 0.5);
    }

    // 2. Right mini-waveform sparkline box
    let gx = tile_w + 6.0;
    let gy = 1.5;
    let gw = (w - gx).max(12.0);
    let gh = (h - 3.0).max(10.0);

    p = p
        .fill_style(rgb_c(bg[0], bg[1], bg[2]))
        .begin_path()
        .round_rect(rect_bounds(gx, gy, gw, gh), px(3.5))
        .fill();

    let finite: Vec<[f64; 2]> = points
        .iter()
        .copied()
        .filter(|pt| pt[0].is_finite() && pt[1].is_finite())
        .collect();

    if finite.len() >= 2 {
        let t0 = finite.first().unwrap()[0];
        let t1 = finite.last().unwrap()[0];
        let t_span = (t1 - t0).max(1e-9);
        let lo_raw = finite.iter().map(|v| v[1]).fold(f64::INFINITY, f64::min);
        let hi_raw = finite
            .iter()
            .map(|v| v[1])
            .fold(f64::NEG_INFINITY, f64::max);
        let min_span = minimum_sparkline_span(unit);
        let raw_span = ((hi_raw - lo_raw) * 1.25).max(min_span).max(1e-4);
        // Quantize span & center to smooth discrete steps so 1-LSB noise never causes sparkline Y-scale twitching!
        let exp10 = 10.0_f64.powf(raw_span.log10().floor());
        let norm_sp = raw_span / exp10;
        let nice_mult = if norm_sp <= 1.0 {
            1.0
        } else if norm_sp <= 1.5 {
            1.5
        } else if norm_sp <= 2.0 {
            2.0
        } else if norm_sp <= 3.0 {
            3.0
        } else if norm_sp <= 5.0 {
            5.0
        } else if norm_sp <= 7.5 {
            7.5
        } else {
            10.0
        };
        let span = (nice_mult * exp10).max(min_span);
        let center_step = (span * 0.10).max(1e-6);
        let center = (((hi_raw + lo_raw) * 0.5) / center_step).round() * center_step;
        let low = center - span * 0.5;

        // Faint midline
        p = p
            .stroke_style(rgba_c(border[0], border[1], border[2], 0.45))
            .line_width(0.7)
            .begin_path()
            .move_to(gx + 2.0, gy + gh * 0.5)
            .line_to(gx + gw - 2.0, gy + gh * 0.5)
            .stroke();

        let project = |pt: [f64; 2]| -> (f32, f32) {
            let nx = ((pt[0] - t0) / t_span).clamp(0.0, 1.0) as f32;
            let ny = ((pt[1] - low) / span).clamp(0.0, 1.0) as f32;
            (gx + 2.5 + nx * (gw - 5.0).max(1.0), gy + gh - 3.5 - ny * (gh - 7.0).max(1.0))
        };

        p = p
            .stroke_style(rgb_c(ch_rgb[0], ch_rgb[1], ch_rgb[2]))
            .line_width(1.35)
            .line_cap(LineCap::Round)
            .line_join(LineJoin::Round)
            .begin_path();

        for (i, &pt) in finite.iter().enumerate() {
            let (px_x, px_y) = project(pt);
            if i == 0 {
                p = p.move_to(px_x, px_y);
            } else {
                p = p.line_to(px_x, px_y);
            }
        }
        p = p.stroke();
    } else {
        p = p
            .stroke_style(rgb_c(border[0], border[1], border[2]))
            .line_width(1.0)
            .begin_path()
            .move_to(gx + 4.0, h * 0.5)
            .line_to(gx + gw - 4.0, h * 0.5)
            .stroke();
    }

    p
}

pub fn pdo_tile_tinted_rgb(
    color_idx: usize,
    color_hex: Option<&str>,
    is_dark: bool,
) -> ([u8; 3], [u8; 3]) {
    let surface = if is_dark { [22, 27, 37] } else { [255, 255, 255] };
    let ch_rgb = parse_hex_or_palette(color_hex, is_dark, color_idx);
    let tile_bg = mix_rgb(ch_rgb, surface, if is_dark { 0.72 } else { 0.74 });
    (tile_bg, ch_rgb)
}

/// Renders the 60 FPS mini-waveform sparkline box on the right side of a PDO readout row!
pub fn paint_pdo_sparkline_canvas(
    width: f32,
    height: f32,
    unit: &str,
    points: &[[f64; 2]],
    color_idx: usize,
    color_hex: Option<&str>,
    is_dark: bool,
) -> Painter {
    let w = width.max(24.0);
    let h = height.max(24.0);
    let bg = if is_dark { [15, 19, 27] } else { [243, 245, 248] };
    let border = if is_dark { [44, 52, 66] } else { [220, 224, 230] };
    let ch_rgb = parse_hex_or_palette(color_hex, is_dark, color_idx);

    let mut p = Painter::new()
        .fill_style(rgb_c(bg[0], bg[1], bg[2]))
        .begin_path()
        .round_rect(rect_bounds(0.0, 0.5, w, h - 1.0), px(4.5))
        .fill();

    let finite: Vec<[f64; 2]> = points
        .iter()
        .copied()
        .filter(|pt| pt[0].is_finite() && pt[1].is_finite())
        .collect();

    if finite.len() >= 2 {
        let t0 = finite.first().unwrap()[0];
        let t1 = finite.last().unwrap()[0];
        let t_span = (t1 - t0).max(1e-9);
        let lo_raw = finite.iter().map(|v| v[1]).fold(f64::INFINITY, f64::min);
        let hi_raw = finite
            .iter()
            .map(|v| v[1])
            .fold(f64::NEG_INFINITY, f64::max);
        let min_span = minimum_sparkline_span(unit);
        let raw_span = ((hi_raw - lo_raw) * 1.25).max(min_span).max(1e-4);
        // Quantize span & center to smooth discrete steps so 1-LSB noise never causes sparkline Y-scale twitching!
        let exp10 = 10.0_f64.powf(raw_span.log10().floor());
        let norm_sp = raw_span / exp10;
        let nice_mult = if norm_sp <= 1.0 {
            1.0
        } else if norm_sp <= 1.5 {
            1.5
        } else if norm_sp <= 2.0 {
            2.0
        } else if norm_sp <= 3.0 {
            3.0
        } else if norm_sp <= 5.0 {
            5.0
        } else if norm_sp <= 7.5 {
            7.5
        } else {
            10.0
        };
        let span = (nice_mult * exp10).max(min_span);
        let center_step = (span * 0.10).max(1e-6);
        let center = (((hi_raw + lo_raw) * 0.5) / center_step).round() * center_step;
        let low = center - span * 0.5;

        p = p
            .stroke_style(rgba_c(border[0], border[1], border[2], 0.45))
            .line_width(0.7)
            .begin_path()
            .move_to(2.0, h * 0.5)
            .line_to(w - 2.0, h * 0.5)
            .stroke();

        let project = |pt: [f64; 2]| -> (f32, f32) {
            let nx = ((pt[0] - t0) / t_span).clamp(0.0, 1.0) as f32;
            let ny = ((pt[1] - low) / span).clamp(0.0, 1.0) as f32;
            (
                2.5 + nx * (w - 5.0).max(1.0),
                h - 3.5 - ny * (h - 7.0).max(1.0),
            )
        };

        p = p
            .stroke_style(rgb_c(ch_rgb[0], ch_rgb[1], ch_rgb[2]))
            .line_width(1.35)
            .line_cap(LineCap::Round)
            .line_join(LineJoin::Round)
            .begin_path();

        for (i, &pt) in finite.iter().enumerate() {
            let (px_x, px_y) = project(pt);
            if i == 0 {
                p = p.move_to(px_x, px_y);
            } else {
                p = p.line_to(px_x, px_y);
            }
        }
        p = p.stroke();
    } else {
        p = p
            .stroke_style(rgb_c(border[0], border[1], border[2]))
            .line_width(1.0)
            .begin_path()
            .move_to(4.0, h * 0.5)
            .line_to(w - 4.0, h * 0.5)
            .stroke();
    }

    p
}

/// Live preview of the excitation waveform generator (`baa1227:app/src/views/operation/waveform.rs:195`).
pub fn paint_waveform_preview_canvas(
    width: f32,
    height: f32,
    shape: &str,
    amp: f64,
    offset: f64,
    freq_hz: f64,
    is_dark: bool,
) -> Painter {
    let w = width.max(180.0);
    let h = height.max(90.0);
    let surface = if is_dark { [22, 27, 37] } else { [255, 255, 255] };
    let bg = if is_dark { [15, 19, 27] } else { [243, 245, 248] };
    let border = if is_dark { [44, 52, 66] } else { [220, 224, 230] };
    let muted = if is_dark { [142, 152, 170] } else { [107, 116, 130] };
    let accent = if is_dark { [179, 150, 239] } else { [124, 82, 204] };

    let f = freq_hz.abs().max(0.05);
    let duration = (2.0 / f).max(0.002);
    let pad_l = 44.0_f32;
    let pad_r = 8.0_f32;
    let pad_t = 8.0_f32;
    let pad_b = 18.0_f32;
    let pw = (w - pad_l - pad_r).max(40.0);
    let ph = (h - pad_t - pad_b).max(32.0);

    let y_span = (amp.abs() * 2.3).max(0.4);
    let y_lo = offset - y_span * 0.5;
    let y_hi = offset + y_span * 0.5;

    let mut p = Painter::new()
        .fill_style(rgb_c(surface[0], surface[1], surface[2]))
        .begin_path()
        .round_rect(rect_bounds(0.0, 0.0, w, h), px(6.0))
        .fill()
        .fill_style(rgb_c(bg[0], bg[1], bg[2]))
        .begin_path()
        .round_rect(rect_bounds(pad_l, pad_t, pw, ph), px(4.0))
        .fill()
        .stroke_style(rgb_c(border[0], border[1], border[2]))
        .line_width(1.0)
        .begin_path()
        .round_rect(rect_bounds(pad_l, pad_t, pw, ph), px(4.0))
        .stroke();

    // Dashed grid + Y ticks
    p = p
        .font("400 10px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif")
        .fill_style(rgb_c(muted[0], muted[1], muted[2]));
    for i in 0..=2 {
        let frac = i as f32 / 2.0;
        let gy = pad_t + ph - frac * ph;
        if i == 1 {
            p = p
                .stroke_style(rgba_c(border[0], border[1], border[2], 0.7))
                .line_width(0.8)
                .line_dash(&[px(3.0), px(3.0)])
                .begin_path()
                .move_to(pad_l, gy)
                .line_to(pad_l + pw, gy)
                .stroke()
                .line_dash(&[]);
        }
        let v = y_lo + f64::from(frac) * (y_hi - y_lo);
        p = p
            .text_align(CanvasTextAlign::Right)
            .text_baseline(CanvasTextBaseline::Middle)
            .fill_text(&format_eng_num(v, y_span), pad_l - 5.0, gy);
    }

    p = p
        .text_baseline(CanvasTextBaseline::Top)
        .text_align(CanvasTextAlign::Left)
        .fill_text("0s", pad_l, pad_t + ph + 3.0)
        .text_align(CanvasTextAlign::Right)
        .fill_text(&format!("{}s", format_eng_num(duration, duration)), pad_l + pw, pad_t + ph + 3.0);

    let samples = 180usize;
    p = p
        .stroke_style(rgb_c(accent[0], accent[1], accent[2]))
        .line_width(1.65)
        .line_cap(LineCap::Round)
        .line_join(LineJoin::Round)
        .begin_path();

    for i in 0..=samples {
        let frac = i as f64 / samples as f64;
        let t = frac * duration;
        let phase = (t * f).fract();
        let wave = match shape {
            "square" => {
                if phase < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            "triangle" => {
                if phase < 0.25 {
                    phase * 4.0
                } else if phase < 0.75 {
                    2.0 - phase * 4.0
                } else {
                    phase * 4.0 - 4.0
                }
            }
            "sawtooth" | "trapezoid" => 2.0 * phase - 1.0,
            "chirp" => {
                let inst_f = f * (1.0 + 2.5 * frac);
                (std::f64::consts::TAU * inst_f * t).sin()
            }
            _ => (std::f64::consts::TAU * f * t).sin(),
        };
        let y = offset + amp * wave;
        let sx = pad_l + (frac as f32) * pw;
        let sy = pad_t + ph - (((y - y_lo) / (y_hi - y_lo)).clamp(0.0, 1.0) as f32) * ph;
        if i == 0 {
            p = p.move_to(sx, sy);
        } else {
            p = p.line_to(sx, sy);
        }
    }
    p.stroke()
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

fn clip_seg(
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
    let mut stack = vec![(0usize, points.len() - 1)];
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
    let has_right = series.is_some_and(|arr| arr.iter().any(|s| s["yAxis"].as_str() == Some("right")));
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

struct ParsedCurve {
    label: String,
    unit: String,
    rgb: [u8; 3],
    right_axis: bool,
    dashed: bool,
    points: Vec<[f64; 2]>,
    overview: Vec<[f64; 2]>,
}

/// Renders the main oscilloscope plot natively via `nsh_core::element::Painter` (CGContext / Direct2D / Cairo),
/// faithfully reproducing GPUI `abd_foc`'s `paint_panel` (`tools/rtscope/src/render/plot.rs`) including:
/// - GPUI 9-color scope palette (`SCOPE_LIGHT_PALETTE` / `SCOPE_DARK_PALETTE`)
/// - `Maple Mono CN` monospace axes, top inline curve legend, dashed 5x5 grid
/// - Dual Y-axis support, trigger threshold badge, A/B cursors, hover crosshair with ringed dots
/// - Bottom-right Overview Minimap (`146 x 52px`) showing full buffered history & active viewport!
pub fn paint_oscilloscope_canvas(
    tab: &Value,
    width: f64,
    height: f64,
    is_dark: bool,
    hover_px_x: Option<f64>,
) -> (Painter, Option<ChartHoverReadout>) {
    let w = (width as f32).max(260.0);
    let h = (height as f32).max(160.0);

    let surface = if is_dark { [22, 27, 37] } else { [255, 255, 255] };
    let plot_bg = if is_dark { [15, 19, 27] } else { [246, 248, 251] };
    let border = if is_dark { [44, 52, 66] } else { [220, 224, 230] };
    let fg = if is_dark { [227, 232, 240] } else { [40, 48, 59] };
    let muted = if is_dark { [142, 152, 170] } else { [107, 116, 130] };
    let accent = if is_dark { [179, 150, 239] } else { [124, 82, 204] };

    let mut curves = Vec::new();
    if let Some(arr) = tab["series"].as_array() {
        for (i, s) in arr.iter().enumerate() {
            let c_idx = s["colorIndex"].as_u64().map(|v| v as usize).unwrap_or(i);
            let rgb = parse_hex_or_palette(s["color"].as_str(), is_dark, c_idx);
            let right_axis = s["yAxis"].as_str() == Some("right");
            let dashed = s["dashed"].as_bool().unwrap_or(false);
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
            curves.push(ParsedCurve {
                label: short,
                unit,
                rgb,
                right_axis,
                dashed,
                points: pts,
                overview: ov,
            });
        }
    }

    let has_right = curves.iter().any(|c| c.right_axis);
    let has_points = curves.iter().any(|c| !c.points.is_empty());
    let pad_l = 66.0_f32;
    let pad_r = if has_right { 62.0_f32 } else { 14.0_f32 };
    let pad_t = 30.0_f32;
    let pad_b = 35.0_f32;
    let pw = (w - pad_l - pad_r).max(60.0);
    let ph = (h - pad_t - pad_b).max(50.0);
    let min_x = pad_l;
    let min_y = pad_t;
    let max_x = pad_l + pw;
    let max_y = pad_t + ph;

    let (_, _, x_min, x_max) = scope_plot_x_bounds(tab, width);
    let x_span = (x_max - x_min).max(1e-9);

    let compute_y_range = |right: bool| -> (f64, f64) {
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        let mut min_flr = 0.02_f64;
        for c in curves.iter().filter(|c| c.right_axis == right) {
            min_flr = min_flr.max(minimum_sparkline_span(&c.unit) * 0.25);
            for &[_, y] in &c.points {
                lo = lo.min(y);
                hi = hi.max(y);
            }
        }
        if !lo.is_finite() || !hi.is_finite() {
            (-1.0, 1.0)
        } else {
            let raw_span = ((hi - lo) * 1.20).max(min_flr).max(0.02);
            let exp10 = 10.0_f64.powf(raw_span.log10().floor());
            let norm = raw_span / exp10;
            let mult = if norm <= 1.0 {
                1.0
            } else if norm <= 1.5 {
                1.5
            } else if norm <= 2.0 {
                2.0
            } else if norm <= 3.0 {
                3.0
            } else if norm <= 5.0 {
                5.0
            } else if norm <= 7.5 {
                7.5
            } else {
                10.0
            };
            let span = mult * exp10;
            let c_step = (span * 0.05).max(1e-6);
            let center = (((hi + lo) * 0.5) / c_step).round() * c_step;
            (center - span * 0.5, center + span * 0.5)
        }
    };

    let (y1_min, y1_max) = if tab["scaleMode"].as_str() == Some("normalized") {
        (-105.0, 105.0)
    } else {
        compute_y_range(false)
    };
    let (y2_min, y2_max) = compute_y_range(true);
    let y1_span = (y1_max - y1_min).max(1e-9);
    let y2_span = (y2_max - y2_min).max(1e-9);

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

    // Top Header: Inline Legend (XY axis labels omitted unless explicitly provided)
    let y1_lbl = tab["yLabel"].as_str().unwrap_or("").trim();
    if !y1_lbl.is_empty() {
        p = p
            .font("600 11px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif")
            .text_baseline(CanvasTextBaseline::Middle)
            .text_align(CanvasTextAlign::Left)
            .fill_style(rgb_c(muted[0], muted[1], muted[2]))
            .fill_text(&format!("◀ {y1_lbl}"), 10.0, 15.0);
    }

    let y2_lbl_opt = tab["y2Label"].as_str().map(str::trim).filter(|s| !s.is_empty());
    if has_right && let Some(y2_lbl) = y2_lbl_opt {
        p = p
            .font("600 11px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif")
            .text_baseline(CanvasTextBaseline::Middle)
            .text_align(CanvasTextAlign::Right)
            .fill_style(rgb_c(muted[0], muted[1], muted[2]))
            .fill_text(&format!("{y2_lbl} ▶"), w - 10.0, 15.0);
    }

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
    for c in &curves {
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
            .line_width(2.2)
            .line_cap(LineCap::Round);
        if c.dashed {
            p = p.line_dash(&[px(4.5), px(3.0)]);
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

    // 5x5 Dashed Grid + Y1 & Y2 Ticks (exact `tools/rtscope/src/render/plot.rs:469-534`)
    p = p.font("400 11px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif");
    for i in 0..=5 {
        let frac = i as f64 / 5.0;
        let gy = max_y - (frac as f32) * ph;
        if i > 0 && i < 5 {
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
        let lbl1 = format_tick_label(v1, y1_span / 5.0);
        p = p
            .text_align(CanvasTextAlign::Right)
            .text_baseline(CanvasTextBaseline::Middle)
            .fill_style(rgb_c(muted[0], muted[1], muted[2]))
            .fill_text(&lbl1, min_x - 7.0, gy);

        if has_right {
            let v2 = y2_min + frac * y2_span;
            let lbl2 = format_tick_label(v2, y2_span / 5.0);
            p = p
                .text_align(CanvasTextAlign::Left)
                .fill_style(rgb_c(muted[0], muted[1], muted[2]))
                .fill_text(&lbl2, max_x + 7.0, gy);
        }
    }

    let x_ticks = ((pw / 115.0).floor() as usize).clamp(4, 8);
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

    let x_unit_lbl = tab["xLabel"].as_str().unwrap_or("").trim();
    if !x_unit_lbl.is_empty() {
        p = p
            .font("500 10.5px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif")
            .text_align(CanvasTextAlign::Center)
            .text_baseline(CanvasTextBaseline::Bottom)
            .fill_style(rgb_c(muted[0], muted[1], muted[2]))
            .fill_text(x_unit_lbl, min_x + pw * 0.5, h - 2.0);
    }

    // Zero Y1 reference line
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
        return (p, None);
    }

    // Trigger threshold & locked time marker
    if let Some(trig) = tab.get("triggerMarker").filter(|v| v.is_object()) {
        if let Some(lvl) = trig["level"].as_f64() {
            let ty = map_y1(lvl);
            if ty >= min_y && ty <= max_y {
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
                    .round_rect(rect_bounds(min_x + 2.0, ty - 7.0, 14.0, 14.0), px(3.0))
                    .fill()
                    .font("700 9.5px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif")
                    .text_align(CanvasTextAlign::Center)
                    .text_baseline(CanvasTextBaseline::Middle)
                    .fill_style(rgb_c(24, 24, 27))
                    .fill_text("T", min_x + 9.0, ty);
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

    // Curves (`1.85px` anti-aliased polylines, simplified & clipped)
    for c in &curves {
        if c.points.len() < 2 {
            continue;
        }
        let projected: Vec<(f32, f32)> = c
            .points
            .iter()
            .map(|&[x, y]| {
                (
                    map_x(x),
                    if c.right_axis { map_y2(y) } else { map_y1(y) },
                )
            })
            .collect();
        let dec = simplify_poly(&projected, 0.3);

        p = p
            .stroke_style(rgb_c(c.rgb[0], c.rgb[1], c.rgb[2]))
            .line_width(1.85)
            .line_cap(LineCap::Round)
            .line_join(LineJoin::Round);
        if c.dashed {
            p = p.line_dash(&[px(7.0), px(4.0)]);
        }
        p = p.begin_path();
        let mut prev_end: Option<(f32, f32)> = None;
        for pair in dec.windows(2) {
            if let Some((a, b)) = clip_seg(pair[0], pair[1], min_x, min_y, max_x, max_y) {
                let cont = prev_end.is_some_and(|pe| (pe.0 - a.0).abs() < 0.25 && (pe.1 - a.1).abs() < 0.25);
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

    // A / B Measurement Cursors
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

    // Interactive Hover Crosshair + Ringed Sample Dots (`plot.rs:606-639`)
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
            for c in &curves {
                if let Some(&[sx_v, sy_v]) = c
                    .points
                    .iter()
                    .min_by(|a, b| (a[0] - x_val).abs().total_cmp(&(b[0] - x_val).abs()))
                {
                    let dx = map_x(sx_v);
                    let dy = if c.right_axis { map_y2(sy_v) } else { map_y1(sy_v) };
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
                    let y_sp = if c.right_axis { y2_span } else { y1_span };
                    let val_txt = if c.unit.is_empty() {
                        format_eng_num(sy_v, y_sp)
                    } else {
                        format!("{} {}", format_eng_num(sy_v, y_sp), c.unit)
                    };
                    items.push(SeriesReadoutItem {
                        label: c.label.clone(),
                        color: format!("#{:02X}{:02X}{:02X}", c.rgb[0], c.rgb[1], c.rgb[2]),
                        value_text: val_txt,
                    });
                }
            }
            if !items.is_empty() {
                let x_txt = if x_unit_lbl.contains("Hz") {
                    format!("f = {} Hz", format_eng_num(x_val, x_span))
                } else {
                    format!("t = {} s", format_eng_num(x_val, x_span))
                };
                hover_readout = Some(ChartHoverReadout {
                    x_text: x_txt,
                    items,
                });
            }
        }
    }

    // Bottom-Right Overview Minimap (`plot.rs:641-689`) — per-axis quantized Y range for zero twitching!
    let has_overview = curves.iter().any(|c| c.overview.len() >= 2);
    if has_overview && w > 420.0 && h > 195.0 {
        let mut ox = (
            tab["fullXMin"].as_f64().unwrap_or(f64::INFINITY),
            tab["fullXMax"].as_f64().unwrap_or(f64::NEG_INFINITY),
        );
        let mut oy1 = (f64::INFINITY, f64::NEG_INFINITY);
        let mut oy2 = (f64::INFINITY, f64::NEG_INFINITY);
        for c in &curves {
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
        let quantize_ov_y = |(lo, hi): (f64, f64), fallback: (f64, f64)| -> (f64, f64) {
            if !lo.is_finite() || !hi.is_finite() {
                return fallback;
            }
            let raw_sp = ((hi - lo) * 1.20).max((fallback.1 - fallback.0).abs()).max(0.05);
            let e10 = 10.0_f64.powf(raw_sp.log10().floor());
            let nm = raw_sp / e10;
            let mult = if nm <= 1.0 {
                1.0
            } else if nm <= 2.0 {
                2.0
            } else if nm <= 5.0 {
                5.0
            } else {
                10.0
            };
            let sp = mult * e10;
            let c_st = (sp * 0.10).max(1e-6);
            let ctr = (((hi + lo) * 0.5) / c_st).round() * c_st;
            (ctr - sp * 0.5, ctr + sp * 0.5)
        };
        if ox.1 > ox.0 + 1e-6 {
            let qy1 = quantize_ov_y(oy1, (y1_min, y1_max));
            let qy2 = quantize_ov_y(oy2, (y2_min, y2_max));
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
            let qy1_span = (qy1.1 - qy1.0).max(1e-9);
            let qy2_span = (qy2.1 - qy2.0).max(1e-9);

            for c in &curves {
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

            let vl = (mx + (((x_min - ox.0) / ox_span).clamp(0.0, 1.0) as f32) * mw).clamp(mx, mx + mw);
            let vr = (mx + (((x_max - ox.0) / ox_span).clamp(0.0, 1.0) as f32) * mw).clamp(mx, mx + mw);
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

    (p, hover_readout)
}

/// Renders `value_slider_box`'s entire bipolar track, center zero tick, fill bar, cursor edge,
/// numeric readout, unit, and `‹›` arrows in a single GPU CoreGraphics pass (zero Taffy relayouts!).
pub fn paint_value_slider_canvas(
    width: f32,
    height: f32,
    val: f64,
    span: f64,
    vis_bounds: Option<(f64, f64)>,
    unit: &str,
    dragging: bool,
    hovered: bool,
    is_dark: bool,
) -> Painter {
    let w = width.max(60.0);
    let h = height.max(28.0);
    let sp = span.abs().max(1e-6);
    let (origin_frac, frac) = if let Some((lo, hi)) = vis_bounds {
        let range = (hi - lo).abs().max(1e-6);
        let f = ((val - lo) / range).clamp(0.0, 1.0) as f32;
        let orig = if lo <= 0.0 && hi >= 0.0 {
            ((-lo) / range).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        (orig, f)
    } else {
        (0.5_f32, (((val + sp) / (2.0 * sp)).clamp(0.0, 1.0)) as f32)
    };

    let bg = if is_dark { [51, 53, 59] } else { [243, 244, 247] };
    let border = if dragging {
        if is_dark { [158, 201, 68] } else { [140, 186, 34] }
    } else if hovered {
        if is_dark { [76, 80, 90] } else { [180, 182, 188] }
    } else if is_dark {
        [49, 52, 58]
    } else {
        [202, 203, 205]
    };
    let primary = if is_dark { [196, 236, 106] } else { [140, 192, 29] };
    let tick_c = if is_dark { [92, 96, 106] } else { [186, 189, 196] };
    let text_pri = if is_dark { [238, 239, 241] } else { [16, 19, 25] };
    let text_mut = if is_dark { [154, 158, 165] } else { [95, 99, 106] };

    let mut p = Painter::new();

    // 1. Track background
    p = p
        .fill_style(rgb_c(bg[0], bg[1], bg[2]))
        .begin_path()
        .round_rect(rect_bounds(0.0, 0.0, w, h), px(7.0))
        .fill();

    // 2. Fill from `origin_frac * w` to `frac * w`
    if (frac - origin_frac).abs() > 0.0015 {
        let x0 = (w * origin_frac.min(frac)).clamp(1.0, w - 1.0);
        let x1 = (w * origin_frac.max(frac)).clamp(1.0, w - 1.0);
        let fill_alpha = if dragging {
            0.28
        } else if hovered {
            0.22
        } else {
            0.16
        };
        if x1 > x0 + 0.5 {
            p = p
                .fill_style(rgba_c(primary[0], primary[1], primary[2], fill_alpha))
                .fill_rect(x0, 1.0, x1 - x0, h - 2.0);
        }
    }

    // 3. Zero tick — ONLY drawn when `0` strictly lies inside a bipolar slider (`0.05 < origin_frac < 0.95`)!
    if origin_frac > 0.05 && origin_frac < 0.95 {
        let zero_x = (w * origin_frac).round();
        p = p
            .fill_style(rgba_c(tick_c[0], tick_c[1], tick_c[2], 0.65))
            .fill_rect(zero_x - 0.5, 5.0, 1.0, (h - 10.0).max(4.0));
    }

    // 4. Cursor edge bar
    if (frac - origin_frac).abs() > 0.0015 || dragging {
        let cx = (w * frac).clamp(2.0, w - 2.0);
        let bar_alpha = if dragging {
            0.95
        } else if hovered {
            0.74
        } else {
            0.50
        };
        p = p
            .fill_style(rgba_c(primary[0], primary[1], primary[2], bar_alpha))
            .begin_path()
            .round_rect(rect_bounds(cx - 1.0, 2.5, 2.0, (h - 5.0).max(6.0)), px(1.0))
            .fill();
    }

    // 5. Crisp border
    p = p
        .stroke_style(rgb_c(border[0], border[1], border[2]))
        .line_width(1.0)
        .begin_path()
        .round_rect(rect_bounds(0.5, 0.5, w - 1.0, h - 1.0), px(6.5))
        .stroke();

    // 6. Value text + SI unit + `‹›` scrub indicator (collision-free even in compact boxes!)
    let (val_txt, unit_txt) = if val.abs() >= 1000.0 || (!dragging && val != 0.0 && val.abs() <= 0.001)
    {
        let (t, u_disp, _) = crate::format::format_si_scaled(Some(val), unit);
        (t, u_disp)
    } else {
        let max_dec = if w < 115.0 {
            if val.abs() >= 100.0 {
                1usize
            } else if val.abs() >= 10.0 {
                2usize
            } else {
                3usize
            }
        } else {
            4usize
        };
        let decimals = ((4.0 - sp.log10().floor()).clamp(1.0, 4.0) as usize).min(max_dec);
        let raw = format!("{val:.decimals$}");
        let trimmed = raw.trim_end_matches('0').trim_end_matches('.');
        let clean = if trimmed.is_empty() || trimmed == "-0" {
            "0".to_owned()
        } else {
            trimmed.to_owned()
        };
        let norm_u = if unit == "kHz" { "KHz" } else { unit };
        (clean, norm_u.to_owned())
    };

    let arrow_alpha = if dragging || hovered { 0.90 } else { 0.45 };
    let arrow_right_x = w - 6.5;
    let unit_right_x = w - 19.5;
    let unit_est_w = if unit_txt.is_empty() {
        0.0
    } else {
        unit_txt
            .chars()
            .map(|c| if c.is_ascii() { 6.8_f32 } else { 11.5_f32 })
            .sum::<f32>()
            + 4.0
    };
    let avail_val_w = (unit_right_x - unit_est_w - 11.0).max(22.0);
    let val_base_w = (val_txt.chars().count().max(1) as f32) * 7.6;
    let val_font_px = if val_base_w <= avail_val_w {
        12.8_f32
    } else {
        (12.8 * (avail_val_w / val_base_w)).clamp(10.0, 12.8)
    };

    p = p
        .font(&format!(
            "600 {val_font_px:.1}px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif"
        ))
        .text_align(CanvasTextAlign::Left)
        .text_baseline(CanvasTextBaseline::Middle)
        .fill_style(rgb_c(text_pri[0], text_pri[1], text_pri[2]))
        .fill_text(&val_txt, 8.5, h * 0.5);

    p = p
        .font("500 11.0px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif")
        .text_align(CanvasTextAlign::Right)
        .fill_style(rgba_c(text_mut[0], text_mut[1], text_mut[2], arrow_alpha))
        .fill_text("‹›", arrow_right_x, h * 0.5);

    if !unit_txt.is_empty() {
        p = p
            .fill_style(rgb_c(text_mut[0], text_mut[1], text_mut[2]))
            .fill_text(&unit_txt, unit_right_x, h * 0.5);
    }

    p
}

#[derive(Clone, Copy, Debug)]
pub struct FocTimingViewport {
    /// Visible window start in normalized PWM carrier periods (`u = t / T_pwm`).
    pub u_start: f64,
    /// Visible window span in normalized PWM carrier periods (`0.04 ..= 12.0`).
    pub u_span: f64,
    /// Normalized live scanline phase `0.0 .. 1.0` sweeping across the viewport.
    pub anim_frac: f64,
    /// Sinusoidal SVPWM modulation phase (radians) advancing smoothly over time.
    pub mod_phase: f64,
    /// Whether live animation is running.
    pub playing: bool,
    /// Optional mouse hover X coordinate in canvas points.
    pub hover_x: Option<f32>,
}

impl Default for FocTimingViewport {
    fn default() -> Self {
        Self {
            u_start: -0.14,
            u_span: 2.28,
            anim_frac: 0.25,
            mod_phase: 0.35,
            playing: true,
            hover_x: None,
        }
    }
}

pub type PwmTimingViewport = FocTimingViewport;

#[derive(Clone, Debug)]
pub struct PwmTimingLabels {
    pub isr_name: String,
    pub isr_track_title: String,
    pub isr_track_subtitle: String,
    pub u_fund_label: String,
    pub stages: [(String, String); 4],
}

impl Default for PwmTimingLabels {
    fn default() -> Self {
        Self {
            isr_name: "FOC ISR".into(),
            isr_track_title: "电流环 ISR".into(),
            isr_track_subtitle: "变换 → PI → SVPWM".into(),
            u_fund_label: "U 基波".into(),
            stages: [
                ("采样变换".into(), "变换".into()),
                ("d/q PI".into(), "PI".into()),
                ("SVPWM".into(), "PWM".into()),
                ("CCR 装载".into(), "CCR".into()),
            ],
        }
    }
}

pub fn pwm_timing_plot_x_bounds(width: f32) -> (f32, f32) {
    foc_timing_plot_x_bounds(width)
}

pub fn paint_pwm_timing_canvas(
    width: f32,
    height: f32,
    pwm_hz: f64,
    current_div: u32,
    deadtime_ns: f64,
    vp: PwmTimingViewport,
    _labels: &PwmTimingLabels,
    is_dark: bool,
) -> Painter {
    paint_foc_timing_canvas(width, height, pwm_hz, current_div, deadtime_ns, vp, is_dark)
}

pub fn foc_timing_plot_x_bounds(width: f32) -> (f32, f32) {
    let w = width.max(420.0);
    let pad_l = 112.0_f32;
    let pad_r = 18.0_f32;
    (pad_l, (w - pad_l - pad_r).max(180.0))
}

fn format_foc_freq_upper(hz: f64) -> String {
    if hz >= 1e6 {
        format!("{:.2} MHz", hz / 1e6)
    } else if hz >= 1e3 {
        format!("{:.1} KHz", hz / 1e3)
    } else {
        format!("{hz:.0} Hz")
    }
}

fn format_time_us_smart(t_us: f64, step_us: f64) -> String {
    if step_us < 0.25 {
        format!("{:.0} ns", t_us * 1000.0)
    } else if step_us < 1.0 {
        format!("{t_us:.2} μs")
    } else if step_us < 5.0 {
        format!("{t_us:.1} μs")
    } else if (t_us - t_us.round()).abs() < 0.05 {
        format!("{:.0} μs", t_us)
    } else {
        format!("{t_us:.1} μs")
    }
}

/// Renders an interactive, zoomable, draggable, and dynamically animated 2D CoreGraphics
/// 3-phase SVPWM carrier-fundamental modulation & FOC current-loop ISR timing oscilloscope:
/// - Track 1: Symmetric high-frequency PWM triangle carrier (`CNT`) × 3-phase 120°-shifted SVPWM
///            saddle-wave fundamentals (`U 基波`, `V 基波`, `W 基波`) + sampled `CCR_U/V/W` hold steps
/// - Track 2..4: 3-phase center-aligned gate outputs (`PWM_U`, `PWM_V`, `PWM_W`) + deadtime `t_d`,
///               vertically aligned to every carrier × fundamental crossing (`V0(000) ↔ V7(111)`)
/// - Track 5: `ADC 采样` triggered by `TRGO` at `CNT = ARR` (`V0(000)` zero-vector center)
/// - Track 6: `电流环 ISR` (`变换 → d/q PI → SVPWM → CCR 装载 ↗`)
pub fn paint_foc_timing_canvas(
    width: f32,
    height: f32,
    pwm_hz: f64,
    current_div: u32,
    deadtime_ns: f64,
    vp: FocTimingViewport,
    is_dark: bool,
) -> Painter {
    let w = width.max(420.0);
    let h = height.max(320.0);
    let eff_pwm_hz = if pwm_hz.is_finite() && pwm_hz >= 100.0 {
        pwm_hz
    } else {
        20_000.0
    };
    let div = current_div.clamp(1, 8);
    let t_pwm_us = 1_000_000.0 / eff_pwm_hz;
    let foc_hz = eff_pwm_hz / f64::from(div);
    let t_foc_us = t_pwm_us * f64::from(div);
    let dt_ns = if deadtime_ns.is_finite() && deadtime_ns >= 0.0 {
        deadtime_ns
    } else {
        500.0
    };

    let bg = if is_dark { [26, 29, 35] } else { [241, 242, 245] };
    let card_bg = if is_dark { [31, 34, 40] } else { [255, 255, 255] };
    let border = if is_dark { [49, 52, 58] } else { [202, 203, 205] };
    let grid_c = if is_dark { [45, 48, 54] } else { [228, 228, 231] };
    let text_pri = if is_dark { [238, 239, 241] } else { [16, 19, 25] };
    let text_mut = if is_dark { [154, 158, 165] } else { [95, 99, 106] };

    // Distinct high-contrast engineering colors for Carrier vs 3-Phase U / V / W + NSH Gallery accents
    let carrier_rgb = if is_dark { [210, 215, 224] } else { [76, 82, 94] };
    let u_rgb = if is_dark { [112, 166, 255] } else { [45, 98, 218] }; // U phase: Cobalt Blue
    let v_rgb = if is_dark { [94, 214, 142] } else { [30, 148, 82] }; // V phase: Emerald Green
    let w_rgb = if is_dark { [255, 180, 68] } else { [202, 108, 12] }; // W phase: Warm Amber
    let brand_rgb = if is_dark { [200, 242, 109] } else { [74, 132, 10] }; // Citrus/Olive brand
    let violet_rgb = if is_dark { [185, 162, 255] } else { [110, 86, 196] };
    let coral = if is_dark { [255, 97, 112] } else { [212, 58, 74] };

    let mut p = Painter::new();
    p = p
        .fill_style(rgb_c(bg[0], bg[1], bg[2]))
        .begin_path()
        .round_rect(rect_bounds(0.0, 0.0, w, h), px(7.0))
        .fill()
        .stroke_style(rgb_c(border[0], border[1], border[2]))
        .line_width(1.0)
        .begin_path()
        .round_rect(rect_bounds(0.5, 0.5, w - 1.0, h - 1.0), px(6.5))
        .stroke();

    let (pad_l, plot_w) = foc_timing_plot_x_bounds(w);
    let pad_t = 46.0_f32;
    let pad_b = 24.0_f32;
    let plot_h = (h - pad_t - pad_b).max(220.0);
    let plot_x0 = pad_l;
    let plot_x1 = pad_l + plot_w;

    let u_span = vp.u_span.clamp(0.04, 24.0) as f32;
    let u_min = vp.u_start as f32;
    let u_max = u_min + u_span;
    let u_to_x = |u: f32| -> f32 { plot_x0 + ((u - u_min) / u_span) * plot_w };
    let x_to_u = |x: f32| -> f32 { u_min + ((x - plot_x0) / plot_w) * u_span };

    // 3-phase 120°-shifted SVPWM saddle-wave fundamental modulation (`马鞍波`: min-max zero-sequence injection)
    // 10 carrier cycles per 360° electrical fundamental cycle so both fundamental envelope & carrier intersections are clear!
    const N_CARRIER_PER_FUND: f64 = 7.5;
    const MOD_INDEX: f64 = 0.82;
    let svpwm_fund_at = |u_val: f64| -> [f32; 3] {
        let theta = (u_val / N_CARRIER_PER_FUND) * std::f64::consts::TAU + vp.mod_phase;
        let vu = 0.5 * MOD_INDEX * theta.cos();
        let vv = 0.5 * MOD_INDEX * (theta - 2.0 * std::f64::consts::FRAC_PI_3).cos();
        let vw = 0.5 * MOD_INDEX * (theta + 2.0 * std::f64::consts::FRAC_PI_3).cos();
        let vmax = vu.max(vv).max(vw);
        let vmin = vu.min(vv).min(vw);
        let voff = -0.5 * (vmax + vmin);
        let gain = 2.0 / 3.0_f64.sqrt();
        [
            (0.5 + gain * (vu + voff)).clamp(0.08, 0.92) as f32,
            (0.5 + gain * (vv + voff)).clamp(0.08, 0.92) as f32,
            (0.5 + gain * (vw + voff)).clamp(0.08, 0.92) as f32,
        ]
    };

    // Double-buffered zero-order-hold compare values `(CCR_U, CCR_V, CCR_W)` latched per `1:div` FOC epoch
    let ccr_for_cycle = |cyc: i32| -> [f32; 3] {
        let foc_cyc = cyc.div_euclid(div as i32) * (div as i32);
        svpwm_fund_at(f64::from(foc_cyc) + 0.5 * f64::from(div))
    };

    // Symmetric triangle carrier `CNT(u)`: `1.0 (ARR)` at `u = k` (`V0(000)` center) -> `0.0` at `u = k + 0.5` (`V7(111)` center) -> `1.0` at `u = k + 1`.
    // Comparator `调制波 CCR_x > 载波 CNT => PWM_x = HIGH` gives pulse width `duty = CCR_x` centered at `k + 0.5`!
    let tri_val = |u: f32| -> f32 { (1.0 - 2.0 * u.rem_euclid(1.0)).abs() };

    let scan_u = u_min + (vp.anim_frac.rem_euclid(1.0) as f32) * u_span;
    let probe_u = vp
        .hover_x
        .filter(|hx| *hx >= plot_x0 && *hx <= plot_x1)
        .map(x_to_u)
        .unwrap_or(scan_u);

    // Row 1 (`y = 14`): Top timing summary + Live instant 3-phase probe badge
    let summary = format!(
        "载波 PWM: {} (T = {:.1} μs)  ·  电流环: {} (T_foc = {:.1} μs, 1:{div} V0 触发)  ·  死区: {:.0} ns",
        format_foc_freq_upper(eff_pwm_hz),
        t_pwm_us,
        format_foc_freq_upper(foc_hz),
        t_foc_us,
        dt_ns
    );
    p = p
        .font("600 10.6px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif")
        .text_align(CanvasTextAlign::Left)
        .text_baseline(CanvasTextBaseline::Middle)
        .fill_style(rgb_c(text_mut[0], text_mut[1], text_mut[2]))
        .fill_text(&summary, 12.0, 14.0);

    {
        let p_cyc = probe_u.floor() as i32;
        let [du, dv, dw] = ccr_for_cycle(p_cyc);
        let foc_base = (p_cyc.div_euclid(div as i32) * (div as i32)) as f32;
        let rel_foc = (probe_u - foc_base) / (div as f32);
        let stage_name = if rel_foc < 0.17 {
            "ADC 采样"
        } else if rel_foc < 0.36 {
            "编码器/变换"
        } else if rel_foc < 0.61 {
            "d/q 电流 PI"
        } else if rel_foc < 0.81 {
            "SVPWM 调制"
        } else if rel_foc < 0.96 {
            "CCR 装载"
        } else {
            "空闲余量"
        };
        let readout = format!(
            "t = {:.1} μs · U {:.0}% / V {:.0}% / W {:.0}% · {stage_name}",
            f64::from(probe_u) * t_pwm_us,
            du * 100.0,
            dv * 100.0,
            dw * 100.0,
        );
        p = p
            .font("600 10.4px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif")
            .text_align(CanvasTextAlign::Right)
            .fill_style(rgb_c(brand_rgb[0], brand_rgb[1], brand_rgb[2]))
            .fill_text(&readout, plot_x1, 14.0);
    }

    // Row 2 (`y = 33`): Dedicated color legend strip above plot box (zero waveform collision!)
    {
        let legend_items: [(&str, [u8; 3], bool); 5] = [
            ("三角载波 CNT", carrier_rgb, false),
            ("U 相基波 (SVPWM)", u_rgb, false),
            ("V 相基波", v_rgb, false),
            ("W 相基波", w_rgb, false),
            ("CCR 采样阶梯", text_mut, true),
        ];
        let mut lx = plot_x0;
        for (lbl, col, dashed) in legend_items {
            if lx + 95.0 > plot_x1 - 74.0 {
                break;
            }
            p = p
                .stroke_style(rgb_c(col[0], col[1], col[2]))
                .line_width(if dashed { 1.3 } else { 2.1 })
                .line_cap(LineCap::Round);
            if dashed {
                p = p.line_dash(&[px(3.5), px(2.5)]);
            }
            p = p
                .begin_path()
                .move_to(lx, 33.0)
                .line_to(lx + 14.0, 33.0)
                .stroke()
                .line_dash(&[])
                .font("500 10.0px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif")
                .text_align(CanvasTextAlign::Left)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_style(rgb_c(text_pri[0], text_pri[1], text_pri[2]))
                .fill_text(lbl, lx + 18.0, 33.0);
            let char_w: f32 = lbl
                .chars()
                .map(|ch| if ch.is_ascii() { 6.3 } else { 11.2 })
                .sum();
            lx += 20.0 + char_w + 15.0;
        }
        // Deadtime swatch on far right of legend strip
        p = p
            .fill_style(rgba_c(coral[0], coral[1], coral[2], 0.36))
            .fill_rect(plot_x1 - 62.0, 28.5, 10.0, 9.0)
            .font("500 10.0px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif")
            .text_align(CanvasTextAlign::Left)
            .fill_style(rgb_c(text_mut[0], text_mut[1], text_mut[2]))
            .fill_text("死区 t_d", plot_x1 - 48.0, 33.0);
    }

    // 6 vertical synchronized tracks inside `plot_h`
    let tr1_top = pad_t + 4.0;
    let tr1_h = plot_h * 0.34;
    let tr1_bot = tr1_top + tr1_h;

    let tr2_top = tr1_bot + 7.0;
    let tr2_h = plot_h * 0.104;
    let tr2_bot = tr2_top + tr2_h;

    let tr3_top = tr2_bot + 6.0;
    let tr3_h = plot_h * 0.104;
    let tr3_bot = tr3_top + tr3_h;

    let tr4_top = tr3_bot + 6.0;
    let tr4_h = plot_h * 0.104;
    let tr4_bot = tr4_top + tr4_h;

    let tr5_top = tr4_bot + 7.0;
    let tr5_h = plot_h * 0.095;
    let tr5_bot = tr5_top + tr5_h;

    let tr6_top = tr5_bot + 7.0;
    let tr6_h = (pad_t + plot_h - tr6_top - 3.0).max(24.0);
    let tr6_bot = tr6_top + tr6_h;

    // Plot area background card
    p = p
        .fill_style(rgb_c(card_bg[0], card_bg[1], card_bg[2]))
        .begin_path()
        .round_rect(rect_bounds(plot_x0, pad_t, plot_w, plot_h), px(5.0))
        .fill();

    // Horizontal track separators
    for y_sep in [
        tr1_bot + 3.5,
        tr2_bot + 3.0,
        tr3_bot + 3.0,
        tr4_bot + 3.5,
        tr5_bot + 3.5,
    ] {
        p = p
            .stroke_style(rgb_c(grid_c[0], grid_c[1], grid_c[2]))
            .line_width(1.0)
            .begin_path()
            .move_to(plot_x0 + 1.0, y_sep)
            .line_to(plot_x1 - 1.0, y_sep)
            .stroke();
    }

    // Track 1 50% zero-modulation reference midline
    let carrier_y = |norm: f32| -> f32 { tr1_bot - 4.0 - norm.clamp(0.0, 1.0) * (tr1_h - 10.0) };
    let mid_y = carrier_y(0.5);
    p = p
        .stroke_style(rgba_c(grid_c[0], grid_c[1], grid_c[2], 0.9))
        .line_width(0.8)
        .line_dash(&[px(3.0), px(3.0)])
        .begin_path()
        .move_to(plot_x0 + 1.0, mid_y)
        .line_to(plot_x1 - 1.0, mid_y)
        .stroke()
        .line_dash(&[]);

    // Vertical V0(000) & V7(111) carrier half-cycle guide lines inside `[u_min, u_max]`
    let hs_min = (u_min * 2.0).ceil() as i32;
    let hs_max = (u_max * 2.0).floor() as i32;
    if hs_max - hs_min <= 56 {
        for hs in hs_min..=hs_max {
            let u = hs as f32 * 0.5;
            let x = u_to_x(u);
            if x < plot_x0 + 1.0 || x > plot_x1 - 1.0 {
                continue;
            }
            let is_v0_peak = hs.rem_euclid(2) == 0;
            let cyc_idx = hs.div_euclid(2);
            let is_trig = is_v0_peak && (cyc_idx.rem_euclid(div as i32) == 0);
            if !is_trig && hs_max - hs_min > 20 {
                continue;
            }
            let dash = if is_trig {
                [px(3.0), px(2.5)]
            } else {
                [px(2.0), px(3.0)]
            };
            p = p
                .stroke_style(if is_trig {
                    rgba_c(brand_rgb[0], brand_rgb[1], brand_rgb[2], 0.34)
                } else {
                    rgba_c(grid_c[0], grid_c[1], grid_c[2], 0.80)
                })
                .line_width(if is_trig { 1.05 } else { 0.75 })
                .line_dash(&dash)
                .begin_path()
                .move_to(x, pad_t + 2.0)
                .line_to(x, pad_t + plot_h - 2.0)
                .stroke()
                .line_dash(&[]);
        }
    }

    // Smart adaptive X-axis time ticks (`ns` when zoomed in, `μs` normally)
    {
        let span_us = f64::from(u_span) * t_pwm_us;
        let raw_step = (span_us / 6.0).max(0.05);
        let mag = 10.0_f64.powf(raw_step.log10().floor());
        let norm = raw_step / mag;
        let nice_mult = if norm <= 1.2 {
            1.0
        } else if norm <= 2.2 {
            2.0
        } else if norm <= 2.8 {
            2.5
        } else if norm <= 5.5 {
            5.0
        } else {
            10.0
        };
        let step_us = nice_mult * mag;
        let t_min_us = f64::from(u_min) * t_pwm_us;
        let t_max_us = f64::from(u_max) * t_pwm_us;
        let k_start = (t_min_us / step_us).ceil() as i64;
        let k_end = (t_max_us / step_us).floor() as i64;
        for k in k_start..=k_end {
            let t_us = (k as f64) * step_us;
            let u = (t_us / t_pwm_us) as f32;
            let x = u_to_x(u);
            if x < plot_x0 + 18.0 || x > plot_x1 - 18.0 {
                continue;
            }
            let lbl = format_time_us_smart(t_us, step_us);
            p = p
                .font("500 10.0px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif")
                .text_align(CanvasTextAlign::Center)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_style(rgb_c(text_mut[0], text_mut[1], text_mut[2]))
                .fill_text(&lbl, x, pad_t + plot_h + 12.5);
        }
    }

    let cyc_start = u_min.floor() as i32 - 1;
    let cyc_end = u_max.ceil() as i32 + 1;
    let phase_colors = [u_rgb, v_rgb, w_rgb];
    let pwm_tracks = [
        (0usize, tr2_top, tr2_bot, u_rgb),
        (1usize, tr3_top, tr3_bot, v_rgb),
        (2usize, tr4_top, tr4_bot, w_rgb),
    ];

    // 1. Track 1: Exact vertex-accurate symmetric PWM Triangle Carrier (`CNT: ARR -> 0 -> ARR`)
    {
        let v_hs_start = (u_min * 2.0).floor() as i32 - 1;
        let v_hs_end = (u_max * 2.0).ceil() as i32 + 1;
        p = p
            .stroke_style(rgba_c(
                carrier_rgb[0],
                carrier_rgb[1],
                carrier_rgb[2],
                if u_span > 14.0 { 0.62 } else { 0.85 },
            ))
            .line_width(if u_span > 14.0 { 1.15 } else { 1.55 })
            .line_join(LineJoin::Round)
            .line_cap(LineCap::Round);
        for hs in v_hs_start..v_hs_end {
            let u0 = hs as f32 * 0.5;
            let u1 = (hs + 1) as f32 * 0.5;
            let y0 = carrier_y(if hs.rem_euclid(2) == 0 { 1.0 } else { 0.0 });
            let y1 = carrier_y(if (hs + 1).rem_euclid(2) == 0 { 1.0 } else { 0.0 });
            if let Some(((cx0, cy0), (cx1, cy1))) = clip_seg(
                (u_to_x(u0), y0),
                (u_to_x(u1), y1),
                plot_x0,
                tr1_top - 2.0,
                plot_x1,
                tr1_bot + 2.0,
            ) {
                p = p.begin_path().move_to(cx0, cy0).line_to(cx1, cy1).stroke();
            }
        }
    }

    // 2. Track 1: Discrete zero-order-hold `CCR_U / CCR_V / CCR_W` steps (when `u_span <= 10.5`)
    if u_span <= 10.5 {
        for (ph, rgb) in phase_colors.iter().enumerate() {
            p = p
                .stroke_style(rgba_c(rgb[0], rgb[1], rgb[2], 0.58))
                .line_width(1.1)
                .line_dash(&[px(3.5), px(2.5)]);
            for cyc in cyc_start..=cyc_end {
                let u0 = (cyc as f32).max(u_min);
                let u1 = ((cyc + 1) as f32).min(u_max);
                if u1 > u0 {
                    let cy = carrier_y(ccr_for_cycle(cyc)[ph]);
                    p = p
                        .begin_path()
                        .move_to(u_to_x(u0), cy)
                        .line_to(u_to_x(u1), cy)
                        .stroke();
                }
                let boundary_u = (cyc + 1) as f32;
                if (cyc + 1).rem_euclid(div as i32) == 0
                    && boundary_u >= u_min
                    && boundary_u <= u_max
                {
                    let cy0 = carrier_y(ccr_for_cycle(cyc)[ph]);
                    let cy1 = carrier_y(ccr_for_cycle(cyc + 1)[ph]);
                    let bx = u_to_x(boundary_u);
                    p = p.begin_path().move_to(bx, cy0).line_to(bx, cy1).stroke();
                }
            }
            p = p.line_dash(&[]);
        }
    }

    // 3. Track 1: Smooth continuous 3-phase 120°-shifted SVPWM saddle-wave fundamentals (`U`, `V`, `W`)
    let n_fund_samples = 260usize;
    for (ph, rgb) in phase_colors.iter().enumerate() {
        p = p
            .stroke_style(rgb_c(rgb[0], rgb[1], rgb[2]))
            .line_width(2.05)
            .line_join(LineJoin::Round)
            .line_cap(LineCap::Round)
            .begin_path();
        for i in 0..=n_fund_samples {
            let frac = i as f32 / n_fund_samples as f32;
            let u = u_min + u_span * frac;
            let x = plot_x0 + plot_w * frac;
            let y = carrier_y(svpwm_fund_at(f64::from(u))[ph]);
            if i == 0 {
                p = p.move_to(x, y);
            } else {
                p = p.line_to(x, y);
            }
        }
        p = p.stroke();
    }

    // 4. Vertical projection drop-lines & intersection dots from Carrier × CCR_U/V/W down to PWM_U/V/W edges!
    if u_span <= 6.4 {
        for &(ph, pwm_top, _, rgb) in &pwm_tracks {
            for cyc in cyc_start..=cyc_end {
                let duty = ccr_for_cycle(cyc)[ph];
                let u_rise = cyc as f32 + 0.5 * (1.0 - duty);
                let u_fall = cyc as f32 + 0.5 * (1.0 + duty);
                let y_cross = carrier_y(duty);
                for u_edge in [u_rise, u_fall] {
                    let xe = u_to_x(u_edge);
                    if xe >= plot_x0 + 2.5 && xe <= plot_x1 - 2.5 {
                        p = p
                            .stroke_style(rgba_c(rgb[0], rgb[1], rgb[2], 0.25))
                            .line_width(0.9)
                            .line_dash(&[px(2.0), px(2.5)])
                            .begin_path()
                            .move_to(xe, y_cross + 3.0)
                            .line_to(xe, pwm_top + 3.0)
                            .stroke()
                            .line_dash(&[])
                            .fill_style(rgb_c(card_bg[0], card_bg[1], card_bg[2]))
                            .begin_path()
                            .round_rect(rect_bounds(xe - 3.3, y_cross - 3.3, 6.6, 6.6), px(3.3))
                            .fill()
                            .fill_style(rgb_c(rgb[0], rgb[1], rgb[2]))
                            .begin_path()
                            .round_rect(rect_bounds(xe - 2.3, y_cross - 2.3, 4.6, 4.6), px(2.3))
                            .fill();
                    }
                }
            }
        }
    }

    // 5. Tracks 2, 3, 4: Three-Phase Center-Aligned PWM Gate Pulses (`PWM_U`, `PWM_V`, `PWM_W`) + Deadtime `t_d`
    let dt_u = ((dt_ns / 1000.0) / t_pwm_us).clamp(0.008, 0.08) as f32;
    for &(ph, tr_top, tr_bot, rgb) in &pwm_tracks {
        let pwm_hi = tr_top + 3.5;
        let pwm_lo = tr_bot - 3.5;
        let mut gate_segs: Vec<((f32, f32), (f32, f32))> = Vec::new();
        let mut pulse_spans: Vec<(f32, f32, f32)> = Vec::new();
        let mut deadtime_rects: Vec<(f32, f32)> = Vec::new();
        let mut prev_u = cyc_start as f32;

        for cyc in cyc_start..=cyc_end {
            let duty = ccr_for_cycle(cyc)[ph];
            let u_rise = cyc as f32 + 0.5 * (1.0 - duty);
            let u_fall = cyc as f32 + 0.5 * (1.0 + duty);
            let xr = u_to_x(u_rise);
            let xf = u_to_x(u_fall);
            pulse_spans.push((xr, xf, duty));

            if u_span <= 10.5 {
                let x_dt_w = (u_to_x(u_rise + dt_u) - xr).max(2.0);
                deadtime_rects.push((xr, x_dt_w));
                deadtime_rects.push((xf - x_dt_w, x_dt_w));
            }

            let x_prev = u_to_x(prev_u);
            gate_segs.push(((x_prev, pwm_lo), (xr, pwm_lo)));
            gate_segs.push(((xr, pwm_lo), (xr, pwm_hi)));
            gate_segs.push(((xr, pwm_hi), (xf, pwm_hi)));
            gate_segs.push(((xf, pwm_hi), (xf, pwm_lo)));
            prev_u = u_fall;
        }
        gate_segs.push((
            (u_to_x(prev_u), pwm_lo),
            (u_to_x(cyc_end as f32 + 1.0), pwm_lo),
        ));

        // Soft phase-tinted HIGH pulse fill so 3-phase duty-cycle modulation stands out at every zoom level!
        for &(xr, xf, duty) in &pulse_spans {
            let cx0 = xr.max(plot_x0);
            let cx1 = xf.min(plot_x1);
            if cx1 > cx0 + 0.5 {
                p = p
                    .fill_style(rgba_c(
                        rgb[0],
                        rgb[1],
                        rgb[2],
                        if is_dark { 0.19 } else { 0.13 },
                    ))
                    .fill_rect(cx0, pwm_hi, cx1 - cx0, pwm_lo - pwm_hi);

                if u_span <= 6.5 && cx1 - cx0 >= 42.0 {
                    p = p
                        .font("600 9.0px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif")
                        .text_align(CanvasTextAlign::Center)
                        .text_baseline(CanvasTextBaseline::Middle)
                        .fill_style(rgba_c(rgb[0], rgb[1], rgb[2], 0.92))
                        .fill_text(
                            &format!("{:.0}%", duty * 100.0),
                            (cx0 + cx1) * 0.5,
                            (pwm_hi + pwm_lo) * 0.5,
                        );
                }
            }
        }

        // Deadtime `t_d` coral bands on rising & falling transitions
        for (dx, dw) in deadtime_rects {
            let cx0 = dx.max(plot_x0);
            let cx1 = (dx + dw).min(plot_x1);
            if cx1 > cx0 + 0.5 {
                p = p
                    .fill_style(rgba_c(coral[0], coral[1], coral[2], 0.34))
                    .fill_rect(cx0, pwm_hi, cx1 - cx0, pwm_lo - pwm_hi);
                if ph == 0 && cx1 - cx0 >= 44.0 {
                    p = p
                        .font("600 8.8px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif")
                        .text_align(CanvasTextAlign::Center)
                        .text_baseline(CanvasTextBaseline::Middle)
                        .fill_style(rgb_c(coral[0], coral[1], coral[2]))
                        .fill_text(
                            &format!("死区 {:.0}ns", dt_ns),
                            (cx0 + cx1) * 0.5,
                            (pwm_hi + pwm_lo) * 0.5,
                        );
                }
            }
        }

        // Crisp digital PWM gate waveform
        p = p
            .stroke_style(rgb_c(rgb[0], rgb[1], rgb[2]))
            .line_width(if u_span > 14.0 { 1.25 } else { 1.6 });
        for (a, b) in gate_segs {
            if let Some(((x0, y0), (x1, y1))) =
                clip_seg(a, b, plot_x0, tr_top, plot_x1, tr_bot)
            {
                p = p.begin_path().move_to(x0, y0).line_to(x1, y1).stroke();
            }
        }
    }

    // `V0(000)` peak trigger dots on Carrier (`CNT = ARR`, where all 3 `PWM_U/V/W == 0`)
    for cyc in cyc_start..=cyc_end {
        if cyc.rem_euclid(div as i32) == 0 {
            let vu = cyc as f32;
            let vx = u_to_x(vu);
            if vx >= plot_x0 + 3.0 && vx <= plot_x1 - 3.0 {
                let vy = carrier_y(1.0);
                let dist_scan = (scan_u - vu).abs();
                if vp.playing && dist_scan < 0.16 * (div as f32) {
                    let pulse = 1.0 - (dist_scan / (0.16 * div as f32)).clamp(0.0, 1.0);
                    let r = 4.5 + pulse * 5.5;
                    p = p
                        .stroke_style(rgba_c(
                            brand_rgb[0],
                            brand_rgb[1],
                            brand_rgb[2],
                            0.65 * pulse,
                        ))
                        .line_width(1.5)
                        .begin_path()
                        .round_rect(rect_bounds(vx - r, vy - r, r * 2.0, r * 2.0), px(r))
                        .stroke();
                }
                p = p
                    .fill_style(rgb_c(brand_rgb[0], brand_rgb[1], brand_rgb[2]))
                    .begin_path()
                    .round_rect(rect_bounds(vx - 3.2, vy - 3.2, 6.4, 6.4), px(3.2))
                    .fill();
            }
        }
    }

    // 6. Track 5 (`ADC 采样` at `V0(000)`) & Track 6 (`电流环 ISR` Pipeline)
    let foc_span_u = div as f32;
    let ep_start = cyc_start.div_euclid(div as i32);
    let ep_end = cyc_end.div_euclid(div as i32);
    for ep in ep_start..=ep_end {
        let trig_cyc = ep * (div as i32);
        let u_base = trig_cyc as f32;
        let x_trig = u_to_x(u_base);
        let next_trig_x = u_to_x(u_base + foc_span_u);
        if next_trig_x <= plot_x0 || x_trig >= plot_x1 {
            continue;
        }

        // Downward TRGO line from `V0(000)` zero-vector center into Track 5 ADC block
        if u_span <= 10.5 && x_trig >= plot_x0 + 1.0 && x_trig <= plot_x1 - 1.0 {
            p = p
                .stroke_style(rgba_c(brand_rgb[0], brand_rgb[1], brand_rgb[2], 0.55))
                .line_width(1.15)
                .begin_path()
                .move_to(x_trig, tr4_bot + 1.0)
                .line_to(x_trig, tr5_top + 2.0)
                .stroke();
        }

        // Track 5: ADC synchronous 3-phase current sampling window (`Iu / Iv / Iw`)
        let adc_u1 = u_base + 0.16 * foc_span_u;
        let epoch_px = (next_trig_x - x_trig).max(8.0);
        let adc_raw_x0 = x_trig;
        let adc_raw_x1 = u_to_x(adc_u1).max(adc_raw_x0 + 22.0_f32.min(epoch_px * 0.24));
        let adc_cx0 = adc_raw_x0.max(plot_x0 + 1.0);
        let adc_cx1 = adc_raw_x1.min(plot_x1 - 1.0);
        let adc_active = vp.playing && scan_u >= u_base && scan_u < adc_u1;
        if adc_cx1 > adc_cx0 + 1.5 {
            p = p
                .fill_style(rgba_c(
                    brand_rgb[0],
                    brand_rgb[1],
                    brand_rgb[2],
                    if adc_active {
                        0.40
                    } else if is_dark {
                        0.24
                    } else {
                        0.17
                    },
                ))
                .begin_path()
                .round_rect(
                    rect_bounds(adc_cx0, tr5_top + 2.0, adc_cx1 - adc_cx0, tr5_h - 4.0),
                    px(4.0),
                )
                .fill()
                .stroke_style(rgb_c(brand_rgb[0], brand_rgb[1], brand_rgb[2]))
                .line_width(if adc_active { 1.7 } else { 1.05 })
                .begin_path()
                .round_rect(
                    rect_bounds(adc_cx0, tr5_top + 2.0, adc_cx1 - adc_cx0, tr5_h - 4.0),
                    px(4.0),
                )
                .stroke();
            let adc_w = adc_cx1 - adc_cx0;
            if adc_w >= 26.0 {
                let adc_lbl = if adc_w >= 52.0 { "ADC 采样" } else { "ADC" };
                p = p
                    .font("600 9.2px -apple-system, 'PingFang SC', sans-serif")
                    .text_align(CanvasTextAlign::Center)
                    .text_baseline(CanvasTextBaseline::Middle)
                    .fill_style(rgb_c(brand_rgb[0], brand_rgb[1], brand_rgb[2]))
                    .fill_text(adc_lbl, (adc_cx0 + adc_cx1) * 0.5, (tr5_top + tr5_bot) * 0.5);
            }
        }

        // Track 6: Sequential FOC Current-Loop ISR Pipeline Blocks
        let isr_start_x = adc_raw_x1 + 2.5;
        let avail_isr_w = (next_trig_x - isr_start_x - 4.0).max(4.0);
        if avail_isr_w < 10.0 {
            continue;
        }
        let active_isr_w = avail_isr_w * 0.84;
        let stages: [(&str, &str, f32, [u8; 3]); 4] = [
            ("编码器/变换", "变换", 0.23, u_rgb),
            ("d/q 电流 PI", "PI", 0.30, violet_rgb),
            ("SVPWM 调制", "SVPWM", 0.26, w_rgb),
            ("CCR 装载 ↗", "装载↗", 0.21, v_rgb),
        ];

        let scan_x = u_to_x(scan_u);
        let mut cur_x = isr_start_x;
        let mut last_stage_end_x = cur_x;
        for (full_lbl, short_lbl, ratio, rgb) in stages {
            let sw = (active_isr_w * ratio - 2.0).max(2.5);
            let sx0 = cur_x;
            let sx1 = cur_x + sw;
            let cx0 = sx0.max(plot_x0 + 1.0);
            let cx1 = sx1.min(plot_x1 - 1.0);
            let is_stage_active = vp.playing && scan_x >= sx0 && scan_x <= sx1;
            if cx1 > cx0 + 1.5 {
                p = p
                    .fill_style(rgba_c(
                        rgb[0],
                        rgb[1],
                        rgb[2],
                        if is_stage_active {
                            0.40
                        } else if is_dark {
                            0.25
                        } else {
                            0.15
                        },
                    ))
                    .begin_path()
                    .round_rect(
                        rect_bounds(cx0, tr6_top + 2.0, cx1 - cx0, tr6_h - 4.0),
                        px(4.0),
                    )
                    .fill();
                if is_stage_active {
                    let prog_x1 = scan_x.clamp(cx0, cx1);
                    if prog_x1 > cx0 + 1.0 {
                        p = p
                            .fill_style(rgba_c(rgb[0], rgb[1], rgb[2], 0.28))
                            .begin_path()
                            .round_rect(
                                rect_bounds(cx0, tr6_top + 2.0, prog_x1 - cx0, tr6_h - 4.0),
                                px(4.0),
                            )
                            .fill();
                    }
                }
                p = p
                    .stroke_style(rgba_c(
                        rgb[0],
                        rgb[1],
                        rgb[2],
                        if is_stage_active { 1.0 } else { 0.82 },
                    ))
                    .line_width(if is_stage_active { 1.7 } else { 1.0 })
                    .begin_path()
                    .round_rect(
                        rect_bounds(cx0, tr6_top + 2.0, cx1 - cx0, tr6_h - 4.0),
                        px(4.0),
                    )
                    .stroke();
                let vis_w = cx1 - cx0;
                if vis_w >= 26.0 {
                    let chosen = if vis_w >= 58.0 { full_lbl } else { short_lbl };
                    p = p
                        .font("600 9.1px -apple-system, 'PingFang SC', sans-serif")
                        .text_align(CanvasTextAlign::Center)
                        .text_baseline(CanvasTextBaseline::Middle)
                        .fill_style(rgb_c(rgb[0], rgb[1], rgb[2]))
                        .fill_text(chosen, (cx0 + cx1) * 0.5, (tr6_top + tr6_bot) * 0.5);
                }
            }
            last_stage_end_x = sx1;
            cur_x += sw + 2.0;
        }

        // Idle headroom pill
        let idle_x0 = cur_x.max(plot_x0 + 1.0);
        let idle_x1 = (next_trig_x - 2.5).min(plot_x1 - 1.0);
        if idle_x1 - idle_x0 >= 12.0 {
            p = p
                .fill_style(rgba_c(grid_c[0], grid_c[1], grid_c[2], 0.45))
                .begin_path()
                .round_rect(
                    rect_bounds(idle_x0, tr6_top + 3.0, idle_x1 - idle_x0, tr6_h - 6.0),
                    px(3.5),
                )
                .fill();
            if idle_x1 - idle_x0 >= 32.0 {
                p = p
                    .font("500 9.0px -apple-system, 'PingFang SC', sans-serif")
                    .text_align(CanvasTextAlign::Center)
                    .text_baseline(CanvasTextBaseline::Middle)
                    .fill_style(rgb_c(text_mut[0], text_mut[1], text_mut[2]))
                    .fill_text("余量", (idle_x0 + idle_x1) * 0.5, (tr6_top + tr6_bot) * 0.5);
            }
        }

        // Upward shadow-latch dashed arrow to next trigger boundary when zoomed into timing view
        if u_span <= 6.5 {
            let target_y = carrier_y(ccr_for_cycle(trig_cyc + div as i32)[0]);
            if let Some(((ax0, ay0), (ax1, ay1))) = clip_seg(
                (last_stage_end_x - 2.0, tr6_top + 2.0),
                (next_trig_x, target_y),
                plot_x0 + 1.0,
                pad_t + 1.0,
                plot_x1 - 1.0,
                pad_t + plot_h - 1.0,
            ) {
                p = p
                    .stroke_style(rgba_c(v_rgb[0], v_rgb[1], v_rgb[2], 0.45))
                    .line_width(1.0)
                    .line_dash(&[px(3.0), px(2.5)])
                    .begin_path()
                    .move_to(ax0, ay0)
                    .line_to(ax1, ay1)
                    .stroke()
                    .line_dash(&[]);
            }
        }
    }

    // Live Hardware Timer Scanline Playhead (`scan_u`) + riding CNT dot
    let sx = u_to_x(scan_u);
    if sx >= plot_x0 + 1.0 && sx <= plot_x1 - 1.0 {
        p = p
            .stroke_style(rgba_c(brand_rgb[0], brand_rgb[1], brand_rgb[2], 0.42))
            .line_width(1.15)
            .begin_path()
            .move_to(sx, pad_t + 1.0)
            .line_to(sx, pad_t + plot_h - 1.0)
            .stroke();
        let sy_cnt = carrier_y(tri_val(scan_u));
        p = p
            .fill_style(rgba_c(brand_rgb[0], brand_rgb[1], brand_rgb[2], 0.28))
            .begin_path()
            .round_rect(rect_bounds(sx - 5.5, sy_cnt - 5.5, 11.0, 11.0), px(5.5))
            .fill()
            .fill_style(rgb_c(brand_rgb[0], brand_rgb[1], brand_rgb[2]))
            .begin_path()
            .round_rect(rect_bounds(sx - 3.0, sy_cnt - 3.0, 6.0, 6.0), px(3.0))
            .fill();
    }

    // Hover Crosshair Cursor + 3-phase fundamental dots
    if let Some(hx) = vp.hover_x.filter(|x| *x >= plot_x0 + 1.0 && *x <= plot_x1 - 1.0) {
        let hu = x_to_u(hx);
        let funds = svpwm_fund_at(f64::from(hu));
        p = p
            .stroke_style(rgba_c(text_pri[0], text_pri[1], text_pri[2], 0.45))
            .line_width(1.0)
            .line_dash(&[px(3.0), px(2.5)])
            .begin_path()
            .move_to(hx, pad_t + 1.0)
            .line_to(hx, pad_t + plot_h - 1.0)
            .stroke()
            .line_dash(&[]);
        for (ph, rgb) in phase_colors.iter().enumerate() {
            let fy = carrier_y(funds[ph]);
            p = p
                .fill_style(rgb_c(rgb[0], rgb[1], rgb[2]))
                .begin_path()
                .round_rect(rect_bounds(hx - 3.0, fy - 3.0, 6.0, 6.0), px(3.0))
                .fill();
        }
    }

    // Plot area border on top + left track labels (guaranteed clean gutter!)
    p = p
        .stroke_style(rgb_c(border[0], border[1], border[2]))
        .line_width(1.0)
        .begin_path()
        .round_rect(rect_bounds(plot_x0, pad_t, plot_w, plot_h), px(5.0))
        .stroke();

    for (cy, title, sub, accent_opt) in [
        (
            (tr1_top + tr1_bot) * 0.5,
            "载波与三相基波",
            "CNT × U·V·W",
            None,
        ),
        (
            (tr2_top + tr2_bot) * 0.5,
            "PWM_U",
            "U 相门极 + 死区",
            Some(u_rgb),
        ),
        (
            (tr3_top + tr3_bot) * 0.5,
            "PWM_V",
            "V 相门极 + 死区",
            Some(v_rgb),
        ),
        (
            (tr4_top + tr4_bot) * 0.5,
            "PWM_W",
            "W 相门极 + 死区",
            Some(w_rgb),
        ),
        (
            (tr5_top + tr5_bot) * 0.5,
            "ADC 采样",
            "V0(000) 零矢量",
            None,
        ),
        (
            (tr6_top + tr6_bot) * 0.5,
            "电流环 ISR",
            "FOC 计算流水",
            None,
        ),
    ] {
        let title_c = accent_opt.unwrap_or(text_pri);
        p = p
            .font("600 10.5px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif")
            .text_align(CanvasTextAlign::Right)
            .text_baseline(CanvasTextBaseline::Middle)
            .fill_style(rgb_c(title_c[0], title_c[1], title_c[2]))
            .fill_text(title, plot_x0 - 9.0, cy - 6.0)
            .font("400 9.2px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif")
            .fill_style(rgb_c(text_mut[0], text_mut[1], text_mut[2]))
            .fill_text(sub, plot_x0 - 9.0, cy + 6.2);
    }

    p
}

#[derive(Clone, Debug)]
pub struct WavePreviewCurve {
    pub label: String,
    pub shape: String,
    pub amplitude: f64,
    pub offset: f64,
    pub freq_hz: f64,
    pub end_freq_hz: f64,
    pub sweep_s: f64,
    pub duty_pct: f64,
    pub phase_deg: f64,
    pub rgb: [u8; 3],
}

impl WavePreviewCurve {
    fn eval(&self, t: f64) -> Option<f64> {
        if self.shape == "none" {
            return None;
        }
        let phase0 = self.phase_deg.to_radians() / std::f64::consts::TAU;
        match self.shape.as_str() {
            "sine" => {
                let f0 = self.freq_hz.max(0.01);
                let f1 = self.end_freq_hz.max(0.01);
                let cyc = if self.sweep_s > 0.05 && (f1 - f0).abs() > 1e-6 {
                    let u = (t / self.sweep_s).fract();
                    let tau = u * self.sweep_s;
                    f0 * tau + 0.5 * (f1 - f0) * tau * tau / self.sweep_s + phase0
                } else {
                    f0 * t + phase0
                };
                Some(self.offset + self.amplitude * (std::f64::consts::TAU * cyc).sin())
            }
            "square" => {
                let u = (self.freq_hz.max(0.01) * t + phase0).rem_euclid(1.0);
                let duty = (self.duty_pct / 100.0).clamp(0.01, 0.99);
                Some(self.offset + if u < duty { self.amplitude } else { -self.amplitude })
            }
            "triangle" => {
                let u = (self.freq_hz.max(0.01) * t + phase0).rem_euclid(1.0);
                let rise = (self.duty_pct / 100.0).clamp(0.0, 1.0);
                let tri = if rise <= 1e-4 {
                    1.0 - 2.0 * u
                } else if rise >= 0.9999 {
                    -1.0 + 2.0 * u
                } else if u < rise {
                    -1.0 + 2.0 * (u / rise)
                } else {
                    1.0 - 2.0 * ((u - rise) / (1.0 - rise))
                };
                Some(self.offset + self.amplitude * tri)
            }
            _ => None,
        }
    }
}

pub fn paint_multi_waveform_preview_canvas(
    width: f32,
    height: f32,
    curves: &[WavePreviewCurve],
    is_dark: bool,
) -> Painter {
    let w = width.max(120.0);
    let h = height.max(72.0);
    let surface = if is_dark { [31, 34, 40] } else { [255, 255, 255] };
    let bg = if is_dark { [22, 25, 31] } else { [246, 246, 249] };
    let border = if is_dark { [49, 52, 58] } else { [228, 228, 231] };
    let muted = if is_dark { [154, 158, 165] } else { [95, 99, 106] };

    let active: Vec<&WavePreviewCurve> = curves.iter().filter(|c| c.shape != "none").collect();
    let pad_l = 42.0_f32;
    let pad_r = 8.0_f32;
    let pad_t = if active.len() > 1 { 20.0_f32 } else { 8.0_f32 };
    let pad_b = 18.0_f32;
    let pw = (w - pad_l - pad_r).max(40.0);
    let ph = (h - pad_t - pad_b).max(28.0);

    let mut p = Painter::new()
        .fill_style(rgb_c(surface[0], surface[1], surface[2]))
        .begin_path()
        .round_rect(rect_bounds(0.0, 0.0, w, h), px(7.0))
        .fill()
        .fill_style(rgb_c(bg[0], bg[1], bg[2]))
        .begin_path()
        .round_rect(rect_bounds(pad_l, pad_t, pw, ph), px(4.5))
        .fill()
        .stroke_style(rgb_c(border[0], border[1], border[2]))
        .line_width(1.0)
        .begin_path()
        .round_rect(rect_bounds(pad_l, pad_t, pw, ph), px(4.5))
        .stroke();

    if active.is_empty() {
        return p
            .font("400 11px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif")
            .fill_style(rgb_c(muted[0], muted[1], muted[2]))
            .text_align(CanvasTextAlign::Center)
            .text_baseline(CanvasTextBaseline::Middle)
            .fill_text("未启用波形通道", pad_l + pw * 0.5, pad_t + ph * 0.5);
    }

    let duration = active
        .iter()
        .map(|c| {
            if c.shape == "sine" && c.sweep_s > 0.05 && (c.end_freq_hz - c.freq_hz).abs() > 1e-6 {
                c.sweep_s.min(10.0)
            } else {
                (2.0 / c.freq_hz.max(0.05)).max(0.002)
            }
        })
        .fold(0.002_f64, f64::max);

    let mut y_lo = f64::INFINITY;
    let mut y_hi = f64::NEG_INFINITY;
    for c in &active {
        let lo = c.offset - c.amplitude.abs();
        let hi = c.offset + c.amplitude.abs();
        y_lo = y_lo.min(lo);
        y_hi = y_hi.max(hi);
    }
    if !y_lo.is_finite() || !y_hi.is_finite() || (y_hi - y_lo).abs() < 1e-6 {
        let mid = if y_lo.is_finite() { y_lo } else { 0.0 };
        y_lo = mid - 1.0;
        y_hi = mid + 1.0;
    } else {
        let pad = (y_hi - y_lo) * 0.14;
        y_lo -= pad;
        y_hi += pad;
    }
    let y_span = (y_hi - y_lo).max(1e-6);

    p = p
        .font("400 10px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif")
        .fill_style(rgb_c(muted[0], muted[1], muted[2]));
    for i in 0..=2 {
        let frac = i as f32 / 2.0;
        let gy = pad_t + ph - frac * ph;
        if i == 1 {
            p = p
                .stroke_style(rgba_c(border[0], border[1], border[2], 0.8))
                .line_width(0.8)
                .line_dash(&[px(3.0), px(3.0)])
                .begin_path()
                .move_to(pad_l, gy)
                .line_to(pad_l + pw, gy)
                .stroke()
                .line_dash(&[]);
        }
        let v = y_lo + f64::from(frac) * y_span;
        p = p
            .text_align(CanvasTextAlign::Right)
            .text_baseline(CanvasTextBaseline::Middle)
            .fill_text(&format_eng_num(v, y_span), pad_l - 5.0, gy);
    }
    p = p
        .text_baseline(CanvasTextBaseline::Top)
        .text_align(CanvasTextAlign::Left)
        .fill_text("0s", pad_l, pad_t + ph + 3.0)
        .text_align(CanvasTextAlign::Right)
        .fill_text(
            &format!("{}s", format_eng_num(duration, duration)),
            pad_l + pw,
            pad_t + ph + 3.0,
        );

    if active.len() > 1 {
        let mut lx = pad_l;
        for c in &active {
            p = p
                .fill_style(rgb_c(c.rgb[0], c.rgb[1], c.rgb[2]))
                .begin_path()
                .arc(lx + 4.0, 10.0, 3.0, 0.0, std::f32::consts::TAU)
                .fill()
                .font("500 9.5px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif")
                .text_align(CanvasTextAlign::Left)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_text(&c.label, lx + 10.0, 10.0);
            lx += 14.0 + (c.label.chars().count() as f32) * 10.5;
        }
    }

    let samples = 220usize;
    for c in &active {
        p = p
            .stroke_style(rgb_c(c.rgb[0], c.rgb[1], c.rgb[2]))
            .line_width(1.65)
            .line_cap(LineCap::Round)
            .line_join(LineJoin::Round)
            .begin_path();
        let mut started = false;
        for i in 0..=samples {
            let frac = i as f64 / samples as f64;
            let t = frac * duration;
            let Some(y) = c.eval(t) else {
                continue;
            };
            let sx = pad_l + (frac as f32) * pw;
            let sy = pad_t + ph - (((y - y_lo) / y_span).clamp(0.0, 1.0) as f32) * ph;
            if !started {
                p = p.move_to(sx, sy);
                started = true;
            } else {
                p = p.line_to(sx, sy);
            }
        }
        p = p.stroke();
    }
    p
}

pub const MIDI_PIANO_KEY_W: f32 = 46.0;
pub const MIDI_RULER_H: f32 = 22.0;

#[allow(clippy::too_many_arguments)]
pub fn paint_midi_piano_roll_canvas(
    width: f32,
    height: f32,
    notes: &[(u8, f64, f64, u8)],
    min_pitch: u8,
    max_pitch: u8,
    duration_s: f64,
    cursor_s: f64,
    view_start_s: f64,
    view_span_s: f64,
    playing: bool,
    is_dark: bool,
) -> Painter {
    let w = width.max(180.0);
    let h = height.max(120.0);
    let bg = if is_dark { [20, 23, 29] } else { [247, 248, 250] };
    let black_lane = if is_dark { [16, 19, 24] } else { [238, 240, 244] };
    let ruler_bg = if is_dark { [27, 30, 37] } else { [241, 242, 245] };
    let border = if is_dark { [46, 50, 58] } else { [222, 224, 229] };
    let octave_line = if is_dark { [62, 68, 79] } else { [200, 204, 212] };
    let text_mut = if is_dark { [146, 152, 162] } else { [96, 101, 110] };
    let note_fill = if is_dark { [126, 168, 255] } else { [61, 99, 209] };
    let note_active = if is_dark { [196, 236, 106] } else { [132, 184, 24] };
    let head_col = if is_dark { [255, 107, 112] } else { [212, 58, 74] };

    let lo_p = min_pitch.saturating_sub(2).max(21);
    let hi_p = (max_pitch + 2).min(108).max(lo_p + 12);
    let pitch_count = usize::from(hi_p - lo_p + 1);
    let grid_x = MIDI_PIANO_KEY_W;
    let grid_y = MIDI_RULER_H;
    let grid_w = (w - grid_x).max(40.0);
    let grid_h = (h - grid_y).max(40.0);
    let row_h = (grid_h / pitch_count as f32).max(2.0);
    let span_s = view_span_s.max(0.5);
    let start_s = view_start_s.max(0.0);
    let end_s = start_s + span_s;

    let mut p = Painter::new()
        .fill_style(rgb_c(bg[0], bg[1], bg[2]))
        .begin_path()
        .rect(rect_bounds(0.0, 0.0, w, h))
        .fill();

    let is_black_key = |pitch: u8| matches!(pitch % 12, 1 | 3 | 6 | 8 | 10);

    // 1. Semitone lanes + Piano keyboard on left
    for idx in 0..pitch_count {
        let pitch = hi_p - (idx as u8);
        let ry = grid_y + (idx as f32) * row_h;
        let black = is_black_key(pitch);
        let sounding = playing
            && notes
                .iter()
                .any(|&(np, ns, nd, _)| np == pitch && cursor_s >= ns && cursor_s < ns + nd);

        if black {
            p = p
                .fill_style(rgb_c(black_lane[0], black_lane[1], black_lane[2]))
                .begin_path()
                .rect(rect_bounds(grid_x, ry, grid_w, row_h))
                .fill();
        }
        if pitch % 12 == 0 {
            p = p
                .stroke_style(rgb_c(octave_line[0], octave_line[1], octave_line[2]))
                .line_width(1.0)
                .begin_path()
                .move_to(grid_x, ry + row_h)
                .line_to(w, ry + row_h)
                .stroke();
        } else if row_h >= 6.0 {
            p = p
                .stroke_style(rgba_c(border[0], border[1], border[2], 0.45))
                .line_width(0.6)
                .begin_path()
                .move_to(grid_x, ry + row_h)
                .line_to(w, ry + row_h)
                .stroke();
        }

        let key_rgb = if sounding {
            note_active
        } else if black {
            if is_dark { [34, 37, 44] } else { [54, 58, 66] }
        } else if is_dark {
            [218, 222, 228]
        } else {
            [255, 255, 255]
        };
        p = p
            .fill_style(rgb_c(key_rgb[0], key_rgb[1], key_rgb[2]))
            .begin_path()
            .rect(rect_bounds(0.0, ry, grid_x - 1.0, (row_h - 0.5).max(1.0)))
            .fill();
        if pitch % 12 == 0 && row_h >= 6.5 {
            let oct = (i32::from(pitch) / 12) - 1;
            let lbl_c = if sounding {
                [19, 22, 12]
            } else {
                [46, 52, 62]
            };
            p = p
                .font("600 9.5px ui-monospace, 'SF Mono', Consolas, monospace")
                .fill_style(rgb_c(lbl_c[0], lbl_c[1], lbl_c[2]))
                .text_align(CanvasTextAlign::Right)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_text(&format!("C{oct}"), grid_x - 5.0, ry + row_h * 0.5);
        }
    }

    // 2. Time grid & top ruler
    p = p
        .fill_style(rgb_c(ruler_bg[0], ruler_bg[1], ruler_bg[2]))
        .begin_path()
        .rect(rect_bounds(0.0, 0.0, w, grid_y))
        .fill()
        .stroke_style(rgb_c(border[0], border[1], border[2]))
        .line_width(1.0)
        .begin_path()
        .move_to(0.0, grid_y)
        .line_to(w, grid_y)
        .move_to(grid_x, 0.0)
        .line_to(grid_x, h)
        .stroke();

    let raw_step = (span_s / 7.0).max(0.1);
    let step_s = if raw_step <= 0.25 {
        0.25
    } else if raw_step <= 0.5 {
        0.5
    } else if raw_step <= 1.0 {
        1.0
    } else if raw_step <= 2.0 {
        2.0
    } else if raw_step <= 5.0 {
        5.0
    } else {
        10.0
    };
    let first_tick = (start_s / step_s).floor() * step_s;
    let mut tick_s = first_tick;
    while tick_s <= end_s + 1e-6 {
        if tick_s >= start_s - 1e-6 {
            let tx = grid_x + (((tick_s - start_s) / span_s) as f32) * grid_w;
            p = p
                .stroke_style(rgba_c(border[0], border[1], border[2], 0.65))
                .line_width(0.8)
                .begin_path()
                .move_to(tx, grid_y)
                .line_to(tx, h)
                .stroke()
                .font("400 10px ui-monospace, 'SF Mono', Consolas, monospace")
                .fill_style(rgb_c(text_mut[0], text_mut[1], text_mut[2]))
                .text_align(CanvasTextAlign::Left)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_text(&format!("{tick_s:.1}s"), tx + 3.0, grid_y * 0.5);
        }
        tick_s += step_s;
    }

    // 3. End-of-song marker
    if duration_s > start_s && duration_s <= end_s {
        let ex = grid_x + (((duration_s - start_s) / span_s) as f32) * grid_w;
        p = p
            .stroke_style(rgba_c(octave_line[0], octave_line[1], octave_line[2], 0.9))
            .line_width(1.2)
            .line_dash(&[px(4.0), px(3.0)])
            .begin_path()
            .move_to(ex, grid_y)
            .line_to(ex, h)
            .stroke()
            .line_dash(&[]);
    }

    // 4. MIDI Note bars
    for &(pitch, ns, nd, vel) in notes {
        if pitch < lo_p || pitch > hi_p || ns + nd < start_s || ns > end_s {
            continue;
        }
        let x0 = (grid_x + (((ns - start_s) / span_s) as f32) * grid_w).max(grid_x);
        let x1 = (grid_x + (((ns + nd - start_s) / span_s) as f32) * grid_w).min(w);
        let nw = (x1 - x0).max(2.5);
        let idx = usize::from(hi_p - pitch);
        let ny = grid_y + (idx as f32) * row_h + 0.8;
        let nh = (row_h - 1.6).max(2.0);
        let active_now = playing && cursor_s >= ns && cursor_s < ns + nd;
        let alpha = (0.52 + 0.48 * (f32::from(vel) / 127.0)).clamp(0.45, 1.0);
        let col = if active_now { note_active } else { note_fill };
        p = p
            .fill_style(rgba_c(col[0], col[1], col[2], if active_now { 1.0 } else { alpha }))
            .begin_path()
            .round_rect(rect_bounds(x0, ny, nw, nh), px((nh * 0.28).min(3.5)))
            .fill();
    }

    // 5. Playhead cursor
    if cursor_s >= start_s && cursor_s <= end_s {
        let cx = grid_x + (((cursor_s - start_s) / span_s) as f32) * grid_w;
        p = p
            .stroke_style(rgb_c(head_col[0], head_col[1], head_col[2]))
            .line_width(1.6)
            .begin_path()
            .move_to(cx, 0.0)
            .line_to(cx, h)
            .stroke()
            .fill_style(rgb_c(head_col[0], head_col[1], head_col[2]))
            .begin_path()
            .move_to(cx - 4.5, 0.0)
            .line_to(cx + 4.5, 0.0)
            .line_to(cx, 7.0)
            .close_path()
            .fill();
    }

    p
}
