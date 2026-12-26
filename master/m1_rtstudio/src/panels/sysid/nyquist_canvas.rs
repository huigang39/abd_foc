use crate::ui::{
    canvas_plot::{rect_bounds, rgb_c, rgba_c},
    theme::pal,
};
use nsh_core::{
    canvas::{CanvasTextAlign, CanvasTextBaseline},
    element::Painter,
    geometry::px,
};
use rt_shared::sysid::SysIdPlotPoint;

pub(super) struct NyquistRenderInput<'a> {
    pub width: f32,
    pub height: f32,
    pub points: &'a [SysIdPlotPoint],
    pub ref_points: &'a [SysIdPlotPoint],
    pub hover_pos: Option<(f32, f32)>,
    pub is_dark: bool,
}

fn fmt_freq(hz: f64) -> String {
    if hz >= 1000.0 {
        format!("{:.2} kHz", hz / 1000.0)
    } else if hz >= 10.0 {
        format!("{hz:.1} Hz")
    } else {
        format!("{hz:.2} Hz")
    }
}

pub(super) fn paint_nyquist_canvas(input: &NyquistRenderInput<'_>) -> Painter {
    let w = input.width.max(300.0);
    let h = input.height.max(240.0);
    let is_dark = input.is_dark;

    let bg = if is_dark {
        [18, 21, 27]
    } else {
        [252, 253, 255]
    };
    let panel_bg = if is_dark {
        [15, 18, 24]
    } else {
        [247, 249, 252]
    };
    let border = if is_dark {
        [42, 48, 58]
    } else {
        [222, 226, 234]
    };
    let grid = if is_dark {
        [34, 39, 48]
    } else {
        [230, 234, 240]
    };
    let axis = if is_dark {
        [82, 92, 108]
    } else {
        [164, 172, 186]
    };
    let txt = if is_dark {
        [222, 228, 238]
    } else {
        [36, 42, 52]
    };
    let muted = if is_dark {
        [140, 148, 162]
    } else {
        [102, 110, 124]
    };
    let primary_col = pal::scope_rgb(is_dark, 1);
    let ref_col = pal::scope_rgb(is_dark, 2);
    let crit_col = if is_dark {
        [248, 113, 113]
    } else {
        [212, 58, 74]
    };

    let pad_l = 48.0_f32;
    let pad_r = 18.0_f32;
    let pad_t = 18.0_f32;
    let pad_b = 28.0_f32;
    let plot_w = (w - pad_l - pad_r).max(80.0);
    let plot_h = (h - pad_t - pad_b).max(80.0);

    let mut max_abs = 1.35_f64;
    for pt in input.points.iter().chain(input.ref_points.iter()) {
        let r = pt.re.abs().max(pt.im.abs());
        if r.is_finite() && r < 25.0 {
            max_abs = max_abs.max(r * 1.15);
        }
    }
    let span = max_abs.clamp(1.2, 25.0);
    let scale = (plot_w.min(plot_h) as f64 / (2.0 * span)) as f32;
    let cx = pad_l + plot_w * 0.5;
    let cy = pad_t + plot_h * 0.5;

    let to_px =
        |re: f64, im: f64| -> (f32, f32) { (cx + (re as f32) * scale, cy - (im as f32) * scale) };

    let mono_font = "500 10px ui-monospace, 'SF Mono', Consolas, monospace";
    let mut p = Painter::new()
        .fill_style(rgb_c(bg[0], bg[1], bg[2]))
        .begin_path()
        .rect(rect_bounds(0.0, 0.0, w, h))
        .fill()
        .fill_style(rgb_c(panel_bg[0], panel_bg[1], panel_bg[2]))
        .begin_path()
        .rect(rect_bounds(pad_l, pad_t, plot_w, plot_h))
        .fill();

    let step = if span <= 2.0 {
        0.5
    } else if span <= 5.0 {
        1.0
    } else if span <= 12.0 {
        2.0
    } else {
        5.0
    };
    let n_ticks = (span / step).ceil() as i32;
    for i in -n_ticks..=n_ticks {
        let v = f64::from(i) * step;
        let (x, _) = to_px(v, 0.0);
        if x >= pad_l && x <= pad_l + plot_w {
            let col = if i == 0 { axis } else { grid };
            p = p
                .stroke_style(rgb_c(col[0], col[1], col[2]))
                .line_width(if i == 0 { 1.1 } else { 0.7 })
                .begin_path()
                .move_to(x, pad_t)
                .line_to(x, pad_t + plot_h)
                .stroke()
                .font(mono_font)
                .fill_style(rgb_c(muted[0], muted[1], muted[2]))
                .text_align(CanvasTextAlign::Center)
                .text_baseline(CanvasTextBaseline::Top)
                .fill_text(&format!("{v:.1}"), x, pad_t + plot_h + 6.0);
        }
        let (_, y) = to_px(0.0, v);
        if y >= pad_t && y <= pad_t + plot_h {
            let col = if i == 0 { axis } else { grid };
            p = p
                .stroke_style(rgb_c(col[0], col[1], col[2]))
                .line_width(if i == 0 { 1.1 } else { 0.7 })
                .begin_path()
                .move_to(pad_l, y)
                .line_to(pad_l + plot_w, y)
                .stroke()
                .font(mono_font)
                .fill_style(rgb_c(muted[0], muted[1], muted[2]))
                .text_align(CanvasTextAlign::Right)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_text(&format!("{v:.1}j"), pad_l - 6.0, y);
        }
    }

    p = p
        .stroke_style(rgba_c(axis[0], axis[1], axis[2], 0.12))
        .line_width(3.4)
        .begin_path()
        .arc(cx, cy, scale, 0.0, std::f32::consts::TAU)
        .stroke()
        .stroke_style(rgba_c(axis[0], axis[1], axis[2], 0.48))
        .line_width(1.0)
        .begin_path()
        .arc(cx, cy, scale, 0.0, std::f32::consts::TAU)
        .stroke();

    let (crit_x, crit_y) = to_px(-1.0, 0.0);
    if crit_x >= pad_l && crit_x <= pad_l + plot_w && crit_y >= pad_t && crit_y <= pad_t + plot_h {
        p = p
            .fill_style(rgba_c(crit_col[0], crit_col[1], crit_col[2], 0.12))
            .begin_path()
            .arc(crit_x, crit_y, 11.5, 0.0, std::f32::consts::TAU)
            .fill()
            .stroke_style(rgba_c(crit_col[0], crit_col[1], crit_col[2], 0.36))
            .line_width(1.0)
            .begin_path()
            .arc(crit_x, crit_y, 8.0, 0.0, std::f32::consts::TAU)
            .stroke()
            .stroke_style(rgb_c(crit_col[0], crit_col[1], crit_col[2]))
            .line_width(1.8)
            .begin_path()
            .move_to(crit_x - 6.0, crit_y)
            .line_to(crit_x + 6.0, crit_y)
            .move_to(crit_x, crit_y - 6.0)
            .line_to(crit_x, crit_y + 6.0)
            .stroke()
            .font(mono_font)
            .fill_style(rgb_c(crit_col[0], crit_col[1], crit_col[2]))
            .text_align(CanvasTextAlign::Right)
            .text_baseline(CanvasTextBaseline::Bottom)
            .fill_text("(-1, 0)", crit_x - 8.0, crit_y - 8.0);
    }

    let clip_ok = |x: f32, y: f32| {
        x.is_finite()
            && y.is_finite()
            && x >= pad_l - 2.0
            && x <= pad_l + plot_w + 2.0
            && y >= pad_t - 2.0
            && y <= pad_t + plot_h + 2.0
    };

    if input.ref_points.len() >= 2 {
        p = p
            .stroke_style(rgba_c(ref_col[0], ref_col[1], ref_col[2], 0.6))
            .line_width(1.5)
            .begin_path();
        let mut started = false;
        for pt in input.ref_points {
            let (x, y) = to_px(pt.re, pt.im);
            if clip_ok(x, y) {
                p = if !started {
                    started = true;
                    p.move_to(x, y)
                } else {
                    p.line_to(x, y)
                };
            } else {
                started = false;
            }
        }
        p = p.stroke();
    }

    if !input.points.is_empty() {
        p = p
            .stroke_style(rgba_c(
                primary_col[0],
                primary_col[1],
                primary_col[2],
                if is_dark { 0.19 } else { 0.12 },
            ))
            .line_width(5.2)
            .begin_path();
        let mut started = false;
        for pt in input.points {
            let (x, y) = to_px(pt.re, pt.im);
            if clip_ok(x, y) {
                p = if !started {
                    started = true;
                    p.move_to(x, y)
                } else {
                    p.line_to(x, y)
                };
            } else {
                started = false;
            }
        }
        p = p.stroke();

        p = p
            .stroke_style(rgb_c(primary_col[0], primary_col[1], primary_col[2]))
            .line_width(2.2)
            .begin_path();
        let mut started = false;
        for pt in input.points {
            let (x, y) = to_px(pt.re, pt.im);
            if clip_ok(x, y) {
                p = if !started {
                    started = true;
                    p.move_to(x, y)
                } else {
                    p.line_to(x, y)
                };
            } else {
                started = false;
            }
        }
        p = p.stroke();

        for pt in input.points {
            let (x, y) = to_px(pt.re, pt.im);
            if clip_ok(x, y) {
                p = p
                    .fill_style(rgb_c(primary_col[0], primary_col[1], primary_col[2]))
                    .begin_path()
                    .arc(x, y, 2.5, 0.0, std::f32::consts::TAU)
                    .fill();
            }
        }
    }

    p = p
        .stroke_style(rgb_c(border[0], border[1], border[2]))
        .line_width(1.0)
        .begin_path()
        .rect(rect_bounds(pad_l, pad_t, plot_w, plot_h))
        .stroke()
        .font(mono_font)
        .fill_style(rgb_c(muted[0], muted[1], muted[2]))
        .text_align(CanvasTextAlign::Right)
        .text_baseline(CanvasTextBaseline::Bottom)
        .fill_text("Re", pad_l + plot_w - 6.0, cy - 4.0)
        .text_align(CanvasTextAlign::Left)
        .text_baseline(CanvasTextBaseline::Top)
        .fill_text("Im", cx + 6.0, pad_t + 6.0);

    if let Some((hx, hy)) = input.hover_pos
        && hx >= pad_l
        && hx <= pad_l + plot_w
        && hy >= pad_t
        && hy <= pad_t + plot_h
        && !input.points.is_empty()
        && let Some(nearest) = input.points.iter().min_by(|a, b| {
            let (ax, ay) = to_px(a.re, a.im);
            let (bx, by) = to_px(b.re, b.im);
            let da = (ax - hx).hypot(ay - hy);
            let db = (bx - hx).hypot(by - hy);
            da.total_cmp(&db)
        })
    {
        let (px_x, px_y) = to_px(nearest.re, nearest.im);
        if clip_ok(px_x, px_y) {
            p = p
                .fill_style(rgba_c(
                    primary_col[0],
                    primary_col[1],
                    primary_col[2],
                    if is_dark { 0.25 } else { 0.18 },
                ))
                .begin_path()
                .arc(px_x, px_y, 8.2, 0.0, std::f32::consts::TAU)
                .fill()
                .fill_style(rgb_c(bg[0], bg[1], bg[2]))
                .begin_path()
                .arc(px_x, px_y, 5.5, 0.0, std::f32::consts::TAU)
                .fill()
                .stroke_style(rgb_c(primary_col[0], primary_col[1], primary_col[2]))
                .line_width(2.2)
                .begin_path()
                .arc(px_x, px_y, 4.5, 0.0, std::f32::consts::TAU)
                .stroke();
        }
        let lines = [
            format!("f = {}", fmt_freq(nearest.hz)),
            format!("Re {:+.3}  Im {:+.3}", nearest.re, nearest.im),
            format!(
                "幅值 {:+.2} dB · {:+.1}°",
                nearest.mag_db, nearest.phase_deg
            ),
            format!("相干度 γ² = {:.3}", nearest.coherence),
        ];
        let tip_w = 192.0_f32;
        let tip_h = 14.0 + lines.len() as f32 * 15.0;
        let tip_x = pad_l + plot_w - tip_w - 8.0;
        let tip_y = pad_t + 8.0;
        let tip_bg = if is_dark {
            [26, 30, 38]
        } else {
            [255, 255, 255]
        };
        p = p
            .fill_style(rgba_c(tip_bg[0], tip_bg[1], tip_bg[2], 0.94))
            .begin_path()
            .round_rect(rect_bounds(tip_x, tip_y, tip_w, tip_h), px(6.0))
            .fill()
            .stroke_style(rgb_c(border[0], border[1], border[2]))
            .line_width(1.0)
            .begin_path()
            .round_rect(rect_bounds(tip_x, tip_y, tip_w, tip_h), px(6.0))
            .stroke()
            .font(mono_font)
            .fill_style(rgb_c(txt[0], txt[1], txt[2]))
            .text_align(CanvasTextAlign::Left)
            .text_baseline(CanvasTextBaseline::Top);
        for (idx, line) in lines.iter().enumerate() {
            p = p.fill_text(line, tip_x + 9.0, tip_y + 7.0 + idx as f32 * 15.0);
        }
    }

    p
}
