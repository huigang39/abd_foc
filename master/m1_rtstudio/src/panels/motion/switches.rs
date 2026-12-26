use super::*;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct SwitchState {
    pub(super) key: String,
    pub(super) checked: Option<bool>,
    pub(super) current_value: Option<f64>,
    pub(super) on_value: f64,
    pub(super) off_value: f64,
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

fn entry_number(entry: &Value) -> Option<f64> {
    let raw = if entry["activeValue"].is_null() {
        &entry["value"]
    } else {
        &entry["activeValue"]
    };
    raw.as_f64()
        .or_else(|| raw.as_bool().map(|b| f64::from(u8::from(b))))
        .filter(|v| v.is_finite())
}

fn find_sdo_entry<'a>(full: &'a Value, key: &str) -> Option<&'a Value> {
    if full["connected"] != true
        || !matches!(
            full["sdoSource"].as_str(),
            Some("firmware" | "coe" | "device")
        )
    {
        return None;
    }
    full["sdoEntries"]
        .as_array()?
        .iter()
        .find(|item| item["id"] == key && item["preview"] == false && item["hidden"] != true)
}

pub(super) fn resolve_switch(
    config: &Value,
    full: &Value,
    fast: &Value,
    pending: bool,
) -> SwitchState {
    let key = config["key"].as_str().unwrap_or("").to_owned();
    let fallback = config["fallbackKey"].as_str().filter(|k| !k.is_empty());
    let default_tip = config["tooltip"].as_str().unwrap_or("立即写入 RAM");
    let on_value = config["onValue"].as_f64();
    let off_value = config["offValue"].as_f64();
    let mut state = SwitchState {
        key: key.clone(),
        checked: None,
        current_value: None,
        on_value: on_value.unwrap_or(1.0),
        off_value: off_value.unwrap_or(0.0),
        locked: true,
        tooltip: None,
    };
    if !same_device(full, fast) || key.is_empty() {
        return state;
    }
    if let (Some(on_v), Some(off_v)) = (on_value, off_value) {
        let Some(entry) = find_sdo_entry(full, &key) else {
            return state;
        };
        let max = entry["max"].as_f64().unwrap_or(0.0);
        let min = entry["min"].as_f64().unwrap_or(0.0);
        if on_v > max || on_v < min || off_v > max || off_v < min {
            state.tooltip = Some(if key == "sdo.3104" {
                "当前固件未启用\"无感控制\"".to_owned()
            } else {
                "当前固件不支持此切换".to_owned()
            });
            return state;
        }
        let Some(cur) = entry_number(entry) else {
            return state;
        };
        let checked = (cur - on_v).abs() < 0.5;
        state.checked = Some(checked);
        state.current_value = Some(cur);
        let needs_disable = entry["requiresDisabled"] == true && fast["enabled"] == true;
        let mut mode_blocked = None;
        if key == "sdo.3104" && !checked {
            let mode = fast["effectiveMode"].as_i64().unwrap_or(9);
            if matches!(mode, -124 | 6) {
                mode_blocked = Some("当前控制模式不支持无感运行".to_owned());
            }
        }
        state.locked = pending
            || fast["faultResetPending"] == true
            || !sdo::is_live_entry(entry)
            || needs_disable
            || mode_blocked.is_some();
        state.tooltip = if let Some(msg) = mode_blocked {
            Some(msg)
        } else if needs_disable {
            Some("请先失能后再切换".to_owned())
        } else if !state.locked && !default_tip.is_empty() {
            Some(default_tip.to_owned())
        } else {
            None
        };
        return state;
    }

    let resolved = live_switch(full, &key)
        .map(|found| (key.clone(), found))
        .or_else(|| {
            fallback.and_then(|fb| live_switch(full, fb).map(|found| (fb.to_owned(), found)))
        });
    let Some((active_key, (entry, checked))) = resolved else {
        return state;
    };
    state.key = active_key.clone();
    state.checked = Some(checked);
    state.current_value = Some(f64::from(u8::from(checked)));
    let mode_blocked = if active_key == "tchl.3C01" {
        let sensor_disabled = find_sdo_entry(full, "tchl.3C00")
            .and_then(entry_number)
            .is_some_and(|v| v < 0.5);
        let eff_mode = fast["effectiveMode"].as_i64();
        if sensor_disabled {
            state.checked = Some(false);
            state.current_value = Some(0.0);
            Some("当前驱动器未启用外置力矩传感器 (PrC.00=0), 仅支持电流环力矩控制".to_owned())
        } else if eff_mode == Some(-1) {
            state.checked = Some(true);
            state.current_value = Some(1.0);
            Some("当前模式固定启用传感器力矩闭环 (-1)".to_owned())
        } else if !matches!(eff_mode, Some(-6 | 4 | 10)) {
            Some("位置/速度模式下不支持力矩闭环, 请切换至 CST / PT / MIT 模式".to_owned())
        } else {
            None
        }
    } else {
        None
    };
    let needs_disable = entry["requiresDisabled"] == true && fast["enabled"] == true;
    state.locked = pending
        || fast["faultResetPending"] == true
        || !sdo::is_live_entry(entry)
        || needs_disable
        || mode_blocked.is_some();
    state.tooltip = if let Some(msg) = mode_blocked {
        Some(msg)
    } else if needs_disable {
        Some(if active_key == "tchl.3C01" {
            "请先失能后再切换力矩闭环 (PrC.01)".to_owned()
        } else {
            "请先失能后再切换".to_owned()
        })
    } else if !state.locked && !default_tip.is_empty() {
        Some(default_tip.to_owned())
    } else {
        None
    };
    state
}

