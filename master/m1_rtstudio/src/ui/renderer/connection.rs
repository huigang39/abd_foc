use super::*;

pub fn render_connection_settings_popover(ctx: &StudioCtx, spec: &Value) -> AnyElement {
    let blocks = Rc::new(spec["blocks"].as_array().cloned().unwrap_or_default());
    let fallback_title = spec["title"].as_str().unwrap_or("连接设置").to_owned();
    let fallback_icon = spec["icon"].as_str().unwrap_or("connection").to_owned();
    let needs_fast = blocks
        .iter()
        .any(|b| !b["when"].is_null() && when_needs_fast_link(&b["when"]));

    let blocks_idx = Rc::clone(&blocks);
    let c_idx = ctx.clone();
    let active_idx = computed(move || {
        with_tracked_data(&c_idx, needs_fast, false, |dc| {
            blocks_idx
                .iter()
                .position(|b| b["when"].is_null() || dc.eval_when(&b["when"]))
        })
    });

    let open_sig = ctx.show_connection_settings;
    let c = ctx.clone();
    dynamic(move || {
        if !open_sig.get() {
            return view().into_element();
        }
        let Some(idx) = active_idx.get() else {
            return popover_shell(
                popover_header(&c, &fallback_icon, &fallback_title, &[]),
                empty_state_compact("link", "暂无可用连接设置"),
            );
        };
        render_connection_card(&c, &blocks[idx], &fallback_icon, &fallback_title)
    })
    .into_element()
}

fn popover_shell(header: AnyElement, body: AnyElement) -> AnyElement {
    view()
        .app_class(crate::ui::widgets::SEARCH_POPUP_CLASS)
        .flex()
        .flex_col()
        .w(px(508.0))
        .rounded(px(10.0))
        .overflow_hidden()
        .bg(pal::POPOVER_BG)
        .border_1()
        .border_color(pal::control_border())
        .child(header)
        .child(scroll().w_full().max_h(px(480.0)).child(body))
        .into_element()
}

fn render_realtime_mode_toggle(ctx: &StudioCtx) -> AnyElement {
    let c_cur = ctx.clone();
    let mode_memo = computed(move || {
        let lf = c_cur.link_full.get();
        lf["connection"]["realtimeMode"]
            .as_str()
            .unwrap_or("normal")
            .to_owned()
    });
    let c_set = ctx.clone();
    choice_bar_reactive(
        move || mode_memo.get(),
        &[
            ("normal", "普通"),
            ("high_performance", "性能"),
            ("extreme", "顶级"),
        ],
        true,
        false,
        move |next| {
            let mut updated = (*c_set.link_full.get_untracked()).clone();
            if let Some(conn) = updated.get_mut("connection").and_then(Value::as_object_mut) {
                conn.insert("realtimeMode".into(), json!(next));
                c_set.link_full.set(Rc::new(updated));
            }
            c_set.execute_action(
                &json!({
                    "action": "invoke",
                    "service": "rtlink",
                    "method": "device.configure",
                    "params": { "realtimeMode": "$value" }
                }),
                json!(next),
                None,
            );
        },
    )
}

