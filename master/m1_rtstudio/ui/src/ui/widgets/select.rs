use super::*;

fn option_caption(label: SharedString, note: &str, weight: FontWeight, muted: bool) -> AnyElement {
    let note = note.trim();
    if note.is_empty() {
        return text(label)
            .flex_1()
            .min_w(px(0.))
            .truncate()
            .text_xs()
            .font_weight(weight)
            .text_color(if muted {
                pal::TEXT_FAINT
            } else {
                pal::TEXT_PRIMARY
            })
            .into_element();
    }
    view()
        .flex()
        .flex_row()
        .items_center()
        .flex_1()
        .min_w(px(0.))
        .overflow_hidden()
        .gap_2()
        .child(
            text(label)
                .flex_shrink(1.)
                .min_w(px(0.))
                .truncate()
                .text_xs()
                .font_weight(weight)
                .text_color(if muted {
                    pal::TEXT_FAINT
                } else {
                    pal::TEXT_PRIMARY
                }),
        )
        .child(
            text(note.to_owned())
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .text_right()
                .text_size(px(11.))
                .text_color(pal::TEXT_FAINT),
        )
        .into_element()
}

pub fn readonly_dropdown(
    current: &Value,
    options: &[Value],
    fallback: &str,
    max_width: f32,
) -> AnyElement {
    let option = options
        .iter()
        .find(|opt| values_loose_eq(&opt["value"], current));
    let label = option
        .and_then(|opt| opt["label"].as_str())
        .unwrap_or(fallback);
    let note = option.and_then(|opt| opt["note"].as_str()).unwrap_or("");
    view()
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .min_w(px(0.))
        .overflow_hidden()
        .when(max_width.is_finite() && max_width > 0., |s| {
            s.max_w(px(max_width))
        })
        .h(px(30.))
        .px_2p5()
        .gap_2()
        .rounded(px(7.5))
        .bg(pal::MUTED_BG)
        .border_1()
        .border_color(pal::BORDER)
        .child(option_caption(
            label.to_owned().into(),
            note,
            FontWeight::MEDIUM,
            true,
        ))
        .child(
            icon_svg("chevron-down", 13.)
                .flex_shrink_0()
                .text_color(pal::TEXT_FAINT),
        )
        .into_element()
}

pub fn filter_selectable_options(options: &[Value]) -> Vec<Value> {
    options
        .iter()
        .filter(|o| {
            !matches!(o["value"].as_str(), Some("unselected" | "unconfirmed"))
                && !matches!(
                    o["label"].as_str(),
                    Some(
                        "尚未确定"
                            | "待确定"
                            | "尚未确认"
                            | "未确认"
                            | "未选择"
                            | "待选择"
                            | "请选择"
                    )
                )
        })
        .cloned()
        .collect()
}

fn estimate_label_width(label: &str) -> f32 {
    label
        .chars()
        .map(|c| if c.is_ascii() { 7.5 } else { 12.5 })
        .sum::<f32>()
        .ceil()
}

fn binary_choice_width(opts: &[Value], pad: f32, min_seg: f32) -> f32 {
    let mut total = 6.0 + (opts.len().saturating_sub(1) as f32);
    for opt in opts {
        let label = opt["label"].as_str().map(str::trim).unwrap_or_default();
        total += (estimate_label_width(label) + pad * 2.0).max(min_seg);
    }
    total
}

const DEFAULT_CHOICE_MAX_WIDTH: f32 = 310.0;

fn binary_choice_layout(opts: &[Value], max_width: f32) -> Option<(f32, f32)> {
    if !(1..=4).contains(&opts.len()) {
        return None;
    }
    for opt in opts {
        if opt["label"]
            .as_str()
            .map(str::trim)
            .is_none_or(str::is_empty)
        {
            return None;
        }
        if opt["group"].as_str().is_some_and(|s| !s.trim().is_empty()) {
            return None;
        }
    }
    let limit = if max_width > 0.0 && max_width.is_finite() {
        max_width
    } else {
        DEFAULT_CHOICE_MAX_WIDTH
    };
    if limit > 110.0 && binary_choice_width(opts, 10.0, 36.0) <= limit.min(360.0) {
        Some((10.0, 36.0))
    } else if binary_choice_width(opts, 6.0, 32.0) <= limit {
        Some((6.0, 32.0))
    } else {
        None
    }
}

pub fn binary_choice_eligible(opts: &[Value], max_width: f32) -> bool {
    binary_choice_layout(opts, max_width).is_some()
}

fn render_choice_strip_shell(
    max_width: f32,
    min_fill_w: f32,
    build: impl Fn() -> AnyElement + 'static,
    fallback: impl Fn() -> AnyElement + 'static,
) -> AnyElement {
    let has_max_w = max_width > 0.0 && max_width.is_finite();
    if has_max_w {
        return view()
            .flex()
            .flex_row()
            .items_center()
            .max_w(px(max_width))
            .child(build())
            .into_element();
    }
    let outer_w = signal(0.0_f32);
    let overflow = computed(move || {
        let avail = outer_w.get();
        avail > 0.0 && avail + 1.0 < min_fill_w
    });
    view()
        .w_full()
        .min_w(px(0.0))
        .on_layout(
            move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                let w = b.size.width.0;
                if w > 0.0 && (w - outer_w.get_untracked()).abs() >= 1.0 {
                    outer_w.set(w);
                }
            },
        )
        .child(dynamic(
            move || {
                if overflow.get() { fallback() } else { build() }
            },
        ))
        .into_element()
}

fn choice_fallback_dropdown(
    current: &Value,
    options: &[Value],
    placeholder: &str,
    max_width: f32,
    readonly: bool,
    on_select: impl Fn(Value) + 'static,
) -> AnyElement {
    if readonly {
        let cur_str = match current {
            Value::String(s) => s.clone(),
            Value::Bool(b) => b.to_string(),
            Value::Number(n) => n.to_string(),
            _ => String::new(),
        };
        readonly_dropdown(
            current,
            options,
            if cur_str.is_empty() {
                placeholder
            } else {
                &cur_str
            },
            max_width,
        )
    } else {
        dropdown_select(current, options, placeholder, max_width, on_select)
    }
}

