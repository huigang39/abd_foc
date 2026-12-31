use serde_json::Value;

pub const TEMPORARY_READBACK: &str = "已写入 RAM, 尚未保存至 Flash";

pub fn grouped_label<'a>(group: &str, label: &'a str) -> &'a str {
    if group == "输出轴零位" && label == "标零结果" {
        return "零位";
    }
    match label.strip_prefix(group).map(str::trim_start) {
        Some(short @ ("型号" | "波特率")) => short,
        _ => label,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SdoAction {
    Read,
    Write,
    Save,
    Reset,
}

impl SdoAction {
    pub fn send(self, ctx: &super::StudioCtx, params: Value) {
        match self {
            Self::Read => ctx.call_rtlink("sdo.read", params, Some("SDO 已读取")),
            Self::Write => {
                if params.get("key").is_some_and(Value::is_string) {
                    ctx.call_rtlink("sdo.write", params, Some("SDO 已写入 RAM"));
                } else {
                    ctx.flush_sdo_drafts_to_ram(false, params);
                }
            }
            Self::Save => {
                if ctx.sdo_drafts.with_untracked(|m| m.is_empty()) {
                    ctx.call_rtlink("sdo.save", params, Some("SDO 已保存至 Flash"));
                } else {
                    ctx.flush_sdo_drafts_to_ram(true, params);
                }
            }
            Self::Reset => ctx.call_rtlink("sdo.restore", params, Some("SDO 默认值已写入 RAM")),
        }
    }
}

fn parse_curve_points(value: &Value) -> Option<Vec<[f32; 2]>> {
    let arr = value.as_array()?;
    let mut out = Vec::with_capacity(arr.len());
    for pt in arr {
        let (x, y) = if let Some(pair) = pt.as_array() {
            (pair.first()?.as_f64()?, pair.get(1)?.as_f64()?)
        } else {
            (
                pt.get("currentA")?.as_f64()?,
                pt.get("torqueNm")
                    .or_else(|| pt.get("durationS"))?
                    .as_f64()?,
            )
        };
        let (xf, yf) = (x as f32, y as f32);
        if !xf.is_finite() || !yf.is_finite() {
            return None;
        }
        out.push([xf, yf]);
    }
    Some(out)
}

fn as_sdo_num(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_bool().map(|flag| f64::from(u8::from(flag))))
        .filter(|n| n.is_finite())
}

