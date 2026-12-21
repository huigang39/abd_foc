use serde_json::Value;

pub const TEMPORARY_READBACK: &str = "已从设备读回, 尚未写入";

pub fn grouped_label<'a>(group: &str, label: &'a str) -> &'a str {
    if group == "输出轴零位" && label == "标零结果" {
        return "零位";
    }
    match label.strip_prefix(group).map(str::trim_start) {
        Some(short @ ("型号" | "波特率")) => short,
        _ => label,
    }
}

#[derive(Clone, Copy)]
pub enum SdoAction {
    Read,
    Stage,
    Write,
    Reset,
}

impl SdoAction {
    pub fn send(self, ctx: &super::StudioCtx, params: Value) {
        let (method, message) = match self {
            Self::Read => ("sdo.refresh", "SDO 已读取"),
            Self::Stage => ("sdo.write", "SDO 已暂存并读回"),
            Self::Write => ("sdo.save_flash", "SDO 已写入"),
            Self::Reset => ("sdo.restore_defaults", "SDO 已暂存默认值"),
        };
        ctx.call_rtlink(method, params, Some(message));
    }
}

pub fn is_live_entry(entry: &Value) -> bool {
    visible_sdo_entry(entry, false) && entry["writable"] == true && entry["readback"] != true
}

fn hidden_legacy_sdo(entry: &Value) -> bool {
    const HIDDEN_IDS: [u64; 4] = [0x4440, 0x4470, 0x4530, 0x4540];
    entry["parameterId"]
        .as_u64()
        .is_some_and(|id| HIDDEN_IDS.contains(&id))
        || matches!(
            entry["index"].as_str(),
            Some("0x4440" | "0x4470" | "0x4530" | "0x4540")
        )
        || matches!(
            entry["id"].as_str(),
            Some("param.4440" | "param.4470" | "param.4530" | "param.4540")
        )
}

pub fn visible_sdo_entry(entry: &Value, offline: bool) -> bool {
    !hidden_legacy_sdo(entry)
        && entry["hidden"] != true
        && !matches!(entry["phase"].as_str(), Some("compile" | "reboot"))
        && entry["preview"] == offline
        && if offline {
            entry["writable"] == false
        } else {
            entry["writable"] == true || entry["readback"] == true
        }
}

pub fn live_switch<'a>(state: &'a Value, key: &str) -> Option<(&'a Value, bool)> {
    if state["connected"] != true
        || !matches!(state["sdoSource"].as_str(), Some("firmware" | "coe"))
    {
        return None;
    }
    let entry = state["sdoEntries"].as_array()?.iter().find(|item| {
        item["id"] == key
            && item["type"] == "bool"
            && item["preview"] == false
            && item["hidden"] != true
    })?;
    let checked = match if entry["activeValue"].is_null() {
        &entry["value"]
    } else {
        &entry["activeValue"]
    } {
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
        let live = json!({"id":"param.42C0","type":"bool","label":"力矩闭环","writable":true,"preview":false});
        assert!(is_live_entry(&live));
        for id in [0x4440u64, 0x4470, 0x4530, 0x4540] {
            let unused = json!({"parameterId": id, "id": format!("param.{id:04X}"), "writable": true, "preview": false});
            assert!(!visible_sdo_entry(&unused, false));
        }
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
        let coe = json!({
            "connected": true,
            "sdoSource": "coe",
            "sdoEntries": [{"id": "tchl.3C01", "type": "bool", "value": 1, "preview": false, "hidden": false}]
        });
        assert_eq!(live_switch(&coe, "tchl.3C01").map(|(_, b)| b), Some(true));
    }
}

#[test]
fn grouped_sensor_rows_omit_only_the_repeated_device_name() {
    for group in ["编码器", "力矩传感器"] {
        for short in ["型号", "波特率"] {
            assert_eq!(grouped_label(group, &format!("{group}{short}")), short);
            assert_eq!(grouped_label(group, short), short);
        }
    }
    assert_eq!(grouped_label("电机参数", "NTC 型号"), "NTC 型号");
    assert_eq!(grouped_label("编码器", "编码器方向"), "编码器方向");
    assert_eq!(grouped_label("输出轴零位", "标零结果"), "零位");
}
