use super::*;

pub(super) struct ParameterRow {
    pub(super) index: Option<String>,
    pub(super) name: String,
    pub(super) field: AnyElement,
    pub(super) range: String,
    pub(super) disabled: bool,
    pub(super) span_range: bool,
}

#[derive(Clone, Copy)]
pub(super) enum ParameterColumns {
    Indexed { compact: bool },
    Stored { compact: bool },
    Plain,
}

pub(super) fn parameter_table(
    rows: Vec<ParameterRow>,
    columns: ParameterColumns,
    value_heading: &'static str,
) -> AnyElement {
    if rows.is_empty() {
        return view().into_element();
    }
    let compact_range = rows
        .iter()
        .all(|row| row.span_range || row.range.is_empty() || row.range == "-");
    let (index_width, label_width, mut range_width) = match columns {
        ParameterColumns::Indexed { compact: true } => (78., 124., 128.),
        ParameterColumns::Indexed { compact: false } => (80., 156., 136.),
        ParameterColumns::Stored { compact: true } => (78., 124., 92.),
        ParameterColumns::Stored { compact: false } => (80., 156., 136.),
        ParameterColumns::Plain => (0., 156., 136.),
    };
    if compact_range {
        range_width = 52.;
    }
    let value_width = 144.;
    let hdr = view()
        .flex()
        .flex_row()
        .items_center()
        .px_3p5()
        .py_1p5()
        .bg(pal::card_subtle())
        .border_b_1()
        .border_color(pal::BORDER)
        .when(index_width > 0., |header| {
            header.child(
                text("索引")
                    .w(px(index_width))
                    .flex_shrink_0()
                    .pr_2()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::TEXT_MUTED),
            )
        })
        .child(
            text("名称")
                .w(px(label_width))
                .flex_shrink_0()
                .pr_3()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_MUTED),
        )
        .child(
            text(value_heading)
                .flex_1()
                .min_w(px(value_width))
                .pr_3()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_MUTED),
        )
        .child(
            text(if matches!(columns, ParameterColumns::Stored { .. }) {
                "单位"
            } else {
                "范围"
            })
            .w(px(range_width))
            .flex_shrink_0()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(pal::TEXT_MUTED),
        );

    let total = rows.len();
    let row_padding = f32::from(crate::theme::live::current().layout.row_padding);
    let mut body = view().flex().flex_col().w_full();
    for (
        idx,
        ParameterRow {
            index,
            name: lbl,
            field: ctrl,
            range: range_txt,
            disabled: is_disabled,
            span_range,
        },
    ) in rows.into_iter().enumerate()
    {
        let row = view()
            .flex()
            .flex_row()
            .items_center()
            .px_3p5()
            .py(px(row_padding))
            .when(idx % 2 == 1, |v| v.bg(pal::TABLE_ZEBRA))
            .when(idx + 1 < total, |v| {
                v.border_b_1().border_color(pal::BORDER)
            })
            .when(is_disabled, |v| v.opacity(0.48))
            .when(index_width > 0., |row| {
                let mut cell = view()
                    .flex()
                    .flex_col()
                    .w(px(index_width))
                    .flex_shrink_0()
                    .pr_2();
                if let Some(index) = index {
                    for value in index.lines() {
                        cell = cell.child(
                            text(value.to_owned())
                                .app_class("tabular-nums")
                                .text_xs()
                                .text_color(pal::TEXT_SECONDARY),
                        );
                    }
                }
                row.child(cell)
            })
            .child(
                view()
                    .flex()
                    .flex_col()
                    .w(px(label_width))
                    .flex_shrink_0()
                    .pr_3()
                    .child(
                        text(lbl)
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if is_disabled {
                                pal::TEXT_FAINT
                            } else {
                                pal::TEXT_PRIMARY
                            }),
                    ),
            );
        let row = if span_range {
            row.child(
                view()
                    .flex_1()
                    .min_w(px(value_width + range_width))
                    .child(ctrl),
            )
        } else {
            row.child(
                view()
                    .flex_1()
                    .min_w(px(value_width))
                    .pr_3()
                    .child(view().w_full().max_w(px(360.0)).child(ctrl)),
            )
            .child(
                text(range_txt)
                    .w(px(range_width))
                    .flex_shrink_0()
                    .app_class("tabular-nums")
                    .text_xs()
                    .text_color(pal::TEXT_SECONDARY),
            )
        };
        body = body.child(row);
    }

    let table = view()
        .flex()
        .flex_col()
        .w_full()
        .min_w(px(index_width
            + label_width
            + value_width
            + range_width
            + 28.))
        .rounded_md()
        .border_1()
        .border_color(pal::BORDER)
        .overflow_hidden()
        .child(hdr)
        .child(body);
    scroll().horizontal().w_full().child(table).into_element()
}

pub(super) fn project_schema_fields<'a>(
    code: &'a Value,
    spec: &'a Value,
) -> impl Iterator<Item = &'a Value> {
    let group = spec["group"].as_str();
    spec["fieldsPath"]
        .as_str()
        .and_then(|path| path.strip_prefix("$code"))
        .and_then(|path| code.pointer(path))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(move |field| group.is_none_or(|name| field["group"] == name))
}

