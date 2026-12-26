use crate::ui::{
    canvas_plot::{rect_bounds, rgb_c, rgba_c},
    theme::pal,
};
use nsh_core::{
    canvas::{CanvasTextAlign, CanvasTextBaseline},
    element::Painter,
    geometry::px,
};
use rt_shared::sysid::{SysIdMetrics, SysIdPlotPoint, SysIdViewMode};

pub(super) struct BodeRenderInput<'a> {
    pub width: f32,
    pub height: f32,
    pub points: &'a [SysIdPlotPoint],
    pub ref_points: &'a [SysIdPlotPoint],
    pub metrics: &'a SysIdMetrics,
    pub view_mode: SysIdViewMode,
    pub start_hz: f64,
    pub end_hz: f64,
    pub running: bool,
    pub current_hz: f64,
    pub in_settle: bool,
    pub hover_x: Option<f32>,
    pub is_dark: bool,
}

fn fmt_freq_tick(hz: f64) -> String {
    if hz >= 1000.0 {
        let khz = hz / 1000.0;
        if (khz - khz.round()).abs() < 0.05 {
            format!("{khz:.0}k")
        } else {
            format!("{khz:.1}k")
        }
    } else if hz >= 10.0 {
        format!("{hz:.0}")
    } else if (hz - hz.round()).abs() < 0.05 {
        format!("{hz:.0}")
    } else {
        format!("{hz:.1}")
    }
}

fn fmt_freq_full(hz: f64) -> String {
    if hz >= 1000.0 {
        format!("{:.2} kHz", hz / 1000.0)
    } else if hz >= 100.0 {
        format!("{hz:.1} Hz")
    } else if hz >= 10.0 {
        format!("{hz:.2} Hz")
    } else {
        format!("{hz:.3} Hz")
    }
}

fn nice_step(span: f64, target_ticks: usize, candidates: &[f64]) -> f64 {
    let raw = (span / target_ticks.max(2) as f64).max(1e-6);
    for &c in candidates {
        if c >= raw {
            return c;
        }
    }
    *candidates.last().unwrap_or(&20.0)
}

fn draw_dashed_line(
    mut p: Painter,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    dash: f32,
    gap: f32,
) -> Painter {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len = dx.hypot(dy);
    if len <= 1e-3 {
        return p;
    }
    let ux = dx / len;
    let uy = dy / len;
    let step = (dash + gap).max(1.0);
    let mut dist = 0.0_f32;
    p = p.begin_path();
    while dist < len {
        let end = (dist + dash).min(len);
        p = p
            .move_to(x0 + ux * dist, y0 + uy * dist)
            .line_to(x0 + ux * end, y0 + uy * end);
        dist += step;
    }
    p.stroke()
}

fn draw_dashed_polyline(mut p: Painter, pts: &[(f32, f32)], dash: f32, gap: f32) -> Painter {
    if pts.len() < 2 {
        return p;
    }
    for seg in pts.windows(2) {
        p = draw_dashed_line(p, seg[0].0, seg[0].1, seg[1].0, seg[1].1, dash, gap);
    }
    p
}

fn compute_db_range(points: &[SysIdPlotPoint], ref_points: &[SysIdPlotPoint]) -> (f64, f64, f64) {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for pt in points.iter().chain(ref_points.iter()) {
        if pt.mag_db.is_finite() {
            lo = lo.min(pt.mag_db);
            hi = hi.max(pt.mag_db);
        }
    }
    if !lo.is_finite() || !hi.is_finite() {
        return (-40.0, 20.0, 10.0);
    }
    lo = lo.min(-6.0);
    hi = hi.max(6.0);
    let pad = ((hi - lo) * 0.12).max(4.0);
    let raw_lo = (lo - pad).clamp(-120.0, 60.0);
    let raw_hi = (hi + pad).clamp(-100.0, 80.0);
    let step = nice_step(
        raw_hi - raw_lo,
        5,
        &[3.0, 6.0, 10.0, 15.0, 20.0, 30.0, 40.0],
    );
    let min_v = (raw_lo / step).floor() * step;
    let max_v = (raw_hi / step).ceil() * step;
    (min_v, max_v.max(min_v + step), step)
}

