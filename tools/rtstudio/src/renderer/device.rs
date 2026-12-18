use super::*;

pub(super) fn render_device_status(ctx: &StudioCtx) -> AnyElement {
    let c = ctx.clone();
    let fast = ctx.link_fast;
    let diagnostics = ctx.device_diagnostics;
    let layout = computed(move || {
        let data = diagnostics.get();
        (
            data["alert"].as_str().unwrap_or("").trim().to_owned(),
            data["cards"].as_array().map_or(0, Vec::len),
        )
    });
    let resetting = computed(move || fast.with(|v| v["faultResetPending"] == true));
    let connected = computed(move || fast.with(|v| v["connected"] == true));
    let columns = signal(2usize);
    view()
        .flex()
        .flex_col()
        .w_full()
        .gap_2()
        .on_layout(
            move |bounds: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                let cols = if bounds.size.width.0 >= 420. {
                    3
                } else if bounds.size.width.0 >= 236. {
                    2
                } else {
                    1
                };
                if columns.get_untracked() != cols {
                    columns.set(cols);
                }
            },
        )
        .child(dynamic(move || {
            let (alert_txt, count) = layout.get();
            let mut body_col = view().flex().flex_col().w_full().gap_2();

            if !alert_txt.is_empty() {
                body_col = body_col.child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .p_1p5()
                        .rounded_lg()
                        .bg(pal::DANGER_SOFT)
                        .border_1()
                        .border_color(pal::DANGER_BORDER)
                        .child(icon_svg("triangle-alert", 14.0).text_color(pal::DANGER))
                        .child(
                            text(alert_txt)
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::DANGER),
                        ),
                );
            }

            for index in 0..count {
                let item = computed(move || diagnostics.with(|d| d["cards"][index].clone()));
                let owner = c.clone();
                body_col = body_col.child(dynamic(move || {
                    let card = item.get();
                    let pending = card["id"] == "faults" && resetting.get();
                    diagnostic_card(&owner, &card, columns.get(), connected.get(), pending)
                }));
            }
            body_col.into_element()
        }))
        .into_element()
}

