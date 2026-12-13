use super::*;

fn visible_stats<'a>(rows: &'a [Value], visible: &[String]) -> Vec<&'a Value> {
    visible
        .iter()
        .filter_map(|id| {
            rows.iter()
                .find(|row| row["id"].as_str() == Some(id.as_str()))
        })
        .collect()
}

pub(super) fn render_stats_table_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let rows_path = block["rowsPath"]
        .as_str()
        .unwrap_or("$scope/statsRows")
        .to_owned();
    let headers: Vec<String> = block["headers"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let col_count = headers.len().max(1);
    let first_hdr = headers.first().cloned().unwrap_or_default();
    let rest_hdrs: Vec<String> = headers.into_iter().skip(1).collect();

    let c_rows = ctx.clone();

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
                .py_1p5()
                .bg(pal::CARD_SUBTLE)
                .border_b_1()
                .border_color(pal::BORDER)
                .child(
                    text(first_hdr)
                        .w(px(124.0))
                        .flex_shrink_0()
                        .pr_1p5()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_MUTED),
                )
                .children(rest_hdrs.into_iter().map(|h| {
                    text(h)
                        .flex_1()
                        .min_w(px(52.0))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_MUTED)
                })),
        )
        .child(scroll().flex_1().w_full().child(dynamic(move || {
            let rows = with_tracked_data(&c_rows, false, true, |dc| {
                dc.resolve(&rows_path)
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
            });
            let visible = c_rows.active_scope_channels.get();
            if rows.is_empty() || visible.is_empty() || c_rows.active_scope().is_none() {
                return view().into_element();
            }
            let rows = visible_stats(&rows, &visible);
            let mut list = view().flex().flex_col().w_full();
            for r in rows {
                let cells = r["cells"].as_array().cloned().unwrap_or_default();
                let mut row_v = view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .px_3()
                    .py_1p5()
                    .border_b_1()
                    .border_color(pal::BORDER);
                for i in 0..col_count {
                    let txt = cells
                        .get(i)
                        .and_then(Value::as_str)
                        .unwrap_or("-")
                        .to_owned();
                    if i == 0 {
                        row_v = row_v.child(
                            text(txt)
                                .w(px(124.0))
                                .flex_shrink_0()
                                .pr_1p5()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_PRIMARY),
                        );
                    } else {
                        row_v = row_v.child(
                            text(txt)
                                .flex_1()
                                .min_w(px(52.0))
                                .text_xs()
                                .text_color(pal::TEXT_SECONDARY),
                        );
                    }
                }
                list = list.child(row_v);
            }
            list.into_element()
        })))
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_visible_channels_appear_in_plot_order() {
        let rows = [json!({"id":"a"}), json!({"id":"b"}), json!({"id":"c"})];
        assert!(visible_stats(&rows, &[]).is_empty());
        let visible = ["c".to_owned(), "a".to_owned(), "unknown".to_owned()];
        assert_eq!(visible_stats(&rows, &visible), vec![&rows[2], &rows[0]]);
    }
}