fn compute_phase_range(
    points: &[SysIdPlotPoint],
    ref_points: &[SysIdPlotPoint],
) -> (f64, f64, f64) {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for pt in points.iter().chain(ref_points.iter()) {
        if pt.phase_deg.is_finite() {
            lo = lo.min(pt.phase_deg);
            hi = hi.max(pt.phase_deg);
        }
    }
    if !lo.is_finite() || !hi.is_finite() {
        return (-225.0, 45.0, 45.0);
    }
    lo = lo.min(-180.0);
    hi = hi.max(0.0);
    let step = nice_step(hi - lo, 5, &[30.0, 45.0, 60.0, 90.0, 180.0]);
    let min_v = ((lo - 10.0) / step).floor() * step;
    let max_v = ((hi + 10.0) / step).ceil() * step;
    (min_v, max_v.max(min_v + step), step)
}

fn interp_at_freq(points: &[SysIdPlotPoint], hz: f64) -> Option<(f64, f64)> {
    if points.is_empty() {
        return None;
    }
    if hz <= points[0].hz {
        return Some((points[0].mag_db, points[0].phase_deg));
    }
    let last = points.last()?;
    if hz >= last.hz {
        return Some((last.mag_db, last.phase_deg));
    }
    for w in points.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        if hz >= a.hz && hz <= b.hz && b.hz > a.hz {
            let t = ((hz.log10() - a.hz.log10()) / (b.hz.log10() - a.hz.log10())).clamp(0.0, 1.0);
            return Some((
                a.mag_db + t * (b.mag_db - a.mag_db),
                a.phase_deg + t * (b.phase_deg - a.phase_deg),
            ));
        }
    }
    None
}