pub(super) fn render_param_table_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let items = Rc::new(block["children"].as_array().cloned().unwrap_or_default());
    let project_only = block["projectOnly"] == true;
    let columns = if block["showIndex"] == false {
        ParameterColumns::Plain
    } else {
        ParameterColumns::Indexed { compact: false }
    };
    let items_meta = Rc::clone(&items);
    let c_meta = ctx.clone();
    let rows_meta = computed(move || {
        with_tracked_data(&c_meta, false, false, |dc| {
            let mut out = Vec::new();
            for (idx, item) in items_meta.iter().enumerate() {
                if item.get("when").is_some_and(|w| !w.is_null()) && !dc.eval_when(&item["when"]) {
                    continue;
                }
                let raw_lbl = item["label"].as_str().unwrap_or("");
                let lbl = dc.interpolate(raw_lbl);
                let is_disabled = item["readonly"].as_bool() == Some(true)
                    || (item.get("disabledWhen").is_some_and(|dw| !dw.is_null())
                        && dc.eval_when(&item["disabledWhen"]));
                let index = item["valuePath"]
                    .as_str()
                    .filter(|_| !project_only && item["projectOnly"] != true)
                    .and_then(|path| dc.code["sdoFieldIndices"][path].as_str())
                    .map(str::to_owned);
                if item["requiresSdo"] == true && index.is_none() {
                    continue;
                }
                out.push((idx, lbl, is_disabled, index));
            }
            out
        })
    });

    let c = ctx.clone();
    dynamic(move || {
        let active_rows = rows_meta.get();
        let mut rows = Vec::with_capacity(active_rows.len());
        for (idx, lbl, is_disabled, index) in active_rows {
            let item = &items[idx];
            if item["kind"] == "dynamic_fields" {
                let code = c.code_state.get();
                append_schema_rows(
                    &mut rows,
                    &c,
                    project_schema_fields(&code, item),
                    is_disabled,
                );
                continue;
            }
            rows.push(template_parameter_row(&c, item, lbl, index, is_disabled));
        }
        parameter_table(rows, columns, "数值")
    })
    .into_element()
}

pub(super) fn template_parameter_row(
    ctx: &StudioCtx,
    item: &Value,
    lbl: String,
    index: Option<String>,
    is_disabled: bool,
) -> ParameterRow {
    let control_kind = item["control"].as_str().unwrap_or("text");
    let range_txt = if let Some(range) = item["rangeText"].as_str().filter(|s| !s.is_empty()) {
        range.to_owned()
    } else if matches!(control_kind, "number" | "integer" | "slider_number") {
        format_range_bounds(
            item["min"].as_f64(),
            item["exclusiveMin"].as_bool().unwrap_or(false),
            item["max"].as_f64(),
        )
    } else {
        "-".into()
    };
    let mut bare = item.clone();
    bare["label"] = json!("");
    bare["bareControl"] = json!(true);
    bare["maxWidth"] = json!(360.0);
    if is_disabled {
        bare["readonly"] = json!(true);
    }
    let mut editor = ctx.clone();
    editor.indexed_field = index.is_some();
    let ctrl = render_field_block(&editor, &bare);
    let span_range =
        control_kind == "multiselect" && item["rangeText"].as_str().is_none_or(str::is_empty);
    ParameterRow {
        index,
        name: lbl,
        field: ctrl,
        range: range_txt,
        disabled: is_disabled,
        span_range,
    }
}

pub(super) fn build_schema_param_table<'a>(
    ctx: &StudioCtx,
    fields: impl IntoIterator<Item = &'a Value>,
    readonly: bool,
) -> AnyElement {
    let fields = fields.into_iter();
    let mut rows = Vec::with_capacity(fields.size_hint().0);
    append_schema_rows(&mut rows, ctx, fields, readonly);
    rows.sort_by_key(|row| {
        matches!(
            row.name.as_str(),
            "限幅" | "力矩限幅" | "电流限幅" | "输出限幅"
        )
    });
    parameter_table(rows, ParameterColumns::Indexed { compact: false }, "数值")
}

pub(super) fn append_schema_rows<'a>(
    rows: &mut Vec<ParameterRow>,
    ctx: &StudioCtx,
    fields: impl IntoIterator<Item = &'a Value>,
    readonly: bool,
) {
    for f in fields {
        let lbl = f["label"].as_str().unwrap_or("").to_owned();
        let ty = f["type"].as_str().unwrap_or("number");
        let f_disabled = f["disabled"].as_bool() == Some(true);
        let eff_readonly = readonly || f_disabled;
        let range_txt = if matches!(ty, "number" | "integer") {
            format_range_bounds(
                f["min"].as_f64(),
                f["exclusiveMin"].as_bool().unwrap_or(false),
                f["max"].as_f64(),
            )
        } else {
            "-".into()
        };
        let mut editor = ctx.clone();
        editor.indexed_field = f["sdoIndex"].is_string();
        let ctrl = render_schema_descriptor_control(&editor, f, eff_readonly);
        rows.push(ParameterRow {
            index: f["sdoIndex"].as_str().map(str::to_owned),
            name: lbl,
            field: ctrl,
            range: range_txt,
            disabled: eff_readonly,
            span_range: matches!(ty, "multiselect" | "array"),
        });
    }
}

