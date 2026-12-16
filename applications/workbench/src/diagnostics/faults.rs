use serde_json::{Value, json};

pub(super) fn append(cards: &mut Vec<Value>, defs: &Value, eff_faults: u32, eff_warnings: u32) {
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
        for def in defs.as_array().into_iter().flatten() {
            let Some(bit) = def["bit"].as_u64().and_then(|v| u32::try_from(v).ok()) else {
                continue;
            };
            if mask & bit != 0
                && let Some(title) = def["title"].as_str()
            {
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
            "badgeLabel": if mask == 0 { "正常" } else if is_warn { "警告" } else { "故障" },
            "badgeTone": if mask == 0 { "success" } else { tone },
            "metrics": [],
            "items": active_items,
            "emptyText": "无",
            "footerLabel": "",
            "footerText": "",
            "footerTone": "neutral"
        }));
    }
}
