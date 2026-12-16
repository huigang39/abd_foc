use super::*;

pub(super) fn render(
    c: &StudioCtx,
    meta: &MotionMeta,
    wave_ch: Signal<String>,
    preview_w: Signal<f32>,
) -> AnyElement {
    let is_conn = meta.is_conn;
    let has_vel_ff = meta.has_vel_ff;
    let has_trq_ff = meta.has_trq_ff;
    let waveforms = &meta.waveforms;
    let target_name = &meta.target_name;
    let effort_ff_lbl = &meta.effort_ff_lbl;
    let wave_running = waveforms["running"] == true;
    let mut sel_ch = wave_ch.get();
    if (sel_ch == "velocityFf" && !has_vel_ff) || (sel_ch == "torqueFf" && !has_trq_ff) {
        sel_ch = "target".to_owned();
    }

    let mk_curve = |key: &str, lbl: &str, idx: usize| -> WavePreviewCurve {
        let wj = &waveforms[key];
        WavePreviewCurve {
            label: lbl.to_owned(),
            shape: wj["shape"].as_str().unwrap_or("none").to_owned(),
            amplitude: wj["amplitude"].as_f64().unwrap_or(1.0),
            offset: wj["offset"].as_f64().unwrap_or(0.0),
            freq_hz: wj["frequencyHz"].as_f64().unwrap_or(1.0),
            end_freq_hz: wj["endFrequencyHz"].as_f64().unwrap_or(5.0),
            sweep_s: wj["sweepSeconds"].as_f64().unwrap_or(0.0),
            duty_pct: wj["dutyPct"].as_f64().unwrap_or(50.0),
            phase_deg: wj["phaseDeg"].as_f64().unwrap_or(0.0),
            rgb: pal::scope_rgb(dark(), idx),
        }
    };
    let mut curves = vec![mk_curve("target", target_name, 0)];
    if has_vel_ff {
        curves.push(mk_curve("velocityFf", "前馈速度", 1));
    }
    if has_trq_ff {
        curves.push(mk_curve("torqueFf", effort_ff_lbl, 3));
    }
    let any_wave_on = curves.iter().any(|cv| cv.shape != "none");

    let preview_el = view()
        .w_full()
        .h(px(110.0))
        .rounded(px(7.0))
        .border_1()
        .border_color(pal::BORDER)
        .overflow_hidden()
        .on_layout(
            move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                let w = b.size.width.0.max(160.0);
                if (w - preview_w.get_untracked()).abs() >= 2.0 {
                    preview_w.set(w);
                }
            },
        )
        .child(
            canvas(move || {
                paint_multi_waveform_preview_canvas(preview_w.get(), 110.0, &curves, dark())
            })
            .size_full(),
        );

    let mut wave_col = view()
        .flex()
        .flex_col()
        .w_full()
        .gap_2p5()
        .child(preview_el);

    if has_vel_ff || has_trq_ff {
        let channel_title = |key: &str, title: &str| {
            if waveforms[key]["shape"].as_str().unwrap_or("none") != "none" {
                format!("{title} ●")
            } else {
                title.to_owned()
            }
        };
        let t_lbl = channel_title("target", target_name);
        let v_lbl = channel_title("velocityFf", "前馈速度");
        let q_lbl = channel_title("torqueFf", effort_ff_lbl);
        let mut ch_opts: Vec<(&str, &str)> = vec![("target", &t_lbl)];
        if has_vel_ff {
            ch_opts.push(("velocityFf", &v_lbl));
        }
        if has_trq_ff {
            ch_opts.push(("torqueFf", &q_lbl));
        }
        wave_col = wave_col.child(tabs_bar_reactive(
            move || {
                let cur = wave_ch.get();
                if (cur == "velocityFf" && !has_vel_ff) || (cur == "torqueFf" && !has_trq_ff) {
                    "target".into()
                } else {
                    cur
                }
            },
            &ch_opts,
            true,
            true,
            move |next| {
                wave_ch.set(next);
            },
        ));
    }

    let w_cfg = &waveforms[&sel_ch];
    let cur_shape = w_cfg["shape"].as_str().unwrap_or("none").to_owned();
    let ch_unit = match sel_ch.as_str() {
        "velocityFf" => "rad/s".to_owned(),
        "torqueFf" => meta.effort_unit.clone(),
        _ => meta.target_unit.clone(),
    };
    let shape_opts = vec![
        json!({"value": "none", "label": "关闭"}),
        json!({"value": "sine", "label": "正弦波", "note": "定频 / 动态扫频"}),
        json!({"value": "square", "label": "方波", "note": "可调占空比"}),
        json!({"value": "triangle", "label": "三角波", "note": "对称 / 锯齿波"}),
    ];
    let c_sh = c.clone();
    let ch_sh = sel_ch.clone();
    let shape_dd = dropdown_select(
        &json!(cur_shape),
        &shape_opts,
        "选择波形",
        0.0,
        move |v| {
            c_sh.call_rtlink(
                "waveform.set",
                json!({"channel": ch_sh, "patch": {"shape": v}}),
                None,
            );
        },
    );
    wave_col = wave_col.child(
        view()
            .flex()
            .flex_col()
            .w_full()
            .gap_1()
            .child(
                text("波形类型")
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(pal::TEXT_SECONDARY),
            )
            .child(shape_dd),
    );

    if cur_shape != "none" {
        let mk_wave_num = |lbl: &str,
                           field_key: &'static str,
                           val: f64,
                           u: &str,
                           lo: Option<f64>,
                           hi: Option<f64>|
         -> AnyElement {
            let c_w = c.clone();
            let ch_w = sel_ch.clone();
            view()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(104.0))
                .gap_1()
                .child(
                    text(lbl.to_owned())
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(num_input_box(
                    Some(val),
                    u,
                    lo,
                    false,
                    hi,
                    false,
                    move |n| {
                        let mut patch = serde_json::Map::new();
                        patch.insert(field_key.into(), json!(n));
                        c_w.call_rtlink(
                            "waveform.set",
                            json!({"channel": ch_w, "patch": patch}),
                            None,
                        );
                    },
                ))
                .into_element()
        };

        let amp_v = w_cfg["amplitude"].as_f64().unwrap_or(1.0);
        let off_v = w_cfg["offset"].as_f64().unwrap_or(0.0);
        let freq_v = w_cfg["frequencyHz"].as_f64().unwrap_or(1.0);
        let end_f_v = w_cfg["endFrequencyHz"].as_f64().unwrap_or(5.0);
        let sweep_v = w_cfg["sweepSeconds"].as_f64().unwrap_or(0.0);
        let duty_v = w_cfg["dutyPct"].as_f64().unwrap_or(50.0);
        let phase_v = w_cfg["phaseDeg"].as_f64().unwrap_or(0.0);

        wave_col = wave_col.child(
            view()
                .flex()
                .flex_row()
                .w_full()
                .gap_2()
                .child(mk_wave_num(
                    "幅值",
                    "amplitude",
                    amp_v,
                    &ch_unit,
                    Some(0.0),
                    None,
                ))
                .child(mk_wave_num("偏置", "offset", off_v, &ch_unit, None, None)),
        );

        match cur_shape.as_str() {
            "sine" => {
                let f_lbl = if sweep_v > 0.05 {
                    "起始频率"
                } else {
                    "频率"
                };
                wave_col = wave_col
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .w_full()
                            .gap_2()
                            .child(mk_wave_num(
                                f_lbl,
                                "frequencyHz",
                                freq_v,
                                "Hz",
                                Some(0.01),
                                Some(500.0),
                            ))
                            .child(mk_wave_num(
                                "初相",
                                "phaseDeg",
                                phase_v,
                                "deg",
                                Some(-360.0),
                                Some(360.0),
                            )),
                    )
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .w_full()
                            .gap_2()
                            .child(mk_wave_num(
                                "终止频率",
                                "endFrequencyHz",
                                end_f_v,
                                "Hz",
                                Some(0.01),
                                Some(500.0),
                            ))
                            .child(mk_wave_num(
                                "扫频周期 (0=定频)",
                                "sweepSeconds",
                                sweep_v,
                                "s",
                                Some(0.0),
                                Some(600.0),
                            )),
                    );
            }
            "square" | "triangle" => {
                let (label, min, max) = if cur_shape == "square" {
                    ("占空比", 1., 99.)
                } else {
                    ("上升占比 (100%=锯齿)", 0., 100.)
                };
                wave_col = wave_col
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .w_full()
                            .gap_2()
                            .child(mk_wave_num(
                                "频率",
                                "frequencyHz",
                                freq_v,
                                "Hz",
                                Some(0.01),
                                Some(500.),
                            ))
                            .child(mk_wave_num(
                                label,
                                "dutyPct",
                                duty_v,
                                "%",
                                Some(min),
                                Some(max),
                            )),
                    )
                    .child(mk_wave_num(
                        "初相",
                        "phaseDeg",
                        phase_v,
                        "deg",
                        Some(-360.),
                        Some(360.),
                    ));
            }
            _ => {}
        }
    }

    let c_run = c.clone();
    let run_disabled = !is_conn || (!wave_running && !any_wave_on);
    wave_col = wave_col.child(action_btn_flex(
        if wave_running {
            "停止波形"
        } else {
            "启动波形"
        },
        Some(if wave_running { "stop" } else { "play" }),
        if wave_running {
            BtnTone::Danger
        } else {
            BtnTone::Primary
        },
        run_disabled,
        true,
        false,
        move || {
            c_run.call_rtlink("waveform.toggle", json!({"running": !wave_running}), None);
        },
    ));
    wave_col.into_element()
}
