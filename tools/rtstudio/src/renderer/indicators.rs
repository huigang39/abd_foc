use super::*;

pub(super) fn render_env_checks_grid_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let items_path = block["itemsPath"]
        .as_str()
        .unwrap_or("$code/buildEnv/envChecks")
        .to_owned();
    let c = ctx.clone();

    dynamic(move || {
        let items = with_tracked_data(&c, false, false, |dc| {
            dc.resolve(&items_path)
                .as_array()
                .cloned()
                .unwrap_or_default()
        });
        let mut row = view().flex().flex_row().flex_wrap().w_full().gap_2();
        for item in items {
            let name = item["name"].as_str().unwrap_or("").to_owned();
            let status = item["status"].as_str().unwrap_or("").to_owned();
            let ready = item["ready"].as_bool().unwrap_or(true);
            row = row.child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .flex_1()
                    .min_w(px(140.0))
                    .px_3()
                    .py_2p5()
                    .rounded_md()
                    .bg(pal::CARD_SUBTLE)
                    .border_1()
                    .border_color(pal::BORDER)
                    .child(
                        text(name)
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal::TEXT_PRIMARY),
                    )
                    .child(
                        text(status)
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if ready { pal::SUCCESS } else { pal::WARNING }),
                    ),
            );
        }
        row.into_element()
    })
    .into_element()
}

pub(super) fn render_status_banner_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let path = block["textPath"].as_str().unwrap_or("").to_owned();
    let c = ctx.clone();
    dynamic(move || {
        let txt = with_tracked_data(&c, false, false, |dc| {
            value_to_plain_str(&dc.resolve(&path))
        });
        if txt.is_empty() {
            return view().into_element();
        }
        view()
            .p_2p5()
            .rounded_md()
            .bg(pal::CARD_SUBTLE)
            .border_1()
            .border_color(pal::BORDER)
            .child(text(txt).text_xs().text_color(pal::TEXT_PRIMARY))
            .into_element()
    })
    .into_element()
}

pub(super) fn render_status_control_box_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let title = block["title"].as_str().unwrap_or("").trim().to_owned();
    let lbl_path = block["badgeLabelPath"].as_str().unwrap_or("").to_owned();
    let tone_path = block["badgeTonePath"].as_str().unwrap_or("").to_owned();
    let btns = block["buttons"].as_array().cloned().unwrap_or_default();

    let mut btn_row = view().flex().flex_row().items_center().w_full().gap_1p5();
    for b in &btns {
        btn_row = btn_row.child(render_button_spec_opts(ctx, b, true, true));
    }

    let mut card = view()
        .flex()
        .flex_col()
        .w_full()
        .p_2p5()
        .gap_2()
        .rounded_lg()
        .bg(pal::CARD_SUBTLE)
        .border_1()
        .border_color(pal::BORDER);

    if !title.is_empty() {
        let c = ctx.clone();
        card = card.child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(title)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .when(!lbl_path.is_empty(), |hdr| {
                    hdr.child(dynamic(move || {
                        with_tracked_data(&c, true, false, |dc| {
                            let l = dc.resolve(&lbl_path).as_str().unwrap_or("-").to_owned();
                            let t = dc
                                .resolve(&tone_path)
                                .as_str()
                                .unwrap_or("neutral")
                                .to_owned();
                            status_badge(l, &t)
                        })
                    }))
                }),
        );
    }

    card.child(btn_row).into_element()
}

