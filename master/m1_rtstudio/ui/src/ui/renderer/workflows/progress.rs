use super::*;
use crate::ui::state::workflow::{ProgressSegments, cycle_progress, segment_view, step_index};

fn cycle_rows(progress: ProgressSegments, labels: &[String]) -> AnyElement {
    let counter_chars = format!("{0}/{0}", progress.per_row).len() as f32;
    let counter_width = (counter_chars * 7.5 + 4.0).max(36.0);
    let mut rows = view().w_full().flex().flex_col().gap_1p5();
    for (direction, label) in labels.iter().enumerate() {
        let offset = direction * progress.per_row;
        let completed = progress
            .completed
            .saturating_sub(offset)
            .min(progress.per_row);
        let active =
            progress.scanning && (offset..offset + progress.per_row).contains(&progress.completed);
        let mut track = view().flex().flex_col().flex_1().min_w(px(0.)).gap(px(3.));
        for start in (0..progress.per_row).step_by(24) {
            let mut group = view().w_full().flex().flex_row().gap(px(2.));
            for i in start..(start + 24).min(progress.per_row) {
                let current = active && i == completed;
                let color = if i < completed {
                    pal::primary()
                } else if current {
                    pal::SUCCESS
                } else {
                    pal::BORDER
                };
                group = group.child(
                    view()
                        .app_class(if current && !nsh_core::element::reduce_motion() {
                            "transition-colors duration-200 ease-out animate-pulse shadow-2xs"
                        } else {
                            "transition-colors duration-200 ease-out"
                        })
                        .flex_1()
                        .min_w(px(0.))
                        .h(px(8.))
                        .rounded(px(2.))
                        .bg(color),
                );
            }
            track = track.child(group);
        }
        let color = if active {
            pal::SUCCESS
        } else {
            pal::TEXT_SECONDARY
        };
        let count = completed + usize::from(active);
        rows = rows.child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    text(label.to_owned())
                        .flex_shrink_0()
                        .text_xs()
                        .text_color(color),
                )
                .child(track)
                .child(
                    view()
                        .w(px(counter_width))
                        .flex()
                        .flex_row()
                        .justify_end()
                        .flex_shrink_0()
                        .child(
                            text(format!("{count}/{}", progress.per_row))
                                .font_family(pal::FONT_MONO)
                                .app_class("tabular-nums")
                                .whitespace_nowrap()
                                .text_xs()
                                .text_color(color),
                        ),
                ),
        );
    }
    rows.into_element()
}

pub(super) fn workflow_steps(ctx: &StudioCtx, wf: &Value) -> AnyElement {
    let id = wf["id"].as_str().unwrap_or_default().to_owned();
    let spec = wf["progressView"].clone();
    let rows = segment_view(wf)
        .map(|s| s.rows)
        .or_else(|| spec["rows"].as_array().map(Vec::as_slice))
        .unwrap_or_default();
    let row_labels = rows
        .iter()
        .map(|r| r["label"].as_str().unwrap_or_default().to_owned())
        .collect::<Vec<_>>();
    let labels = spec["labels"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| v.as_str().unwrap_or_default().to_owned())
        .collect::<Vec<_>>();
    let fast = ctx.link_fast;
    let code = ctx.code_state;
    let steps = computed(move || {
        let snapshot = fast.get();
        let item = snapshot["workflows"]
            .as_array()
            .and_then(|list| list.iter().find(|w| w["id"] == id))
            .unwrap_or(&Value::Null);
        let stage = item["stage"].as_u64().unwrap_or_default();
        let progress = match spec["type"].as_str() {
            Some("segments") => segment_view(item).map(|s| s.progress),
            Some("cycles") => cycle_progress(
                &spec,
                &code.get()["project"],
                stage,
                item["progressPct"].as_f64().unwrap_or_default(),
            ),
            _ => None,
        };
        let step = if progress.is_some() {
            0
        } else {
            step_index(&spec, stage)
        };
        (progress, step)
    });
    dynamic(move || {
        let (progress, step) = steps.get();
        if let Some(progress) = progress {
            return cycle_rows(progress, &row_labels);
        }
        if labels.is_empty() {
            return view().into_element();
        }
        step_row(&labels, step)
    })
}