fn popover_header(ctx: &StudioCtx, icon: &str, title: &str, actions: &[Value]) -> AnyElement {
    let mut right = view()
        .flex()
        .flex_row()
        .items_center()
        .flex_shrink_0()
        .gap_1p5()
        .child(render_realtime_mode_toggle(ctx));
    for action in actions {
        right = right.child(render_popover_header_action(ctx, action));
    }

    view()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .px_3p5()
        .py_2p5()
        .border_b_1()
        .border_color(pal::BORDER)
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .min_w(px(0.0))
                .child(
                    icon_svg(icon, 15.0)
                        .flex_shrink_0()
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(
                    text(title.to_owned())
                        .min_w(px(0.0))
                        .truncate()
                        .text_size(px(13.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                ),
        )
        .child(right)
        .into_element()
}

fn render_popover_header_action(ctx: &StudioCtx, spec: &Value) -> AnyElement {
    let close_on_click = matches!(
        spec["onClick"]["action"].as_str(),
        Some("open_panel" | "navigate" | "switch_workspace")
    );
    if !close_on_click
        && (spec.get("when").is_some_and(|v| !v.is_null())
            || spec.get("disabledWhen").is_some_and(|v| !v.is_null()))
    {
        return render_button_spec_compact(ctx, spec);
    }
    let label = spec["label"].as_str().unwrap_or("").to_owned();
    let icon = spec["icon"].as_str();
    let tone = parse_btn_tone(spec["tone"].as_str());
    let on_click = spec["onClick"].clone();
    let c = ctx.clone();
    action_btn_flex(label, icon, tone, false, false, true, move || {
        if close_on_click {
            c.show_connection_settings.set(false);
        }
        c.execute_action(&on_click, Value::Null, None);
    })
}

fn render_connection_card(
    ctx: &StudioCtx,
    block: &Value,
    fallback_icon: &str,
    fallback_title: &str,
) -> AnyElement {
    let raw_title = block["title"].as_str().unwrap_or(fallback_title);
    let title = if raw_title.contains("{{") {
        ctx.with_data_untracked(|dc| dc.interpolate(raw_title))
    } else {
        raw_title.to_owned()
    };
    let icon = block["icon"]
        .as_str()
        .or_else(|| {
            block["when"]["eq"]
                .as_str()
                .and_then(crate::ui::theme::tab_icon)
        })
        .unwrap_or(fallback_icon);
    let actions = block["headerActions"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let children = block["children"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let mut body = view().flex().flex_col().w_full().py_2().gap_2();
    for ch in children {
        if ch["kind"] == "param_table" {
            body = body.child(render_connection_form(ctx, ch));
        } else {
            body = body.child(view().px_3p5().w_full().child(render_block(ctx, ch)));
        }
    }

    popover_shell(
        popover_header(ctx, icon, &title, actions),
        body.into_element(),
    )
}

fn render_connection_form(ctx: &StudioCtx, table: &Value) -> AnyElement {
    let items = Rc::new(table["children"].as_array().cloned().unwrap_or_default());
    let needs_fast = items.iter().any(|item| {
        (!item["when"].is_null() && when_needs_fast_link(&item["when"]))
            || (!item["disabledWhen"].is_null() && when_needs_fast_link(&item["disabledWhen"]))
    });

    let items_meta = Rc::clone(&items);
    let c_meta = ctx.clone();
    let rows_meta = computed(move || {
        with_tracked_data(&c_meta, needs_fast, false, |dc| {
            let mut out = Vec::new();
            for (idx, item) in items_meta.iter().enumerate() {
                if item.get("when").is_some_and(|w| !w.is_null()) && !dc.eval_when(&item["when"]) {
                    continue;
                }
                let lbl = dc.interpolate(item["label"].as_str().unwrap_or(""));
                let is_disabled = item["readonly"].as_bool() == Some(true)
                    || (item.get("disabledWhen").is_some_and(|dw| !dw.is_null())
                        && dc.eval_when(&item["disabledWhen"]));
                out.push((idx, lbl, is_disabled));
            }
            out
        })
    });

    let c = ctx.clone();
    dynamic(move || {
        let active_rows = rows_meta.get();
        let mut col = view().flex().flex_col().w_full().gap_1p5();
        for (idx, lbl, is_disabled) in active_rows {
            let item = &items[idx];
            let mut bare = item.clone();
            bare["label"] = json!("");
            bare["bareControl"] = json!(true);
            bare["maxWidth"] = json!(0.0);
            if is_disabled {
                bare["readonly"] = json!(true);
            }

            col = col.child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .px_3p5()
                    .py_0p5()
                    .gap_3()
                    .when(is_disabled, |v| v.opacity(0.48))
                    .child(
                        text(lbl)
                            .w(px(84.0))
                            .flex_shrink_0()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if is_disabled {
                                pal::TEXT_FAINT
                            } else {
                                pal::TEXT_PRIMARY
                            }),
                    )
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(0.0))
                            .child(render_block(&c, &bare)),
                    ),
            );
        }
        col.into_element()
    })
    .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{
        ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId, PressEvent,
        element::Root,
    };

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct ConnectionPopoverTestProps {}

    #[test]
    fn connection_popover_switches_transport_and_keeps_open_across_nested_select() {
        crate::install();
        type Step = Box<dyn FnOnce(&StudioCtx)>;
        thread_local! {
            static NEXT_STEP: RefCell<Option<Step>> = const { RefCell::new(None) };
        }

        #[component]
        fn ConnectionPopoverTest(
            _props: ConnectionPopoverTestProps,
            _cx: Scope<NoEvent>,
        ) -> impl IntoElement {
            let doc = crate::ui::workbench::load_repo_workbench();
            let pop_spec = doc["topbar"]["settingsButton"]["popover"].clone();
            let ctx = StudioCtx::new_headless(doc, true);
            ctx.link_fast.set(Rc::new(json!({
                "transport": "debugger",
                "connected": false
            })));
            ctx.link_full.set(Rc::new(json!({
                "transport": "debugger",
                "connected": false,
                "connection": {
                    "debuggerProbe": "609021416",
                    "probes": [
                        {"value": "609021416", "label": "J-Link Pro · 609021416", "note": "USB"},
                        {"value": "175070328", "label": "J-Link · 175070328", "note": "USB"}
                    ],
                    "debuggerDevice": "STM32H745II",
                    "debuggerInterface": "swd",
                    "debuggerMode": "hss",
                    "debuggerSpeedKhz": 4000,
                    "ethernetProtocol": "ethercat",
                    "canProtocol": "canfd",
                    "sampleHz": 1000,
                    "elfPath": "D:/demo.elf",
                    "serialHasAddress": true
                }
            })));
            let driver_ctx = ctx.clone();
            let open_sig = ctx.show_connection_settings;
            view()
                .child(
                    view()
                        .on_press(move || {
                            if let Some(step) = NEXT_STEP.with(|slot| slot.borrow_mut().take()) {
                                step(&driver_ctx);
                            }
                        })
                        .child(text("__driver__")),
                )
                .child(
                    popover()
                        .open(move || open_sig.get())
                        .placement(Placement::Bottom)
                        .align(Align::End)
                        .on_open_change(move |ev: &PopoverEvent| {
                            if let PopoverEvent::OpenChange(next, _) = ev {
                                open_sig.set(*next);
                            }
                        })
                        .trigger(
                            view()
                                .focusable(true)
                                .role(AccessibilityRole::Button)
                                .child(text("连接设置")),
                        )
                        .child(render_connection_settings_popover(&ctx, &pop_spec)),
                )
        }

        let mut core = Core::new(ApproxTextEngine, Size::new(px(1200.0), px(800.0)));
        let root = Root::new::<ConnectionPopoverTest>(ConnectionPopoverTestProps::default);
        core.mount_root(&root);
        let batch0 = core.commit().expect("initial mount");
        let has_text = |items: &[MountItem], needle: &str| {
            items.iter().any(
                |item| matches!(item, MountItem::Text { text, .. } if text.text.as_str() == needle),
            )
        };
        fn pressable_for_text(
            core: &Core<ApproxTextEngine>,
            items: &[MountItem],
            needle: &str,
        ) -> NodeId {
            let text_id = items
                .iter()
                .find_map(|item| match item {
                    MountItem::Text { id, text, .. } if text.text.as_str() == needle => Some(*id),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing text node {needle:?}"));
            let mut cur = text_id;
            loop {
                if core.listens(cur, EventKind::Press) {
                    return cur;
                }
                cur = items
                    .iter()
                    .find_map(|item| match item {
                        MountItem::Insert {
                            parent: p, child, ..
                        } if *child == cur => Some(*p),
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("missing pressable ancestor for {needle:?}"));
            }
        }

        assert!(has_text(&batch0.items, "连接设置"));
        assert!(!has_text(&batch0.items, "调试器连接设置"));

        let driver_id = pressable_for_text(&core, &batch0.items, "__driver__");
        let trigger_id = pressable_for_text(&core, &batch0.items, "连接设置");
        let run_step = |core: &mut Core<ApproxTextEngine>, f: Step| {
            NEXT_STEP.with(|slot| *slot.borrow_mut() = Some(f));
            assert!(core.component_event(
                driver_id,
                EventKind::Press,
                &EventPayload::Press(PressEvent::default())
            ));
        };

        assert!(core.component_event(
            trigger_id,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default())
        ));
        let opened = core.commit().expect("popover mounted");
        assert!(has_text(&opened.items, "调试器连接设置"));
        assert!(has_text(&opened.items, "优化 USB"));
        assert!(has_text(&opened.items, "普通"));
        assert!(has_text(&opened.items, "性能"));
        assert!(has_text(&opened.items, "顶级"));
        assert!(has_text(&opened.items, "调试器"));
        assert!(has_text(&opened.items, "采样模式"));
        assert!(has_text(&opened.items, "符号文件"));
        assert!(!has_text(&opened.items, "[100, 50k]"));
        assert!(!has_text(&opened.items, "[10, 50k]"));
        assert!(!has_text(&opened.items, ".elf"));
        assert!(!has_text(&opened.items, "以太网连接设置"));

        assert!(has_text(&opened.items, "DMR"));
        assert!(has_text(&opened.items, "HSS"));
        assert!(has_text(&opened.items, "RTT"));
        assert!(has_text(&opened.items, "RTT-Plus"));
        let select_trigger = pressable_for_text(&core, &opened.items, "J-Link Pro · 609021416");
        assert!(core.component_event(
            select_trigger,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default())
        ));
        let inner_open = core.commit().expect("inner select opened");
        let mut options: Vec<(NodeId, String)> = Vec::new();
        for item in &inner_open.items {
            if let MountItem::ViewProps { id, props } = item
                && props.accessibility.role == AccessibilityRole::Option
                && core.listens(*id, EventKind::Press)
            {
                options.push((
                    *id,
                    props
                        .accessibility
                        .label
                        .as_deref()
                        .unwrap_or("")
                        .to_owned(),
                ));
            } else if let MountItem::AccessibilityLabel { id, label } = item
                && let Some(entry) = options.iter_mut().find(|(oid, _)| oid == id)
            {
                entry.1 = label.as_deref().unwrap_or("").to_owned();
            }
        }
        let next_probe_id = options
            .iter()
            .find(|(_, lbl)| lbl.contains("175070328"))
            .map(|(id, _)| *id)
            .expect("second probe option");
        assert!(core.component_event(
            next_probe_id,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default())
        ));
        let _ = core.commit();
        let still_open = Rc::new(std::cell::Cell::new(false));
        let still_open_chk = Rc::clone(&still_open);
        run_step(
            &mut core,
            Box::new(move |ctx| {
                still_open_chk.set(ctx.show_connection_settings.get_untracked());
            }),
        );
        assert!(
            still_open.get(),
            "selecting an option in nested dropdown must keep connection settings popover open"
        );

        run_step(
            &mut core,
            Box::new(|ctx| {
                ctx.link_fast.set(Rc::new(json!({
                    "transport": "serial",
                    "connected": false
                })));
            }),
        );
        let serial_batch = core.commit().expect("serial transport switched");
        assert!(has_text(&serial_batch.items, "串口连接设置"));
        assert!(has_text(&serial_batch.items, "优化 USB"));
        assert!(has_text(&serial_batch.items, "普通"));
        assert!(has_text(&serial_batch.items, "性能"));
        assert!(has_text(&serial_batch.items, "顶级"));
        assert!(has_text(&serial_batch.items, "波特率"));
        assert!(has_text(&serial_batch.items, "设备地址"));

        run_step(
            &mut core,
            Box::new(|ctx| {
                ctx.link_fast.set(Rc::new(json!({
                    "transport": "ethernet",
                    "connected": false
                })));
                let mut full = (*ctx.link_full.get_untracked()).clone();
                full["transport"] = json!("ethernet");
                full["connection"]["ethernetProtocol"] = json!("fsa_v2");
                full["connection"]["ethernetHost"] = json!("");
                full["connection"]["ethernetOnlineDevice"] = Value::Null;
                full["connection"]["ethernetDevices"] = json!([]);
                ctx.link_full.set(Rc::new(full));
            }),
        );
        let fsa_v2_batch = core.commit().expect("ethernet fsa_v2 switched");
        assert!(has_text(&fsa_v2_batch.items, "以太网连接设置"));
        assert!(has_text(&fsa_v2_batch.items, "优化网卡"));
        assert!(has_text(&fsa_v2_batch.items, "未检测到在线设备"));
        assert!(!has_text(&fsa_v2_batch.items, "192.168.137.101"));
        assert!(has_text(&fsa_v2_batch.items, "通信芯片"));
        assert!(has_text(&fsa_v2_batch.items, "驱动芯片"));
        assert!(has_text(&fsa_v2_batch.items, "升级通信芯片 (ESP32)"));
        assert!(has_text(&fsa_v2_batch.items, "升级驱动芯片 (STM32)"));

        run_step(
            &mut core,
            Box::new(|ctx| {
                let mut full = (*ctx.link_full.get_untracked()).clone();
                full["connection"]["ethernetProtocol"] = json!("fsa_v3");
                ctx.link_full.set(Rc::new(full));
            }),
        );
        let fsa_v3_batch = core.commit().expect("ethernet fsa_v3 switched");
        assert!(has_text(&fsa_v3_batch.items, "MCU 固件"));
        assert!(has_text(&fsa_v3_batch.items, "OTA 升级 MCU 固件"));

        run_step(
            &mut core,
            Box::new(|ctx| {
                ctx.link_fast.set(Rc::new(json!({
                    "transport": "debugger",
                    "connected": false
                })));
            }),
        );
        let jlink_again = core.commit().expect("debugger restored");
        let var_btn = pressable_for_text(&core, &jlink_again.items, "变量监视");
        assert!(core.component_event(
            var_btn,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default())
        ));
        let _ = core.commit();
        let closed_after_nav = Rc::new(std::cell::Cell::new(false));
        let closed_chk = Rc::clone(&closed_after_nav);
        run_step(
            &mut core,
            Box::new(move |ctx| {
                closed_chk.set(!ctx.show_connection_settings.get_untracked());
            }),
        );
        assert!(
            closed_after_nav.get(),
            "clicking open_panel header action should close connection settings popover"
        );

        run_step(
            &mut core,
            Box::new(|ctx| {
                ctx.execute_action(
                    &json!({"action": "open_panel", "workspace": "operate", "panel": "op::connection"}),
                    Value::Null,
                    None,
                );
            }),
        );
        let reopened = core.commit().expect("reopened via legacy open_panel");
        assert!(has_text(&reopened.items, "调试器连接设置"));
    }
}
