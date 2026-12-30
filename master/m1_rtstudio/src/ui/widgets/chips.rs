use super::*;

fn render_single_multi_chip_reactive(
    opt: &Value,
    sel_sig: Signal<Vec<Value>>,
    on_change: &(impl Fn(Vec<Value>) + Clone + 'static),
) -> AnyElement {
    let val = opt["value"].clone();
    let lbl = opt["label"].as_str().unwrap_or("-").to_owned();
    let note = opt["note"].as_str().unwrap_or("").to_owned();
    let disabled = opt["disabled"].as_bool() == Some(true);
    let tip_reason = opt["disabledReason"]
        .as_str()
        .or_else(|| opt["tooltip"].as_str())
        .unwrap_or("")
        .trim()
        .to_owned();
    let cb = on_change.clone();
    let disp = if note.is_empty() {
        lbl
    } else {
        format!("{lbl} · {note}")
    };

    let chip = if disabled {
        view()
            .flex()
            .flex_row()
            .items_center()
            .gap_1p5()
            .h(px(28.0))
            .px_3()
            .rounded(px(7.0))
            .cursor(Cursor::NotAllowed)
            .bg(pal::MUTED_BG)
            .border_1()
            .border_color(pal::BORDER)
            .opacity(0.65)
            .child(
                text(disp)
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(pal::TEXT_FAINT),
            )
            .into_element()
    } else {
        let val_active = val.clone();
        let is_active = computed(move || {
            sel_sig
                .get()
                .iter()
                .any(|v| values_loose_eq(v, &val_active))
        });

        button()
            .selected(move || is_active.get())
            .app_class(crate::ui::theme::BTN_HOVER_CLASS)
            .flex()
            .flex_row()
            .items_center()
            .gap_1p5()
            .h(px(28.0))
            .px_3()
            .rounded(px(7.0))
            .cursor(Cursor::Pointer)
            .bg(move || {
                if is_active.get() {
                    pal::primary()
                } else {
                    pal::RAISED_BG
                }
            })
            .border_1()
            .border_color(move || {
                if is_active.get() {
                    pal::primary_border()
                } else {
                    pal::control_border()
                }
            })
            .hover(move |h| {
                h.bg(move || {
                    if is_active.get() {
                        pal::primary_hover()
                    } else {
                        pal::HOVER_SURFACE
                    }
                })
                .border_color(move || {
                    if is_active.get() {
                        pal::primary()
                    } else {
                        pal::brand_border()
                    }
                })
            })
            .on_press(move || {
                let mut next = sel_sig.get_untracked();
                if let Some(pos) = next.iter().position(|x| values_loose_eq(x, &val)) {
                    next.remove(pos);
                } else {
                    next.push(val.clone());
                }
                sel_sig.set(next.clone());
                cb(next);
            })
            .child(
                view()
                    .size(px(12.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(dynamic(move || {
                        if is_active.get() {
                            view()
                                .app_class("transition-all ease-spring-[560,32] starting:opacity-0 starting:scale-75")
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon_svg("check", 12.0).text_color(pal::primary_fg()))
                                .into_element()
                        } else {
                            view()
                                .app_class("transition-opacity duration-150 ease-out")
                                .size(px(10.0))
                                .rounded(px(3.0))
                                .border_1()
                                .border_color(pal::BORDER_STRONG)
                                .opacity(0.55)
                                .into_element()
                        }
                    })),
            )
            .child(
                text(disp)
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(move || {
                        if is_active.get() {
                            pal::primary_fg()
                        } else {
                            pal::TEXT_SECONDARY
                        }
                    }),
            )
            .into_element()
    };
    if tip_reason.is_empty() {
        return chip;
    }
    let tip_open = signal(false);
    popover()
        .open(move || tip_open.get())
        .placement(Placement::Top)
        .align(Align::Center)
        .offset(px(6.0))
        .trigger(
            view()
                .on_mouse_enter(move |_: &MouseEvent| tip_open.set(true))
                .on_mouse_leave(move |_: &MouseEvent| tip_open.set(false))
                .child(chip),
        )
        .child(
            view()
                .pointer_events(PointerEvents::None)
                .app_class(crate::ui::theme::TOOLTIP_CLASS)
                .max_w(px(340.0))
                .px_2p5()
                .py_1p5()
                .rounded(px(6.0))
                .bg(pal::POPOVER_BG)
                .border_1()
                .border_color(pal::control_border())
                .child(text(tip_reason).text_xs().text_color(pal::TEXT_PRIMARY)),
        )
        .into_element()
}

pub fn multi_chip_selector(
    selected_values: &[Value],
    options: &[Value],
    on_change: impl Fn(Vec<Value>) + Clone + 'static,
) -> AnyElement {
    let sel_sig = signal(selected_values.to_vec());
    multi_chip_selector_reactive(sel_sig, options, on_change)
}

pub fn multi_chip_selector_reactive(
    sel_sig: Signal<Vec<Value>>,
    options: &[Value],
    on_change: impl Fn(Vec<Value>) + Clone + 'static,
) -> AnyElement {
    let has_groups = options
        .iter()
        .any(|o| o["group"].as_str().is_some_and(|g| !g.trim().is_empty()));

    if !has_groups {
        let mut wrap = view()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_1p5();
        for opt in options {
            wrap = wrap.child(render_single_multi_chip_reactive(opt, sel_sig, &on_change));
        }
        return wrap.into_element();
    }

    let mut buckets: Vec<(String, Vec<&Value>)> = Vec::new();
    for opt in options {
        let grp = opt["group"]
            .as_str()
            .filter(|g| !g.trim().is_empty())
            .unwrap_or("其他")
            .to_owned();
        if let Some((_, items)) = buckets.iter_mut().find(|(g, _)| *g == grp) {
            items.push(opt);
        } else {
            buckets.push((grp, vec![opt]));
        }
    }

    let total_groups = buckets.len();
    let mut table = view()
        .flex()
        .flex_col()
        .w_full()
        .rounded_md()
        .border_1()
        .border_color(pal::BORDER)
        .overflow_hidden();

    for (g_idx, (grp_name, grp_opts)) in buckets.into_iter().enumerate() {
        let total_cnt = grp_opts.len();
        let enabled_vals: Vec<Value> = grp_opts
            .iter()
            .filter(|o| o["disabled"].as_bool() != Some(true))
            .map(|o| o["value"].clone())
            .collect();
        let active_cnt_memo = computed(move || {
            let cur = sel_sig.get();
            enabled_vals
                .iter()
                .filter(|ev| cur.iter().any(|v| values_loose_eq(v, ev)))
                .count()
        });

        let mut contents = view().flex().flex_col().flex_1().min_w(px(0.0)).gap_2();
        for (index, section) in grp_opts
            .chunk_by(|a, b| a["subgroup"] == b["subgroup"])
            .enumerate()
        {
            let has_children = section
                .iter()
                .any(|o| o["childGroup"].as_str().is_some_and(|s| !s.is_empty()));
            let body_el: AnyElement = if has_children {
                let mut sub_col = view().flex().flex_col().flex_1().min_w(px(0.0)).gap_2();
                for (c_idx, part) in section
                    .chunk_by(|a, b| a["childGroup"] == b["childGroup"])
                    .enumerate()
                {
                    let mut pills = view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap_1p5();
                    for opt in part {
                        pills = pills
                            .child(render_single_multi_chip_reactive(opt, sel_sig, &on_change));
                    }
                    let mut sub_row = view()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_start()
                        .flex_wrap()
                        .gap_1p5()
                        .when(c_idx > 0, |v| {
                            v.border_t_1().border_color(pal::BORDER).pt_2()
                        });
                    if let Some(child_title) =
                        part[0]["childGroup"].as_str().filter(|s| !s.is_empty())
                    {
                        sub_row = sub_row.child(
                            view()
                                .min_h(px(28.0))
                                .w(px(56.0))
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .child(
                                    text(child_title.to_owned())
                                        .whitespace_nowrap()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(pal::TEXT_SECONDARY),
                                ),
                        );
                    }
                    sub_col = sub_col.child(sub_row.child(pills));
                }
                sub_col.into_element()
            } else {
                let mut pills = view()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .flex_1()
                    .min_w(px(0.0))
                    .gap_1p5();
                for opt in section {
                    pills =
                        pills.child(render_single_multi_chip_reactive(opt, sel_sig, &on_change));
                }
                pills.into_element()
            };
            let mut row = view()
                .w_full()
                .flex()
                .flex_row()
                .items_start()
                .flex_wrap()
                .gap_1p5()
                .when(index > 0, |v| {
                    v.border_t_1().border_color(pal::BORDER).pt_2()
                });
            if let Some(title) = section[0]["subgroup"].as_str().filter(|s| !s.is_empty()) {
                row = row.child(
                    view()
                        .min_h(px(28.0))
                        .w(px(108.0))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .child(
                            text(title.to_owned())
                                .whitespace_nowrap()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_SECONDARY),
                        ),
                );
            }
            contents = contents.child(row.child(body_el));
        }

        table = table.child(
            view()
                .flex()
                .flex_row()
                .items_start()
                .w_full()
                .px_3()
                .py_2()
                .when(g_idx % 2 == 1, |v| v.bg(pal::card_subtle()))
                .when(g_idx + 1 < total_groups, |v| {
                    v.border_b_1().border_color(pal::BORDER)
                })
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .w(px(136.0))
                        .min_h(px(28.0))
                        .flex_shrink_0()
                        .pr_3()
                        .child(
                            text(grp_name)
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::TEXT_PRIMARY),
                        )
                        .child(
                            text(move || format!("{}/{total_cnt}", active_cnt_memo.get()))
                                .app_class("tabular-nums")
                                .text_xs()
                                .font_family(pal::FONT_MONO)
                                .text_color(move || {
                                    if active_cnt_memo.get() > 0 {
                                        pal::brand_ink()
                                    } else {
                                        pal::TEXT_FAINT
                                    }
                                }),
                        ),
                )
                .child(contents),
        );
    }

    table.into_element()
}