fn binary_choice_select_filtered(
    current: &Value,
    opts: &[Value],
    placeholder: &str,
    max_width: f32,
    readonly: bool,
    on_select: impl Fn(Value) + 'static,
) -> AnyElement {
    let selected_idx = opts
        .iter()
        .position(|opt| values_loose_eq(&opt["value"], current));
    let chosen_sig = signal(selected_idx);
    let fill = !(max_width > 0.0 && max_width.is_finite());
    let (pad, min_seg) = if fill {
        (4.0, 28.0)
    } else {
        binary_choice_layout(opts, max_width).unwrap_or((10.0, 36.0))
    };
    let min_fill_w = binary_choice_width(opts, pad, min_seg);
    let opts_rc = Rc::new(opts.to_vec());
    let on_sel: Rc<dyn Fn(Value)> = Rc::new(on_select);
    let initial_cur = current.clone();
    let placeholder_owned = placeholder.to_owned();

    let opts_strip = Rc::clone(&opts_rc);
    let on_sel_strip = Rc::clone(&on_sel);
    let opts_fb = Rc::clone(&opts_rc);
    let on_sel_fb = Rc::clone(&on_sel);

    render_choice_strip_shell(
        max_width,
        min_fill_w,
        move || {
            let mut strip = tabs()
                .relative()
                .flex()
                .flex_row()
                .items_center()
                .h(px(30.0))
                .when(fill, |s| s.w_full().min_w(px(0.0)).overflow_hidden())
                .when(!fill, |s| s.flex_shrink_0())
                .p(px(2.0))
                .gap(px(1.0))
                .rounded(px(8.0))
                .bg(if readonly {
                    pal::MUTED_BG
                } else {
                    pal::card_subtle()
                })
                .border_1()
                .border_color(if readonly {
                    pal::BORDER
                } else {
                    pal::FIELD_BORDER
                })
                .when(readonly, |s| s.opacity(0.65))
                .indicator_class(crate::ui::theme::TAB_CHOICE_INDICATOR_CLASS)
                .indicator_style(move |s| {
                    s.bg(pal::brand_soft())
                        .border_1()
                        .border_color(pal::brand_border())
                        .rounded(px(6.0))
                });

            for (idx, opt) in opts_strip.iter().enumerate() {
                let label = opt["label"].as_str().unwrap_or("-").to_owned();
                let value = opt["value"].clone();
                let item_disabled = readonly || opt["disabled"].as_bool() == Some(true);
                let tip = if item_disabled {
                    opt["disabledReason"]
                        .as_str()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                } else {
                    None
                }
                .or_else(|| {
                    opt["note"]
                        .as_str()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                });
                let selected = move || chosen_sig.get() == Some(idx);
                let check = selected;
                let hover = selected;
                let color = move || {
                    if check() {
                        pal::brand_ink()
                    } else {
                        pal::TEXT_SECONDARY
                    }
                };
                let cb = Rc::clone(&on_sel_strip);
                let button = tab()
                    .selected(selected)
                    .disabled(item_disabled)
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .h_full()
                    .min_w(px(min_seg))
                    .px(px(pad))
                    .rounded(px(6.0))
                    .flex_shrink_0()
                    .when(fill, |s| s.flex_grow(1.0))
                    .when(item_disabled && !readonly, |s| s.opacity(0.5))
                    .when(tip.is_some(), |s| {
                        let reason = tip.unwrap_or_default();
                        s.tooltip(
                            view()
                                .app_class(crate::ui::theme::TOOLTIP_CLASS)
                                .px_2()
                                .py_1()
                                .rounded(px(5.0))
                                .bg(pal::POPOVER_BG)
                                .border_1()
                                .border_color(pal::control_border())
                                .child(text(reason).text_xs().text_color(pal::TEXT_PRIMARY)),
                        )
                    })
                    .when(!item_disabled, |s| {
                        s.app_class(crate::ui::theme::TAB_ITEM_CLASS)
                            .cursor(Cursor::Pointer)
                            .hover(|h| {
                                h.bg(move || {
                                    if hover() {
                                        pal::HOVER_CLEAR
                                    } else {
                                        pal::HOVER_WHISPER
                                    }
                                })
                            })
                            .active(|a| a.opacity(0.84))
                    })
                    .on_press(move || {
                        if !item_disabled && chosen_sig.get_untracked() != Some(idx) {
                            chosen_sig.set(Some(idx));
                            cb(value.clone());
                        }
                    })
                    .child(
                        text(label)
                            .app_class(crate::ui::theme::TAB_LABEL_CLASS)
                            .text_size(px(12.0))
                            .whitespace_nowrap()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(color),
                    );
                strip = strip.child(button);
            }

            strip.into_element()
        },
        move || {
            let cur = chosen_sig
                .get_untracked()
                .and_then(|i| opts_fb.get(i))
                .map(|o| o["value"].clone())
                .unwrap_or_else(|| initial_cur.clone());
            let cb = Rc::clone(&on_sel_fb);
            let opts_pick = Rc::clone(&opts_fb);
            choice_fallback_dropdown(
                &cur,
                &opts_fb,
                &placeholder_owned,
                0.0,
                readonly,
                move |v| {
                    let next_idx = opts_pick
                        .iter()
                        .position(|opt| values_loose_eq(&opt["value"], &v));
                    chosen_sig.set(next_idx);
                    cb(v);
                },
            )
        },
    )
}

pub fn binary_choice_select_reactive(
    current: impl Fn() -> Value + Clone + 'static,
    options: &[Value],
    max_width: f32,
    readonly: impl Fn() -> bool + Clone + 'static,
    on_select: impl Fn(Value) + Clone + 'static,
) -> AnyElement {
    let opts = filter_selectable_options(options);
    binary_choice_select_reactive_filtered(current, &opts, max_width, readonly, on_select)
}