fn diagnostic_card(
    c: &StudioCtx,
    card: &Value,
    columns: usize,
    connected: bool,
    pending: bool,
) -> AnyElement {
    let title = card["title"].as_str().unwrap_or("").to_owned();
    let meta = card["meta"].as_str().unwrap_or("").to_owned();
    let c_badge_lbl = card["badgeLabel"].as_str().unwrap_or("").to_owned();
    let c_badge_tone = card["badgeTone"].as_str().unwrap_or("neutral");
    let metrics = card["metrics"].as_array().cloned().unwrap_or_default();
    let items = card["items"].as_array().cloned().unwrap_or_default();
    let empty_txt = card["emptyText"].as_str().unwrap_or("").to_owned();
    let footer_lbl = card["footerLabel"].as_str().unwrap_or("").to_owned();
    let footer_txt = card["footerText"].as_str().unwrap_or("").to_owned();
    let footer_tone = footer_badge_tone(card);
    let is_fault_card = card["id"] == "faults";
    let can_clear = can_clear_faults(card, connected);

    let card_border = match c_badge_tone {
        "danger" => pal::DANGER_BORDER,
        "warning" => pal::WARNING_BORDER,
        _ => pal::BORDER,
    };

    let mut card_el = view()
        .flex()
        .flex_col()
        .w_full()
        .p_2()
        .gap_2p5()
        .rounded_lg()
        .bg(pal::card_bg())
        .border_1()
        .border_color(card_border)
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            text(title)
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::TEXT_PRIMARY),
                        )
                        .when(columns == 3 && !meta.is_empty(), |r| {
                            r.child(
                                text(meta)
                                    .font_family(pal::FONT_MONO)
                                    .text_xs()
                                    .text_color(pal::TEXT_FAINT),
                            )
                        }),
                )
                .when(!c_badge_lbl.is_empty(), |r| {
                    r.child(status_badge(c_badge_lbl, c_badge_tone))
                }),
        );

    if !metrics.is_empty() {
        for chunk in metrics.chunks(columns) {
            let mut row = view().flex().flex_row().w_full().gap_2();
            for m in chunk {
                let m_lbl = m["label"].as_str().unwrap_or("").to_owned();
                let m_val = m["value"].as_str().unwrap_or("-").to_owned();
                let prob = m["problem"].as_bool() == Some(true);
                row = row.child(
                    view()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.0))
                        .p_1p5()
                        .gap_1()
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
                        .child(text(m_lbl).text_xs().text_color(pal::TEXT_MUTED))
                        .child(
                            text(m_val)
                                .font_family(pal::FONT_MONO)
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if prob { pal::DANGER } else { pal::TEXT_PRIMARY }),
                        ),
                );
            }
            card_el = card_el.child(row);
        }
    }

    let has_items = !items.is_empty();
    if has_items {
        let mut list_col = view().flex().flex_col().w_full().gap_1p5();
        for it in items {
            let it_txt = it["text"].as_str().unwrap_or("").to_owned();
            let it_tone = it["tone"].as_str().unwrap_or("danger");
            let dot_c = if it_tone == "warning" {
                pal::WARNING
            } else {
                pal::DANGER
            };
            list_col = list_col.child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(view().size(px(6.0)).rounded_full().bg(dot_c))
                    .child(
                        text(it_txt)
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal::TEXT_PRIMARY),
                    ),
            );
        }
        card_el = card_el.child(list_col);
    }
    if is_fault_card {
        let clear = c.clone();
        let label = if has_items { String::new() } else { empty_txt };
        card_el = card_el.child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .child(text(label).text_xs().text_color(pal::TEXT_FAINT))
                .child(action_btn_flex(
                    if pending {
                        "等待确认…"
                    } else {
                        "清除故障"
                    },
                    Some("refresh"),
                    BtnTone::Outline,
                    pending || !can_clear,
                    false,
                    true,
                    move || {
                        clear.call_rtlink(
                            "conn.clear_fault",
                            json!({}),
                            Some("设备已确认故障清除"),
                        );
                    },
                )),
        );
    } else if !has_items && !empty_txt.is_empty() && metrics.is_empty() {
        card_el = card_el.child(text(empty_txt).text_xs().text_color(pal::TEXT_FAINT));
    }

    if !footer_lbl.is_empty() && !footer_txt.is_empty() {
        let ft_color = match footer_tone {
            "danger" => pal::DANGER,
            "warning" => pal::WARNING,
            "success" => pal::SUCCESS,
            _ => pal::TEXT_SECONDARY,
        };
        card_el = card_el.child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .pt_1p5()
                .border_t_1()
                .border_color(pal::BORDER)
                .child(
                    text(footer_lbl)
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_MUTED),
                )
                .child(if footer_txt.chars().count() <= 12 && footer_txt != "-" {
                    status_badge(footer_txt, footer_tone)
                } else {
                    text(footer_txt)
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(ft_color)
                        .into_element()
                }),
        );
    }

    card_el.into_element()
}

fn can_clear_faults(card: &Value, connected: bool) -> bool {
    connected
        && card["id"] == "faults"
        && card["items"]
            .as_array()
            .is_some_and(|items| !items.is_empty())
}

fn footer_badge_tone(card: &Value) -> &str {
    let tone = card["footerTone"].as_str().unwrap_or("neutral");
    if tone == "neutral" && card["footerText"] == "正常" && card["badgeTone"] == "success" {
        "success"
    } else {
        tone
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clear_is_available_only_for_connected_faults() {
        let fault = json!({"id":"faults","items":[{"text":"fault"}]});
        assert!(can_clear_faults(&fault, true));
        assert!(!can_clear_faults(&fault, false));
        assert!(!can_clear_faults(&json!({"id":"faults","items":[]}), true));
        assert!(!can_clear_faults(
            &json!({"id":"warnings","items":[{}]}),
            true
        ));
    }
    #[test]
    fn legacy_valid_normal_footer_is_green() {
        let mut card = json!({"footerText":"正常","footerTone":"neutral","badgeTone":"success"});
        assert_eq!(footer_badge_tone(&card), "success");
        card["footerText"] = json!("等待");
        assert_eq!(footer_badge_tone(&card), "neutral");
    }
}
