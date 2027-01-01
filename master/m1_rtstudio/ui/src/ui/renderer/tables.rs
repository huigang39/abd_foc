use super::*;
use std::collections::{BTreeSet, HashMap};

#[derive(Clone)]
pub(super) struct SdoInlineTable {
    pub(super) by_index: Rc<HashMap<String, Value>>,
    pub(super) offline: bool,
    pub(super) motor_enabled: bool,
    pub(super) compact: bool,
    pub(super) query: String,
}

#[derive(Clone)]
struct DetailCard {
    title: String,
    fields: Vec<Value>,
}

fn collect_detail_cards(cards: &[Value]) -> HashMap<String, DetailCard> {
    cards
        .iter()
        .filter_map(|card| {
            let id = card["id"].as_str()?;
            let fields = card["fields"].as_array()?;
            if fields.is_empty() {
                return None;
            }
            Some((
                id.to_owned(),
                DetailCard {
                    title: card["title"].as_str().unwrap_or_default().to_owned(),
                    fields: fields.clone(),
                },
            ))
        })
        .collect()
}

fn field_matches_sdo_query(field: &Value, sdo: &SdoInlineTable, q: &str) -> bool {
    if [field["label"].as_str(), field["sdoIndex"].as_str()]
        .into_iter()
        .flatten()
        .any(|s| s.to_ascii_lowercase().contains(q))
    {
        return true;
    }
    field["sdoIndex"]
        .as_str()
        .unwrap_or_default()
        .lines()
        .filter_map(|idx| sdo.by_index.get(idx))
        .any(|entry| {
            [
                entry["index"].as_str(),
                entry["label"].as_str(),
                entry["id"].as_str(),
                entry["group"].as_str(),
            ]
            .into_iter()
            .flatten()
            .any(|s| s.to_ascii_lowercase().contains(q))
        })
}

fn filter_sdo_rows(
    rows: &[Value],
    details: Option<&HashMap<String, DetailCard>>,
    sdo: &SdoInlineTable,
) -> (Vec<Value>, BTreeSet<String>, bool) {
    let q = sdo.query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return (rows.to_vec(), BTreeSet::new(), false);
    }
    let mut matched_rows = Vec::new();
    let mut auto_expand = BTreeSet::new();
    for row in rows {
        let id = row["id"].as_str().unwrap_or("");
        let detail = details.and_then(|map| map.get(id));
        let detail_matched = detail.is_some_and(|d| {
            d.title.to_ascii_lowercase().contains(&q)
                || d.fields.iter().any(|f| field_matches_sdo_query(f, sdo, &q))
        });
        let header_matched = [
            "codeHex",
            "displayName",
            "reason",
            "group",
            "subgroup",
            "childGroup",
        ]
        .into_iter()
        .filter_map(|k| row[k].as_str())
        .any(|s| s.to_ascii_lowercase().contains(&q));
        if header_matched || detail_matched {
            matched_rows.push(row.clone());
            if detail_matched && !id.is_empty() {
                auto_expand.insert(id.to_owned());
            }
        }
    }
    if matched_rows.is_empty() {
        (rows.to_vec(), BTreeSet::new(), false)
    } else {
        (matched_rows, auto_expand, true)
    }
}

fn build_sdo_detail_param_table(
    ctx: &StudioCtx,
    detail: &DetailCard,
    sdo: &SdoInlineTable,
    compact: bool,
) -> AnyElement {
    let mut rows = Vec::with_capacity(detail.fields.len());
    for f in &detail.fields {
        let mut matched = false;
        for idx in f["sdoIndex"].as_str().unwrap_or_default().lines() {
            if let Some(entry) = sdo.by_index.get(idx) {
                matched = true;
                let mut row = super::sdo::parameter_row(ctx, entry, sdo.offline, sdo.motor_enabled);
                let short = crate::ui::state::sdo::grouped_label(&detail.title, &row.name);
                if short != row.name {
                    row.name = short.to_owned();
                }
                rows.push(row);
            }
        }
        if !matched {
            let mut editor = f.clone();
            if let Some(obj) = editor.as_object_mut() {
                obj.remove("sdoIndex");
            }
            append_schema_rows(&mut rows, ctx, [&editor], false);
        }
    }
    let reference_only = sdo.offline && rows.iter().all(|r| r.index.is_some());
    parameter_table(
        rows,
        ParameterColumns::Indexed { compact },
        if reference_only {
            "参考值"
        } else {
            "数值"
        },
    )
}

fn toggle_expanded(sig: Signal<BTreeSet<String>>, id: &str) {
    let mut set = sig.get_untracked();
    if !set.remove(id) {
        set.insert(id.to_owned());
    }
    sig.set(set);
}

pub(super) fn render_table_details_toggle(ctx: &StudioCtx, cards_path: &str) -> AnyElement {
    let path = cards_path.to_owned();
    let c = ctx.clone();
    dynamic(move || {
        let ids: Vec<String> = with_tracked_data(&c, false, false, |dc| {
            dc.rows(&path)
                .iter()
                .filter(|card| card["fields"].as_array().is_some_and(|f| !f.is_empty()))
                .filter_map(|card| card["id"].as_str().map(str::to_owned))
                .collect()
        });
        if ids.is_empty() {
            return view().into_element();
        }
        let expanded = c.fault_expanded.get();
        let open_count = ids.iter().filter(|id| expanded.contains(*id)).count();
        let all_open = open_count == ids.len();
        let sig = c.fault_expanded;
        let ids_collapse = ids.clone();
        view()
            .flex()
            .flex_row()
            .items_center()
            .gap_1p5()
            .child(action_btn(
                "收起全部",
                Some("minimize"),
                BtnTone::Ghost,
                open_count == 0,
                move || {
                    let mut next = sig.get_untracked();
                    for id in &ids_collapse {
                        next.remove(id);
                    }
                    sig.set(next);
                },
            ))
            .child(action_btn(
                "展开全部参数",
                Some("sliders"),
                BtnTone::Ghost,
                all_open,
                move || {
                    let mut next = sig.get_untracked();
                    for id in &ids {
                        next.insert(id.clone());
                    }
                    sig.set(next);
                },
            ))
            .into_element()
    })
    .into_element()
}

pub(super) fn render_data_table_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    render_data_table_inner(ctx, block, None)
}

pub(super) fn render_sdo_data_table_block(
    ctx: &StudioCtx,
    block: &Value,
    sdo: SdoInlineTable,
) -> AnyElement {
    render_data_table_inner(ctx, block, Some(sdo))
}

fn matches_row_filter(row: &Value, filter: Option<&(String, Value)>) -> bool {
    match filter {
        Some((key, expected)) => row.get(key.as_str()).is_some_and(|v| v == expected),
        None => true,
    }
}

fn render_group_heading(
    toc: Option<&PageTocRegistry>,
    sub_order: u32,
    depth: u8,
    title: String,
    level: u8,
) -> AnyElement {
    let base_fg = if level >= 2 {
        pal::TEXT_SECONDARY
    } else {
        pal::TEXT_PRIMARY
    };
    let weight = match level {
        0 => FontWeight::BOLD,
        1 => FontWeight::SEMIBOLD,
        _ => FontWeight::MEDIUM,
    };
    let font_px = match level {
        0 => 14.0,
        1 => 13.0,
        _ => 12.0,
    };
    let bar = match level {
        0 => view()
            .w(px(3.0))
            .h(px(14.0))
            .flex_shrink_0()
            .rounded_full()
            .bg(pal::brand_ink()),
        1 => view()
            .w(px(2.0))
            .h(px(11.0))
            .flex_shrink_0()
            .rounded_full()
            .bg(pal::TEXT_MUTED),
        _ => view()
            .w(px(2.0))
            .h(px(10.0))
            .flex_shrink_0()
            .rounded_full()
            .bg(pal::BORDER_STRONG),
    };
    let pad = |v: nsh_core::element::View| match level {
        0 => v.px_1p5().py_1().gap_2(),
        1 => v.pl_2p5().pr_1p5().pt_1p5().pb_0p5().gap_1p5(),
        _ => v.pl(px(20.0)).pr_1p5().pt_1().pb_0p5().gap_1p5(),
    };
    if let Some(reg) = toc {
        let entry_id = reg.alloc_id();
        let highlight = reg.highlight(entry_id);
        let blk_ord = reg.block_order;
        let anchor_ref = element_ref();
        let reg_layout = reg.clone();
        let reg_clean = reg.clone();
        let label_layout = title.clone();
        cleanup(move || {
            reg_clean.unregister(entry_id);
        });
        pad(view().flex().flex_row().items_center().w_full())
            .rounded(px(5.0))
            .bg(move || highlight.tint(pal::HOVER_CLEAR, pal::primary(), 0.28))
            .element_ref(&anchor_ref)
            .on_layout(
                move |_: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                    reg_layout.register_entry(
                        entry_id,
                        blk_ord,
                        sub_order,
                        depth,
                        None,
                        label_layout.clone(),
                        anchor_ref,
                    );
                },
            )
            .child(bar)
            .child(
                text(title)
                    .text_size(px(font_px))
                    .font_weight(weight)
                    .text_color(move || highlight.tint(base_fg, pal::brand_ink(), 1.0)),
            )
            .into_element()
    } else {
        pad(view().flex().flex_row().items_center().w_full())
            .child(bar)
            .child(
                text(title)
                    .text_size(px(font_px))
                    .font_weight(weight)
                    .text_color(base_fg),
            )
            .into_element()
    }
}

