use super::*;

fn target_label(mode: &Value, unit: &str) -> &'static str {
    match unit {
        "rad" | "deg" => "目标位置",
        "rad/s" | "rpm" | "deg/s" => "目标速度",
        "N·m" | "Nm" | "N.m" => "目标力矩",
        "A" | "mA" => "目标电流",
        _ => match mode.as_f64().map(|v| v as i64) {
            Some(1 | 8 | -128) => "目标位置",
            Some(3 | 9 | -126 | -125) => "目标速度",
            Some(4 | 10) => "目标力矩",
            Some(6) => "回零",
            Some(-124) => "主动短路制动",
            _ => "目标值",
        },
    }
}

pub(super) fn render_motion_command_panel_block(ctx: &StudioCtx) -> AnyElement {
    let input_mode = signal("manual".to_owned());
    let wave_ch = signal("target".to_owned());
    let target_draft = signal(0.0_f64);
    let target_inter = signal(false);
    let vel_ff_draft = signal(0.0_f64);
    let vel_ff_inter = signal(false);
    let trq_ff_draft = signal(0.0_f64);
    let trq_ff_inter = signal(false);
    let preview_w = signal(240.0_f32);

    let c_conn = ctx.clone();
    let conn_memo = computed(move || c_conn.link_fast.get()["connected"].as_bool() == Some(true));

    let c_meta = ctx.clone();
    let meta_memo = computed(move || {
        let lf = c_meta.link_full.get();
        let is_conn = conn_memo.get();
        let eff_mode = lf.get("effectiveMode").cloned().unwrap_or_else(|| json!(9));
        let mode_opts = lf["modeOptions"].as_array().cloned().unwrap_or_default();
        let target_unit = lf["targetUnit"].as_str().unwrap_or("").to_owned();
        let target_max = lf["targetMax"].as_f64().unwrap_or(10.0).max(0.1);
        let has_vel_ff = lf["modeHasVelFf"].as_bool().unwrap_or(false);
        let has_trq_ff = lf["modeHasTrqFf"].as_bool().unwrap_or(false);
        let effort_unit = lf["effortUnit"].as_str().unwrap_or("A").to_owned();
        let effort_ff_lbl = if matches!(effort_unit.as_str(), "N·m" | "Nm" | "N.m") {
            "前馈力矩"
        } else {
            "前馈电流"
        }
        .to_owned();
        let vel_span = lf["velSpan"].as_f64().unwrap_or(10.0).max(0.1);
        let effort_span = lf["effortSpan"].as_f64().unwrap_or(10.0).max(0.1);
        let waveforms = lf
            .get("waveforms")
            .cloned()
            .unwrap_or_else(|| json!({"running": false}));
        (
            is_conn,
            eff_mode,
            mode_opts,
            target_unit,
            target_max,
            has_vel_ff,
            has_trq_ff,
            effort_unit,
            effort_ff_lbl,
            vel_span,
            effort_span,
            waveforms,
        )
    });

    let target_span_memo = computed(move || meta_memo.get().4);
    let target_unit_memo = computed(move || meta_memo.get().3);
    let vel_span_memo = computed(move || meta_memo.get().9);
    let vel_unit_memo = computed(|| "rad/s".to_owned());
    let trq_span_memo = computed(move || meta_memo.get().10);
    let trq_unit_memo = computed(move || meta_memo.get().7);

    let c = ctx.clone();
    dynamic(move || {
        let (
            is_conn,
            eff_mode,
            mode_opts,
            target_unit,
            _target_max,
            has_vel_ff,
            has_trq_ff,
            effort_unit,
            effort_ff_lbl,
            _vel_span,
            _effort_span,
            waveforms,
        ) = meta_memo.get();
        let target_name = target_label(&eff_mode, &target_unit);
        let wave_running = waveforms["running"].as_bool() == Some(true);

        let c_zero = c.clone();
        let hdr_right = Some(action_btn(
            "归零",
            None,
            BtnTone::Outline,
            !is_conn,
            move || {
                target_draft.set(0.0);
                vel_ff_draft.set(0.0);
                trq_ff_draft.set(0.0);
                if wave_running {
                    c_zero.call_rtlink("waveform.toggle", json!({"running": false}), None);
                }
                c_zero.call_rtlink(
                    "control.write",
                    json!({
                        "writes": {
                            "rxpdo.target": 0.0,
                            "rxpdo.velocity_ff": 0.0,
                            "rxpdo.torque_ff": 0.0
                        },
                        "log": "目标与前馈已归零"
                    }),
                    None,
                );
            },
        ));

        let mode_ctrl = if !is_conn {
            let cur_str = value_to_plain_str(&eff_mode);
            let disp = mode_opts
                .iter()
                .find(|o| value_to_plain_str(&o["value"]) == cur_str)
                .and_then(|o| o["label"].as_str())
                .unwrap_or("CSV")
                .to_owned();
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .h(px(30.0))
                .px_2p5()
                .rounded(px(7.5))
                .bg(pal::MUTED_BG)
                .border_1()
                .border_color(pal::BORDER)
                .child(text(disp).text_xs().text_color(pal::TEXT_FAINT))
                .child(icon_svg("chevron-down", 13.0).text_color(pal::TEXT_FAINT))
                .into_element()
        } else {
            let c_mode = c.clone();
            dropdown_select(&eff_mode, &mode_opts, "选择控制模式", 0.0, move |v| {
                target_draft.set(0.0);
                vel_ff_draft.set(0.0);
                trq_ff_draft.set(0.0);
                c_mode.call_rtlink(
                    "control.write",
                    json!({
                        "writes": {
                            "rxpdo.mode": v,
                            "rxpdo.target": 0.0,
                            "rxpdo.velocity_ff": 0.0,
                            "rxpdo.torque_ff": 0.0
                        }
                    }),
                    None,
                );
            })
        };

        let mode_field = view()
            .flex()
            .flex_col()
            .w_full()
            .gap_1()
            .child(
                text("控制模式")
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(pal::TEXT_SECONDARY),
            )
            .child(mode_ctrl);

        let mode_tabs = tabs_bar_reactive(
            move || input_mode.get(),
            &[("manual", "手动"), ("waveform", "波形")],
            false,
            true,
            move |m| input_mode.set(m),
        );

        let c = c.clone();
        let sub_body = dynamic(move || {
            if input_mode.get() != "waveform" {
                let t_slider = value_slider_box_opts(
                    target_draft,
                    target_inter,
                    target_span_memo,
                    None,
                    None,
                    None,
                    34.0,
                    !is_conn,
                    target_unit_memo,
                    move |v| target_draft.set(v),
                );
                let mut manual_col = view().flex().flex_col().w_full().gap_2p5().child(
                    view()
                        .flex()
                        .flex_col()
                        .w_full()
                        .gap_1()
                        .child(
                            text(target_name)
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_SECONDARY),
                        )
                        .child(t_slider),
                );

                if has_vel_ff {
                    let v_slider = value_slider_box_opts(
                        vel_ff_draft,
                        vel_ff_inter,
                        vel_span_memo,
                        None,
                        None,
                        None,
                        32.0,
                        !is_conn,
                        vel_unit_memo,
                        move |v| vel_ff_draft.set(v),
                    );
                    manual_col = manual_col.child(
                        view()
                            .flex()
                            .flex_col()
                            .w_full()
                            .gap_1()
                            .child(
                                text("前馈速度")
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(pal::TEXT_SECONDARY),
                            )
                            .child(v_slider),
                    );
                }

                if has_trq_ff {
                    let q_slider = value_slider_box_opts(
                        trq_ff_draft,
                        trq_ff_inter,
                        trq_span_memo,
                        None,
                        None,
                        None,
                        32.0,
                        !is_conn,
                        trq_unit_memo,
                        move |v| trq_ff_draft.set(v),
                    );
                    manual_col = manual_col.child(
                        view()
                            .flex()
                            .flex_col()
                            .w_full()
                            .gap_1()
                            .child(
                                text(effort_ff_lbl.clone())
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(pal::TEXT_SECONDARY),
                            )
                            .child(q_slider),
                    );
                }

                let c_send = c.clone();
                manual_col = manual_col.child(action_btn_flex(
                    "下发",
                    Some("check"),
                    BtnTone::Primary,
                    !is_conn,
                    true,
                    false,
                    move || {
                        let t = target_draft.get_untracked();
                        let vf = if has_vel_ff {
                            vel_ff_draft.get_untracked()
                        } else {
                            0.0
                        };
                        let qf = if has_trq_ff {
                            trq_ff_draft.get_untracked()
                        } else {
                            0.0
                        };
                        c_send.call_rtlink(
                            "control.write",
                            json!({
                                "writes": {
                                    "rxpdo.target": t,
                                    "rxpdo.velocity_ff": vf,
                                    "rxpdo.torque_ff": qf
                                },
                                "log": "下发目标与前馈"
                            }),
                            None,
                        );
                    },
                ));
                manual_col.into_element()
            } else {
                let mut sel_ch = wave_ch.get();
                if (sel_ch == "velocityFf" && !has_vel_ff) || (sel_ch == "torqueFf" && !has_trq_ff)
                {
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
                    curves.push(mk_curve("torqueFf", &effort_ff_lbl, 3));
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
                            paint_multi_waveform_preview_canvas(
                                preview_w.get(),
                                110.0,
                                &curves,
                                dark(),
                            )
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
                    let q_lbl = channel_title("torqueFf", &effort_ff_lbl);
                    let mut ch_opts: Vec<(&str, &str)> = vec![("target", &t_lbl)];
                    if has_vel_ff {
                        ch_opts.push(("velocityFf", &v_lbl));
                    }
                    if has_trq_ff {
                        ch_opts.push(("torqueFf", &q_lbl));
                    }
                    let sel_ch_cur = sel_ch.clone();
                    wave_col = wave_col.child(tabs_bar_reactive(
                        move || {
                            let cur = wave_ch.get();
                            if (cur == "velocityFf" && !has_vel_ff)
                                || (cur == "torqueFf" && !has_trq_ff)
                            {
                                "target".into()
                            } else {
                                cur
                            }
                        },
                        &ch_opts,
                        true,
                        true,
                        move |next| {
                            let _ = &sel_ch_cur;
                            wave_ch.set(next);
                        },
                    ));
                }

                let w_cfg = &waveforms[&sel_ch];
                let cur_shape = w_cfg["shape"].as_str().unwrap_or("none").to_owned();
                let ch_unit = match sel_ch.as_str() {
                    "velocityFf" => "rad/s".to_owned(),
                    "torqueFf" => effort_unit.clone(),
                    _ => target_unit.clone(),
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
                        "square" => {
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
                                            Some(500.0),
                                        ))
                                        .child(mk_wave_num(
                                            "占空比",
                                            "dutyPct",
                                            duty_v,
                                            "%",
                                            Some(1.0),
                                            Some(99.0),
                                        )),
                                )
                                .child(mk_wave_num(
                                    "初相",
                                    "phaseDeg",
                                    phase_v,
                                    "deg",
                                    Some(-360.0),
                                    Some(360.0),
                                ));
                        }
                        "triangle" => {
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
                                            Some(500.0),
                                        ))
                                        .child(mk_wave_num(
                                            "上升占比 (100%=锯齿)",
                                            "dutyPct",
                                            duty_v,
                                            "%",
                                            Some(0.0),
                                            Some(100.0),
                                        )),
                                )
                                .child(mk_wave_num(
                                    "初相",
                                    "phaseDeg",
                                    phase_v,
                                    "deg",
                                    Some(-360.0),
                                    Some(360.0),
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
                        c_run.call_rtlink(
                            "waveform.toggle",
                            json!({"running": !wave_running}),
                            None,
                        );
                    },
                ));
                wave_col.into_element()
            }
        });

        let body = view()
            .flex()
            .flex_col()
            .w_full()
            .gap_3()
            .child(mode_field)
            .child(mode_tabs)
            .child(sub_body)
            .into_element();

        section_card("指令", "", hdr_right, body)
    })
    .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_name_uses_the_active_motion_quantity() {
        for (mode, unit, label) in [
            (9, "rad/s", "目标速度"),
            (8, "rad", "目标位置"),
            (-128, "", "目标位置"),
            (4, "N·m", "目标力矩"),
            (10, "A", "目标电流"),
        ] {
            assert_eq!(target_label(&json!(mode), unit), label);
        }
    }
}
