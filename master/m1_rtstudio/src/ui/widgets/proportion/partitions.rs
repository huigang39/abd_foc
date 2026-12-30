use super::*;

fn capacity_label(kib: f64) -> String {
    if kib < 1.0 && kib > 0.0 {
        amount(kib * 1024.0)
    } else if kib >= 1024.0 && kib % 1024.0 == 0.0 {
        format!("{} MiB", kib / 1024.0)
    } else {
        format!("{kib} KiB")
    }
}

fn segment_color(seg: &Value) -> AdaptiveColor {
    seg["color"]
        .as_str()
        .and_then(|s| u32::from_str_radix(s.trim_start_matches('#'), 16).ok())
        .map(|rgb| AdaptiveColor::rgb(rgb, rgb))
        .unwrap_or(pal::ACCENT_BLUE)
}

fn legend_item(seg: &Value, title: &str, size: f64, color: AdaptiveColor) -> AnyElement {
    let mut item = view()
        .flex()
        .flex_row()
        .items_center()
        .gap_1p5()
        .max_w(relative(1.0))
        .min_w(px(0.0))
        .child(
            view()
                .size(px(7.0))
                .rounded(px(2.0))
                .flex_shrink_0()
                .bg(color),
        )
        .child(
            text(title.to_owned())
                .min_w(px(0.0))
                .truncate()
                .text_xs()
                .text_color(if seg["conflict"] == true {
                    pal::DANGER
                } else {
                    pal::TEXT_PRIMARY
                }),
        )
        .child(
            text(capacity_label(size))
                .text_xs()
                .flex_shrink_0()
                .app_class("tabular-nums")
                .text_color(pal::TEXT_SECONDARY),
        );
    if let Some(detail) = seg["detail"].as_str().filter(|s| !s.is_empty()) {
        item = item.tooltip(
            view()
                .px_2()
                .py_1()
                .rounded(px(5.5))
                .bg(pal::POPOVER_BG)
                .border_1()
                .border_color(pal::control_border())
                .app_class(crate::ui::theme::TOOLTIP_CLASS)
                .child(
                    text(detail.to_owned())
                        .text_xs()
                        .text_color(pal::TEXT_PRIMARY),
                ),
        );
    }
    item.into_element()
}

fn is_storage_legend_segment(seg: &Value, title: &str) -> bool {
    matches!(
        seg["region"].as_str(),
        Some("parameters" | "motion-calibration" | "fault-records")
    ) || matches!(title, "参数区" | "校准区" | "日志区" | "故障日志区")
}

fn legend_row(
    items: Vec<AnyElement>,
    notice: Option<AnyElement>,
    total: Option<AnyElement>,
) -> View {
    let mut row = view()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .w_full()
        .gap_x_3()
        .gap_y_1p5();
    for item in items {
        row = row.child(item);
    }
    if let Some(notice) = notice {
        row = row.child(notice);
    }
    if let Some(total) = total {
        row = row.child(total);
    }
    row
}

pub fn render_proportion_bar(plan: &Value) -> AnyElement {
    let segments = plan["segments"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let total = plan["totalKib"].as_f64().unwrap_or_default();
    let mut rows = std::collections::BTreeMap::<u64, Vec<AnyElement>>::new();
    let mut upgrade_legend = Vec::new();
    let mut storage_legend = Vec::new();
    for seg in segments {
        let Some(size) = seg["kib"].as_f64().filter(|&v| v > 0.0) else {
            continue;
        };
        let title = seg["label"]
            .as_str()
            .or_else(|| seg["title"].as_str())
            .unwrap_or_default();
        let color = segment_color(seg);
        let pending = seg["isFirmware"] == true
            && matches!(seg["status"].as_str(), Some("待编译" | "分区已变更"));
        let used = seg["usedKib"].as_f64().or_else(|| pending.then_some(0.0));
        if let Some(used) = used.filter(|&v| v >= 0.0) {
            let row = seg["meterRow"].as_u64().unwrap_or_default();
            let slices: Vec<MeterSlice> = seg["layers"]
                .as_array()
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|item| {
                            let label = item["label"].as_str()?.to_owned();
                            let kib = item["usedKib"].as_f64()?.max(0.0);
                            Some(MeterSlice {
                                label,
                                used: kib * 1024.0,
                                color: segment_color(item),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            rows.entry(row).or_default().push(meter_with_slices(
                title.to_owned(),
                used * 1024.0,
                size * 1024.0,
                color,
                &slices,
                true,
            ));
            continue;
        }
        let entry = legend_item(seg, title, size, color);
        if is_storage_legend_segment(seg, title) {
            storage_legend.push(entry);
        } else {
            upgrade_legend.push(entry);
        }
    }
    let notice_el = plan["notice"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(|message| {
            text(message.to_owned())
                .text_xs()
                .text_color(if plan["valid"] == false {
                    pal::DANGER
                } else {
                    pal::WARNING
                })
                .into_element()
        });
    let total_el = (total > 0.0).then(|| {
        let label = match plan["freeKib"].as_f64() {
            Some(free) if free > 0.0 => format!(
                "未分配 {} / {}",
                capacity_label(free),
                capacity_label(total)
            ),
            _ => format!("共 {}", capacity_label(total)),
        };
        view()
            .flex()
            .flex_row()
            .flex_auto()
            .justify_end()
            .child(
                text(label)
                    .text_xs()
                    .app_class("tabular-nums")
                    .text_color(pal::TEXT_MUTED),
            )
            .into_element()
    });
    let has_legend = !upgrade_legend.is_empty()
        || !storage_legend.is_empty()
        || notice_el.is_some()
        || total_el.is_some();
    let has_meters = !rows.is_empty();
    let mut body = view().flex().flex_col().w_full().min_w(px(0.0)).gap_3p5();
    for (idx, meters) in rows.into_values().enumerate() {
        let mut group = view().flex().flex_col().w_full().min_w(px(0.0)).gap_3p5();
        if idx > 0 {
            group = group.border_t_1().border_color(pal::BORDER).pt_3();
        }
        for meter in meters {
            group = group.child(meter);
        }
        body = body.child(group);
    }
    if has_legend {
        let mut legend = view().flex().flex_col().w_full().gap_y_1p5();
        if has_meters {
            legend = legend.border_t_1().border_color(pal::BORDER).pt_3();
        }
        if !upgrade_legend.is_empty() && !storage_legend.is_empty() {
            legend = legend
                .child(legend_row(upgrade_legend, None, None))
                .child(legend_row(storage_legend, notice_el, total_el));
        } else if !upgrade_legend.is_empty() {
            legend = legend.child(legend_row(upgrade_legend, notice_el, total_el));
        } else {
            legend = legend.child(legend_row(storage_legend, notice_el, total_el));
        }
        body = body.child(legend);
    }
    body.into_element()
}
