use serde_json::Value;

pub fn is_live_entry(entry: &Value) -> bool {
    visible_sdo_entry(entry, false) && entry["writable"] == true && entry["readback"] != true
}

pub fn visible_sdo_entry(entry: &Value, offline: bool) -> bool {
    entry["hidden"] != true
        && !matches!(entry["phase"].as_str(), Some("compile" | "reboot"))
        && entry["preview"] == offline
        && if offline {
            entry["writable"] == false
        } else {
            entry["writable"] == true || entry["readback"] == true
        }
}

pub fn live_switch<'a>(state: &'a Value, key: &str) -> Option<(&'a Value, bool)> {
    if state["connected"] != true || state["sdoSource"] != "firmware" {
        return None;
    }
    let entry = state["sdoEntries"].as_array()?.iter().find(|item| {
        item["id"] == key
            && item["type"] == "bool"
            && item["preview"] == false
            && item["hidden"] != true
    })?;
    let checked = match if entry["activeValue"].is_null() { &entry["value"] } else { &entry["activeValue"] } {
        Value::Bool(b) => *b,
        v if v == 0 => false,
        v if v == 1 => true,
        _ => return None,
    };
    Some((entry, checked))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_live_controls_from_present_firmware_are_editable() {
        let live = json!({"id":"param.42C0","type":"bool","label":"闭环使能","writable":true,"preview":false});
        assert!(is_live_entry(&live));
        for (key, value) in [
            ("writable", json!(false)),
            ("preview", json!(true)),
            ("hidden", json!(true)),
            ("phase", json!("compile")),
            ("phase", json!("reboot")),
        ] {
            let mut excluded = live.clone();
            excluded[key] = value;
            assert!(!is_live_entry(&excluded));
        }
        assert!(!is_live_entry(&json!({"writable":true})));
    }
}
