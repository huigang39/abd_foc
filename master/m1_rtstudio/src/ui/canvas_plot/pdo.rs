use super::*;

pub fn is_lcd_text(text: &str) -> bool {
    let s = text.trim();
    !s.is_empty()
        && s.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(b, b'-' | b'+' | b'.' | b':' | b'/' | b'_' | b'=' | b' ')
        })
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
        .fill()
        .stroke_style(rgba_c(border[0], border[1], border[2], 0.55))
        .line_width(0.8)
        .begin_path()
        .round_rect(rect_bounds(0.4, 0.9, w - 0.8, h - 1.8), px(4.2))
        .stroke();

    let mut first_pt: Option<[f64; 2]> = None;
    let mut last_pt: Option<[f64; 2]> = None;
    let mut lo_raw = f64::INFINITY;
    let mut hi_raw = f64::NEG_INFINITY;
    let mut finite_cnt = 0usize;
    for &pt in points {
        if pt[0].is_finite() && pt[1].is_finite() {
            if first_pt.is_none() {
                first_pt = Some(pt);
            }
            last_pt = Some(pt);
            lo_raw = lo_raw.min(pt[1]);
            hi_raw = hi_raw.max(pt[1]);
            finite_cnt += 1;
        }
    }

    if finite_cnt >= 2
        && let (Some(p0), Some(p1)) = (first_pt, last_pt)
    {
        let t0 = p0[0];
        let t1 = p1[0];
        let t_span = (t1 - t0).max(1e-9);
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

        let (first_x, first_y) = project(p0);
        let (last_x, last_y) = project(p1);
        let base_y = h - 1.5;

        p = p
            .fill_style(rgba_c(
                ch_rgb[0],
                ch_rgb[1],
                ch_rgb[2],
                if is_dark { 0.15 } else { 0.11 },
            ))
            .begin_path()
            .move_to(first_x, base_y)
            .line_to(first_x, first_y);
        for &pt in points {
            if pt[0].is_finite() && pt[1].is_finite() {
                let (px_x, px_y) = project(pt);
                p = p.line_to(px_x, px_y);
            }
        }
        p = p.line_to(last_x, base_y).close_path().fill();

        p = p
            .stroke_style(rgba_c(
                ch_rgb[0],
                ch_rgb[1],
                ch_rgb[2],
                if is_dark { 0.20 } else { 0.13 },
            ))
            .line_width(3.0)
            .line_cap(LineCap::Round)
            .line_join(LineJoin::Round)
            .begin_path();
        let mut started = false;
        for &pt in points {
            if pt[0].is_finite() && pt[1].is_finite() {
                let (px_x, px_y) = project(pt);
                if !started {
                    p = p.move_to(px_x, px_y);
                    started = true;
                } else {
                    p = p.line_to(px_x, px_y);
                }
            }
        }
        p = p.stroke();

        p = p
            .stroke_style(rgb_c(ch_rgb[0], ch_rgb[1], ch_rgb[2]))
            .line_width(1.4)
            .line_cap(LineCap::Round)
            .line_join(LineJoin::Round)
            .begin_path();
        started = false;
        for &pt in points {
            if pt[0].is_finite() && pt[1].is_finite() {
                let (px_x, px_y) = project(pt);
                if !started {
                    p = p.move_to(px_x, px_y);
                    started = true;
                } else {
                    p = p.line_to(px_x, px_y);
                }
            }
        }
        p = p
            .stroke()
            .fill_style(rgba_c(
                ch_rgb[0],
                ch_rgb[1],
                ch_rgb[2],
                if is_dark { 0.28 } else { 0.20 },
            ))
            .begin_path()
            .round_rect(rect_bounds(last_x - 3.6, last_y - 3.6, 7.2, 7.2), px(3.6))
            .fill()
            .fill_style(rgb_c(ch_rgb[0], ch_rgb[1], ch_rgb[2]))
            .begin_path()
            .round_rect(rect_bounds(last_x - 1.8, last_y - 1.8, 3.6, 3.6), px(1.8))
            .fill();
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
