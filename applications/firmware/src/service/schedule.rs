use super::*;

pub(super) fn build_schedule_view(config: &Value) -> (Vec<Value>, Vec<Value>, Vec<Value>) {
    let hw_periph = &config["instances"]["hw-peripherals"]["parameters"];
    let pwm_hz = hw_periph["pwmHz"].as_f64().unwrap_or(20_000.0);
    let div = hw_periph["currentLoopDivider"]
        .as_f64()
        .unwrap_or(1.0)
        .max(1.0);
    let current_hz = pwm_hz / div;

    let prio_options: Vec<Value> = (1..=15)
        .map(|p| json!({ "value": p, "label": format!("P{p}") }))
        .collect();

    let mut rows = vec![json!({
        "id": "current",
        "name": "FOC 中断",
        "priority": 0,
        "priorityText": "P0",
        "priorityOptions": prio_options,
        "entries": "ADC 采样 → 电流环 → SVPWM",
        "frequencyHz": current_hz,
        "rateText": format_freq_rate_label(current_hz),
        "minHz": 1000.0,
        "maxHz": 100_000.0,
        "readonly": true
    })];
    let mut fields = Vec::new();
    let mut optional_ids = Vec::new();

    if let Some(tasks) = config["design"]["schedule"]["tasks"].as_array() {
        let mut sorted = tasks.clone();
        crate::schedule::sort_tasks(&mut sorted);
        for t in &sorted {
            let tid = t["id"].as_str().unwrap_or("");
            if tid == "current" || t["trigger"].as_str() == Some("current") {
                continue;
            }
            if tid == crate::schedule::SOUND_TASK {
                optional_ids.push(json!("sound"));
            }
            let raw_tname = t["name"].as_str().unwrap_or(tid);
            let tname = if tid == "diagnostics" {
                "故障检测"
            } else {
                raw_tname
            };
            let prio = t["priority"].as_i64().unwrap_or(1).clamp(1, 15);
            let hz = t["frequencyHz"]
                .as_f64()
                .or_else(|| {
                    if tid == "control" {
                        config["instances"]["app-control"]["parameters"]["outerHz"].as_f64()
                    } else {
                        None
                    }
                })
                .unwrap_or(1000.0);
            let chain = match tid {
                "diagnostics" => "过流 / 过欠压 / 过温 / 超速保护检测".to_owned(),
                "control" => "CiA 402 状态机 → 运动控制外环".to_owned(),
                "communication" => "J-Link / 总线报文收发与指令处理".to_owned(),
                "calibration" => "零位与辨识校准状态推进".to_owned(),
                "temperature" => "电机与驱动板 NTC 温度采样及低通滤波".to_owned(),
                "sound" => "电机高频谐波 MIDI 提示音合成".to_owned(),
                _ => t["entries"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .collect::<Vec<_>>()
                            .join(" → ")
                    })
                    .unwrap_or_default(),
            };
            let (min_hz, max_hz) = match tid {
                "temperature" => (1.0, 1000.0),
                "sound" => (100.0, 2000.0),
                _ => (1.0, 50_000.0),
            };
            rows.push(json!({
                "id": tid,
                "name": tname,
                "priority": prio,
                "priorityText": format!("P{prio}"),
                "priorityOptions": prio_options,
                "entries": chain,
                "frequencyHz": hz,
                "rateText": format_freq_rate_label(hz),
                "minHz": min_hz,
                "maxHz": max_hz,
                "readonly": false
            }));

            fields.push(json!({
                "key": format!("task_freq_{tid}"),
                "taskId": tid,
                "label": format!("{tname}频率"),
                "type": "number",
                "unit": "Hz",
                "min": min_hz,
                "max": max_hz,
                "value": hz,
                "op": "set_schedule_task_freq"
            }));
        }
    }

    (rows, fields, optional_ids)
}

pub(super) fn build_fault_views(config: &Value) -> (Vec<Value>, Vec<Value>, Vec<Value>) {
    let catalog_faults = configuration::catalog()["faults"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut selected_kinds = Vec::new();
    let mut rows = Vec::new();
    let mut threshold_cards = Vec::new();

    if let Some(faults) = config["design"]["faults"].as_array() {
        for r in faults {
            let fid = r["id"].as_str().unwrap_or("");
            let kind = r["detection"]["kind"].as_str().unwrap_or("");
            if !kind.is_empty() {
                selected_kinds.push(json!(kind));
            }
            let preset_opt = catalog_faults
                .iter()
                .find(|p| p["id"].as_str() == Some(kind));
            let display_name = preset_opt
                .map(|p| configuration::label(&p["title"]).to_owned())
                .or_else(|| {
                    firmware_policy::FAULTS
                        .iter()
                        .find(|(_, k, _)| *k == kind)
                        .map(|(_, _, t)| (*t).to_owned())
                })
                .unwrap_or_else(|| r["name"].as_str().unwrap_or("保护规则").to_owned());

            let code = r["code"].as_u64().unwrap_or(0x4001);
            let sev_ui = match r["severity"].as_str().unwrap_or("error") {
                "warning" | "info" => "warning",
                _ => "error",
            };
            let act_ui = match r["action"].as_str().unwrap_or("stop") {
                "none" | "report" => "none",
                "brake" => "brake",
                _ => "stop",
            };
            let rec_ui = match r["recovery"].as_str().unwrap_or("command") {
                "automatic" => "automatic",
                "power_cycle" => "power_cycle",
                _ => "command",
            };
            let manual_only = firmware_policy::manual_recovery_required(kind);
            let rec_opts = vec![
                json!({ "value": "command", "label": "手动恢复" }),
                make_prereq_opt(
                    "automatic",
                    "自动恢复",
                    manual_only.then_some("此故障仅支持手动恢复或复位恢复"),
                ),
                json!({ "value": "power_cycle", "label": "复位恢复" }),
            ];

            rows.push(json!({
                "id": fid,
                "kind": kind,
                "code": code,
                "codeHex": format!("0x{code:04X}"),
                "displayName": display_name,
                "severityUi": sev_ui,
                "actionUi": act_ui,
                "recovery": rec_ui,
                "recoveryOptions": rec_opts
            }));

            if let Some(preset) = preset_opt
                && let Some(p_fields) = preset["fields"].as_array()
                && !p_fields.is_empty()
            {
                let mut f_list = Vec::new();
                for pf in p_fields {
                    let fkey = pf["key"].as_str().unwrap_or("");
                    if fkey.is_empty() {
                        continue;
                    }
                    let (clean_min, excl) = sanitize_bound(pf["min"].as_f64());
                    let (clean_max, _) = sanitize_bound(pf["max"].as_f64());
                    let cur_v = r["detection"]
                        .get(fkey)
                        .filter(|v| !v.is_null())
                        .cloned()
                        .or_else(|| pf.get("defaultValue").cloned())
                        .unwrap_or(Value::Null);
                    f_list.push(json!({
                        "key": fkey,
                        "faultId": fid,
                        "label": configuration::label(&pf["label"]),
                        "type": pf["type"].as_str().unwrap_or("number"),
                        "unit": pf["unit"].as_str().unwrap_or(""),
                        "min": clean_min,
                        "exclusiveMin": excl || pf["exclusiveMin"].as_bool() == Some(true),
                        "max": clean_max,
                        "value": cur_v,
                        "op": "set_fault_detection"
                    }));
                }
                if !f_list.is_empty() {
                    threshold_cards.push(json!({
                        "id": fid,
                        "kind": kind,
                        "title": display_name,
                        "fields": f_list
                    }));
                }
            }
        }
    }

    (selected_kinds, rows, threshold_cards)
}