fn binary_choice_select_reactive_filtered(
    current: impl Fn() -> Value + Clone + 'static,
    opts: &[Value],
    max_width: f32,
    readonly: impl Fn() -> bool + Clone + 'static,
    on_select: impl Fn(Value) + Clone + 'static,
) -> AnyElement {
    let vals: Rc<Vec<Value>> = Rc::new(opts.iter().map(|o| o["value"].clone()).collect());
    let cur_fn = current.clone();
    let vals_idx = Rc::clone(&vals);
    let chosen = computed(move || {
        let cur = cur_fn();
        vals_idx.iter().position(|v| values_loose_eq(v, &cur))
    });
    let fill = !(max_width > 0.0 && max_width.is_finite());
    let (pad, min_seg) = if fill {
        (4.0, 28.0)
    } else {
        binary_choice_layout(opts, max_width).unwrap_or((10.0, 36.0))
    };
    let min_fill_w = binary_choice_width(opts, pad, min_seg);
    let opts_rc = Rc::new(opts.to_vec());

    let opts_strip = Rc::clone(&opts_rc);
    let ro_strip = readonly.clone();
    let on_sel_strip = on_select.clone();
    let opts_fb = Rc::clone(&opts_rc);
    let cur_fb = current;
    let ro_fb = readonly;
    let on_sel_fb = on_select;

    render_choice_strip_shell(
        max_width,
        min_fill_w,
        move || {
            let ro_bg = ro_strip.clone();
            let ro_bd = ro_strip.clone();
            let ro_op = ro_strip.clone();
            let mut strip = tabs()
                .relative()
                .flex()
                .flex_row()
                .items_center()
                .h(px(30.0))
                .when(fill, |s| s.w_full().min_w(px(0.0)).overflow_hidden())
                .when(!fill, |s| s.flex_shrink_0())
                .p(px(2.0))
                .gap(px(1.0))
                .rounded(px(8.0))
                .bg(move || {
                    if ro_bg() {
                        pal::MUTED_BG
                    } else {
                        pal::card_subtle()
                    }
                })
                .border_1()
                .border_color(move || {
                    if ro_bd() {
                        pal::BORDER
                    } else {
                        pal::FIELD_BORDER
                    }
                })
                .opacity(move || if ro_op() { 0.65_f32 } else { 1.0_f32 })
                .indicator_class(crate::ui::theme::TAB_CHOICE_INDICATOR_CLASS)
                .indicator_style(move |s| {
                    s.bg(pal::brand_soft())
                        .border_1()
                        .border_color(pal::brand_border())
                        .rounded(px(6.0))
                });

            for (idx, opt) in opts_strip.iter().enumerate() {
                let label = opt["label"].as_str().unwrap_or("-").to_owned();
                let value = opt["value"].clone();
                let opt_disabled = opt["disabled"].as_bool() == Some(true);
                let tip = if opt_disabled {
                    opt["disabledReason"]
                        .as_str()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                } else {
                    None
                }
                .or_else(|| {
                    opt["note"]
                        .as_str()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                });
                let ro_dis = ro_strip.clone();
                let ro_op_item = ro_strip.clone();
                let ro_cur = ro_strip.clone();
                let ro_hov = ro_strip.clone();
                let ro_press = ro_strip.clone();
                let selected = move || chosen.get() == Some(idx);
                let check = selected;
                let hover = selected;
                let color = move || {
                    if check() {
                        pal::brand_ink()
                    } else {
                        pal::TEXT_SECONDARY
                    }
                };
                let cb = on_sel_strip.clone();
                let button = tab()
                    .selected(selected)
                    .disabled(move || opt_disabled || ro_dis())
                    .app_class(crate::ui::theme::TAB_ITEM_CLASS)
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .h_full()
                    .min_w(px(min_seg))
                    .px(px(pad))
                    .rounded(px(6.0))
                    .flex_shrink_0()
                    .when(fill, |s| s.flex_grow(1.0))
                    .when(tip.is_some(), |s| {
                        let reason = tip.unwrap_or_default();
                        s.tooltip(
                            view()
                                .app_class(crate::ui::theme::TOOLTIP_CLASS)
                                .px_2()
                                .py_1()
                                .rounded(px(5.0))
                                .bg(pal::POPOVER_BG)
                                .border_1()
                                .border_color(pal::control_border())
                                .child(text(reason).text_xs().text_color(pal::TEXT_PRIMARY)),
                        )
                    })
                    .opacity(move || {
                        if opt_disabled && !ro_op_item() {
                            0.5_f32
                        } else {
                            1.0_f32
                        }
                    })
                    .cursor(move || {
                        if opt_disabled || ro_cur() {
                            Cursor::Default
                        } else {
                            Cursor::Pointer
                        }
                    })
                    .hover(move |h| {
                        h.bg(move || {
                            if opt_disabled || ro_hov() || hover() {
                                pal::HOVER_CLEAR
                            } else {
                                pal::HOVER_WHISPER
                            }
                        })
                    })
                    .active(|a| a.opacity(0.78))
                    .on_press(move || {
                        if !opt_disabled && !ro_press() && chosen.get_untracked() != Some(idx) {
                            cb(value.clone());
                        }
                    })
                    .child(
                        text(label)
                            .app_class(crate::ui::theme::TAB_LABEL_CLASS)
                            .text_size(px(12.0))
                            .whitespace_nowrap()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(color),
                    );
                strip = strip.child(button);
            }

            strip.into_element()
        },
        move || {
            let cur = cur_fb();
            let ro = ro_fb();
            let cb = on_sel_fb.clone();
            choice_fallback_dropdown(&cur, &opts_fb, "-", 0.0, ro, move |v| cb(v))
        },
    )
}

pub fn binary_choice_select(
    current: &Value,
    options: &[Value],
    max_width: f32,
    readonly: bool,
    on_select: impl Fn(Value) + 'static,
) -> AnyElement {
    let opts = filter_selectable_options(options);
    binary_choice_select_filtered(current, &opts, "-", max_width, readonly, on_select)
}

pub fn choice_or_dropdown_select(
    current: &Value,
    options: &[Value],
    placeholder: &str,
    max_width: f32,
    readonly: bool,
    on_select: impl Fn(Value) + 'static,
) -> AnyElement {
    let opts_vec = filter_selectable_options(options);
    if binary_choice_eligible(&opts_vec, max_width) {
        return binary_choice_select_filtered(
            current,
            &opts_vec,
            placeholder,
            max_width,
            readonly,
            on_select,
        );
    }
    choice_fallback_dropdown(
        current,
        options,
        placeholder,
        max_width,
        readonly,
        on_select,
    )
}

pub fn dropdown_select(
    current: &Value,
    options: &[Value],
    placeholder: &str,
    max_width: f32,
    on_select: impl Fn(Value) + 'static,
) -> AnyElement {
    dropdown_with_options(
        current,
        options,
        placeholder,
        max_width,
        true,
        None,
        on_select,
    )
}

pub fn dropdown_select_plain(
    current: &Value,
    options: &[Value],
    placeholder: &str,
    max_width: f32,
    on_select: impl Fn(Value) + 'static,
) -> AnyElement {
    dropdown_with_options(
        current,
        options,
        placeholder,
        max_width,
        true,
        Some(false),
        on_select,
    )
}

pub fn dropdown_select_plain_with_commit(
    current: &Value,
    options: &[Value],
    placeholder: &str,
    max_width: f32,
    optimistic: bool,
    on_select: impl Fn(Value) + 'static,
) -> AnyElement {
    dropdown_with_options(
        current,
        options,
        placeholder,
        max_width,
        optimistic,
        Some(false),
        on_select,
    )
}

pub fn dropdown_with_commit(
    current: &Value,
    options: &[Value],
    placeholder: &str,
    max_width: f32,
    optimistic: bool,
    on_select: impl Fn(Value) + 'static,
) -> AnyElement {
    dropdown_with_options(
        current,
        options,
        placeholder,
        max_width,
        optimistic,
        None,
        on_select,
    )
}

