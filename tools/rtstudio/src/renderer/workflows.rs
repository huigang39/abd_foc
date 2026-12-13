use super::*;
mod progress;

pub(super) fn render_workflow_list_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let wf_path = block["workflowsPath"]
        .as_str()
        .unwrap_or("$link/workflows")
        .to_owned();

    let c_memo = ctx.clone();
    let skeleton = computed(move || {
        with_tracked_data(&c_memo, true, false, |dc| {
            let connected = dc.resolve("$link/connected").as_bool() == Some(true);
            let list = dc
                .resolve(&wf_path)
                .as_array()
                .into_iter()
                .flatten()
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
                        "variants": w["variants"],
                        "activeVariant": w["activeVariant"],
                        "activeVariantLabel": w["activeVariantLabel"],
                        "requiresConfirm": crate::state::calibration::can_confirm(w),
                        "confirmLabel": w["confirmLabel"],
                        "discardLabel": w["discardLabel"]
                    })
                })
                .collect::<Vec<Value>>();
            (connected, list)
        })
    });

    let c = ctx.clone();
    dynamic(move || {
        let (is_connected, items) = skeleton.get();
        if items.is_empty() {
            return view().into_element();
        }

        let busy = items
            .iter()
            .any(|item| matches!(item["phase"].as_str(), Some("running" | "pending_confirm")));
        let mut stack = view().flex().flex_col().w_full().gap_2();
        for (idx, wf) in items.iter().enumerate() {
            let wf_id = wf["id"].as_str().unwrap_or("").to_owned();
            let step = wf["step"].as_u64().unwrap_or((idx + 1) as u64);
            let title = wf["title"].as_str().unwrap_or("").to_owned();
            let default_verb = if title.contains("辨识") {
                "辨识"
            } else if title.contains("标零") {
                "标零"
            } else if title.contains("标定") {
                "标定"
            } else {
                "校准"
            };
            let action_lbl = wf["actionLabel"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(default_verb)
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
            let is_calibrated = phase == "committed";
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

            let actions = match phase {
                "running" => {
                    action_btn("中止", None, BtnTone::Danger, !is_connected, move || {
                        c1.call_rtlink("workflow.discard", json!({"id": id1}), None);
                    })
                }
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
                                Some("结果已保存"),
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
                    let lbl = if is_calibrated {
                        re_action_lbl
                    } else {
                        action_lbl
                    };
                    action_btn(
                        lbl,
                        None,
                        BtnTone::Outline,
                        !is_connected || busy,
                        move || {
                            c1.call_rtlink("workflow.start", json!({"id": id1}), None);
                        },
                    )
                }
            };

            stack = stack.child(
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .p_2p5()
                    .gap_1p5()
                    .rounded_lg()
                    .bg(pal::CARD_BG)
                    .border_1()
                    .border_color(pal::BORDER)
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                view()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        view()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .size(px(20.0))
                                            .rounded_full()
                                            .bg(if is_calibrated {
                                                pal::SUCCESS_SOFT
                                            } else {
                                                pal::MUTED_BG
                                            })
                                            .child(
                                                text(step.to_string())
                                                    .text_xs()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(if is_calibrated {
                                                        pal::SUCCESS
                                                    } else {
                                                        pal::TEXT_SECONDARY
                                                    }),
                                            ),
                                    )
                                    .child(
                                        text(display_title)
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(pal::TEXT_PRIMARY),
                                    )
                                    .when(is_calibrated, |row| {
                                        row.child(
                                            view()
                                                .px_1p5()
                                                .py_0p5()
                                                .rounded(px(4.0))
                                                .bg(pal::SUCCESS_SOFT)
                                                .child(
                                                    text(completed_lbl)
                                                        .text_size(px(10.5))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(pal::SUCCESS),
                                                ),
                                        )
                                    }),
                            )
                            .child(actions),
                    )
                    .when(
                        wf["requiresConfirm"] == true || phase == "running",
                        |card| card.child(progress::calibration_steps(&c, wf, phase)),
                    )
                    .when(
                        has_variants && phase != "running" && phase != "pending_confirm",
                        |card| {
                            let mut row = view().flex().flex_row().w_full().gap_1p5();
                            for var in &variants {
                                let vid = var["id"].as_str().unwrap_or("").to_owned();
                                let vlbl = var["label"].as_str().unwrap_or("").to_owned();
                                let v_done = var["calibrated"].as_bool().unwrap_or(false);
                                let cv = c.clone();
                                let wfid = wf_id.clone();
                                row = row.child(view().flex_1().min_w(px(0.0)).child(action_btn(
                                    vlbl,
                                    v_done.then_some("check"),
                                    BtnTone::Outline,
                                    !is_connected || busy,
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