fn step_row(labels: &[String], stage: usize) -> AnyElement {
    let pulse = !nsh_core::element::reduce_motion();
    let mut row = view().flex().flex_row().w_full().items_start();
    for (idx, label) in labels.iter().enumerate() {
        let done = idx < stage;
        let current = idx == stage;
        let connector = |filled: bool| {
            view()
                .app_class("transition-colors duration-300 ease-out")
                .flex_1()
                .h(px(2.))
                .bg(if filled { pal::primary() } else { pal::BORDER })
        };
        let mut line = view().flex().flex_row().w_full().items_center();
        line = if idx == 0 {
            line.child(view().flex_1())
        } else {
            line.child(connector(idx <= stage))
        };
        line = line.child(
            view()
                .relative()
                .flex_shrink_0()
                .app_class("transition-all duration-200 ease-out")
                .size(px(16.))
                .rounded_full()
                .border_1()
                .border_color(if current {
                    pal::SUCCESS_BORDER
                } else if done {
                    pal::primary_border()
                } else {
                    pal::control_border()
                })
                .bg(if done { pal::primary() } else { pal::card_bg() })
                .flex()
                .items_center()
                .justify_center()
                .when(done, |dot| {
                    dot.child(
                        view()
                            .app_class(
                                "transition-transform ease-spring-[560,32] starting:scale-75 flex items-center justify-center",
                            )
                            .child(icon_svg("check", 11.).text_color(pal::primary_fg())),
                    )
                })
                .when(current, |dot| {
                    dot.child(
                        view()
                            .pointer_events(PointerEvents::None)
                            .when(pulse, |v| v.app_class("animate-pulse"))
                            .absolute()
                            .inset(px(-3.5))
                            .rounded_full()
                            .bg(pal::SUCCESS.opacity(0.24)),
                    )
                    .child(view().size(px(7.)).rounded_full().bg(pal::SUCCESS))
                }),
        );
        line = if idx + 1 == labels.len() {
            line.child(view().flex_1())
        } else {
            line.child(connector(done))
        };
        row = row.child(
            view()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap_1()
                .items_center()
                .child(line)
                .child(
                    text(label.to_owned())
                        .text_center()
                        .app_class("transition-colors duration-200 ease-out")
                        .text_size(px(11.))
                        .text_color(if done || current {
                            pal::TEXT_PRIMARY
                        } else {
                            pal::TEXT_MUTED
                        }),
                ),
        );
    }
    row.into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{ApproxTextEngine, Core, MountItem, ViewKind, element::Root};

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct CycleProgressProps {}

    #[component]
    fn CycleProgressFixture(_props: CycleProgressProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        cycle_rows(
            ProgressSegments {
                per_row: 10,
                completed: 17,
                scanning: true,
            },
            &["正向".into(), "反向".into()],
        )
    }

    #[test]
    fn cycle_rows_align_segments_between_single_and_double_digit_counters() {
        let mut core = Core::new(ApproxTextEngine, Size::new(px(480.0), px(120.0)));
        core.mount_root(&Root::new::<CycleProgressFixture>(
            CycleProgressProps::default,
        ));
        let batch = core.commit().unwrap();
        let mut segs: Vec<(f32, f32, f32)> = batch
            .items
            .iter()
            .filter_map(|item| match item {
                MountItem::Create {
                    id,
                    kind: ViewKind::View,
                    ..
                } => core
                    .measure(*id)
                    .filter(|b| {
                        (b.frame.size.height.0 - 8.0).abs() <= 0.5 && b.frame.size.width.0 < 100.0
                    })
                    .map(|b| (b.page.y.0, b.page.x.0, b.frame.size.width.0)),
                _ => None,
            })
            .collect();
        segs.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
        assert_eq!(segs.len(), 20);
        let top = &segs[..10];
        let bottom = &segs[10..];
        for i in 0..10 {
            assert!(
                (top[i].1 - bottom[i].1).abs() <= 0.5,
                "segment {i} x mismatch: top={} bottom={}",
                top[i].1,
                bottom[i].1
            );
            assert!(
                (top[i].2 - bottom[i].2).abs() <= 0.5,
                "segment {i} width mismatch: top={} bottom={}",
                top[i].2,
                bottom[i].2
            );
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct StepRowProps {}

    #[component]
    fn StepRowFixture(_props: StepRowProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        step_row(
            &[
                "齿槽辨识".into(),
                "预热".into(),
                "超长换行步骤名".into(),
                "动摩擦".into(),
                "失能".into(),
                "摩擦拟合".into(),
                "待确认".into(),
            ],
            3,
        )
    }

    #[test]
    fn step_row_keeps_dots_and_connectors_collinear_when_a_label_wraps() {
        let mut core = Core::new(ApproxTextEngine, Size::new(px(336.0), px(120.0)));
        core.mount_root(&Root::new::<StepRowFixture>(StepRowProps::default));
        let batch = core.commit().unwrap();
        let mut dots = Vec::new();
        let mut bars = Vec::new();
        for item in &batch.items {
            let MountItem::Create {
                id,
                kind: ViewKind::View,
                ..
            } = item
            else {
                continue;
            };
            let Some(b) = core.measure(*id) else {
                continue;
            };
            if (b.frame.size.width.0 - 16.0).abs() <= 0.5
                && (b.frame.size.height.0 - 16.0).abs() <= 0.5
            {
                dots.push(b.page.y.0 + b.frame.size.height.0 * 0.5);
            } else if (b.frame.size.height.0 - 2.0).abs() <= 0.5 && b.frame.size.width.0 > 4.0 {
                bars.push(b.page.y.0 + b.frame.size.height.0 * 0.5);
            }
        }
        assert_eq!(dots.len(), 7);
        assert_eq!(bars.len(), 12);
        let y0 = dots[0];
        for y in dots.iter().chain(bars.iter()) {
            assert!(
                (*y - y0).abs() <= 0.5,
                "stepper track misaligned: {y} vs {y0}"
            );
        }
    }
}
