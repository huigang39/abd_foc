use super::*;

pub(super) fn render_device_table(
    ctx: &StudioCtx,
    block: &Value,
    compact: bool,
    source: &str,
) -> AnyElement {
    let offline = source == "offline";
    let can_store = source == "firmware";
    let fast = ctx.link_fast;
    let enabled = computed(move || {
        let state = fast.get();
        !offline
            && (state["enabled"] == true
                || state["workflows"]
                    .as_array()
                    .is_some_and(|list| list.iter().any(|wf| wf["phase"] == "running")))
    });
    let entries_path = if offline {
        "$code/sdoPreview"
    } else {
        block["entriesPath"].as_str().unwrap_or("$link/sdoEntries")
    }
    .to_owned();
    let workspace = block["navigationWorkspace"]
        .as_str()
        .unwrap_or("")
        .to_owned();
    let search_ph = block["searchPlaceholder"]
        .as_str()
        .unwrap_or("搜索参数 / 索引…")
        .to_owned();
    let c = ctx.clone();
    let entries = computed(move || {
        with_tracked_data(&c, false, false, |dc| {
            let mut rows = dc.rows(&entries_path).to_vec();
            let workbench = c.workbench.get();
            order_entries(&mut rows, &dc.code["sdoPreview"], &workbench, &workspace);
            rows.retain(|entry| visible_sdo_entry(entry, offline));
            if !rows.is_empty() {
                layout_entries(&mut rows, &workbench, &workspace, dc.code, |when| {
                    dc.eval_when(when)
                });
            }
            Rc::new(rows)
        })
    });
    let group = ctx.sdo_group;
    let layer = ctx.sdo_layer;
    let query = ctx.sdo_search;
    let active = computed(move || {
        let selected = group.get();
        if selected == "全部" {
            return selected;
        }
        let rows = entries.get();
        rows.iter()
            .find(|e| module(e).1 == selected || heading(e) == selected)
            .map(|e| module(e).1.to_owned())
            .unwrap_or_else(|| "全部".to_owned())
    });
    let nav = computed(move || navigation(&entries.get()));
    let c_nav = ctx.clone();
    let c_tbl = ctx.clone();
    let c_sdo_pick = ctx.clone();
    let search = command_search_box(
        ctx.sdo_search,
        search_ph,
        if compact { 178. } else { 228. },
        None,
        None,
        None,
        move || {
            let arr = entries.get();
            arr.iter()
                .map(|e| {
                    let id = e["id"].as_str().unwrap_or("").to_owned();
                    let lbl = e["label"].as_str().unwrap_or(&id).to_owned();
                    let grp = module(e).1.to_owned();
                    let sec = heading(e).to_owned();
                    let idx_s = e["index"].as_str().unwrap_or("").to_owned();
                    let heading = if sec.is_empty() || sec == grp {
                        grp.clone()
                    } else {
                        format!("{grp} · {sec}")
                    };
                    CommandSearchEntry {
                        id: format!("{grp}||{lbl}"),
                        label: lbl,
                        group: heading,
                        icon: Some("sdo"),
                        hint: idx_s.clone(),
                        keywords: vec![id, grp, sec, idx_s],
                        disabled: false,
                        checked: false,
                    }
                })
                .collect()
        },
        move |picked| {
            if let Some((grp, lbl)) = picked.split_once("||") {
                c_sdo_pick.sdo_layer.set("全部".into());
                c_sdo_pick.sdo_group.set(grp.to_owned());
                c_sdo_pick.sdo_search.set(lbl.to_owned());
            }
        },
    );
    let cr = ctx.clone();
    let cs = ctx.clone();
    let ct = ctx.clone();
    let header = view()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .w_full()
        .min_h(px(40.))
        .px_3p5()
        .py_1()
        .gap_2()
        .flex_shrink_0()
        .bg(pal::CARD_BG)
        .border_b_1()
        .border_color(pal::BORDER)
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .when(!compact, |row| {
                    row.child(dynamic(move || {
                        let name = active.get();
                        let icon = entries
                            .get()
                            .iter()
                            .find(|e| module(e).1 == name)
                            .map(|e| module(e).2.to_owned())
                            .unwrap_or_else(|| "sdo".into());
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(icon_svg(&icon, 15.).text_color(pal::TEXT_PRIMARY))
                            .child(
                                text(if name == "全部" {
                                    "全部参数".into()
                                } else {
                                    name
                                })
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::TEXT_PRIMARY),
                            )
                            .into_element()
                    }))
                })
                .child(search),
        )
        .when(!offline, |bar| {
            bar.child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .child(action_btn(
                        "读取",
                        Some("upload"),
                        BtnTone::Outline,
                        false,
                        move || cr.call_rtlink("sdo.refresh", json!({}), Some("已读取设备参数")),
                    ))
                    .child(action_btn(
                        "保存到 Flash",
                        Some("download"),
                        BtnTone::Primary,
                        !can_store,
                        move || {
                            cs.call_rtlink(
                                "sdo.save_flash",
                                json!({}),
                                Some("SDO 参数已保存到 Flash，重启后生效"),
                            )
                        },
                    ))
                    .child(action_btn(
                        "重置",
                        Some("rotate-ccw"),
                        BtnTone::Outline,
                        !can_store,
                        move || {
                            ct.call_rtlink(
                                "sdo.restore_defaults",
                                json!({}),
                                Some("已暂存固件默认参数，保存到 Flash 并重启后生效"),
                            )
                        },
                    )),
            )
        });
    view()
        .flex()
        .flex_col()
        .size_full()
        .bg(pal::APP_BG)
        .child(header)
        .when(can_store, |page| {
            page.child(
                view()
                    .px_3()
                    .py_1()
                    .text_xs()
                    .text_color(pal::TEXT_SECONDARY)
                    .child("SDO 参数保存到 Flash 后重启生效。控制面板调参仅本次运行有效。"),
            )
        })
        .child(
            view()
                .flex()
                .flex_row()
                .flex_1()
                .w_full()
                .min_h(px(0.))
                .overflow_hidden()
                .child(
                    view()
                        .w(px(if compact { 144. } else { 188. }))
                        .h_full()
                        .flex_shrink_0()
                        .border_r_1()
                        .border_color(pal::SIDEBAR_BORDER)
                        .child(dynamic(move || {
                            settings_navigation(&c_nav, "", "sdo", &nav.get(), active, move |page| {
                                layer.set("全部".into());
                                group.set(page);
                                query.set(String::new());
                            })
                        })),
                )
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.))
                        .h_full()
                        .child(dynamic(move || {
                            let rows = entries.get();
                            let selected = active.get();
                            let category = layer.get();
                            let q = query.get().trim().to_ascii_lowercase();
                            let motor_enabled = enabled.get();
                            let mut buckets: Vec<(&str, &str, Vec<&Value>)> = Vec::new();
                            for e in rows
                                .iter()
                                .filter(|e| matches_filter(e, &category, &selected, &q))
                            {
                                let page = module(e).1;
                                let title = heading(e);
                                if let Some(bucket) =
                                    buckets.iter_mut().find(|b| b.0 == page && b.1 == title)
                                {
                                    bucket.2.push(e);
                                } else {
                                    buckets.push((page, title, vec![e]));
                                }
                            }
                            if buckets.is_empty() {
                                let msg = if rows.is_empty() && offline {
                                    "当前工程没有可预览的运行参数"
                                } else if rows.is_empty() {
                                    "当前固件没有可在线调整的参数"
                                } else {
                                    "没有匹配的参数"
                                };
                                return view()
                                    .p_4()
                                    .child(text(msg).text_sm().text_color(pal::TEXT_MUTED))
                                    .into_element();
                            }
                            let toc = PageTocRegistry::new();
                            let mut col = view()
                                .flex()
                                .flex_col()
                                .w_full()
                                .max_w(px(1080.))
                                .gap_3p5()
                                .p(px(if compact { 8. } else { 16. }));
                            let use_toc = !compact && buckets.len() > 1;
                            for (idx, (_, title, items)) in buckets.into_iter().enumerate() {
                                provide_context(toc.for_block(idx as u32));
                                let mut body = view().flex().flex_col().gap_2().w_full();
                                let mut table = Vec::with_capacity(items.len());
                                let mut reference_only = offline;
                                for entry in items {
                                    if let Some(block) = entry.get("projectBlock") {
                                        body = body.child(render_block(&c_tbl, block));
                                    } else if let Some(field) = entry.get("projectSelection") {
                                        body = body.child(render_schema_descriptor_control(&c_tbl, field, false));
                                    } else if let Some(field) = entry.get("projectSchema") {
                                        append_schema_rows(&mut table, &c_tbl, [field], false);
                                    } else if let Some(field) = entry.get("projectField") {
                                        let label = field["label"].as_str().unwrap_or_default();
                                        let label = c_tbl.with_data_untracked(|dc| dc.interpolate(label));
                                        let index = entry["index"].as_str().map(str::to_owned);
                                        table.push(template_parameter_row(&c_tbl, field, label, index, false));
                                        reference_only = false;
                                    } else {
                                        table.push(parameter_row(&c_tbl, entry, offline, motor_enabled));
                                    }
                                }
                                if !table.is_empty() {
                                    reference_only &= table.iter().all(|r| r.index.is_some());
                                    body = body.child(parameter_table(
                                        table,
                                        ParameterColumns::Indexed { compact },
                                        if reference_only { "参考值" } else { "数值" },
                                    ));
                                }
                                col = col.child(section_card(
                                    title.to_owned(),
                                    "",
                                    None,
                                    body.into_element(),
                                ));
                            }
                            view()
                                .flex()
                                .flex_row()
                                .size_full()
                                .min_w(px(0.))
                                .min_h(px(0.))
                                .child(scroll().flex_1().min_w(px(0.)).h_full().child(
                                    view().flex().flex_col().items_center().w_full().child(col),
                                ))
                                .when(use_toc, |v| v.child(render_page_toc_rail(toc)))
                                .into_element()
                        })),
                ),
        )
        .into_element()
}