pub fn entry_matches_draft(entry: &Value, draft: &Value) -> bool {
    if entry["type"] == "curve" {
        let Some(dev_pts) = parse_curve_points(&entry["points"]) else {
            return false;
        };
        let Some(draft_pts) = parse_curve_points(draft) else {
            return false;
        };
        return dev_pts.len() == draft_pts.len()
            && dev_pts.iter().zip(&draft_pts).all(|(a, b)| {
                a[0].to_bits() == b[0].to_bits() && a[1].to_bits() == b[1].to_bits()
            });
    }
    if let Some((a, b)) = as_sdo_num(&entry["value"]).zip(as_sdo_num(draft)) {
        if entry["integer"] == true
            || matches!(
                entry["type"].as_str(),
                Some("bool" | "i8" | "u8" | "i16" | "u16" | "i32" | "u32")
            )
        {
            return (a - a.round()).abs() < 1e-9
                && (b - b.round()).abs() < 1e-9
                && (a.round() as i64) == (b.round() as i64);
        }
        return (a as f32) == (b as f32);
    }
    &entry["value"] == draft
}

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
    if state["connected"] != true
        || !matches!(
            state["sdoSource"].as_str(),
            Some("firmware" | "coe" | "device")
        )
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
        let live = json!({"id":"sdo.4202","type":"bool","label":"力矩闭环","writable":true,"preview":false});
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
        let coe = json!({
            "connected": true,
            "sdoSource": "coe",
            "sdoEntries": [{"id": "tchl.3C01", "type": "bool", "value": 1, "preview": false, "hidden": false}]
        });
        assert_eq!(live_switch(&coe, "tchl.3C01").map(|(_, b)| b), Some(true));
        let device = json!({
            "connected": true,
            "sdoSource": "device",
            "sdoEntries": [{"id": "serial.ld.continuous_upload", "type": "bool", "value": 1, "preview": false, "hidden": false}]
        });
        assert_eq!(
            live_switch(&device, "serial.ld.continuous_upload").map(|(_, b)| b),
            Some(true)
        );
    }

    #[test]
    fn sdo_drafts_stage_modified_values_and_prune_when_device_ram_catches_up() {
        use nsh_core::{ApproxTextEngine, Core, element::Root, prelude::*};

        #[component]
        fn DraftTestFixture(_props: (), _cx: Scope<NoEvent>) -> impl IntoElement {
            let ctx = crate::ui::state::StudioCtx::new_headless(json!({}), false);
            let float_entry = json!({
                "id": "sdo.4402",
                "type": "f32",
                "writable": true,
                "preview": false,
                "value": 2.0
            });
            let int_entry = json!({
                "id": "sdo.1101",
                "type": "f32",
                "integer": true,
                "writable": true,
                "preview": false,
                "value": 10.0
            });
            let curve_entry = json!({
                "id": "sdo.1501",
                "type": "curve",
                "writable": true,
                "preview": false,
                "points": [[1.0, 2.5], [2.0, 5.0]]
            });

            assert!(entry_matches_draft(&float_entry, &json!(2.0)));
            assert!(!entry_matches_draft(&float_entry, &json!(2.5)));
            assert!(entry_matches_draft(&int_entry, &json!(10)));
            assert!(!entry_matches_draft(&int_entry, &json!(12)));
            assert!(entry_matches_draft(
                &curve_entry,
                &json!([[1.0, 2.5], [2.0, 5.0]])
            ));
            assert!(!entry_matches_draft(
                &curve_entry,
                &json!([[1.0, 2.5], [2.0, 5.5]])
            ));

            ctx.set_sdo_draft(&float_entry, Some(json!(2.5)));
            ctx.set_sdo_draft(&int_entry, Some(json!(10)));
            assert_eq!(ctx.sdo_drafts.with_untracked(|m| m.len()), 1);
            assert_eq!(
                ctx.sdo_drafts
                    .with_untracked(|m| m.get("sdo.4402").cloned()),
                Some(json!(2.5))
            );

            ctx.set_sdo_draft(&float_entry, Some(json!(2.0)));
            assert!(ctx.sdo_drafts.with_untracked(|m| m.is_empty()));

            ctx.set_sdo_draft(&float_entry, Some(json!(3.25)));
            ctx.set_sdo_draft(&int_entry, Some(json!(12)));
            ctx.apply_rtlink_payload(
                json!({
                    "connected": true,
                    "deviceSessionId": 7,
                    "sdoSource": "firmware",
                    "sdoEntries": [
                        {"id": "sdo.4402", "type": "f32", "writable": true, "preview": false, "value": 3.25, "modified": true},
                        {"id": "sdo.1101", "type": "f32", "integer": true, "writable": true, "preview": false, "value": 10.0, "modified": false}
                    ]
                }),
                None,
            );
            assert_eq!(ctx.sdo_drafts.with_untracked(|m| m.len()), 1);
            assert_eq!(
                ctx.sdo_drafts
                    .with_untracked(|m| m.get("sdo.1101").cloned()),
                Some(json!(12))
            );

            let prev_rev = ctx.sdo_draft_reset_rev.get_untracked();
            ctx.apply_rtlink_payload(
                json!({
                    "connected": true,
                    "deviceSessionId": 8,
                    "sdoSource": "firmware",
                    "sdoEntries": []
                }),
                None,
            );
            assert!(ctx.sdo_drafts.with_untracked(|m| m.is_empty()));
            assert_ne!(ctx.sdo_draft_reset_rev.get_untracked(), prev_rev);
            view()
        }

        let mut core = Core::new(ApproxTextEngine, Size::new(px(100.0), px(100.0)));
        core.mount_root(&Root::new::<DraftTestFixture>(|| ()));
        let _ = core.commit();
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
