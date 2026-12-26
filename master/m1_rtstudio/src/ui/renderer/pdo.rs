use super::*;

pub(super) fn render_pdo_table_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let tab_key = block["tabStateKey"].as_str().unwrap_or("pdoTab").to_owned();
    let tabs = block["tabs"].as_array().cloned().unwrap_or_default();

    let c_bar = ctx.clone();
    let tk_bar = tab_key.clone();
    let tabs_bar = tabs.clone();
    let c_tbl = ctx.clone();

    let tab_pairs: Vec<(&str, &str)> = tabs
        .iter()
        .filter_map(|t| Some((t["id"].as_str()?, t["label"].as_str()?)))
        .collect();
    let ui_sig = ctx.ui_state;
    let tk_cur = tab_key.clone();
    let c_sw = ctx.clone();
    let tk_sw = tab_key.clone();
    let pdo_tabs_strip = underline_tabs_bar_reactive(
        move || {
            ui_sig
                .get()
                .get(&tk_cur)
                .and_then(Value::as_str)
                .unwrap_or("txpdo")
                .to_owned()
        },
        &tab_pairs,
        true,
        move |tid| {
            c_sw.pdo_group.set("全部".into());
            c_sw.execute_action(
                &json!({"action": "set_ui", "key": tk_sw, "value": "$value"}),
                json!(tid),
                None,
            );
        },
    );

    view()
        .flex()
        .flex_col()
        .w_full()
        .h_full()
        .bg(pal::app_bg())
        .child(
            view()
                .w_full()
                .px_2p5()
                .pt_1()
                .bg(pal::card_bg())
                .child(pdo_tabs_strip),
        )
        .child(dynamic(move || {
            let group_names = with_tracked_data(&c_bar, false, false, |dc| {
                let cur = dc
                    .ui
                    .get(&tk_bar)
                    .and_then(Value::as_str)
                    .unwrap_or("txpdo")
                    .to_owned();
                let t_spec = tabs_bar
                    .iter()
                    .find(|t| t["id"].as_str() == Some(cur.as_str()))
                    .or_else(|| tabs_bar.first());
                let ep = t_spec.and_then(|t| t["entriesPath"].as_str()).unwrap_or("");
                let arr = dc.rows(ep);
                let mut grps: Vec<String> = Vec::new();
                for e in arr {
                    let g = e["group"].as_str().unwrap_or("常规").trim();
                    if !g.is_empty() && !grps.iter().any(|x| x == g) {
                        grps.push(g.to_owned());
                    }
                }
                grps
            });

            if group_names.len() <= 1 {
                return view().into_element();
            }

            let mut owned_pairs: Vec<(String, String)> = Vec::with_capacity(1 + group_names.len());
            owned_pairs.push(("全部".into(), "全部".into()));
            for g in &group_names {
                owned_pairs.push((g.clone(), g.clone()));
            }
            let pair_refs: Vec<(&str, &str)> = owned_pairs
                .iter()
                .map(|(v, l)| (v.as_str(), l.as_str()))
                .collect();
            let grp_sig = c_bar.pdo_group;
            let grps_for_cur = group_names;
            let bar = tabs_bar_reactive(
                move || {
                    let cur = grp_sig.get();
                    if cur == "全部" || grps_for_cur.iter().any(|g| g == &cur) {
                        cur
                    } else {
                        "全部".into()
                    }
                },
                &pair_refs,
                true,
                true,
                move |next| grp_sig.set(next),
            );

            view()
                .w_full()
                .px_2()
                .py_1p5()
                .bg(pal::card_bg())
                .border_b_1()
                .border_color(pal::BORDER)
                .child(bar)
                .into_element()
        }))
        .child(
            view()
                .flex()
                .flex_col()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(dynamic(move || {
                    let sel_grp = c_tbl.pdo_group.get();
                    let collapsed_set = c_tbl.pdo_collapsed.get();
                    let (entries, values_path, req_conn, scope_tog) =
                        with_tracked_data(&c_tbl, false, false, |dc| {
                            let cur = dc
                                .ui
                                .get(&tab_key)
                                .and_then(Value::as_str)
                                .unwrap_or("txpdo");
                            let t_spec = tabs
                                .iter()
                                .find(|t| t["id"].as_str() == Some(cur))
                                .or_else(|| tabs.first());
                            let ep = t_spec.and_then(|t| t["entriesPath"].as_str()).unwrap_or("");
                            let vp = t_spec
                                .and_then(|t| t["valuesPath"].as_str())
                                .unwrap_or("")
                                .to_owned();
                            let rc = t_spec
                                .and_then(|t| t["requireConnected"].as_bool())
                                .unwrap_or(false);
                            let st = t_spec
                                .and_then(|t| t["scopeToggle"].as_bool())
                                .unwrap_or(false);
                            let arr = dc.rows(ep).to_vec();
                            (arr, vp, rc, st)
                        });

                    if entries.is_empty() {
                        return empty_state_with_hint(
                            "pdo",
                            "暂无 PDO 数据",
                            "加载工程或连接设备后将在此显示实时过程数据",
                        );
                    }

                    let mut grouped: Vec<(String, Vec<(usize, Value)>)> = Vec::new();
                    for (idx, entry) in entries.into_iter().enumerate() {
                        let g = entry["group"].as_str().unwrap_or("常规").trim().to_owned();
                        if let Some((_, bucket)) = grouped.iter_mut().find(|(name, _)| name == &g) {
                            bucket.push((idx, entry));
                        } else {
                            grouped.push((g, vec![(idx, entry)]));
                        }
                    }

                    let eff_filter =
                        if sel_grp == "全部" || grouped.iter().any(|(name, _)| name == &sel_grp) {
                            sel_grp
                        } else {
                            "全部".into()
                        };
                    let show_section_headers = eff_filter == "全部" && grouped.len() > 1;

                    let mut list = view().flex().flex_col().w_full().p_2().gap_1p5();

                    for (g_idx, (grp_name, items)) in grouped.into_iter().enumerate() {
                        if eff_filter != "全部" && grp_name != eff_filter {
                            continue;
                        }
                        let is_collapsed =
                            show_section_headers && collapsed_set.contains(&grp_name);

                        if show_section_headers {
                            let col_sig = c_tbl.pdo_collapsed;
                            let g_toggle = grp_name.clone();
                            let item_cnt = items.len();
                            list = list.child(
                                button()
                                    .app_class("transition-colors duration-150 ease-out")
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .w_full()
                                    .when(g_idx > 0, |v| v.mt_1())
                                    .px_2()
                                    .py_1()
                                    .rounded(px(5.0))
                                    .cursor(Cursor::Pointer)
                                    .bg(pal::MUTED_BG)
                                    .hover(|h| h.bg(pal::HOVER_SURFACE))
                                    .on_press(move || {
                                        let mut set = col_sig.get_untracked();
                                        if !set.remove(&g_toggle) {
                                            set.insert(g_toggle.clone());
                                        }
                                        col_sig.set(set);
                                    })
                                    .child(
                                        view()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap_1p5()
                                            .child(
                                                view()
                                                    .app_class(
                                                        "transition-transform ease-spring-[520,34]",
                                                    )
                                                    .rotate(if is_collapsed {
                                                        deg(-90.0)
                                                    } else {
                                                        deg(0.0)
                                                    })
                                                    .flex_shrink_0()
                                                    .child(
                                                        icon_svg("chevron-down", 13.0)
                                                            .text_color(pal::TEXT_MUTED),
                                                    ),
                                            )
                                            .child(
                                                text(grp_name)
                                                    .text_sm()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(pal::TEXT_PRIMARY),
                                            ),
                                    )
                                    .child(
                                        text(item_cnt.to_string())
                                            .text_xs()
                                            .font_family(pal::FONT_MONO)
                                            .text_color(pal::TEXT_FAINT),
                                    ),
                            );
                        }

                        if is_collapsed {
                            continue;
                        }

                        for (idx, entry) in items {
                            let key = entry["id"].as_str().unwrap_or("").to_owned();
                            let lbl = entry["label"].as_str().unwrap_or(&key).to_owned();
                            let unit = entry["unit"].as_str().unwrap_or("").to_owned();
                            let fmt_hint = entry["format"].as_str().unwrap_or("").to_owned();
                            let entry_ty = entry["type"].as_str().unwrap_or("f32").to_owned();
                            let enum_opts = entry.get("options").cloned().unwrap_or(Value::Null);

                            let c_card = c_tbl.clone();
                            let c_val = c_tbl.clone();
                            let vp_cp = values_path.clone();
                            let key_val = key.clone();
                            let key_spark = key.clone();
                            let key_press = key.clone();
                            let drag_label = lbl.clone();
                            let drag_key = key.clone();
                            let turn_key = key.clone();
                            let position_view = c_tbl.position_view;
                            let display_units = c_tbl.display_units;
                            let key_active = key;
                            let unit_val = unit.clone();
                            let unit_paint = unit.clone();
                            let active_chs_sig = c_tbl.active_scope_channels;
                            let scope_active = computed(move || {
                                scope_tog && active_chs_sig.get().iter().any(|x| x == &key_active)
                            });
                            let scope_gen_sig = c_tbl.pdo_gen;
                            let scope_buf_val = Rc::clone(&c_tbl.scope_buf);
                            let scope_buf_spark = Rc::clone(&c_tbl.scope_buf);

                            let [l_tile, l_ch] = {
                                let (tb, cr) = pdo_tile_tinted_rgb(idx, None, false);
                                [
                                    ((tb[0] as u32) << 16) | ((tb[1] as u32) << 8) | (tb[2] as u32),
                                    ((cr[0] as u32) << 16) | ((cr[1] as u32) << 8) | (cr[2] as u32),
                                ]
                            };
                            let [d_tile, d_ch] = {
                                let (tb, cr) = pdo_tile_tinted_rgb(idx, None, true);
                                [
                                    ((tb[0] as u32) << 16) | ((tb[1] as u32) << 8) | (tb[2] as u32),
                                    ((cr[0] as u32) << 16) | ((cr[1] as u32) << 8) | (cr[2] as u32),
                                ]
                            };
                            let tile_bg_col = AdaptiveColor::rgb(l_tile, d_tile);
                            let ch_col = AdaptiveColor::rgb(l_ch, d_ch);

                            let val_memo = computed(move || {
                                let column = crate::ui::state::DisplayColumn::with_units(
                                    0,
                                    &key_val,
                                    &unit_val,
                                    &position_view.get(),
                                    display_units.get(),
                                );
                                let _ = scope_gen_sig.get();
                                let latest_buf = scope_buf_val.borrow().latest_value(&key_val);
                                with_tracked_data(&c_val, latest_buf.is_none(), false, |dc| {
                                    let conn =
                                        dc.resolve("$link/connected").as_bool() == Some(true);
                                    if req_conn && !conn {
                                        return ("---".to_owned(), true);
                                    }
                                    let raw_v = dc.resolve(&format!("{vp_cp}/{key_val}"));
                                    let num_v = if conn {
                                        latest_buf.or_else(|| raw_v.as_f64())
                                    } else {
                                        raw_v.as_f64()
                                    }
                                    .map(|v| column.value(v));
                                    if (fmt_hint == "hex"
                                        || key_val.contains("controlword")
                                        || key_val == "statusword")
                                        && let Some(f) = num_v
                                    {
                                        let u = f.round().max(0.0) as u64;
                                        return if entry_ty == "u32" {
                                            (format!("0x{u:08X}"), true)
                                        } else {
                                            (format!("0x{u:04X}"), true)
                                        };
                                    }
                                    if let Some(map) = enum_opts.as_object()
                                        && !map.is_empty()
                                        && let Some(f) = num_v
                                    {
                                        let k_int = (f.round() as i64).to_string();
                                        if let Some(lbl_s) = map.get(&k_int).and_then(Value::as_str)
                                        {
                                            return (
                                                lbl_s.to_owned(),
                                                crate::ui::canvas_plot::is_lcd_text(lbl_s),
                                            );
                                        }
                                    }
                                    if let Some(f) = num_v {
                                        if matches!(
                                            entry_ty.as_str(),
                                            "u8" | "i8" | "u16" | "i16" | "u32" | "i32"
                                        ) {
                                            (format!("{:.0}", f.round()), true)
                                        } else {
                                            (format!("{f:.3}"), true)
                                        }
                                    } else {
                                        let s = format_enum_or_value(&raw_v, None);
                                        let out = if s == "-" { "---".into() } else { s };
                                        let use_lcd = crate::ui::canvas_plot::is_lcd_text(&out);
                                        (out, use_lcd)
                                    }
                                })
                            });

                            let spark_w = signal(132.0_f32);
                            let display_w = signal(148.0_f32);

                            let value_column = || {
                                view()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .w(relative(0.55))
                                    .max_w(px(198.))
                                    .min_w(px(0.))
                            };
                            let label = view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1p5()
                                .min_w(px(0.0))
                                .child(
                                    view()
                                        .relative()
                                        .size(px(7.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .flex_shrink_0()
                                        .child(dynamic(move || {
                                            let vis = scope_active.get();
                                            view()
                                                .relative()
                                                .size(px(if vis { 7.0 } else { 5.5 }))
                                                .when(vis, |d| {
                                                    d.child(
                                                        view()
                                                            .pointer_events(PointerEvents::None)
                                                            .absolute()
                                                            .inset(px(-2.0))
                                                            .rounded_full()
                                                            .bg(ch_col.opacity(0.26)),
                                                    )
                                                })
                                                .child(
                                                    view()
                                                        .size(px(if vis { 7.0 } else { 5.5 }))
                                                        .rounded_full()
                                                        .bg(ch_col)
                                                        .opacity(if vis || !scope_tog {
                                                            1.0
                                                        } else {
                                                            0.45
                                                        }),
                                                )
                                        })),
                                )
                                .child(
                                    text(lbl)
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(pal::TEXT_PRIMARY),
                                );
                            let header_label = if crate::ui::state::PositionView::axis(&turn_key)
                                .is_some()
                            {
                                value_column()
                                    .justify_between()
                                    .gap_1p5()
                                    .child(label)
                                    .child(super::scope::position_turn_switch(&c_tbl, &turn_key))
                                    .into_element()
                            } else {
                                label.into_element()
                            };

                            let card_inner = view()
                        .app_class("shadow-2xs hover:shadow-xs transition-all duration-150 ease-out")
                        .flex()
                        .flex_col()
                        .w_full()
                        .p(px(6.0))
                        .gap_1()
                        .rounded(px(7.0))
                        .bg(pal::card_bg())
                        .border(px(1.5))
                        .border_color(move || {
                            if scope_active.get() {
                                ch_col.opacity(0.85)
                            } else {
                                pal::BORDER
                            }
                        })
                        .when(scope_tog, |v| {
                            c_tbl
                                .pdo_drag
                                .source(v, &c_tbl, drag_key, drag_label)
                                .cursor(Cursor::Pointer)
                                .hover(|h| h.bg(pal::HOVER_WHISPER))
                                .on_press(move || {
                                    let panel = c_card.active_scope();
                                    let action =
                                        json!({"op":"toggle_channel", "channel":key_press});
                                    if let Some(ref id) = panel
                                        && let Some(handler) =
                                            c_card.scope_controls.borrow().get(id).cloned()
                                    {
                                        let _ = handler(&action);
                                    }
                                    if panel.as_deref().is_none_or(|id| {
                                        c_card.scope_target().is_some_and(|(_, base)| id == base)
                                    }) {
                                        c_card.call_rtscope(json!({
                                            "action":"toggle_channel", "channel":key_press
                                        }));
                                    }
                                })
                        })
                        .child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .gap_1p5()
                                .child(header_label)
                                .when(!unit.is_empty(), |r| {
                                    let unit_hdr = unit.clone();
                                    r.child(dynamic(move || {
                                        text(display_units.get().label_for(&unit_hdr))
                                            .text_xs()
                                            .font_family(pal::FONT_MONO)
                                            .text_color(pal::TEXT_MUTED)
                                            .into_element()
                                    }))
                                }),
                        )
                        .child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .w_full()
                                .h(px(48.0))
                                .gap(px(6.0))
                                .child(
                                    value_column()
                                        .justify_end()
                                        .h_full()
                                        .px_1p5()
                                        .overflow_hidden()
                                        .on_layout(
                                            move |b: &nsh_core::geometry::Bounds<
                                                nsh_core::geometry::Points,
                                            >| {
                                                let w = b.size.width.0;
                                                if (display_w.get_untracked() - w).abs() >= 1.0 {
                                                    display_w.set(w);
                                                }
                                            },
                                        )
                                        .rounded(px(5.0))
                                        .app_class("transition-colors duration-150 ease-out")
                                        .bg(tile_bg_col)
                                        .border_2()
                                        .border_color(move || {
                                            if scope_active.get() {
                                                ch_col
                                            } else {
                                                AdaptiveColor::TRANSPARENT
                                            }
                                        })
                                        .child(dynamic(move || {
                                            let (txt, use_lcd) = val_memo.get();
                                            if use_lcd {
                                                let units: f32 = txt
                                                    .chars()
                                                    .map(|ch| {
                                                        if matches!(ch, '.' | ':') {
                                                            0.35
                                                        } else {
                                                            0.62
                                                        }
                                                    })
                                                    .sum();
                                                let font_sz = ((display_w.get() - 16.)
                                                    / units.max(1.))
                                                .clamp(12., 38.);
                                                text(txt)
                                                    .font_family(pal::FONT_LCD)
                                                    .text_size(px(font_sz))
                                                    .letter_spacing(px(0.5))
                                                    .whitespace_nowrap()
                                                    .text_color(pal::TEXT_PRIMARY)
                                                    .into_element()
                                            } else {
                                                text(txt)
                                                    .font_family(pal::FONT_UI)
                                                    .text_size(px(16.))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .whitespace_nowrap()
                                                    .text_color(pal::TEXT_PRIMARY)
                                                    .into_element()
                                            }
                                        })),
                                )
                                .child(
                                    view()
                                        .flex_1()
                                        .min_w(px(24.0))
                                        .h_full()
                                        .on_layout(
                                            move |b: &nsh_core::geometry::Bounds<
                                                nsh_core::geometry::Points,
                                            >| {
                                                let w = b.size.width.0.max(24.0);
                                                if (w - spark_w.get_untracked()).abs() >= 1.5 {
                                                    spark_w.set(w);
                                                }
                                            },
                                        )
                                        .child(
                                            canvas(move || {
                                                let _ = scope_gen_sig.get();
                                                let units = display_units.get();
                                                let disp_unit = units.label_for(&unit_paint);
                                                let pts = scope_buf_spark.borrow().sparkline(
                                                    &key_spark,
                                                    spark_w.get().round() as usize,
                                                    position_view.get(),
                                                    units,
                                                );
                                                paint_pdo_sparkline_canvas(
                                                    spark_w.get(),
                                                    48.0,
                                                    &disp_unit,
                                                    &pts,
                                                    idx,
                                                    None,
                                                    dark(),
                                                )
                                            })
                                            .w_full()
                                            .h_full(),
                                        ),
                                ),
                        );

                            list = list.child(card_inner);
                        }
                    }
                    scroll()
                        .flex_1()
                        .w_full()
                        .min_h(px(0.0))
                        .child(list)
                        .into_element()
                })),
        )
        .into_element()
}
