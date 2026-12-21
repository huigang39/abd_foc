use super::calibration_faults::{REASONS, Reason};
use super::firmware_policy::{FAULTS, fault_category};
use rt_shared::drive_error::{FAULT_CANONICAL_COUNT, FAULT_SLOT_COUNT, FAULT_WORD_COUNT};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

pub struct CanonicalFault {
    pub index: usize,
    pub kind: String,
    pub code: u16,
    pub title: &'static str,
    pub category: &'static str,
}

pub fn default_slot(index: usize) -> usize {
    if index < 10 {
        index
    } else if index < 17 {
        32 + (index - 10)
    } else if index < 27 {
        64 + (index - 17)
    } else if index < 57 {
        96 + (index - 27)
    } else {
        128 + (index - 57)
    }
}

fn core_default_code(kind: &str) -> u16 {
    match kind {
        "phase_loss" => 0x2320,
        "motor_overtemperature" => 0x4310,
        "encoder_electrical_offset" => 0x7122,
        "encoder_timeout" => 0x7301,
        "encoder_checksum" => 0x7302,
        "torque_timeout" => 0x7311,
        "torque_checksum" => 0x7312,
        "gw_overspeed" => 0x7321,
        "gw_airgap" => 0x7322,
        "gw_overtemperature" => 0x7323,
        "phase_current_offset" => 0x2210,
        "phase_current" => 0x2310,
        "bus_overvoltage" => 0x3210,
        "bus_undervoltage" => 0x3220,
        "inverter_overtemperature" => 0x4210,
        "adc" => 0x5210,
        "gate_driver" => 0x5410,
        "numeric" => 0x6101,
        "timing" => 0x6102,
        "command" => 0x8110,
        "overspeed" => 0x8401,
        "control_oscillation" => 0x8611,
        _ => 0,
    }
}

pub static CANONICAL_FAULTS: LazyLock<Vec<CanonicalFault>> = LazyLock::new(|| {
    let mut out = Vec::with_capacity(FAULT_CANONICAL_COUNT);
    for (index, &(_, kind, title)) in FAULTS.iter().enumerate() {
        out.push(CanonicalFault {
            index,
            kind: kind.to_owned(),
            code: core_default_code(kind),
            title,
            category: fault_category(kind),
        });
    }
    let ordered_reasons: &[u8] = &[
        0xf5, 0xf6, 0xf8, 0xf9, 0xfa, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xf0, 0xf1, 0xf2,
        0xf3, 0xf4, 0xf7, 0x01, 0x02, 0x03, 0x04, 0x05, 0x07, 0x06, 0x40, 0x41, 0x42, 0x43, 0x44,
        0x45, 0x46, 0x47, 0x48, 0x49, 0x50, 0x51, 0x52, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59,
        0x5a, 0x5b, 0x5c, 0x5d, 0x90, 0x91, 0x92, 0x93, 0x94, 0x95,
    ];
    for &reason_byte in ordered_reasons {
        let r = REASONS
            .iter()
            .find(|r| r.reason == reason_byte)
            .expect("missing canonical calibration reason");
        let index = out.len();
        out.push(CanonicalFault {
            index,
            kind: r.kind.clone(),
            code: r.code,
            title: r.label,
            category: fault_category(&r.kind),
        });
    }
    assert_eq!(out.len(), FAULT_CANONICAL_COUNT);
    out
});

pub fn canonical_index(kind: &str) -> Option<usize> {
    CANONICAL_FAULTS
        .iter()
        .find(|f| f.kind == kind)
        .map(|f| f.index)
}

pub fn default_code(kind: &str) -> Option<u16> {
    CANONICAL_FAULTS
        .iter()
        .find(|f| f.kind == kind)
        .map(|f| f.code)
}

pub fn default_fault_word_slots() -> [usize; FAULT_CANONICAL_COUNT] {
    std::array::from_fn(default_slot)
}

pub fn is_default_fault_word(slots: &[usize; FAULT_CANONICAL_COUNT]) -> bool {
    slots
        .iter()
        .enumerate()
        .all(|(i, &slot)| slot == default_slot(i))
}

fn parse_slot_entry(value: &Value) -> Result<usize, String> {
    if let Some(obj) = value.as_object() {
        let word = obj
            .get("word")
            .and_then(Value::as_u64)
            .ok_or("故障字索引须为 0~4 的整数")?;
        let bit = obj
            .get("bit")
            .and_then(Value::as_u64)
            .ok_or("故障位须为 0~31 的整数")?;
        if word >= FAULT_WORD_COUNT as u64 || bit >= 32 {
            return Err("故障字位超出范围 (字 0~4, 位 0~31)".into());
        }
        return Ok((word as usize) * 32 + (bit as usize));
    }
    if let Some(slot) = value.as_u64() {
        if slot < FAULT_SLOT_COUNT as u64 {
            return Ok(slot as usize);
        }
        return Err("故障位编号超出范围 (0~159)".into());
    }
    Err("故障字排列项格式无效".into())
}

