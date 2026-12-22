use super::calibration_faults::REASONS;
use super::firmware_policy::{FAULTS, fault_category};
use rt_shared::drive_error::{FAULT_CANONICAL_COUNT, FAULT_SLOT_COUNT, FAULT_WORD_COUNT};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::sync::LazyLock;

pub struct CanonicalFault {
    pub index: usize,
    pub kind: String,
    pub code: u16,
    pub title: &'static str,
    pub category: &'static str,
}

pub fn default_slot(index: usize) -> usize {
    if index < 9 {
        index
    } else if index < 16 {
        32 + (index - 9)
    } else if index < 28 {
        64 + (index - 16)
    } else if index < 47 {
        96 + (index - 28)
    } else if index < 64 {
        128 + (index - 47)
    } else {
        160 + (index - 64)
    }
}

pub fn canonical_code(index: usize) -> u16 {
    let slot = default_slot(index);
    (((slot >> 5) + 1) << 8 | ((slot & 31) + 1)) as u16
}

pub static CANONICAL_FAULTS: LazyLock<Vec<CanonicalFault>> = LazyLock::new(|| {
    let mut out = Vec::with_capacity(FAULT_CANONICAL_COUNT);
    for (index, &(_, kind, title)) in FAULTS.iter().enumerate() {
        out.push(CanonicalFault {
            index,
            kind: kind.to_owned(),
            code: canonical_code(index),
            title,
            category: fault_category(kind),
        });
    }
    for r in &*REASONS {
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

static KIND_INDEX: LazyLock<std::collections::HashMap<&'static str, usize>> = LazyLock::new(|| {
    CANONICAL_FAULTS
        .iter()
        .map(|f| (f.kind.as_str(), f.index))
        .collect()
});

pub fn canonical_index(kind: &str) -> Option<usize> {
    KIND_INDEX.get(kind).copied()
}

pub fn default_code(kind: &str) -> Option<u16> {
    canonical_index(kind).map(|i| CANONICAL_FAULTS[i].code)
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
            .ok_or("故障字索引须为 0~5 的整数")?;
        let bit = obj
            .get("bit")
            .and_then(Value::as_u64)
            .ok_or("故障位须为 0~31 的整数")?;
        if word >= FAULT_WORD_COUNT as u64 || bit >= 32 {
            return Err("故障字位超出范围 (字 0~5, 位 0~31)".into());
        }
        return Ok((word as usize) * 32 + (bit as usize));
    }
    if let Some(slot) = value.as_u64() {
        if slot < FAULT_SLOT_COUNT as u64 {
            return Ok(slot as usize);
        }
        return Err("故障位编号超出范围 (0~191)".into());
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

pub fn validate(project: &Value) -> Result<(), String> {
    validate_fault_word(project)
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
