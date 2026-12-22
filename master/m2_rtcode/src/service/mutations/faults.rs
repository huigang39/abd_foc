use super::*;
use rt_shared::drive_error::{FAULT_CANONICAL_COUNT, FAULT_WORD_COUNT};

impl ProjectService {
    fn accept_fault_word(&mut self, slots: [usize; FAULT_CANONICAL_COUNT]) -> Result<(), String> {
        let mut next = self.configuration.clone();
        if deployment::fault_codes::is_default_fault_word(&slots) {
            if let Some(design) = next["design"].as_object_mut() {
                design.remove("faultWord");
            }
        } else {
            next["design"]["faultWord"] = deployment::fault_codes::fault_word_overrides(&slots);
        }
        deployment::fault_codes::validate(&next)?;
        self.configuration = next;
        Ok(())
    }

    pub(super) fn move_fault_bit(&mut self, params: &Value) -> Result<(), String> {
        let from = params["faultId"]
            .as_str()
            .or_else(|| params["kind"].as_str())
            .ok_or("缺少要移动的故障位")?;
        let to = params["targetId"]
            .as_str()
            .or_else(|| params["targetKind"].as_str())
            .ok_or("缺少目标故障位")?;
        let a = deployment::fault_codes::canonical_index(from).ok_or("找不到源故障位")?;
        let b = deployment::fault_codes::canonical_index(to).ok_or("找不到目标故障位")?;
        if a == b {
            return Ok(());
        }
        let mut slots = deployment::fault_codes::fault_word_slots(&self.configuration);
        slots.swap(a, b);
        self.accept_fault_word(slots)
    }

    pub(super) fn set_fault_bit(&mut self, params: &Value) -> Result<(), String> {
        let kind = params["faultId"]
            .as_str()
            .or_else(|| params["kind"].as_str())
            .ok_or("缺少故障位标识")?;
        let current_idx =
            deployment::fault_codes::canonical_index(kind).ok_or("找不到对应故障位")?;
        let mut slots = deployment::fault_codes::fault_word_slots(&self.configuration);
        let cur_slot = slots[current_idx];
        let cur_word = cur_slot / 32;
        let cur_bit = cur_slot % 32;

        let parse_word = |v: &Value| -> Option<usize> {
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
                .filter(|&w| w < FAULT_WORD_COUNT as u64)
                .map(|w| w as usize)
        };
        let parse_bit = |v: &Value| -> Option<usize> {
            v.as_u64()
                .or_else(|| {
                    v.as_str().and_then(|s| {
                        s.trim()
                            .strip_prefix("bit")
                            .unwrap_or(s.trim())
                            .parse()
                            .ok()
                    })
                })
                .filter(|&b| b < 32)
                .map(|b| b as usize)
        };

        let target_word = match params.get("word") {
            Some(v) if !v.is_null() => Some(parse_word(v).ok_or("故障字索引须为 0~5 的整数")?),
            _ => None,
        };
        let target_bit = match params.get("bit") {
            Some(v) if !v.is_null() => Some(parse_bit(v).ok_or("故障位须为 0~31 的整数")?),
            _ => None,
        };
        if target_word.is_none() && target_bit.is_none() {
            return Err("请指定目标故障字或故障位".into());
        }

        let dst_word = target_word.unwrap_or(cur_word);
        let dst_slot = match target_bit {
            Some(b) => dst_word * 32 + b,
            None => {
                let preferred = dst_word * 32 + cur_bit;
                if !slots.contains(&preferred) {
                    preferred
                } else if let Some(free) = (0..32)
                    .map(|b| dst_word * 32 + b)
                    .find(|s| !slots.contains(s))
                {
                    free
                } else {
                    preferred
                }
            }
        };
        if dst_slot == cur_slot {
            return Ok(());
        }
        if let Some(occupant) = slots.iter().position(|&s| s == dst_slot) {
            slots.swap(current_idx, occupant);
        } else {
            slots[current_idx] = dst_slot;
        }
        self.accept_fault_word(slots)
    }

    pub(super) fn reset_fault_word(&mut self) -> Result<(), String> {
        let default_slots = deployment::fault_codes::default_fault_word_slots();
        self.accept_fault_word(default_slots)
    }
}
