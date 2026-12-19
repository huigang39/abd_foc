use serde_json::{Value, json};

pub(super) fn append(cards: &mut Vec<Value>, defs: &Value, eff_faults: u32, eff_warnings: u32, error: u16, identity: u16) {
    let detail = rt_shared::drive_error::calibration_detail(identity);
    let sensorless = detail.is_some_and(|(group, _)| group == rt_shared::drive_error::SOFTWARE);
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
        let has_error = error != 0 && is_warn == warning_only;
        let mut decoded = Vec::new();
        if sensorless && mask & sensorless_bit != 0 {
            remaining &= !sensorless_bit;
        }
        for def in defs.as_array().into_iter().flatten() {
            let Some(bit) = def["bit"].as_u64().and_then(|v| u32::try_from(v).ok()) else {
                continue;
            };
            if remaining & bit != 0
                && let Some(title) = def["title"].as_str()
            {
                decoded.push(json!({"text": title, "tone": tone}));
                remaining &= !bit;
            }
        }
        let mut active_items = Vec::new();
        if has_error && (detail.is_some() || decoded.is_empty())
            || (sensorless && mask & sensorless_bit != 0)
        {
            let text = match detail {
                Some((group, reason)) if group == rt_shared::drive_error::SOFTWARE => {
                    reason.to_owned()
                }
                Some((group, reason)) => format!("{group} · {reason}"),
                None => rt_shared::drive_error::describe_mapped(error, identity, 0, 0),
            };
            active_items.push(json!({"text": text, "tone": tone}));
        }
        active_items.extend(decoded);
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
fn sensorless_alert_describes_fault_and_warning_codes() {
    let defs = json!([{"bit":1073741824, "id":"sensorless", "title":rt_shared::drive_error::SENSORLESS_CONTROL_TITLE}]);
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
            let (_, reason) = rt_shared::drive_error::calibration_detail(code).unwrap();
            assert_eq!(items[0]["text"], reason);
            if warning { assert_eq!(cards[0]["badgeLabel"], "正常"); }
        }
    }
}

#[test]
fn omits_bare_fault_code_when_fault_bits_are_decoded() {
    let defs = json!([
        {"bit": 64, "id": "timing", "title": "控制周期异常"},
        {"bit": 2048, "id": "encoder_electrical_offset", "title": "电角度零位未校准"}
    ]);
    let mut cards = Vec::new();
    append(&mut cards, &defs, 64 | 2048, 0, 0x4010, 0x4010);
    let texts: Vec<_> = cards[0]["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["text"].as_str())
        .collect();
    assert_eq!(texts, ["控制周期异常", "电角度零位未校准"]);

    // Operation failure without fault bits still displays the error code.
    cards.clear();
    append(&mut cards, &defs, 0, 0, 0x4010, 0x4010);
    assert_eq!(cards[0]["badgeLabel"], "操作失败");
    assert_eq!(cards[0]["items"][0]["text"], "故障码 0x4010");

    // Detailed calibration error keeps its descriptive line alongside decoded bits.
    cards.clear();
    append(&mut cards, &defs, 2048, 0, 0xc052, 0xc052);
    let texts: Vec<_> = cards[0]["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["text"].as_str())
        .collect();
    assert_eq!(
        texts,
        [
            "摩擦辨识 · 电流或速度超过辨识限制",
            "电角度零位未校准"
        ]
    );
}
