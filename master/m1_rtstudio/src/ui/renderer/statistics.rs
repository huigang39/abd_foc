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
        .bg(pal::app_bg())
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .px_3()
                .py_1p5()
                .bg(pal::card_subtle())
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
        .child(
            view()
                .flex()
                .flex_col()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(dynamic(move || {
                    let visible = c_rows.active_scope_channels.get();
                    if c_rows.active_scope().is_none() {
                        return empty_state_with_hint(
                            "stats",
                            "暂无通道统计数据",
                            "打开示波器并添加通道后将在此显示统计值",
                        );
                    }
                    if visible.is_empty() {
                        return empty_state_with_hint(
                            "stats",
                            "未选择统计通道",
                            "请在示波器或 PDO 面板中选择需要监视的通道",
                        );
                    }
                    with_tracked_data(&c_rows, false, true, |dc| {
                        let rows = dc.rows(&rows_path);
                        let matched = visible_stats(rows, &visible);
                        if matched.is_empty() {
                            return empty_state_with_hint(
                                "stats",
                                "暂无通道统计数据",
                                "连接设备并开始采样后将实时更新",
                            );
                        }
                        scroll()
                            .flex_1()
                            .w_full()
                            .min_h(px(0.0))
                            .child(stats_rows(&matched, col_count))
                            .into_element()
                    })
                })),
        )
        .into_element()
}

fn stats_rows(rows: &[&Value], col_count: usize) -> AnyElement {
    let mut list = view().flex().flex_col().w_full();
    for r in rows {
        let cells = r["cells"].as_array().map_or(&[][..], Vec::as_slice);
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "run manually with --ignored --nocapture"]
    fn benchmark_scope_stats_binding() {
        use crate::ui::data_bind::DataContext;
        use std::{hint::black_box, time::Instant};
        let rows: Vec<_> = (0..64)
            .map(|i| json!({
                "id": format!("ch_{i}"),
                "cells": [format!("channel {i} (V)"), "1.0000", "0.4300", "0.6000", "0.8000", "1.0000", "0.2000"]
            }))
            .collect();
        let dc = DataContext {
            code: &Value::Null,
            link_full: &Value::Null,
            link_fast: &Value::Null,
            scope: &json!({"statsRows":rows}),
            ui: &Value::Null,
            aliases: &Value::Null,
        };
        let visible = [0, 21, 42, 63].map(|i| format!("ch_{i}"));
        let path = "$scope/statsRows";
        let labels = |rows: &[Value]| {
            visible_stats(rows, &visible)
                .into_iter()
                .flat_map(|r| r["cells"].as_array().unwrap())
                .map(|cell| cell.as_str().unwrap_or("-").to_owned())
                .collect::<Vec<_>>()
        };
        let copied = || {
            let rows = dc
                .resolve(black_box(path))
                .as_array()
                .cloned()
                .unwrap_or_default();
            labels(&rows)
        };
        let borrowed = || labels(dc.rows(black_box(path)));
        assert_eq!(copied(), borrowed());
        let measure = |f: &dyn Fn() -> Vec<String>| {
            let start = Instant::now();
            for _ in 0..500 {
                black_box(f());
            }
            start.elapsed().as_secs_f64() * 1e6 / 500.
        };
        let old = measure(&copied);
        let new = measure(&borrowed);
        println!(
            "stats 64 rows / 4 visible, copied={old:.2}us borrowed={new:.2}us speedup={:.1}x",
            old / new
        );
    }

    #[test]
    fn only_visible_channels_appear_in_plot_order() {
        let rows = [json!({"id":"a"}), json!({"id":"b"}), json!({"id":"c"})];
        assert!(visible_stats(&rows, &[]).is_empty());
        let visible = ["c".to_owned(), "a".to_owned(), "unknown".to_owned()];
        assert_eq!(visible_stats(&rows, &visible), vec![&rows[2], &rows[0]]);
    }
}
