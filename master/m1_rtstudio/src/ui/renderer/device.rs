use super::*;
use crate::ui::widgets::compact_icon_btn_stateful;

pub(super) fn render_device_status(ctx: &StudioCtx) -> AnyElement {
    let c = ctx.clone();
    let fast = ctx.link_fast;
    let diagnostics = ctx.device_diagnostics;
    let layout = computed(move || diagnostics.get()["cards"].as_array().map_or(0, Vec::len));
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
            let count = layout.get();
            if count == 0 {
                let is_conn = connected.get();
                return view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .min_h(px(220.0))
                    .child(empty_state_with_hint(
                        "status",
                        if is_conn {
                            "正在读取设备状态..."
                        } else {
                            "未连接设备"
                        },
                        if is_conn {
                            "等待设备上报运行与诊断信息"
                        } else {
                            "连接设备后将在此显示运行状态与故障诊断"
                        },
                    ))
                    .into_element();
            }
            let mut body_col = view().flex().flex_col().w_full().gap_2();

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
    let frequency = card["frequency"].as_str().unwrap_or("").to_owned();
    let meta = card["meta"].as_str().unwrap_or("").to_owned();
    let c_badge_lbl = card["badgeLabel"].as_str().unwrap_or("").to_owned();
    let c_badge_tone = card["badgeTone"].as_str().unwrap_or("neutral");
    let metrics = card["metrics"].as_array().cloned().unwrap_or_default();
    let items = card["items"].as_array().cloned().unwrap_or_default();
    let table = card.get("table").filter(|t| t.is_object()).cloned();
    let actions = card["actions"].as_array().cloned().unwrap_or_default();
    let empty_txt = card["emptyText"].as_str().unwrap_or("").to_owned();
    let footer_lbl = card["footerLabel"].as_str().unwrap_or("").to_owned();
    let footer_txt = card["footerText"].as_str().unwrap_or("").to_owned();
    let footer_tone = card["footerTone"].as_str().unwrap_or("neutral");
    let is_faults_card = card["id"] == "faults";
    let can_clear = can_clear_faults(card, connected);

    let (card_border, hover_border) = match c_badge_tone {
        "danger" => (pal::DANGER_BORDER, pal::DANGER),
        "warning" => (pal::WARNING_BORDER, pal::WARNING),
        _ => (pal::BORDER, pal::brand_border()),
    };

    let mut card_el = view()
        .app_class(crate::ui::theme::CARD_HOVER_CLASS)
        .flex()
        .flex_col()
        .w_full()
        .p_2()
        .gap_2p5()
        .rounded_lg()
        .bg(pal::card_bg())
        .border_1()
        .border_color(card_border)
        .hover(move |h| h.border_color(hover_border).bg(pal::CARD_HOVER_BG))
        .child(diagnostic_card_header(
            title,
            frequency,
            meta,
            c_badge_lbl,
            c_badge_tone,
            columns,
        ));

    if !metrics.is_empty() {
        for chunk in metrics.chunks(columns) {
            let mut row = view().flex().flex_row().w_full().gap_2();
            for m in chunk {
                let m_lbl = m["label"].as_str().unwrap_or("").to_owned();
                let m_val = m["value"].as_str().unwrap_or("-").to_owned();
                let prob = m["problem"].as_bool() == Some(true);
                row = row.child(
                    view()
                        .app_class(crate::ui::theme::SUBCARD_HOVER_CLASS)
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
                        .hover(move |h| {
                            h.border_color(if prob {
                                pal::DANGER
                            } else {
                                pal::brand_border()
                            })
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
    let has_table = table
        .as_ref()
        .and_then(|t| t["rows"].as_array())
        .is_some_and(|rows| !rows.is_empty());
    let render_items_list = |items: &[Value], in_row: bool, top_pad: bool| -> AnyElement {
        let mut list_col = view()
            .flex()
            .flex_col()
            .when(in_row, |v| v.flex_1().min_w(px(0.0)))
            .when(!in_row, |v| v.w_full())
            .gap_1p5()
            .when(top_pad, |v| v.pt_1p5());
        for it in items {
            let it_txt = it["text"].as_str().unwrap_or("").to_owned();
            let it_tone = it["tone"].as_str().unwrap_or("danger");
            let tone_c = if it_tone == "warning" {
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
                    .child(
                        view()
                            .size(px(6.0))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(tone_c),
                    )
                    .child(
                        text(it_txt)
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(tone_c)
                            .flex_1()
                            .min_w(px(0.0)),
                    ),
            );
        }
        list_col.into_element()
    };
    if is_faults_card {
        let clear = c.clone();
        let clear_w = estimate_action_btn_width(&["清除故障", "等待确认..."], true, true);
        let multi_items = items.len() > 1;
        let left_el = if has_items {
            render_items_list(&items, true, multi_items)
        } else {
            text(empty_txt.clone())
                .text_xs()
                .text_color(pal::TEXT_FAINT)
                .into_element()
        };
        card_el = card_el.child(
            view()
                .flex()
                .flex_row()
                .when(multi_items, |r| r.items_start())
                .when(!multi_items, |r| r.items_center())
                .justify_between()
                .w_full()
                .gap_2()
                .child(left_el)
                .child(action_btn_fixed_opts(
                    clear_w,
                    if pending {
                        "等待确认..."
                    } else {
                        "清除故障"
                    },
                    Some("refresh"),
                    BtnTone::Outline,
                    pending || !can_clear,
                    true,
                    None,
                    move || {
                        clear.call_rtlink(
                            "device.clear_fault",
                            json!({}),
                            Some("设备已确认故障清除"),
                        );
                    },
                )),
        );
    }
    if !actions.is_empty() {
        let mut act_row = view()
            .flex()
            .flex_row()
            .items_center()
            .justify_end()
            .w_full()
            .gap_1p5();
        for act in actions {
            let label = act["label"].as_str().unwrap_or("").to_owned();
            let action_method = act["actionMethod"].as_str().unwrap_or("").to_owned();
            if label.is_empty() || action_method.is_empty() {
                continue;
            }
            let icon = act["icon"].as_str().map(str::to_owned);
            let action_params = act
                .get("actionParams")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let success_msg = act["successMessage"].as_str().map(str::to_owned);
            let disabled = !connected || act["disabled"].as_bool() == Some(true);
            let owner = c.clone();
            let btn_el = if icon.as_deref() == Some("trash") {
                compact_icon_btn_stateful("trash", label, false, disabled, move || {
                    owner.call_rtlink(
                        &action_method,
                        action_params.clone(),
                        success_msg.as_deref(),
                    );
                })
            } else {
                action_btn_flex(
                    label,
                    icon.as_deref(),
                    BtnTone::Outline,
                    disabled,
                    false,
                    true,
                    move || {
                        owner.call_rtlink(
                            &action_method,
                            action_params.clone(),
                            success_msg.as_deref(),
                        );
                    },
                )
            };
            act_row = act_row.child(btn_el);
        }
        card_el = card_el.child(act_row);
    }
    if !is_faults_card && has_items {
        card_el = card_el.child(render_items_list(&items, false, false));
    }
    if let Some(table_val) = table
        && has_table
    {
        let cols = table_val["columns"].as_array().cloned().unwrap_or_default();
        let rows = table_val["rows"].as_array().cloned().unwrap_or_default();
        let mut header = view()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .px_2()
            .py_1()
            .gap_1p5()
            .bg(pal::card_subtle())
            .border_b_1()
            .border_color(pal::BORDER);
        for col in &cols {
            let label = col["label"].as_str().unwrap_or("").to_owned();
            let right = col["align"].as_str() == Some("right");
            let width = col["width"].as_f64();
            let mut cell = view().flex().flex_row().items_center().min_w(px(0.0));
            if let Some(w) = width {
                cell = cell.w(px(w as f32)).flex_shrink_0();
            } else {
                cell = cell.flex_1();
            }
            if right {
                cell = cell.justify_end();
            }
            header = header.child(
                cell.child(
                    text(label)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_MUTED),
                ),
            );
        }
        let mut body = view().flex().flex_col().w_full();
        for (r_idx, row) in rows.iter().enumerate() {
            let cells = row["cells"].as_array().cloned().unwrap_or_default();
            let row_problem = row["problem"].as_bool() == Some(true);
            let row_tone = row["tone"].as_str().unwrap_or("neutral");
            let row_bg = if row_problem || row_tone == "danger" {
                pal::DANGER_SOFT
            } else if row_tone == "warning" {
                pal::WARNING_SOFT
            } else if r_idx % 2 == 1 {
                pal::TABLE_ZEBRA
            } else {
                AdaptiveColor::TRANSPARENT
            };
            let mut row_el = view()
                .flex()
                .flex_row()
                .items_center()
                .w_full()
                .px_2()
                .py_1()
                .gap_1p5()
                .bg(row_bg);
            for (c_idx, col) in cols.iter().enumerate() {
                let txt = cells
                    .get(c_idx)
                    .and_then(Value::as_str)
                    .unwrap_or("-")
                    .to_owned();
                let right = col["align"].as_str() == Some("right");
                let mono = col["mono"].as_bool().unwrap_or(right);
                let width = col["width"].as_f64();
                let mut cell = view().flex().flex_row().items_center().min_w(px(0.0));
                if let Some(w) = width {
                    cell = cell.w(px(w as f32)).flex_shrink_0();
                } else {
                    cell = cell.flex_1();
                }
                if right {
                    cell = cell.justify_end();
                }
                let txt_color = if row_problem || row_tone == "danger" {
                    pal::DANGER
                } else if row_tone == "warning" {
                    pal::WARNING
                } else {
                    pal::TEXT_PRIMARY
                };
                let mut t = text(txt).text_xs().text_color(txt_color);
                if mono {
                    t = t.font_family(pal::FONT_MONO);
                }
                row_el = row_el.child(cell.child(t));
            }
            body = body.child(row_el);
        }
        card_el = card_el.child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .rounded_md()
                .border_1()
                .border_color(pal::BORDER)
                .overflow_hidden()
                .child(header)
                .child(scroll().w_full().max_h(px(240.0)).child(body)),
        );
    }
    if !is_faults_card && !has_items && !has_table && !empty_txt.is_empty() && metrics.is_empty() {
        let empty_icon = match card["id"].as_str() {
            Some("events") => "logs",
            Some("profiling") => "gauge",
            _ => "info",
        };
        card_el = card_el.child(empty_state_compact(empty_icon, empty_txt));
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

fn frequency_pill(label: impl Into<String>) -> AnyElement {
    view()
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .px_2()
        .py_0p5()
        .rounded_full()
        .bg(pal::MUTED_BG)
        .border_1()
        .border_color(pal::BORDER)
        .child(
            text(label.into())
                .app_class("tabular-nums")
                .font_family(pal::FONT_MONO)
                .text_xs()
                .whitespace_nowrap()
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal::TEXT_SECONDARY),
        )
        .into_element()
}

fn diagnostic_card_header(
    title: String,
    frequency: String,
    meta: String,
    badge_label: String,
    badge_tone: &str,
    columns: usize,
) -> AnyElement {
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
                .flex_wrap()
                .items_center()
                .gap_2()
                .min_w(px(0.0))
                .flex_1()
                .child(
                    text(title)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .when(!frequency.is_empty(), |r| {
                    r.child(frequency_pill(frequency))
                })
                .when(columns == 3 && !meta.is_empty(), |r| {
                    r.child(
                        text(meta)
                            .font_family(pal::FONT_MONO)
                            .text_xs()
                            .text_color(pal::TEXT_FAINT),
                    )
                }),
        )
        .when(!badge_label.is_empty(), |r| {
            r.child(status_badge(badge_label, badge_tone))
        })
        .into_element()
}

fn can_clear_faults(card: &Value, connected: bool) -> bool {
    connected
        && card["id"] == "faults"
        && card["items"]
            .as_array()
            .is_some_and(|items| !items.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{ApproxTextEngine, Core, MountItem, element::Root};

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct HeaderDemoProps {}

    #[component]
    fn HeaderDemo(_props: HeaderDemoProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        view()
            .flex()
            .flex_col()
            .w_full()
            .gap_2()
            .child(diagnostic_card_header(
                "FOC".into(),
                "15625 Hz".into(),
                String::new(),
                "故障".into(),
                "danger",
                2,
            ))
            .child(diagnostic_card_header(
                "通信".into(),
                "1000 Hz".into(),
                "J-Link · HSS · 11941 kHz".into(),
                "正常".into(),
                "success",
                2,
            ))
            .child(diagnostic_card_header(
                "弓望编码器".into(),
                "20000 Hz".into(),
                String::new(),
                "反馈正常".into(),
                "success",
                2,
            ))
    }

    #[test]
    fn clear_is_available_only_for_connected_faults() {
        let fault = json!({"id":"faults","items":[{"text":"fault","tone":"danger"}]});
        let warning_in_faults = json!({"id":"faults","items":[{"text":"warn","tone":"warning"}]});
        assert!(can_clear_faults(&fault, true));
        assert!(!can_clear_faults(&fault, false));
        assert!(!can_clear_faults(&json!({"id":"faults","items":[]}), true));
        assert!(can_clear_faults(&warning_in_faults, true));
        assert!(!can_clear_faults(&warning_in_faults, false));
        assert!(!can_clear_faults(
            &json!({"id":"timing","items":[{}]}),
            true
        ));
    }

    #[test]
    fn frequency_pill_renders_right_of_title_in_two_column_dock() {
        let mut core = Core::new(ApproxTextEngine, Size::new(px(340.0), px(200.0)));
        core.mount_root(&Root::new::<HeaderDemo>(HeaderDemoProps::default));
        let mount = core.commit().expect("mount diagnostic card headers");
        let mut boxes = std::collections::HashMap::<String, (f32, f32, f32)>::new();
        for item in &mount.items {
            if let MountItem::Text { id, text, .. } = item
                && let Some(b) = core.measure(*id)
            {
                boxes.insert(
                    text.text.clone(),
                    (b.page.x.0, b.page.y.0, b.frame.size.width.0),
                );
            }
        }
        assert!(
            !boxes.contains_key("J-Link · HSS · 11941 kHz"),
            "wide meta should stay hidden in 2-column dock"
        );
        for (title, freq, badge) in [
            ("FOC", "15625 Hz", "故障"),
            ("通信", "1000 Hz", "正常"),
            ("弓望编码器", "20000 Hz", "反馈正常"),
        ] {
            let (tx, ty, tw) = boxes[title];
            let (fx, fy, fw) = boxes[freq];
            let (bx, by, _) = boxes[badge];
            assert!(
                fx > tx + tw,
                "{title} freq {fx} should be right of title {}",
                tx + tw
            );
            assert!(
                (fy - ty).abs() < 6.0,
                "{title} freq y={fy} should align with title y={ty}"
            );
            assert!(
                bx > fx + fw,
                "{title} badge {bx} should be right of freq {}",
                fx + fw
            );
            assert!(
                (by - ty).abs() < 6.0,
                "{title} badge y={by} should align with title y={ty}"
            );
        }
    }

    #[test]
    fn fault_clear_button_stays_on_same_row_as_fault_items() {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct FaultCardDemoProps {
            count: usize,
        }

        #[component]
        fn FaultCardDemo(props: FaultCardDemoProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let ctx = StudioCtx::new_headless(json!({"workspaces": []}), false);
            let items = match props.count {
                0 => json!([]),
                1 => json!([{"text": "监控 · 指令超时或无效", "tone": "danger"}]),
                _ => json!([
                    {"text": "监控 · 指令超时或无效", "tone": "danger"},
                    {"text": "电流 · 相电流过流", "tone": "danger"},
                ]),
            };
            let card = json!({
                "id": "faults",
                "title": "故障",
                "badgeLabel": if props.count == 0 { "正常" } else { "故障" },
                "badgeTone": if props.count == 0 { "success" } else { "danger" },
                "metrics": [],
                "items": items,
                "emptyText": "无",
            });
            diagnostic_card(&ctx, &card, 2, true, false)
        }

        let measure = |count: usize| {
            let mut core = Core::new(ApproxTextEngine, Size::new(px(360.0), px(200.0)));
            core.mount_root(&Root::new::<FaultCardDemo>(move || FaultCardDemoProps {
                count,
            }));
            let mount = core.commit().expect("mount fault card");
            let mut boxes = std::collections::HashMap::<String, (f32, f32, f32)>::new();
            for item in &mount.items {
                if let MountItem::Text { id, text, .. } = item
                    && let Some(b) = core.measure(*id)
                {
                    boxes.insert(
                        text.text.clone(),
                        (b.page.x.0, b.page.y.0, b.frame.size.width.0),
                    );
                }
            }
            boxes
        };

        let empty_boxes = measure(0);
        let one_boxes = measure(1);
        let two_boxes = measure(2);

        let (_, empty_btn_y, _) = empty_boxes["清除故障"];
        let (one_fx, one_fy, one_fw) = one_boxes["监控 · 指令超时或无效"];
        let (one_bx, one_by, _) = one_boxes["清除故障"];
        assert!(
            one_bx > one_fx + one_fw,
            "clear button x={one_bx} should be right of fault text {}",
            one_fx + one_fw
        );
        assert!(
            (one_fy - one_by).abs() < 4.0,
            "single fault y={one_fy} should align with clear button y={one_by}"
        );
        assert!(
            (empty_btn_y - one_by).abs() < 2.0,
            "clear button y should not shift from empty ({empty_btn_y}) to 1 fault ({one_by})"
        );

        let (two_fx, two_fy, two_fw) = two_boxes["监控 · 指令超时或无效"];
        let (two_bx, two_by, _) = two_boxes["清除故障"];
        assert!(
            two_bx > two_fx + two_fw,
            "clear button x={two_bx} should be right of first fault text {}",
            two_fx + two_fw
        );
        assert!(
            (two_fy - two_by).abs() < 4.0,
            "first fault y={two_fy} should align with clear button y={two_by}"
        );
        assert!(
            (one_by - two_by).abs() < 2.0,
            "clear button y should not shift from 1 fault ({one_by}) to 2 faults ({two_by})"
        );
    }

    #[test]
    fn fault_card_renders_mixed_errors_and_warnings_with_single_clear_button() {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct MixedFaultCardDemoProps {}

        #[component]
        fn MixedFaultCardDemo(
            _props: MixedFaultCardDemoProps,
            _cx: Scope<NoEvent>,
        ) -> impl IntoElement {
            let ctx = StudioCtx::new_headless(json!({"workspaces": []}), false);
            let card = json!({
                "id": "faults",
                "title": "故障",
                "badgeLabel": "故障",
                "badgeTone": "danger",
                "metrics": [],
                "items": [
                    {"text": "电压 · 母线过压", "tone": "danger"},
                    {"text": "温度 · 驱动板过温", "tone": "warning"}
                ],
                "emptyText": "无",
            });
            diagnostic_card(&ctx, &card, 2, true, false)
        }

        let mut core = Core::new(ApproxTextEngine, Size::new(px(360.0), px(200.0)));
        core.mount_root(&Root::new::<MixedFaultCardDemo>(
            MixedFaultCardDemoProps::default,
        ));
        let mount = core.commit().expect("mount mixed fault card");
        let mut boxes = std::collections::HashMap::<String, (f32, f32, f32)>::new();
        for item in &mount.items {
            if let MountItem::Text { id, text, .. } = item
                && let Some(b) = core.measure(*id)
            {
                boxes.insert(
                    text.text.clone(),
                    (b.page.x.0, b.page.y.0, b.frame.size.width.0),
                );
            }
        }
        let (ex, ey, ew) = boxes["电压 · 母线过压"];
        let (_, wy, _) = boxes["温度 · 驱动板过温"];
        let (bx, by, _) = boxes["清除故障"];
        assert!(bx > ex + ew);
        assert!((ey - by).abs() < 4.0);
        assert!(wy > ey);
    }
}
