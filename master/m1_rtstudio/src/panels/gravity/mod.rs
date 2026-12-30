use super::*;
mod canvas;
mod view;
use crate::ui::{
    state::live_parameter,
    theme::{dark, pal},
    widgets::{
        BtnTone, action_btn, action_btn_flex, choice_bar_reactive, instrument_panel,
        make_synced_slider, num_input_box, section_card, status_badge,
    },
};
use canvas::paint_pendulum;
use nsh_core::element::canvas;
pub(super) use rt_shared::gravity::Pendulum;
use view::pendulum_view;

fn model_summary(data: &Value, unit: &str) -> String {
    let (Some(amplitude), Some(angle)) =
        (data["amplitude"].as_f64(), data["zeroAngleRad"].as_f64())
    else {
        return String::new();
    };
    let mut summary = format!(
        "重力幅值 {amplitude:.3} {unit} · 下垂零位 {:.1} deg",
        angle.to_degrees()
    );
    if let Some(rms) = data["fitRms"].as_f64() {
        summary.push_str(&format!(" · 拟合误差 {rms:.3} {unit}"));
    }
    summary
}

#[derive(Clone, PartialEq)]
struct GravityViewMeta {
    is_conn: bool,
    phase: String,
    id_mode: String,
    ref_txt: String,
    has_model: bool,
    sin_c: f64,
    cos_c: f64,
    damping_u: String,
    eff_u: String,
    summary_txt: String,
    eff_span: f64,
}

