use super::{config::Timing, labels::PwmTimingLabels};
use crate::ui::{
    canvas_plot::{clip_seg, rect_bounds, rgb_c, rgba_c},
    theme::pal,
};
use nsh_core::{
    canvas::{CanvasTextAlign, CanvasTextBaseline, LineCap, LineJoin},
    element::Painter,
    geometry::px,
};

#[derive(Clone, Copy, Debug)]
pub struct PwmTimingViewport {
    pub u_start: f64,
    pub u_span: f64,
    pub anim_frac: f64,
    pub mod_phase: f64,
    pub playing: bool,
    pub hover_x: Option<f32>,
}

impl Default for PwmTimingViewport {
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

#[derive(Clone, Copy, Debug, PartialEq)]
struct ComplementaryEdges {
    rise: f32,
    fall: f32,
    high_on: f32,
    high_off: f32,
    low_off: f32,
    low_on: f32,
    deadtime: f32,
}

fn complementary_edges(cyc: i32, duty: f32, dt_u: f32) -> ComplementaryEdges {
    let d = duty.clamp(0.01, 0.99);
    let rise = cyc as f32 + 0.5 * (1.0 - d);
    let fall = cyc as f32 + 0.5 * (1.0 + d);
    let max_dt = 0.45 * d.min(1.0 - d);
    let deadtime = dt_u.clamp(0.0, max_dt);
    ComplementaryEdges {
        rise,
        fall,
        high_on: rise + deadtime,
        high_off: fall,
        low_off: rise,
        low_on: fall + deadtime,
        deadtime,
    }
}

pub fn pwm_timing_plot_x_bounds(width: f32) -> (f32, f32) {
    let w = width.max(420.0);
    let pad_l = 112.0_f32;
    let pad_r = 18.0_f32;
    (pad_l, (w - pad_l - pad_r).max(180.0))
}

fn estimate_canvas_text_width(text: &str, size_px: f32) -> f32 {
    let scale = size_px / 10.0;
    text.chars()
        .map(|ch| {
            let base = if ch == ' ' || ch == '·' {
                3.6
            } else if ch.is_ascii() {
                6.0
            } else {
                10.6
            };
            base * scale
        })
        .sum()
}

const DEADTIME_LEGEND_LABEL: &str = "死区 t_d (上下管全关)";
const LEGEND_X0: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct TimingHeaderLayout {
    pad_t: f32,
    legend_y: f32,
    readout_y: f32,
    single_row: bool,
    deadtime_width: f32,
}

fn legend_item_slot_width(label: &str) -> f32 {
    18.0 + estimate_canvas_text_width(label, 10.0) + 13.0
}

fn compute_header_layout(plot_x1: f32, labels: &PwmTimingLabels) -> TimingHeaderLayout {
    let line_labels = [
        "三角载波 CNT",
        labels.u_fund_label.as_str(),
        "V 相 CCR",
        "W 相 CCR",
        "CCR 采样阶梯",
    ];
    let lines_w: f32 = line_labels.into_iter().map(legend_item_slot_width).sum();
    let deadtime_width = 14.0 + estimate_canvas_text_width(DEADTIME_LEGEND_LABEL, 10.0);
    let legend_width = lines_w + deadtime_width;
    let max_stage_w = labels
        .stages
        .iter()
        .map(|(full, _)| full.as_str())
        .chain(["V₀ 稳定等待", "ADC 采样", "空闲余量"])
        .map(|stage| {
            estimate_canvas_text_width(
                &format!("t = 999.9 μs · U 100% / V 100% / W 100% · {stage}"),
                10.4,
            )
        })
        .fold(0.0_f32, f32::max);
    let single_row = LEGEND_X0 + legend_width + 18.0 + max_stage_w <= plot_x1;
    if single_row {
        TimingHeaderLayout {
            pad_t: 30.0,
            legend_y: 15.0,
            readout_y: 15.0,
            single_row: true,
            deadtime_width,
        }
    } else {
        TimingHeaderLayout {
            pad_t: 46.0,
            legend_y: 14.0,
            readout_y: 33.0,
            single_row: false,
            deadtime_width,
        }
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

pub(super) fn paint_pwm_timing_canvas(
    width: f32,
    height: f32,
    timing: Timing,
    vp: PwmTimingViewport,
    labels: &PwmTimingLabels,
    is_dark: bool,
) -> Painter {
    let w = width.max(420.0);
    let h = height.max(380.0);
    let Timing {
        pwm_hz: eff_pwm_hz,
        divider: div,
        deadtime_ns: dt_ns,
        adc_trigger_offset_ns,
        adc_conversion_us,
        ..
    } = timing;
    let t_pwm_us = 1_000_000.0 / eff_pwm_hz;
    let trig_offset_u = ((adc_trigger_offset_ns / 1000.0) / t_pwm_us).clamp(0.0, 0.25) as f32;
    let adc_dur_u = (adc_conversion_us / t_pwm_us).clamp(0.002, 0.25) as f32;

    let bg = if is_dark {
        [26, 29, 35]
    } else {
        [241, 242, 245]
    };
    let card_bg = if is_dark {
        [31, 34, 40]
    } else {
        [255, 255, 255]
    };
    let border = if is_dark {
        [49, 52, 58]
    } else {
        [202, 203, 205]
    };
    let grid_c = if is_dark {
        [45, 48, 54]
    } else {
        [228, 228, 231]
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

    let carrier_rgb = if is_dark {
        [210, 215, 224]
    } else {
        [76, 82, 94]
    };
    let u_rgb = if is_dark {
        [255, 212, 0]
    } else {
        [224, 170, 0]
    };
    let v_rgb = if is_dark { [0, 220, 48] } else { [0, 176, 36] };
    let w_rgb = if is_dark {
        [255, 64, 64]
    } else {
        [220, 38, 38]
    };
    let brand_rgb = if is_dark { [30, 230, 74] } else { [0, 158, 32] };
    let violet_rgb = if is_dark {
        [185, 162, 255]
    } else {
        [110, 86, 196]
    };
    let coral = if is_dark {
        [255, 36, 36]
    } else {
        [230, 16, 16]
    };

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

    let (pad_l, plot_w) = pwm_timing_plot_x_bounds(w);
    let plot_x0 = pad_l;
    let plot_x1 = pad_l + plot_w;
    let header = compute_header_layout(plot_x1, labels);
    let pad_t = header.pad_t;
    let pad_b = 24.0_f32;
    let plot_h = (h - pad_t - pad_b).max(300.0);

    let u_span = vp.u_span.clamp(0.04, 24.0) as f32;
    let u_min = vp.u_start as f32;
    let u_max = u_min + u_span;
    let u_to_x = |u: f32| -> f32 { plot_x0 + ((u - u_min) / u_span) * plot_w };
    let x_to_u = |x: f32| -> f32 { u_min + ((x - plot_x0) / plot_w) * u_span };

    let svpwm_fund_at = |u| super::waveform::fundamental(u, vp.mod_phase);
    let cyc_start = u_min.floor() as i32 - 1;
    let cyc_end = u_max.ceil() as i32 + 1;
    let ccr_for_cycle = super::waveform::duty_lookup(cyc_start, cyc_end, div, vp.mod_phase);
    let tri_val = |u: f32| timing.carrier_at(u);

    let scan_u = u_min + (vp.anim_frac.rem_euclid(1.0) as f32) * u_span;
    let probe_u = vp
        .hover_x
        .filter(|hx| *hx >= plot_x0 && *hx <= plot_x1)
        .map(x_to_u)
        .unwrap_or(scan_u);

    {
        let p_cyc = probe_u.floor() as i32;
        let [du, dv, dw] = ccr_for_cycle(p_cyc);
        let foc_base = (p_cyc.div_euclid(div as i32) * (div as i32)) as f32;
        let rel_u = probe_u - foc_base;
        let adc_end_u = trig_offset_u + adc_dur_u;
        let isr_avail_u = (div as f32 - adc_end_u).max(0.1);
        let rel_isr = (rel_u - adc_end_u) / isr_avail_u;
        let stage_name = if rel_u < trig_offset_u {
            "V₀ 稳定等待"
        } else if rel_u < adc_end_u {
            "ADC 采样"
        } else if rel_isr < 0.20 {
            labels.stages[0].0.as_str()
        } else if rel_isr < 0.46 {
            labels.stages[1].0.as_str()
        } else if rel_isr < 0.68 {
            labels.stages[2].0.as_str()
        } else if rel_isr < 0.85 {
            labels.stages[3].0.as_str()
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
            .font(&pal::canvas_font_ui(600, 10.4))
            .text_align(CanvasTextAlign::Right)
            .text_baseline(CanvasTextBaseline::Middle)
            .fill_style(rgb_c(brand_rgb[0], brand_rgb[1], brand_rgb[2]))
            .fill_text(&readout, plot_x1, header.readout_y);
    }

    {
        let legend_items: [(&str, [u8; 3], bool); 5] = [
            ("三角载波 CNT", carrier_rgb, false),
            (labels.u_fund_label.as_str(), u_rgb, false),
            ("V 相 CCR", v_rgb, false),
            ("W 相 CCR", w_rgb, false),
            ("CCR 采样阶梯", text_mut, true),
        ];
        let dt_legend_x_right = plot_x1 - header.deadtime_width;
        let mut lx = LEGEND_X0;
        for (lbl, col, dashed) in legend_items {
            let slot_w = legend_item_slot_width(lbl);
            if !header.single_row && lx + slot_w > dt_legend_x_right - 10.0 {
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
                .move_to(lx, header.legend_y)
                .line_to(lx + 14.0, header.legend_y)
                .stroke()
                .line_dash(&[])
                .font(&pal::canvas_font_ui(500, 10.0))
                .text_align(CanvasTextAlign::Left)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_style(rgb_c(text_pri[0], text_pri[1], text_pri[2]))
                .fill_text(lbl, lx + 18.0, header.legend_y);
            lx += slot_w;
        }
        let dt_x = if header.single_row {
            lx
        } else {
            dt_legend_x_right
        };
        p = p
            .fill_style(rgba_c(coral[0], coral[1], coral[2], 0.36))
            .fill_rect(dt_x, header.legend_y - 4.5, 10.0, 9.0)
            .font(&pal::canvas_font_ui(500, 10.0))
            .text_align(CanvasTextAlign::Left)
            .text_baseline(CanvasTextBaseline::Middle)
            .fill_style(rgb_c(text_mut[0], text_mut[1], text_mut[2]))
            .fill_text(DEADTIME_LEGEND_LABEL, dt_x + 14.0, header.legend_y);
    }

    let tr1_top = pad_t + 4.0;
    let tr1_h = plot_h * 0.27;
    let tr1_bot = tr1_top + tr1_h;

    let pair_gap = 5.0_f32;
    let intra_gap = 2.0_f32;
    let pwm_h = ((plot_h * 0.49 - pair_gap * 2.0 - intra_gap * 3.0) / 6.0).max(16.0);

    let uh_top = tr1_bot + 7.0;
    let uh_bot = uh_top + pwm_h;
    let ul_top = uh_bot + intra_gap;
    let ul_bot = ul_top + pwm_h;

    let vh_top = ul_bot + pair_gap;
    let vh_bot = vh_top + pwm_h;
    let vl_top = vh_bot + intra_gap;
    let vl_bot = vl_top + pwm_h;

    let wh_top = vl_bot + pair_gap;
    let wh_bot = wh_top + pwm_h;
    let wl_top = wh_bot + intra_gap;
    let wl_bot = wl_top + pwm_h;

    let tr_adc_top = wl_bot + 7.0;
    let tr_adc_h = (plot_h * 0.082).max(24.0);
    let tr_adc_bot = tr_adc_top + tr_adc_h;

    let tr_isr_top = tr_adc_bot + 6.0;
    let tr_isr_h = (pad_t + plot_h - tr_isr_top - 4.0).max(26.0);
    let tr_isr_bot = tr_isr_top + tr_isr_h;

    p = p
        .fill_style(rgb_c(card_bg[0], card_bg[1], card_bg[2]))
        .begin_path()
        .round_rect(rect_bounds(plot_x0, pad_t, plot_w, plot_h), px(5.0))
        .fill();

    for y_sep in [
        tr1_bot + 3.5,
        ul_bot + pair_gap * 0.5,
        vl_bot + pair_gap * 0.5,
        wl_bot + 3.5,
        tr_adc_bot + 3.0,
    ] {
        p = p
            .stroke_style(rgb_c(grid_c[0], grid_c[1], grid_c[2]))
            .line_width(1.0)
            .begin_path()
            .move_to(plot_x0 + 1.0, y_sep)
            .line_to(plot_x1 - 1.0, y_sep)
            .stroke();
    }

    for y_sub in [uh_bot + 1.0, vh_bot + 1.0, wh_bot + 1.0] {
        p = p
            .stroke_style(rgba_c(grid_c[0], grid_c[1], grid_c[2], 0.55))
            .line_width(0.75)
            .line_dash(&[px(2.0), px(3.0)])
            .begin_path()
            .move_to(plot_x0 + 1.0, y_sub)
            .line_to(plot_x1 - 1.0, y_sub)
            .stroke()
            .line_dash(&[]);
    }

    let carrier_y = |norm: f32| -> f32 { tr1_bot - 8.0 - norm.clamp(0.0, 1.0) * (tr1_h - 16.0) };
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

    let hs_min = (u_min * 2.0).ceil() as i32;
    let hs_max = (u_max * 2.0).floor() as i32;
    if hs_max - hs_min <= 56 {
        for hs in hs_min..=hs_max {
            let u = hs as f32 * 0.5;
            let x = u_to_x(u);
            if x < plot_x0 + 1.0 || x > plot_x1 - 1.0 {
                continue;
            }
            let is_v0 = hs.rem_euclid(2) == 0;
            if !is_v0 && hs_max - hs_min > 20 {
                continue;
            }
            p = p
                .stroke_style(rgba_c(
                    grid_c[0],
                    grid_c[1],
                    grid_c[2],
                    if is_v0 { 0.95 } else { 0.65 },
                ))
                .line_width(if is_v0 { 0.85 } else { 0.7 })
                .line_dash(&[px(2.0), px(3.0)])
                .begin_path()
                .move_to(x, pad_t + 2.0)
                .line_to(x, pad_t + plot_h - 2.0)
                .stroke()
                .line_dash(&[]);
        }
    }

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
                .font(&pal::canvas_font_ui(500, 10.0))
                .text_align(CanvasTextAlign::Center)
                .text_baseline(CanvasTextBaseline::Middle)
                .fill_style(rgb_c(text_mut[0], text_mut[1], text_mut[2]))
                .fill_text(&lbl, x, pad_t + plot_h + 12.5);
        }
    }

    let phase_colors = [u_rgb, v_rgb, w_rgb];
    let phase_pairs = [
        (0usize, uh_top, uh_bot, ul_top, ul_bot, u_rgb),
        (1usize, vh_top, vh_bot, vl_top, vl_bot, v_rgb),
        (2usize, wh_top, wh_bot, wl_top, wl_bot, w_rgb),
    ];

    {
        let v_hs_start = (u_min * 2.0).floor() as i32 - 1;
        let v_hs_end = (u_max * 2.0).ceil() as i32 + 1;
        let v0_lvl = timing.carrier_v0_level();
        let v7_lvl = 1.0 - v0_lvl;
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
            let y0 = carrier_y(if hs.rem_euclid(2) == 0 {
                v0_lvl
            } else {
                v7_lvl
            });
            let y1 = carrier_y(if (hs + 1).rem_euclid(2) == 0 {
                v0_lvl
            } else {
                v7_lvl
            });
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
                    let cy = carrier_y(timing.compare_level(ccr_for_cycle(cyc)[ph]));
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
                    let cy0 = carrier_y(timing.compare_level(ccr_for_cycle(cyc)[ph]));
                    let cy1 = carrier_y(timing.compare_level(ccr_for_cycle(cyc + 1)[ph]));
                    let bx = u_to_x(boundary_u);
                    p = p.begin_path().move_to(bx, cy0).line_to(bx, cy1).stroke();
                }
            }
            p = p.line_dash(&[]);
        }
    }

    const FUND_SAMPLES: usize = 261;
    let fundamental: [(f32, [f32; 3]); FUND_SAMPLES] = std::array::from_fn(|i| {
        let frac = i as f32 / (FUND_SAMPLES - 1) as f32;
        let u = u_min + u_span * frac;
        (plot_x0 + plot_w * frac, svpwm_fund_at(f64::from(u)))
    });
    for (ph, rgb) in phase_colors.iter().enumerate() {
        p = p
            .stroke_style(rgba_c(
                rgb[0],
                rgb[1],
                rgb[2],
                if is_dark { 0.17 } else { 0.10 },
            ))
            .line_width(4.4)
            .line_join(LineJoin::Round)
            .line_cap(LineCap::Round)
            .begin_path();
        for (i, &(x, phases)) in fundamental.iter().enumerate() {
            let y = carrier_y(timing.compare_level(phases[ph]));
            if i == 0 {
                p = p.move_to(x, y);
            } else {
                p = p.line_to(x, y);
            }
        }
        p = p
            .stroke()
            .stroke_style(rgb_c(rgb[0], rgb[1], rgb[2]))
            .line_width(2.0)
            .line_join(LineJoin::Round)
            .line_cap(LineCap::Round)
            .begin_path();
        for (i, &(x, phases)) in fundamental.iter().enumerate() {
            let y = carrier_y(timing.compare_level(phases[ph]));
            if i == 0 {
                p = p.move_to(x, y);
            } else {
                p = p.line_to(x, y);
            }
        }
        p = p.stroke();
    }

    if u_span <= 6.4 {
        for &(ph, h_top, _, _, _, rgb) in &phase_pairs {
            for cyc in cyc_start..=cyc_end {
                let duty = ccr_for_cycle(cyc)[ph];
                let u_rise = cyc as f32 + 0.5 * (1.0 - duty);
                let u_fall = cyc as f32 + 0.5 * (1.0 + duty);
                let y_cross = carrier_y(timing.compare_level(duty));
                for u_edge in [u_rise, u_fall] {
                    let xe = u_to_x(u_edge);
                    if xe >= plot_x0 + 2.5 && xe <= plot_x1 - 2.5 {
                        p = p
                            .stroke_style(rgba_c(rgb[0], rgb[1], rgb[2], 0.22))
                            .line_width(0.85)
                            .line_dash(&[px(2.0), px(2.5)])
                            .begin_path()
                            .move_to(xe, y_cross + 3.0)
                            .line_to(xe, h_top + 2.0)
                            .stroke()
                            .line_dash(&[])
                            .fill_style(rgb_c(card_bg[0], card_bg[1], card_bg[2]))
                            .begin_path()
                            .round_rect(rect_bounds(xe - 3.0, y_cross - 3.0, 6.0, 6.0), px(3.0))
                            .fill()
                            .fill_style(rgb_c(rgb[0], rgb[1], rgb[2]))
                            .begin_path()
                            .round_rect(rect_bounds(xe - 2.1, y_cross - 2.1, 4.2, 4.2), px(2.1))
                            .fill();
                    }
                }
            }
        }
    }

    let dt_u = ((dt_ns / 1000.0) / t_pwm_us).clamp(0.0, 0.2) as f32;
    for &(ph, h_top, h_bot, l_top, l_bot, rgb) in &phase_pairs {
        let h_hi = h_top + 3.0;
        let h_lo = h_bot - 3.0;
        let l_hi = l_top + 3.0;
        let l_lo = l_bot - 3.0;

        let mut high_segs: Vec<((f32, f32), (f32, f32))> = Vec::new();
        let mut low_segs: Vec<((f32, f32), (f32, f32))> = Vec::new();
        let mut high_spans: Vec<(f32, f32, f32)> = Vec::new();
        let mut low_spans: Vec<(f32, f32)> = Vec::new();
        let mut deadtime_spans: Vec<(f32, f32)> = Vec::new();

        let mut prev_high_u = cyc_start as f32;
        let mut prev_low_u = cyc_start as f32;

        for cyc in cyc_start..=cyc_end {
            let duty = ccr_for_cycle(cyc)[ph];
            let edges = complementary_edges(cyc, duty, dt_u);

            let x_h_prev = u_to_x(prev_high_u);
            let x_h_on = u_to_x(edges.high_on);
            let x_h_off = u_to_x(edges.high_off);
            high_spans.push((x_h_on, x_h_off, duty));
            high_segs.push(((x_h_prev, h_lo), (x_h_on, h_lo)));
            high_segs.push(((x_h_on, h_lo), (x_h_on, h_hi)));
            high_segs.push(((x_h_on, h_hi), (x_h_off, h_hi)));
            high_segs.push(((x_h_off, h_hi), (x_h_off, h_lo)));
            prev_high_u = edges.high_off;

            let x_l_prev = u_to_x(prev_low_u);
            let x_l_off = u_to_x(edges.low_off);
            let x_l_on = u_to_x(edges.low_on);
            low_spans.push((x_l_prev, x_l_off));
            low_segs.push(((x_l_prev, l_hi), (x_l_off, l_hi)));
            low_segs.push(((x_l_off, l_hi), (x_l_off, l_lo)));
            low_segs.push(((x_l_off, l_lo), (x_l_on, l_lo)));
            low_segs.push(((x_l_on, l_lo), (x_l_on, l_hi)));
            prev_low_u = edges.low_on;

            if edges.deadtime > 0.0 && u_span <= 10.5 {
                let x_rise = u_to_x(edges.rise);
                let x_fall = u_to_x(edges.fall);
                let dt_w = (x_h_on - x_rise).max(1.8);
                deadtime_spans.push((x_rise, dt_w));
                deadtime_spans.push((x_fall, dt_w));
            }
        }
        let x_end = u_to_x(cyc_end as f32 + 1.0);
        high_segs.push(((u_to_x(prev_high_u), h_lo), (x_end, h_lo)));
        low_spans.push((u_to_x(prev_low_u), x_end));
        low_segs.push(((u_to_x(prev_low_u), l_hi), (x_end, l_hi)));

        for &(x0, x1, duty) in &high_spans {
            let cx0 = x0.max(plot_x0);
            let cx1 = x1.min(plot_x1);
            if cx1 > cx0 + 0.5 {
                p = p
                    .fill_style(rgba_c(
                        rgb[0],
                        rgb[1],
                        rgb[2],
                        if is_dark { 0.20 } else { 0.14 },
                    ))
                    .fill_rect(cx0, h_hi, cx1 - cx0, h_lo - h_hi);
                if u_span <= 6.5 && cx1 - cx0 >= 36.0 {
                    p = p
                        .font(&pal::canvas_font_ui(600, 8.6))
                        .text_align(CanvasTextAlign::Center)
                        .text_baseline(CanvasTextBaseline::Middle)
                        .fill_style(rgba_c(rgb[0], rgb[1], rgb[2], 0.92))
                        .fill_text(
                            &format!("{:.0}%", duty * 100.0),
                            (cx0 + cx1) * 0.5,
                            (h_hi + h_lo) * 0.5,
                        );
                }
            }
        }

        for &(x0, x1) in &low_spans {
            let cx0 = x0.max(plot_x0);
            let cx1 = x1.min(plot_x1);
            if cx1 > cx0 + 0.5 {
                p = p
                    .fill_style(rgba_c(
                        rgb[0],
                        rgb[1],
                        rgb[2],
                        if is_dark { 0.12 } else { 0.08 },
                    ))
                    .fill_rect(cx0, l_hi, cx1 - cx0, l_lo - l_hi);
            }
        }

        for &(dx, dw) in &deadtime_spans {
            let cx0 = dx.max(plot_x0);
            let cx1 = (dx + dw).min(plot_x1);
            if cx1 > cx0 + 0.5 {
                let dt_h = l_lo - h_hi;
                p = p
                    .fill_style(rgba_c(coral[0], coral[1], coral[2], 0.32))
                    .fill_rect(cx0, h_hi, cx1 - cx0, dt_h)
                    .fill_style(rgba_c(coral[0], coral[1], coral[2], 0.78))
                    .fill_rect(cx0, h_hi, cx1 - cx0, 1.4)
                    .fill_rect(cx0, l_lo - 1.4, cx1 - cx0, 1.4);
                if ph == 0 && cx1 - cx0 >= 38.0 {
                    p = p
                        .font(&pal::canvas_font_ui(600, 8.4))
                        .text_align(CanvasTextAlign::Center)
                        .text_baseline(CanvasTextBaseline::Middle)
                        .fill_style(rgb_c(coral[0], coral[1], coral[2]))
                        .fill_text(
                            &format!("{:.0} ns", dt_ns),
                            (cx0 + cx1) * 0.5,
                            (h_lo + l_hi) * 0.5,
                        );
                }
            }
        }

        p = p
            .stroke_style(rgb_c(rgb[0], rgb[1], rgb[2]))
            .line_width(if u_span > 14.0 { 1.2 } else { 1.55 });
        for (a, b) in high_segs {
            if let Some(((x0, y0), (x1, y1))) = clip_seg(a, b, plot_x0, h_top, plot_x1, h_bot) {
                p = p.begin_path().move_to(x0, y0).line_to(x1, y1).stroke();
            }
        }

        p = p
            .stroke_style(rgba_c(
                rgb[0],
                rgb[1],
                rgb[2],
                if is_dark { 0.78 } else { 0.72 },
            ))
            .line_width(if u_span > 14.0 { 1.1 } else { 1.35 });
        for (a, b) in low_segs {
            if let Some(((x0, y0), (x1, y1))) = clip_seg(a, b, plot_x0, l_top, plot_x1, l_bot) {
                p = p.begin_path().move_to(x0, y0).line_to(x1, y1).stroke();
            }
        }
    }

    let foc_span_u = div as f32;
    let ep_start = cyc_start.div_euclid(div as i32);
    let ep_end = cyc_end.div_euclid(div as i32);
    for ep in ep_start..=ep_end {
        let trig_cyc = ep * (div as i32);
        let u_base = trig_cyc as f32;
        let u_trig = u_base + trig_offset_u;
        let x_trig = u_to_x(u_trig);
        let next_reload_x = u_to_x(u_base + foc_span_u);
        if next_reload_x <= plot_x0 || x_trig >= plot_x1 {
            continue;
        }

        if x_trig >= plot_x0 + 1.0 && x_trig <= plot_x1 - 1.0 {
            p = p
                .stroke_style(rgba_c(brand_rgb[0], brand_rgb[1], brand_rgb[2], 0.42))
                .line_width(1.1)
                .line_dash(&[px(3.0), px(2.5)])
                .begin_path()
                .move_to(x_trig, pad_t + 2.0)
                .line_to(x_trig, tr_adc_top + 2.0)
                .stroke()
                .line_dash(&[]);

            let vy = carrier_y(tri_val(u_trig));
            let dist_scan = (scan_u - u_trig).abs();
            if vp.playing && dist_scan < 0.16 * foc_span_u {
                let pulse = 1.0 - (dist_scan / (0.16 * foc_span_u)).clamp(0.0, 1.0);
                let r = 4.5 + pulse * 5.0;
                p = p
                    .stroke_style(rgba_c(
                        brand_rgb[0],
                        brand_rgb[1],
                        brand_rgb[2],
                        0.65 * pulse,
                    ))
                    .line_width(1.5)
                    .begin_path()
                    .round_rect(rect_bounds(x_trig - r, vy - r, r * 2.0, r * 2.0), px(r))
                    .stroke();
            }
            p = p
                .fill_style(rgb_c(brand_rgb[0], brand_rgb[1], brand_rgb[2]))
                .begin_path()
                .round_rect(rect_bounds(x_trig - 3.2, vy - 3.2, 6.4, 6.4), px(3.2))
                .fill();
        }

        let adc_u1 = u_trig + adc_dur_u;
        let adc_raw_x0 = x_trig;
        let adc_raw_x1 = u_to_x(adc_u1).max(adc_raw_x0 + 3.5);
        let adc_cx0 = adc_raw_x0.max(plot_x0 + 1.0);
        let adc_cx1 = adc_raw_x1.min(plot_x1 - 1.0);
        let adc_active = vp.playing && scan_u >= u_trig && scan_u < adc_u1;
        if adc_cx1 > adc_cx0 + 0.5 {
            p = p
                .fill_style(rgba_c(
                    brand_rgb[0],
                    brand_rgb[1],
                    brand_rgb[2],
                    if adc_active {
                        0.52
                    } else if is_dark {
                        0.32
                    } else {
                        0.26
                    },
                ))
                .begin_path()
                .round_rect(
                    rect_bounds(adc_cx0, tr_adc_top + 2.0, adc_cx1 - adc_cx0, tr_adc_h - 4.0),
                    px(3.0),
                )
                .fill()
                .stroke_style(rgb_c(brand_rgb[0], brand_rgb[1], brand_rgb[2]))
                .line_width(if adc_active { 1.7 } else { 1.1 })
                .begin_path()
                .round_rect(
                    rect_bounds(adc_cx0, tr_adc_top + 2.0, adc_cx1 - adc_cx0, tr_adc_h - 4.0),
                    px(3.0),
                )
                .stroke();
            let adc_w = adc_cx1 - adc_cx0;
            if adc_w >= 26.0 {
                let adc_lbl = if adc_w >= 54.0 { "ADC 采样" } else { "ADC" };
                p = p
                    .font(&pal::canvas_font_ui(600, 9.0))
                    .text_align(CanvasTextAlign::Center)
                    .text_baseline(CanvasTextBaseline::Middle)
                    .fill_style(rgb_c(brand_rgb[0], brand_rgb[1], brand_rgb[2]))
                    .fill_text(
                        adc_lbl,
                        (adc_cx0 + adc_cx1) * 0.5,
                        (tr_adc_top + tr_adc_bot) * 0.5,
                    );
            } else if u_span <= 10.5 && adc_cx1 + 30.0 < next_reload_x.min(plot_x1) {
                let adc_lbl = if next_reload_x - adc_cx1 >= 84.0 {
                    format!("ADC ({:.1} μs)", adc_conversion_us)
                } else {
                    "ADC".into()
                };
                p = p
                    .font(&pal::canvas_font_ui(600, 8.8))
                    .text_align(CanvasTextAlign::Left)
                    .text_baseline(CanvasTextBaseline::Middle)
                    .fill_style(rgb_c(brand_rgb[0], brand_rgb[1], brand_rgb[2]))
                    .fill_text(&adc_lbl, adc_cx1 + 4.0, (tr_adc_top + tr_adc_bot) * 0.5);
            }
        }

        let isr_start_x = adc_raw_x1 + 2.5;
        let avail_isr_w = (next_reload_x - isr_start_x - 3.5).max(4.0);
        if avail_isr_w < 10.0 {
            continue;
        }
        let active_isr_w = avail_isr_w * 0.84;
        let stages = [
            (0.23, u_rgb),
            (0.30, violet_rgb),
            (0.26, w_rgb),
            (0.21, v_rgb),
        ];
        let scan_x = u_to_x(scan_u);
        let mut cur_x = isr_start_x;
        let mut last_stage_end_x = cur_x;
        for ((full_lbl, short_lbl), (ratio, rgb)) in labels.stages.iter().zip(stages) {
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
                        rect_bounds(cx0, tr_isr_top + 2.0, cx1 - cx0, tr_isr_h - 4.0),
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
                                rect_bounds(cx0, tr_isr_top + 2.0, prog_x1 - cx0, tr_isr_h - 4.0),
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
                        rect_bounds(cx0, tr_isr_top + 2.0, cx1 - cx0, tr_isr_h - 4.0),
                        px(4.0),
                    )
                    .stroke();
                let vis_w = cx1 - cx0;
                if vis_w >= 26.0 {
                    let chosen = if vis_w >= 58.0 { full_lbl } else { short_lbl };
                    p = p
                        .font(&pal::canvas_font_ui(600, 9.1))
                        .text_align(CanvasTextAlign::Center)
                        .text_baseline(CanvasTextBaseline::Middle)
                        .fill_style(rgb_c(rgb[0], rgb[1], rgb[2]))
                        .fill_text(chosen, (cx0 + cx1) * 0.5, (tr_isr_top + tr_isr_bot) * 0.5);
                }
            }
            last_stage_end_x = sx1;
            cur_x += sw + 2.0;
        }

