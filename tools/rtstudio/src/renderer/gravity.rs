use super::*;

#[derive(Clone, PartialEq)]
struct GravityViewMeta {
    is_conn: bool,
    phase: String,
    ref_txt: String,
    has_model: bool,
    sin_c: f64,
    cos_c: f64,
    damping_u: String,
    eff_u: String,
    summary_txt: String,
    eff_span: f64,
}

pub(super) fn render_gravity_panel_block(ctx: &StudioCtx) -> AnyElement {
    let fast_sig = ctx.link_fast;
    let c_meta = ctx.clone();
    let grav_memo = computed(move || {
        let lf = c_meta.link_full.get();
        let fast = c_meta.link_fast.get();
        let is_conn = fast["connected"].as_bool() == Some(true);
        let g = if fast.get("gravity").is_some_and(Value::is_object) {
            fast["gravity"].clone()
        } else {
            lf["gravity"].clone()
        };
        GravityViewMeta {
            is_conn,
            phase: g["phase"].as_str().unwrap_or("idle").to_owned(),
            ref_txt: g["referenceText"].as_str().unwrap_or("未采集").to_owned(),
            has_model: g["hasModel"].as_bool().unwrap_or(false),
            sin_c: g["sinCoeff"].as_f64().unwrap_or(0.0),
            cos_c: g["cosCoeff"].as_f64().unwrap_or(0.0),
            damping_u: g["dampingUnit"].as_str().unwrap_or("A·s/rad").to_owned(),
            eff_u: g["effortUnit"].as_str().unwrap_or("A").to_owned(),
            summary_txt: g["summaryText"].as_str().unwrap_or("").to_owned(),
            eff_span: lf["effortSpan"].as_f64().unwrap_or(10.0).max(0.5),
        }
    });

    let full = ctx.link_full;
    let params = computed(move || {
        let fast = fast_sig.get();
        if fast["gravity"].is_object() {
            fast["gravity"].clone()
        } else {
            full.get()["gravity"].clone()
        }
    });
    let swing_ext = computed(move || params.get()["swingDeg"].as_f64().unwrap_or(45.0));
    let swing_span = computed(|| 150.0_f64);
    let deg_unit = computed(|| "deg".to_owned());
    let damp_ext = computed(move || params.get()["damping"].as_f64().unwrap_or(0.15));
    let damp_span = computed(|| 2.0_f64);
    let damp_unit = computed(move || grav_memo.get().damping_u);
    let max_eff_ext = computed(move || params.get()["maxEffort"].as_f64().unwrap_or(10.0));
    let max_eff_span = computed(move || grav_memo.get().eff_span);
    let eff_unit_memo = computed(move || grav_memo.get().eff_u);

    let c = ctx.clone();
    dynamic(move || {
        let GravityViewMeta {
            is_conn,
            phase,
            ref_txt,
            has_model,
            sin_c,
            cos_c,
            damping_u: _,
            eff_u,
            summary_txt,
            eff_span,
        } = grav_memo.get();
        let is_idle = phase == "idle";
        let is_comp = phase == "compensating";

        let c_cap = c.clone();
        let fast_pos = fast_sig;
        let step1_hdr = Some(action_btn(
            "采集",
            Some("target"),
            BtnTone::Outline,
            !is_conn || !is_idle,
            move || {
                c_cap.call_rtlink("gravity.capture_ref", json!({}), Some("已采集基准位置"));
            },
        ));
        let step1_body = view()
            .flex()
            .flex_col()
            .w_full()
            .gap_1p5()
            .child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(text("当前出轴位置").text_xs().text_color(pal::TEXT_MUTED))
                    .child(dynamic(move || {
                        let st = fast_pos.get();
                        let pos_txt = if st["connected"].as_bool() == Some(true) {
                            st["txpdoValues"]["output_position_rad"]
                                .as_f64()
                                .or_else(|| st["txpdoValues"]["motor_position_rad"].as_f64())
                                .map(|r| format!("{:.1} deg ({r:.3} rad)", r.to_degrees()))
                                .unwrap_or_else(|| "-".into())
                        } else {
                            "-".into()
                        };
                        text(pos_txt)
                            .app_class("tabular-nums")
                            .text_xs()
                            .font_family(pal::FONT_MONO)
                            .text_color(pal::TEXT_PRIMARY)
                            .into_element()
                    })),
            )
            .child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(text("已存基准位置").text_xs().text_color(pal::TEXT_MUTED))
                    .child(
                        text(ref_txt)
                            .app_class("tabular-nums")
                            .text_xs()
                            .font_family(pal::FONT_MONO)
                            .text_color(pal::TEXT_PRIMARY),
                    ),
            )
            .into_element();

        let c_sw = c.clone();
        let (_, swing_slider) = make_synced_slider(
            swing_ext.get_untracked(),
            swing_ext,
            swing_span,
            Some(10.0),
            Some(150.0),
            None,
            30.0,
            !is_conn || !is_idle,
            deg_unit,
            live_parameter(c_sw, "gravity.set_params", "swingDeg"),
        );
        let c_id1 = c.clone();
        let c_id2 = c.clone();
        let fast_prog = fast_sig;
        let id_action_el = match phase.as_str() {
            "identifying" => view()
                .flex()
                .flex_col()
                .w_full()
                .gap_2()
                .child(dynamic(move || {
                    let g = &fast_prog.get()["gravity"];
                    let pct = g["progressPct"].as_u64().unwrap_or(0).min(100) as f32;
                    let wp = g["waypoint"].as_u64().unwrap_or(0);
                    let tot = g["totalWaypoints"].as_u64().unwrap_or(13);
                    view()
                        .flex()
                        .flex_col()
                        .w_full()
                        .gap_1()
                        .child(
                            view()
                                .w_full()
                                .h(px(5.5))
                                .rounded_full()
                                .bg(pal::MUTED_BG)
                                .overflow_hidden()
                                .child(
                                    view()
                                        .h_full()
                                        .w(relative(pct / 100.0))
                                        .bg(pal::ACCENT_BLUE),
                                ),
                        )
                        .child(
                            text(format!("{pct:.0}% · 驻留点 {wp}/{tot}"))
                                .text_xs()
                                .text_color(pal::TEXT_FAINT),
                        )
                        .into_element()
                }))
                .child(action_btn_flex(
                    "中止辨识",
                    None,
                    BtnTone::Danger,
                    !is_conn,
                    true,
                    false,
                    move || {
                        c_id1.call_rtlink("gravity.stop", json!({}), None);
                    },
                ))
                .into_element(),
            "pending_confirm" => view()
                .flex()
                .flex_row()
                .w_full()
                .gap_2()
                .child(action_btn_flex(
                    "写入",
                    Some("check"),
                    BtnTone::Primary,
                    !is_conn,
                    true,
                    false,
                    move || {
                        c_id1.call_rtlink("gravity.confirm", json!({}), Some("已应用重力辨识模型"));
                    },
                ))
                .child(action_btn_flex(
                    "放弃",
                    None,
                    BtnTone::Danger,
                    !is_conn,
                    true,
                    false,
                    move || {
                        c_id2.call_rtlink("gravity.discard", json!({}), None);
                    },
                ))
                .into_element(),
            _ => action_btn_flex(
                if has_model { "重新辨识" } else { "辨识" },
                None,
                BtnTone::Outline,
                !is_conn || is_comp,
                true,
                false,
                move || {
                    c_id1.call_rtlink("gravity.start_id", json!({}), None);
                },
            ),
        };

        let mut step2_col = view().flex().flex_col().w_full().gap_2p5().child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .gap_1()
                .child(
                    text("辨识摆角 (±)")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(swing_slider),
        );
        if !summary_txt.is_empty() {
            step2_col = step2_col.child(
                view()
                    .p_2()
                    .rounded(px(6.5))
                    .bg(pal::CARD_SUBTLE)
                    .border_1()
                    .border_color(pal::BORDER)
                    .child(text(summary_txt).text_xs().text_color(pal::TEXT_SECONDARY)),
            );
        }
        step2_col = step2_col.child(id_action_el);
        let step2_hdr = has_model.then(|| status_badge("已辨识", "success"));

        let c_dp = c.clone();
        let (_, damp_slider) = make_synced_slider(
            damp_ext.get_untracked(),
            damp_ext,
            damp_span,
            Some(0.0),
            Some(10.0),
            Some(1.0),
            30.0,
            !is_conn,
            damp_unit,
            live_parameter(c_dp, "gravity.set_params", "damping"),
        );
        let c_lim = c.clone();
        let (_, lim_slider) = make_synced_slider(
            max_eff_ext.get_untracked(),
            max_eff_ext,
            max_eff_span,
            Some(0.1),
            Some(300.0),
            Some(eff_span),
            30.0,
            !is_conn,
            eff_unit_memo,
            live_parameter(c_lim, "gravity.set_params", "maxEffort"),
        );
        let c_sin = c.clone();
        let c_cos = c.clone();
        let coeff_row = view()
            .flex()
            .flex_row()
            .w_full()
            .gap_2()
            .child(
                view()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(96.0))
                    .gap_1()
                    .child(
                        text("sin 系数")
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal::TEXT_SECONDARY),
                    )
                    .child(num_input_box(
                        Some(sin_c),
                        &eff_u,
                        None,
                        false,
                        None,
                        !is_conn,
                        move |v| {
                            c_sin.call_rtlink("gravity.set_params", json!({"sinCoeff": v}), None);
                        },
                    )),
            )
            .child(
                view()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(96.0))
                    .gap_1()
                    .child(
                        text("cos 系数")
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal::TEXT_SECONDARY),
                    )
                    .child(num_input_box(
                        Some(cos_c),
                        &eff_u,
                        None,
                        false,
                        None,
                        !is_conn,
                        move |v| {
                            c_cos.call_rtlink("gravity.set_params", json!({"cosCoeff": v}), None);
                        },
                    )),
            );

        let c_comp = c.clone();
        let fast_eff = fast_sig;
        let eff_u_live = eff_u.clone();
        let mut step3_col = view()
            .flex()
            .flex_col()
            .w_full()
            .gap_2p5()
            .child(coeff_row)
            .child(
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .gap_1()
                    .child(
                        text("速度阻尼")
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal::TEXT_SECONDARY),
                    )
                    .child(damp_slider),
            )
            .child(
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .gap_1()
                    .child(
                        text("输出限幅")
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal::TEXT_SECONDARY),
                    )
                    .child(lim_slider),
            );
        if is_comp {
            step3_col = step3_col.child(dynamic(move || {
                let cur_e = fast_eff.get()["gravity"]["currentEffort"]
                    .as_f64()
                    .unwrap_or(0.0);
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .px_2p5()
                    .py_1p5()
                    .rounded(px(6.5))
                    .bg(pal::SUCCESS_SOFT)
                    .border_1()
                    .border_color(pal::SUCCESS_BORDER)
                    .child(
                        text("实时补偿输出")
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal::SUCCESS),
                    )
                    .child(
                        text(format!("{cur_e:+.3} {eff_u_live}"))
                            .app_class("tabular-nums")
                            .text_xs()
                            .font_family(pal::FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::SUCCESS),
                    )
                    .into_element()
            }));
        }
        step3_col = step3_col.child(action_btn_flex(
            if is_comp { "关闭" } else { "开启" },
            Some(if is_comp { "stop" } else { "play" }),
            if is_comp {
                BtnTone::Danger
            } else {
                BtnTone::Primary
            },
            !is_conn || (!is_comp && (!has_model || phase == "identifying")),
            true,
            false,
            move || {
                c_comp.call_rtlink("gravity.toggle_comp", json!({}), None);
            },
        ));

        view()
            .flex()
            .flex_col()
            .w_full()
            .gap_2p5()
            .child(section_card("基准位置", "", step1_hdr, step1_body))
            .child(section_card(
                "重力辨识",
                "",
                step2_hdr,
                step2_col.into_element(),
            ))
            .child(section_card(
                "重力补偿",
                "",
                is_comp.then(|| status_badge("补偿中", "success")),
                step3_col.into_element(),
            ))
            .into_element()
    })
    .into_element()
}