pub(super) fn paint_bode_canvas(input: &BodeRenderInput<'_>) -> Painter {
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
    let sub_grid = if is_dark {
        [26, 30, 38]
    } else {
        [240, 242, 246]
    };
    let zero_col = if is_dark {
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
    let phase_col = pal::scope_rgb(is_dark, 0);
    let coh_col = pal::scope_rgb(is_dark, 5);
    let ref_col = pal::scope_rgb(is_dark, 2);
    let warn_col = if is_dark {
        [248, 113, 113]
    } else {
        [212, 58, 74]
    };
    let ok_col = if is_dark {
        [56, 218, 110]
    } else {
        [21, 150, 68]
    };
    let sweep_col = if is_dark {
        [250, 204, 21]
    } else {
        [196, 130, 6]
    };

    let pad_l = 54.0_f32;
    let pad_r = 16.0_f32;
    let pad_t = 14.0_f32;
    let pad_b = 24.0_f32;
    let gap = 18.0_f32;
    let plot_w = (w - pad_l - pad_r).max(80.0);
    let avail_h = (h - pad_t - pad_b - gap * 2.0).max(120.0);
    let mag_h = (avail_h * 0.48).max(60.0);
    let phase_h = (avail_h * 0.36).max(48.0);
    let coh_h = (avail_h - mag_h - phase_h).max(26.0);

    let mag_top = pad_t;
    let phase_top = mag_top + mag_h + gap;
    let coh_top = phase_top + phase_h + gap;

    let mut f_min = input.start_hz.max(0.05);
    let mut f_max = input.end_hz.max(f_min * 1.5);
    for pt in input.points.iter().chain(input.ref_points.iter()) {
        if pt.hz > 0.0 {
            f_min = f_min.min(pt.hz);
            f_max = f_max.max(pt.hz);
        }
    }
    let log_min = f_min.log10();
    let log_max = f_max.log10().max(log_min + 0.3);
    let log_span = log_max - log_min;

    let x_of = |hz: f64| -> f32 {
        let safe_hz = if hz.is_finite() { hz.max(1e-4) } else { f_min };
        let t = ((safe_hz.log10() - log_min) / log_span).clamp(0.0, 1.0) as f32;
        pad_l + t * plot_w
    };

    let (db_min, db_max, db_step) = compute_db_range(input.points, input.ref_points);
    let db_span = (db_max - db_min).max(1.0);
    let y_mag = |db: f64| -> f32 {
        let safe_db = if db.is_finite() { db } else { db_min };
        let t = ((safe_db.clamp(db_min, db_max) - db_min) / db_span) as f32;
        mag_top + (1.0 - t) * mag_h
    };

    let (ph_min, ph_max, ph_step) = compute_phase_range(input.points, input.ref_points);
    let ph_span = (ph_max - ph_min).max(1.0);
    let y_phase = |deg: f64| -> f32 {
        let safe_deg = if deg.is_finite() { deg } else { ph_min };
        let t = ((safe_deg.clamp(ph_min, ph_max) - ph_min) / ph_span) as f32;
        phase_top + (1.0 - t) * phase_h
    };

    let y_coh = |c: f64| -> f32 {
        let safe_c = if c.is_finite() { c } else { 0.0 };
        let t = safe_c.clamp(0.0, 1.0) as f32;
        coh_top + (1.0 - t) * coh_h
    };

    let mono_font = "500 10px ui-monospace, 'SF Mono', Consolas, monospace";
    let title_font = pal::canvas_font_ui(600, 10.5);

    let mut p = Painter::new()
        .fill_style(rgb_c(bg[0], bg[1], bg[2]))
        .begin_path()
        .rect(rect_bounds(0.0, 0.0, w, h))
        .fill();

    for &(top, sub_h) in &[(mag_top, mag_h), (phase_top, phase_h), (coh_top, coh_h)] {
        p = p
            .fill_style(rgb_c(panel_bg[0], panel_bg[1], panel_bg[2]))
            .begin_path()
            .rect(rect_bounds(pad_l, top, plot_w, sub_h))
            .fill();
    }

    let dec_start = log_min.floor() as i32;
    let dec_end = log_max.ceil() as i32;
    for dec in dec_start..=dec_end {
        let base = 10.0_f64.powi(dec);
        for mult in 1..=9 {
            let hz = base * f64::from(mult);
            if hz < f_min * 0.999 || hz > f_max * 1.001 {
                continue;
            }
            let x = x_of(hz);
            let is_major = mult == 1;
            let show_label = is_major || (log_span < 1.3 && matches!(mult, 2 | 5));
            let col = if is_major { grid } else { sub_grid };
            for &(top, sub_h) in &[(mag_top, mag_h), (phase_top, phase_h), (coh_top, coh_h)] {
                p = p
                    .stroke_style(rgb_c(col[0], col[1], col[2]))
                    .line_width(if is_major { 0.9 } else { 0.6 })
                    .begin_path()
                    .move_to(x, top)
                    .line_to(x, top + sub_h)
                    .stroke();
            }
            if show_label {
                p = p
                    .font(mono_font)
                    .fill_style(rgb_c(muted[0], muted[1], muted[2]))
                    .text_align(CanvasTextAlign::Center)
                    .text_baseline(CanvasTextBaseline::Top)
                    .fill_text(&fmt_freq_tick(hz), x, coh_top + coh_h + 5.0);
            }
        }
    }

    let mut db = db_min;
    let mut guard = 0;
    while db <= db_max + 1e-6 && guard < 32 {
        let y = y_mag(db);
        let is_zero = db.abs() < 1e-3;
        let col = if is_zero { zero_col } else { grid };
        let (baseline, label_y) = if (y - mag_top).abs() < 3.0 {
            (CanvasTextBaseline::Top, y + 1.0)
        } else if (mag_top + mag_h - y).abs() < 3.0 {
            (CanvasTextBaseline::Bottom, y - 1.0)
        } else {
            (CanvasTextBaseline::Middle, y)
        };
        p = p
            .stroke_style(rgb_c(col[0], col[1], col[2]))
            .line_width(if is_zero { 1.1 } else { 0.7 })
            .begin_path()
            .move_to(pad_l, y)
            .line_to(pad_l + plot_w, y)
            .stroke()
            .font(mono_font)
            .fill_style(rgb_c(muted[0], muted[1], muted[2]))
            .text_align(CanvasTextAlign::Right)
            .text_baseline(baseline)
            .fill_text(&format!("{db:.0}"), pad_l - 6.0, label_y);
        db += db_step;
        guard += 1;
    }

    if input.view_mode == SysIdViewMode::Measured && (-3.0 >= db_min && -3.0 <= db_max) {
        let y3 = y_mag(-3.0);
        p = p
            .stroke_style(rgba_c(warn_col[0], warn_col[1], warn_col[2], 0.45))
            .line_width(1.0);
        p = draw_dashed_line(p, pad_l, y3, pad_l + plot_w, y3, 4.0, 4.0);
    }

    let mut deg = ph_min;
    guard = 0;
    while deg <= ph_max + 1e-6 && guard < 32 {
        let y = y_phase(deg);
        let is_crit = (deg + 180.0).abs() < 1e-3;
        let is_zero = deg.abs() < 1e-3;
        if is_crit {
            p = p
                .stroke_style(rgba_c(warn_col[0], warn_col[1], warn_col[2], 0.58))
                .line_width(1.1);
            p = draw_dashed_line(p, pad_l, y, pad_l + plot_w, y, 5.0, 4.0);
        } else {
            let col = if is_zero { zero_col } else { grid };
            p = p
                .stroke_style(rgb_c(col[0], col[1], col[2]))
                .line_width(if is_zero { 1.0 } else { 0.7 })
                .begin_path()
                .move_to(pad_l, y)
                .line_to(pad_l + plot_w, y)
                .stroke();
        }
        let (baseline, label_y) = if (y - phase_top).abs() < 3.0 {
            (CanvasTextBaseline::Top, y + 1.0)
        } else if (phase_top + phase_h - y).abs() < 3.0 {
            (CanvasTextBaseline::Bottom, y - 1.0)
        } else {
            (CanvasTextBaseline::Middle, y)
        };
        p = p
            .font(mono_font)
            .fill_style(if is_crit {
                rgb_c(warn_col[0], warn_col[1], warn_col[2])
            } else {
                rgb_c(muted[0], muted[1], muted[2])
            })
            .text_align(CanvasTextAlign::Right)
            .text_baseline(baseline)
            .fill_text(&format!("{deg:.0}°"), pad_l - 6.0, label_y);
        deg += ph_step;
        guard += 1;
    }

    for &(cv, lbl) in &[(0.0, "0"), (0.8, "0.8"), (1.0, "1")] {
        let y = y_coh(cv);
        if (cv - 0.8).abs() < 1e-3 {
            p = p
                .stroke_style(rgba_c(coh_col[0], coh_col[1], coh_col[2], 0.35))
                .line_width(0.8);
            p = draw_dashed_line(p, pad_l, y, pad_l + plot_w, y, 3.0, 3.0);
        }
        let (baseline, label_y) = if (y - coh_top).abs() < 3.0 {
            (CanvasTextBaseline::Top, y + 1.0)
        } else if (coh_top + coh_h - y).abs() < 3.0 {
            (CanvasTextBaseline::Bottom, y - 1.0)
        } else {
            (CanvasTextBaseline::Middle, y)
        };
        p = p
            .font(mono_font)
            .fill_style(rgb_c(muted[0], muted[1], muted[2]))
            .text_align(CanvasTextAlign::Right)
            .text_baseline(baseline)
            .fill_text(lbl, pad_l - 6.0, label_y);
    }

    if input.ref_points.len() >= 2 {
        let ref_mag: Vec<(f32, f32)> = input
            .ref_points
            .iter()
            .map(|pt| (x_of(pt.hz), y_mag(pt.mag_db)))
            .collect();
        let ref_ph: Vec<(f32, f32)> = input
            .ref_points
            .iter()
            .map(|pt| (x_of(pt.hz), y_phase(pt.phase_deg)))
            .collect();
        p = p
            .stroke_style(rgba_c(ref_col[0], ref_col[1], ref_col[2], 0.72))
            .line_width(1.6);
        p = draw_dashed_polyline(p, &ref_mag, 5.0, 4.0);
        p = p
            .stroke_style(rgba_c(ref_col[0], ref_col[1], ref_col[2], 0.68))
            .line_width(1.5);
        p = draw_dashed_polyline(p, &ref_ph, 5.0, 4.0);
    }

    if !input.points.is_empty() {
        if input.points.len() >= 2 {
            p = p
                .fill_style(rgba_c(coh_col[0], coh_col[1], coh_col[2], 0.16))
                .begin_path()
                .move_to(x_of(input.points[0].hz), coh_top + coh_h);
            for pt in input.points {
                p = p.line_to(x_of(pt.hz), y_coh(pt.coherence));
            }
            p = p
                .line_to(x_of(input.points.last().unwrap().hz), coh_top + coh_h)
                .close_path()
                .fill();

            p = p
                .stroke_style(rgba_c(
                    coh_col[0],
                    coh_col[1],
                    coh_col[2],
                    if is_dark { 0.18 } else { 0.11 },
                ))
                .line_width(3.8)
                .begin_path();
            for (i, pt) in input.points.iter().enumerate() {
                let (x, y) = (x_of(pt.hz), y_coh(pt.coherence));
                p = if i == 0 {
                    p.move_to(x, y)
                } else {
                    p.line_to(x, y)
                };
            }
            p = p.stroke();

            p = p
                .stroke_style(rgb_c(coh_col[0], coh_col[1], coh_col[2]))
                .line_width(1.5)
                .begin_path();
            for (i, pt) in input.points.iter().enumerate() {
                let (x, y) = (x_of(pt.hz), y_coh(pt.coherence));
                p = if i == 0 {
                    p.move_to(x, y)
                } else {
                    p.line_to(x, y)
                };
            }
            p = p.stroke();

            p = p
                .stroke_style(rgba_c(
                    primary_col[0],
                    primary_col[1],
                    primary_col[2],
                    if is_dark { 0.19 } else { 0.12 },
                ))
                .line_width(5.0)
                .begin_path();
            for (i, pt) in input.points.iter().enumerate() {
                let (x, y) = (x_of(pt.hz), y_mag(pt.mag_db));
                p = if i == 0 {
                    p.move_to(x, y)
                } else {
                    p.line_to(x, y)
                };
            }
            p = p.stroke();

            p = p
                .stroke_style(rgb_c(primary_col[0], primary_col[1], primary_col[2]))
                .line_width(2.2)
                .begin_path();
            for (i, pt) in input.points.iter().enumerate() {
                let (x, y) = (x_of(pt.hz), y_mag(pt.mag_db));
                p = if i == 0 {
                    p.move_to(x, y)
                } else {
                    p.line_to(x, y)
                };
            }
            p = p.stroke();

            p = p
                .stroke_style(rgba_c(
                    phase_col[0],
                    phase_col[1],
                    phase_col[2],
                    if is_dark { 0.18 } else { 0.11 },
                ))
                .line_width(4.6)
                .begin_path();
            for (i, pt) in input.points.iter().enumerate() {
                let (x, y) = (x_of(pt.hz), y_phase(pt.phase_deg));
                p = if i == 0 {
                    p.move_to(x, y)
                } else {
                    p.line_to(x, y)
                };
            }
            p = p.stroke();

            p = p
                .stroke_style(rgb_c(phase_col[0], phase_col[1], phase_col[2]))
                .line_width(2.0)
                .begin_path();
            for (i, pt) in input.points.iter().enumerate() {
                let (x, y) = (x_of(pt.hz), y_phase(pt.phase_deg));
                p = if i == 0 {
                    p.move_to(x, y)
                } else {
                    p.line_to(x, y)
                };
            }
            p = p.stroke();
        }

        let show_dots = input.points.len() <= 60;
        if show_dots {
            for pt in input.points {
                let x = x_of(pt.hz);
                let ym = y_mag(pt.mag_db);
                let yp = y_phase(pt.phase_deg);
                p = p
                    .fill_style(rgb_c(primary_col[0], primary_col[1], primary_col[2]))
                    .begin_path()
                    .arc(x, ym, 2.4, 0.0, std::f32::consts::TAU)
                    .fill()
                    .fill_style(rgb_c(phase_col[0], phase_col[1], phase_col[2]))
                    .begin_path()
                    .arc(x, yp, 2.2, 0.0, std::f32::consts::TAU)
                    .fill();
            }
        }
    }

    match input.view_mode {
        SysIdViewMode::Measured => {
            if let (Some(bw), Some(dc)) = (input.metrics.bandwidth_3db_hz, input.metrics.dc_gain_db)
            {
                let x = x_of(bw);
                let y = y_mag(dc - 3.0);
                p = p
                    .stroke_style(rgba_c(ok_col[0], ok_col[1], ok_col[2], 0.72))
                    .line_width(1.1);
                p = draw_dashed_line(p, x, mag_top, x, mag_top + mag_h, 3.0, 3.0);
                p = p
                    .fill_style(rgb_c(ok_col[0], ok_col[1], ok_col[2]))
                    .begin_path()
                    .arc(x, y, 4.0, 0.0, std::f32::consts::TAU)
                    .fill()
                    .font(mono_font)
                    .text_align(if x > pad_l + plot_w - 90.0 {
                        CanvasTextAlign::Right
                    } else {
                        CanvasTextAlign::Left
                    })
                    .text_baseline(CanvasTextBaseline::Bottom)
                    .fill_text(
                        &format!("-3 dB {}", fmt_freq_full(bw)),
                        if x > pad_l + plot_w - 90.0 {
                            x - 6.0
                        } else {
                            x + 6.0
                        },
                        (y - 4.0).max(mag_top + 14.0),
                    );
            }
        }
        SysIdViewMode::OpenLoop => {
            if let (Some(fc), Some(pm)) =
                (input.metrics.crossover_hz, input.metrics.phase_margin_deg)
            {
                let x = x_of(fc);
                let y0 = y_mag(0.0);
                let y180 = y_phase(-180.0);
                let y_pm = y_phase(pm - 180.0);
                let margin_col = if pm >= 35.0 { ok_col } else { warn_col };
                p = p
                    .stroke_style(rgba_c(margin_col[0], margin_col[1], margin_col[2], 0.65))
                    .line_width(1.1);
                p = draw_dashed_line(p, x, mag_top, x, phase_top + phase_h, 3.0, 3.0);
                p = p
                    .stroke_style(rgb_c(margin_col[0], margin_col[1], margin_col[2]))
                    .line_width(2.2)
                    .begin_path()
                    .move_to(x, y180)
                    .line_to(x, y_pm)
                    .stroke()
                    .fill_style(rgb_c(margin_col[0], margin_col[1], margin_col[2]))
                    .begin_path()
                    .arc(x, y0, 3.8, 0.0, std::f32::consts::TAU)
                    .fill()
                    .begin_path()
                    .arc(x, y_pm, 3.8, 0.0, std::f32::consts::TAU)
                    .fill()
                    .font(mono_font)
                    .text_align(if x > pad_l + plot_w - 95.0 {
                        CanvasTextAlign::Right
                    } else {
                        CanvasTextAlign::Left
                    })
                    .text_baseline(CanvasTextBaseline::Middle)
                    .fill_text(
                        &format!("PM {pm:.1}°"),
                        if x > pad_l + plot_w - 95.0 {
                            x - 6.0
                        } else {
                            x + 6.0
                        },
                        (y180 + y_pm) * 0.5,
                    );
            }
            if let (Some(f180), Some(gm)) =
                (input.metrics.phase_cross_hz, input.metrics.gain_margin_db)
            {
                let x = x_of(f180);
                let y0 = y_mag(0.0);
                let y_gm = y_mag(-gm);
                let col = if gm >= 6.0 { ok_col } else { warn_col };
                p = p
                    .stroke_style(rgb_c(col[0], col[1], col[2]))
                    .line_width(2.0)
                    .begin_path()
                    .move_to(x, y0)
                    .line_to(x, y_gm)
                    .stroke()
                    .fill_style(rgb_c(col[0], col[1], col[2]))
                    .begin_path()
                    .arc(x, y_gm, 3.6, 0.0, std::f32::consts::TAU)
                    .fill()
                    .font(mono_font)
                    .text_align(if x > pad_l + plot_w - 95.0 {
                        CanvasTextAlign::Right
                    } else {
                        CanvasTextAlign::Left
                    })
                    .text_baseline(CanvasTextBaseline::Middle)
                    .fill_text(
                        &format!("GM {gm:.1} dB"),
                        if x > pad_l + plot_w - 95.0 {
                            x - 6.0
                        } else {
                            x + 6.0
                        },
                        (y0 + y_gm) * 0.5,
                    );
            }
        }
        SysIdViewMode::Sensitivity => {
            if let (Some(ms), Some(f_ms)) = (
                input.metrics.sensitivity_peak_db,
                input.metrics.sensitivity_peak_hz,
            ) {
                let x = x_of(f_ms);
                let y = y_mag(ms);
                let col = if ms <= 6.0 { ok_col } else { warn_col };
                p = p
                    .fill_style(rgb_c(col[0], col[1], col[2]))
                    .begin_path()
                    .arc(x, y, 4.0, 0.0, std::f32::consts::TAU)
                    .fill()
                    .font(mono_font)
                    .text_align(if x > pad_l + plot_w - 95.0 {
                        CanvasTextAlign::Right
                    } else {
                        CanvasTextAlign::Left
                    })
                    .text_baseline(CanvasTextBaseline::Bottom)
                    .fill_text(
                        &format!("Ms {ms:.1} dB"),
                        if x > pad_l + plot_w - 95.0 {
                            x - 6.0
                        } else {
                            x + 6.0
                        },
                        (y - 4.0).max(mag_top + 14.0),
                    );
            }
        }
    }

    if input.running && input.current_hz > 0.0 {
        let x = x_of(input.current_hz);
        p = p
            .stroke_style(rgba_c(sweep_col[0], sweep_col[1], sweep_col[2], 0.16))
            .line_width(7.0)
            .begin_path()
            .move_to(x, mag_top)
            .line_to(x, coh_top + coh_h)
            .stroke()
            .stroke_style(rgba_c(sweep_col[0], sweep_col[1], sweep_col[2], 0.88))
            .line_width(1.6)
            .begin_path()
            .move_to(x, mag_top)
            .line_to(x, coh_top + coh_h)
            .stroke()
            .fill_style(rgba_c(sweep_col[0], sweep_col[1], sweep_col[2], 0.28))
            .begin_path()
            .arc(x, mag_top + 2.0, 4.8, 0.0, std::f32::consts::TAU)
            .fill()
            .fill_style(rgb_c(sweep_col[0], sweep_col[1], sweep_col[2]))
            .begin_path()
            .arc(x, mag_top + 2.0, 2.4, 0.0, std::f32::consts::TAU)
            .fill();
        let tag = format!(
            "{} · {}",
            fmt_freq_full(input.current_hz),
            if input.in_settle {
                "稳定中"
            } else {
                "采集中"
            }
        );
        let tw = 116.0_f32;
        let tx = (x + 6.0).min(pad_l + plot_w - tw - 4.0).max(pad_l + 4.0);
        p = p
            .fill_style(rgba_c(sweep_col[0], sweep_col[1], sweep_col[2], 0.18))
            .begin_path()
            .round_rect(rect_bounds(tx, mag_top + 4.0, tw, 18.0), px(4.0))
            .fill()
            .stroke_style(rgba_c(sweep_col[0], sweep_col[1], sweep_col[2], 0.45))
            .line_width(1.0)
            .begin_path()
            .round_rect(rect_bounds(tx, mag_top + 4.0, tw, 18.0), px(4.0))
            .stroke()
            .font(mono_font)
            .fill_style(rgb_c(sweep_col[0], sweep_col[1], sweep_col[2]))
            .text_align(CanvasTextAlign::Left)
            .text_baseline(CanvasTextBaseline::Middle)
            .fill_text(&tag, tx + 6.0, mag_top + 13.0);
    }

    for &(top, sub_h, title) in &[
        (mag_top, mag_h, "幅频 (dB)"),
        (phase_top, phase_h, "相频 (°)"),
        (coh_top, coh_h, "相干度 γ²"),
    ] {
        p = p
            .stroke_style(rgb_c(border[0], border[1], border[2]))
            .line_width(1.0)
            .begin_path()
            .rect(rect_bounds(pad_l, top, plot_w, sub_h))
            .stroke()
            .font(&title_font)
            .fill_style(rgb_c(muted[0], muted[1], muted[2]))
            .text_align(CanvasTextAlign::Left)
            .text_baseline(CanvasTextBaseline::Top)
            .fill_text(title, pad_l + 8.0, top + 5.0);
    }

    p = p
        .font(mono_font)
        .fill_style(rgb_c(muted[0], muted[1], muted[2]))
        .text_align(CanvasTextAlign::Right)
        .text_baseline(CanvasTextBaseline::Top)
        .fill_text("Hz (对数)", pad_l + plot_w, coh_top + coh_h + 5.0);

    if let Some(hx) = input.hover_x
        && hx >= pad_l
        && hx <= pad_l + plot_w
        && !input.points.is_empty()
    {
        let frac = f64::from((hx - pad_l) / plot_w).clamp(0.0, 1.0);
        let hover_log = log_min + frac * log_span;
        if let Some(nearest) = input.points.iter().min_by(|a, b| {
            let da = (a.hz.max(1e-4).log10() - hover_log).abs();
            let db = (b.hz.max(1e-4).log10() - hover_log).abs();
            da.total_cmp(&db)
        }) {
            let x = x_of(nearest.hz);
            let ym = y_mag(nearest.mag_db);
            let yp = y_phase(nearest.phase_deg);
            let yc = y_coh(nearest.coherence);

            p = p
                .stroke_style(rgba_c(txt[0], txt[1], txt[2], 0.35))
                .line_width(1.0);
            p = draw_dashed_line(p, x, mag_top, x, coh_top + coh_h, 3.0, 3.0);

            for &(cy, col) in &[(ym, primary_col), (yp, phase_col), (yc, coh_col)] {
                p = p
                    .fill_style(rgba_c(
                        col[0],
                        col[1],
                        col[2],
                        if is_dark { 0.25 } else { 0.18 },
                    ))
                    .begin_path()
                    .arc(x, cy, 7.6, 0.0, std::f32::consts::TAU)
                    .fill()
                    .fill_style(rgb_c(bg[0], bg[1], bg[2]))
                    .begin_path()
                    .arc(x, cy, 5.0, 0.0, std::f32::consts::TAU)
                    .fill()
                    .stroke_style(rgb_c(col[0], col[1], col[2]))
                    .line_width(2.0)
                    .begin_path()
                    .arc(x, cy, 4.2, 0.0, std::f32::consts::TAU)
                    .stroke();
            }

            let delta = interp_at_freq(input.ref_points, nearest.hz);
            let mut lines = vec![
                format!("f = {}", fmt_freq_full(nearest.hz)),
                format!(
                    "幅值 {:+.2} dB (×{:.3})",
                    nearest.mag_db, nearest.mag_linear
                ),
                format!("相位 {:+.1}°", nearest.phase_deg),
                format!("相干度 γ² = {:.3}", nearest.coherence),
            ];
            if let Some((r_db, r_ph)) = delta {
                lines.push(format!(
                    "较参考 {:+.2} dB · {:+.1}°",
                    nearest.mag_db - r_db,
                    nearest.phase_deg - r_ph
                ));
            }
            let tip_w = 188.0_f32;
            let tip_h = 12.0 + lines.len() as f32 * 15.0;
            let tip_x = if x + 12.0 + tip_w <= pad_l + plot_w {
                x + 12.0
            } else {
                (x - 12.0 - tip_w).max(pad_l + 6.0)
            };
            let tip_y = mag_top + 8.0;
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
                .text_align(CanvasTextAlign::Left)
                .text_baseline(CanvasTextBaseline::Top);
            for (idx, line) in lines.iter().enumerate() {
                let col = match idx {
                    0 => txt,
                    1 => primary_col,
                    2 => phase_col,
                    3 => coh_col,
                    _ => ref_col,
                };
                p = p.fill_style(rgb_c(col[0], col[1], col[2])).fill_text(
                    line,
                    tip_x + 9.0,
                    tip_y + 7.0 + idx as f32 * 15.0,
                );
            }
        }
    }

    p
}