pub fn validate_fault_word(project: &Value) -> Result<(), String> {
    let Some(raw) = project["design"].get("faultWord") else {
        return Ok(());
    };
    if raw.is_null() {
        return Ok(());
    }
    let map = raw
        .as_object()
        .ok_or("故障字配置必须是映射对象 { faultKind: { word, bit } }")?;
    let mut slots = default_fault_word_slots();
    for (kind, entry) in map {
        let idx =
            canonical_index(kind).ok_or_else(|| format!("故障字配置包含未知故障项: {kind}"))?;
        slots[idx] = parse_slot_entry(entry)?;
    }
    let mut used = BTreeSet::new();
    for &slot in &slots {
        if !used.insert(slot) {
            return Err(format!(
                "故障字槽位冲突: 字 {} · bit{}",
                slot / 32,
                slot % 32
            ));
        }
    }
    Ok(())
}

pub fn fault_word_slots(project: &Value) -> [usize; FAULT_CANONICAL_COUNT] {
    let mut slots = default_fault_word_slots();
    if validate_fault_word(project).is_ok()
        && let Some(map) = project["design"]["faultWord"].as_object()
    {
        for (kind, entry) in map {
            if let (Some(idx), Ok(slot)) = (canonical_index(kind), parse_slot_entry(entry)) {
                slots[idx] = slot;
            }
        }
    }
    slots
}

pub fn fault_word_overrides(slots: &[usize; FAULT_CANONICAL_COUNT]) -> Value {
    let mut out = Map::new();
    for (i, &slot) in slots.iter().enumerate() {
        if slot != default_slot(i) {
            out.insert(
                CANONICAL_FAULTS[i].kind.clone(),
                json!({ "word": slot / 32, "bit": slot % 32 }),
            );
        }
    }
    Value::Object(out)
}

pub fn wire_slot(project: &Value, kind: &str) -> Option<usize> {
    let idx = canonical_index(kind)?;
    Some(fault_word_slots(project)[idx])
}

pub fn wire_word_bit(project: &Value, kind: &str) -> Option<(u8, u8)> {
    let slot = wire_slot(project, kind)?;
    Some(((slot / 32) as u8, (slot % 32) as u8))
}

pub fn firmware_bit_map(project: &Value) -> [u8; FAULT_CANONICAL_COUNT] {
    let slots = fault_word_slots(project);
    if is_default_fault_word(&slots) {
        return [0u8; FAULT_CANONICAL_COUNT];
    }
    let mut map = [0u8; FAULT_CANONICAL_COUNT];
    for (i, &slot) in slots.iter().enumerate() {
        map[i] = (slot as u8) + 1;
    }
    map
}

pub fn reason_code(project: &Value, r: &Reason) -> u64 {
    project["design"]["faults"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|f| f["detection"]["kind"] == r.kind)
        .and_then(|f| f["code"].as_u64())
        .unwrap_or(u64::from(r.code))
}

pub fn validate(project: &Value) -> Result<(), String> {
    validate_fault_word(project)?;
    let mut owners = BTreeMap::new();
    let mut claim = |kind: &str, code: u64| {
        if matches!(code, 0 | 0xf001..=0xf020 | 0xf100..=0xf1ff | 0xff0e | 0xff0f | 65536..) {
            return Err(format!("故障码 0x{code:04X} 超出范围或为固件保留值"));
        }
        if let Some(owner) = owners.insert(code, kind.to_owned())
            && owner != kind
        {
            return Err(format!("故障码 0x{code:04X} 已被占用"));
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
    Ok(())
}

pub fn reverse_map(project: &Value) -> Value {
    let mut map = json!({});
    for r in &*REASONS {
        if reason_code(project, r) != u64::from(r.code) {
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

#[test]
fn shared_core_fault_table_matches_canonical_faults() {
    let core_canonical: Vec<_> = CANONICAL_FAULTS
        .iter()
        .take(FAULTS.len())
        .map(|f| (f.code, f.category, f.title))
        .collect();
    assert_eq!(
        core_canonical.as_slice(),
        rt_shared::drive_error::CORE_FAULT_ERRORS
    );
}
