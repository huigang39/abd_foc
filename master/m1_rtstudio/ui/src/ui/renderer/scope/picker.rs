use super::*;
pub(super) fn channel_picker(
    ctx: &StudioCtx,
    panel_id: &str,
    controls: ChannelControls,
    group_channels: Option<&ScopeGroupChannels>,
    defs: Vec<Value>,
    vis: Vec<String>,
) -> AnyElement {
    channel_picker_inner(
        ctx.clone(),
        panel_id.to_owned(),
        controls,
        group_channels.cloned(),
        defs,
        vis,
        false,
    )
}

pub(super) fn channel_picker_compact(
    ctx: &StudioCtx,
    panel_id: &str,
    controls: ChannelControls,
) -> AnyElement {
    let local_controls = ChannelControls {
        add_ch_pop_open: signal(false),
        add_ch_query: signal(String::new()),
        ..controls
    };
    let c = ctx.clone();
    let pid = panel_id.to_owned();
    dynamic(move || {
        let defs = local_controls.channel_defs_memo.get();
        let vis = local_controls.visible_channels.get();
        channel_picker_inner(
            c.clone(),
            pid.clone(),
            local_controls,
            None,
            defs,
            vis,
            true,
        )
    })
    .into_element()
}

fn channel_picker_inner(
    ctx: StudioCtx,
    panel_id: String,
    controls: ChannelControls,
    group_channels: Option<ScopeGroupChannels>,
    defs: Vec<Value>,
    vis: Vec<String>,
    compact: bool,
) -> AnyElement {
    let ChannelControls {
        visible_channels,
        hidden_channels,
        add_ch_pop_open,
        add_ch_query,
        user_customized,
        display_units,
        ..
    } = controls;
    let units = display_units.get();
    let cmd_items: Vec<CommandItem> = defs
        .iter()
        .filter(|d| d["hidden"].as_bool() != Some(true))
        .filter_map(|d| {
            let id = d["id"].as_str()?;
            if id.is_empty() {
                return None;
            }
            let lbl = d["label"].as_str().unwrap_or(id);
            let native_unit = d["unit"].as_str().unwrap_or("");
            let disp_unit = units.label_for(native_unit);
            let grp = d["group"].as_str().unwrap_or("通道");
            let is_added = vis.iter().any(|v| v == id);
            let mut it = CommandItem::new(id.to_owned(), lbl.to_owned())
                .group(grp.to_owned())
                .checked(is_added);
            let mut kws = vec![id.to_owned(), grp.to_owned()];
            if !native_unit.is_empty() {
                kws.push(native_unit.to_owned());
            }
            if !disp_unit.is_empty() && disp_unit != native_unit {
                kws.push(disp_unit);
            }
            it = it.keywords(kws);
            Some(it)
        })
        .collect();
    let defs_for_item = defs.clone();

    let results = command()
        .separator(true)
        .list_style(|s| s.max_h(px(260.0)))
        .group_style(|s| {
            s.px(px(8.0))
                .pt(px(5.0))
                .pb(px(2.5))
                .text_size(px(11.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_MUTED)
        })
        .separator_style(|s| s.h(px(1.0)).my(px(3.5)).bg(pal::BORDER))
        .item_class(crate::ui::widgets::SEARCH_ITEM_CLASS)
        .item_style(|s| {
            s.flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .px(px(8.0))
                .py(px(5.5))
                .gap(px(8.0))
                .rounded(px(6.0))
                .cursor(Cursor::Pointer)
                .text_xs()
                .text_color(pal::TEXT_PRIMARY)
        })
        .render_group(|g: &CommandGroup| {
            text(g.heading.clone())
                .text_size(px(11.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_MUTED)
        })
        .render_item(move |entry: &CommandEntry| {
            let (pal_idx, color, unit) = defs_for_item
                .iter()
                .enumerate()
                .find(|(_, d)| d["id"].as_str() == Some(entry.id.as_str()))
                .map(|(i, d)| {
                    (
                        d["colorIndex"].as_u64().map(|v| v as usize).unwrap_or(i),
                        d["color"].as_str(),
                        units.label_for(d["unit"].as_str().unwrap_or("")),
                    )
                })
                .unwrap_or((0, None, String::new()));
            let [lr, lg, lb] = scope_color(color, false, pal_idx);
            let [dr, dg, db] = scope_color(color, true, pal_idx);
            let lc = ((lr as u32) << 16) | ((lg as u32) << 8) | (lb as u32);
            let dc_u = ((dr as u32) << 16) | ((dg as u32) << 8) | (db as u32);
            let dot_c = AdaptiveColor::rgb(lc, dc_u);

            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .min_w(px(0.0))
                .gap_2()
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap_2()
                        .child(view().size(px(7.5)).rounded_full().bg(dot_c))
                        .child(
                            text(entry.label.clone())
                                .flex_1()
                                .min_w(px(0.0))
                                .truncate()
                                .text_xs()
                                .text_color(pal::TEXT_PRIMARY),
                        ),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .when(!unit.is_empty(), |r| {
                            r.child(
                                text(unit)
                                    .text_size(px(11.0))
                                    .font_family(pal::FONT_MONO)
                                    .text_color(pal::TEXT_FAINT),
                            )
                        })
                        .child(
                            view()
                                .w(px(15.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .when(entry.checked, |ck| {
                                    ck.child(icon_svg("check", 12.5).text_color(pal::brand_ink()))
                                }),
                        ),
                )
        });
    let trigger = if compact {
        view()
            .focusable(true)
            .role(AccessibilityRole::Button)
            .flex()
            .items_center()
            .justify_center()
            .size(px(22.0))
            .rounded(px(6.0))
            .cursor(Cursor::Pointer)
            .bg(pal::card_bg())
            .border_1()
            .border_color(pal::control_border())
            .hover(|h| h.bg(pal::HOVER_SURFACE))
            .tooltip(
                view()
                    .px_2()
                    .py_1()
                    .rounded(px(5.5))
                    .bg(pal::POPOVER_BG)
                    .border_1()
                    .border_color(pal::control_border())
                    .app_class("shadow-md")
                    .child(
                        text("添加 / 移除通道")
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal::TEXT_PRIMARY),
                    ),
            )
            .child(icon_svg("plus", 12.0).text_color(pal::TEXT_SECONDARY))
    } else {
        view()
            .focusable(true)
            .role(AccessibilityRole::Button)
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .h(px(23.0))
            .px_2p5()
            .rounded_full()
            .cursor(Cursor::Pointer)
            .bg(pal::RAISED_BG)
            .border_1()
            .border_color(pal::control_border())
            .hover(|h| h.bg(pal::HOVER_SURFACE))
            .child(icon_svg("plus", 11.0).text_color(pal::TEXT_SECONDARY))
            .child(
                text("通道")
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(pal::TEXT_SECONDARY),
            )
    };
    popover()
        .open(move || add_ch_pop_open.get())
        .placement(Placement::Bottom)
        .align(if compact { Align::End } else { Align::Start })
        .offset(px(5.0))
        .on_open_change(move |ev: &PopoverEvent| {
            if let PopoverEvent::OpenChange(next, reason) = ev {
                if *reason == nsh_base::OpenChangeReason::Cancel
                    && !add_ch_query.get_untracked().is_empty()
                {
                    add_ch_query.set(String::new());
                    return;
                }
                if *next {
                    add_ch_query.set(String::new());
                }
                add_ch_pop_open.set(*next);
            }
        })
        .trigger(trigger)
        .child(
            view()
                .app_class(crate::ui::widgets::SEARCH_POPUP_CLASS)
                .flex()
                .flex_col()
                .w(px(276.0))
                .p(px(6.0))
                .rounded(px(10.0))
                .bg(pal::POPOVER_BG)
                .border_1()
                .border_color(pal::control_border())
                .overflow_hidden()
                .child(crate::ui::widgets::searchable_commands(
                    add_ch_query,
                    add_ch_pop_open,
                    "搜索并添加/移除通道...".into(),
                    None,
                    move || cmd_items.clone(),
                    results,
                    move |chosen: &SharedString| {
                        let cid = chosen.to_string();
                        if !compact && let Some(ref gc) = group_channels {
                            let sub_ids = gc.group.get_untracked();
                            let ordered_keys = std::iter::once(gc.root.clone()).chain(
                                sub_ids
                                    .into_iter()
                                    .map(|id| format!("{}::sub{id}", gc.root)),
                            );
                            let existing_owner = {
                                let map = gc.panes.borrow();
                                ordered_keys.into_iter().find_map(|k| {
                                    let ctrl = *map.get(&k)?;
                                    ctrl.visible_channels
                                        .get_untracked()
                                        .iter()
                                        .any(|x| x == &cid)
                                        .then_some(ctrl)
                                })
                            };
                            if let Some(owner_ctrl) = existing_owner {
                                let mut next = owner_ctrl.visible_channels.get_untracked();
                                let mut set = owner_ctrl.hidden_channels.get_untracked();
                                if !set.remove(&cid) {
                                    next.retain(|x| x != &cid);
                                    owner_ctrl.visible_channels.set(next);
                                }
                                owner_ctrl.hidden_channels.set(set);
                                owner_ctrl.user_customized.set(true);
                                return;
                            }
                        }
                        let mut next = visible_channels.get_untracked();
                        let mut set = hidden_channels.get_untracked();
                        let was_hidden = set.remove(&cid);
                        let added_or_shown = if let Some(pos) = next.iter().position(|x| x == &cid)
                        {
                            if was_hidden {
                                true
                            } else {
                                next.remove(pos);
                                false
                            }
                        } else {
                            next.push(cid.clone());
                            true
                        };
                        hidden_channels.set(set);
                        user_customized.set(true);
                        visible_channels.set(next);
                        if added_or_shown {
                            ctx.remove_channel_from_sibling_panes(&panel_id, &cid);
                        }
                    },
                )),
        )
        .into_element()
}
