use super::*;
mod progress;

fn calibration_tone(done: bool) -> BtnTone {
    if done {
        BtnTone::Outline
    } else {
        BtnTone::Primary
    }
}

pub(super) fn render_workflow_list_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let wf_path = block["workflowsPath"]
        .as_str()
        .unwrap_or("$link/workflows")
        .to_owned();

    let c_memo = ctx.clone();
    let skeleton = computed(move || {
        with_tracked_data(&c_memo, true, false, |dc| {
            let connected = dc.resolve_ref("$link/connected").as_bool() == Some(true);
            let diag_fresh =
                connected && dc.resolve_ref("$link/diagnostics/stale") == &json!(false);
            let cal_readonly = diag_fresh
                && dc.resolve_ref("$link/diagnostics/sample/storage/motion-calibration/readonly")
                    == &json!(true);
            let list = dc
                .rows(&wf_path)
                .iter()
                .map(|w| {
                    json!({
                        "step": w["step"],
                        "id": w["id"],
                        "title": w["title"],
                        "actionLabel": w["actionLabel"],
                        "reActionLabel": w["reActionLabel"],
                        "completedLabel": w["completedLabel"],
                        "phase": w["phase"],
                        "calibrated": w["calibrated"],
                        "hasResult": w["hasResult"],
                        "variants": w["variants"],
                        "compatibility": w["compatibility"],
                        "activeVariant": w["activeVariant"],
                        "activeVariantLabel": w["activeVariantLabel"],
                        "progressView": if w["phase"] == "running" { &w["progressView"] } else { &Value::Null },
                        "requiresConfirm": crate::ui::state::workflow::can_confirm(w),
                        "confirmLabel": w["confirmLabel"],
                        "discardLabel": w["discardLabel"]
                    })
                })
                .collect::<Vec<Value>>();
            (connected, cal_readonly, list)
        })
    });

    let c_ro_toast = ctx.clone();
    let prev_ro = std::rc::Rc::new(std::cell::Cell::new(false));
    effect(move || {
        let (_, cal_readonly, ref items) = skeleton.get();
        let active = cal_readonly && !items.is_empty();
        if active != prev_ro.get() {
            prev_ro.set(active);
            if active {
                c_ro_toast.push_keyed_toast(
                    "calibration-readonly-notice",
                    "warning",
                    "校准区只读保护",
                    "校准区存在不兼容数据, 校准结果无法写入 Flash; 请先在\"备份\"面板擦除校准区后再校准",
                );
            }
        }
    });

    let c = ctx.clone();
    dynamic(move || {
        let (is_connected, _cal_readonly, items) = skeleton.get();
        if items.is_empty() {
            return view()
                .flex()
                .flex_col()
                .w_full()
                .min_h(px(220.0))
                .child(empty_state_with_hint(
                    "target",
                    if is_connected {
                        "当前设备暂无可用校准流程"
                    } else {
                        "未连接设备"
                    },
                    if is_connected {
                        "该设备未声明可执行的校准任务"
                    } else {
                        "连接设备后可查看并执行校准流程"
                    },
                ))
                .into_element();
        }

        let busy = items
            .iter()
            .any(|item| matches!(item["phase"].as_str(), Some("running" | "pending_confirm")));
        let mut stack = view().flex().flex_col().w_full().gap_2();
        for (idx, wf) in items.iter().enumerate() {
            let wf_id = wf["id"].as_str().unwrap_or("").to_owned();
            let step = wf["step"].as_u64().unwrap_or((idx + 1) as u64);
            let title = wf["title"].as_str().unwrap_or("").to_owned();
            let action_lbl = wf["actionLabel"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or("执行")
                .to_owned();
            let re_action_lbl = wf["reActionLabel"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("重新{action_lbl}"));
            let completed_lbl = wf["completedLabel"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("已{action_lbl}"));
            let phase = wf["phase"].as_str().unwrap_or("idle");
            let variants = wf["variants"].as_array().cloned().unwrap_or_default();
            let has_variants = !variants.is_empty();
            let is_committed = phase == "committed";
            let active_var_lbl = wf["activeVariantLabel"].as_str().unwrap_or("").to_owned();
            let display_title = if (phase == "running" || phase == "pending_confirm")
                && !active_var_lbl.is_empty()
            {
                format!("{title} · {active_var_lbl}")
            } else {
                title
            };
            let confirm_lbl = wf["confirmLabel"].as_str().unwrap_or("写入").to_owned();
            let discard_lbl = wf["discardLabel"].as_str().unwrap_or("放弃").to_owned();

            let c1 = c.clone();
            let c2 = c.clone();
            let id1 = wf_id.clone();
            let id2 = wf_id.clone();

            let primary_btn_w =
                estimate_action_btn_width(&[&action_lbl, &re_action_lbl, "中止"], false, false);
            let actions = match phase {
                "running" => action_btn_fixed(
                    primary_btn_w,
                    "中止",
                    None,
                    BtnTone::Danger,
                    !is_connected,
                    move || {
                        c1.call_rtlink("workflow.discard", json!({"id": id1}), None);
                    },
                ),
                "pending_confirm" if wf["requiresConfirm"] != true => view().into_element(),
                "pending_confirm" => view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .child(action_btn(
                        confirm_lbl,
                        Some("check"),
                        BtnTone::Primary,
                        !is_connected,
                        move || {
                            c1.call_rtlink(
                                "workflow.confirm",
                                json!({"id": id1}),
                                Some("校准结果已写入"),
                            );
                        },
                    ))
                    .child(action_btn(
                        discard_lbl,
                        None,
                        BtnTone::Danger,
                        !is_connected,
                        move || {
                            c2.call_rtlink("workflow.discard", json!({"id": id2}), None);
                        },
                    ))
                    .into_element(),
                _ if has_variants => view().into_element(),
                _ => {
                    let lbl = if is_committed {
                        re_action_lbl
                    } else {
                        action_lbl
                    };
                    action_btn_fixed(
                        primary_btn_w,
                        lbl,
                        None,
                        calibration_tone(is_committed),
                        !is_connected || busy || wf["compatibility"].is_string(),
                        move || {
                            c1.call_rtlink("workflow.start", json!({"id": id1}), None);
                        },
                    )
                }
            };

            let chart = match wf_id.as_str() {
                "friction_id" => Some("op::friction_result"),
                "harmonic_reducer_torque_ripple" => {
                    Some("op::harmonic_reducer_torque_ripple_result")
                }
                "load_torque_zero" => Some("op::zero_result"),
                _ => None,
            };
            let has_result = is_committed || wf["hasResult"] == true;
            let show_result = (has_result || phase == "pending_confirm") && is_connected;
            let target = c.clone();
            let full = c.link_full;
            let actions = view()
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5()
                .when(show_result && wf_id == "electrical_zero", |row| {
                    row.child(dynamic(move || {
                        let label = full.get()["electricalZeroRad"]
                            .as_f64()
                            .filter(|v| v.is_finite())
                            .map(|v| format!("{v:.5} rad"))
                            .unwrap_or_else(|| "-".to_owned());
                        text(label)
                            .text_xs()
                            .text_color(pal::TEXT_SECONDARY)
                            .into_element()
                    }))
                })
                .when_some(chart.filter(|_| show_result), |row, panel| {
                    row.child(action_btn(
                        "查看",
                        None,
                        BtnTone::Outline,
                        false,
                        move || {
                            if let Some((workspace, _)) = target.scope_target() {
                                target.focus_or_open_dock_panel(Some(&workspace), panel);
                            }
                        },
                    ))
                })
                .child(actions);
            stack = stack.child(
                view()
                    .app_class(crate::ui::theme::SUBCARD_HOVER_CLASS)
                    .flex()
                    .flex_col()
                    .w_full()
                    .p_2p5()
                    .gap_1p5()
                    .rounded_lg()
                    .bg(pal::card_bg())
                    .border_1()
                    .border_color(pal::BORDER)
                    .hover(|h| h.border_color(pal::brand_border()).bg(pal::CARD_HOVER_BG))
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                view()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .overflow_hidden()
                                    .gap_2()
                                    .child(
                                        view()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .flex_shrink_0()
                                            .size(px(20.0))
                                            .rounded_full()
                                            .bg(if is_committed {
                                                pal::SUCCESS_SOFT
                                            } else {
                                                pal::MUTED_BG
                                            })
                                            .child(
                                                text(step.to_string())
                                                    .text_xs()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(if is_committed {
                                                        pal::SUCCESS
                                                    } else {
                                                        pal::TEXT_SECONDARY
                                                    }),
                                            ),
                                    )
                                    .child(
                                        text(display_title)
                                            .min_w(px(0.0))
                                            .truncate()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(pal::TEXT_PRIMARY),
                                    )
                                    .when(has_result, |row| {
                                        row.child(
                                            view()
                                                .flex_shrink_0()
                                                .px_1p5()
                                                .py_0p5()
                                                .rounded(px(4.0))
                                                .bg(if is_committed {
                                                    pal::SUCCESS_SOFT
                                                } else {
                                                    pal::card_subtle()
                                                })
                                                .child(
                                                    text(completed_lbl)
                                                        .text_size(px(10.5))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(if is_committed {
                                                            pal::SUCCESS
                                                        } else {
                                                            pal::TEXT_SECONDARY
                                                        }),
                                                ),
                                        )
                                    }),
                            )
                            .child(view().flex_shrink_0().child(actions)),
                    )
                    .when_some(
                        wf["compatibility"].as_str().filter(|_| is_connected),
                        |card, reason| {
                            card.child(
                                text(reason.to_owned())
                                    .text_xs()
                                    .text_color(pal::WARNING)
                                    .opacity(if busy { 0.55 } else { 1.0 }),
                            )
                        },
                    )
                    .when(is_connected && phase == "running", |card| {
                        card.child(progress::workflow_steps(&c, wf))
                    })
                    .when(
                        has_variants && phase != "running" && phase != "pending_confirm",
                        |card| {
                            let temperatures = wf_id == "friction_id";
                            let mut row = view().flex().flex_row().flex_wrap().w_full().gap_1p5();
                            for var in &variants {
                                let vid = var["id"].as_str().unwrap_or("").to_owned();
                                let vlbl = var["label"].as_str().unwrap_or("").to_owned();
                                let vtip = var["tooltip"].as_str().map(str::to_owned);
                                let v_done = var["calibrated"].as_bool().unwrap_or(false);
                                let cv = c.clone();
                                let wfid = wf_id.clone();
                                let label = if !temperatures && v_done {
                                    format!("重新{vlbl}")
                                } else {
                                    vlbl
                                };
                                let min_slot_w = if temperatures {
                                    if vid == "all" { 74.0 } else { 48.0 }
                                } else {
                                    96.0
                                };
                                let slot = view()
                                    .flex()
                                    .min_w(px(min_slot_w))
                                    .when(temperatures && vid == "all", |v| v.w(px(74.)))
                                    .when(!temperatures || vid != "all", |v| v.flex_1());
                                row = row.child(slot.child(action_btn_flex_with_tooltip(
                                    label,
                                    None,
                                    calibration_tone(v_done),
                                    !is_connected || busy || wf["compatibility"].is_string(),
                                    vtip.as_deref(),
                                    move || {
                                        cv.call_rtlink(
                                            "workflow.start",
                                            json!({"id": wfid, "variant": vid}),
                                            None,
                                        );
                                    },
                                )));
                            }
                            card.child(row)
                        },
                    ),
            );
        }
        stack.into_element()
    })
    .into_element()
}