pub(super) fn render(ctx: &StudioCtx) -> AnyElement {
    let fast_sig = ctx.link_fast;
    let c_meta = ctx.clone();
    let grav_memo = computed(move || {
        let lf = c_meta.link_full.get();
        let fast = c_meta.link_fast.get();
        let is_conn = fast["connected"].as_bool() == Some(true);
        let g = if fast.get("gravity").is_some_and(Value::is_object) {
            &fast["gravity"]
        } else {
            &lf["gravity"]
        };
        let unit = g["effortUnit"].as_str().unwrap_or("A");
        GravityViewMeta {
            is_conn,
            phase: g["phase"].as_str().unwrap_or("idle").to_owned(),
            id_mode: g["idMode"].as_str().unwrap_or("full_turn").to_owned(),
            ref_txt: g["referenceRad"].as_f64().map_or_else(
                || "未采集".into(),
                |r| format!("{:.1}° ({r:.3} rad)", r.to_degrees()),
            ),
            has_model: g["hasModel"].as_bool().unwrap_or(false),
            sin_c: g["sinCoeff"].as_f64().unwrap_or(0.0),
            cos_c: g["cosCoeff"].as_f64().unwrap_or(0.0),
            damping_u: format!("{unit}·s/rad"),
            eff_u: unit.to_owned(),
            summary_txt: model_summary(g, unit),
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
    let velocity_ext = computed(move || params.get()["rampVelocityRadS"].as_f64().unwrap_or(0.25));
    let velocity_span = computed(|| 1.0_f64);
    let rad_s_unit = computed(|| "rad/s".to_owned());
    let damp_ext = computed(move || params.get()["damping"].as_f64().unwrap_or(0.15));
    let damp_span = computed(|| 2.0_f64);
    let damp_unit = computed(move || grav_memo.get().damping_u);
    let max_eff_ext = computed(move || params.get()["maxEffort"].as_f64().unwrap_or(10.0));
    let max_eff_span = computed(move || grav_memo.get().eff_span);
    let eff_unit_memo = computed(move || grav_memo.get().eff_u);

    let c = ctx.clone();
    let frame = computed(move || Pendulum::from_link(&fast_sig.get()));
    let id_mode_memo = computed(move || grav_memo.get().id_mode);
    let mode_locked_memo = computed(move || {
        let m = grav_memo.get();
        !m.is_conn || m.phase != "idle"
    });
    instrument_panel(move || {
        let c_cap = c.clone();
        let step1_hdr = Some(
            dynamic(move || {
                let m = grav_memo.get();
                let c_cap = c_cap.clone();
                action_btn(
                    "采集",
                    Some("target"),
                    BtnTone::Outline,
                    !m.is_conn || m.phase != "idle",
                    move || {
                        c_cap.call_rtlink("gravity.capture_ref", json!({}), Some("已采集基准位置"));
                    },
                )
            })
            .into_element(),
        );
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
                    .child(dynamic(move || {
                        text(format!("当前{}位置", frame.get().axis))
                            .text_xs()
                            .text_color(pal::TEXT_MUTED)
                            .into_element()
                    }))
                    .child(dynamic(move || {
                        let pos_txt = frame
                            .get()
                            .position_rad
                            .map(|r| format!("{:.1}° ({r:.3} rad)", r.to_degrees()))
                            .unwrap_or_else(|| "-".into());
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
                        text(move || grav_memo.get().ref_txt)
                            .app_class("tabular-nums")
                            .text_xs()
                            .font_family(pal::FONT_MONO)
                            .text_color(pal::TEXT_PRIMARY),
                    ),
            )
            .into_element();

        let c_mode = c.clone();
        let mode_bar = view()
            .w_full()
            .opacity(move || {
                if mode_locked_memo.get() {
                    0.55_f32
                } else {
                    1.0_f32
                }
            })
            .pointer_events(move || {
                if mode_locked_memo.get() {
                    PointerEvents::None
                } else {
                    PointerEvents::Auto
                }
            })
            .child(choice_bar_reactive(
                move || id_mode_memo.get(),
                &[("full_turn", "整圈 360°"), ("swing", "限幅摆动")],
                true,
                true,
                move |next| {
                    if !mode_locked_memo.get_untracked() {
                        c_mode.call_rtlink("gravity.set_params", json!({"idMode": next}), None);
                    }
                },
            ));

        let c_param = c.clone();
        let param_field = dynamic(move || {
            let locked = mode_locked_memo.get();
            let is_full_turn = id_mode_memo.get() == "full_turn";
            let (param_label, param_slider) = if is_full_turn {
                let c_sp = c_param.clone();
                let (_, slider) = make_synced_slider(
                    velocity_ext.get_untracked(),
                    velocity_ext,
                    velocity_span,
                    Some(0.05),
                    Some(1.5),
                    Some(1.0),
                    30.0,
                    locked,
                    rad_s_unit,
                    live_parameter(c_sp, "gravity.set_params", "rampVelocityRadS"),
                );
                ("辨识速度", slider)
            } else {
                let c_sw = c_param.clone();
                let (_, slider) = make_synced_slider(
                    swing_ext.get_untracked(),
                    swing_ext,
                    swing_span,
                    Some(10.0),
                    Some(150.0),
                    None,
                    30.0,
                    locked,
                    deg_unit,
                    live_parameter(c_sw, "gravity.set_params", "swingDeg"),
                );
                ("辨识摆角 (±)", slider)
            };
            view()
                .flex()
                .flex_col()
                .w_full()
                .gap_1()
                .child(
                    text(param_label)
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(param_slider)
                .into_element()
        });

        let c_id = c.clone();
        let id_action_el = dynamic(move || {
            let m = grav_memo.get();
            let is_conn = m.is_conn;
            let phase = m.phase;
            let has_model = m.has_model;
            let is_comp = phase == "compensating";
            let c_id1 = c_id.clone();
            let c_id2 = c_id.clone();
            let fast_prog = fast_sig;
            match phase.as_str() {
                "identifying" => view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .gap_2()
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
                    .child(dynamic(move || {
                        let g = &fast_prog.get()["gravity"];
                        let pct = g["progressPct"].as_u64().unwrap_or(0).min(100) as f32;
                        let progress_txt =
                            if g["idMode"].as_str().unwrap_or("full_turn") == "full_turn" {
                                let swept = g["sweptDeg"].as_f64().unwrap_or(0.0).clamp(0.0, 360.0);
                                format!("{pct:.0}% · 整圈扫掠 {swept:.0}° / 360°")
                            } else {
                                let wp = g["waypoint"].as_u64().unwrap_or(0);
                                let tot = g["totalWaypoints"].as_u64().unwrap_or(13);
                                format!("{pct:.0}% · 驻留点 {wp}/{tot}")
                            };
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
                                text(progress_txt)
                                    .app_class("tabular-nums")
                                    .text_xs()
                                    .text_color(pal::TEXT_FAINT),
                            )
                            .into_element()
                    }))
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
                            c_id1.call_rtlink(
                                "gravity.confirm",
                                json!({}),
                                Some("已应用重力辨识模型"),
                            );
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
                _ => view()
                    .flex()
                    .flex_row()
                    .w_full()
                    .child(action_btn_flex(
                        if has_model { "重新辨识" } else { "辨识" },
                        None,
                        BtnTone::Outline,
                        !is_conn || is_comp,
                        true,
                        false,
                        move || {
                            c_id1.call_rtlink("gravity.start_id", json!({}), None);
                        },
                    ))
                    .into_element(),
            }
        });

        let step2_col = view()
            .flex()
            .flex_col()
            .w_full()
            .gap_2p5()
            .child(
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .gap_1()
                    .child(
                        text("辨识方式")
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal::TEXT_SECONDARY),
                    )
                    .child(mode_bar),
            )
            .child(param_field)
            .child(id_action_el)
            .child(dynamic(move || {
                let summary_txt = grav_memo.get().summary_txt;
                if summary_txt.is_empty() {
                    return view().into_element();
                }
                view()
                    .p_2()
                    .rounded(px(6.5))
                    .bg(pal::card_subtle())
                    .border_1()
                    .border_color(pal::BORDER)
                    .child(text(summary_txt).text_xs().text_color(pal::TEXT_SECONDARY))
                    .into_element()
            }));
        let step2_hdr = Some(
            dynamic(move || {
                if grav_memo.get().has_model {
                    status_badge("已辨识", "success")
                } else {
                    view().into_element()
                }
            })
            .into_element(),
        );

        let c_step3 = c.clone();
        let step3_col = dynamic(move || {
            let GravityViewMeta {
                is_conn,
                phase,
                has_model,
                sin_c,
                cos_c,
                eff_u,
                eff_span,
                ..
            } = grav_memo.get();
            let is_comp = phase == "compensating";
            let c_dp = c_step3.clone();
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
            let c_lim = c_step3.clone();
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
            let c_sin = c_step3.clone();
            let c_cos = c_step3.clone();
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
                                c_sin.call_rtlink(
                                    "gravity.set_params",
                                    json!({"sinCoeff": v}),
                                    None,
                                );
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
                                c_cos.call_rtlink(
                                    "gravity.set_params",
                                    json!({"cosCoeff": v}),
                                    None,
                                );
                            },
                        )),
                );
            let c_comp = c_step3.clone();
            view()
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
                )
                .child(view().flex().flex_row().w_full().child(action_btn_flex(
                    if is_comp { "关闭" } else { "开启" },
                    Some(if is_comp { "stop" } else { "play" }),
                    if is_comp {
                        BtnTone::Danger
                    } else {
                        BtnTone::Primary
                    },
                    !is_conn
                        || (!is_comp
                            && (!has_model
                                || phase == "identifying"
                                || phase == "pending_confirm")),
                    true,
                    false,
                    move || {
                        c_comp.call_rtlink("gravity.toggle_comp", json!({}), None);
                    },
                )))
                .into_element()
        })
        .into_element();

        let step3_hdr = Some(
            dynamic(move || {
                if grav_memo.get().phase == "compensating" {
                    status_badge("补偿中", "success")
                } else {
                    view().into_element()
                }
            })
            .into_element(),
        );

        let controls = view()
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
            .child(section_card("重力补偿", "", step3_hdr, step3_col))
            .into_element();
        let c_vis = c.clone();
        let visual = dynamic(move || {
            let m = grav_memo.get();
            pendulum_view(&c_vis, frame, m.is_conn, m.phase == "compensating")
        })
        .into_element();
        (visual, controls)
    })
}
