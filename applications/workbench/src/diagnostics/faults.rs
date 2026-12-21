use rt_shared::drive_error::{
    FaultWords, calibration_detail, core_fault_detail, def_slot, describe_mapped, fault_by_code,
    format_words, words_any, words_clear_slot, words_has_slot,
};
use serde_json::{Value, json};

pub(super) fn append(
    cards: &mut Vec<Value>,
    defs: &Value,
    eff_faults: &FaultWords,
    eff_warnings: &FaultWords,
    error: u16,
    identity: u16,
) {
    let cal_detail = calibration_detail(identity);
    let code_fault = if cal_detail.is_none() {
        fault_by_code(defs, identity)
            .or_else(|| core_fault_detail(identity).map(|(c, t)| (Some(c), t)))
    } else {
        None
    };
    let faults_any = words_any(eff_faults);
    let warnings_any = words_any(eff_warnings);
    for (words, heading, is_warn) in [
        (eff_faults, "当前故障", false),
        (eff_warnings, "警告 / 无动作故障", true),
    ] {
        let any = words_any(words);
        if is_warn && !any {
            continue;
        }
        let tone = if is_warn { "warning" } else { "danger" };
        let mut remaining = *words;
        let mut decoded = Vec::new();
        for def in defs.as_array().into_iter().flatten() {
            let Some(slot) = def_slot(def) else {
                continue;
            };
            if words_has_slot(&remaining, slot)
                && let Some(title) = def["title"].as_str()
            {
                let text = match def["category"].as_str().filter(|c| !c.is_empty()) {
                    Some(category) => format!("{category} · {title}"),
                    None => title.to_owned(),
                };
                decoded.push(json!({"text": text, "tone": tone}));
                words_clear_slot(&mut remaining, slot);
            }
        }
        let has_code_only_error = !is_warn && !faults_any && !warnings_any && error != 0;
        let has_code_fault = has_code_only_error && code_fault.is_some();
        let has_unmapped_error = has_code_only_error && !has_code_fault;
        let mut active_items = Vec::new();
        if has_code_only_error || (!is_warn && error != 0 && !any && decoded.is_empty()) {
            let text = if let Some((group, reason)) = cal_detail {
                format!("{group} · {reason}")
            } else if let Some((category, title)) = code_fault {
                match category {
                    Some(category) => format!("{category} · {title}"),
                    None => title.to_owned(),
                }
            } else {
                describe_mapped(error, identity, &[0; 5], &[0; 5])
            };
            active_items.push(json!({"text": text, "tone": tone}));
        }
        active_items.extend(decoded);
        if words_any(&remaining) {
            active_items.push(json!({
                "text": format!("故障位 {}", format_words(&remaining)),
                "tone": tone
            }));
        }
        cards.push(json!({
            "id": if is_warn { "warnings" } else { "faults" },
            "title": heading,
            "meta": if any {
                format_words(words)
            } else if has_code_only_error {
                format!("0x{error:04X}")
            } else {
                String::new()
            },
            "badgeLabel": if has_code_fault {
                "故障"
            } else if has_unmapped_error {
                "操作失败"
            } else if !any {
                "正常"
            } else if is_warn {
                "警告"
            } else {
                "故障"
            },
            "badgeTone": if !has_code_fault && !has_unmapped_error && !any {
                "success"
            } else {
                tone
            },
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
fn decodes_multi_word_faults_and_warnings_one_to_one() {
    let defs = json!([
        {"word": 0, "bitIndex": 2, "bit": 1u32 << 2, "slot": 2, "id": "encoder_electrical_offset", "title": "电角度零位未校准", "category": "传感器"},
        {"word": 1, "bitIndex": 1, "bit": 1u32 << 1, "slot": 33, "id": "phase_current", "title": "相电流过流", "category": "电流"},
        {"word": 1, "bitIndex": 3, "bit": 1u32 << 3, "slot": 35, "id": "bus_undervoltage", "title": "母线欠压", "category": "电压"},
        {"word": 2, "bitIndex": 1, "bit": 1u32 << 1, "slot": 65, "id": "timing", "title": "控制周期异常", "category": "软件"},
        {"word": 2, "bitIndex": 6, "bit": 1u32 << 6, "slot": 70, "id": "calibration_6202", "title": "无感控制失锁或转速超差", "category": "软件"},
        {"word": 3, "bitIndex": 21, "bit": 1u32 << 21, "slot": 117, "id": "calibration_ff83", "title": "运动或采样超时", "category": "校准"},
        {"word": 4, "bitIndex": 2, "bit": 1u32 << 2, "slot": 130, "id": "calibration_ff43", "title": "电流或速度超限", "category": "校准"}
    ]);
    let mut cards = Vec::new();
    append(
        &mut cards,
        &defs,
        &[1 << 2, 0, 1 << 1, 0, 0],
        &[0; 5],
        0x7122,
        0x7122,
    );
    let texts: Vec<_> = cards[0]["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["text"].as_str())
        .collect();
    assert_eq!(texts, ["传感器 · 电角度零位未校准", "软件 · 控制周期异常"]);

    cards.clear();
    append(
        &mut cards,
        &defs,
        &[0; 5],
        &[0, 0, 1 << 6, 0, 0],
        0x6202,
        0x6202,
    );
    assert_eq!(cards.len(), 2);
    assert_eq!(cards[0]["badgeLabel"], "正常");
    assert_eq!(
        cards[1]["items"][0]["text"],
        "软件 · 无感控制失锁或转速超差"
    );

    cards.clear();
    append(
        &mut cards,
        &defs,
        &[1 << 2, 0, 0, 0, 1 << 2],
        &[0; 5],
        0x7122,
        0x7122,
    );
    let texts: Vec<_> = cards[0]["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["text"].as_str())
        .collect();
    assert_eq!(
        texts,
        ["传感器 · 电角度零位未校准", "校准 · 电流或速度超限"]
    );

    cards.clear();
    append(&mut cards, &defs, &[0; 5], &[0; 5], 0x8110, 0x8110);
    assert_eq!(cards[0]["badgeLabel"], "故障");
    assert_eq!(cards[0]["meta"], "0x8110");
    assert_eq!(cards[0]["items"][0]["text"], "监控 · 控制指令超时或无效");

    cards.clear();
    append(&mut cards, &defs, &[0; 5], &[0; 5], 0xff43, 0xff43);
    assert_eq!(cards[0]["badgeLabel"], "操作失败");
    assert_eq!(cards[0]["meta"], "0xFF43");
    assert_eq!(
        cards[0]["items"][0]["text"],
        "摩擦辨识 · 电流或速度超过辨识限制"
    );

    cards.clear();
    append(&mut cards, &defs, &[0; 5], &[0; 5], 0x9999, 0x9999);
    assert_eq!(cards[0]["badgeLabel"], "操作失败");
    assert_eq!(cards[0]["meta"], "0x9999");
    assert_eq!(cards[0]["items"][0]["text"], "故障码 0x9999");
}