fn dropdown_with_options(
    current: &Value,
    options: &[Value],
    placeholder: &str,
    max_width: f32,
    optimistic: bool,
    searchable_override: Option<bool>,
    on_select: impl Fn(Value) + 'static,
) -> AnyElement {
    let is_open = signal(false);
    let opts_vec = filter_selectable_options(options);

    let mut select_items: Vec<SelectItem> = Vec::with_capacity(opts_vec.len());
    let mut key_to_val: Vec<(String, Value, String, String)> = Vec::with_capacity(opts_vec.len());
    let mut selected_key: Option<SharedString> = None;

    for (idx, opt) in opts_vec.iter().enumerate() {
        let key = format!("opt_{idx}");
        let lbl = opt["label"].as_str().unwrap_or("-").to_owned();
        let note = opt["note"].as_str().unwrap_or("").to_owned();
        let is_disabled = opt["disabled"].as_bool() == Some(true);
        let mut item = SelectItem::new(key.clone(), lbl.clone()).disabled(is_disabled);
        if let Some(grp) = opt["group"].as_str().filter(|g| !g.trim().is_empty()) {
            item = item.group(grp.to_owned());
        }
        if selected_key.is_none() && values_loose_eq(&opt["value"], current) {
            selected_key = Some(SharedString::from(key.clone()));
        }
        select_items.push(item);
        key_to_val.push((key, opt["value"].clone(), lbl, note));
    }

    let fallback_label = match current {
        Value::String(s)
            if !s.is_empty() && !matches!(s.as_str(), "unselected" | "unconfirmed") =>
        {
            Some(s.clone())
        }
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    };
    let ph_owned = placeholder.to_owned();

    let chosen_sig = signal(selected_key);
    let searchable = searchable_override.unwrap_or(select_items.len() > 7);
    let hide_trigger_note = opts_vec
        .first()
        .is_some_and(|v| v["hideNoteInTrigger"] == true);
    let meta_rc: Rc<Vec<(String, Value, String, String)>> = Rc::new(key_to_val);
    let meta_for_trig = Rc::clone(&meta_rc);
    let meta_for_item = Rc::clone(&meta_rc);
    let meta_for_chg = Rc::clone(&meta_rc);
    let on_sel = Rc::new(on_select);
    let pending_commit: Rc<std::cell::RefCell<Option<SharedString>>> =
        Rc::new(std::cell::RefCell::new(None));
    let pending_for_open = Rc::clone(&pending_commit);
    let pending_for_choose = Rc::clone(&pending_commit);

    let has_max_w = max_width > 0.0 && max_width.is_finite();

    let trigger = view()
        .app_class("group shadow-2xs active:scale-[0.99] transition-colors duration-100 ease-out")
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .w_full()
        .min_w(px(0.0))
        .overflow_hidden()
        .when(has_max_w, |s| s.max_w(px(max_width)))
        .h(px(30.0))
        .px_2p5()
        .gap_2()
        .rounded(px(7.5))
        .cursor(Cursor::Pointer)
        .bg(pal::field_bg())
        .border_1()
        .border_color(move || {
            if is_open.get() {
                pal::brand_ink()
            } else {
                pal::FIELD_BORDER
            }
        })
        .hover(|h| h.border_color(pal::brand_border()).bg(pal::CARD_HOVER_BG))
        .child(dynamic(move || {
            if let Some(ck) = chosen_sig.get()
                && let Some((_, _, label, note)) = meta_for_trig
                    .iter()
                    .find(|(key, _, _, _)| key == ck.as_str())
            {
                return option_caption(
                    label.clone().into(),
                    if hide_trigger_note { "" } else { note },
                    FontWeight::MEDIUM,
                    false,
                );
            }
            option_caption(
                fallback_label.as_ref().unwrap_or(&ph_owned).clone().into(),
                "",
                FontWeight::MEDIUM,
                fallback_label.is_none(),
            )
        }))
        .child(
            view()
                .flex_shrink_0()
                .app_class("transition-transform ease-spring-[520,34]")
                .rotate(move || if is_open.get() { deg(180.0) } else { deg(0.0) })
                .child(icon_svg("chevron-down", 13.0).text_color(pal::TEXT_MUTED)),
        );

    let choose = move |key: SharedString| {
        if chosen_sig.get_untracked().as_ref() == Some(&key) {
            return;
        }
        if !optimistic && pending_for_choose.borrow().as_ref() == Some(&key) {
            return;
        }
        if let Some((_, value, _, _)) = meta_for_chg.iter().find(|(k, _, _, _)| k == key.as_str()) {
            if optimistic {
                chosen_sig.set(Some(key));
            } else {
                *pending_for_choose.borrow_mut() = Some(key);
            }
            on_sel(value.clone());
        }
    };
    if searchable {
        let trigger_w = signal(0.0_f32);
        let query = signal(String::new());
        effect(move || {
            if !is_open.get() && !query.get_untracked().is_empty() {
                query.set(String::new());
            }
        });
        return super::search::search_menu_sized(
            trigger
                .on_layout(
                    move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                        let w = b.size.width.0;
                        if (w - trigger_w.get_untracked()).abs() >= 0.5 {
                            trigger_w.set(w);
                        }
                    },
                )
                .focusable(true)
                .role(AccessibilityRole::Button)
                .into_element(),
            query,
            is_open,
            "搜索选项...".into(),
            if hide_trigger_note {
                304.
            } else if has_max_w {
                max_width
            } else {
                240.
            },
            Some(trigger_w),
            hide_trigger_note,
            None,
            move || {
                let selected = chosen_sig.get();
                select_items
                    .iter()
                    .zip(meta_for_item.iter())
                    .map(|(item, (_, _, _, hint))| CommandSearchEntry {
                        id: item.value.to_string(),
                        label: item.title.to_string(),
                        group: item
                            .group
                            .as_ref()
                            .map(ToString::to_string)
                            .unwrap_or_default(),
                        icon: None,
                        hint: hint.clone(),
                        keywords: vec![hint.clone()],
                        disabled: item.disabled,
                        checked: selected.as_ref() == Some(&item.value),
                    })
                    .collect()
            },
            move |id| {
                query.set(String::new());
                choose(id.into());
            },
        );
    }
    select()
        .items(select_items)
        .value(move || chosen_sig.get())
        .cover(false)
        .placement(Placement::Bottom)
        .align(Align::Start)
        .offset(px(4.0))
        .popup_class(crate::ui::theme::POPOVER_CLASS)
        .popup_style(move |s| {
            let base = s
                .flex()
                .flex_col()
                .max_h(px(380.0))
                .p(px(4.0))
                .gap(px(4.0))
                .rounded(px(10.0))
                .bg(pal::POPOVER_BG)
                .border_1()
                .border_color(pal::control_border())
                .overflow_hidden();
            if hide_trigger_note {
                base.min_w(px(304.))
            } else {
                base
            }
        })
        .list_style(|s| s.max_h(px(360.0)))
        .group_style(|s| s.px(px(6.0)).pt(px(6.0)).pb(px(3.0)))
        .item_class(
            "group transition-colors duration-100 ease-out focus:bg-[#E6FAEA] dark:focus:bg-[#0F2B15] selected:bg-[#ECFCF0] dark:selected:bg-[#0D2412]",
        )
        .item_style(|s| {
            s.flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .px(px(6.0))
                .py(px(6.0))
                .gap(px(8.0))
                .rounded(px(6.5))
                .cursor(Cursor::Pointer)
                .text_xs()
                .text_color(pal::TEXT_PRIMARY)
        })
        .empty(empty_state_compact("search", "无匹配选项"))
        .render_group(|g: &SelectGroup| {
            text(g.title.clone())
                .text_size(px(11.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_MUTED)
        })
        .render_item(move |entry: &SelectEntry| {
            let is_sel = chosen_sig
                .get()
                .is_some_and(|ck| ck.as_str() == entry.value.as_str());
            let note = meta_for_item
                .iter()
                .find(|(key, _, _, _)| key == entry.value.as_str())
                .map(|(_, _, _, note)| note.as_str())
                .unwrap_or_default();
            view()
                .flex()
                .flex_row()
                .items_center()
                .w_full()
                .min_w(px(0.))
                .gap_1p5()
                .child(option_caption(
                    entry.title.clone(),
                    note,
                    if is_sel { FontWeight::SEMIBOLD } else { FontWeight::NORMAL },
                    entry.disabled,
                ))
                .child(
                    view()
                        .w(px(15.))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(is_sel, |r| r.child(icon_svg("check", 12.5).text_color(pal::brand_ink()))),
                )
        })
        .trigger(trigger)
        .on_open_change(move |ev: &SelectEvent| {
            if let SelectEvent::OpenChange(next, _) = ev {
                if *next {
                    *pending_for_open.borrow_mut() = None;
                }
                is_open.set(*next);
            }
        })
        .on_change(move |val: &Option<SharedString>| {
            if let Some(id)=val {choose(id.clone());}
        })
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{ApproxTextEngine, Core, MountItem, element::Root};

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct CaptionsProps {}

    #[component]
    fn Captions(_props: CaptionsProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        let opts = (0..8).map(|value| json!({
            "value": value, "label": format!("Item {value}"), "note": "A long version description"
        })).collect::<Vec<_>>();
        view()
            .flex()
            .flex_col()
            .w_full()
            .child(dropdown_select(&json!(2), &opts, "-", 0., |_| {}))
            .child(readonly_dropdown(&json!(2.0), &opts, "-", 0.))
            .child(readonly_dropdown(&json!(22), &opts, "Fallback", 0.))
    }

    #[test]
    fn notes_fit_beside_searchable_and_readonly_selections() {
        for width in [128., 200., 360.] {
            let mut core = Core::new(ApproxTextEngine, Size::new(px(width), px(250.)));
            core.mount_root(&Root::new::<Captions>(CaptionsProps::default));
            let mount = core.commit().unwrap();
            let mut labels = Vec::new();
            let mut notes = Vec::new();
            let mut fallback = false;
            for item in &mount.items {
                let MountItem::Text { id, text, .. } = item else {
                    continue;
                };
                let bounds = core.measure(*id).unwrap();
                let left = bounds.page.x.0;
                let right = left + bounds.frame.size.width.0;
                assert!(
                    left >= 0. && right > left && right <= width - 18.,
                    "{width} {bounds:?}"
                );
                match text.text.as_str() {
                    "Item 2" => labels.push(right),
                    "A long version description" => notes.push(left),
                    "Fallback" => fallback = true,
                    _ => {}
                }
            }
            assert!(fallback);
            assert_eq!((labels.len(), notes.len()), (2, 2));
            assert!(labels.iter().zip(notes).all(|(end, start)| *end < start));
        }
    }

    #[test]
    fn binary_choice_eligibility_handles_notes_placeholders_and_width() {
        let swd_jtag = [
            json!({"value": "swd", "label": "SWD"}),
            json!({"value": "jtag", "label": "JTAG"}),
        ];
        assert!(binary_choice_eligible(&swd_jtag, 150.0));

        let with_notes = [
            json!({"value": "csv", "label": "CSV", "note": "周期同步速度"}),
            json!({"value": "csp", "label": "CSP", "note": "周期同步位置"}),
        ];
        assert!(binary_choice_eligible(&with_notes, 220.0));

        let with_groups = [
            json!({"value": "a", "label": "A", "group": "G1"}),
            json!({"value": "b", "label": "B", "group": "G2"}),
        ];
        assert!(!binary_choice_eligible(&with_groups, 220.0));

        let with_placeholder = filter_selectable_options(&[
            json!({"value": "unselected", "label": "尚未确定"}),
            json!({"value": "coulomb", "label": "库仑 + 黏滞摩擦"}),
        ]);
        assert!(binary_choice_eligible(&with_placeholder, 360.0));

        let four_items = [
            json!({"value": "a", "label": "A"}),
            json!({"value": "b", "label": "B"}),
            json!({"value": "c", "label": "C"}),
            json!({"value": "d", "label": "D"}),
        ];
        assert!(binary_choice_eligible(&four_items, 360.0));

        let five_items = [
            json!({"value": "a", "label": "A"}),
            json!({"value": "b", "label": "B"}),
            json!({"value": "c", "label": "C"}),
            json!({"value": "d", "label": "D"}),
            json!({"value": "e", "label": "E"}),
        ];
        assert!(!binary_choice_eligible(&five_items, 0.0));

        let ntc_models = [
            json!({"value": "B3900_100K", "label": "100kΩ B3900"}),
            json!({"value": "NCP15XV103J03RC", "label": "NCP15XV103J03RC"}),
            json!({"value": "PT5_25E2", "label": "PT5-25E2"}),
            json!({"value": "CA_NTC24C018", "label": "CA-NTC24C018"}),
        ];
        assert!(!binary_choice_eligible(&ntc_models, 0.0));

        let fault_actions = [
            json!({"value": "none", "label": "无动作"}),
            json!({"value": "warning", "label": "仅警告"}),
            json!({"value": "stop", "label": "关断输出"}),
            json!({"value": "brake", "label": "短路制动"}),
        ];
        assert!(binary_choice_eligible(&fault_actions, 240.0));
        assert!(!binary_choice_eligible(&fault_actions, 108.0));

        let narrow_long = [
            json!({"value": "a", "label": "高电平有效"}),
            json!({"value": "b", "label": "低电平有效"}),
        ];
        assert!(!binary_choice_eligible(&narrow_long, 96.0));
        assert!(binary_choice_eligible(&narrow_long, 360.0));

        let severity = [
            json!({"value": "error", "label": "错误"}),
            json!({"value": "warning", "label": "警告"}),
        ];
        assert!(binary_choice_eligible(&severity, 86.0));

        let angle_source = [
            json!({"value": "encoder", "label": "有感"}),
            json!({"value": "flux", "label": "无感"}),
            json!({"value": "forced", "label": "强拖"}),
        ];
        assert!(binary_choice_eligible(&angle_source, 360.0));
        assert!(!binary_choice_eligible(&angle_source, 100.0));
    }

    #[test]
    fn two_option_choice_switches_in_single_click_without_dropdown() {
        use nsh_core::{EventKind, EventPayload, NodeId, PressEvent, ViewKind};
        use std::sync::Mutex;

        static SELECTED: Mutex<Vec<Value>> = Mutex::new(Vec::new());

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct BinaryChoiceProps {}

        #[component]
        fn BinaryChoiceView(_props: BinaryChoiceProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let opts = [
                json!({"value": "swd", "label": "SWD"}),
                json!({"value": "jtag", "label": "JTAG"}),
            ];
            view()
                .flex()
                .flex_col()
                .gap_2()
                .child(choice_or_dropdown_select(
                    &json!("swd"),
                    &opts,
                    "-",
                    160.0,
                    false,
                    move |v| {
                        if let Ok(mut guard) = SELECTED.lock() {
                            guard.push(v);
                        }
                    },
                ))
        }

        if let Ok(mut guard) = SELECTED.lock() {
            guard.clear();
        }

        let mut core = Core::new(ApproxTextEngine, Size::new(px(400.0), px(200.0)));
        core.mount_root(&Root::new::<BinaryChoiceView>(BinaryChoiceProps::default));
        let mount = core.commit().unwrap();
        let texts: Vec<&str> = mount
            .items
            .iter()
            .filter_map(|item| match item {
                MountItem::Text { text, .. } => Some(text.text.as_str()),
                _ => None,
            })
            .collect();
        assert!(texts.contains(&"SWD"));
        assert!(texts.contains(&"JTAG"));

        let pressables: Vec<NodeId> = mount
            .items
            .iter()
            .filter_map(|item| match item {
                MountItem::Create {
                    id,
                    kind: ViewKind::View,
                    ..
                } if core.listens(*id, EventKind::Press) => Some(*id),
                _ => None,
            })
            .collect();
        assert_eq!(pressables.len(), 2);

        assert!(core.component_event(
            pressables[0],
            EventKind::Press,
            &EventPayload::Press(PressEvent::default()),
        ));
        assert!(SELECTED.lock().unwrap().is_empty());

        assert!(core.component_event(
            pressables[1],
            EventKind::Press,
            &EventPayload::Press(PressEvent::default()),
        ));
        assert_eq!(SELECTED.lock().unwrap().as_slice(), &[json!("jtag")]);
    }

    #[test]
    fn trigger_label_keeps_full_width_beside_long_note() {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct PresetTriggerProps {}

        #[component]
        fn PresetTrigger(_props: PresetTriggerProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let opts = [json!({
                "value": "neo_75h_kw",
                "label": "NEO_75H_KW",
                "note": "STM32H745 · 48V · DRV8353 · 75A"
            })];
            view().w(px(220.0)).child(dropdown_select(
                &json!("neo_75h_kw"),
                &opts,
                "-",
                220.0,
                |_| {},
            ))
        }

        let mut core = Core::new(ApproxTextEngine, Size::new(px(220.0), px(80.0)));
        core.mount_root(&Root::new::<PresetTrigger>(PresetTriggerProps::default));
        let mount = core.commit().unwrap();
        let mut label_w = None;
        let mut note_bounds = None;
        let mut note_align = None;
        for item in &mount.items {
            let MountItem::Text { id, text, .. } = item else {
                continue;
            };
            let bounds = core.measure(*id).unwrap();
            match text.text.as_str() {
                "NEO_75H_KW" => label_w = Some(bounds.frame.size.width.0),
                "STM32H745 · 48V · DRV8353 · 75A" => {
                    note_bounds = Some(bounds);
                    note_align = Some(text.align);
                }
                _ => {}
            }
        }
        let label_w = label_w.expect("label measured");
        let note_bounds = note_bounds.expect("note measured");
        assert!(label_w >= 65.0, "label width too small: {label_w}");
        assert!(
            note_bounds.frame.size.width.0 > 0.0,
            "note should use remaining width"
        );
        assert_eq!(note_align, Some(nsh_core::TextAlign::Right));
    }

    #[test]
    fn plain_dropdown_omits_search_input_even_with_many_options() {
        use nsh_core::{EventKind, EventPayload, PressEvent, ViewKind};

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct PlainDropdownProps {}

        #[component]
        fn PlainDropdown(_props: PlainDropdownProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let opts = (0..10)
                .map(|v| json!({"value": v, "label": format!("Mode {v}"), "note": "模式"}))
                .collect::<Vec<_>>();
            view().w(px(260.0)).child(dropdown_select_plain_with_commit(
                &json!(1),
                &opts,
                "选择控制模式",
                0.0,
                false,
                |_| {},
            ))
        }

        let mut core = Core::new(ApproxTextEngine, Size::new(px(320.0), px(420.0)));
        core.mount_root(&Root::new::<PlainDropdown>(PlainDropdownProps::default));
        let mount = core.commit().unwrap();
        let trigger = mount
            .items
            .iter()
            .find_map(|item| match item {
                MountItem::Create {
                    id,
                    kind: ViewKind::View,
                    ..
                } if core.listens(*id, EventKind::Press) => Some(*id),
                _ => None,
            })
            .expect("dropdown trigger");
        core.component_event(
            trigger,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default()),
        );
        let opened = core.commit().unwrap();
        let has_input = opened.items.iter().any(|item| {
            matches!(
                item,
                MountItem::Create {
                    kind: ViewKind::Input,
                    ..
                }
            )
        });
        assert!(!has_input, "plain dropdown must not render a search input");
    }

    #[test]
    fn dropdown_popup_aligns_with_trigger_width_when_notes_are_shown_inline() {
        use nsh_core::{EventKind, EventPayload, PressEvent, ViewKind};

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct AlignedDropdownProps {}

        #[component]
        fn AlignedDropdown(_props: AlignedDropdownProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let opts = [
                json!({"value": "current", "label": "本机已安装", "note": "当前"}),
                json!({"value": "0.0.1", "label": "0.0.1", "note": "在线"}),
                json!({"value": "2.8.9", "label": "2.8.9", "note": "已安装"}),
            ];
            view().w(px(180.0)).child(dropdown_select(
                &json!("current"),
                &opts,
                "选择版本",
                180.0,
                |_| {},
            ))
        }

        let mut core = Core::new(ApproxTextEngine, Size::new(px(400.0), px(320.0)));
        core.set_environment(nsh_core::element::Environment {
            os: nsh_core::platform::Os::Windows,
            idiom: nsh_core::platform::Idiom::Desktop,
            ..Default::default()
        });
        core.mount_root(&Root::new::<AlignedDropdown>(AlignedDropdownProps::default));
        let mount = core.commit().unwrap();
        let drain_events = |core: &mut Core<ApproxTextEngine>| {
            let mut events = Vec::new();
            core.take_events(&mut events);
            for ev in events {
                if let nsh_core::element::JsEvent::Event(id, kind, payload) = ev {
                    core.component_event(id, kind, &payload);
                }
            }
        };
        drain_events(&mut core);
        let _ = core.commit();
        let trigger = mount
            .items
            .iter()
            .find_map(|item| match item {
                MountItem::Create {
                    id,
                    kind: ViewKind::View,
                    ..
                } if core.listens(*id, EventKind::Press) => Some(*id),
                _ => None,
            })
            .expect("dropdown trigger");
        let trigger_bounds = core.measure(trigger).unwrap();
        let trigger_right = trigger_bounds.page.x.0 + trigger_bounds.frame.size.width.0;
        core.component_event(
            trigger,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default()),
        );
        let mut opened_items = Vec::new();
        for _ in 0..4 {
            if let Some(batch) = core.commit() {
                opened_items.extend(batch.items);
            }
            drain_events(&mut core);
        }
        let mut saw_label = false;
        let mut saw_note = false;
        for item in &opened_items {
            if let MountItem::Text { id, text, .. } = item {
                let bounds = core.measure(*id).unwrap();
                let right = bounds.page.x.0 + bounds.frame.size.width.0;
                if text.text.as_str() == "2.8.9" {
                    saw_label = true;
                    assert!(
                        right <= trigger_right + 1.0,
                        "label right {right} > {trigger_right}"
                    );
                } else if text.text.as_str() == "已安装" {
                    saw_note = true;
                    assert!(
                        right <= trigger_right + 1.0,
                        "note right {right} > {trigger_right}"
                    );
                }
            }
        }
        assert!(saw_label && saw_note);
        let popup_w = opened_items
            .iter()
            .filter_map(|item| match item {
                MountItem::Create {
                    id,
                    kind: ViewKind::View,
                    ..
                } => core
                    .measure(*id)
                    .map(|b| b.frame.size.width.0)
                    .filter(|w| *w < 399.0),
                _ => None,
            })
            .fold(0.0_f32, f32::max);
        assert!(
            (popup_w - trigger_bounds.frame.size.width.0).abs() <= 1.0,
            "popup width {popup_w} did not align with trigger width {}",
            trigger_bounds.frame.size.width.0
        );
    }

    #[test]
    fn full_width_choice_strip_fills_container_and_falls_back_to_dropdown_when_narrow() {
        use nsh_core::ViewKind;

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct FillChoiceProps {}

        #[component]
        fn FillChoice(_props: FillChoiceProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let opts = [
                json!({"value": 0, "label": "关闭"}),
                json!({"value": 1, "label": "残余力矩记忆"}),
                json!({"value": 2, "label": "动态滞回"}),
            ];
            view()
                .flex()
                .flex_col()
                .w_full()
                .child(binary_choice_select_reactive(
                    || json!(0),
                    &opts,
                    0.0,
                    || false,
                    |_| {},
                ))
        }

        let drain = |core: &mut Core<ApproxTextEngine>| -> Vec<MountItem> {
            let mut items = Vec::new();
            for _ in 0..4 {
                let mut events = Vec::new();
                core.take_events(&mut events);
                if events.is_empty() {
                    break;
                }
                for ev in events {
                    if let nsh_core::element::JsEvent::Event(id, kind, payload) = ev {
                        core.component_event(id, kind, &payload);
                    }
                }
                if let Some(batch) = core.commit() {
                    items.extend(batch.items);
                }
            }
            items
        };

        let mut wide = Core::new(ApproxTextEngine, Size::new(px(204.0), px(80.0)));
        wide.mount_root(&Root::new::<FillChoice>(FillChoiceProps::default));
        let mount = wide.commit().unwrap();
        let updates = drain(&mut wide);
        let all_wide: Vec<&MountItem> = mount.items.iter().chain(updates.iter()).collect();
        assert!(
            all_wide.iter().any(|item| matches!(
                item,
                MountItem::Text { text, .. } if text.text.as_str() == "动态滞回"
            )),
            "expected segmented options at 204px"
        );
        let strip_w = all_wide
            .iter()
            .filter_map(|item| match item {
                MountItem::Create {
                    id,
                    kind: ViewKind::View,
                    ..
                } => wide
                    .measure(*id)
                    .filter(|b| (b.frame.size.height.0 - 30.0).abs() <= 0.5)
                    .map(|b| b.frame.size.width.0),
                _ => None,
            })
            .fold(0.0_f32, f32::max);
        assert!(
            (strip_w - 204.0).abs() <= 1.0,
            "expected segmented strip to fill 204px, got {strip_w}"
        );

        let mut narrow = Core::new(ApproxTextEngine, Size::new(px(150.0), px(80.0)));
        narrow.mount_root(&Root::new::<FillChoice>(FillChoiceProps::default));
        let _ = narrow.commit().unwrap();
        let fallback = drain(&mut narrow);
        assert!(
            fallback.iter().any(|item| matches!(
                item,
                MountItem::ViewProps { props, .. }
                    if props.accessibility.role == AccessibilityRole::Combobox
            )),
            "expected dropdown fallback at 150px"
        );
    }

    #[test]
    fn non_optimistic_plain_dropdown_keeps_confirmed_value_on_rejected_switch() {
        use nsh_core::{EventKind, EventPayload, NodeId, PressEvent, ViewKind};
        use std::sync::Mutex;

        static REQUESTED: Mutex<Vec<Value>> = Mutex::new(Vec::new());
        static ACCEPT: Mutex<bool> = Mutex::new(false);

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct ModeSwitchProps {}

        #[component]
        fn ModeSwitch(_props: ModeSwitchProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let mode = signal(json!(9));
            let opts = vec![
                json!({"value": 1, "label": "PP", "note": "轮廓位置"}),
                json!({"value": 9, "label": "CSV", "note": "周期同步速度"}),
            ];
            view().w(px(260.0)).child(dynamic(move || {
                let cur = mode.get();
                let opts = opts.clone();
                dropdown_select_plain_with_commit(
                    &cur,
                    &opts,
                    "选择控制模式",
                    0.0,
                    false,
                    move |v| {
                        REQUESTED.lock().unwrap().push(v.clone());
                        if *ACCEPT.lock().unwrap() {
                            mode.set(v);
                        }
                    },
                )
            }))
        }

        REQUESTED.lock().unwrap().clear();
        *ACCEPT.lock().unwrap() = false;

        let mut core = Core::new(ApproxTextEngine, Size::new(px(360.0), px(360.0)));
        core.set_environment(nsh_core::element::Environment {
            os: nsh_core::platform::Os::Windows,
            idiom: nsh_core::platform::Idiom::Desktop,
            ..Default::default()
        });
        core.mount_root(&Root::new::<ModeSwitch>(ModeSwitchProps::default));
        let step = |core: &mut Core<ApproxTextEngine>| -> Vec<MountItem> {
            let mut items = Vec::new();
            for _ in 0..4 {
                if let Some(batch) = core.commit() {
                    items.extend(batch.items);
                }
                let mut events = Vec::new();
                core.take_events(&mut events);
                if events.is_empty() {
                    break;
                }
                for ev in events {
                    if let nsh_core::element::JsEvent::Event(id, kind, payload) = ev {
                        core.component_event(id, kind, &payload);
                    }
                }
            }
            items
        };
        let mount_items = step(&mut core);
        let has_text = |items: &[MountItem], wanted: &str| {
            items.iter().any(
                |item| matches!(item, MountItem::Text { text, .. } if text.text.as_str() == wanted),
            )
        };
        assert!(has_text(&mount_items, "CSV") && has_text(&mount_items, "周期同步速度"));
        assert!(!has_text(&mount_items, "PP"));
        let initial_csv_id = mount_items
            .iter()
            .find_map(|item| match item {
                MountItem::Text { id, text, .. } if text.text.as_str() == "CSV" => Some(*id),
                _ => None,
            })
            .expect("initial CSV trigger text");

        let trigger = mount_items
            .iter()
            .find_map(|item| match item {
                MountItem::Create {
                    id,
                    kind: ViewKind::View,
                    ..
                } if core.listens(*id, EventKind::Press) => Some(*id),
                _ => None,
            })
            .expect("dropdown trigger");

        let click_pp = |core: &mut Core<ApproxTextEngine>, trigger: NodeId| -> Vec<MountItem> {
            core.component_event(
                trigger,
                EventKind::Press,
                &EventPayload::Press(PressEvent::default()),
            );
            let opened = step(core);
            let mut options: Vec<(NodeId, String)> = Vec::new();
            for item in &opened {
                if let MountItem::ViewProps { id, props } = item
                    && props.accessibility.role == AccessibilityRole::Option
                    && core.listens(*id, EventKind::Press)
                {
                    let lbl = props
                        .accessibility
                        .label
                        .as_deref()
                        .unwrap_or_default()
                        .to_owned();
                    options.push((*id, lbl));
                } else if let MountItem::AccessibilityLabel { id, label } = item
                    && let Some(entry) = options.iter_mut().find(|(oid, _)| oid == id)
                {
                    entry.1 = label.as_deref().unwrap_or_default().to_owned();
                }
            }
            let pp_row = options
                .iter()
                .find_map(|(id, lbl)| (lbl == "PP").then_some(*id))
                .unwrap_or_else(|| panic!("PP option row not found in {options:?}"));
            core.component_event(
                pp_row,
                EventKind::Press,
                &EventPayload::Press(PressEvent::default()),
            );
            step(core)
        };

        let rejected_items = click_pp(&mut core, trigger);
        assert_eq!(*REQUESTED.lock().unwrap(), vec![json!(1)]);
        assert!(
            !has_text(&rejected_items, "PP"),
            "rejected switch must not render PP in trigger"
        );
        assert!(
            core.measure(initial_csv_id).is_some(),
            "rejected switch must keep initial CSV trigger text mounted"
        );

        *ACCEPT.lock().unwrap() = true;
        let accepted_items = click_pp(&mut core, trigger);
        assert_eq!(*REQUESTED.lock().unwrap(), vec![json!(1), json!(1)]);
        assert!(
            has_text(&accepted_items, "PP") && has_text(&accepted_items, "轮廓位置"),
            "confirmed switch must update trigger to PP"
        );
    }

    #[test]
    fn long_device_label_with_note_truncates_inside_trigger_without_overflowing() {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct OnlineDeviceProps {}

        #[component]
        fn OnlineDeviceTrigger(_props: OnlineDeviceProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let opts = [json!({
                "value": "192.168.137.75",
                "label": "192.168.137.75 · FSA v3 · FSA (MCU 3.106.227.224)",
                "note": "MCU 3.106.227.224"
            })];
            view()
                .flex()
                .flex_row()
                .w(px(340.0))
                .gap_2()
                .child(view().flex_1().min_w(px(0.0)).child(dropdown_select(
                    &json!("192.168.137.75"),
                    &opts,
                    "-",
                    0.0,
                    |_| {},
                )))
                .child(view().w(px(72.0)).flex_shrink_0().child(text("扫描")))
        }

        let mut core = Core::new(ApproxTextEngine, Size::new(px(340.0), px(80.0)));
        core.mount_root(&Root::new::<OnlineDeviceTrigger>(
            OnlineDeviceProps::default,
        ));
        let mount = core.commit().unwrap();
        let mut scan_left = None;
        let mut label_right = None;
        for item in &mount.items {
            let MountItem::Text { id, text, .. } = item else {
                continue;
            };
            let b = core.measure(*id).unwrap();
            if text.text.as_str() == "扫描" {
                scan_left = Some(b.page.x.0);
            } else if text.text.as_str().starts_with("192.168.137.75") {
                label_right = Some(b.page.x.0 + b.frame.size.width.0);
            }
        }
        let scan_left = scan_left.expect("scan button text");
        let label_right = label_right.expect("device label text");
        assert!(
            label_right <= scan_left - 24.0,
            "device label overflowed trigger box: label_right={label_right}, scan_left={scan_left}"
        );
    }
}
