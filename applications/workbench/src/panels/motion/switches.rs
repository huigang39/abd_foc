use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SwitchState {
    pub(super) checked: Option<bool>,
    pub(super) locked: bool,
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

pub(super) fn render(ctx: &StudioCtx, config: &Value) -> AnyElement {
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
                        None,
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
}