fn render_data_table_inner(
    ctx: &StudioCtx,
    block: &Value,
    sdo: Option<SdoInlineTable>,
) -> AnyElement {
    let rows_path = block["rowsPath"].as_str().unwrap_or("").to_owned();
    let detail_cards_path = block["detailCardsPath"].as_str().map(str::to_owned);
    let row_filter = block["filter"].as_object().and_then(|obj| {
        Some((
            obj.get("key")?.as_str()?.to_owned(),
            obj.get("value")?.clone(),
        ))
    });
    let empty_text = block["emptyText"].as_str().map(str::to_owned);
    let cols = block["columns"].as_array().cloned().unwrap_or_default();
    let c = ctx.clone();
    let group_by = block["groupBy"].as_str().map(str::to_owned);
    let group_tabs = block["groupTabs"].as_bool().unwrap_or(false);
    let subgroup_by = block["subgroupBy"].as_str().map(str::to_owned);
    let child_group_by = block["childGroupBy"].as_str().map(str::to_owned);
    let saved_toc = use_context::<PageTocRegistry>();
    let reorder = block["reorderable"] == true;
    let reorder_op = block["reorderOp"]
        .as_str()
        .unwrap_or("move_fault_bit")
        .to_owned();
    let min_width = block["minWidth"].as_f64().unwrap_or_default() as f32;
    let detail_compact = sdo.as_ref().is_some_and(|s| s.compact) && min_width <= 0.0;
    let active_group = signal(String::new());

    dynamic(move || {
        if let Some(toc) = &saved_toc {
            provide_context(toc.clone());
        }
        let table = with_tracked_data(&c, false, false, |dc| {
            let base_rows: Vec<Value> = dc
                .rows(&rows_path)
                .iter()
                .filter(|row| matches_row_filter(row, row_filter.as_ref()))
                .cloned()
                .collect();
            let details = detail_cards_path
                .as_deref()
                .map(|path| collect_detail_cards(dc.rows(path)));
            let (filtered_rows, auto_expand, is_filtered) = match &sdo {
                Some(overlay) => filter_sdo_rows(&base_rows, details.as_ref(), overlay),
                None => (base_rows, BTreeSet::new(), false),
            };
            let rows = filtered_rows.as_slice();
            if rows.is_empty() {
                return empty_state("table", empty_text.as_deref().unwrap_or("暂无数据"));
            }
            let allow_reorder = reorder && !is_filtered;
            let Some(key) = group_by.as_deref() else {
                return build_table_view(
                    &c,
                    &cols,
                    rows,
                    allow_reorder.then_some(reorder_op.as_str()),
                    details.as_ref(),
                    sdo.as_ref(),
                    &auto_expand,
                    detail_compact,
                );
            };
            let toc_for_groups = saved_toc.as_ref();
            if group_tabs && subgroup_by.is_none() {
                let mut group_order: Vec<(String, usize)> = Vec::new();
                for row in rows {
                    let g = row[key].as_str().unwrap_or("其他").to_owned();
                    if let Some((_, cnt)) = group_order.iter_mut().find(|(name, _)| *name == g) {
                        *cnt += 1;
                    } else {
                        group_order.push((g, 1));
                    }
                }
                if group_order.len() > 1 {
                    let selected_raw = active_group.get();
                    let effective = if selected_raw == "__all__"
                        || group_order.iter().any(|(name, _)| *name == selected_raw)
                    {
                        selected_raw
                    } else {
                        group_order[0].0.clone()
                    };
                    let mut segments: Vec<crate::ui::widgets::Segment> =
                        Vec::with_capacity(group_order.len() + 1);
                    let all_label = format!("全部 ({})", rows.len());
                    segments.push(crate::ui::widgets::Segment::new(
                        "__all__",
                        &all_label,
                        Some("grid"),
                        false,
                    ));
                    for (name, cnt) in &group_order {
                        let short = name.split(" (").next().unwrap_or(name).trim();
                        let label = format!("{short} ({cnt})");
                        let icon = if short.contains("下行") || short.contains("Rx") {
                            Some("download")
                        } else if short.contains("上行") || short.contains("Tx") {
                            Some("upload")
                        } else if short.contains("协议") || short.contains("标识") {
                            Some("cpu")
                        } else if short.contains("调试") || short.contains("邮箱") {
                            Some("sliders")
                        } else {
                            crate::ui::theme::tab_icon(short)
                        };
                        segments.push(crate::ui::widgets::Segment::new(
                            name.as_str(),
                            &label,
                            icon,
                            false,
                        ));
                    }
                    let sel_for_tabs = effective.clone();
                    let tab_bar = crate::ui::widgets::segment_tabs(
                        move || sel_for_tabs.clone(),
                        segments,
                        true,
                        true,
                        false,
                        move |next| active_group.set(next),
                    );
                    let table_body = if effective == "__all__" {
                        build_single_level_grouped_table_view(
                            &c,
                            &cols,
                            rows,
                            key,
                            toc_for_groups,
                            allow_reorder.then_some(reorder_op.as_str()),
                            details.as_ref(),
                            sdo.as_ref(),
                            &auto_expand,
                            detail_compact,
                        )
                    } else {
                        let visible: Vec<Value> = rows
                            .iter()
                            .filter(|r| r[key].as_str().unwrap_or("其他") == effective)
                            .cloned()
                            .collect();
                        build_table_view(
                            &c,
                            &cols,
                            &visible,
                            allow_reorder.then_some(reorder_op.as_str()),
                            details.as_ref(),
                            sdo.as_ref(),
                            &auto_expand,
                            detail_compact,
                        )
                    };
                    return view()
                        .flex()
                        .flex_col()
                        .w_full()
                        .gap_2p5()
                        .child(view().w_full().child(tab_bar))
                        .child(table_body)
                        .into_element();
                }
            }
            if subgroup_by.is_none() {
                return build_single_level_grouped_table_view(
                    &c,
                    &cols,
                    rows,
                    key,
                    toc_for_groups,
                    allow_reorder.then_some(reorder_op.as_str()),
                    details.as_ref(),
                    sdo.as_ref(),
                    &auto_expand,
                    detail_compact,
                );
            }
            let mut sub_order = 0u32;
            let mut groups = view().flex().flex_col().w_full().gap_4();
            for group in rows.chunk_by(|a, b| a[key] == b[key]) {
                let group_title = group[0][key].as_str().unwrap_or("其他").to_owned();
                sub_order += 1;
                let mut section =
                    view()
                        .flex()
                        .flex_col()
                        .w_full()
                        .gap_2()
                        .child(render_group_heading(
                            toc_for_groups,
                            sub_order,
                            1,
                            group_title,
                            0,
                        ));
                if let Some(sub) = subgroup_by.as_deref() {
                    for part in group.chunk_by(|a, b| a[sub] == b[sub]) {
                        if let Some(title) = part[0][sub].as_str() {
                            sub_order += 1;
                            section = section.child(render_group_heading(
                                toc_for_groups,
                                sub_order,
                                2,
                                title.to_owned(),
                                1,
                            ));
                        }
                        if let Some(child_key) = child_group_by.as_deref()
                            && part
                                .iter()
                                .any(|row| row[child_key].as_str().is_some_and(|s| !s.is_empty()))
                        {
                            for child in part.chunk_by(|a, b| a[child_key] == b[child_key]) {
                                if let Some(child_title) =
                                    child[0][child_key].as_str().filter(|s| !s.is_empty())
                                {
                                    sub_order += 1;
                                    section = section.child(render_group_heading(
                                        toc_for_groups,
                                        sub_order,
                                        3,
                                        child_title.to_owned(),
                                        2,
                                    ));
                                }
                                section = section.child(build_table_view(
                                    &c,
                                    &cols,
                                    child,
                                    allow_reorder.then_some(reorder_op.as_str()),
                                    details.as_ref(),
                                    sdo.as_ref(),
                                    &auto_expand,
                                    detail_compact,
                                ));
                            }
                        } else {
                            section = section.child(build_table_view(
                                &c,
                                &cols,
                                part,
                                allow_reorder.then_some(reorder_op.as_str()),
                                details.as_ref(),
                                sdo.as_ref(),
                                &auto_expand,
                                detail_compact,
                            ));
                        }
                    }
                } else {
                    section = section.child(build_table_view(
                        &c,
                        &cols,
                        group,
                        allow_reorder.then_some(reorder_op.as_str()),
                        details.as_ref(),
                        sdo.as_ref(),
                        &auto_expand,
                        detail_compact,
                    ));
                }
                groups = groups.child(section);
            }
            groups.into_element()
        });
        if min_width > 0.0 {
            scroll()
                .horizontal()
                .w_full()
                .child(view().w_full().min_w(px(min_width)).child(table))
                .into_element()
        } else {
            table
        }
    })
    .into_element()
}

