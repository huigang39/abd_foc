use super::*;
use crate::ui::state::workflow::{ProgressSegments, cycle_progress, segment_view, step_index};

fn cycle_rows(progress: ProgressSegments, labels: &[String]) -> AnyElement {
    let mut rows = view().w_full().flex().flex_col().gap_1p5();
    for (direction, label) in labels.iter().enumerate() {
        let offset = direction * progress.per_row;
        let completed = progress
            .completed
            .saturating_sub(offset)
            .min(progress.per_row);
        let active =
            progress.scanning && (offset..offset + progress.per_row).contains(&progress.completed);
        let mut track = view().flex().flex_col().flex_1().gap(px(3.));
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
                .child(text(label.to_owned()).text_xs().text_color(color))
                .child(track)
                .child(
                    text(format!("{count}/{}", progress.per_row))
                        .font_family(pal::FONT_MONO)
                        .text_xs()
                        .text_color(color),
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
    let mut row = view().flex().flex_row().w_full().items_center();
    for (idx, label) in labels.iter().enumerate() {
        let done = idx < stage;
        let current = idx == stage;
        let connector = |filled: bool| {
            view()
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
                .size(px(16.))
                .rounded_full()
                .border_1()
                .border_color(if current || done {
                    pal::primary_border()
                } else {
                    pal::control_border()
                })
                .bg(if done { pal::primary() } else { pal::card_bg() })
                .flex()
                .items_center()
                .justify_center()
                .when(done, |dot| {
                    dot.child(icon_svg("check", 11.).text_color(pal::primary_fg()))
                })
                .when(current, |dot| {
                    dot.child(view().size(px(7.)).rounded_full().bg(pal::SUCCESS))
                }),
        );
        line = if idx + 1 == labels.len() {
            line.child(view().flex_1())
        } else {
            line.child(connector(done))
        };
        row =
            row.child(
                view()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .items_center()
                    .child(line)
                    .child(text(label.to_owned()).text_size(px(11.)).text_color(
                        if done || current {
                            pal::TEXT_PRIMARY
                        } else {
                            pal::TEXT_MUTED
                        },
                    )),
            );
    }
    row.into_element()
}
