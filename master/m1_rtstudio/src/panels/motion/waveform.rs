use super::*;

pub(super) fn render(
    c: &StudioCtx,
    meta_memo: Memo<Rc<MotionMeta>>,
    wave_ch: Signal<String>,
    preview_w: Signal<f32>,
) -> AnyElement {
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
                let meta = meta_memo.get();
                let waveforms = &meta.waveforms;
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
                let mut curves = vec![mk_curve("target", &meta.target_name, 0)];
                if meta.has_vel_ff {
                    curves.push(mk_curve("velocityFf", "前馈速度", 1));
                }
                if meta.has_trq_ff {
                    curves.push(mk_curve("torqueFf", &meta.effort_ff_lbl, 3));
                }
                paint_multi_waveform_preview_canvas(preview_w.get(), 110.0, &curves, dark())
            })
            .size_full(),
        );

    let channel_layout = computed(move || {
        let m = meta_memo.get();
        (
            m.has_vel_ff,
            m.has_trq_ff,
            m.target_name.clone(),
            m.effort_ff_lbl.clone(),
        )
    });

    let channel_bar = dynamic(move || {
        let (has_vel_ff, has_trq_ff, target_name, effort_ff_lbl) = channel_layout.get();
        if !has_vel_ff && !has_trq_ff {
            return view().into_element();
        }
        let mk_seg = |key: &'static str, title: &str| {
            Segment::new(key, title, crate::ui::theme::tab_icon(key), false).with_dot(move || {
                meta_memo.get().waveforms[key]["shape"]
                    .as_str()
                    .unwrap_or("none")
                    != "none"
            })
        };
        let mut items = vec![mk_seg("target", &target_name)];
        if has_vel_ff {
            items.push(mk_seg("velocityFf", "前馈速度"));
        }
        if has_trq_ff {
            items.push(mk_seg("torqueFf", &effort_ff_lbl));
        }
        segment_tabs(
            move || {
                let cur = wave_ch.get();
                if (cur == "velocityFf" && !has_vel_ff) || (cur == "torqueFf" && !has_trq_ff) {
                    "target".into()
                } else {
                    cur
                }
            },
            items,
            true,
            true,
            false,
            move |next| wave_ch.set(next),
        )
    });

    let c_form = c.clone();
    let form_body = dynamic(move || {
        let meta = meta_memo.get();
        let is_conn = meta.is_conn;
        let has_vel_ff = meta.has_vel_ff;
        let has_trq_ff = meta.has_trq_ff;
        let waveforms = &meta.waveforms;
        let wave_running = waveforms["running"] == true;
        let mut sel_ch = wave_ch.get();
        if (sel_ch == "velocityFf" && !has_vel_ff) || (sel_ch == "torqueFf" && !has_trq_ff) {
            sel_ch = "target".to_owned();
        }
        let any_wave_on = waveforms["target"]["shape"].as_str().unwrap_or("none") != "none"
            || (has_vel_ff
                && waveforms["velocityFf"]["shape"].as_str().unwrap_or("none") != "none")
            || (has_trq_ff && waveforms["torqueFf"]["shape"].as_str().unwrap_or("none") != "none");

        let w_cfg = &waveforms[&sel_ch];
        let cur_shape = w_cfg["shape"].as_str().unwrap_or("none").to_owned();
        let ch_unit = match sel_ch.as_str() {
            "velocityFf" => "rad/s".to_owned(),
            "torqueFf" => meta.effort_unit.clone(),
            _ => meta.target_unit.clone(),
        };
        let shape_opts = vec![
            json!({"value": "none", "label": "关闭"}),
            json!({"value": "sine", "label": "正弦波"}),
            json!({"value": "square", "label": "方波"}),
            json!({"value": "triangle", "label": "三角波"}),
        ];
        let c_sh = c_form.clone();
        let ch_sh = sel_ch.clone();
        let shape_dd = choice_or_dropdown_select(
            &json!(cur_shape),
            &shape_opts,
            "选择波形",
            0.0,
            false,
            move |v| {
                c_sh.call_rtlink(
                    "waveform.set",
                    json!({"channel": ch_sh, "patch": {"shape": v}}),
                    None,
                );
            },
        );
        let mut col = view().flex().flex_col().w_full().gap_2p5().child(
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
                let c_w = c_form.clone();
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

            col = col.child(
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
                    col = col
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
                                    "扫频周期",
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
                        ("上升占比", 0., 100.)
                    };
                    col = col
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

        let c_run = c_form.clone();
        let run_disabled = !is_conn || (!wave_running && !any_wave_on);
        col = col.child(action_btn_flex(
            if wave_running {
                "停止下发"
            } else {
                "下发指令"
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
        col.into_element()
    });

    view()
        .flex()
        .flex_col()
        .w_full()
        .gap_2p5()
        .child(preview_el)
        .child(channel_bar)
        .child(form_body)
        .into_element()
}
