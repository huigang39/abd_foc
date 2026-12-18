use super::*;
pub(super) fn channel_strip(ctx: &StudioCtx, controls: ChannelControls) -> AnyElement {
    let ChannelControls {
        visible_channels,
        hidden_channels,
        channel_styles,
        style_pop_ch,
        add_ch_pop_open,
        user_customized,
        trig_mode_sig,
        trig_ch_sig,
        channel_defs_memo,
        ..
    } = controls;
    let defs = channel_defs_memo.get();
    let vis = visible_channels.get();
    let mut chip_row = view()
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .gap_1p5();

    for cid in &vis {
        let Some((c_idx, ch)) = defs
            .iter()
            .enumerate()
            .find(|(_, d)| d["id"].as_str() == Some(cid.as_str()))
        else {
            continue;
        };
        // Even a channel hidden from the picker needs a chip when explicitly added.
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
        let pill_ref = element_ref();

        let cid_style = cid.clone();
        chip_row = chip_row
            .child(
                view()
                    .flex_shrink_0()
                    .element_ref(&pill_ref)
                    .on_context_menu(move |_ev: &ContextMenuEvent| {
                        add_ch_pop_open.set(false);
                        if style_pop_ch.get_untracked().as_deref() == Some(cid_ctx.as_str()) {
                            style_pop_ch.set(None);
                        } else {
                            style_pop_ch.set(Some(cid_ctx.clone()));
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
                    })
                    .child(
                        button()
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
                            })),
                    )
                    .child(
                        button()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .h_full()
                            .cursor(Cursor::Pointer)
                            .on_press(move || {
                                let mut set = hidden_channels.get_untracked();
                                if !set.remove(&cid_hide) {
                                    set.insert(cid_hide.clone());
                                }
                                user_customized.set(true);
                                hidden_channels.set(set);
                            })
                            .child(
                                text(clbl)
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(pal::TEXT_PRIMARY),
                            )
                            .child(dynamic(move || {
                                if trig_ch_sig.get() == cid_zap && trig_mode_sig.get() != "auto" {
                                    icon_svg("zap", 10.5)
                                        .text_color(pal::WARNING)
                                        .into_element()
                                } else {
                                    view().into_element()
                                }
                            })),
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
                                    controls,
                                    id.clone(),
                                    (base_lc, base_dc),
                                    picking,
                                )
                            } else {
                                style_menu(
                                    controls,
                                    id.clone(),
                                    title.clone(),
                                    base_lc,
                                    base_dc,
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
        .min_w(px(226.0))
        .items_center()
        .gap_1p5()
        .child(picker::channel_picker(controls, defs, vis))
        .child(
            scroll()
                .horizontal()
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
                    let mut swatch_row = view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .child(
                            button()
                                .selected(auto_active)
                                .flex()
                                .items_center()
                                .justify_center()
                                .h(px(20.0))
                                .px_1p5()
                                .rounded(px(5.0))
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
                        );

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
                    let custom = cur_pair.filter(|pair| !SCOPE_SWATCH_PAIRS.contains(pair));
                    swatch_row
                        .child(
                            button()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1()
                                .px_1p5()
                                .h(px(21.))
                                .rounded(px(5.))
                                .cursor(Cursor::Pointer)
                                .border_1()
                                .border_color(pal::control_border())
                                .bg(pal::RAISED_BG)
                                .hover(|s| s.bg(pal::HOVER_SURFACE))
                                .on_press(move || picking.set(true))
                                .when_some(custom, |b, (l, d)| {
                                    b.child(
                                        view()
                                            .size(px(11.))
                                            .rounded_full()
                                            .bg(AdaptiveColor::rgb(l, d)),
                                    )
                                })
                                .child(
                                    text("自定义…")
                                        .text_size(px(11.))
                                        .text_color(pal::TEXT_PRIMARY),
                                ),
                        )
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
                            .map(|s| s.pattern.clone())
                            .unwrap_or_else(|| "solid".to_owned())
                    },
                    &[("solid", "实线"), ("dashed", "虚线"), ("dotted", "点线")],
                    true,
                    true,
                    move |next_p| {
                        let mut map = channel_styles.get_untracked();
                        let entry = map.entry(ch_pat_write.clone()).or_default();
                        entry.pattern = next_p;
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
