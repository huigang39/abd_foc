use super::*;

fn amount(bytes: f64) -> String {
    if bytes < 1024.0 {
        format!("{bytes:.0} B")
    } else {
        format!("{:.1} KiB", bytes / 1024.0)
    }
}

fn usage_label(used: f64, capacity: f64) -> String {
    if capacity < 1024.0 {
        format!("{used:.0} / {capacity:.0} B")
    } else if used > 0.0 && used < 1024.0 {
        format!("{} / {}", amount(used), amount(capacity))
    } else {
        format!("{:.1} / {:.1} KiB", used / 1024.0, capacity / 1024.0)
    }
}

fn fill_fraction(used: f64, capacity: f64) -> f32 {
    if capacity > 0.0 {
        (used / capacity).clamp(0.0, 1.0) as f32
    } else {
        0.0
    }
}

pub(super) struct MeterSlice {
    pub(super) label: String,
    pub(super) used: f64,
    pub(super) color: AdaptiveColor,
}

fn meter(title: String, used: f64, capacity: f64, color: AdaptiveColor) -> AnyElement {
    meter_with_slices(title, used, capacity, color, &[], false)
}

pub(super) fn meter_with_slices(
    title: String,
    used: f64,
    capacity: f64,
    color: AdaptiveColor,
    slices: &[MeterSlice],
    full_width: bool,
) -> AnyElement {
    let fraction = used / capacity;
    let accent = if fraction > 1.0 {
        pal::DANGER
    } else if fraction >= 0.9 {
        pal::WARNING
    } else {
        color
    };
    let track = if slices.is_empty() {
        view()
            .w_full()
            .h(px(8.0))
            .rounded(px(3.0))
            .bg(pal::MUTED_BG)
            .overflow_hidden()
            .child(
                view()
                    .app_class("transition-all duration-300 ease-out")
                    .h_full()
                    .w(relative(fill_fraction(used, capacity)))
                    .bg(accent),
            )
    } else {
        let fill_total = fill_fraction(used, capacity) as f64;
        let slice_sum: f64 = slices.iter().map(|s| s.used.max(0.0)).sum();
        let scale = if slice_sum > 0.0 {
            fill_total / slice_sum
        } else {
            0.0
        };
        let mut bar = view()
            .flex()
            .flex_row()
            .w_full()
            .h(px(8.0))
            .rounded(px(3.0))
            .bg(pal::MUTED_BG)
            .overflow_hidden();
        for slice in slices {
            let frac = (slice.used.max(0.0) * scale) as f32;
            if frac > 0.0 {
                let pct = if capacity > 0.0 {
                    slice.used / capacity * 100.0
                } else {
                    0.0
                };
                bar = bar.child(
                    view()
                        .app_class("transition-all duration-300 ease-out hover:opacity-85")
                        .h_full()
                        .w(relative(frac))
                        .bg(slice.color)
                        .tooltip(
                            view()
                                .px_2()
                                .py_1()
                                .rounded(px(5.5))
                                .bg(pal::POPOVER_BG)
                                .border_1()
                                .border_color(pal::control_border())
                                .app_class(crate::ui::theme::TOOLTIP_CLASS)
                                .child(
                                    text(format!(
                                        "{} · {} ({pct:.1}%)",
                                        slice.label,
                                        amount(slice.used)
                                    ))
                                    .text_xs()
                                    .text_color(pal::TEXT_PRIMARY),
                                ),
                        ),
                );
            }
        }
        bar
    };
    let mut tile = view()
        .flex()
        .flex_col()
        .min_w(px(0.0))
        .overflow_hidden()
        .gap_1p5();
    tile = if full_width {
        tile.w_full()
    } else {
        tile.flex_auto().w(px(204.0))
    };
    tile = tile
        .child(
            text(title)
                .w_full()
                .truncate()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_PRIMARY),
        )
        .child(track)
        .child(
            view()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .w_full()
                .gap_1()
                .child(
                    text(usage_label(used, capacity))
                        .text_xs()
                        .app_class("tabular-nums")
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(
                    text(format!("{:.1}%", fraction * 100.0))
                        .text_xs()
                        .app_class("tabular-nums")
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if fraction >= 0.9 {
                            accent
                        } else {
                            pal::TEXT_PRIMARY
                        }),
                ),
        );
    if !slices.is_empty() {
        let mut breakdown = view()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .w_full()
            .gap_x_3()
            .gap_y_1();
        for slice in slices {
            let pct = if capacity > 0.0 {
                slice.used / capacity * 100.0
            } else {
                0.0
            };
            breakdown = breakdown.child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .max_w(relative(1.0))
                    .min_w(px(0.0))
                    .child(
                        view()
                            .size(px(6.0))
                            .rounded(px(2.0))
                            .flex_shrink_0()
                            .bg(slice.color),
                    )
                    .child(
                        text(slice.label.clone())
                            .min_w(px(0.0))
                            .truncate()
                            .text_xs()
                            .text_color(pal::TEXT_SECONDARY),
                    )
                    .child(
                        text(amount(slice.used))
                            .text_xs()
                            .flex_shrink_0()
                            .app_class("tabular-nums")
                            .text_color(pal::TEXT_PRIMARY),
                    )
                    .tooltip(
                        view()
                            .px_2()
                            .py_1()
                            .rounded(px(5.5))
                            .bg(pal::POPOVER_BG)
                            .border_1()
                            .border_color(pal::control_border())
                            .app_class(crate::ui::theme::TOOLTIP_CLASS)
                            .child(
                                text(format!(
                                    "{} · {} ({pct:.1}%)",
                                    slice.label,
                                    amount(slice.used)
                                ))
                                .text_xs()
                                .text_color(pal::TEXT_PRIMARY),
                            ),
                    ),
            );
        }
        tile = tile.child(breakdown);
    }
    tile.into_element()
}

