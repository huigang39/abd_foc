use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SwitchState {
    pub(super) checked: Option<bool>,
    pub(super) locked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SensorlessSwitchState {
    pub(super) checked: Option<bool>,
    pub(super) locked: bool,
    pub(super) tooltip: Option<String>,
}

pub(super) fn configs(block: &Value) -> Vec<Value> {
    if let Some(items) = block["switches"].as_array() {
        items.clone()
    } else if block["switch"].is_object() {
        vec![block["switch"].clone()]
    } else {
        Vec::new()
    }
}

pub(super) fn same_device(full: &Value, fast: &Value) -> bool {
    fast["connected"] == true
        && full["connected"] == true
        && fast["deviceSessionId"] == full["deviceSessionId"]
        && fast["sessionDir"] == full["sessionDir"]
        && fast["deviceSn"] == full["deviceSn"]
}

pub(super) fn switch_state(key: &str, full: &Value, fast: &Value, pending: bool) -> SwitchState {
    let unavailable = SwitchState {
        checked: None,
        locked: true,
    };
    if !same_device(full, fast) {
        return unavailable;
    }
    let Some((entry, checked)) = live_switch(full, key) else {
        return unavailable;
    };
    SwitchState {
        checked: Some(checked),
        locked: pending
            || !sdo::is_live_entry(entry)
            || (entry["requiresDisabled"] == true && fast["enabled"] == true),
    }
}

pub(super) fn sensorless_switch_state(
    fast: &Value,
    pending: bool,
    default_tip: &str,
) -> SensorlessSwitchState {
    if fast["connected"] != true {
        return SensorlessSwitchState {
            checked: None,
            locked: true,
            tooltip: None,
        };
    }
    let sl = &fast["sensorless"];
    if sl["supported"] != true {
        return SensorlessSwitchState {
            checked: None,
            locked: true,
            tooltip: Some("当前固件未启用\"无感控制\"".to_owned()),
        };
    }
    let available = sl["available"] == true;
    let busy = pending || sl["busy"] == true || fast["faultResetPending"] == true;
    let checked = sl["enabled"] == true;
    let locked = busy || !available;
    let tooltip = if !available {
        let mode = fast["effectiveMode"].as_i64().unwrap_or(9);
        Some(
            if matches!(mode, -126 | -125 | -124 | 6) {
                "当前控制模式不支持无感运行"
            } else {
                "\"强拖\"启动仅支持 CSV / PV 模式, 其他闭环模式需将\"零速启动\"设为\"高频注入\""
            }
            .to_owned(),
        )
    } else if !locked && !default_tip.is_empty() {
        Some(default_tip.to_owned())
    } else {
        None
    };
    SensorlessSwitchState {
        checked: Some(checked),
        locked,
        tooltip,
    }
}

pub(super) fn torque_loop_switch_state(
    fast: &Value,
    pending: bool,
    default_tip: &str,
) -> SensorlessSwitchState {
    if fast["connected"] != true {
        return SensorlessSwitchState {
            checked: None,
            locked: true,
            tooltip: None,
        };
    }
    let tl = &fast["torqueLoop"];
    if tl["supported"] != true {
        return SensorlessSwitchState {
            checked: None,
            locked: true,
            tooltip: Some("当前固件未启用\"力矩闭环\"".to_owned()),
        };
    }
    let available = tl["available"] == true;
    let disabled_only = tl["requiresDisabled"] == true;
    let needs_disable = disabled_only && fast["enabled"] == true;
    let busy = pending || tl["busy"] == true || fast["faultResetPending"] == true;
    let checked = tl["enabled"] == true;
    let locked = busy || !available || needs_disable;
    let tooltip = if !available {
        Some(
            if disabled_only {
                "请先切换至 MIT (-6) 模式后再切换力矩闭环"
            } else {
                "当前固件或 PDO 档位暂不支持力矩闭环 PDO 动态切换, 请重新编译烧录固件或启用 RxPdoTuning"
            }
            .to_owned(),
        )
    } else if needs_disable {
        Some("请先失能后再切换 MIT 力矩闭环 (PrC.01)".to_owned())
    } else if !locked && !default_tip.is_empty() {
        Some(default_tip.to_owned())
    } else {
        None
    };
    SensorlessSwitchState {
        checked: Some(checked),
        locked,
        tooltip,
    }
}

pub(super) fn render_row(ctx: &StudioCtx, items: &[Value]) -> AnyElement {
    let mut row = view().flex().flex_row().items_center().gap_3();
    for config in items {
        row = row.child(render(ctx, config));
    }
    row.into_element()
}

pub(super) fn render(ctx: &StudioCtx, config: &Value) -> AnyElement {
    if config["kind"] == "sensorless" {
        return render_sensorless(ctx, config);
    }
    if config["kind"] == "torque_loop" {
        return render_torque_loop(ctx, config);
    }
    let Some(key) = config["key"].as_str().filter(|key| !key.is_empty()) else {
        return view().into_element();
    };
    let title = config["label"].as_str().unwrap_or(key).to_owned();
    let tip = config["tooltip"]
        .as_str()
        .unwrap_or("立即写入 RAM")
        .to_owned();
    let test_id = config["testId"]
        .as_str()
        .unwrap_or("motion-switch")
        .to_owned();
    let key = key.to_owned();
    let read_key = key.clone();
    let full = ctx.link_full;
    let fast = ctx.link_fast;
    let pending = ctx.sdo_pending;
    let connecting = ctx.connection_pending;
    let state = computed(move || {
        switch_state(
            &read_key,
            &full.get(),
            &fast.get(),
            pending.get().is_some() || connecting.get(),
        )
    });
    let c = ctx.clone();
    dynamic(move || {
        let current = state.get();
        let checked = current.checked.unwrap_or(false);
        let locked = current.locked;
        let write = c.clone();
        let key = key.clone();
        let toast_label = title.clone();
        view()
            .flex()
            .flex_row()
            .items_center()
            .gap_1p5()
            .child(
                text(title.clone())
                    .text_xs()
                    .text_color(pal::TEXT_SECONDARY),
            )
            .child(toggle(
                &test_id,
                title.clone(),
                checked,
                locked,
                move |next: &bool| {
                    let live = state.get_untracked();
                    if live.locked || live.checked != Some(!*next) {
                        return;
                    }
                    write.call_rtlink(
                        "sdo.write",
                        json!({"key":key,"value":u8::from(*next), "expectedValue":u8::from(!*next), "temporary":true,
                            "expectedSessionId": fast.get_untracked()["deviceSessionId"]}),
                        Some(&toast_label),
                    );
                },
            ))
            .when(!locked, |v| {
                v.tooltip(
                    view()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .bg(pal::POPOVER_BG)
                        .border_1()
                        .border_color(pal::control_border())
                        .child(text(tip.clone()).text_xs().text_color(pal::TEXT_PRIMARY)),
                )
            })
            .into_element()
    })
    .into_element()
}

fn render_sensorless(ctx: &StudioCtx, config: &Value) -> AnyElement {
    let title = config["label"].as_str().unwrap_or("无感").to_owned();
    let tip = config["tooltip"]
        .as_str()
        .unwrap_or("通过控制字切换无感运行")
        .to_owned();
    let test_id = config["testId"]
        .as_str()
        .unwrap_or("motion-sensorless")
        .to_owned();
    let fast = ctx.link_fast;
    let connecting = ctx.connection_pending;
    let default_tip = tip.clone();
    let state =
        computed(move || sensorless_switch_state(&fast.get(), connecting.get(), &default_tip));
    let c = ctx.clone();
    dynamic(move || {
        let current = state.get();
        let checked = current.checked.unwrap_or(false);
        let locked = current.locked;
        let write = c.clone();
        let toast_label = title.clone();
        let tooltip = current.tooltip.clone();
        view()
            .flex()
            .flex_row()
            .items_center()
            .gap_1p5()
            .child(
                text(title.clone())
                    .text_xs()
                    .text_color(pal::TEXT_SECONDARY),
            )
            .child(toggle(
                &test_id,
                title.clone(),
                checked,
                locked,
                move |next: &bool| {
                    let live = state.get_untracked();
                    if live.locked || live.checked != Some(!*next) {
                        return;
                    }
                    let msg = if *next {
                        format!("\"{toast_label}\"已开启")
                    } else {
                        format!("\"{toast_label}\"已关闭")
                    };
                    write.call_rtlink(
                        "control.set_sensorless",
                        json!({
                            "enabled": *next,
                            "expectedSessionId": fast.get_untracked()["deviceSessionId"]
                        }),
                        Some(&msg),
                    );
                },
            ))
            .when_some(tooltip, |v, msg| {
                v.tooltip(
                    view()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .bg(pal::POPOVER_BG)
                        .border_1()
                        .border_color(pal::control_border())
                        .child(text(msg).text_xs().text_color(pal::TEXT_PRIMARY)),
                )
            })
            .into_element()
    })
    .into_element()
}

fn render_torque_loop(ctx: &StudioCtx, config: &Value) -> AnyElement {
    let title = config["label"].as_str().unwrap_or("力矩闭环").to_owned();
    let tip = config["tooltip"]
        .as_str()
        .unwrap_or("通过 PDO 实时切换力矩闭环")
        .to_owned();
    let test_id = config["testId"]
        .as_str()
        .unwrap_or("motion-torque-loop")
        .to_owned();
    let fast = ctx.link_fast;
    let connecting = ctx.connection_pending;
    let default_tip = tip.clone();
    let state =
        computed(move || torque_loop_switch_state(&fast.get(), connecting.get(), &default_tip));
    let c = ctx.clone();
    dynamic(move || {
        let current = state.get();
        let checked = current.checked.unwrap_or(false);
        let locked = current.locked;
        let write = c.clone();
        let toast_label = title.clone();
        let tooltip = current.tooltip.clone();
        view()
            .flex()
            .flex_row()
            .items_center()
            .gap_1p5()
            .child(
                text(title.clone())
                    .text_xs()
                    .text_color(pal::TEXT_SECONDARY),
            )
            .child(toggle(
                &test_id,
                title.clone(),
                checked,
                locked,
                move |next: &bool| {
                    let live = state.get_untracked();
                    if live.locked || live.checked != Some(!*next) {
                        return;
                    }
                    let msg = if *next {
                        format!("\"{toast_label}\"已开启")
                    } else {
                        format!("\"{toast_label}\"已关闭")
                    };
                    write.call_rtlink(
                        "control.set_torque_loop",
                        json!({
                            "enabled": *next,
                            "expectedSessionId": fast.get_untracked()["deviceSessionId"]
                        }),
                        Some(&msg),
                    );
                },
            ))
            .when_some(tooltip, |v, msg| {
                v.tooltip(
                    view()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .bg(pal::POPOVER_BG)
                        .border_1()
                        .border_color(pal::control_border())
                        .child(text(msg).text_xs().text_color(pal::TEXT_PRIMARY)),
                )
            })
            .into_element()
    })
    .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn torque_switch_follows_device_readback_and_access_flags() {
        let fast = json!({"connected":true,"enabled":true,"deviceSn":"2"});
        let mut full = json!({
            "connected":true,"deviceSn":"2","sdoSource":"firmware",
            "sdoEntries":[{"id":"param.42C0","type":"bool","writable":true,
                           "preview":false,"value":1,"requiresDisabled":false}]
        });
        let offline = switch_state("param.42C0", &full, &Value::Null, false);
        assert_eq!(offline.checked, None);
        assert!(offline.locked);
        let live = switch_state("param.42C0", &full, &fast, false);
        assert_eq!(live.checked, Some(true));
        assert!(!live.locked);
        let pending = switch_state("param.42C0", &full, &fast, true);
        assert_eq!(pending.checked, Some(true));
        assert!(pending.locked);
        full["sdoEntries"][0]["value"] = json!(0);
        assert_eq!(
            switch_state("param.42C0", &full, &fast, false).checked,
            Some(false)
        );
        full["sdoEntries"][0]["requiresDisabled"] = json!(true);
        assert!(switch_state("param.42C0", &full, &fast, false).locked);
        let off = json!({"connected":true,"deviceSn":"2","enabled":false});
        assert!(!switch_state("param.42C0", &full, &off, false).locked);
        full["sdoEntries"][0]["writable"] = json!(false);
        assert!(switch_state("param.42C0", &full, &off, false).locked);
    }

    #[test]
    fn torque_switch_never_uses_a_preview_or_another_devices_value() {
        let fast = json!({"connected":true,"deviceSn":"2"});
        let full = json!({
            "connected":true,"deviceSn":"2","sdoSource":"firmware",
            "sdoEntries":[{"id":"param.42C0","type":"bool","writable":true,"preview":false,"value":true}]
        });
        assert_eq!(
            switch_state("param.42C0", &full, &fast, false).checked,
            Some(true)
        );
        for key in ["offline", "pending", "failed", "profile"] {
            let mut state = full.clone();
            state["sdoSource"] = json!(key);
            assert_eq!(
                switch_state("param.42C0", &state, &fast, false).checked,
                None
            );
        }
        for (key, value) in [
            ("value", json!(2)),
            ("hidden", json!(true)),
            ("preview", json!(true)),
            ("id", json!("param.4220")),
            ("type", json!("float")),
        ] {
            let mut state = full.clone();
            state["sdoEntries"][0][key] = value;
            assert_eq!(
                switch_state("param.42C0", &state, &fast, false).checked,
                None
            );
        }
        for other in [
            json!({"connected":true,"deviceSn":"3"}),
            json!({"connected":false}),
        ] {
            assert_eq!(
                switch_state("param.42C0", &full, &other, false).checked,
                None
            );
        }
    }

    #[test]
    fn sensorless_switch_tracks_support_availability_and_busy_flags() {
        let offline = sensorless_switch_state(&json!({"connected": false}), false, "tip");
        assert_eq!(offline.checked, None);
        assert!(offline.locked);
        assert_eq!(offline.tooltip, None);

        let unsupported = sensorless_switch_state(
            &json!({"connected": true, "sensorless": {"supported": false}}),
            false,
            "tip",
        );
        assert_eq!(unsupported.checked, None);
        assert!(unsupported.locked);
        assert!(unsupported.tooltip.as_deref().unwrap().contains("未启用"));

        let wrong_mode = sensorless_switch_state(
            &json!({
                "connected": true,
                "effectiveMode": 10,
                "sensorless": {"supported": true, "available": false, "enabled": false, "busy": false}
            }),
            false,
            "tip",
        );
        assert_eq!(wrong_mode.checked, Some(false));
        assert!(wrong_mode.locked);
        assert!(wrong_mode.tooltip.as_deref().unwrap().contains("强拖"));

        let ready = sensorless_switch_state(
            &json!({
                "connected": true,
                "effectiveMode": 9,
                "sensorless": {"supported": true, "available": true, "enabled": true, "busy": false}
            }),
            false,
            "tip",
        );
        assert_eq!(ready.checked, Some(true));
        assert!(!ready.locked);
        assert_eq!(ready.tooltip.as_deref(), Some("tip"));

        let busy = sensorless_switch_state(
            &json!({
                "connected": true,
                "effectiveMode": 9,
                "sensorless": {"supported": true, "available": true, "enabled": true, "busy": true}
            }),
            false,
            "tip",
        );
        assert_eq!(busy.checked, Some(true));
        assert!(busy.locked);
    }

    #[test]
    fn switch_configs_accept_array_and_legacy_single_object() {
        assert_eq!(
            configs(&json!({"switches":[{"key":"param.42C0"},{"kind":"sensorless"}]})).len(),
            2
        );
        assert_eq!(configs(&json!({"switch":{"key":"param.42C0"}})).len(), 1);
        assert!(configs(&json!({})).is_empty());
    }

    #[test]
    fn torque_loop_pdo_switch_tracks_support_availability_and_enabled() {
        let offline = torque_loop_switch_state(&json!({"connected": false}), false, "tip");
        assert_eq!(offline.checked, None);
        assert!(offline.locked);

        let unsupported = torque_loop_switch_state(
            &json!({"connected": true, "torqueLoop": {"supported": false}}),
            false,
            "tip",
        );
        assert_eq!(unsupported.checked, None);
        assert!(unsupported.locked);

        let unavailable = torque_loop_switch_state(
            &json!({"connected": true, "torqueLoop": {"supported": true, "available": false, "enabled": true, "busy": false}}),
            false,
            "tip",
        );
        assert_eq!(unavailable.checked, Some(true));
        assert!(unavailable.locked);

        let ready = torque_loop_switch_state(
            &json!({"connected": true, "torqueLoop": {"supported": true, "available": true, "enabled": true, "busy": false}}),
            false,
            "tip",
        );
        assert_eq!(ready.checked, Some(true));
        assert!(!ready.locked);
        assert_eq!(ready.tooltip.as_deref(), Some("tip"));

        let requires_disabled_while_enabled = torque_loop_switch_state(
            &json!({"connected": true, "enabled": true, "torqueLoop": {"supported": true, "available": true, "enabled": false, "busy": false, "requiresDisabled": true}}),
            false,
            "tip",
        );
        assert_eq!(requires_disabled_while_enabled.checked, Some(false));
        assert!(requires_disabled_while_enabled.locked);
        assert!(
            requires_disabled_while_enabled
                .tooltip
                .as_deref()
                .unwrap()
                .contains("失能")
        );

        let requires_disabled_while_off = torque_loop_switch_state(
            &json!({"connected": true, "enabled": false, "torqueLoop": {"supported": true, "available": true, "enabled": false, "busy": false, "requiresDisabled": true}}),
            false,
            "tip",
        );
        assert!(!requires_disabled_while_off.locked);
    }
}
