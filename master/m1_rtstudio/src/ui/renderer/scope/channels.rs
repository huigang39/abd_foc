use super::*;
fn toggle_solo_channel(
    cid: &str,
    all: &[String],
    hidden: &mut std::collections::BTreeSet<String>,
    restore: &mut Option<(String, std::collections::BTreeSet<String>)>,
) {
    if all.len() <= 1 {
        hidden.remove(cid);
        *restore = None;
        return;
    }
    let is_solo = !hidden.contains(cid)
        && all
            .iter()
            .filter(|id| id.as_str() != cid)
            .all(|id| hidden.contains(id.as_str()));
    if is_solo {
        let prev = restore
            .take()
            .filter(|(owner, _)| owner == cid)
            .map(|(_, set)| {
                set.into_iter()
                    .filter(|id| all.iter().any(|cur| cur == id))
                    .collect::<std::collections::BTreeSet<_>>()
            });
        match prev {
            Some(prev_set) if prev_set != *hidden => *hidden = prev_set,
            _ => hidden.clear(),
        }
    } else {
        let saved = match restore.take() {
            Some((_, prev_set)) => prev_set,
            None => hidden.clone(),
        };
        *restore = Some((cid.to_owned(), saved));
        hidden.clear();
        for id in all {
            if id != cid {
                hidden.insert(id.clone());
            }
        }
    }
}

fn toggle_solo_across_panes(cid: &str, panes: &[ChannelControls]) {
    let all: Vec<String> = panes
        .iter()
        .flat_map(|p| p.visible_channels.get_untracked())
        .collect();
    if all.len() <= 1 {
        for p in panes {
            let mut hid = p.hidden_channels.get_untracked();
            if hid.remove(cid) {
                p.hidden_channels.set(hid);
            }
            p.solo_restore.set(None);
        }
        return;
    }
    let is_solo = panes.iter().all(|p| {
        let vis = p.visible_channels.get_untracked();
        let hid = p.hidden_channels.get_untracked();
        vis.iter().all(|id| {
            if id == cid {
                !hid.contains(id)
            } else {
                hid.contains(id)
            }
        })
    });
    if is_solo {
        let mut restored = Vec::with_capacity(panes.len());
        let mut any_diff = false;
        for p in panes {
            let vis = p.visible_channels.get_untracked();
            let cur_hid = p.hidden_channels.get_untracked();
            let prev = p
                .solo_restore
                .get_untracked()
                .filter(|(owner, _)| owner == cid)
                .map(|(_, set)| {
                    set.into_iter()
                        .filter(|id| vis.iter().any(|cur| cur == id))
                        .collect::<std::collections::BTreeSet<_>>()
                });
            p.solo_restore.set(None);
            if let Some(ref ps) = prev
                && *ps != cur_hid
            {
                any_diff = true;
            }
            restored.push(prev);
        }
        for (p, prev) in panes.iter().zip(restored) {
            p.user_customized.set(true);
            if any_diff {
                p.hidden_channels.set(prev.unwrap_or_default());
            } else {
                p.hidden_channels.set(Default::default());
            }
        }
    } else {
        for p in panes {
            let vis = p.visible_channels.get_untracked();
            let cur_hid = p.hidden_channels.get_untracked();
            let saved = match p.solo_restore.get_untracked() {
                Some((_, prev_set)) => prev_set,
                None => cur_hid,
            };
            p.solo_restore.set(Some((cid.to_owned(), saved)));
            let mut next_hid = std::collections::BTreeSet::new();
            for id in &vis {
                if id != cid {
                    next_hid.insert(id.clone());
                }
            }
            p.user_customized.set(true);
            p.hidden_channels.set(next_hid);
        }
    }
}

