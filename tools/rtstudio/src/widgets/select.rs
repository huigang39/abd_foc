use super::*;

fn option_caption(label: SharedString, note: &str, weight: FontWeight, muted: bool) -> AnyElement {
    let note = note.trim();
    view()
        .flex()
        .flex_row()
        .items_center()
        .flex_1()
        .min_w(px(0.))
        .gap_2()
        .child(
            text(label)
                .flex_1()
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
        .when(!note.is_empty(), |row| {
            row.child(
                text(note.to_owned())
                    .max_w(relative(0.6))
                    .min_w(px(0.))
                    .truncate()
                    .text_size(px(11.))
                    .text_color(pal::TEXT_FAINT),
            )
        })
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
        .child(icon_svg("chevron-down", 13.).text_color(pal::TEXT_FAINT))
        .into_element()
}

pub fn dropdown_select(
    current: &Value,
    options: &[Value],
    placeholder: &str,
    max_width: f32,
    on_select: impl Fn(Value) + 'static,
) -> AnyElement {
    dropdown_with_commit(current, options, placeholder, max_width, true, on_select)
}

/// An asynchronous operation like opening a project must succeed before its label changes.
pub(crate) fn dropdown_with_commit(
    current: &Value,
    options: &[Value],
    placeholder: &str,
    max_width: f32,
    optimistic: bool,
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
    let hide_trigger_note = opts_vec.first().is_some_and(|v| v["hideNoteInTrigger"] == true);
    let meta_rc: Rc<Vec<(String, Value, String, String)>> = Rc::new(key_to_val);
    let meta_for_trig = Rc::clone(&meta_rc);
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
        .bg(pal::field_bg())
        .border_1()
        .border_color(move || {
            if is_open.get() {
                pal::brand_ink()
            } else {
                pal::FIELD_BORDER
            }
        })
        .hover(|h| h.border_color(pal::BORDER_STRONG))
        .child(dynamic(move || {
            if let Some(ck) = chosen_sig.get()
                && let Some((_, _, label, note)) = meta_for_trig
                    .iter()
                    .find(|(key, _, _, _)| key == ck.as_str())
            {
                return option_caption(label.clone().into(), if hide_trigger_note { "" } else { note }, FontWeight::MEDIUM, false);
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
                .app_class("transition-transform duration-150 ease-out")
                .rotate(move || if is_open.get() { deg(180.0) } else { deg(0.0) })
                .child(icon_svg("chevron-down", 13.0).text_color(pal::TEXT_MUTED)),
        );

    let choose = move |key: SharedString| {
        if let Some((_, value, _, _)) = meta_for_chg.iter().find(|(k, _, _, _)| k == key.as_str()) {
            if optimistic {
                chosen_sig.set(Some(key));
            }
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
            if hide_trigger_note { 304. } else if has_max_w { max_width } else { 296. },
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
                .min_w(px(if hide_trigger_note { 304. } else { 148. }))
                .max_h(px(320.0))
                .p(px(5.0))
                .gap(px(4.0))
                .rounded(px(10.0))
                .bg(pal::POPOVER_BG)
                .border_1()
                .border_color(pal::control_border())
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
}
