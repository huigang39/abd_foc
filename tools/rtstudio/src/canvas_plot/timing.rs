use super::*;

#[derive(Clone, Copy, Debug)]
pub struct FocTimingViewport {
    pub u_start: f64,
    pub u_span: f64,
    pub anim_frac: f64,
    pub mod_phase: f64,
    pub playing: bool,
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
        [112, 166, 255]
    } else {
        [45, 98, 218]
    };
    let v_rgb = if is_dark {
        [94, 214, 142]
    } else {
        [30, 148, 82]
    };
    let w_rgb = if is_dark {
        [255, 180, 68]
    } else {
        [202, 108, 12]
    };
    let brand_rgb = if is_dark {
        [200, 242, 109]
    } else {
        [74, 132, 10]
    };
    let violet_rgb = if is_dark {
        [185, 162, 255]
    } else {
        [110, 86, 196]
    };
    let coral = if is_dark {
        [255, 97, 112]
    } else {
        [212, 58, 74]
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

    let ccr_for_cycle = |cyc: i32| -> [f32; 3] {
        let foc_cyc = cyc.div_euclid(div as i32) * (div as i32);
        svpwm_fund_at(f64::from(foc_cyc) + 0.5 * f64::from(div))
    };

    let tri_val = |u: f32| -> f32 { (1.0 - 2.0 * u.rem_euclid(1.0)).abs() };

    let scan_u = u_min + (vp.anim_frac.rem_euclid(1.0) as f32) * u_span;
    let probe_u = vp
        .hover_x
        .filter(|hx| *hx >= plot_x0 && *hx <= plot_x1)
        .map(x_to_u)
        .unwrap_or(scan_u);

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
        p = p
            .fill_style(rgba_c(coral[0], coral[1], coral[2], 0.36))
            .fill_rect(plot_x1 - 62.0, 28.5, 10.0, 9.0)
            .font("500 10.0px -apple-system, 'SF Pro Text', 'PingFang SC', sans-serif")
            .text_align(CanvasTextAlign::Left)
            .fill_style(rgb_c(text_mut[0], text_mut[1], text_mut[2]))
            .fill_text("死区 t_d", plot_x1 - 48.0, 33.0);
    }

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

    p = p
        .fill_style(rgb_c(card_bg[0], card_bg[1], card_bg[2]))
        .begin_path()
        .round_rect(rect_bounds(plot_x0, pad_t, plot_w, plot_h), px(5.0))
        .fill();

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
            let y1 = carrier_y(if (hs + 1).rem_euclid(2) == 0 {
                1.0
            } else {
                0.0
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

        p = p
            .stroke_style(rgb_c(rgb[0], rgb[1], rgb[2]))
            .line_width(if u_span > 14.0 { 1.25 } else { 1.6 });
        for (a, b) in gate_segs {
            if let Some(((x0, y0), (x1, y1))) = clip_seg(a, b, plot_x0, tr_top, plot_x1, tr_bot) {
                p = p.begin_path().move_to(x0, y0).line_to(x1, y1).stroke();
            }
        }
    }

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

        if u_span <= 10.5 && x_trig >= plot_x0 + 1.0 && x_trig <= plot_x1 - 1.0 {
            p = p
                .stroke_style(rgba_c(brand_rgb[0], brand_rgb[1], brand_rgb[2], 0.55))
                .line_width(1.15)
                .begin_path()
                .move_to(x_trig, tr4_bot + 1.0)
                .line_to(x_trig, tr5_top + 2.0)
                .stroke();
        }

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
                    .fill_text(
                        adc_lbl,
                        (adc_cx0 + adc_cx1) * 0.5,
                        (tr5_top + tr5_bot) * 0.5,
                    );
            }
        }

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
            let fy = carrier_y(funds[ph]);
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