pub(super) fn render_searchable_table_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let rows_path = block["rowsPath"].as_str().unwrap_or("").to_owned();
    let ph = block["searchPlaceholder"]
        .as_str()
        .unwrap_or("搜索...")
        .to_owned();
    let cols = block["columns"].as_array().cloned().unwrap_or_default();
    let search_sig = ctx.table_search;
    let c = ctx.clone();

    let c_cmd = ctx.clone();
    let rp_cmd = rows_path.clone();
    let cols_cmd = cols.clone();
    let search_bar_el = command_search_box(
        search_sig,
        ph,
        248.0,
        None,
        None,
        None,
        Some("variables"),
        true,
        move || {
            let k0 = cols_cmd
                .first()
                .and_then(|c| c["key"].as_str())
                .unwrap_or("name");
            let k1 = cols_cmd
                .get(1)
                .and_then(|c| c["key"].as_str())
                .unwrap_or("type");
            let k2 = cols_cmd
                .get(2)
                .and_then(|c| c["key"].as_str())
                .unwrap_or("address");
            with_tracked_data(&c_cmd, false, false, |dc| {
                dc.rows(&rp_cmd)
                    .iter()
                    .take(250)
                    .filter_map(|r| {
                        let lbl = r[k0].as_str()?.to_owned();
                        let grp = r[k1].as_str().unwrap_or("对象").to_owned();
                        let hint = r[k2].as_str().unwrap_or("").to_owned();
                        Some(CommandSearchEntry {
                            id: lbl.clone(),
                            label: lbl,
                            group: grp,
                            icon: Some("variables"),
                            hint: hint.clone(),
                            keywords: vec![hint],
                            disabled: false,
                            checked: false,
                        })
                    })
                    .collect()
            })
        },
        move |picked| {
            search_sig.set(picked);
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
                .flex()
                .flex_row()
                .items_center()
                .px_3()
                .py_2()
                .bg(pal::card_subtle())
                .border_b_1()
                .border_color(pal::BORDER)
                .child(search_bar_el),
        )
        .child(
            view()
                .flex()
                .flex_col()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(
                    scroll()
                        .flex_1()
                        .w_full()
                        .min_h(px(0.0))
                        .child(dynamic(move || {
                            let q = search_sig.get().trim().to_ascii_lowercase();
                            with_tracked_data(&c, false, false, |dc| {
                                let all_rows = dc.rows(&rows_path);
                                if all_rows.is_empty() {
                                    return empty_state_with_hint(
                                        "variables",
                                        "暂无可监视变量",
                                        "加载工程或连接设备后可在此搜索和监视变量",
                                    );
                                }
                                let matched: Vec<&Value> = all_rows
                                    .iter()
                                    .filter(|r| {
                                        q.is_empty()
                                            || cols.iter().any(|col| {
                                                col["key"]
                                                    .as_str()
                                                    .and_then(|k| r[k].as_str())
                                                    .is_some_and(|s| {
                                                        s.to_ascii_lowercase().contains(&q)
                                                    })
                                            })
                                    })
                                    .collect();
                                if matched.is_empty() {
                                    return empty_state("variables", "没有匹配的变量");
                                }
                                build_flat_rows_view(
                                    &c,
                                    &cols,
                                    matched.into_iter(),
                                    None,
                                    None,
                                    None,
                                    &BTreeSet::new(),
                                    false,
                                    false,
                                )
                            })
                        })),
                ),
        )
        .into_element()
}