pub fn enable_select(
    enabled: bool,
    max_width: f32,
    readonly: bool,
    on_change: impl Fn(bool) + 'static,
) -> AnyElement {
    let opts = [
        json!({ "value": true, "label": "启用" }),
        json!({ "value": false, "label": "禁用" }),
    ];
    binary_choice_select(&json!(enabled), &opts, max_width, readonly, move |v| {
        let b = v
            .as_bool()
            .unwrap_or_else(|| matches!(v.as_str(), Some("true" | "1" | "present")));
        on_change(b);
    })
}

pub fn enable_select_reactive(
    enabled: impl Fn() -> bool + Clone + 'static,
    max_width: f32,
    readonly: impl Fn() -> bool + Clone + 'static,
    on_change: impl Fn(bool) + Clone + 'static,
) -> AnyElement {
    let opts = [
        json!({ "value": true, "label": "启用" }),
        json!({ "value": false, "label": "禁用" }),
    ];
    binary_choice_select_reactive(
        move || json!(enabled()),
        &opts,
        max_width,
        readonly,
        move |v| {
            let b = v
                .as_bool()
                .unwrap_or_else(|| matches!(v.as_str(), Some("true" | "1" | "present")));
            on_change(b);
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{ApproxTextEngine, Core, MountItem, element::Root};

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct NestedChipsProps {}

    #[component]
    fn NestedChipsView(_props: NestedChipsProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        let options = vec![
            json!({"value": "calibration_0408", "label": "状态查询超时", "group": "校准", "subgroup": "编码器校准"}),
            json!({"value": "calibration_0401", "label": "气隙过近", "group": "校准", "subgroup": "编码器校准", "childGroup": "弓望"}),
        ];
        multi_chip_selector(
            &[json!("calibration_0408"), json!("calibration_0401")],
            &options,
            |_| {},
        )
    }

    #[test]
    fn multi_chip_selector_nests_child_group_under_subgroup() {
        let mut core = Core::new(ApproxTextEngine, Size::new(px(900.0), px(220.0)));
        core.mount_root(&Root::new::<NestedChipsView>(NestedChipsProps::default));
        let mount = core.commit().expect("mount nested chips");
        let mut sub_pos = None;
        let mut generic_pos = None;
        let mut child_lbl_pos = None;
        let mut gw_chip_pos = None;
        for item in &mount.items {
            let MountItem::Text { id, text, .. } = item else {
                continue;
            };
            let b = core.measure(*id).unwrap();
            let pos = (b.page.x.0, b.page.y.0);
            match text.text.as_str() {
                "编码器校准" => sub_pos = Some(pos),
                "状态查询超时" => generic_pos = Some(pos),
                "弓望" => child_lbl_pos = Some(pos),
                "气隙过近" => gw_chip_pos = Some(pos),
                _ => {}
            }
        }
        let (sub_x, sub_y) = sub_pos.expect("subgroup label");
        let (gen_x, gen_y) = generic_pos.expect("generic chip");
        let (child_x, child_y) = child_lbl_pos.expect("child group label");
        let (gw_x, gw_y) = gw_chip_pos.expect("child group chip");
        assert!(gen_x > sub_x + 80.0, "gen_x={gen_x}, sub_x={sub_x}");
        assert!((gen_y - sub_y).abs() < 16.0, "gen_y={gen_y}, sub_y={sub_y}");
        assert!(child_x > sub_x + 80.0, "child_x={child_x}, sub_x={sub_x}");
        assert!(child_y > gen_y + 20.0, "child_y={child_y}, gen_y={gen_y}");
        assert!(gw_x > child_x + 30.0, "gw_x={gw_x}, child_x={child_x}");
        assert!(
            (gw_y - child_y).abs() < 16.0,
            "gw_y={gw_y}, child_y={child_y}"
        );
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct ChipStabilityProps {}

    #[component]
    fn ChipStabilityView(_props: ChipStabilityProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        let sel = signal(Vec::<Value>::new());
        let options = vec![
            json!({"value": "a", "label": "过压保护"}),
            json!({"value": "b", "label": "欠压保护"}),
            json!({"value": "c", "label": "过流保护"}),
        ];
        view()
            .flex()
            .flex_col()
            .child(view().test_id("toggle-chip-a").on_press(move || {
                sel.set(vec![json!("a")]);
            }))
            .child(multi_chip_selector_reactive(sel, &options, |_| {}))
    }

    #[test]
    fn multi_chip_selector_keeps_sibling_positions_when_toggling() {
        use nsh_core::{EventKind, EventPayload, PressEvent};
        let mut core = Core::new(ApproxTextEngine, Size::new(px(640.0), px(120.0)));
        core.mount_root(&Root::new::<ChipStabilityView>(ChipStabilityProps::default));
        let mut items = core.commit().unwrap().items;
        let driver = items
            .iter()
            .find_map(|item| match item {
                MountItem::ViewProps { id, props }
                    if props.test_id.as_deref() == Some("toggle-chip-a") =>
                {
                    Some(*id)
                }
                _ => None,
            })
            .unwrap();
        let text_pos = |core: &Core<ApproxTextEngine>, items: &[MountItem], needle: &str| {
            let id = items
                .iter()
                .rev()
                .find_map(|item| match item {
                    MountItem::Text { id, text, .. }
                        if text.text.as_str() == needle && core.measure(*id).is_some() =>
                    {
                        Some(*id)
                    }
                    _ => None,
                })
                .unwrap();
            let b = core.measure(id).unwrap();
            (b.page.x.0, b.page.y.0)
        };
        let before = (
            text_pos(&core, &items, "过压保护"),
            text_pos(&core, &items, "欠压保护"),
            text_pos(&core, &items, "过流保护"),
        );
        assert!(core.component_event(
            driver,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default()),
        ));
        if let Some(batch) = core.commit() {
            items.extend(batch.items);
        }
        let after = (
            text_pos(&core, &items, "过压保护"),
            text_pos(&core, &items, "欠压保护"),
            text_pos(&core, &items, "过流保护"),
        );
        assert!(
            (before.0.0 - after.0.0).abs() < 0.5
                && (before.1.0 - after.1.0).abs() < 0.5
                && (before.2.0 - after.2.0).abs() < 0.5,
            "chips shifted on toggle: before={before:?}, after={after:?}"
        );
    }
}
