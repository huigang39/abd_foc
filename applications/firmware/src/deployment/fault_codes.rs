//! The detection slot is immutable. Only the number reported on the wire changes.
use super::calibration_faults::REASONS;
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub fn saved(project: &Value, kind: &str) -> Option<u64> {
    project["design"]["faultTable"][kind]["code"].as_u64()
}

pub fn reserved(project: &Value, code: u64) -> bool {
    project["design"]["faultTable"].as_object()
        .is_some_and(|map| map.values().any(|v| v["code"] == code))
}

// A disabled calibration protection still reports why the procedure failed.
// Keep all such assignments unique, including dormant or unselected rules.
pub fn reason_code(project: &Value, reason: &super::calibration_faults::Reason) -> u64 {
    project["design"]["faults"].as_array().into_iter().flatten()
        .find(|f| f["detection"]["kind"] == reason.kind)
        .and_then(|f| f["code"].as_u64())
        .or_else(|| saved(project, &reason.kind))
        .unwrap_or(u64::from(reason.code))
}

pub fn validate(project: &Value) -> Result<(), String> {
    let mut owners = BTreeMap::new();
    let mut claim = |kind: &str, code: u64| {
        if matches!(code, 0 | 0xf001..=0xf020 | 65536..)
            || ((0xc000..=0xc0ff).contains(&code) && !REASONS.iter().any(|r| u64::from(r.code) == code)) {
            return Err(format!("故障码 0x{code:04X} 超出范围或为固件保留值"));
        }
        if let Some(owner) = owners.insert(code, kind.to_owned()) && owner != kind {
            return Err(format!("故障码 0x{code:04X} 已被占用，请换用其他号码或在组内拖动换位"));
        }
        Ok(())
    };
    for r in &*REASONS {
        claim(&r.kind, reason_code(project, r))?;
    }
    for f in project["design"]["faults"].as_array().into_iter().flatten() {
        if let Some(kind) = f["detection"]["kind"].as_str() {
            claim(kind, f["code"].as_u64().ok_or("故障码须为正整数")?)?;
        }
    }
    if let Some(table) = project["design"]["faultTable"].as_object() {
        for (kind, entry) in table {
            if let Some(code) = entry["code"].as_u64() {
                claim(kind, code)?;
            }
        }
    }
    Ok(())
}

pub fn reverse_map(project: &Value) -> Value {
    let mut map = json!({});
    for r in &*REASONS {
        if reason_code(project, r) != u64::from(r.code) {
            // This number can now be held by an ordinary bit-based fault.
            map[r.code.to_string()] = json!(0);
        }
    }
    for r in &*REASONS {
        let wire = reason_code(project, r);
        if wire != u64::from(r.code) {
            map[wire.to_string()] = json!(r.code);
        }
    }
    map
}
