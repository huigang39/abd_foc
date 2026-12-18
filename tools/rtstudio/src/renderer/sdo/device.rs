use super::*;
use crate::state::sdo::{SdoAction, grouped_label};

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
    let active = selected_page(entries, group);
    let c_sdo_pick = ctx.clone();
    let search_width = signal(178_f32);
    let search = view()
        .flex_1()
        .min_w(px(0.))
        .h(px(30.))
        .on_layout(
            move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                let w = b.size.width.0.floor().max(1.);
                if w != search_width.get_untracked() {
                    search_width.set(w);
                }
            },
        )
        .child(dynamic(move || {
            let c_sdo_pick = c_sdo_pick.clone();
            command_search_box(
                query,
                search_ph.clone(),
                search_width.get(),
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
            )
        }));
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
        .bg(pal::card_bg())
        .border_b_1()
        .border_color(pal::BORDER)
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .flex_1()
                .min_w(px(if compact { 110. } else { 245. }))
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
                    .flex_shrink_0()
                    .child(action_btn(
                        "读取",
                        Some("upload"),
                        BtnTone::Outline,
                        false,
                        move || SdoAction::Read.send(&cr, json!({})),
                    ))
                    .child(dynamic(move || {
                        let cs = cs.clone();
                        let pending = cs.link_full.get()["sdoEntries"].as_array()
                            .is_some_and(|rows| rows.iter().any(|row| row["modified"] == true));
                        action_btn(
                            "写入",
                            Some("download"),
                            if pending { BtnTone::Primary } else { BtnTone::Outline },
                            !can_store,
                            move || SdoAction::Write.send(&cs, json!({})),
                        )
                    }))
                    .child(action_btn(
                        "重置",
                        Some("rotate-ccw"),
                        BtnTone::Outline,
                        !can_store,
                        move || SdoAction::Reset.send(&ct, json!({})),
                    )),
            )
        });
    view()
        .flex()
        .flex_col()
        .size_full()
        .bg(pal::app_bg())
        .child(header)
        .child(grouped_body(
            ctx,
            entries,
            active,
            group,
            layer,
            query,
            compact,
            Display::Device { offline, enabled },
        ))
        .into_element()
}

type Entries = Memo<Rc<Vec<Value>>>;

fn selected_page(entries: Entries, group: Signal<String>) -> Memo<String> {
    computed(move || {
        let selected = group.get();
        if selected == "全部" {
            return selected;
        }
        let rows = entries.get();
        rows.iter()
            .find(|e| module(e).1 == selected || heading(e) == selected)
            .map(|e| module(e).1.to_owned())
            .unwrap_or_else(|| "全部".to_owned())
    })
}

