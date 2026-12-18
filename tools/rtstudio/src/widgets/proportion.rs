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

fn meter(row: &Value, title: String, used: f64, capacity: f64, color: AdaptiveColor) -> AnyElement {
    let fraction = used / capacity;
    let accent = if fraction > 1.0 {
        pal::DANGER
    } else if fraction >= 0.9 {
        pal::WARNING
    } else {
        color
    };
    let track = view()
        .w_full()
        .h(px(8.0))
        .rounded(px(3.0))
        .bg(pal::MUTED_BG)
        .overflow_hidden()
        .child(
            view()
                .h_full()
                .w(relative(fill_fraction(used, capacity)))
                .bg(accent),
        );
    let mut tile = view()
        .flex()
        .flex_col()
        .flex_auto()
        .w(px(204.0))
        .min_w(px(0.0))
        .overflow_hidden()
        .gap_1p5()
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
    if let Some(detail) = row["detail"].as_str().filter(|s| !s.is_empty()) {
        tile = tile.child(
            text(detail.to_owned())
                .w_full()
                .truncate()
                .text_xs()
                .text_color(pal::TEXT_MUTED),
        );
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
        grid = grid.child(meter(row, title, used, capacity, pal::SUCCESS));
        count += 1;
    }
    if count == 0 {
        grid = grid.child(
            text(empty_text.to_owned())
                .text_xs()
                .text_color(pal::TEXT_MUTED),
        );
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
            "totalKib":1024,"freeKib":0,"notice":"分区已变更，需重新编译",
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
}