fn parameter_row(
    c_tbl: &StudioCtx,
    entry: &Value,
    offline: bool,
    motor_enabled: bool,
) -> ParameterRow {
    let key = entry["id"].as_str().unwrap_or("").to_owned();
    let lbl = entry["label"].as_str().unwrap_or(&key).to_owned();
    let unit = entry["unit"].as_str().unwrap_or("").to_owned();
    let min = entry["min"].as_f64();
    let excl = entry["exclusiveMin"].as_bool().unwrap_or(false);
    let max = entry["max"].as_f64();
    let opts_obj = entry["options"].as_object();
    let has_enum = opts_obj.is_some_and(|m| !m.is_empty());
    let range_txt = if has_enum {
        "-".into()
    } else {
        format_range_bounds(min, excl, max)
    };
    let cur_val = &entry["value"];
    let locked = motor_enabled && entry["requiresDisabled"] == true;
    let editable = !offline && is_live_entry(entry) && !locked;

    let val_cell = if offline {
        let mut label = if entry["readback"] == true {
            "暂无设备读数".to_owned()
        } else {
            format_enum_or_value(cur_val, Some(&entry["options"]))
        };
        if entry["readback"] != true && !unit.is_empty() && cur_val.is_number() && !has_enum {
            label.push(' ');
            label.push_str(&unit);
        }
        text(label)
            .app_class("tabular-nums")
            .text_xs()
            .text_color(pal::TEXT_PRIMARY)
            .into_element()
    } else if editable {
        if let Some(map) = opts_obj.filter(|m| !m.is_empty()) {
            let dd_opts: Vec<Value> = map
                .iter()
                .map(|(k, v)| {
                    let val_v = k
                        .parse::<i64>()
                        .map(|i| json!(i))
                        .unwrap_or_else(|_| json!(k));
                    json!({
                        "value": val_v,
                        "label": v.as_str().unwrap_or(k)
                    })
                })
                .collect();
            let c_wr = c_tbl.clone();
            let k_wr = key.clone();
            dropdown_select(cur_val, &dd_opts, "-", 360.0, move |v| {
                c_wr.call_rtlink(
                    "sdo.write",
                    json!({"key": k_wr, "value": v}),
                    Some("已暂存并读回 SDO 参数"),
                );
            })
        } else {
            let c_wr = c_tbl.clone();
            let k_wr = key.clone();
            let num_v = cur_val
                .as_f64()
                .or_else(|| cur_val.as_bool().map(|b| if b { 1.0 } else { 0.0 }));
            num_input_box(num_v, &unit, min, excl, max, false, move |n| {
                c_wr.call_rtlink(
                    "sdo.write",
                    json!({"key": k_wr, "value": n}),
                    Some("已暂存并读回 SDO 参数"),
                );
            })
        }
    } else if !has_enum && let Some(num_v) = cur_val.as_f64() {
        num_input_box(Some(num_v), &unit, min, excl, max, true, |_| {})
    } else {
        let clean_disp = format_enum_or_value(cur_val, Some(&entry["options"]));
        view()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .max_w(px(360.0))
            .h(px(30.0))
            .px_2p5()
            .rounded(px(7.0))
            .bg(pal::MUTED_BG)
            .border_1()
            .border_color(pal::BORDER)
            .child(text(clean_disp).text_xs().text_color(pal::TEXT_SECONDARY))
            .into_element()
    };

    ParameterRow {
        index: Some(
            entry["index"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or("—")
                .to_owned(),
        ),
        name: lbl,
        field: val_cell,
        range: range_txt,
        disabled: locked,
    }
}
