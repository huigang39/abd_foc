use serde_json::{Value, json};

pub(super) fn append(cards: &mut Vec<Value>, defs: &Value, eff_faults: u32, eff_warnings: u32, error: u16, identity: u16) {
    let sensorless = rt_shared::drive_error::calibration_detail(identity)
        .is_some_and(|(group, _)| group == rt_shared::drive_error::SOFTWARE);
    let sensorless_bit = 1u32 << 30;
    let warning_only = sensorless && eff_faults & sensorless_bit == 0 && eff_warnings & sensorless_bit != 0;
    for (mask, heading, is_warn) in [
        (eff_faults, "当前故障", false),
        (eff_warnings, "警告 / 无动作故障", true),
    ] {
        if is_warn && mask == 0 {
            continue;
        }
        let tone = if is_warn { "warning" } else { "danger" };
        let mut remaining = mask;
        let mut active_items = Vec::new();
        let has_error = error != 0 && is_warn == warning_only;
        if has_error {
            active_items.push(json!({"text": rt_shared::drive_error::describe_mapped(error, identity, 0, 0), "tone": tone}));
        }
        // The detail already identifies this bit. A warning may also be
        // reported alongside a stop, so retain its reason in that card too.
        if sensorless && mask & sensorless_bit != 0 {
            remaining &= !sensorless_bit;
            if !has_error {
                active_items.push(json!({"text":rt_shared::drive_error::describe_mapped(error, identity, 0, 0), "tone":tone}));
            }
        }
        for def in defs.as_array().into_iter().flatten() {
            let Some(bit) = def["bit"].as_u64().and_then(|v| u32::try_from(v).ok()) else {
                continue;
            };
            if remaining & bit != 0
                && let Some(title) = def["title"].as_str()
            {
                let title = rt_shared::drive_error::fault_title(
                    def["id"].as_str().unwrap_or_default(), title,
                );
                active_items.push(json!({"text": title, "tone": tone}));
                remaining &= !bit;
            }
        }
        if remaining != 0 {
            active_items.push(json!({"text": format!("故障位 0x{remaining:08X}"), "tone": tone}));
        }
        cards.push(json!({
            "id": if is_warn { "warnings" } else { "faults" },
            "title": heading,
            "meta": if mask != 0 { format!("0x{mask:08X}") } else { String::new() },
            "badgeLabel": if has_error && mask == 0 { "操作失败" } else if mask == 0 { "正常" } else if is_warn { "警告" } else { "故障" },
            "badgeTone": if !has_error && mask == 0 { "success" } else { tone },
            "metrics": [],
            "items": active_items,
            "emptyText": "无",
            "footerLabel": "",
            "footerText": "",
            "footerTone": "neutral"
        }));
    }
}

#[test]
fn sensorless_alert_uses_the_current_title_with_a_legacy_device_profile() {
    let defs = json!([{"bit":1073741824, "id":"sensorless", "title":"无感启动失败或观测器失锁"}]);
    let mut cards = Vec::new();
    append(&mut cards, &defs, 1 << 30, 1 << 30, 0, 0);
    assert_eq!(cards.len(), 2);
    for card in &cards {
        assert_eq!(card["items"][0]["text"], rt_shared::drive_error::SENSORLESS_CONTROL_TITLE);
    }
    for code in [0xc0f5, 0xc0f6, 0xc0f8, 0xc0f9, 0xc0fa] {
        for warning in [false, true] {
            cards.clear();
            let (faults, warnings) = if warning { (0, 1 << 30) } else { (1 << 30, 0) };
            append(&mut cards, &defs, faults, warnings, code, code);
            let items = cards.last().unwrap()["items"].as_array().unwrap();
            assert_eq!(items.len(), 1);
            assert_eq!(items[0]["text"], rt_shared::drive_error::describe(code, 0, 0));
            if warning { assert_eq!(cards[0]["badgeLabel"], "正常"); }
        }
    }
}