pub(super) fn render_kpi_grid_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let items = block["items"].as_array().cloned().unwrap_or_default();
    let min_w = block["minItemWidth"].as_f64().unwrap_or(128.0) as f32;
    let conn_path = block["connectedPath"].as_str().map(str::to_owned);
    let track_fast = conn_path.is_some()
        || items
            .iter()
            .any(|it| it["valuePath"].as_str().is_some_and(path_needs_fast_link));

    let c = ctx.clone();
    dynamic(move || {
        with_tracked_data(&c, track_fast, false, |dc| {
            let connected = conn_path
                .as_ref()
                .map(|cp| dc.resolve(cp).as_bool() == Some(true))
                .unwrap_or(true);

            let mut row = view().flex().flex_row().flex_wrap().w_full().gap_2();
            for it in &items {
                let lbl = it["label"].as_str().unwrap_or("");
                let unit = it["unit"].as_str().unwrap_or("");
                let prefix = it["prefix"].as_str().unwrap_or("");
                let sub_prefix = it["subPrefix"].as_str().unwrap_or("");
                let dec_opt = it["decimals"].as_u64().map(|d| d as usize);

                let eval_item_val = |formula_opt: Option<&str>,
                                     vp_opt: Option<&str>,
                                     tpl_opt: Option<&str>|
                 -> String {
                    if !connected {
                        "-".into()
                    } else if let Some(formula) = formula_opt {
                        let dec = dec_opt.unwrap_or(2);
                        dc.eval_formula(formula)
                            .map(|v| format!("{v:.dec$}"))
                            .unwrap_or_else(|| "-".into())
                    } else if let Some(vp) = vp_opt {
                        let raw = dc.resolve(vp);
                        if let Some(d) = dec_opt {
                            raw.as_f64()
                                .map(|v| format!("{v:.d$}"))
                                .unwrap_or_else(|| "0".into())
                        } else {
                            value_to_plain_str(&raw)
                        }
                    } else if let Some(tpl) = tpl_opt {
                        dc.interpolate(tpl)
                    } else {
                        "-".into()
                    }
                };

                let val_str = eval_item_val(
                    it["formula"].as_str(),
                    it["valuePath"].as_str(),
                    it["value"].as_str(),
                );
                let has_sub = it.get("subFormula").is_some_and(|v| !v.is_null())
                    || it.get("subValuePath").is_some_and(|v| !v.is_null())
                    || it.get("subValue").is_some_and(|v| !v.is_null());

                if has_sub {
                    let sub_val_str = eval_item_val(
                        it["subFormula"].as_str(),
                        it["subValuePath"].as_str(),
                        it["subValue"].as_str(),
                    );
                    let mk_line = |tag: &str, v_txt: String| {
                        view()
                            .flex()
                            .flex_row()
                            .items_baseline()
                            .justify_between()
                            .w_full()
                            .gap_2()
                            .child(text(tag.to_owned()).text_xs().text_color(pal::TEXT_MUTED))
                            .child(
                                view()
                                    .flex()
                                    .flex_row()
                                    .items_baseline()
                                    .gap_1()
                                    .child(
                                        text(v_txt)
                                            .app_class("tabular-nums")
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(pal::TEXT_PRIMARY),
                                    )
                                    .when(!unit.is_empty(), |s| {
                                        s.child(
                                            text(unit.to_owned())
                                                .text_xs()
                                                .text_color(pal::TEXT_MUTED),
                                        )
                                    }),
                            )
                    };
                    row = row.child(
                        view()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(min_w.max(150.0)))
                            .px_3()
                            .py_2()
                            .gap_1()
                            .rounded_md()
                            .bg(pal::CARD_BG)
                            .border_1()
                            .border_color(pal::BORDER)
                            .child(
                                text(lbl.to_owned())
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(pal::TEXT_SECONDARY),
                            )
                            .child(mk_line(prefix, val_str))
                            .child(mk_line(sub_prefix, sub_val_str)),
                    );
                } else if (min_w - 128.0).abs() > 1.0 {
                    row = row.child(
                        view()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(min_w))
                            .px_2p5()
                            .py_1p5()
                            .rounded_md()
                            .bg(pal::CARD_BG)
                            .border_1()
                            .border_color(pal::BORDER)
                            .child(text(lbl.to_owned()).text_xs().text_color(pal::TEXT_FAINT))
                            .child(
                                view()
                                    .flex()
                                    .flex_row()
                                    .items_baseline()
                                    .gap_1()
                                    .child(
                                        text(val_str)
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(pal::TEXT_PRIMARY),
                                    )
                                    .when(!unit.is_empty(), |s| {
                                        s.child(
                                            text(unit.to_owned())
                                                .text_xs()
                                                .text_color(pal::TEXT_MUTED),
                                        )
                                    }),
                            ),
                    );
                } else {
                    row = row.child(kpi_tile(lbl, val_str, unit, None));
                }
            }
            row.into_element()
        })
    })
    .into_element()
}
