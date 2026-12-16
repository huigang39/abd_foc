use super::*;

pub(super) fn render_data_table_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let rows_path = block["rowsPath"].as_str().unwrap_or("").to_owned();
    let cols = block["columns"].as_array().cloned().unwrap_or_default();
    let c = ctx.clone();
    let min_width = block["minWidth"].as_f64().unwrap_or_default() as f32;

    dynamic(move || {
        let table = with_tracked_data(&c, false, false, |dc| {
            build_table_view(&c, &cols, dc.rows(&rows_path))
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
        .unwrap_or("搜索…")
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
        .bg(pal::APP_BG)
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .px_3()
                .py_2()
                .bg(pal::CARD_SUBTLE)
                .border_b_1()
                .border_color(pal::BORDER)
                .child(search_bar_el),
        )
        .child(scroll().flex_1().w_full().child(dynamic(move || {
            let q = search_sig.get().trim().to_ascii_lowercase();
            with_tracked_data(&c, false, false, |dc| {
                let rows = dc.rows(&rows_path).iter().filter(|r| {
                    q.is_empty()
                        || cols.iter().any(|col| {
                            col["key"]
                                .as_str()
                                .and_then(|k| r[k].as_str())
                                .is_some_and(|s| s.to_ascii_lowercase().contains(&q))
                        })
                });
                build_flat_rows_view(&c, &cols, rows)
            })
        })))
        .into_element()
}

fn substitute_row_placeholders(template: &Value, row: &Value) -> Value {
    match template {
        Value::String(s) => {
            if let Some(rk) = s
                .strip_prefix("{{$row/")
                .and_then(|t| t.strip_suffix("}}"))
                .or_else(|| s.strip_prefix("$row/"))
            {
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

fn build_table_view(ctx: &StudioCtx, cols: &[Value], rows: &[Value]) -> AnyElement {
    let mut hdr = view()
        .flex()
        .flex_row()
        .items_center()
        .px_3()
        .py_2()
        .bg(pal::CARD_SUBTLE)
        .border_b_1()
        .border_color(pal::BORDER);

    for col in cols {
        let title = col["title"].as_str().unwrap_or("").to_owned();
        let is_flex = col["flex"].as_bool().unwrap_or(false);
        let w = col["width"].as_f64().unwrap_or(120.0) as f32;
        let t = text(title)
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(pal::TEXT_MUTED);
        hdr = hdr.child(if is_flex {
            t.flex_1()
        } else {
            t.w(px(w)).flex_shrink_0()
        });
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
        .child(build_flat_rows_view(ctx, cols, rows.iter()))
        .into_element()
}

fn build_flat_rows_view<'a>(
    ctx: &StudioCtx,
    cols: &[Value],
    rows: impl Iterator<Item = &'a Value>,
) -> AnyElement {
    let mut body = view().flex().flex_col().w_full();
    let mut rows = rows.peekable();
    while let Some(r) = rows.next() {
        let mut row_v = view()
            .flex()
            .flex_row()
            .items_center()
            .px_3()
            .py_1p5()
            .when(rows.peek().is_some(), |v| {
                v.border_b_1().border_color(pal::BORDER)
            });
        for col in cols {
            let key = col["key"].as_str().unwrap_or("");
            let is_flex = col["flex"].as_bool().unwrap_or(false);
            let w = col["width"].as_f64().unwrap_or(120.0) as f32;
            let tone = col["tone"].as_str().unwrap_or("primary");
            let control = col["control"].as_str().unwrap_or("");
            let row_readonly = col["readonlyKey"]
                .as_str()
                .and_then(|rk| r[rk].as_bool())
                .unwrap_or(false);
            let fg = match tone {
                "accent" => pal::ACCENT_BLUE,
                "muted" => pal::TEXT_MUTED,
                _ => pal::TEXT_PRIMARY,
            };

            let cell_el: AnyElement = if !control.is_empty() && !row_readonly {
                let row_act = substitute_row_placeholders(&col["onChange"], r);
                let c_act = ctx.clone();
                let ctrl_w = (w - 10.0).max(72.0);
                match control {
                    "select" => {
                        let opts = col["rowOptionsKey"]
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
                        dropdown_select(&r[key], &opts, "-", ctrl_w, move |v| {
                            c_act.execute_action(&row_act, v, None);
                        })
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
                            .w(px(ctrl_w))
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
                            .w(px(ctrl_w))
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
            } else {
                let val_txt = col["readonlyTextKey"]
                    .as_str()
                    .and_then(|tk| r[tk].as_str())
                    .map(str::to_owned)
                    .unwrap_or_else(|| value_to_plain_str(&r[key]));
                text(if val_txt.is_empty() {
                    "-".into()
                } else {
                    val_txt
                })
                .text_xs()
                .font_weight(if tone == "primary" {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .text_color(fg)
                .into_element()
            };

            row_v = row_v.child(if is_flex {
                view().flex_1().min_w(px(0.0)).pr_2().child(cell_el)
            } else {
                view().w(px(w)).flex_shrink_0().pr_2().child(cell_el)
            });
        }
        body = body.child(row_v);
    }
    body.into_element()
}
