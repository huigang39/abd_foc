use super::*;

pub fn dropdown_select(
    current: &Value,
    options: &[Value],
    placeholder: &str,
    max_width: f32,
    on_select: impl Fn(Value) + 'static,
) -> AnyElement {
    let is_open = signal(false);
    let opts_vec: Vec<Value> = options
        .iter()
        .filter(|o| {
            !matches!(o["value"].as_str(), Some("unselected" | "unconfirmed"))
                && !matches!(
                    o["label"].as_str(),
                    Some("尚未确定" | "待确定" | "尚未确认" | "未确认" | "未选择")
                )
        })
        .cloned()
        .collect();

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

    let fallback_label = current
        .as_str()
        .filter(|s| !s.is_empty() && !matches!(*s, "unselected" | "unconfirmed"))
        .map(str::to_owned);
    let ph_owned = placeholder.to_owned();

    let chosen_sig = signal(selected_key);
    let searchable = select_items.len() > 7;
    let meta_rc: Rc<Vec<(String, Value, String, String)>> = Rc::new(key_to_val);
    let meta_for_trig = Rc::clone(&meta_rc);
    let meta_for_color = Rc::clone(&meta_rc);
    let fb_for_color = fallback_label.clone();
    let meta_for_item = Rc::clone(&meta_rc);
    let meta_for_chg = Rc::clone(&meta_rc);
    let on_sel = Rc::new(on_select);

    let has_max_w = max_width > 0.0 && max_width.is_finite();

    let trigger = view()
        .app_class("shadow-2xs transition duration-150 ease-out active:scale-[0.99]")
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .w_full()
        .when(has_max_w, |s| s.max_w(px(max_width)))
        .h(px(30.0))
        .px_2p5()
        .gap_2()
        .rounded(px(7.5))
        .cursor(Cursor::Pointer)
        .bg(pal::FIELD_BG)
        .border_1()
        .border_color(move || {
            if is_open.get() {
                pal::BRAND_INK
            } else {
                pal::FIELD_BORDER
            }
        })
        .hover(|h| h.border_color(pal::BORDER_STRONG))
        .child(
            text(move || {
                if let Some(ck) = chosen_sig.get()
                    && let Some((_, _, lbl, _)) =
                        meta_for_trig.iter().find(|(k, _, _, _)| k == ck.as_str())
                {
                    return lbl.clone();
                }
                fallback_label.clone().unwrap_or_else(|| ph_owned.clone())
            })
            .flex_1()
            .min_w(px(0.0))
            .truncate()
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(move || {
                let has_val = chosen_sig
                    .get()
                    .is_some_and(|ck| meta_for_color.iter().any(|(k, _, _, _)| k == ck.as_str()))
                    || fb_for_color.is_some();
                if has_val {
                    pal::TEXT_PRIMARY
                } else {
                    pal::TEXT_FAINT
                }
            }),
        )
        .child(
            view()
                .app_class("transition-transform duration-150 ease-out")
                .rotate(move || if is_open.get() { deg(180.0) } else { deg(0.0) })
                .child(icon_svg("chevron-down", 13.0).text_color(pal::TEXT_MUTED)),
        );

    let choose = move |key: SharedString| {
        if let Some((_, value, _, _)) = meta_for_chg.iter().find(|(k, _, _, _)| k == key.as_str()) {
            chosen_sig.set(Some(key));
            on_sel(value.clone());
        }
    };
    if searchable {
        let query = signal(String::new());
        effect(move || {
            if !is_open.get() && !query.get_untracked().is_empty() {
                query.set(String::new());
            }
        });
        return super::search::search_menu(
            trigger
                .focusable(true)
                .role(AccessibilityRole::Button)
                .into_element(),
            query,
            is_open,
            "搜索选项…".into(),
            if has_max_w { max_width } else { 296. },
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
        .popup_class(
            "shadow-xl transition duration-150 ease-out starting:opacity-0 starting:scale-95",
        )
        .popup_style(|s| {
            s.flex()
                .flex_col()
                .min_w(px(148.0))
                .max_h(px(320.0))
                .p(px(5.0))
                .gap(px(4.0))
                .rounded(px(10.0))
                .bg(pal::POPOVER_BG)
                .border_1()
                .border_color(pal::CONTROL_BORDER)
                .overflow_hidden()
        })
        .list_style(|s| s.max_h(px(264.0)))
        .group_style(|s| s.px(px(8.0)).pt(px(6.0)).pb(px(3.0)))
        .item_class(
            "group transition-colors duration-100 ease-out focus:bg-[#E4F2C3] dark:focus:bg-[#27321E] selected:bg-[#EBF5D0] dark:selected:bg-[#232D1B]",
        )
        .item_style(|s| {
            s.flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .px(px(9.0))
                .py(px(6.0))
                .gap(px(8.0))
                .rounded(px(6.5))
                .cursor(Cursor::Pointer)
                .text_xs()
                .text_color(pal::TEXT_PRIMARY)
        })
        .empty(
            view()
                .py_3()
                .flex()
                .items_center()
                .justify_center()
                .child(text("无匹配选项").text_xs().text_color(pal::TEXT_FAINT)),
        )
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
                .find(|(k, _, _, _)| k == entry.value.as_str())
                .map(|(_, _, _, n)| n.clone())
                .unwrap_or_default();
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .min_w(px(0.0))
                .gap_2()
                .child(
                    text(entry.title.clone())
                        .flex_1()
                        .min_w(px(0.0))
                        .truncate()
                        .text_xs()
                        .font_weight(if is_sel {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if entry.disabled {
                            pal::TEXT_FAINT
                        } else {
                            pal::TEXT_PRIMARY
                        }),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .flex_shrink_0()
                        .gap_1p5()
                        .when(!note.is_empty(), |r| {
                            r.child(
                                text(note)
                                    .text_size(px(11.0))
                                    .text_color(pal::TEXT_FAINT),
                            )
                        })
                        .child(
                            view()
                                .w(px(15.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .when(is_sel, |r| {
                                    r.child(icon_svg("check", 12.5).text_color(pal::BRAND_INK))
                                }),
                        ),
                )
        })
        .trigger(trigger)
        .on_open_change(move |ev: &SelectEvent| {
            if let SelectEvent::OpenChange(next, _) = ev {
                is_open.set(*next);
            }
        })
        .on_change(move |val: &Option<SharedString>| {
            if let Some(id)=val {choose(id.clone());}
        })
        .into_element()
}
