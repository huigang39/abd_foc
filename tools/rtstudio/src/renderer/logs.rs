use super::*;

pub(super) fn render_log_table_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let rows_path = block["rowsPath"]
        .as_str()
        .unwrap_or("$link/logs")
        .to_owned();
    let c_rows = ctx.clone();

    view()
        .flex()
        .flex_col()
        .w_full()
        .h_full()
        .bg(pal::APP_BG)
        .child(scroll().flex_1().w_full().child(dynamic(move || {
            let logs = with_tracked_data(&c_rows, true, false, |dc| {
                dc.resolve(&rows_path)
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
            });
            let mut list = view().flex().flex_col().w_full();
            let mut last_date = String::new();
            for entry in logs {
                let date_s = entry["date"].as_str().unwrap_or("").trim();
                if !date_s.is_empty() && date_s != last_date {
                    last_date = date_s.to_owned();
                    list = list.child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_3()
                            .px_3()
                            .py_1()
                            .bg(pal::CARD_SUBTLE)
                            .border_b_1()
                            .border_color(pal::BORDER)
                            .child(
                                text(last_date.clone())
                                    .text_size(px(11.0))
                                    .font_family(pal::FONT_MONO)
                                    .text_color(pal::TEXT_FAINT),
                            )
                            .child(view().flex_1().h(px(1.0)).bg(pal::BORDER)),
                    );
                }
                let ts_txt = entry["timestamp"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        let t = entry["timeS"].as_f64().unwrap_or(0.0);
                        format!("{t:6.2}s")
                    });
                let lvl = entry["level"].as_str().unwrap_or("info");
                let src = entry["source"].as_str().unwrap_or("-");
                let msg = entry["message"].as_str().unwrap_or("");
                let lvl_c = match lvl {
                    "warn" => pal::WARNING,
                    "error" | "danger" => pal::DANGER,
                    _ => pal::TEXT_FAINT,
                };
                list = list.child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2p5()
                        .px_3()
                        .py_1()
                        .border_b_1()
                        .border_color(pal::BORDER)
                        .child(
                            text(ts_txt)
                                .w(px(86.0))
                                .flex_shrink_0()
                                .text_xs()
                                .font_family(pal::FONT_MONO)
                                .text_color(pal::TEXT_FAINT),
                        )
                        .child(
                            text(src.to_owned())
                                .w(px(72.0))
                                .flex_shrink_0()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(lvl_c),
                        )
                        .child(
                            text(msg.to_owned())
                                .flex_1()
                                .text_xs()
                                .text_color(pal::TEXT_PRIMARY),
                        ),
                );
            }
            list.into_element()
        })))
        .into_element()
}
