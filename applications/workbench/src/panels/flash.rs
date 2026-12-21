use super::*;
use actuator_model::status::StorageUsage;
use rtstudio_ui::widgets::render_proportion_bar;
use serde::Deserialize;

pub(super) fn live_storage(link: &Value) -> &Value {
    let diagnostics = &link["diagnostics"];
    if link["connected"] == true && diagnostics["stale"] == false {
        &diagnostics["sample"]["storage"]
    } else {
        &Value::Null
    }
}

pub(super) fn apply_usage(plan: &mut Value, storage: &Value) {
    if plan["valid"] != true || !storage.is_object() {
        return;
    }
    let Some(segments) = plan["segments"].as_array_mut() else {
        return;
    };
    let mut readonly_names = Vec::new();
    for segment in segments {
        if segment["isFirmware"] != false || segment["conflict"] == true {
            continue;
        }
        let Some(region) = segment["region"].as_str().filter(|id| !id.is_empty()) else {
            continue;
        };
        let Ok(usage) = StorageUsage::deserialize(&storage[region]) else {
            continue;
        };
        if usage.address != segment["address"]
            || usage.capacity_bytes != segment["capacityBytes"]
            || usage.capacity_bytes == 0
            || usage.written_bytes > usage.capacity_bytes
        {
            continue;
        }
        let label = usage.readonly.then(|| {
            segment["label"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(region)
                .to_owned()
        });
        segment["usedKib"] = json!(f64::from(usage.written_bytes) / 1024.);
        segment["status"] = json!(if usage.readonly {
            "只读保护"
        } else {
            "设备实测"
        });
        segment["meterRow"] = json!(1);
        if let Some(label) = label {
            readonly_names.push(label);
        }
    }
    if !readonly_names.is_empty() {
        let warning = format!(
            "{}存在不兼容数据, 已只读保护, 请先在\"备份\"面板擦除后再使用",
            readonly_names.join(", ")
        );
        let existing = plan["notice"].as_str().unwrap_or_default().trim();
        plan["notice"] = json!(if existing.is_empty() {
            warning
        } else {
            format!("{existing} · {warning}")
        });
    }
}

pub(super) fn render(ctx: &StudioCtx, _: &Value) -> AnyElement {
    let link = ctx.link_fast;
    let code = ctx.code_state;
    let storage = computed(move || live_storage(&link.get()).clone());
    dynamic(move || {
        let mut plan = code.get()["flashPlan"].clone();
        apply_usage(&mut plan, &storage.get());
        render_proportion_bar(&plan)
    })
    .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flash_plan_shows_only_current_readings_for_matching_partitions() {
        let plan = json!({"valid":true, "segments":[
            {"region":"hw","isFirmware":true,"usedKib":137.4},
            {"region":"parameters","address":4096,"capacityBytes":4096,"isFirmware":false},
            {"region":"motion-calibration","address":8192,"capacityBytes":4096,"isFirmware":false},
            {"region":"fault-records","address":12288,"capacityBytes":4096,"isFirmware":false},
            {"region":"","address":0,"capacityBytes":4096,"isFirmware":false}
        ]});
        let mut link = json!({"connected":true,"diagnostics":{"stale":false,"sample":{"storage":{
            "parameters":{"address":4096,"capacityBytes":4096,"writtenBytes":800},
            "motion-calibration":{"address":8192,"capacityBytes":4096,"writtenBytes":0},
            "fault-records":{"address":12288,"capacityBytes":4096,"writtenBytes":4096}
        }}}});
        let project = |state: &Value| {
            let mut next = plan.clone();
            apply_usage(&mut next, live_storage(state));
            next
        };
        let result = project(&link);
        let regions = &result["segments"];
        assert_eq!(regions[0], plan["segments"][0]);
        assert_eq!(regions[1]["usedKib"], 0.78125);
        assert_eq!(regions[2]["usedKib"], 0.0);
        assert_eq!(regions[3]["usedKib"], 4.0);
        assert_eq!(regions[4], plan["segments"][4]);
        link["diagnostics"]["stale"] = json!(true);
        assert_eq!(project(&link), plan);
        link["diagnostics"]["stale"] = json!(false);
        link["connected"] = json!(false);
        assert_eq!(project(&link), plan);
        link["connected"] = json!(true);
        let storage = &mut link["diagnostics"]["sample"]["storage"];
        storage["parameters"]["address"] = json!(8192);
        storage["motion-calibration"]["capacityBytes"] = json!(8192);
        storage["fault-records"]["writtenBytes"] = json!(4097);
        assert_eq!(project(&link), plan);

        let ro_link = json!({"connected":true,"diagnostics":{"stale":false,"sample":{"storage":{
            "motion-calibration":{"address":8192,"capacityBytes":4096,"writtenBytes":3800,"readonly":true}
        }}}});
        let ro_plan = project(&ro_link);
        assert_eq!(ro_plan["segments"][2]["status"], "只读保护");
        assert!(
            ro_plan["notice"]
                .as_str()
                .is_some_and(|n| n.contains("只读保护"))
        );
    }
}