fn substitute_row_placeholders(template: &Value, row: &Value) -> Value {
    match template {
        Value::String(s) => {
            if let Some(rk) = s.strip_prefix("{{$row/").and_then(|t| t.strip_suffix("}}")) {
                row.get(rk).cloned().unwrap_or(Value::Null)
            } else {
                Value::String(s.clone())
            }
        }
        Value::Array(arr) => Value::Array(
            arr.iter()
                .map(|v| substitute_row_placeholders(v, row))
                .collect(),
        ),
        Value::Object(map) => {
            let mut out = serde_json::Map::with_capacity(map.len());
            for (k, v) in map {
                out.insert(k.clone(), substitute_row_placeholders(v, row));
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

fn build_table_header(cols: &[Value], reorder: bool) -> nsh_core::element::View {
    let mut hdr = view()
        .flex()
        .flex_row()
        .items_center()
        .px_3p5()
        .py_1p5()
        .bg(pal::card_subtle())
        .border_b_1()
        .border_color(pal::BORDER);

    if reorder {
        hdr = hdr.child(view().w(px(26.)).flex_shrink_0());
    }
    let col_count = cols.len();
    for (col_idx, col) in cols.iter().enumerate() {
        let is_last = col_idx + 1 == col_count;
        let title = col["title"].as_str().unwrap_or("").to_owned();
        let is_flex = col["flex"].as_bool().unwrap_or(false);
        let centered = col["align"].as_str() == Some("center");
        let w = col["width"].as_f64().unwrap_or(120.0) as f32;
        let t = text(title)
            .whitespace_nowrap()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(pal::TEXT_MUTED)
            .when(centered, |el| el.text_center())
            .when(!is_last, |el| el.pr_3());
        hdr = hdr.child(if is_flex {
            t.flex_1().min_w(px(0.0))
        } else {
            t.w(px(w)).flex_shrink_0()
        });
    }
    hdr
}

fn render_inline_section_band(
    toc: Option<&PageTocRegistry>,
    sub_order: u32,
    title: String,
    with_top_border: bool,
) -> AnyElement {
    let band = view()
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .px_3p5()
        .py_1p5()
        .bg(pal::card_subtle())
        .when(with_top_border, |v| {
            v.border_t_1().border_color(pal::BORDER)
        })
        .border_b_1()
        .border_color(pal::BORDER);
    if let Some(reg) = toc {
        let entry_id = reg.alloc_id();
        let highlight = reg.highlight(entry_id);
        let blk_ord = reg.block_order;
        let anchor_ref = element_ref();
        let reg_layout = reg.clone();
        let reg_clean = reg.clone();
        let label_layout = title.clone();
        cleanup(move || {
            reg_clean.unregister(entry_id);
        });
        band.element_ref(&anchor_ref)
            .on_layout(
                move |_: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                    reg_layout.register_entry(
                        entry_id,
                        blk_ord,
                        sub_order,
                        1,
                        None,
                        label_layout.clone(),
                        anchor_ref,
                    );
                },
            )
            .child(
                text(title)
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || highlight.tint(pal::TEXT_SECONDARY, pal::brand_ink(), 1.0)),
            )
            .into_element()
    } else {
        band.child(
            text(title)
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_SECONDARY),
        )
        .into_element()
    }
}

#[allow(clippy::too_many_arguments)]
fn build_single_level_grouped_table_view(
    ctx: &StudioCtx,
    cols: &[Value],
    rows: &[Value],
    group_key: &str,
    toc: Option<&PageTocRegistry>,
    reorder_op: Option<&str>,
    details: Option<&HashMap<String, DetailCard>>,
    sdo: Option<&SdoInlineTable>,
    auto_expand: &BTreeSet<String>,
    detail_compact: bool,
) -> AnyElement {
    let has_any_details = details.is_some_and(|map| {
        rows.iter()
            .any(|r| r["id"].as_str().is_some_and(|id| map.contains_key(id)))
    });
    let hdr = build_table_header(cols, reorder_op.is_some());
    let mut body = view().flex().flex_col().w_full();
    let mut sub_order = 0u32;
    for group in rows.chunk_by(|a, b| a[group_key] == b[group_key]) {
        let group_title = group[0][group_key].as_str().unwrap_or("其他").to_owned();
        sub_order += 1;
        let drag = reorder_op.map(|op| FaultDrag::new(group, op));
        body = body
            .child(render_inline_section_band(
                toc,
                sub_order,
                group_title,
                sub_order > 1,
            ))
            .child(build_flat_rows_view(
                ctx,
                cols,
                group.iter(),
                drag,
                details,
                sdo,
                auto_expand,
                has_any_details,
                detail_compact,
            ));
    }
    view()
        .flex()
        .flex_col()
        .w_full()
        .rounded_md()
        .border_1()
        .border_color(pal::BORDER)
        .overflow_hidden()
        .child(hdr)
        .child(body)
        .into_element()
}

#[allow(clippy::too_many_arguments)]
fn build_table_view(
    ctx: &StudioCtx,
    cols: &[Value],
    rows: &[Value],
    reorder_op: Option<&str>,
    details: Option<&HashMap<String, DetailCard>>,
    sdo: Option<&SdoInlineTable>,
    auto_expand: &BTreeSet<String>,
    detail_compact: bool,
) -> AnyElement {
    let drag = reorder_op.map(|op| FaultDrag::new(rows, op));
    let has_any_details = details.is_some_and(|map| {
        rows.iter()
            .any(|r| r["id"].as_str().is_some_and(|id| map.contains_key(id)))
    });
    let hdr = build_table_header(cols, reorder_op.is_some());

    view()
        .flex()
        .flex_col()
        .w_full()
        .rounded_md()
        .border_1()
        .border_color(pal::BORDER)
        .overflow_hidden()
        .child(hdr)
        .child(build_flat_rows_view(
            ctx,
            cols,
            rows.iter(),
            drag,
            details,
            sdo,
            auto_expand,
            has_any_details,
            detail_compact,
        ))
        .into_element()
}

fn render_expandable_name_cell(
    expanded_sig: Signal<BTreeSet<String>>,
    row_id: String,
    label: String,
    count: usize,
    fg: AdaptiveColor,
    force_open: bool,
) -> AnyElement {
    let id_state = row_id.clone();
    let is_open = computed(move || force_open || expanded_sig.get().contains(&id_state));
    button()
        .selected(move || is_open.get())
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .gap_1()
        .px_1()
        .py_1()
        .rounded(px(5.0))
        .cursor(Cursor::Pointer)
        .hover(|h| h.bg(pal::HOVER_WHISPER))
        .tooltip(
            view()
                .px_2()
                .py_1()
                .rounded(px(5.0))
                .bg(pal::POPOVER_BG)
                .border_1()
                .border_color(pal::control_border())
                .child(
                    text(format!("展开/收起 {count} 项检测参数"))
                        .text_xs()
                        .text_color(pal::TEXT_PRIMARY),
                ),
        )
        .on_press(move || {
            toggle_expanded(expanded_sig, &row_id);
        })
        .child(dynamic(move || {
            let open = is_open.get();
            view()
                .flex()
                .flex_row()
                .items_center()
                .w_full()
                .gap_1()
                .child(
                    view().flex_shrink_0().child(
                        icon_svg(
                            if open {
                                "chevron-down"
                            } else {
                                "chevron-right"
                            },
                            13.0,
                        )
                        .text_color(if open {
                            pal::brand_ink()
                        } else {
                            pal::TEXT_MUTED
                        }),
                    ),
                )
                .child(
                    text(label.clone())
                        .flex_1()
                        .min_w(px(0.0))
                        .whitespace_nowrap()
                        .truncate()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(fg),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .flex_shrink_0()
                        .gap_0p5()
                        .h(px(18.0))
                        .px_1p5()
                        .rounded_full()
                        .bg(if open {
                            pal::brand_soft()
                        } else {
                            pal::MUTED_BG
                        })
                        .border_1()
                        .border_color(if open {
                            pal::brand_border()
                        } else {
                            pal::BORDER
                        })
                        .child(icon_svg("sliders", 10.0).text_color(if open {
                            pal::brand_ink()
                        } else {
                            pal::TEXT_MUTED
                        }))
                        .child(
                            text(count.to_string())
                                .app_class("tabular-nums")
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if open {
                                    pal::brand_ink()
                                } else {
                                    pal::TEXT_MUTED
                                }),
                        ),
                )
                .into_element()
        }))
        .into_element()
}

fn render_inline_detail_panel(
    expanded_sig: Signal<BTreeSet<String>>,
    row_id: String,
    indent: f32,
    force_open: bool,
    body: impl Fn() -> AnyElement + 'static,
) -> AnyElement {
    let is_open = computed(move || force_open || expanded_sig.get().contains(&row_id));
    dynamic(move || {
        if !is_open.get() {
            return view().into_element();
        }
        provide_context(PageParamColumns::isolated());
        view()
            .flex()
            .flex_row()
            .w_full()
            .bg(pal::card_subtle())
            .border_t_1()
            .border_color(pal::BORDER)
            .pl(px(indent))
            .pr_3()
            .py_2()
            .gap_2p5()
            .child(
                view()
                    .w(px(2.0))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(pal::primary_border()),
            )
            .child(
                view()
                    .flex_1()
                    .min_w(px(0.0))
                    .rounded_md()
                    .bg(pal::card_bg())
                    .overflow_hidden()
                    .child(body()),
            )
            .into_element()
    })
    .into_element()
}

fn column_tone_color(tone: &str) -> AdaptiveColor {
    match tone {
        "accent" => pal::ACCENT_BLUE,
        "secondary" => pal::TEXT_SECONDARY,
        "muted" => pal::TEXT_MUTED,
        _ => pal::TEXT_PRIMARY,
    }
}

