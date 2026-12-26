use super::*;

pub(super) fn render(
    c: &StudioCtx,
    meta_memo: Memo<Rc<MotionMeta>>,
    wave_ch: Signal<String>,
    preview_w: Signal<f32>,
) -> AnyElement {
    let units_prev = c.display_units;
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
                let units = units_prev.get();
                let waveforms = &meta.waveforms;
                let mk_curve =
                    |key: &str, lbl: &str, native_u: &str, idx: usize| -> WavePreviewCurve {
                        let wj = &waveforms[key];
                        let scale = units.scale_for(native_u);
                        WavePreviewCurve {
                            label: lbl.to_owned(),
                            shape: wj["shape"].as_str().unwrap_or("none").to_owned(),
                            amplitude: wj["amplitude"].as_f64().unwrap_or(1.0) * scale,
                            offset: wj["offset"].as_f64().unwrap_or(0.0) * scale,
                            freq_hz: wj["frequencyHz"].as_f64().unwrap_or(1.0),
                            duty_pct: wj["dutyPct"].as_f64().unwrap_or(50.0),
                            phase_deg: wj["phaseDeg"].as_f64().unwrap_or(0.0),
                            rgb: pal::scope_rgb(dark(), idx),
                        }
                    };
                let mut curves = vec![mk_curve("target", &meta.target_name, &meta.target_unit, 0)];
                if meta.has_vel_ff {
                    curves.push(mk_curve("velocityFf", "速度前馈", "rad/s", 1));
                }
                if meta.has_trq_ff {
                    curves.push(mk_curve(
                        "torqueFf",
                        &meta.effort_ff_lbl,
                        &meta.effort_unit,
                        3,
                    ));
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
            items.push(mk_seg("velocityFf", "速度前馈"));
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
        let units = c_form.display_units.get();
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
        let ch_native_unit = match sel_ch.as_str() {
            "velocityFf" => "rad/s".to_owned(),
            "torqueFf" => meta.effort_unit.clone(),
            _ => meta.target_unit.clone(),
        };
        let ch_span = match sel_ch.as_str() {
            "velocityFf" => meta.vel_span,
            "torqueFf" => meta.effort_span,
            _ => meta.target_max,
        };
        let ch_bounds = match sel_ch.as_str() {
            "velocityFf" => meta.vel_bounds,
            "torqueFf" => meta.effort_bounds,
            _ => meta.target_bounds,
        };
        let (ch_unit, ch_scale) = units.convert_unit(&ch_native_unit);
        let ch_disp_span = (ch_span * ch_scale).max(1e-3);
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
            let mk_wave_slider_with_action = |lbl: &str,
                                              field_key: &'static str,
                                              val: f64,
                                              u: &str,
                                              scale: f64,
                                              span: f64,
                                              lo: Option<f64>,
                                              hi: Option<f64>,
                                              default_max: Option<f64>,
                                              header_action: Option<AnyElement>|
             -> AnyElement {
                let c_w = c_form.clone();
                let ch_w = sel_ch.clone();
                let val_sig = signal(val * scale);
                let inter_sig = signal(false);
                let disp_unit = u.to_owned();
                let disp_span = span.max(1e-3);
                let header = view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .h(px(20.0))
                    .gap_1()
                    .child(
                        text(lbl.to_owned())
                            .text_xs()
                            .whitespace_nowrap()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal::TEXT_SECONDARY),
                    )
                    .when_some(header_action, |row, act| row.child(act));
                view()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(104.0))
                    .gap_1()
                    .child(header)
                    .child(value_slider_box_with_commit_mode(
                        val_sig,
                        inter_sig,
                        computed(move || disp_span),
                        lo.map(|v| v * scale),
                        hi.map(|v| v * scale),
                        default_max.map(|v| v * scale),
                        30.0,
                        false,
                        computed(move || disp_unit.clone()),
                        true,
                        move |n| {
                            let mut native = if scale == 1.0 { n } else { n / scale };
                            if let Some(lo_v) = lo {
                                native = native.max(lo_v);
                            }
                            if let Some(hi_v) = hi {
                                native = native.min(hi_v);
                            }
                            let mut patch = serde_json::Map::new();
                            patch.insert(field_key.into(), json!(native));
                            c_w.call_rtlink(
                                "waveform.set",
                                json!({"channel": ch_w, "patch": patch}),
                                None,
                            );
                        },
                    ))
                    .into_element()
            };
            let mk_wave_slider = |lbl: &str,
                                  field_key: &'static str,
                                  val: f64,
                                  u: &str,
                                  scale: f64,
                                  span: f64,
                                  lo: Option<f64>,
                                  hi: Option<f64>,
                                  default_max: Option<f64>|
             -> AnyElement {
                mk_wave_slider_with_action(
                    lbl,
                    field_key,
                    val,
                    u,
                    scale,
                    span,
                    lo,
                    hi,
                    default_max,
                    None,
                )
            };

            let capture_hint = meta.capture_offset_hint(&sel_ch);
            let capture_disabled = !is_conn || capture_hint.is_none();
            let capture_tip = if !is_conn {
                "请先连接设备后再读取当前值".to_owned()
            } else if let Some(what) = capture_hint {
                format!("将{what}设为偏置")
            } else {
                "当前模式无对应实时反馈量".to_owned()
            };
            let c_cap = c_form.clone();
            let ch_cap = sel_ch.clone();
            let capture_offset_btn = button()
                .test_id("waveform-offset-capture")
                .accessibility_label(capture_tip.clone())
                .disabled(capture_disabled)
                .app_class("transition duration-150 ease-out active:scale-[0.96]")
                .flex()
                .flex_row()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .h(px(20.0))
                .px_1p5()
                .gap_1()
                .rounded(px(5.0))
                .bg(pal::RAISED_BG)
                .border_1()
                .border_color(pal::control_border())
                .when(!capture_disabled, |b| {
                    b.cursor(Cursor::Pointer)
                        .hover(|h| h.bg(pal::HOVER_SURFACE).border_color(pal::BORDER_STRONG))
                        .active(|a| a.opacity(0.92))
                })
                .when(capture_disabled, |b| b.opacity(0.45))
                .on_press(move || {
                    if capture_disabled {
                        return;
                    }
                    let fast = c_cap.link_fast.get_untracked();
                    c_cap.call_rtlink(
                        "waveform.capture_offset",
                        json!({
                            "channel": ch_cap,
                            "expectedMode": fast["effectiveMode"],
                            "deviceSessionId": fast["deviceSessionId"],
                        }),
                        Some("已将当前值设为偏置"),
                    );
                })
                .child(
                    icon_svg("target", 11.0)
                        .flex_shrink_0()
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(
                    text("当前值")
                        .text_size(px(11.0))
                        .whitespace_nowrap()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .tooltip(
                    view()
                        .px_2()
                        .py_1()
                        .rounded(px(5.5))
                        .bg(pal::POPOVER_BG)
                        .border_1()
                        .border_color(pal::control_border())
                        .app_class("shadow-md")
                        .child(text(capture_tip).text_xs().text_color(pal::TEXT_PRIMARY)),
                )
                .into_element();

            let amp_v = w_cfg["amplitude"].as_f64().unwrap_or(1.0);
            let off_v = w_cfg["offset"].as_f64().unwrap_or(0.0);
            let freq_v = w_cfg["frequencyHz"].as_f64().unwrap_or(1.0);
            let duty_v = w_cfg["dutyPct"].as_f64().unwrap_or(50.0);
            let phase_v = w_cfg["phaseDeg"].as_f64().unwrap_or(0.0);

            let amp_max = ch_bounds.map(|(lo, hi)| (hi - lo) * 0.5);
            let amp_def_max = amp_max.map(|m| ch_span.min(m));
            let off_lo = ch_bounds.map(|(lo, _)| lo);
            let off_hi = ch_bounds.map(|(_, hi)| hi);
            let off_def_max = ch_bounds
                .filter(|(lo, hi)| *lo < 0.0 && *hi > 0.0)
                .map(|(_, hi)| ch_span.min(hi));

            col = col.child(
                view()
                    .flex()
                    .flex_row()
                    .w_full()
                    .gap_2()
                    .child(mk_wave_slider(
                        "幅值",
                        "amplitude",
                        amp_v,
                        &ch_unit,
                        ch_scale,
                        ch_disp_span,
                        Some(0.0),
                        amp_max,
                        amp_def_max,
                    ))
                    .child(mk_wave_slider_with_action(
                        "偏置",
                        "offset",
                        off_v,
                        &ch_unit,
                        ch_scale,
                        ch_disp_span,
                        off_lo,
                        off_hi,
                        off_def_max,
                        Some(capture_offset_btn),
                    )),
            );

            match cur_shape.as_str() {
                "sine" => {
                    col = col.child(
                        view()
                            .flex()
                            .flex_row()
                            .w_full()
                            .gap_2()
                            .child(mk_wave_slider(
                                "频率",
                                "frequencyHz",
                                freq_v,
                                "Hz",
                                1.0,
                                10.0,
                                Some(0.01),
                                Some(500.0),
                                Some(10.0),
                            ))
                            .child(mk_wave_slider(
                                "相位",
                                "phaseDeg",
                                phase_v,
                                "deg",
                                1.0,
                                360.0,
                                Some(-360.0),
                                Some(360.0),
                                None,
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
                                .child(mk_wave_slider(
                                    "频率",
                                    "frequencyHz",
                                    freq_v,
                                    "Hz",
                                    1.0,
                                    10.0,
                                    Some(0.01),
                                    Some(500.),
                                    Some(10.0),
                                ))
                                .child(mk_wave_slider(
                                    label,
                                    "dutyPct",
                                    duty_v,
                                    "%",
                                    1.0,
                                    max - min,
                                    Some(min),
                                    Some(max),
                                    None,
                                )),
                        )
                        .child(mk_wave_slider(
                            "相位",
                            "phaseDeg",
                            phase_v,
                            "deg",
                            1.0,
                            360.0,
                            Some(-360.),
                            Some(360.),
                            None,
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