#[cfg(test)]
pub(super) fn switch_state(key: &str, full: &Value, fast: &Value, pending: bool) -> SwitchState {
    resolve_switch(&json!({"key": key}), full, fast, pending)
}

pub(super) fn render_row(ctx: &StudioCtx, items: &[Value]) -> AnyElement {
    let mut row = view().flex().flex_row().items_center().gap_3();
    for config in items {
        row = row.child(render(ctx, config));
    }
    row.into_element()
}

pub(super) fn render(ctx: &StudioCtx, config: &Value) -> AnyElement {
    let Some(key) = config["key"].as_str().filter(|key| !key.is_empty()) else {
        return view().into_element();
    };
    let title = config["label"].as_str().unwrap_or(key).to_owned();
    let test_id = config["testId"]
        .as_str()
        .unwrap_or("motion-switch")
        .to_owned();
    let config_owned = config.clone();
    let full = ctx.link_full;
    let fast = ctx.link_fast;
    let pending = ctx.sdo_pending;
    let connecting = ctx.connection_pending;
    let state = computed(move || {
        resolve_switch(
            &config_owned,
            &full.get(),
            &fast.get(),
            pending.get().is_some() || connecting.get(),
        )
    });
    let write = ctx.clone();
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
        .child(toggle_reactive(
            &test_id,
            title,
            move || state.get().checked.unwrap_or(false),
            move || state.get().locked,
            move |next: &bool| {
                let live = state.get_untracked();
                if live.locked || live.checked != Some(!*next) {
                    return;
                }
                let next_val = if *next { live.on_value } else { live.off_value };
                let expected_val = live.current_value.unwrap_or(if *next {
                    live.off_value
                } else {
                    live.on_value
                });
                let msg = if *next {
                    format!("{toast_label}已开启")
                } else {
                    format!("{toast_label}已关闭")
                };
                write.call_rtlink(
                    "sdo.write",
                    json!({
                        "key": live.key,
                        "value": next_val,
                        "expectedValue": expected_val,
                        "temporary": true,
                        "singleReadback": true,
                        "expectedSessionId": fast.get_untracked()["deviceSessionId"]
                    }),
                    Some(&msg),
                );
            },
        ))
        .tooltip(dynamic(move || {
            let Some(msg) = state.get().tooltip else {
                return view().into_element();
            };
            view()
                .px_2()
                .py_1()
                .rounded_md()
                .bg(pal::POPOVER_BG)
                .border_1()
                .border_color(pal::control_border())
                .child(text(msg).text_xs().text_color(pal::TEXT_PRIMARY))
                .into_element()
        }))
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
            "sdoEntries":[{"id":"sdo.4202","type":"bool","writable":true,
                           "preview":false,"value":1,"requiresDisabled":false}]
        });
        let offline = switch_state("sdo.4202", &full, &Value::Null, false);
        assert_eq!(offline.checked, None);
        assert!(offline.locked);
        let live = switch_state("sdo.4202", &full, &fast, false);
        assert_eq!(live.checked, Some(true));
        assert!(!live.locked);
        let pending = switch_state("sdo.4202", &full, &fast, true);
        assert_eq!(pending.checked, Some(true));
        assert!(pending.locked);
        full["sdoEntries"][0]["value"] = json!(0);
        assert_eq!(
            switch_state("sdo.4202", &full, &fast, false).checked,
            Some(false)
        );
        full["sdoEntries"][0]["requiresDisabled"] = json!(true);
        assert!(switch_state("sdo.4202", &full, &fast, false).locked);
        let off = json!({"connected":true,"deviceSn":"2","enabled":false});
        assert!(!switch_state("sdo.4202", &full, &off, false).locked);
        full["sdoEntries"][0]["writable"] = json!(false);
        assert!(switch_state("sdo.4202", &full, &off, false).locked);
    }

    #[test]
    fn torque_switch_never_uses_a_preview_or_another_devices_value() {
        let fast = json!({"connected":true,"deviceSn":"2"});
        let full = json!({
            "connected":true,"deviceSn":"2","sdoSource":"firmware",
            "sdoEntries":[{"id":"sdo.4202","type":"bool","writable":true,"preview":false,"value":true}]
        });
        assert_eq!(
            switch_state("sdo.4202", &full, &fast, false).checked,
            Some(true)
        );
        for key in ["offline", "pending", "failed", "profile"] {
            let mut state = full.clone();
            state["sdoSource"] = json!(key);
            assert_eq!(switch_state("sdo.4202", &state, &fast, false).checked, None);
        }
        for (key, value) in [
            ("value", json!(2)),
            ("hidden", json!(true)),
            ("preview", json!(true)),
            ("id", json!("sdo.4203")),
            ("type", json!("float")),
        ] {
            let mut state = full.clone();
            state["sdoEntries"][0][key] = value;
            assert_eq!(switch_state("sdo.4202", &state, &fast, false).checked, None);
        }
        for other in [
            json!({"connected":true,"deviceSn":"3"}),
            json!({"connected":false}),
        ] {
            assert_eq!(switch_state("sdo.4202", &full, &other, false).checked, None);
        }
    }

    #[test]
    fn angle_source_sensorless_switch_tracks_support_and_mode_rules() {
        let cfg = json!({"key":"sdo.3104","onValue":2,"offValue":1,"tooltip":"tip"});
        let fast_csv = json!({"connected":true,"deviceSn":"2","effectiveMode":9,"enabled":false});
        let fast_cst = json!({"connected":true,"deviceSn":"2","effectiveMode":10,"enabled":false});
        let mut full = json!({
            "connected":true,"deviceSn":"2","sdoSource":"firmware",
            "sdoEntries":[
                {"id":"sdo.3104","type":"f32","min":1,"max":1,"writable":true,"preview":false,"value":1},
                {"id":"sdo.6102","type":"f32","min":0,"max":1,"writable":true,"preview":false,"value":0}
            ]
        });

        let unsupported = resolve_switch(&cfg, &full, &fast_csv, false);
        assert_eq!(unsupported.checked, None);
        assert!(unsupported.locked);
        assert!(unsupported.tooltip.as_deref().unwrap().contains("未启用"));

        full["sdoEntries"][0]["max"] = json!(2);
        let ready_csv = resolve_switch(&cfg, &full, &fast_csv, false);
        assert_eq!(ready_csv.checked, Some(false));
        assert!(!ready_csv.locked);
        assert_eq!(ready_csv.tooltip.as_deref(), Some("tip"));

        let forced_cst = resolve_switch(&cfg, &full, &fast_cst, false);
        assert_eq!(forced_cst.checked, Some(false));
        assert!(!forced_cst.locked);

        let fast_hm = json!({"connected":true,"deviceSn":"2","effectiveMode":6,"enabled":false});
        let hm_blocked = resolve_switch(&cfg, &full, &fast_hm, false);
        assert_eq!(hm_blocked.checked, Some(false));
        assert!(hm_blocked.locked);
        assert!(
            hm_blocked
                .tooltip
                .as_deref()
                .unwrap()
                .contains("不支持无感")
        );

        full["sdoEntries"][0]["value"] = json!(2);
        let enabled = resolve_switch(&cfg, &full, &fast_cst, false);
        assert_eq!(enabled.checked, Some(true));
        assert!(!enabled.locked);
    }

    #[test]
    fn tchl_fallback_switch_checks_sensor_mode_and_disabled() {
        let cfg = json!({"key":"sdo.4202","fallbackKey":"tchl.3C01","tooltip":"tip"});
        let no_sensor = json!({
            "connected":true,"deviceSn":"2","sdoSource":"coe",
            "sdoEntries":[
                {"id":"tchl.3C00","type":"bool","writable":true,"preview":false,"value":0,"requiresDisabled":true},
                {"id":"tchl.3C01","type":"bool","writable":true,"preview":false,"value":1,"requiresDisabled":true}
            ]
        });
        for mode in [10, 4, -6] {
            let blocked = resolve_switch(
                &cfg,
                &no_sensor,
                &json!({"connected":true,"deviceSn":"2","effectiveMode":mode,"enabled":false}),
                false,
            );
            assert!(blocked.locked);
            assert_eq!(blocked.checked, Some(false));
            assert!(blocked.tooltip.as_deref().unwrap().contains("PrC.00=0"));
        }

        let full = json!({
            "connected":true,"deviceSn":"2","sdoSource":"coe",
            "sdoEntries":[
                {"id":"tchl.3C00","type":"bool","writable":true,"preview":false,"value":1,"requiresDisabled":true},
                {"id":"tchl.3C01","type":"bool","writable":true,"preview":false,"value":0,"requiresDisabled":true}
            ]
        });
        let wrong_mode = resolve_switch(
            &cfg,
            &full,
            &json!({"connected":true,"deviceSn":"2","effectiveMode":8,"enabled":false}),
            false,
        );
        assert_eq!(wrong_mode.key, "tchl.3C01");
        assert!(wrong_mode.locked);
        assert!(
            wrong_mode
                .tooltip
                .as_deref()
                .unwrap()
                .contains("CST / PT / MIT")
        );

        for mode in [10, 4, -6] {
            let enabled_blocked = resolve_switch(
                &cfg,
                &full,
                &json!({"connected":true,"deviceSn":"2","effectiveMode":mode,"enabled":true}),
                false,
            );
            assert!(enabled_blocked.locked);
            assert!(enabled_blocked.tooltip.as_deref().unwrap().contains("失能"));

            let ready = resolve_switch(
                &cfg,
                &full,
                &json!({"connected":true,"deviceSn":"2","effectiveMode":mode,"enabled":false}),
                false,
            );
            assert!(!ready.locked);
            assert_eq!(ready.checked, Some(false));
        }

        let fixed_sensor_mode = resolve_switch(
            &cfg,
            &full,
            &json!({"connected":true,"deviceSn":"2","effectiveMode":-1,"enabled":false}),
            false,
        );
        assert!(fixed_sensor_mode.locked);
        assert_eq!(fixed_sensor_mode.checked, Some(true));
    }

    #[test]
    fn switch_configs_accept_array_and_legacy_single_object() {
        assert_eq!(
            configs(&json!({"switches":[{"key":"sdo.4202"},{"key":"sdo.3104"}]})).len(),
            2
        );
        assert_eq!(configs(&json!({"switch":{"key":"sdo.4202"}})).len(), 1);
        assert!(configs(&json!({})).is_empty());
    }
}