#[derive(Clone, Copy)]
enum Display {
    Device { offline: bool, enabled: Memo<bool> },
    Backup { calibration: Option<&'static str> },
}

fn grouped_body(
    ctx: &StudioCtx,
    entries: Entries,
    active: Memo<String>,
    group: Signal<String>,
    layer: Signal<String>,
    query: Signal<String>,
    compact: bool,
    display: Display,
) -> AnyElement {
    let offline = matches!(display, Display::Device { offline: true, .. });
    let stored = matches!(display, Display::Backup { .. });
    let calibration = match display {
        Display::Backup { calibration } => calibration,
        Display::Device { .. } => None,
    };
    let nav = computed(move || match display {
        Display::Backup { .. } => backup::backup_navigation(&entries.get(), calibration.is_some()),
        Display::Device { .. } => navigation(&entries.get()),
    });
    let c_nav = ctx.clone();
    let c_tbl = ctx.clone();
    view()
        .flex()
        .flex_row()
        .flex_1()
        .w_full()
        .min_h(px(0.))
        .overflow_hidden()
        .child(
            view()
                .w(px(if compact && !stored { 144. } else { 188. }))
                .h_full()
                .flex_shrink_0()
                .border_r_1()
                .border_color(pal::sidebar_border())
                .child(dynamic(move || {
                    settings_navigation(
                        &c_nav,
                        "",
                        if stored { "backup" } else { "sdo" },
                        &nav.get(),
                        active,
                        move |page| {
                            layer.set("全部".into());
                            group.set(page);
                            query.set(String::new());
                        },
                    )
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
                    let motor_enabled = match display {
                        Display::Device { enabled, .. } => enabled.get(),
                        Display::Backup { .. } => false,
                    };
                    let mut buckets: Vec<(&str, &str, Vec<&Value>)> = Vec::new();
                    if calibration.is_some() && q.is_empty() {
                        for (title, _) in backup::CALIBRATIONS {
                            if selected == "全部" || selected == title {
                                buckets.push((title, title, Vec::new()));
                            }
                        }
                    }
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
                        let msg = if stored {
                            "没有匹配的记录"
                        } else if rows.is_empty() && offline {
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
                        let source = items
                            .first()
                            .and_then(|row| row["backupSource"].as_str())
                            .map(|s| {
                                text(s.to_owned())
                                    .text_xs()
                                    .text_color(pal::TEXT_MUTED)
                                    .into_element()
                            });
                        if calibration.is_some() && title == backup::SUMMARY {
                            col = col.child(section_card(title.to_owned(), "", None, backup::summary(&items)));
                            continue;
                        }
                        if items.is_empty() {
                            let hint = if title == backup::TORQUE_ZERO.0 {
                                calibration.unwrap_or_default()
                            } else {
                                "此版本暂无记录"
                            };
                            body = body.child(text(hint).text_xs().text_color(pal::TEXT_MUTED));
                        }
                        for entry in items {
                            if stored {
                                table.push(backup_row(entry));
                            } else if let Some(block) = entry.get("projectBlock") {
                                body = body.child(render_block(&c_tbl, block));
                            } else if let Some(field) = entry.get("projectSelection") {
                                body = body
                                    .child(render_schema_descriptor_control(&c_tbl, field, false));
                            } else if let Some(field) = entry.get("projectSchema") {
                                append_schema_rows(&mut table, &c_tbl, [field], false);
                            } else if let Some(field) = entry.get("projectField") {
                                let label = field["label"].as_str().unwrap_or_default();
                                let label = c_tbl.with_data_untracked(|dc| dc.interpolate(label));
                                let index = entry["index"].as_str().map(str::to_owned);
                                table.push(template_parameter_row(
                                    &c_tbl, field, label, index, false,
                                ));
                                reference_only = false;
                            } else {
                                table.push(parameter_row(&c_tbl, entry, offline, motor_enabled));
                            }
                        }
                        if !table.is_empty() {
                            for row in &mut table {
                                let short = grouped_label(title, &row.name);
                                if short != row.name {
                                    row.name = short.to_owned();
                                }
                            }
                            reference_only &= table.iter().all(|r| r.index.is_some());
                            body = body.child(parameter_table(
                                table,
                                if stored {
                                    ParameterColumns::Stored { compact }
                                } else {
                                    ParameterColumns::Indexed { compact }
                                },
                                if stored {
                                    "保存值"
                                } else if reference_only {
                                    "参考值"
                                } else {
                                    "数值"
                                },
                            ));
                        }
                        col = col.child(section_card(
                            title.to_owned(),
                            "",
                            source,
                            body.into_element(),
                        ));
                    }
                    view()
                        .flex()
                        .flex_row()
                        .size_full()
                        .min_w(px(0.))
                        .min_h(px(0.))
                        .child(
                            scroll()
                                .flex_1()
                                .min_w(px(0.))
                                .h_full()
                                .child(view().flex().flex_col().items_center().w_full().child(col)),
                        )
                        .when(use_toc, |v| v.child(render_page_toc_rail(toc)))
                        .into_element()
                })),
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
                SdoAction::Stage.send(&c_wr, json!({"key": k_wr, "value": v}));
            })
        } else {
            let c_wr = c_tbl.clone();
            let k_wr = key.clone();
            let num_v = cur_val
                .as_f64()
                .or_else(|| cur_val.as_bool().map(|b| if b { 1.0 } else { 0.0 }));
            num_input_box(num_v, &unit, min, excl, max, false, move |n| {
                SdoAction::Stage.send(&c_wr, json!({"key": k_wr, "value": n}));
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

mod backup;
use backup::backup_row;
pub use backup::render_backup_table;
