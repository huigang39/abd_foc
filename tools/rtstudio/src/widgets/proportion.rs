use super::*;

pub fn parse_hex_rgb(hex: &str) -> u32 {
    let s = hex.trim().trim_start_matches('#');
    u32::from_str_radix(s, 16).unwrap_or(0x3B82F6)
}

pub fn render_proportion_bar(plan: &Value) -> AnyElement {
    let total_kib = plan["totalKib"].as_f64().unwrap_or(1024.0).max(1.0);
    let free_kib = plan["freeKib"].as_f64().unwrap_or(0.0).max(0.0);
    let seg_arr = plan["segments"].as_array().cloned().unwrap_or_default();

    let mut bar = view()
        .flex()
        .flex_row()
        .w_full()
        .h(px(14.0))
        .rounded_full()
        .overflow_hidden()
        .bg(pal::MUTED_BG)
        .border_1()
        .border_color(pal::BORDER);

    for seg in &seg_arr {
        let kib = seg["kib"].as_f64().unwrap_or(0.0);
        let hex_c = parse_hex_rgb(seg["color"].as_str().unwrap_or("#3B82F6"));
        let pct = (kib / total_kib * 100.0).clamp(2.0, 100.0) as f32;
        bar = bar.child(
            view()
                .h_full()
                .w(relative(pct / 100.0))
                .bg(AdaptiveColor::rgb(hex_c, hex_c)),
        );
    }

    let mut legend_col = view().flex().flex_col().w_full().gap_1p5();
    for row_segs in seg_arr.chunks(3) {
        let mut row = view().flex().flex_row().items_center().w_full().gap_3();
        for col_idx in 0..3 {
            if let Some(seg) = row_segs.get(col_idx) {
                let title = seg["title"].as_str().unwrap_or("");
                let detail = seg["detail"].as_str().unwrap_or("");
                let hex_c = parse_hex_rgb(seg["color"].as_str().unwrap_or("#3B82F6"));
                row = row.child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap_1p5()
                        .child(
                            view()
                                .size(px(8.0))
                                .flex_shrink_0()
                                .rounded(px(2.0))
                                .bg(AdaptiveColor::rgb(hex_c, hex_c)),
                        )
                        .child(
                            text(if detail.is_empty() {
                                title.to_owned()
                            } else {
                                format!("{title}: {detail}")
                            })
                            .truncate()
                            .text_xs()
                            .text_color(pal::TEXT_SECONDARY),
                        ),
                );
            } else {
                row = row.child(view().flex_1().min_w(px(0.0)));
            }
        }
        legend_col = legend_col.child(row);
    }
    if free_kib > 0.5 {
        legend_col = legend_col.child(
            view().flex().flex_row().justify_end().w_full().child(
                text(format!("空闲: {free_kib:.0} / {total_kib:.0} KB"))
                    .text_xs()
                    .text_color(pal::TEXT_FAINT),
            ),
        );
    }

    view()
        .flex()
        .flex_col()
        .w_full()
        .gap_2()
        .child(bar)
        .child(legend_col)
        .into_element()
}
