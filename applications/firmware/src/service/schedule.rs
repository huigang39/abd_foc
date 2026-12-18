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
            let name = t["name"].as_str().unwrap_or_default().trim();
            let tname = match tid {
                "diagnostics" => "故障检测",
                _ if !name.is_empty() && !name.starts_with("$i18n:") => name,
                "control" => "运动控制",
                "communication" => "通信",
                "calibration" => "校准",
                "temperature" => "温度采样",
                "sound" => "提示音",
                _ => tid,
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

#[test]
fn scheduler_resolves_template_names_without_editing_the_project() {
    let mut tasks: Vec<_> = ["control", "communication", "calibration"].into_iter()
        .map(|id| json!({"id":id,"name":"$i18n:reference.example.design.schedule.tasks.1.name"}))
        .collect();
    tasks.push(json!({"id":"custom","name":"自定义任务"}));
    let config = json!({"design":{"schedule":{"tasks":tasks}}});
    let (rows, fields, _) = build_schedule_view(&config);
    for expected in ["运动控制", "通信", "校准", "自定义任务"] {
        assert!(rows.iter().any(|row| row["name"] == expected));
        assert!(fields.iter().any(|field| field["label"] == format!("{expected}频率")));
    }
}

pub(super) fn build_fault_views(config: &Value, options: &Value) -> (Vec<Value>, Vec<Value>, Vec<Value>) {
    let catalog_faults = configuration::catalog()["faults"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut selected_kinds = Vec::new();
    let mut rows = Vec::new();
    let mut threshold_cards = Vec::new();

    if let Some(faults) = config["design"]["faults"].as_array() {
        let options = options.as_array().map(Vec::as_slice).unwrap_or_default();
        let mut ordered: Vec<_> = faults.iter().collect();
        ordered.sort_by_key(|rule| options.iter()
            .position(|o| o["value"] == rule["detection"]["kind"])
            .unwrap_or(usize::MAX));
        for r in ordered {
            let fid = r["id"].as_str().unwrap_or("");
            let kind = r["detection"]["kind"].as_str().unwrap_or("");
            if !crate::deployment::calibration_faults::applicable(config, kind) {
                continue;
            }
            if !kind.is_empty() {
                selected_kinds.push(json!(kind));
            }
            let preset_opt = catalog_faults
                .iter()
                .find(|p| p["id"].as_str() == Some(kind));
            let opt = options.iter().find(|o| o["value"] == kind);
            let display_name = opt.and_then(|o| o["label"].as_str()).map(str::to_owned).or_else(|| preset_opt
                .map(|p| configuration::label(&p["title"]).to_owned()))
                .or_else(|| {
                    firmware_policy::FAULTS
                        .iter()
                        .find(|(_, k, _)| *k == kind)
                        .map(|(_, _, t)| (*t).to_owned())
                })
                .unwrap_or_else(|| r["name"].as_str().unwrap_or("保护规则").to_owned());

            let reason = crate::deployment::calibration_faults::reason(kind);
            let code = r["code"].as_u64().unwrap_or(0x4001);
            let explanation = match kind {
                "phase_current" => "相电流超过电机峰值、驱动板峰值和 ADC 可测电流三者中的最小值",
                "phase_current_offset" => "静态零偏偏离 ADC 中点超过设定的满量程百分比",
                "adc" => "相电流采样进入 ADC 上下量程边界或采样无效",
                "timing" => "相邻控制中断间隔超限，或控制所需的反馈、指令或通信数据过期",
                "foc_interrupt_timeout" => "单次 FOC 中断执行耗时超过设定预算",
                "gw_overspeed" => "编码器上报电机超速（状态帧 0x3B）",
                "gw_airgap" => "编码器上报电机轴安装气隙过近或过远（状态帧 0x3B）",
                "gw_overtemperature" => "编码器温度超过 125 °C（状态帧 0x3B）",
                _ => match reason {
                    Some(r) if (0xc001..=0xc005).contains(&r.code) => firmware_policy::fault_description(kind),
                    Some(r) => crate::deployment::calibration_faults::explanation(r),
                    None => firmware_policy::fault_description(kind),
                },
            };
            let explanation = if explanation.is_empty() {
                r["description"].as_str().unwrap_or("—")
            } else { explanation };
            let explanation = explanation
                .split('。')
                .next()
                .unwrap_or_default()
                .split(". ")
                .next()
                .unwrap_or_default()
                .split("，立即执行")
                .next()
                .unwrap_or_default()
                .split(", 立即执行")
                .next()
                .unwrap_or_default()
                .replace(", ", "，");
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

            let group = opt
                .and_then(|o| o["group"].as_str()).unwrap_or("其他");
            rows.push(json!({
                "group": group,
                "subgroup": crate::deployment::calibration_faults::subgroup(kind),
                "reason": explanation,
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

            let mut f_list = Vec::new();
            if let Some(preset) = preset_opt
                && let Some(p_fields) = preset["fields"].as_array()
                && !p_fields.is_empty()
            {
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
            }
            f_list.extend(crate::deployment::fault_limits::cards(config, r));
            if !f_list.is_empty() {
                rows.last_mut().unwrap()["thresholdTitle"] = json!(display_name);
                threshold_cards.push(json!({
                    "id": fid, "kind": kind, "title": display_name, "fields": f_list
                }));
            }
        }
    }

    (selected_kinds, rows, threshold_cards)
}
