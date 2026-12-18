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
            .app_class("shadow-2xs transition duration-150 ease-out active:scale-[0.97]")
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
            .child(when(
                move || is_active.get(),
                move || icon_svg("check", 12.0).text_color(pal::primary_fg()),
            ))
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
                .app_class("shadow-md")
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
            let mut pills = view()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .flex_1()
                .min_w(px(0.0))
                .gap_1p5();
            for opt in section {
                pills = pills.child(render_single_multi_chip_reactive(opt, sel_sig, &on_change));
            }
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
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_SECONDARY),
                        ),
                );
            }
            contents = contents.child(row.child(pills));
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
    if readonly {
        return view()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .max_w(px(max_width))
            .h(px(30.0))
            .px_2p5()
            .rounded(px(7.0))
            .bg(pal::MUTED_BG)
            .border_1()
            .border_color(pal::BORDER)
            .child(
                text(if enabled { "启用" } else { "禁用" })
                    .text_xs()
                    .text_color(pal::TEXT_MUTED),
            )
            .into_element();
    }
    let opts = [
        json!({ "value": true, "label": "启用" }),
        json!({ "value": false, "label": "禁用" }),
    ];
    dropdown_select(&json!(enabled), &opts, "禁用", max_width, move |v| {
        let b = v
            .as_bool()
            .unwrap_or_else(|| matches!(v.as_str(), Some("true" | "1" | "present")));
        on_change(b);
    })
}