        let idle_x0 = cur_x.max(plot_x0 + 1.0);
        let idle_x1 = (next_reload_x - 2.5).min(plot_x1 - 1.0);
        if idle_x1 - idle_x0 >= 12.0 {
            p = p
                .fill_style(rgba_c(grid_c[0], grid_c[1], grid_c[2], 0.45))
                .begin_path()
                .round_rect(
                    rect_bounds(idle_x0, tr_isr_top + 3.0, idle_x1 - idle_x0, tr_isr_h - 6.0),
                    px(3.5),
                )
                .fill();
            if idle_x1 - idle_x0 >= 32.0 {
                p = p
                    .font(&pal::canvas_font_ui(500, 9.0))
                    .text_align(CanvasTextAlign::Center)
                    .text_baseline(CanvasTextBaseline::Middle)
                    .fill_style(rgb_c(text_mut[0], text_mut[1], text_mut[2]))
                    .fill_text(
                        "余量",
                        (idle_x0 + idle_x1) * 0.5,
                        (tr_isr_top + tr_isr_bot) * 0.5,
                    );
            }
        }

        if u_span <= 6.5 {
            let target_y = carrier_y(timing.compare_level(ccr_for_cycle(trig_cyc + div as i32)[0]));
            if let Some(((ax0, ay0), (ax1, ay1))) = clip_seg(
                (last_stage_end_x - 2.0, tr_isr_top + 2.0),
                (next_reload_x, target_y),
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

    let sx = u_to_x(scan_u);
    if sx >= plot_x0 + 1.0 && sx <= plot_x1 - 1.0 {
        p = p
            .stroke_style(rgba_c(brand_rgb[0], brand_rgb[1], brand_rgb[2], 0.14))
            .line_width(6.0)
            .begin_path()
            .move_to(sx, pad_t + 1.0)
            .line_to(sx, pad_t + plot_h - 1.0)
            .stroke()
            .stroke_style(rgba_c(brand_rgb[0], brand_rgb[1], brand_rgb[2], 0.52))
            .line_width(1.25)
            .begin_path()
            .move_to(sx, pad_t + 1.0)
            .line_to(sx, pad_t + plot_h - 1.0)
            .stroke();
        let sy_cnt = carrier_y(tri_val(scan_u));
        p = p
            .fill_style(rgba_c(brand_rgb[0], brand_rgb[1], brand_rgb[2], 0.16))
            .begin_path()
            .round_rect(rect_bounds(sx - 8.5, sy_cnt - 8.5, 17.0, 17.0), px(8.5))
            .fill()
            .fill_style(rgba_c(brand_rgb[0], brand_rgb[1], brand_rgb[2], 0.32))
            .begin_path()
            .round_rect(rect_bounds(sx - 5.5, sy_cnt - 5.5, 11.0, 11.0), px(5.5))
            .fill()
            .fill_style(rgb_c(brand_rgb[0], brand_rgb[1], brand_rgb[2]))
            .begin_path()
            .round_rect(rect_bounds(sx - 3.0, sy_cnt - 3.0, 6.0, 6.0), px(3.0))
            .fill();
    }

    if let Some(hx) = vp
        .hover_x
        .filter(|x| *x >= plot_x0 + 1.0 && *x <= plot_x1 - 1.0)
    {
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
            let fy = carrier_y(timing.compare_level(funds[ph]));
            p = p
                .fill_style(rgb_c(rgb[0], rgb[1], rgb[2]))
                .begin_path()
                .round_rect(rect_bounds(hx - 3.0, fy - 3.0, 6.0, 6.0), px(3.0))
                .fill();
        }
    }

    p = p
        .stroke_style(rgb_c(border[0], border[1], border[2]))
        .line_width(1.0)
        .begin_path()
        .round_rect(rect_bounds(plot_x0, pad_t, plot_w, plot_h), px(5.0))
        .stroke();

    for (cy, title, accent_opt, lower) in [
        ((tr1_top + tr1_bot) * 0.5, "载波与三相 CCR", None, false),
        ((uh_top + uh_bot) * 0.5, "PWM_UH", Some(u_rgb), false),
        ((ul_top + ul_bot) * 0.5, "PWM_UL", Some(u_rgb), true),
        ((vh_top + vh_bot) * 0.5, "PWM_VH", Some(v_rgb), false),
        ((vl_top + vl_bot) * 0.5, "PWM_VL", Some(v_rgb), true),
        ((wh_top + wh_bot) * 0.5, "PWM_WH", Some(w_rgb), false),
        ((wl_top + wl_bot) * 0.5, "PWM_WL", Some(w_rgb), true),
        ((tr_adc_top + tr_adc_bot) * 0.5, "ADC 采样", None, false),
        (
            (tr_isr_top + tr_isr_bot) * 0.5,
            labels.isr_track_title.as_str(),
            None,
            false,
        ),
    ] {
        let title_c = accent_opt.unwrap_or(text_pri);
        let fill = if lower {
            rgba_c(
                title_c[0],
                title_c[1],
                title_c[2],
                if is_dark { 0.78 } else { 0.72 },
            )
        } else {
            rgb_c(title_c[0], title_c[1], title_c[2])
        };
        p = p
            .font(&if lower {
                pal::canvas_font_ui(500, 9.6)
            } else {
                pal::canvas_font_ui(600, 10.2)
            })
            .text_align(CanvasTextAlign::Right)
            .text_baseline(CanvasTextBaseline::Middle)
            .fill_style(fill)
            .fill_text(title, plot_x0 - 9.0, cy);
    }

    for (y_tick, lbl) in [(carrier_y(1.0), "ARR · V₇"), (carrier_y(0.0), "0 · V₀")] {
        p = p
            .font(&pal::canvas_font_ui(500, 8.6))
            .text_align(CanvasTextAlign::Right)
            .text_baseline(CanvasTextBaseline::Middle)
            .fill_style(rgb_c(text_mut[0], text_mut[1], text_mut[2]))
            .fill_text(lbl, plot_x0 - 9.0, y_tick);
    }

    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complementary_deadtime_never_overlaps_high_and_low_gates() {
        let edges = complementary_edges(0, 0.90, 0.01);
        assert!((edges.rise - 0.05).abs() < 1e-6);
        assert!((edges.fall - 0.95).abs() < 1e-6);
        assert!((edges.high_on - 0.06).abs() < 1e-6);
        assert!((edges.high_off - 0.95).abs() < 1e-6);
        assert!((edges.low_off - 0.05).abs() < 1e-6);
        assert!((edges.low_on - 0.96).abs() < 1e-6);
        assert!(edges.low_off < edges.high_on);
        assert!(edges.high_off < edges.low_on);

        let neo_trig_u = 0.7 / 50.0;
        let neo_adc_end_u = (0.7 + 0.72) / 50.0;
        assert!(neo_trig_u > 0.0 && neo_adc_end_u < edges.low_off);
    }

    #[test]
    fn canvas_header_uses_single_row_when_wide_and_wraps_cleanly_when_narrow() {
        let labels = PwmTimingLabels {
            u_fund_label: "U 相 CCR (1−D)".into(),
            ..PwmTimingLabels::default()
        };
        let (pad_l_wide, plot_w_wide) = pwm_timing_plot_x_bounds(1056.0);
        let wide = compute_header_layout(pad_l_wide + plot_w_wide, &labels);
        assert!(wide.single_row);
        assert_eq!(wide.pad_t, 30.0);
        assert_eq!(wide.legend_y, wide.readout_y);

        let (pad_l_narrow, plot_w_narrow) = pwm_timing_plot_x_bounds(760.0);
        let narrow = compute_header_layout(pad_l_narrow + plot_w_narrow, &labels);
        assert!(!narrow.single_row);
        assert_eq!(narrow.pad_t, 46.0);
        assert!(narrow.legend_y < narrow.readout_y);
    }
}