pub fn render_usage_meters(rows: &Value, empty_text: &str) -> AnyElement {
    let mut grid = view().flex().flex_row().flex_wrap().w_full().gap_3();
    let mut count = 0;
    let first_core = rows[0]["core"].as_str();
    let rows = rows.as_array().map(Vec::as_slice).unwrap_or_default();
    let multi_core = rows.iter().any(|row| row["core"].as_str() != first_core);
    for row in rows {
        let (Some(name), Some(used), Some(capacity)) = (
            row["name"].as_str(),
            row["usedBytes"].as_f64(),
            row["capacityBytes"].as_f64(),
        ) else {
            continue;
        };
        if capacity <= 0.0 || used < 0.0 {
            continue;
        }
        let title = match row["core"].as_str() {
            Some(core) if multi_core && !core.is_empty() => {
                format!("{} · {name}", core.to_uppercase())
            }
            _ => name.to_owned(),
        };
        grid = grid.child(meter(title, used, capacity, pal::SUCCESS));
        count += 1;
    }
    if count == 0 {
        grid = grid.child(empty_state_compact("cpu", empty_text));
    }
    grid.into_element()
}

mod partitions;
pub use partitions::render_proportion_bar;

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{ApproxTextEngine, Core, MountItem, element::Root};
    use serde_json::json;

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct UsageProps {}

    #[component]
    fn Usage(_props: UsageProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        let memory = json!([
            {"name":"ITCM", "core":"cm7","usedBytes":33632,"capacityBytes":65536,"detail":"指令紧耦合 RAM"},
            {"name":"NONCACHEABLE_RAM","core":"cm4","usedBytes":15155,"capacityBytes":65536},
            {"name":"AXI SRAM","core":"cm7","usedBytes":0,"capacityBytes":524288}
        ]);
        let plan = json!({
            "totalKib":2048,"freeKib":128,
            "segments":[
                {"title":"硬件层","detail":"Bank 1 · 扇区 4","kib":128,"usedKib":72.7},
                {"title":"算法层","detail":"Bank 1 · 扇区 5","kib":128,"usedKib":39.5},
                {"title":"应用层","detail":"Bank 1 · 扇区 6","kib":128,"usedKib":126.3},
                {"title":"external Bootloader","label":"引导区","detail":"Bank 1 · 扇区 0","kib":128,"status":"预留"},
                {"title":"参数区","kib":128,"usedKib":0.78125,"meterRow":1},
                {"title":"校准区","kib":128,"usedKib":0.0,"meterRow":1},
                {"title":"日志区","kib":128,"usedKib":128.0,"meterRow":1}
            ]
        });
        let pending = json!({
            "totalKib":1024,"freeKib":0,"notice":"分区已变更, 需重新编译",
            "segments":[
                {"title":"引导区","offsetKib":0,"kib":32},
                {"title":"硬件层","offsetKib":32,"kib":420,"isFirmware":true,"status":"分区已变更"},
                {"title":"算法层","offsetKib":452,"kib":280,"isFirmware":true,"status":"待编译"},
                {"title":"应用层","offsetKib":732,"kib":280,"isFirmware":true,"usedKib":null,"status":"待编译"},
                {"title":"参数区","offsetKib":1012,"kib":4,"status":"预留"},
                {"title":"校准区","offsetKib":1016,"kib":4,"status":"预留"},
                {"title":"日志区","offsetKib":1020,"kib":4,"status":"预留"}
            ]
        });
        view()
            .flex()
            .flex_col()
            .w_full()
            .gap_3()
            .child(render_usage_meters(&memory, ""))
            .child(render_proportion_bar(&plan))
            .child(render_proportion_bar(&pending))
    }

    #[test]
    fn memory_labels_reflow_without_intersections() {
        for width in [160., 220., 451., 452., 760., 900., 1408.] {
            let mut core = Core::new(ApproxTextEngine, Size::new(px(width), px(1500.)));
            core.mount_root(&Root::new::<Usage>(UsageProps::default));
            let mount = core.commit().unwrap();
            let mut labels = Vec::new();
            let mut content = Vec::new();
            let mut firmware_bottom = 0.0f32;
            for item in &mount.items {
                let MountItem::Text { id, text, .. } = item else {
                    continue;
                };
                content.push(text.text.as_str());
                let pos = core.measure(*id).unwrap();
                let (x, y) = (pos.page.x.0, pos.page.y.0);
                let (right, bottom) = (x + pos.frame.size.width.0, y + pos.frame.size.height.0);
                if text.text.as_str() == "应用层" && firmware_bottom == 0.0 {
                    firmware_bottom = bottom;
                }
                if text.text.as_str() == "参数区" {
                    assert!(firmware_bottom > 0.0 && y >= firmware_bottom);
                }
                assert!(
                    x >= -0.5 && right <= width + 0.5 && right > x && bottom > y,
                    "{width}: {pos:?}"
                );
                for &(l, t, r, b) in &labels {
                    assert!(
                        right <= l + 0.5 || x >= r - 0.5 || bottom <= t + 0.5 || y >= b - 0.5,
                        "{width}: {pos:?} overlaps {l},{t}..{r},{b}"
                    );
                }
                labels.push((x, y, right, bottom));
            }
            assert_eq!(
                content.iter().filter(|s| s.contains("分区已变更")).count(),
                1
            );
            assert_eq!(content.iter().filter(|s| s.ends_with('%')).count(), 12);
            assert_eq!(content.iter().filter(|s| **s == "0.0%").count(), 5);
            assert!(content.contains(&"800 B / 128.0 KiB") && content.contains(&"100.0%"));
            assert_eq!(content.iter().filter(|s| **s == "4 KiB").count(), 3);
            assert!(content.contains(&"0.0 / 420.0 KiB") && content.contains(&"共 1 MiB"));
            assert!(
                !content
                    .iter()
                    .any(|s| s.contains("扇区") || s.contains("预留"))
            );
        }
    }

    #[test]
    fn continuous_fill_uses_total_occupied_bytes() {
        assert_eq!(fill_fraction(48., 128.), 0.375);
        assert_eq!(fill_fraction(48., 96.), 0.5);
        assert_eq!(fill_fraction(257., 256.), 1.);
        assert_eq!(fill_fraction(0., 128.), 0.);
        assert_eq!(fill_fraction(48., 0.), 0.);
        assert_eq!(usage_label(64.0, 256.0), "64 / 256 B");
        assert_eq!(usage_label(33_280.0, 131_072.0), "32.5 / 128.0 KiB");
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct SegmentedFirmwareProps {}

    #[component]
    fn SegmentedFirmware(_props: SegmentedFirmwareProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        let plan = json!({
            "totalKib": 1024,
            "freeKib": 0,
            "segments": [
                {"label": "引导程序", "color": "#6366F1", "kib": 32.0, "usedKib": 22.6, "isFirmware": true},
                {
                    "label": "应用固件",
                    "color": "#0EA5E9",
                    "kib": 324.0,
                    "usedKib": 279.2,
                    "isFirmware": true,
                    "layers": [
                        {"region": "hw", "label": "硬件层", "color": "#3B82F6", "usedKib": 70.0},
                        {"region": "algo", "label": "算法层", "color": "#10B981", "usedKib": 82.0},
                        {"region": "app", "label": "应用层", "color": "#8B5CF6", "usedKib": 127.2}
                    ]
                },
                {"label": "升级包 A", "color": "#14B8A6", "kib": 324.0, "isFirmware": false},
                {"label": "升级包 B", "color": "#0D9488", "kib": 324.0, "isFirmware": false}
            ]
        });
        render_proportion_bar(&plan)
    }

    #[test]
    fn segmented_firmware_layers_reflow_without_intersections() {
        for width in [160., 220., 451., 452., 760., 900., 1408.] {
            let mut core = Core::new(ApproxTextEngine, Size::new(px(width), px(800.)));
            core.mount_root(&Root::new::<SegmentedFirmware>(
                SegmentedFirmwareProps::default,
            ));
            let mount = core.commit().unwrap();
            let mut boxes = Vec::new();
            let mut texts = Vec::new();
            for item in &mount.items {
                let MountItem::Text { id, text, .. } = item else {
                    continue;
                };
                texts.push(text.text.as_str());
                let pos = core.measure(*id).unwrap();
                let (x, y) = (pos.page.x.0, pos.page.y.0);
                let (right, bottom) = (x + pos.frame.size.width.0, y + pos.frame.size.height.0);
                assert!(
                    x >= -0.5 && right <= width + 0.5 && right > x && bottom > y,
                    "{width}: {pos:?}"
                );
                for &(l, t, r, b) in &boxes {
                    assert!(
                        right <= l + 0.5 || x >= r - 0.5 || bottom <= t + 0.5 || y >= b - 0.5,
                        "{width}: {pos:?} overlaps {l},{t}..{r},{b}"
                    );
                }
                boxes.push((x, y, right, bottom));
            }
            for needle in [
                "引导程序",
                "应用固件",
                "279.2 / 324.0 KiB",
                "86.2%",
                "硬件层",
                "70.0 KiB",
                "算法层",
                "82.0 KiB",
                "应用层",
                "127.2 KiB",
            ] {
                assert!(
                    texts.contains(&needle),
                    "{width}: missing {needle} in {texts:?}"
                );
            }
            let boot_y = find_y(&core, &mount.items, "引导程序");
            let app_y = find_y(&core, &mount.items, "应用固件");
            let app_layer_bottom = find_bottom(&core, &mount.items, "应用层");
            let slot_a_y = find_y(&core, &mount.items, "升级包 A");
            assert!(
                app_y > boot_y + 20.0,
                "{width}: firmware meters should stack vertically (boot={boot_y}, app={app_y})"
            );
            assert!(
                slot_a_y >= app_layer_bottom + 20.0,
                "{width}: legend should have clear separation below firmware breakdown (layer_bottom={app_layer_bottom}, slot_a={slot_a_y})"
            );
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct YitaLegendRowsProps {}

    #[component]
    fn YitaLegendRows(_props: YitaLegendRowsProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        let plan = json!({
            "totalKib": 1024,
            "freeKib": 0,
            "segments": [
                {"region": "loader", "label": "引导程序", "color": "#6366F1", "kib": 32.0, "usedKib": 22.6, "isFirmware": true},
                {"region": "journal-a", "label": "升级日志 A", "color": "#06B6D4", "kib": 4.0, "isFirmware": false},
                {"region": "journal-b", "label": "升级日志 B", "color": "#0891B2", "kib": 4.0, "isFirmware": false},
                {"region": "parameters", "label": "参数区", "color": "#F59E0B", "kib": 4.0, "isFirmware": false},
                {"region": "motion-calibration", "label": "校准区", "color": "#EC4899", "kib": 4.0, "isFirmware": false},
                {"region": "fault-records", "label": "日志区", "color": "#EF4444", "kib": 4.0, "isFirmware": false},
                {"region": "rv32", "label": "应用固件", "color": "#0EA5E9", "kib": 324.0, "usedKib": 279.2, "isFirmware": true},
                {"region": "package-a", "label": "升级包 A", "color": "#14B8A6", "kib": 324.0, "isFirmware": false},
                {"region": "package-b", "label": "升级包 B", "color": "#0D9488", "kib": 324.0, "isFirmware": false}
            ]
        });
        render_proportion_bar(&plan)
    }

    #[test]
    fn upgrade_and_storage_legends_split_into_two_distinct_rows() {
        for width in [680.0_f32, 900.0, 1408.0] {
            let mut core = Core::new(ApproxTextEngine, Size::new(px(width), px(800.0)));
            core.mount_root(&Root::new::<YitaLegendRows>(YitaLegendRowsProps::default));
            let mount = core.commit().unwrap();
            let ja_y = find_y(&core, &mount.items, "升级日志 A");
            let jb_y = find_y(&core, &mount.items, "升级日志 B");
            let pa_y = find_y(&core, &mount.items, "升级包 A");
            let pb_y = find_y(&core, &mount.items, "升级包 B");
            assert!(
                (ja_y - jb_y).abs() < 0.5 && (ja_y - pa_y).abs() < 0.5 && (ja_y - pb_y).abs() < 0.5,
                "{width}: upgrade journals and packages must share row 1: ja={ja_y}, jb={jb_y}, pa={pa_y}, pb={pb_y}"
            );
            let param_y = find_y(&core, &mount.items, "参数区");
            let calib_y = find_y(&core, &mount.items, "校准区");
            let log_y = find_y(&core, &mount.items, "日志区");
            let total_y = find_y(&core, &mount.items, "共 1 MiB");
            assert!(
                param_y > ja_y + 12.0,
                "{width}: storage row must sit below upgrade row: row1={ja_y}, row2={param_y}"
            );
            assert!(
                (param_y - calib_y).abs() < 0.5
                    && (param_y - log_y).abs() < 0.5
                    && (param_y - total_y).abs() < 0.5,
                "{width}: parameters, calibration, logs and total must share row 2: param={param_y}, calib={calib_y}, log={log_y}, total={total_y}"
            );
        }
    }

    fn find_y(core: &Core<ApproxTextEngine>, items: &[MountItem], needle: &str) -> f32 {
        items
            .iter()
            .find_map(|item| match item {
                MountItem::Text { id, text, .. } if text.text.as_str() == needle => {
                    core.measure(*id).map(|b| b.page.y.0)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing text node {needle:?}"))
    }

    fn find_bottom(core: &Core<ApproxTextEngine>, items: &[MountItem], needle: &str) -> f32 {
        items
            .iter()
            .find_map(|item| match item {
                MountItem::Text { id, text, .. } if text.text.as_str() == needle => core
                    .measure(*id)
                    .map(|b| b.page.y.0 + b.frame.size.height.0),
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing text node {needle:?}"))
    }
}
