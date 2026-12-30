use super::*;

#[allow(clippy::too_many_arguments)]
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
    raw_value_text: Option<String>,
) -> Painter {
    let w = width.max(60.0);
    let h = height;
    let safe_val = if val.is_finite() { val } else { 0.0 };
    let sp = if span.is_finite() {
        span.abs().max(1e-6)
    } else {
        1.0
    };
    let (origin_frac, frac) =
        if let Some((lo, hi)) = vis_bounds.filter(|(lo, hi)| lo.is_finite() && hi.is_finite()) {
            let range = (hi - lo).abs().max(1e-6);
            let f = ((safe_val - lo) / range).clamp(0.0, 1.0) as f32;
            let orig = if lo <= 0.0 && hi >= 0.0 {
                ((-lo) / range).clamp(0.0, 1.0) as f32
            } else {
                0.0
            };
            (orig, f)
        } else {
            (
                0.5_f32,
                (((safe_val + sp) / (2.0 * sp)).clamp(0.0, 1.0)) as f32,
            )
        };

    let bg = if is_dark {
        [51, 53, 59]
    } else {
        [243, 244, 247]
    };
    let border = if dragging {
        if is_dark { [0, 184, 40] } else { [0, 158, 32] }
    } else if hovered {
        if is_dark {
            [76, 80, 90]
        } else {
            [180, 182, 188]
        }
    } else if is_dark {
        [49, 52, 58]
    } else {
        [202, 203, 205]
    };
    let primary = if is_dark { [0, 220, 48] } else { [0, 180, 36] };
    let tick_c = if is_dark {
        [92, 96, 106]
    } else {
        [186, 189, 196]
    };
    let text_pri = if is_dark {
        [238, 239, 241]
    } else {
        [16, 19, 25]
    };
    let text_mut = if is_dark {
        [154, 158, 165]
    } else {
        [95, 99, 106]
    };

    let mut p = Painter::new();

    p = p
        .fill_style(rgb_c(bg[0], bg[1], bg[2]))
        .begin_path()
        .round_rect(rect_bounds(0.0, 0.0, w, h), px(7.0))
        .fill();

    if (frac - origin_frac).abs() > 0.0015 {
        let x0 = (w * origin_frac.min(frac)).clamp(1.0, w - 1.0);
        let x1 = (w * origin_frac.max(frac)).clamp(1.0, w - 1.0);
        let fill_alpha = if dragging {
            0.30
        } else if hovered {
            0.23
        } else {
            0.17
        };
        if x1 > x0 + 0.5 {
            p = p
                .fill_style(rgba_c(primary[0], primary[1], primary[2], fill_alpha))
                .begin_path()
                .round_rect(rect_bounds(x0, 1.0, x1 - x0, h - 2.0), px(5.5))
                .fill();
        }
    }

    if origin_frac > 0.05 && origin_frac < 0.95 {
        let zero_x = (w * origin_frac).round();
        p = p
            .fill_style(rgba_c(tick_c[0], tick_c[1], tick_c[2], 0.65))
            .fill_rect(zero_x - 0.5, 5.0, 1.0, (h - 10.0).max(4.0));
    }

    if (frac - origin_frac).abs() > 0.0015 || dragging {
        let cx = (w * frac).clamp(2.5, w - 2.5);
        let bar_alpha = if dragging {
            0.98
        } else if hovered {
            0.80
        } else {
            0.55
        };
        if dragging || hovered {
            p = p
                .fill_style(rgba_c(
                    primary[0],
                    primary[1],
                    primary[2],
                    if dragging { 0.28 } else { 0.18 },
                ))
                .begin_path()
                .round_rect(rect_bounds(cx - 3.0, 2.0, 6.0, (h - 4.0).max(6.0)), px(3.0))
                .fill();
        }
        p = p
            .fill_style(rgba_c(primary[0], primary[1], primary[2], bar_alpha))
            .begin_path()
            .round_rect(rect_bounds(cx - 1.2, 2.5, 2.4, (h - 5.0).max(6.0)), px(1.2))
            .fill();
    }

    p = p
        .stroke_style(rgb_c(border[0], border[1], border[2]))
        .line_width(1.0)
        .begin_path()
        .round_rect(rect_bounds(0.5, 0.5, w - 1.0, h - 1.0), px(6.5))
        .stroke();

    let (val_txt, unit_txt) = if let Some(text) = raw_value_text {
        (text, String::new())
    } else if dragging {
        let max_dec = if w < 115.0 {
            if safe_val.abs() >= 100.0 {
                1usize
            } else if safe_val.abs() >= 10.0 {
                2usize
            } else {
                3usize
            }
        } else {
            4usize
        };
        let decimals = ((4.0 - sp.log10().floor()).clamp(0.0, 4.0) as usize).min(max_dec);
        let raw = format!("{safe_val:.decimals$}");
        let trimmed = raw.trim_end_matches('0').trim_end_matches('.');
        let clean = if trimmed.is_empty() || trimmed == "-0" {
            if safe_val != 0.0 && safe_val.abs() >= 1e-12 {
                crate::ui::format::format_smart_num(safe_val)
            } else {
                "0".to_owned()
            }
        } else {
            trimmed.to_owned()
        };
        (clean, crate::ui::format::normalize_unit_label(unit))
    } else {
        (
            crate::ui::format::format_smart_num(safe_val),
            crate::ui::format::normalize_unit_label(unit),
        )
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
        .font(&pal::canvas_font_ui(600, val_font_px))
        .text_align(CanvasTextAlign::Left)
        .text_baseline(CanvasTextBaseline::Middle)
        .fill_style(rgb_c(text_pri[0], text_pri[1], text_pri[2]))
        .fill_text(&val_txt, 8.5, h * 0.5);

    p = p
        .font(&pal::canvas_font_ui(500, 11.0))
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
