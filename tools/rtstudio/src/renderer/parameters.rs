use super::*;

pub(super) fn build_param_table_shell(
    rows: Vec<(String, AnyElement, String, bool)>,
    compact: bool,
) -> AnyElement {
    parameter_table(
        rows.into_iter()
            .map(|(name, field, range, disabled)| ParameterRow {
                index: None,
                name,
                field,
                range,
                disabled,
            })
            .collect(),
        compact,
        "数值",
    )
}

pub(super) struct ParameterRow {
    pub(super) index: Option<String>,
    pub(super) name: String,
    pub(super) field: AnyElement,
    pub(super) range: String,
    pub(super) disabled: bool,
}

pub(super) fn parameter_table(
    rows: Vec<ParameterRow>,
    compact: bool,
    value_heading: &'static str,
) -> AnyElement {
    if rows.is_empty() {
        return view().into_element();
    }
    let indexed = rows.iter().any(|r| r.index.is_some());
    let stack_range = compact && !indexed;
    let label_width = if compact {
        124.
    } else if indexed {
        168.
    } else {
        236.
    };
    let value_width = if indexed {
        144.
    } else if compact {
        0.
    } else {
        200.
    };
    let show_range =
        indexed || !compact && rows.iter().any(|r| !matches!(r.range.trim(), "" | "-"));
    let range_width = if compact { 128. } else { 148. };
    let index_width = if compact { 78. } else { 94. };
    let hdr = view()
        .flex()
        .flex_row()
        .items_center()
        .px_3p5()
        .py_1p5()
        .bg(pal::CARD_SUBTLE)
        .border_b_1()
        .border_color(pal::BORDER)
        .when(indexed, |row| {
            row.child(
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
                .when(!stack_range, |v| v.pr_3())
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_MUTED),
        )
        .when(show_range, |h| {
            h.child(
                text("范围")
                    .w(px(range_width))
                    .flex_shrink_0()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::TEXT_MUTED),
            )
        });

    let total = rows.len();
    let mut body = view().flex().flex_col().w_full();
    for (
        idx,
        ParameterRow {
            index,
            name: lbl,
            field: ctrl,
            range: range_txt,
            disabled: is_disabled,
        },
    ) in rows.into_iter().enumerate()
    {
        body = body.child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .px_3p5()
                .py_1p5()
                .when(idx + 1 < total, |v| {
                    v.border_b_1().border_color(pal::BORDER)
                })
                .when(is_disabled, |v| v.opacity(0.48))
                .when(indexed, |row| {
                    row.child(
                        text(index.unwrap_or_else(|| "—".into()))
                            .w(px(index_width))
                            .flex_shrink_0()
                            .pr_2()
                            .app_class("tabular-nums")
                            .text_xs()
                            .text_color(pal::TEXT_SECONDARY),
                    )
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
                        )
                        .when(
                            stack_range && !range_txt.is_empty() && range_txt != "-",
                            |label| {
                                label.child(
                                    text(range_txt.clone())
                                        .text_xs()
                                        .text_color(pal::TEXT_MUTED),
                                )
                            },
                        ),
                )
                .child(
                    view()
                        .flex_1()
                        .min_w(px(value_width))
                        .when(!stack_range, |v| v.pr_3())
                        .child(view().w_full().max_w(px(360.0)).child(ctrl)),
                )
                .when(show_range, |r_view| {
                    r_view.child(
                        text(range_txt)
                            .w(px(range_width))
                            .flex_shrink_0()
                            .app_class("tabular-nums")
                            .text_xs()
                            .text_color(pal::TEXT_SECONDARY),
                    )
                }),
        );
    }

    let table = view()
        .flex()
        .flex_col()
        .w_full()
        .when(indexed, |t| {
            t.min_w(px(index_width
                + label_width
                + value_width
                + range_width
                + 32.))
        })
        .rounded_md()
        .border_1()
        .border_color(pal::BORDER)
        .overflow_hidden()
        .child(hdr)
        .child(body);
    if indexed {
        scroll().horizontal().w_full().child(table).into_element()
    } else {
        table.into_element()
    }
}

pub(super) fn render_param_table_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let items = block["children"].as_array().cloned().unwrap_or_default();
    let items_meta = items.clone();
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
                out.push((idx, lbl, is_disabled));
            }
            out
        })
    });

    let c = ctx.clone();
    dynamic(move || {
        let active_rows = rows_meta.get();
        let mut rows = Vec::with_capacity(active_rows.len());
        for (idx, lbl, is_disabled) in active_rows {
            let item = &items[idx];
            let control_kind = item["control"].as_str().unwrap_or("text");
            let range_txt = if matches!(control_kind, "number" | "integer" | "slider_number") {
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
            let ctrl = render_field_block(&c, &bare);
            rows.push((lbl, ctrl, range_txt, is_disabled));
        }
        build_param_table_shell(rows, false)
    })
    .into_element()
}

pub(super) fn build_schema_param_table(
    ctx: &StudioCtx,
    fields: &[Value],
    readonly: bool,
) -> AnyElement {
    let mut rows = Vec::with_capacity(fields.len());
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
        let ctrl = render_schema_descriptor_control(ctx, f, eff_readonly);
        rows.push((lbl, ctrl, range_txt, eff_readonly));
    }
    build_param_table_shell(rows, false)
}

pub(super) fn render_dynamic_fields_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let fields_path = block["fieldsPath"].as_str().unwrap_or("").to_owned();
    let c = ctx.clone();

    dynamic(move || {
        let fields = with_tracked_data(&c, false, false, |dc| {
            dc.resolve(&fields_path)
                .as_array()
                .cloned()
                .unwrap_or_default()
        });
        build_schema_param_table(&c, &fields, false)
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
        let cards = with_tracked_data(&c, false, false, |dc| {
            dc.resolve(&cards_path)
                .as_array()
                .cloned()
                .unwrap_or_default()
        });
        if cards.is_empty() {
            return view().into_element();
        }
        let mut stack = view().flex().flex_col().w_full().gap_3p5();
        for card in &cards {
            let title = card["title"].as_str().unwrap_or("").to_owned();
            let fields = card["fields"].as_array().cloned().unwrap_or_default();
            if fields.is_empty() {
                continue;
            }
            stack = stack.child(section_card(
                title,
                "",
                None,
                build_schema_param_table(&c, &fields, false),
            ));
        }
        stack.into_element()
    })
    .into_element()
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
        } else if op == "set_sensorless_param" || op == "set_sensorless_child_param" {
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
            if readonly {
                let cur_str = value_to_plain_str(val);
                let disp = opts
                    .iter()
                    .find(|o| value_to_plain_str(&o["value"]) == cur_str)
                    .and_then(|o| o["label"].as_str())
                    .unwrap_or(&cur_str)
                    .to_owned();
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .max_w(px(360.0))
                    .h(px(30.0))
                    .px_2p5()
                    .rounded_md()
                    .bg(pal::MUTED_BG)
                    .border_1()
                    .border_color(pal::BORDER)
                    .child(text(disp).text_xs().text_color(pal::TEXT_FAINT))
                    .into_element()
            } else {
                let cb = commit.clone();
                dropdown_select(val, &opts, "-", 360.0, move |v| cb(v))
            }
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
        }
        _ => {
            let cb = commit;
            num_input_box(val.as_f64(), unit, min, excl, max, readonly, move |n| {
                cb(json!(n))
            })
        }
    }
}