pub(super) fn render_dynamic_fields_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let fields_path = block["fieldsPath"].as_str().unwrap_or("").to_owned();
    let c = ctx.clone();

    dynamic(move || {
        with_tracked_data(&c, false, false, |dc| {
            build_schema_param_table(&c, dc.rows(&fields_path), false)
        })
    })
    .into_element()
}

pub(super) fn render_dynamic_cards_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let cards_path = block["cardsPath"].as_str().unwrap_or("").to_owned();
    let c = ctx.clone();
    let saved_toc = use_context::<PageTocRegistry>();

    dynamic(move || {
        if let Some(ref t) = saved_toc {
            provide_context(t.clone());
        }
        with_tracked_data(&c, false, false, |dc| {
            schema_cards(&c, dc.rows(&cards_path))
        })
    })
    .into_element()
}

fn schema_cards(ctx: &StudioCtx, cards: &[Value]) -> AnyElement {
    if cards.is_empty() {
        return view().into_element();
    }
    let mut stack = Vec::new();
    for card in cards {
        let title = card["title"].as_str().unwrap_or("").to_owned();
        let Some(fields) = card["fields"].as_array() else {
            continue;
        };
        if fields.is_empty() {
            continue;
        }
        stack.push((
            fields.len(),
            section_card(
                title,
                "",
                None,
                build_schema_param_table(ctx, fields, false),
            ),
        ));
    }
    grouped_configuration_cards(stack)
}

pub(super) fn render_schema_descriptor_control(
    ctx: &StudioCtx,
    f: &Value,
    readonly: bool,
) -> AnyElement {
    let ty = f["type"].as_str().unwrap_or("number");
    let unit = f["unit"].as_str().unwrap_or("");
    let min = f["min"].as_f64();
    let excl = f["exclusiveMin"].as_bool().unwrap_or(false);
    let max = f["max"].as_f64();
    let val = &f["value"];
    let key = f["key"].as_str().unwrap_or("").to_owned();
    let op = f["op"].as_str().unwrap_or("set_pointer").to_owned();
    let ptr = f["pointer"].as_str().unwrap_or("").to_owned();
    let region = f["region"].as_str().unwrap_or("").to_owned();
    let task_id = f["taskId"].as_str().unwrap_or("").to_owned();
    let fault_id = f["faultId"].as_str().unwrap_or("").to_owned();

    let c = ctx.clone();
    let commit = move |new_val: Value| {
        if readonly {
            return;
        }
        if op.starts_with("set_flash_") {
            c.call_rtcode(
                "project.mutate",
                json!({ "op": op, "region": region, "sector": new_val }),
                None,
            );
        } else if op == "set_schedule_task_freq" {
            c.call_rtcode(
                "project.mutate",
                json!({ "op": op, "taskId": task_id, "frequencyHz": new_val }),
                None,
            );
        } else if op == "set_angle_delay" {
            c.call_rtcode(
                "project.mutate",
                json!({ "op": op, "delayCycles": new_val }),
                None,
            );
        } else if matches!(
            op.as_str(),
            "set_sensorless_param" | "set_sensorless_child_param" | "set_peripheral_pin"
        ) {
            c.call_rtcode(
                "project.mutate",
                json!({ "op": op, "key": key, "value": new_val }),
                None,
            );
        } else if op == "set_fault_detection" {
            c.call_rtcode(
                "project.mutate",
                json!({ "op": op, "faultId": fault_id, "key": key, "value": new_val }),
                None,
            );
        } else {
            c.call_rtcode(
                "project.mutate",
                json!({ "op": "set_pointer", "pointer": ptr, "value": new_val }),
                None,
            );
        }
    };

    match ty {
        "boolean" => {
            let cb = commit.clone();
            enable_select(val.as_bool().unwrap_or(false), 360.0, readonly, move |b| {
                cb(json!(b))
            })
        }
        "select" => {
            let opts = f["options"].as_array().cloned().unwrap_or_default();
            let cb = commit.clone();
            choice_or_dropdown_select(val, &opts, "-", 360.0, readonly, move |v| cb(v))
        }
        "multiselect" | "array" => {
            let opts = f["options"].as_array().cloned().unwrap_or_default();
            let cur = val.as_array().cloned().unwrap_or_default();
            let cb = commit.clone();
            multi_chip_selector(&cur, &opts, move |next| cb(Value::Array(next)))
        }
        "string" | "text" => {
            let cb = commit.clone();
            text_input_box(val.as_str().unwrap_or(""), "", readonly, move |s| {
                cb(json!(s))
            })
            .into_element()
        }
        _ => {
            let cb = commit;
            num_input_box(val.as_f64(), unit, min, excl, max, readonly, move |n| {
                cb(json!(n))
            })
        }
    }
}
