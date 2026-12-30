use super::*;
use crate::ui::{
    theme::pal,
    widgets::{BtnTone, action_btn_flex_with_tooltip, empty_state, status_badge},
};

fn parse_tone(raw: Option<&str>) -> BtnTone {
    match raw.unwrap_or("outline") {
        "primary" => BtnTone::Primary,
        "danger" => BtnTone::Danger,
        "subtle" | "ghost" => BtnTone::Subtle,
        _ => BtnTone::Outline,
    }
}

fn format_readout(value: &Value, decimals: usize) -> String {
    match value.as_f64() {
        Some(v) if v.is_finite() => format!("{v:.decimals$}"),
        _ => "-".into(),
    }
}

pub(super) fn render(ctx: &StudioCtx, _block: &Value) -> AnyElement {
    let c = ctx.clone();
    let fast = ctx.link_fast;
    let diag_sig = ctx.device_diagnostics;
    let has_panel = computed(move || fast.with(|state| state["devicePanel"].is_object()));

    dynamic(move || {
        if !has_panel.get() {
            return view()
                .flex()
                .flex_col()
                .w_full()
                .min_h(px(220.0))
                .child(empty_state("cpu", "尚未选择外部设备"))
                .into_element();
        }

        let header_memo = computed(move || {
            fast.with(|state| {
                let panel = &state["devicePanel"];
                (
                    panel["title"].as_str().unwrap_or("外部设备").to_owned(),
                    panel["subtitle"].as_str().unwrap_or("").to_owned(),
                    panel["badgeLabel"].as_str().unwrap_or("未连接").to_owned(),
                    panel["badgeTone"].as_str().unwrap_or("neutral").to_owned(),
                )
            })
        });
        let readouts_memo =
            computed(move || fast.with(|state| state["devicePanel"]["readouts"].clone()));
        let actions_memo =
            computed(move || fast.with(|state| state["devicePanel"]["actions"].clone()));
        let metrics_memo =
            computed(move || fast.with(|state| state["devicePanel"]["metrics"].clone()));
        let issues_memo = computed(move || {
            diag_sig.with(|diag| {
                diag["cards"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .flat_map(|card| card["items"].as_array().into_iter().flatten())
                    .filter_map(|item| {
                        let txt = item["text"].as_str()?.trim();
                        (!txt.is_empty()).then(|| {
                            (
                                txt.to_owned(),
                                item["tone"].as_str().unwrap_or("warning").to_owned(),
                            )
                        })
                    })
                    .collect::<Vec<(String, String)>>()
            })
        });

        let c_actions = c.clone();
        view()
            .flex()
            .flex_col()
            .w_full()
            .gap_2p5()
            .child(dynamic(move || {
                let (title, subtitle, badge_label, badge_tone) = header_memo.get();
                let mut header_card = view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .p_2p5()
                    .gap_1p5()
                    .rounded_lg()
                    .bg(pal::card_subtle())
                    .border_1()
                    .border_color(pal::BORDER)
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                text(title)
                                    .flex_1()
                                    .min_w(px(0.))
                                    .truncate()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(pal::TEXT_PRIMARY),
                            )
                            .child(status_badge(badge_label, &badge_tone)),
                    );
                if !subtitle.is_empty() {
                    header_card = header_card.child(
                        text(subtitle)
                            .text_xs()
                            .text_color(pal::TEXT_MUTED)
                            .truncate(),
                    );
                }
                header_card.into_element()
            }))
            .child(dynamic(move || -> Option<AnyElement> {
                let readouts_val = readouts_memo.get();
                let readouts = readouts_val.as_array()?;
                if readouts.is_empty() {
                    return None;
                }
                let mut primary_col = view().flex().flex_col().w_full().gap_2();
                let mut secondary_row = view().flex().flex_row().flex_wrap().w_full().gap_2();
                let mut has_secondary = false;

                for item in readouts {
                    let label = item["label"].as_str().unwrap_or("").to_owned();
                    let unit = item["unit"].as_str().unwrap_or("").to_owned();
                    let decimals = item["decimals"].as_u64().unwrap_or(3) as usize;
                    let formatted = format_readout(&item["value"], decimals);
                    let tone = item["tone"].as_str().unwrap_or("normal");
                    let primary = item["primary"] == true;
                    let range_text = item["rangeText"].as_str().unwrap_or("").to_owned();

                    let (bg, border_c, val_color) = match tone {
                        "danger" => (pal::DANGER_SOFT, pal::DANGER_BORDER, pal::DANGER),
                        "warning" => (pal::WARNING_SOFT, pal::WARNING_BORDER, pal::WARNING),
                        "muted" => (pal::card_bg(), pal::BORDER, pal::TEXT_MUTED),
                        _ => (pal::card_bg(), pal::BORDER, pal::TEXT_PRIMARY),
                    };

                    if primary {
                        let tile = view()
                            .flex()
                            .flex_col()
                            .w_full()
                            .p_3()
                            .gap_1()
                            .rounded_lg()
                            .bg(bg)
                            .border_1()
                            .border_color(border_c)
                            .child(
                                view()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        text(label)
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(pal::TEXT_MUTED),
                                    )
                                    .when(!range_text.is_empty(), |r| {
                                        r.child(
                                            text(range_text)
                                                .font_family(pal::FONT_MONO)
                                                .text_xs()
                                                .text_color(pal::TEXT_FAINT),
                                        )
                                    }),
                            )
                            .child(
                                view()
                                    .flex()
                                    .flex_row()
                                    .items_baseline()
                                    .gap_1p5()
                                    .child(
                                        text(formatted)
                                            .app_class("tabular-nums")
                                            .font_family(pal::FONT_MONO)
                                            .text_size(px(24.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(val_color),
                                    )
                                    .when(!unit.is_empty(), |r| {
                                        r.child(
                                            text(unit)
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(pal::TEXT_MUTED),
                                        )
                                    }),
                            );
                        primary_col = primary_col.child(tile);
                    } else {
                        has_secondary = true;
                        secondary_row = secondary_row.child(
                            view()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w(px(110.0))
                                .p_2()
                                .gap_0p5()
                                .rounded_md()
                                .bg(pal::card_subtle())
                                .border_1()
                                .border_color(pal::BORDER)
                                .child(text(label).text_xs().text_color(pal::TEXT_MUTED))
                                .child(
                                    view()
                                        .flex()
                                        .flex_row()
                                        .items_baseline()
                                        .gap_1()
                                        .child(
                                            text(formatted)
                                                .app_class("tabular-nums")
                                                .font_family(pal::FONT_MONO)
                                                .text_sm()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(val_color),
                                        )
                                        .when(!unit.is_empty(), |r| {
                                            r.child(
                                                text(unit).text_xs().text_color(pal::TEXT_FAINT),
                                            )
                                        }),
                                ),
                        );
                    }
                }

                if has_secondary {
                    primary_col = primary_col.child(secondary_row);
                }
                Some(primary_col.into_element())
            }))
            .child(dynamic(move || -> Option<AnyElement> {
                let actions_val = actions_memo.get();
                let actions = actions_val.as_array()?;
                let valid_actions: Vec<&Value> = actions
                    .iter()
                    .filter(|act| act["id"].as_str().is_some_and(|s| !s.is_empty()))
                    .collect();
                if valid_actions.is_empty() {
                    return None;
                }
                let mut action_grid = view().flex().flex_col().w_full().gap_1p5();
                for chunk in valid_actions.chunks(2) {
                    let mut row = view().flex().flex_row().w_full().gap_1p5();
                    for act in chunk {
                        let id = act["id"].as_str().unwrap_or("").to_owned();
                        let label = act["label"].as_str().unwrap_or(&id).to_owned();
                        let toast_title = label.clone();
                        let icon = act["icon"].as_str();
                        let tone = parse_tone(act["tone"].as_str());
                        let disabled = act["disabled"] == true;
                        let tooltip = act["tooltip"].as_str();
                        let c_act = c_actions.clone();
                        row = row.child(action_btn_flex_with_tooltip(
                            label,
                            icon,
                            tone,
                            disabled,
                            tooltip,
                            move || {
                                c_act.call_rtlink(
                                    "device.action",
                                    json!({ "action": id }),
                                    Some(&toast_title),
                                );
                            },
                        ));
                    }
                    if chunk.len() == 1 {
                        row = row.child(view().flex_1());
                    }
                    action_grid = action_grid.child(row);
                }
                Some(
                    view()
                        .app_class(crate::ui::theme::CARD_HOVER_CLASS)
                        .flex()
                        .flex_col()
                        .w_full()
                        .p_2p5()
                        .gap_2()
                        .rounded_lg()
                        .bg(pal::card_bg())
                        .border_1()
                        .border_color(pal::BORDER)
                        .hover(|h| h.border_color(pal::brand_border()).bg(pal::CARD_HOVER_BG))
                        .child(
                            text("设备操作")
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::TEXT_SECONDARY),
                        )
                        .child(action_grid)
                        .into_element(),
                )
            }))
            .child(dynamic(move || -> Option<AnyElement> {
                let metrics_val = metrics_memo.get();
                let metrics = metrics_val.as_array()?;
                if metrics.is_empty() {
                    return None;
                }
                let mut metric_card = view()
                    .app_class(crate::ui::theme::CARD_HOVER_CLASS)
                    .flex()
                    .flex_col()
                    .w_full()
                    .p_2p5()
                    .gap_2()
                    .rounded_lg()
                    .bg(pal::card_bg())
                    .border_1()
                    .border_color(pal::BORDER)
                    .hover(|h| h.border_color(pal::brand_border()).bg(pal::CARD_HOVER_BG))
                    .child(
                        text("运行与通信统计")
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::TEXT_SECONDARY),
                    );
                for chunk in metrics.chunks(2) {
                    let mut row = view().flex().flex_row().w_full().gap_1p5();
                    for m in chunk {
                        let lbl = m["label"].as_str().unwrap_or("").to_owned();
                        let val = m["value"].as_str().unwrap_or("-").to_owned();
                        let prob = m["problem"] == true;
                        row = row.child(
                            view()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w(px(0.))
                                .p_1p5()
                                .gap_0p5()
                                .rounded_md()
                                .bg(if prob {
                                    pal::DANGER_SOFT
                                } else {
                                    pal::card_subtle()
                                })
                                .border_1()
                                .border_color(if prob {
                                    pal::DANGER_BORDER
                                } else {
                                    pal::BORDER
                                })
                                .child(text(lbl).text_xs().text_color(pal::TEXT_MUTED))
                                .child(
                                    text(val)
                                        .app_class("tabular-nums")
                                        .font_family(pal::FONT_MONO)
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(if prob {
                                            pal::DANGER
                                        } else {
                                            pal::TEXT_PRIMARY
                                        }),
                                ),
                        );
                    }
                    if chunk.len() == 1 {
                        row = row.child(view().flex_1());
                    }
                    metric_card = metric_card.child(row);
                }
                Some(metric_card.into_element())
            }))
            .child(dynamic(move || -> Option<AnyElement> {
                let active_issues = issues_memo.get();
                if active_issues.is_empty() {
                    return None;
                }
                let mut issue_card = view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .p_2()
                    .gap_1p5()
                    .rounded_lg()
                    .bg(pal::DANGER_SOFT)
                    .border_1()
                    .border_color(pal::DANGER_BORDER);
                for (txt, tone) in active_issues {
                    let dot = if tone == "warning" {
                        pal::WARNING
                    } else {
                        pal::DANGER
                    };
                    issue_card = issue_card.child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .child(view().size(px(6.0)).rounded_full().bg(dot))
                            .child(
                                text(txt)
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(pal::TEXT_PRIMARY),
                            ),
                    );
                }
                Some(issue_card.into_element())
            }))
            .into_element()
    })
    .into_element()
}
