use super::*;

/// Returns whether every character in `text` has a glyph in the embedded `Digital-7 Mono` font.
pub fn is_lcd_text(text: &str) -> bool {
    let s = text.trim();
    !s.is_empty()
        && s.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(b, b'-' | b'+' | b'.' | b':' | b'/' | b'_' | b'=' | b' ')
        })
}

fn measure_digital_lcd(size: f32, text: &str) -> f32 {
    text.chars()
        .map(|c| {
            if matches!(c, '.' | ':') {
                size * 0.34
            } else {
                size * 0.816
            }
        })
        .sum()
}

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
    let font_spec = format!(
        "400 {font_px:.1}px 'Digital-7 Mono', Digital-7, -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif"
    );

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
        let s = if ch == 'x' {
            "x".to_owned()
        } else {
            ch.to_ascii_uppercase().to_string()
        };
        p = p
            .fill_style(rgb_c(fg[0], fg[1], fg[2]))
            .fill_text(&s, cx, center_y + 0.5);
        x += cell_w;
    }
    p
}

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
    let surface = if is_dark {
        [22, 27, 37]
    } else {
        [255, 255, 255]
    };
    let bg = if is_dark {
        [15, 19, 27]
    } else {
        [243, 245, 248]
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

    let ch_rgb = parse_hex_or_palette(color_hex, is_dark, color_idx);
    let tile_bg = mix_rgb(ch_rgb, surface, if is_dark { 0.72 } else { 0.74 });
    let tile_w = (w * 0.47).clamp(88.0, 140.0).min(w * 0.58);

    let mut p = Painter::new();

    p = p
        .fill_style(rgb_c(tile_bg[0], tile_bg[1], tile_bg[2]))
        .begin_path()
        .round_rect(rect_bounds(0.0, 0.0, tile_w, h), px(5.0))
        .fill();

    if active_on_scope {
        p = p
            .stroke_style(rgba_c(ch_rgb[0], ch_rgb[1], ch_rgb[2], 0.95))
            .line_width(2.0)
            .begin_path()
            .round_rect(rect_bounds(1.0, 1.0, tile_w - 2.0, h - 2.0), px(4.0))
            .stroke();
    }

    let is_digital = is_lcd_text(value_text);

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
            .font(&format!(
                "600 {size:.1}px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif"
            ))
            .text_align(CanvasTextAlign::Right)
            .text_baseline(CanvasTextBaseline::Middle)
            .fill_style(rgb_c(fg[0], fg[1], fg[2]))
            .fill_text(value_text, tile_w - 8.0, h * 0.5);
    }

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
            .move_to(gx + 2.0, gy + gh * 0.5)
            .line_to(gx + gw - 2.0, gy + gh * 0.5)
            .stroke();

        let project = |pt: [f64; 2]| -> (f32, f32) {
            let nx = ((pt[0] - t0) / t_span).clamp(0.0, 1.0) as f32;
            let ny = ((pt[1] - low) / span).clamp(0.0, 1.0) as f32;
            (
                gx + 2.5 + nx * (gw - 5.0).max(1.0),
                gy + gh - 3.5 - ny * (gh - 7.0).max(1.0),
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
    let surface = if is_dark {
        [22, 27, 37]
    } else {
        [255, 255, 255]
    };
    let ch_rgb = parse_hex_or_palette(color_hex, is_dark, color_idx);
    let tile_bg = mix_rgb(ch_rgb, surface, if is_dark { 0.72 } else { 0.74 });
    (tile_bg, ch_rgb)
}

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
    let bg = if is_dark {
        [15, 19, 27]
    } else {
        [243, 245, 248]
    };
    let border = if is_dark {
        [44, 52, 66]
    } else {
        [220, 224, 230]
    };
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

#[cfg(test)]
mod tests {
    use super::is_lcd_text;

    #[test]
    fn lcd_font_matches_supported_alphanumeric_and_rejects_non_lcd_text() {
        for ok in [
            "---",
            "-",
            "0",
            "-0.002",
            "47.828",
            "0x0027",
            "0x00000000",
            "0xABCD",
            "CSV",
            "CSP",
            "CST",
            "PD",
            "PP",
            "PV",
            "PT",
            "HM",
            "IF",
            "VF",
            "ASC",
            "+12:34",
        ] {
            assert!(is_lcd_text(ok), "expected LCD font for {ok:?}");
        }
        for ui in ["", "   ", "位置模式", "CSV · 速度", "100%"] {
            assert!(!is_lcd_text(ui), "expected UI font for {ui:?}");
        }
    }
}