fn render_status_icon_cell(col: &Value, row: &Value, key: &str) -> AnyElement {
    let enabled = row["enabled"]
        .as_bool()
        .unwrap_or_else(|| row[key].as_str() == Some("已启用"));
    let tip = col["readonlyTextKey"]
        .as_str()
        .and_then(|tk| row[tk].as_str())
        .or_else(|| row[key].as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(if enabled { "已启用" } else { "未启用" })
        .to_owned();
    let (bg, border, icon, fg, icon_sz) = if enabled {
        (
            pal::SUCCESS_SOFT,
            pal::SUCCESS_BORDER,
            "check",
            pal::SUCCESS,
            12.0,
        )
    } else {
        (pal::MUTED_BG, pal::BORDER, "minus", pal::TEXT_FAINT, 11.0)
    };
    view()
        .flex()
        .items_center()
        .justify_center()
        .size(px(20.0))
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(border)
        .tooltip(
            view()
                .px_2()
                .py_1()
                .rounded(px(5.0))
                .bg(pal::POPOVER_BG)
                .border_1()
                .border_color(pal::control_border())
                .child(text(tip).text_xs().text_color(pal::TEXT_PRIMARY)),
        )
        .child(icon_svg(icon, icon_sz).text_color(fg))
        .into_element()
}

fn render_plain_cell(
    col: &Value,
    row: &Value,
    key: &str,
    tone: &str,
    fg: AdaptiveColor,
) -> AnyElement {
    let val_txt = col["readonlyTextKey"]
        .as_str()
        .and_then(|tk| row[tk].as_str())
        .map(str::to_owned)
        .unwrap_or_else(|| value_to_plain_str(&row[key]));
    let shown = if val_txt.is_empty() {
        "-".to_owned()
    } else {
        val_txt.clone()
    };
    let show_tip = val_txt.chars().count() > 24;
    let tip_txt = val_txt;
    let lbl = text(shown)
        .w_full()
        .whitespace_nowrap()
        .truncate()
        .text_xs()
        .when(col["monospace"] == true, |t| t.font_family(pal::FONT_MONO))
        .when(col["monospace"] == true || col["tabular"] == true, |t| {
            t.app_class("tabular-nums")
        })
        .font_weight(if tone == "primary" {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        })
        .text_color(fg);
    if show_tip {
        view()
            .w_full()
            .min_w(px(0.0))
            .tooltip(
                view()
                    .max_w(px(420.0))
                    .px_2p5()
                    .py_1p5()
                    .rounded(px(5.0))
                    .bg(pal::POPOVER_BG)
                    .border_1()
                    .border_color(pal::control_border())
                    .child(text(tip_txt).text_xs().text_color(pal::TEXT_PRIMARY)),
            )
            .child(lbl)
            .into_element()
    } else {
        lbl.into_element()
    }
}

fn column_control_width(col: &Value, col_width: f32, is_last: bool) -> f32 {
    let min_gutter = if is_last { 0.0 } else { 16.0 };
    let default_width = (col_width - min_gutter).max(72.0);
    match col["controlWidth"].as_f64() {
        Some(cw) => (cw as f32).clamp(64.0, default_width.max(64.0)),
        None => default_width,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_flat_rows_view<'a>(
    ctx: &StudioCtx,
    cols: &[Value],
    rows: impl Iterator<Item = &'a Value>,
    drag: Option<FaultDrag>,
    details: Option<&HashMap<String, DetailCard>>,
    sdo: Option<&SdoInlineTable>,
    auto_expand: &BTreeSet<String>,
    has_any_details: bool,
    detail_compact: bool,
) -> AnyElement {
    let row_padding = f32::from(crate::ui::theme::live::current().layout.row_padding);
    let mut body = view().flex().flex_col().w_full();
    let mut rows = rows.peekable();
    let mut index = 0;
    let mut row_idx = 0usize;
    while let Some(r) = rows.next() {
        let zebra = row_idx % 2 == 1;
        row_idx += 1;
        let row_id = r["id"].as_str().unwrap_or("");
        let force_open = auto_expand.contains(row_id);
        let row_details = details
            .and_then(|map| map.get(row_id))
            .map(|card| Rc::new(card.clone()));
        let mut row_item = view()
            .flex()
            .flex_col()
            .w_full()
            .when(rows.peek().is_some(), |v| {
                v.border_b_1().border_color(pal::BORDER)
            });
        let mut row_v = view()
            .flex()
            .flex_row()
            .items_center()
            .px_3p5()
            .py(px(row_padding))
            .when(zebra, |v| v.bg(pal::TABLE_ZEBRA));
        if let Some(drag) = &drag {
            let heights = drag.heights.clone();
            let main_heights = drag.main_heights.clone();
            let i = index;
            row_item = row_item.on_layout(move |b: &nsh_core::geometry::Bounds<Points>| {
                heights.borrow_mut()[i] = b.size.height.0;
            });
            row_v = row_v
                .on_layout(move |b: &nsh_core::geometry::Bounds<Points>| {
                    main_heights.borrow_mut()[i] = b.size.height.0;
                })
                .child(drag.handle(ctx, i));
            index += 1;
        }
        let col_count = cols.len();
        for (col_idx, col) in cols.iter().enumerate() {
            let is_last = col_idx + 1 == col_count;
            let key = col["key"].as_str().unwrap_or("");
            let is_flex = col["flex"].as_bool().unwrap_or(false);
            let centered = col["align"].as_str() == Some("center");
            let w = col["width"].as_f64().unwrap_or(120.0) as f32;
            let tone = col["tone"].as_str().unwrap_or("primary");
            let control = col["control"].as_str().unwrap_or("");
            let row_readonly = col["readonlyKey"]
                .as_str()
                .and_then(|rk| r[rk].as_bool())
                .unwrap_or(false);
            let fg = column_tone_color(tone);

            let cell_el: AnyElement = if key == "displayName"
                && let Some(detail) = &row_details
            {
                let label = value_to_plain_str(&r[key]);
                render_expandable_name_cell(
                    ctx.fault_expanded,
                    row_id.to_owned(),
                    label,
                    detail.fields.len(),
                    fg,
                    force_open,
                )
            } else if key == "displayName" && has_any_details {
                let label = value_to_plain_str(&r[key]);
                view()
                    .w_full()
                    .pl(px(21.0))
                    .child(
                        text(if label.is_empty() { "-".into() } else { label })
                            .w_full()
                            .whitespace_nowrap()
                            .truncate()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(fg),
                    )
                    .into_element()
            } else if key == "displayName"
                && details.is_none()
                && let Some(title) = r["thresholdTitle"].as_str()
                && let Some(toc) = use_context::<PageTocRegistry>()
            {
                let target = title.to_owned();
                button()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .cursor(Cursor::Pointer)
                    .rounded(px(4.))
                    .py_1()
                    .hover(|h| h.bg(pal::HOVER_WHISPER))
                    .tooltip(
                        view()
                            .px_2()
                            .py_1()
                            .rounded(px(5.))
                            .bg(pal::POPOVER_BG)
                            .child(text("查看检测参数").text_xs().text_color(pal::TEXT_PRIMARY)),
                    )
                    .on_press(move || toc.reveal_title(&target))
                    .child(
                        text(title.to_owned())
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(fg),
                    )
                    .child(text("↓").text_xs().text_color(pal::primary_border()))
                    .into_element()
            } else if !control.is_empty() && !row_readonly {
                let row_act = substitute_row_placeholders(&col["onChange"], r);
                let c_act = ctx.clone();
                let ctrl_w = column_control_width(col, w, is_last);
                match control {
                    "select" => {
                        let mut opts = col["rowOptionsKey"]
                            .as_str()
                            .and_then(|ok| r[ok].as_array().cloned())
                            .or_else(|| col["options"].as_array().cloned())
                            .or_else(|| {
                                col["optionsPath"].as_str().and_then(|op| {
                                    ctx.with_data_untracked(|dc| {
                                        dc.resolve_ref(op).as_array().cloned()
                                    })
                                })
                            })
                            .unwrap_or_default();
                        if let Some(start) =
                            col["rangeStartKey"].as_str().and_then(|k| r[k].as_str())
                            && let Some((bank, _)) = start.split_once(':')
                            && let Some(first) = opts.iter().position(|opt| opt["value"] == start)
                        {
                            opts.drain(..first);
                            opts.retain(|opt| {
                                opt["value"]
                                    .as_str()
                                    .and_then(|s| s.split_once(':'))
                                    .is_some_and(|(b, _)| b == bank)
                            });
                        }
                        let allow_segmented = col["optionsPath"].is_null()
                            && col["rangeStartKey"].is_null()
                            && (col["options"].is_array() || col["rowOptionsKey"].is_string());
                        if allow_segmented {
                            choice_or_dropdown_select(
                                &r[key],
                                &opts,
                                "-",
                                ctrl_w,
                                false,
                                move |v| {
                                    c_act.execute_action(&row_act, v, None);
                                },
                            )
                        } else {
                            dropdown_select(&r[key], &opts, "-", ctrl_w, move |v| {
                                c_act.execute_action(&row_act, v, None);
                            })
                        }
                    }
                    "number" | "integer" => {
                        let unit = col["unit"].as_str().unwrap_or("");
                        let min = col["minKey"]
                            .as_str()
                            .and_then(|mk| r[mk].as_f64())
                            .or_else(|| col["min"].as_f64());
                        let max = col["maxKey"]
                            .as_str()
                            .and_then(|mk| r[mk].as_f64())
                            .or_else(|| col["max"].as_f64());
                        let excl = col["exclusiveMin"].as_bool().unwrap_or(false);
                        view()
                            .w_full()
                            .max_w(px(ctrl_w))
                            .child(num_input_box(
                                r[key].as_f64(),
                                unit,
                                min,
                                excl,
                                max,
                                false,
                                move |n| {
                                    c_act.execute_action(&row_act, json!(n), None);
                                },
                            ))
                            .into_element()
                    }
                    "text" => {
                        let val_txt = value_to_plain_str(&r[key]);
                        view()
                            .w_full()
                            .max_w(px(ctrl_w))
                            .child(text_input_box(&val_txt, "", false, move |s| {
                                c_act.execute_action(&row_act, json!(s), None);
                            }))
                            .into_element()
                    }
                    _ => {
                        let val_txt = value_to_plain_str(&r[key]);
                        text(if val_txt.is_empty() {
                            "-".into()
                        } else {
                            val_txt
                        })
                        .text_xs()
                        .text_color(fg)
                        .into_element()
                    }
                }
            } else if col["display"].as_str() == Some("status_icon") {
                render_status_icon_cell(col, r, key)
            } else if col["display"].as_str() == Some("pill") {
                let val_txt = col["readonlyTextKey"]
                    .as_str()
                    .and_then(|tk| r[tk].as_str().map(str::to_owned))
                    .unwrap_or_else(|| value_to_plain_str(&r[key]));
                let display = if val_txt.trim().is_empty() {
                    "-".to_owned()
                } else {
                    val_txt
                };
                let ctrl_w = column_control_width(col, w, is_last);
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .min_w(px(0.0))
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .max_w(px(ctrl_w))
                            .min_w(px(0.0))
                            .px_2()
                            .py_0p5()
                            .rounded(px(6.0))
                            .bg(pal::MUTED_BG)
                            .border_1()
                            .border_color(pal::BORDER)
                            .overflow_hidden()
                            .tooltip(
                                view()
                                    .px_2()
                                    .py_1()
                                    .rounded(px(5.0))
                                    .bg(pal::POPOVER_BG)
                                    .border_1()
                                    .border_color(pal::control_border())
                                    .child(
                                        text(display.clone())
                                            .text_xs()
                                            .text_color(pal::TEXT_PRIMARY),
                                    ),
                            )
                            .child(
                                text(display)
                                    .min_w(px(0.0))
                                    .truncate()
                                    .app_class("tabular-nums")
                                    .font_family(pal::FONT_MONO)
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(pal::TEXT_PRIMARY),
                            ),
                    )
                    .into_element()
            } else if col["display"].as_str() == Some("readonly_box") {
                let val_txt = col["readonlyTextKey"]
                    .as_str()
                    .and_then(|tk| r[tk].as_str().map(str::to_owned))
                    .unwrap_or_else(|| value_to_plain_str(&r[key]));
                let ctrl_w = column_control_width(col, w, is_last);
                view()
                    .w_full()
                    .max_w(px(ctrl_w))
                    .child(text_input_box(&val_txt, "-", true, |_| {}))
                    .into_element()
            } else {
                render_plain_cell(col, r, key, tone, fg)
            };

            row_v = row_v.child(if is_flex {
                view()
                    .flex_1()
                    .min_w(px(0.0))
                    .when(centered, |v| v.flex().items_center().justify_center())
                    .when(!is_last, |v| v.pr_3())
                    .child(cell_el)
            } else {
                view()
                    .w(px(w))
                    .flex_shrink_0()
                    .when(centered, |v| v.flex().items_center().justify_center())
                    .when(!is_last, |v| v.pr_3())
                    .child(cell_el)
            });
        }
        row_item = row_item.child(row_v);
        if let Some(detail) = row_details {
            let c_detail = ctx.clone();
            let sdo_detail = sdo.cloned();
            let indent = if drag.is_some() { 38.0 } else { 12.0 };
            row_item = row_item.child(render_inline_detail_panel(
                ctx.fault_expanded,
                row_id.to_owned(),
                indent,
                force_open,
                move || match &sdo_detail {
                    Some(overlay) => {
                        build_sdo_detail_param_table(&c_detail, &detail, overlay, detail_compact)
                    }
                    None => build_schema_param_table(&c_detail, detail.fields.iter(), false),
                },
            ));
        }
        body = body.child(row_item);
    }
    body.into_element()
}

#[derive(Clone)]
struct FaultDrag {
    op: Rc<str>,
    ids: Rc<Vec<String>>,
    heights: Rc<RefCell<Vec<f32>>>,
    main_heights: Rc<RefCell<Vec<f32>>>,
    selection: Signal<Option<(usize, Option<usize>)>>,
}

#[cfg(test)]
fn fault_target(heights: &[f32], start: usize, dy: f32) -> Option<usize> {
    fault_target_with_handles(heights, heights, start, dy)
}

fn fault_target_with_handles(
    heights: &[f32],
    main_heights: &[f32],
    start: usize,
    dy: f32,
) -> Option<usize> {
    let y = heights[..start].iter().sum::<f32>() + main_heights[start] * 0.5 + dy;
    if y < 0. {
        return None;
    }
    let mut end = 0.;
    heights.iter().position(|h| {
        end += h;
        y < end
    })
}

impl FaultDrag {
    fn new(rows: &[Value], op: &str) -> Self {
        Self {
            op: Rc::from(op),
            ids: Rc::new(
                rows.iter()
                    .map(|r| r["id"].as_str().unwrap_or_default().to_owned())
                    .collect(),
            ),
            heights: Rc::new(RefCell::new(vec![42.; rows.len()])),
            main_heights: Rc::new(RefCell::new(vec![42.; rows.len()])),
            selection: signal(None),
        }
    }

    fn handle(&self, ctx: &StudioCtx, index: usize) -> AnyElement {
        let handle = view()
            .w(px(26.))
            .h(px(28.))
            .flex_shrink_0()
            .justify_center();
        if self.ids.len() < 2 {
            return handle.into_element();
        }
        let selected = self.selection;
        let heights = self.heights.clone();
        let main_heights = self.main_heights.clone();
        let drop = self.clone();
        let c = ctx.clone();
        handle.cursor(Cursor::Grab)
            .tooltip(view().px_2().py_1().rounded(px(5.)).bg(pal::POPOVER_BG)
                .child(text("拖动排序").text_xs().text_color(pal::TEXT_PRIMARY)))
            .claim_touches(TouchClaim::on_start().ask(|req: &ClaimRequest| req.claim()))
            .keep_touches(true)
            .on_responder_grant(move |_: &ResponderEvent| selected.set(Some((index, Some(index)))))
            .on_responder_move(move |e: &ResponderEvent| {
                let to = fault_target_with_handles(
                    &heights.borrow(),
                    &main_heights.borrow(),
                    index,
                    e.gesture.delta.y.0,
                );
                if selected.get_untracked() != Some((index, to)) {
                    selected.set(Some((index, to)));
                }
            })
            .on_responder_terminate(move |_: &ResponderEvent| selected.set(None))
            .on_responder_release(move |e: &ResponderEvent| {
                let target = fault_target_with_handles(
                    &drop.heights.borrow(),
                    &drop.main_heights.borrow(),
                    index,
                    e.gesture.delta.y.0,
                );
                selected.set(None);
                if let Some(to) = target.filter(|&to| to != index) {
                    c.execute_action(&json!({
                        "action":"invoke","service":"rtcode","method":"project.mutate",
                        "params":{"op":drop.op.as_ref(),"faultId":drop.ids[index],"targetId":drop.ids[to]}
                    }), Value::Null, None);
                }
            })
            .child(dynamic(move || {
                let active = selected.get();
                let source = active.is_some_and(|(i, _)| i == index);
                let target = active.is_some_and(|(_, to)| to == Some(index));
                view().w(px(20.)).h(px(24.)).rounded(px(4.)).items_center().justify_center()
                    .when(target, |v| v.bg(pal::primary()))
                    .child(icon_svg(if target && !source { "arrow-right" } else { "grip" }, 15.)
                        .text_color(if target { pal::primary_fg() } else if source { pal::primary_border() } else { pal::TEXT_MUTED }))
            })).into_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fault_drag_uses_wrapped_row_heights_and_cancels_outside() {
        let rows = [42., 80., 48.];
        assert_eq!(fault_target(&rows, 0, 100.), Some(1));
        assert_eq!(fault_target(&rows, 0, 102.), Some(2));
        assert_eq!(fault_target(&rows, 2, -120.), Some(0));
        assert_eq!(fault_target(&rows, 0, -22.), None);
        assert_eq!(fault_target(&rows, 2, 25.), None);
    }

    #[test]
    fn fault_drag_accounts_for_expanded_detail_panel_heights() {
        let totals = [42., 240., 42.];
        let mains = [42., 42., 42.];
        assert_eq!(fault_target_with_handles(&totals, &mains, 1, -25.), Some(0));
        assert_eq!(fault_target_with_handles(&totals, &mains, 1, 20.), Some(1));
        assert_eq!(fault_target_with_handles(&totals, &mains, 1, 230.), Some(2));
        assert_eq!(fault_target_with_handles(&totals, &mains, 0, 30.), Some(1));
        assert_eq!(fault_target_with_handles(&totals, &mains, 0, 270.), Some(2));
        assert_eq!(fault_target_with_handles(&totals, &mains, 2, -30.), Some(1));
        assert_eq!(
            fault_target_with_handles(&totals, &mains, 2, -270.),
            Some(0)
        );
    }

    #[test]
    fn inline_fault_detail_row_toggles_parameter_panel_on_press() {
        use nsh_core::{
            ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId, PressEvent,
            ViewKind, element::Root,
        };

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct TestFaultRowProps {}

        #[component]
        fn TestFaultRow(_props: TestFaultRowProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let expanded = signal(BTreeSet::new());
            view()
                .flex()
                .flex_col()
                .child(render_expandable_name_cell(
                    expanded,
                    "fault-motor_overtemperature".into(),
                    "电机过温".into(),
                    3,
                    pal::TEXT_PRIMARY,
                    false,
                ))
                .child(render_inline_detail_panel(
                    expanded,
                    "fault-motor_overtemperature".into(),
                    38.0,
                    false,
                    || {
                        parameter_table(
                            vec![ParameterRow {
                                index: Some("0xD201".into()),
                                name: "预警温度".into(),
                                field: text("80").text_xs().into_element(),
                                range: "[-50, 300]".into(),
                                disabled: false,
                                span_range: false,
                            }],
                            ParameterColumns::Indexed { compact: false },
                            "数值",
                        )
                    },
                ))
        }

        let mut core = Core::new(ApproxTextEngine, Size::new(px(900.0), px(600.0)));
        let root = Root::new::<TestFaultRow>(TestFaultRowProps::default);
        core.mount_root(&root);
        let has_text = |items: &[MountItem], wanted: &str| {
            items.iter().any(
                |item| matches!(item, MountItem::Text { text, .. } if text.text.as_str() == wanted),
            )
        };

        let batch0 = core.commit().expect("initial mount");
        assert!(has_text(&batch0.items, "电机过温"));
        assert!(has_text(&batch0.items, "3"));
        assert!(!has_text(&batch0.items, "预警温度"));

        let trigger_id: NodeId = batch0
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
            .expect("expandable fault name button");

        assert!(core.component_event(
            trigger_id,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default()),
        ));
        let opened = core.commit().expect("expanded mount");
        assert!(has_text(&opened.items, "0xD201"));
        assert!(has_text(&opened.items, "预警温度"));
        assert!(has_text(&opened.items, "[-50, 300]"));

        assert!(core.component_event(
            trigger_id,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default()),
        ));
        let collapsed = core.commit().expect("collapsed mount");
        assert!(!has_text(&collapsed.items, "预警温度"));
    }

    #[test]
    fn sdo_table_search_filters_faults_and_auto_expands_matching_details() {
        let rows = vec![
            json!({"id": "fault-phase_loss", "codeHex": "0x2320", "displayName": "电机缺相", "reason": "缺相"}),
            json!({"id": "fault-motor_overtemperature", "codeHex": "0x4310", "displayName": "电机过温", "reason": "温度过高"}),
        ];
        let details = collect_detail_cards(&[
            json!({
                "id": "fault-phase_loss",
                "title": "电机缺相",
                "fields": [
                    {"key": "durationMs", "label": "缺相触发时间", "sdoIndex": "0xD301"},
                    {"key": "phaseMinSamples", "label": "最少采样点数"}
                ]
            }),
            json!({
                "id": "fault-motor_overtemperature",
                "title": "电机过温",
                "fields": [
                    {"key": "warningC", "label": "预警温度", "sdoIndex": "0xD201"}
                ]
            }),
        ]);
        let mut by_index = HashMap::new();
        by_index.insert(
            "0xD201".into(),
            json!({"index": "0xD201", "label": "电机过温预警温度", "group": "电机过温"}),
        );
        let overlay = |q: &str| SdoInlineTable {
            by_index: Rc::new(by_index.clone()),
            offline: true,
            motor_enabled: false,
            compact: false,
            query: q.into(),
        };

        let (matched, expanded, filtered) =
            filter_sdo_rows(&rows, Some(&details), &overlay("0xd201"));
        assert!(filtered);
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0]["id"], "fault-motor_overtemperature");
        assert!(expanded.contains("fault-motor_overtemperature"));

        let (matched, expanded, filtered) =
            filter_sdo_rows(&rows, Some(&details), &overlay("最少采样点数"));
        assert!(filtered);
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0]["id"], "fault-phase_loss");
        assert!(expanded.contains("fault-phase_loss"));

        let (matched, expanded, filtered) =
            filter_sdo_rows(&rows, Some(&details), &overlay("故障表"));
        assert!(!filtered);
        assert_eq!(matched.len(), 2);
        assert!(expanded.is_empty());
    }

    #[test]
    fn column_control_width_preserves_gutter_and_respects_explicit_control_width() {
        let plain = json!({ "key": "priority", "width": 116 });
        assert_eq!(column_control_width(&plain, 116.0, false), 100.0);
        assert_eq!(column_control_width(&plain, 116.0, true), 116.0);

        let compact = json!({ "key": "priority", "width": 116, "controlWidth": 80 });
        assert_eq!(column_control_width(&compact, 116.0, false), 80.0);

        let oversized = json!({ "key": "priority", "width": 116, "controlWidth": 140 });
        assert_eq!(column_control_width(&oversized, 116.0, false), 100.0);
        assert_eq!(column_control_width(&oversized, 116.0, true), 116.0);
    }

    #[test]
    fn scheduler_sdo_index_column_uses_ui_font_with_tabular_nums() {
        use nsh_core::{ApproxTextEngine, Core, MountItem, element::Root};

        let page: Value = serde_json::from_str(include_str!(
            "../../../../../workbench/pages/configure_app_scheduler.json"
        ))
        .expect("scheduler page json");
        let sdo_col = page["blocks"][3]["children"][0]["columns"]
            .as_array()
            .and_then(|cols| cols.iter().find(|col| col["key"] == "sdoIndex"))
            .expect("sdoIndex column")
            .clone();
        assert_ne!(sdo_col["monospace"], true);
        assert_eq!(sdo_col["tabular"], true);
        assert_eq!(sdo_col["tone"], "secondary");

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct TestCellsProps {}

        #[component]
        fn TestCells(_props: TestCellsProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let page: Value = serde_json::from_str(include_str!(
                "../../../../../workbench/pages/configure_app_scheduler.json"
            ))
            .expect("scheduler page json");
            let sdo_col = page["blocks"][3]["children"][0]["columns"]
                .as_array()
                .and_then(|cols| cols.iter().find(|col| col["key"] == "sdoIndex"))
                .expect("sdoIndex column")
                .clone();
            let mono_col = json!({ "key": "offset", "tone": "muted", "monospace": true });
            let row = json!({ "sdoIndex": "0xA202 / 0xA302", "offset": "0x1080" });
            view()
                .font_family(pal::FONT_UI)
                .child(render_plain_cell(
                    &sdo_col,
                    &row,
                    "sdoIndex",
                    sdo_col["tone"].as_str().unwrap_or("primary"),
                    column_tone_color(sdo_col["tone"].as_str().unwrap_or("primary")),
                ))
                .child(render_plain_cell(
                    &mono_col,
                    &row,
                    "offset",
                    "muted",
                    column_tone_color("muted"),
                ))
        }

        let mut core = Core::new(ApproxTextEngine, Size::new(px(600.0), px(200.0)));
        core.mount_root(&Root::new::<TestCells>(TestCellsProps::default));
        let mounted = core.commit().expect("mount cells");

        let ui_face = Some(nsh_core::FontFamily::new(pal::FONT_UI));
        let mono_face = Some(nsh_core::FontFamily::new(pal::FONT_MONO));
        assert!(mounted.items.iter().any(|item| matches!(
            item,
            MountItem::Text { text, .. }
                if text.text.as_str() == "0xA202 / 0xA302"
                    && text.spans.iter().all(|span| span.style.font_family == ui_face)
        )));
        assert!(mounted.items.iter().any(|item| matches!(
            item,
            MountItem::Text { text, .. }
                if text.text.as_str() == "0x1080"
                    && text.spans.iter().all(|span| span.style.font_family == mono_face)
        )));
    }

    #[test]
    fn fault_page_uses_six_word_cards_wide_nowrap_columns_and_scheduler_omits_entries() {
        let fault: Value = serde_json::from_str(include_str!(
            "../../../../../workbench/pages/configure_app_fault.json"
        ))
        .expect("fault page json");
        let blocks = fault["blocks"].as_array().unwrap();
        let fault_cols = blocks[1]["children"][0]["columns"].as_array().unwrap();
        assert!(fault_cols.iter().all(|c| c["key"] != "bitLabel"));
        let name_col = fault_cols
            .iter()
            .find(|c| c["key"] == "displayName")
            .unwrap();
        assert!(name_col["width"].as_f64().unwrap() >= 250.0);
        assert_eq!(name_col["nowrap"], true);

        assert!(
            fault_cols.iter().all(|c| c["key"] != "severityUi"),
            "severity column should be removed"
        );
        let action_col = fault_cols.iter().find(|c| c["key"] == "actionUi").unwrap();
        let recovery_col = fault_cols.iter().find(|c| c["key"] == "recovery").unwrap();
        let action_opts = action_col["options"].as_array().unwrap();
        let action_values: Vec<&str> = action_opts
            .iter()
            .filter_map(|o| o["value"].as_str())
            .collect();
        assert_eq!(action_values, ["none", "warning", "stop", "brake"]);
        let action_w = column_control_width(
            action_col,
            action_col["width"].as_f64().unwrap() as f32,
            false,
        );
        assert!(binary_choice_eligible(action_opts, action_w));
        let rec_w = column_control_width(
            recovery_col,
            recovery_col["width"].as_f64().unwrap() as f32,
            true,
        );
        let rec_opts = [
            json!({"value": "command", "label": "手动", "note": "手动恢复"}),
            json!({"value": "automatic", "label": "自动", "note": "自动恢复"}),
            json!({"value": "power_cycle", "label": "复位", "note": "复位恢复"}),
        ];
        assert!(binary_choice_eligible(&rec_opts, rec_w));

        let word_cards: Vec<_> = blocks
            .iter()
            .filter(|b| b["tocGroup"] == "故障字")
            .collect();
        assert_eq!(word_cards.len(), 6);
        for (idx, card) in word_cards.iter().enumerate() {
            assert!(
                card["tocTitle"]
                    .as_str()
                    .is_some_and(|s| s.starts_with(&format!("字 {idx}")))
            );
            let table = &card["children"][0];
            assert_eq!(table["filter"]["key"], "wordIndex");
            assert_eq!(table["filter"]["value"], idx);
            let status_col = table["columns"]
                .as_array()
                .unwrap()
                .iter()
                .find(|c| c["key"] == "statusText")
                .unwrap();
            assert_eq!(status_col["display"], "status_icon");
            assert_eq!(status_col["align"], "center");
        }

        let row0 = json!({ "wordIndex": 0, "id": "phase_loss" });
        let row2 = json!({ "wordIndex": 2, "id": "numeric" });
        let f0 = ("wordIndex".to_owned(), json!(0));
        assert!(matches_row_filter(&row0, Some(&f0)));
        assert!(!matches_row_filter(&row2, Some(&f0)));
        assert!(matches_row_filter(&row2, None));

        let scheduler: Value = serde_json::from_str(include_str!(
            "../../../../../workbench/pages/configure_app_scheduler.json"
        ))
        .expect("scheduler page json");
        assert_eq!(scheduler["blocks"][2]["kind"], "catalog_module");
        assert_eq!(scheduler["blocks"][2]["moduleId"], "app-scheduler");
        assert_eq!(scheduler["blocks"][3]["title"], "调度任务");
        let sched_cols = scheduler["blocks"][3]["children"][0]["columns"]
            .as_array()
            .unwrap();
        assert!(!sched_cols.iter().any(|c| c["key"] == "entries"));
        assert_eq!(
            sched_cols
                .iter()
                .map(|c| c["key"].as_str().unwrap())
                .collect::<Vec<_>>(),
            ["sdoIndex", "name", "priority", "frequencyHz"]
        );
    }

    #[test]
    fn status_icon_and_group_headings_distinguish_levels_without_inline_status_text() {
        use nsh_core::{ApproxTextEngine, Core, MountItem, element::Root};

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct TestVisualsProps {}

        #[component]
        fn TestVisuals(_props: TestVisualsProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let col = json!({"key": "statusText", "display": "status_icon"});
            let on_row = json!({"enabled": true, "statusText": "已启用"});
            let off_row = json!({"enabled": false, "statusText": "未启用"});
            view()
                .flex()
                .flex_col()
                .child(render_group_heading(None, 1, 1, "校准".into(), 0))
                .child(render_group_heading(None, 2, 2, "编码器校准".into(), 1))
                .child(render_group_heading(None, 3, 3, "弓望".into(), 2))
                .child(render_status_icon_cell(&col, &on_row, "statusText"))
                .child(render_status_icon_cell(&col, &off_row, "statusText"))
        }

        let mut core = Core::new(ApproxTextEngine, Size::new(px(400.0), px(200.0)));
        core.mount_root(&Root::new::<TestVisuals>(TestVisualsProps::default));
        let mount = core.commit().expect("mount visual elements");

        let mut l1_size = None;
        let mut l2_size = None;
        let mut l3_size = None;
        let mut l1_weight = None;
        let mut l2_weight = None;
        let mut l3_weight = None;
        for item in &mount.items {
            if let MountItem::Text { text, .. } = item {
                assert_ne!(text.text.as_str(), "已启用");
                assert_ne!(text.text.as_str(), "未启用");
                if text.text.as_str() == "校准" {
                    l1_size = Some(text.spans[0].style.font_size.0);
                    l1_weight = Some(text.spans[0].style.font_weight);
                } else if text.text.as_str() == "编码器校准" {
                    l2_size = Some(text.spans[0].style.font_size.0);
                    l2_weight = Some(text.spans[0].style.font_weight);
                } else if text.text.as_str() == "弓望" {
                    l3_size = Some(text.spans[0].style.font_size.0);
                    l3_weight = Some(text.spans[0].style.font_weight);
                }
            }
        }
        assert!(l1_size.unwrap() > l2_size.unwrap());
        assert!(l2_size.unwrap() > l3_size.unwrap());
        assert_eq!(l1_weight, Some(700));
        assert_eq!(l2_weight, Some(600));
        assert_eq!(l3_weight, Some(500));
    }
}