pub(super) fn channel_strip(
    ctx: &StudioCtx,
    panel_id: &str,
    controls: ChannelControls,
    group_channels: Option<&ScopeGroupChannels>,
) -> AnyElement {
    let style_pop_ch = controls.style_pop_ch;
    let add_ch_pop_open = controls.add_ch_pop_open;
    let channel_defs_memo = controls.channel_defs_memo;
    let defs = channel_defs_memo.get();
    let mut all_vis = Vec::new();
    let mut entries: Vec<(ChannelControls, String)> = Vec::new();
    let mut group_panes: Vec<ChannelControls> = Vec::new();
    if let Some(gc) = group_channels {
        let _ = gc.rev.get();
        let sub_ids = gc.group.get();
        let ordered_keys = std::iter::once(gc.root.clone()).chain(
            sub_ids
                .into_iter()
                .map(|id| format!("{}::sub{id}", gc.root)),
        );
        let panes_map = gc.panes.borrow();
        for key in ordered_keys {
            if let Some(&pane_ctrl) = panes_map.get(&key) {
                group_panes.push(pane_ctrl);
                for cid in pane_ctrl.visible_channels.get() {
                    if !all_vis.contains(&cid) {
                        all_vis.push(cid.clone());
                        entries.push((pane_ctrl, cid));
                    }
                }
            }
        }
    } else {
        group_panes.push(controls);
        for cid in controls.visible_channels.get() {
            if !all_vis.contains(&cid) {
                all_vis.push(cid.clone());
                entries.push((controls, cid));
            }
        }
    }
    let mut chip_row = view()
        .flex()
        .flex_row()
        .flex_shrink_0()
        .h(px(26.0))
        .items_center()
        .gap_1p5();

    for (owner_controls, cid) in &entries {
        let owner_controls = ChannelControls {
            style_pop_ch,
            add_ch_pop_open,
            ..*owner_controls
        };
        let ChannelControls {
            visible_channels,
            hidden_channels,
            channel_styles,
            user_customized,
            trig_mode_sig,
            trig_ch_sig,
            ..
        } = owner_controls;
        let panes_for_solo = group_panes.clone();
        let panes_for_hide = group_panes.clone();
        let Some((c_idx, ch)) = defs
            .iter()
            .enumerate()
            .find(|(_, d)| d["id"].as_str() == Some(cid.as_str()))
        else {
            continue;
        };
        let clbl = ch["label"].as_str().unwrap_or(cid).to_owned();
        let pal_idx = ch["colorIndex"]
            .as_u64()
            .map(|v| v as usize)
            .unwrap_or(c_idx);
        let [lr, lg, lb] = scope_color(ch["color"].as_str(), false, pal_idx);
        let [dr, dg, db] = scope_color(ch["color"].as_str(), true, pal_idx);
        let base_lc = ((lr as u32) << 16) | ((lg as u32) << 8) | (lb as u32);
        let base_dc = ((dr as u32) << 16) | ((dg as u32) << 8) | (db as u32);

        let cid_bg = cid.clone();
        let cid_bdr = cid.clone();
        let cid_opa = cid.clone();
        let cid_hide = cid.clone();
        let cid_dot = cid.clone();
        let cid_zap = cid.clone();
        let cid_del = cid.clone();
        let cid_ctx = cid.clone();
        let cid_pop_open = cid.clone();
        let cid_pop_chg = cid.clone();
        let cid_pop_body = cid.clone();
        let clbl_pop = clbl.clone();
        let default_dashed = default_channel_dashed(cid, ch);
        let pill_ref = element_ref();

        let cid_style = cid.clone();
        let drag_id = cid.clone();
        let drag_lbl = clbl.clone();
        let chip_box = ctx.pdo_drag.source(
            view()
                .flex_shrink_0()
                .element_ref(&pill_ref)
                .on_context_menu(move |_ev: &ContextMenuEvent| {
                    add_ch_pop_open.set(false);
                    style_pop_ch.set(None);
                    if panes_for_solo.len() == 1 {
                        let p = panes_for_solo[0];
                        let all = p.visible_channels.get_untracked();
                        let mut hidden = p.hidden_channels.get_untracked();
                        let mut restore = p.solo_restore.get_untracked();
                        toggle_solo_channel(&cid_ctx, &all, &mut hidden, &mut restore);
                        p.solo_restore.set(restore);
                        p.user_customized.set(true);
                        p.hidden_channels.set(hidden);
                    } else {
                        toggle_solo_across_panes(&cid_ctx, &panes_for_solo);
                    }
                })
                .flex()
                .flex_row()
                .items_center()
                .h(px(23.0))
                .pl_1()
                .pr_1()
                .gap_1()
                .rounded_full()
                .bg(move || {
                    if hidden_channels.get().contains(&cid_bg) {
                        pal::MUTED_BG
                    } else {
                        pal::card_bg()
                    }
                })
                .border_1()
                .border_color(move || {
                    if hidden_channels.get().contains(&cid_bdr) {
                        pal::BORDER
                    } else {
                        let (lc, dc_u) = channel_styles
                            .get()
                            .get(&cid_bdr)
                            .and_then(|st| st.color_pair)
                            .unwrap_or((base_lc, base_dc));
                        AdaptiveColor::rgb(lc, dc_u)
                    }
                })
                .opacity(move || {
                    if hidden_channels.get().contains(&cid_opa) {
                        0.52_f32
                    } else {
                        1.0_f32
                    }
                }),
            ctx,
            drag_id,
            drag_lbl,
        );
        chip_row = chip_row
            .child(
                chip_box
                    .child(
                        button()
                            .relative()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(16.0))
                            .accessibility_label(format!("{} 曲线样式", clbl))
                            .test_id(&format!("channel-style-{cid}"))
                            .rounded_full()
                            .cursor(Cursor::Pointer)
                            .hover(|h| h.bg(pal::HOVER_SURFACE))
                            .on_press(move || {
                                add_ch_pop_open.set(false);
                                let open =
                                    style_pop_ch.get_untracked().as_ref() != Some(&cid_style);
                                style_pop_ch.set(open.then(|| cid_style.clone()));
                            })
                            .child(view().size(px(9.0)).rounded_full().bg(move || {
                                let (lc, dc_u) = channel_styles
                                    .get()
                                    .get(&cid_dot)
                                    .and_then(|st| st.color_pair)
                                    .unwrap_or((base_lc, base_dc));
                                AdaptiveColor::rgb(lc, dc_u)
                            }))
                            .child(
                                view()
                                    .pointer_events(PointerEvents::None)
                                    .absolute()
                                    .top(px(-2.0))
                                    .right(px(-2.0))
                                    .opacity(move || {
                                        if trig_ch_sig.get() == cid_zap
                                            && trig_mode_sig.get() != "auto"
                                        {
                                            1.0_f32
                                        } else {
                                            0.0_f32
                                        }
                                    })
                                    .child(icon_svg("zap", 8.5).text_color(pal::WARNING)),
                            ),
                    )
                    .child(
                        button()
                            .flex()
                            .flex_row()
                            .items_center()
                            .h_full()
                            .cursor(Cursor::Pointer)
                            .on_press(move || {
                                let mut set = hidden_channels.get_untracked();
                                if !set.remove(&cid_hide) {
                                    set.insert(cid_hide.clone());
                                }
                                for p in &panes_for_hide {
                                    p.solo_restore.set(None);
                                }
                                user_customized.set(true);
                                hidden_channels.set(set);
                            })
                            .child(
                                text(clbl)
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(pal::TEXT_PRIMARY),
                            ),
                    )
                    .when(PositionView::axis(cid).is_some(), |v| {
                        v.child(position_turn_switch(ctx, cid))
                    })
                    .child(
                        button()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(16.0))
                            .rounded_full()
                            .cursor(Cursor::Pointer)
                            .hover(|h| h.bg(pal::HOVER_SURFACE))
                            .on_press(move || {
                                if style_pop_ch.get_untracked().as_deref() == Some(cid_del.as_str())
                                {
                                    style_pop_ch.set(None);
                                }
                                let mut next = visible_channels.get_untracked();
                                next.retain(|x| x != &cid_del);
                                let mut set = hidden_channels.get_untracked();
                                set.remove(&cid_del);
                                hidden_channels.set(set);
                                user_customized.set(true);
                                visible_channels.set(next);
                            })
                            .child(icon_svg("x", 10.5).text_color(pal::TEXT_MUTED)),
                    ),
            )
            .child(
                popover()
                    .open(move || style_pop_ch.get().as_deref() == Some(cid_pop_open.as_str()))
                    .anchor(pill_ref)
                    .placement(Placement::Bottom)
                    .align(Align::Start)
                    .offset(px(5.0))
                    .on_open_change(move |ev: &PopoverEvent| {
                        if let PopoverEvent::OpenChange(next, _) = ev
                            && !*next
                            && style_pop_ch.get_untracked().as_deref() == Some(cid_pop_chg.as_str())
                        {
                            style_pop_ch.set(None);
                        }
                    })
                    .child(dynamic(move || {
                        if style_pop_ch.get().as_ref() != Some(&cid_pop_body) {
                            return view().into_element();
                        }
                        let picking = signal(false);
                        let id = cid_pop_body.clone();
                        let title = clbl_pop.clone();
                        dynamic(move || {
                            if picking.get() {
                                colors::custom_color(
                                    owner_controls,
                                    id.clone(),
                                    (base_lc, base_dc),
                                    picking,
                                )
                            } else {
                                style_menu(
                                    owner_controls,
                                    id.clone(),
                                    title.clone(),
                                    base_lc,
                                    base_dc,
                                    default_dashed,
                                    picking,
                                )
                            }
                        })
                        .into_element()
                    })),
            );
    }
    view()
        .flex()
        .flex_row()
        .flex_1()
        .min_w(px(120.0))
        .items_center()
        .gap_1p5()
        .child(picker::channel_picker(
            ctx,
            panel_id,
            controls,
            group_channels,
            defs,
            all_vis,
        ))
        .child(
            scroll()
                .horizontal()
                .scrollbar(false)
                .flex_1()
                .min_w(px(0.0))
                .h(px(26.0))
                .child(chip_row),
        )
        .into_element()
}
fn style_menu(
    controls: ChannelControls,
    ch_id_inner: String,
    ch_title: String,
    base_lc: u32,
    base_dc: u32,
    default_dashed: bool,
    picking: Signal<bool>,
) -> AnyElement {
    let ChannelControls {
        hidden_channels,
        channel_styles,
        scale_mode_sig,
        trig_mode_sig,
        trig_ch_sig,
        ..
    } = controls;
    let init_st = channel_styles
        .get_untracked()
        .get(&ch_id_inner)
        .cloned()
        .unwrap_or_default();

    let w_sig = signal(f64::from(init_st.width));
    let w_inter = signal(false);
    let w_span = computed(move || 4.0_f64);
    let w_unit = computed(move || "px".to_owned());
    let ps_sig = signal(f64::from(init_st.point_size));
    let ps_inter = signal(false);
    let ps_span = computed(move || 8.0_f64);
    let ps_unit = computed(move || "px".to_owned());

    let ch_w = ch_id_inner.clone();
    let width_slider = value_slider_box_with_bounds(
        w_sig,
        w_inter,
        w_span,
        Some(0.5),
        Some(4.0),
        25.0,
        w_unit,
        move |v| {
            let mut map = channel_styles.get_untracked();
            let entry = map.entry(ch_w.clone()).or_default();
            entry.width = (v as f32).clamp(0.5, 4.0);
            channel_styles.set(map);
        },
    );

    let ch_dot_hdr = ch_id_inner.clone();
    let ch_for_reset = ch_id_inner.clone();
    let ch_trig_state = ch_id_inner.clone();
    let ch_sw_state = ch_id_inner.clone();
    let ch_pat_read = ch_id_inner.clone();
    let ch_pat_write = ch_id_inner.clone();
    let ch_ax_read = ch_id_inner.clone();
    let ch_ax_write = ch_id_inner.clone();
    let ch_pts_state = ch_id_inner.clone();
    let ch_pts_vis = ch_id_inner.clone();

    view()
        .app_class(
            "shadow-xl transition duration-150 ease-out starting:opacity-0 starting:scale-95",
        )
        .flex()
        .flex_col()
        .w(px(248.0))
        .p_3()
        .gap_2p5()
        .rounded(px(10.0))
        .bg(pal::POPOVER_BG)
        .border_1()
        .border_color(pal::control_border())
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .child(view().size(px(8.0)).rounded_full().bg(move || {
                            let (lc, dc_u) = channel_styles
                                .get()
                                .get(&ch_dot_hdr)
                                .and_then(|st| st.color_pair)
                                .unwrap_or((base_lc, base_dc));
                            AdaptiveColor::rgb(lc, dc_u)
                        }))
                        .child(
                            text(ch_title)
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::TEXT_PRIMARY),
                        ),
                )
                .child(
                    button()
                        .px_1p5()
                        .py_0p5()
                        .rounded(px(4.5))
                        .cursor(Cursor::Pointer)
                        .hover(|h| h.bg(pal::HOVER_SURFACE))
                        .on_press(move || {
                            let mut map = channel_styles.get_untracked();
                            map.remove(&ch_for_reset);
                            channel_styles.set(map);
                            w_sig.set(1.85);
                            ps_sig.set(4.0);
                        })
                        .child(
                            text("恢复默认")
                                .text_size(px(11.0))
                                .text_color(pal::TEXT_MUTED),
                        ),
                ),
        )
        .child(dynamic(move || {
            let is_trig = trig_mode_sig.get() != "auto" && trig_ch_sig.get() == ch_trig_state;
            let ch_for_trig = ch_trig_state.clone();
            button()
                .selected(is_trig)
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .h(px(28.0))
                .px_2p5()
                .rounded(px(6.5))
                .cursor(Cursor::Pointer)
                .bg(if is_trig {
                    pal::brand_soft()
                } else {
                    pal::RAISED_BG
                })
                .border_1()
                .border_color(if is_trig {
                    pal::brand_border()
                } else {
                    pal::control_border()
                })
                .hover(|h| {
                    h.bg(if is_trig {
                        pal::brand_soft()
                    } else {
                        pal::HOVER_SURFACE
                    })
                })
                .on_press(move || {
                    if is_trig {
                        trig_mode_sig.set("auto".to_owned());
                        return;
                    }
                    let mut hid_set = hidden_channels.get_untracked();
                    if hid_set.remove(&ch_for_trig) {
                        hidden_channels.set(hid_set);
                    }
                    trig_ch_sig.set(ch_for_trig.clone());
                    if trig_mode_sig.get_untracked() == "auto" {
                        trig_mode_sig.set("normal".to_owned());
                    }
                })
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .child(icon_svg("zap", 12.5).text_color(if is_trig {
                            pal::brand_ink()
                        } else {
                            pal::WARNING
                        }))
                        .child(
                            text(if is_trig {
                                "取消触发"
                            } else {
                                "设为触发源"
                            })
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if is_trig {
                                pal::brand_ink()
                            } else {
                                pal::TEXT_PRIMARY
                            }),
                        ),
                )
                .when(is_trig, |b| {
                    b.child(icon_svg("check", 12.5).text_color(pal::brand_ink()))
                })
                .into_element()
        }))
        .child(view().w_full().h(px(1.0)).bg(pal::BORDER))
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .gap_1p5()
                .child(
                    text("颜色")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(dynamic(move || {
                    let cur_pair = channel_styles
                        .get()
                        .get(&ch_sw_state)
                        .and_then(|s| s.color_pair);
                    let auto_active = cur_pair.is_none();
                    let ch_auto = ch_sw_state.clone();
                    let custom = cur_pair.filter(|pair| !SCOPE_SWATCH_PAIRS.contains(pair));
                    let action_row = view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .w_full()
                        .gap_1p5()
                        .child(
                            button()
                                .selected(auto_active)
                                .flex()
                                .flex_1()
                                .items_center()
                                .justify_center()
                                .h(px(24.0))
                                .px_2()
                                .rounded(px(5.5))
                                .cursor(Cursor::Pointer)
                                .bg(if auto_active {
                                    pal::primary()
                                } else {
                                    pal::RAISED_BG
                                })
                                .border_1()
                                .border_color(if auto_active {
                                    pal::primary_border()
                                } else {
                                    pal::control_border()
                                })
                                .on_press(move || {
                                    let mut map = channel_styles.get_untracked();
                                    let entry = map.entry(ch_auto.clone()).or_default();
                                    entry.color_pair = None;
                                    channel_styles.set(map);
                                })
                                .child(
                                    text("自动")
                                        .text_size(px(11.0))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(if auto_active {
                                            pal::primary_fg()
                                        } else {
                                            pal::TEXT_SECONDARY
                                        }),
                                ),
                        )
                        .child(
                            button()
                                .selected(custom.is_some())
                                .flex()
                                .flex_1()
                                .flex_row()
                                .items_center()
                                .justify_center()
                                .gap_1()
                                .px_2()
                                .h(px(24.0))
                                .rounded(px(5.5))
                                .cursor(Cursor::Pointer)
                                .border_1()
                                .border_color(if custom.is_some() {
                                    pal::brand_border()
                                } else {
                                    pal::control_border()
                                })
                                .bg(if custom.is_some() {
                                    pal::brand_soft()
                                } else {
                                    pal::RAISED_BG
                                })
                                .hover(|s| s.bg(pal::HOVER_SURFACE))
                                .on_press(move || picking.set(true))
                                .child(
                                    view()
                                        .size(px(11.0))
                                        .flex_shrink_0()
                                        .rounded_full()
                                        .border_1()
                                        .border_color(if custom.is_some() {
                                            pal::HOVER_CLEAR
                                        } else {
                                            pal::BORDER_STRONG
                                        })
                                        .when_some(custom, |v, (l, d)| {
                                            v.bg(AdaptiveColor::rgb(l, d))
                                        })
                                        .when(custom.is_none(), |v| v.bg(pal::MUTED_BG)),
                                )
                                .child(
                                    text("自定义...")
                                        .text_size(px(11.0))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(if custom.is_some() {
                                            pal::brand_ink()
                                        } else {
                                            pal::TEXT_PRIMARY
                                        }),
                                ),
                        );

                    let mut swatch_row = view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .w_full();

                    for (sl, sd) in SCOPE_SWATCH_PAIRS {
                        let sw_col = AdaptiveColor::rgb(sl, sd);
                        let sw_sel = cur_pair == Some((sl, sd));
                        let ch_sw = ch_sw_state.clone();
                        swatch_row = swatch_row.child(
                            button()
                                .selected(sw_sel)
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(20.0))
                                .rounded_full()
                                .cursor(Cursor::Pointer)
                                .bg(sw_col)
                                .border(px(if sw_sel { 2.0 } else { 1.0 }))
                                .border_color(if sw_sel {
                                    pal::TEXT_PRIMARY
                                } else {
                                    AdaptiveColor::TRANSPARENT
                                })
                                .on_press(move || {
                                    let mut map = channel_styles.get_untracked();
                                    let entry = map.entry(ch_sw.clone()).or_default();
                                    entry.color_pair = Some((sl, sd));
                                    channel_styles.set(map);
                                })
                                .when(sw_sel, |b| {
                                    b.child(view().size(px(6.0)).rounded_full().bg(pal::card_bg()))
                                }),
                        );
                    }
                    view()
                        .flex()
                        .flex_col()
                        .w_full()
                        .gap_1p5()
                        .child(action_row)
                        .child(swatch_row)
                        .into_element()
                })),
        )
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .gap_1()
                .child(
                    text("线型")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(choice_bar_reactive(
                    move || {
                        channel_styles
                            .get()
                            .get(&ch_pat_read)
                            .and_then(|s| s.pattern.clone())
                            .unwrap_or_else(|| {
                                if default_dashed { "dashed" } else { "solid" }.to_owned()
                            })
                    },
                    &[("solid", "实线"), ("dashed", "虚线"), ("dotted", "点线")],
                    true,
                    true,
                    move |next_p| {
                        let mut map = channel_styles.get_untracked();
                        let entry = map.entry(ch_pat_write.clone()).or_default();
                        entry.pattern = Some(next_p);
                        channel_styles.set(map);
                    },
                )),
        )
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .gap_1()
                .child(
                    text("线宽")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(width_slider),
        )
        .child(dynamic(move || {
            if scale_mode_sig.get() != "dual" {
                return view().into_element();
            }
            let ch_r = ch_ax_read.clone();
            let ch_w_ax = ch_ax_write.clone();
            view()
                .flex()
                .flex_col()
                .w_full()
                .gap_1()
                .child(
                    text("坐标轴")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(choice_bar_reactive(
                    move || {
                        channel_styles
                            .get()
                            .get(&ch_r)
                            .map(|s| s.y_axis.clone())
                            .unwrap_or_else(|| "auto".to_owned())
                    },
                    &[("auto", "自动"), ("left", "左轴"), ("right", "右轴")],
                    true,
                    true,
                    move |next_ax| {
                        let mut map = channel_styles.get_untracked();
                        let entry = map.entry(ch_w_ax.clone()).or_default();
                        entry.y_axis = next_ax;
                        channel_styles.set(map);
                    },
                ))
                .into_element()
        }))
        .child(dynamic(move || {
            let show_pts = channel_styles
                .get()
                .get(&ch_pts_state)
                .is_some_and(|s| s.show_points);
            let ch_pts = ch_pts_state.clone();
            button()
                .selected(show_pts)
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .h(px(26.0))
                .px_2()
                .rounded(px(6.0))
                .cursor(Cursor::Pointer)
                .bg(if show_pts {
                    pal::brand_soft()
                } else {
                    pal::RAISED_BG
                })
                .border_1()
                .border_color(if show_pts {
                    pal::brand_border()
                } else {
                    pal::control_border()
                })
                .on_press(move || {
                    let mut map = channel_styles.get_untracked();
                    let entry = map.entry(ch_pts.clone()).or_default();
                    entry.show_points = !show_pts;
                    channel_styles.set(map);
                })
                .child(
                    text("显示数据点")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if show_pts {
                            pal::brand_ink()
                        } else {
                            pal::TEXT_PRIMARY
                        }),
                )
                .child(
                    view()
                        .size(px(14.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(show_pts, |ck| {
                            ck.child(icon_svg("check", 12.0).text_color(pal::brand_ink()))
                        }),
                )
                .into_element()
        }))
        .child(when(
            move || {
                channel_styles
                    .get()
                    .get(&ch_pts_vis)
                    .is_some_and(|s| s.show_points)
            },
            move || {
                let ch_ps = ch_id_inner.clone();
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .gap_1()
                    .child(
                        text("点大小")
                            .text_size(px(11.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal::TEXT_SECONDARY),
                    )
                    .child(value_slider_box_with_bounds(
                        ps_sig,
                        ps_inter,
                        ps_span,
                        Some(2.0),
                        Some(8.0),
                        25.0,
                        ps_unit,
                        move |v| {
                            let mut map = channel_styles.get_untracked();
                            let entry = map.entry(ch_ps.clone()).or_default();
                            entry.point_size = (v as f32).clamp(2.0, 8.0);
                            channel_styles.set(map);
                        },
                    ))
            },
        ))
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn right_click_solo_isolates_channel_and_second_right_click_restores() {
        let all = vec!["a".to_owned(), "b".to_owned(), "c".to_owned()];
        let mut hidden = BTreeSet::from(["c".to_owned()]);
        let mut restore = None;

        toggle_solo_channel("a", &all, &mut hidden, &mut restore);
        assert_eq!(hidden, BTreeSet::from(["b".to_owned(), "c".to_owned()]));

        toggle_solo_channel("a", &all, &mut hidden, &mut restore);
        assert_eq!(hidden, BTreeSet::from(["c".to_owned()]));
        assert!(restore.is_none());

        toggle_solo_channel("a", &all, &mut hidden, &mut restore);
        toggle_solo_channel("b", &all, &mut hidden, &mut restore);
        assert_eq!(hidden, BTreeSet::from(["a".to_owned(), "c".to_owned()]));

        toggle_solo_channel("b", &all, &mut hidden, &mut restore);
        assert_eq!(hidden, BTreeSet::from(["c".to_owned()]));

        let mut manual_solo = BTreeSet::from(["b".to_owned(), "c".to_owned()]);
        let mut no_restore = None;
        toggle_solo_channel("a", &all, &mut manual_solo, &mut no_restore);
        assert!(manual_solo.is_empty());
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct ChannelStripTestProps {}

    #[component]
    fn ChannelStripTestView(
        _props: ChannelStripTestProps,
        _cx: Scope<NoEvent>,
    ) -> impl IntoElement {
        let ctx = StudioCtx::new_headless(json!({}), true);
        let defs = signal(vec![
            json!({"id": "tx_output_position_rad", "label": "Tx 输出轴位置"}),
            json!({"id": "tx_output_velocity_rad_s", "label": "Tx 输出轴速度"}),
            json!({"id": "rx_output_velocity_rad_s", "label": "Rx 输出轴速度"}),
        ]);
        let controls = ChannelControls {
            visible_channels: signal(vec![
                "tx_output_position_rad".to_owned(),
                "tx_output_velocity_rad_s".to_owned(),
                "rx_output_velocity_rad_s".to_owned(),
            ]),
            hidden_channels: signal(BTreeSet::new()),
            channel_styles: signal(std::collections::BTreeMap::new()),
            style_pop_ch: signal(None),
            add_ch_pop_open: signal(false),
            add_ch_query: signal(String::new()),
            user_customized: signal(false),
            scale_mode_sig: signal("auto".to_owned()),
            trig_mode_sig: signal("auto".to_owned()),
            trig_ch_sig: signal(String::new()),
            channel_defs_memo: computed(move || defs.get()),
            display_units: ctx.display_units,
            solo_restore: signal(None),
        };
        view().flex().flex_row().w(px(360.0)).child(channel_strip(
            &ctx,
            "op::scope",
            controls,
            None,
        ))
    }

    #[test]
    fn channel_strip_hides_horizontal_scrollbar_and_aligns_pills_with_picker() {
        use nsh_core::{ApproxTextEngine, Core, MountItem, element::Root};

        let mut core = Core::new(ApproxTextEngine, Size::new(px(360.0), px(60.0)));
        core.mount_root(&Root::new::<ChannelStripTestView>(
            ChannelStripTestProps::default,
        ));
        let batch = core.commit().expect("mount channel strip");

        let horizontal_scrolls: Vec<(bool, bool)> = batch
            .items
            .iter()
            .filter_map(|item| match item {
                MountItem::ScrollConfig {
                    horizontal: true,
                    scrollbar_visible,
                    replaced,
                    ..
                } => Some((*scrollbar_visible, *replaced)),
                _ => None,
            })
            .collect();
        assert_eq!(horizontal_scrolls, vec![(false, false)]);

        let text_center_y = |needle: &str| {
            let id = batch
                .items
                .iter()
                .find_map(|item| match item {
                    MountItem::Text { id, text, .. } if text.text.as_str() == needle => Some(*id),
                    _ => None,
                })
                .expect(needle);
            let b = core.measure(id).expect("measure text");
            b.page.y.0 + b.frame.size.height.0 * 0.5
        };
        let picker_cy = text_center_y("通道");
        let chip_cy = text_center_y("Tx 输出轴速度");
        assert!(
            (picker_cy - chip_cy).abs() < 0.5,
            "picker_cy={picker_cy}, chip_cy={chip_cy}"
        );
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct MultiPaneStripProps {}

    #[component]
    fn MultiPaneStripView(_props: MultiPaneStripProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        let ctx = StudioCtx::new_headless(json!({}), true);
        let defs = signal(vec![
            json!({"id": "tx_output_position_rad", "label": "Tx 输出轴位置"}),
            json!({"id": "tx_load_torque_nm", "label": "Tx 负载力矩"}),
            json!({"id": "tx_motor_temp_c", "label": "Tx 电机温度"}),
        ]);
        let defs_memo = computed(move || defs.get());
        let make_controls = |vis: Vec<&str>| ChannelControls {
            visible_channels: signal(vis.into_iter().map(str::to_owned).collect()),
            hidden_channels: signal(BTreeSet::new()),
            channel_styles: signal(std::collections::BTreeMap::new()),
            style_pop_ch: signal(None),
            add_ch_pop_open: signal(false),
            add_ch_query: signal(String::new()),
            user_customized: signal(false),
            scale_mode_sig: signal("dual".to_owned()),
            trig_mode_sig: signal("auto".to_owned()),
            trig_ch_sig: signal(String::new()),
            channel_defs_memo: defs_memo,
            display_units: ctx.display_units,
            solo_restore: signal(None),
        };
        let pane1 = make_controls(vec!["tx_output_position_rad"]);
        let pane2 = make_controls(vec!["tx_load_torque_nm", "tx_motor_temp_c"]);
        let mut map = std::collections::BTreeMap::new();
        map.insert("op::scope".to_owned(), pane1);
        map.insert("op::scope::sub1".to_owned(), pane2);
        let panes = vec![pane1, pane2];
        pane2
            .hidden_channels
            .set(BTreeSet::from(["tx_motor_temp_c".to_owned()]));
        toggle_solo_across_panes("tx_load_torque_nm", &panes);
        assert_eq!(
            pane1.hidden_channels.get_untracked(),
            BTreeSet::from(["tx_output_position_rad".to_owned()])
        );
        assert_eq!(
            pane2.hidden_channels.get_untracked(),
            BTreeSet::from(["tx_motor_temp_c".to_owned()])
        );
        toggle_solo_across_panes("tx_load_torque_nm", &panes);
        assert!(pane1.hidden_channels.get_untracked().is_empty());
        assert_eq!(
            pane2.hidden_channels.get_untracked(),
            BTreeSet::from(["tx_motor_temp_c".to_owned()])
        );
        let group_channels = ScopeGroupChannels {
            root: "op::scope".to_owned(),
            group: signal(vec![1]),
            panes: Rc::new(RefCell::new(map)),
            rev: signal(1),
        };
        view().flex().flex_row().w(px(640.0)).child(channel_strip(
            &ctx,
            "op::scope",
            pane1,
            Some(&group_channels),
        ))
    }

    #[test]
    fn channel_strip_aggregates_all_sub_scopes_and_supports_cross_pane_solo() {
        use nsh_core::{ApproxTextEngine, Core, MountItem, element::Root};

        let mut core = Core::new(ApproxTextEngine, Size::new(px(640.0), px(60.0)));
        core.mount_root(&Root::new::<MultiPaneStripView>(
            MultiPaneStripProps::default,
        ));
        let batch = core.commit().expect("mount multi-pane channel strip");
        let labels: Vec<String> = batch
            .items
            .iter()
            .filter_map(|item| match item {
                MountItem::Text { text, .. } => Some(text.text.to_string()),
                _ => None,
            })
            .collect();
        assert!(labels.iter().any(|s| s == "Tx 输出轴位置"));
        assert!(labels.iter().any(|s| s == "Tx 负载力矩"));
        assert!(labels.iter().any(|s| s == "Tx 电机温度"));
    }
}
