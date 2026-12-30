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
                "diagnostics" => "故障",
                "communication" => "通信",
                "control" => "控制环",
                "calibration" => "校准",
                "temperature" => "温度采样",
                "sound" => "电机发声",
                _ if !name.is_empty() && !name.starts_with("$i18n:") => name,
                _ => tid,
            };
            let prio = t["priority"].as_i64().unwrap_or(1).clamp(1, 15);
            let hz = t["frequencyHz"].as_f64().unwrap_or(1000.0);
            let chain = match tid {
                "diagnostics" => "过流 / 过欠压 / 过温 / 超速检测".to_owned(),
                "control" => "CiA 402 状态机 → 运动控制外环".to_owned(),
                "communication" => "J-Link / 总线报文收发与指令处理".to_owned(),
                "calibration" => "零位与辨识校准状态推进".to_owned(),
                "temperature" => "电机与驱动板 NTC 温度采样及低通滤波".to_owned(),
                "sound" => "电机高频谐波发声合成".to_owned(),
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
    let mut tasks: Vec<_> = ["control", "communication", "calibration"]
        .into_iter()
        .map(|id| json!({"id":id,"name":"$i18n:reference.example.design.schedule.tasks.1.name"}))
        .collect();
    tasks.push(json!({"id":"custom","name":"自定义任务"}));
    let config = json!({"design":{"schedule":{"tasks":tasks}}});
    let (rows, fields, _) = build_schedule_view(&config);
    for expected in ["控制环", "通信", "校准", "自定义任务"] {
        assert!(rows.iter().any(|row| row["name"] == expected));
        assert!(
            fields
                .iter()
                .any(|field| field["label"] == format!("{expected}频率"))
        );
    }
}

fn round_display(value: f64) -> f64 {
    (value * 10_000.0).round() / 10_000.0
}

fn phase_current_adc_scale_min(config: &Value) -> Option<f64> {
    let hw_periph = &config["instances"]["hw-peripherals"]["parameters"];
    let adc_ref = hw_periph["adcReferenceV"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.0)?;
    let mut scales = Vec::new();
    for res in hw_periph["resources"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| {
            r["kind"].as_str() == Some("adc") && r["preset"].as_str() == Some("phase-current")
        })
    {
        if let Some(gain) = res["settings"]["currentGain"]
            .as_f64()
            .filter(|v| v.is_finite() && *v > 0.0)
        {
            scales.push(adc_ref / gain);
        }
    }
    (scales.len() == 3)
        .then(|| scales.into_iter().fold(f64::INFINITY, f64::min))
        .filter(|v| v.is_finite() && *v > 0.0)
}

fn effective_phase_current_limit(
    config: &Value,
    offset_tol_pct: f64,
    adc_rail_pct: f64,
) -> Option<(f64, bool)> {
    let act = crate::model::active_equipment(config, "actuators");
    let drv = crate::model::active_equipment(config, "drivers");
    let motor_max = act["motor"]["maxCurrentA"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.0);
    let driver_max = drv["maxCurrentA"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.0);
    let headroom = 0.5 - (offset_tol_pct + adc_rail_pct) * 0.01;
    let adc_max = (headroom > 0.0)
        .then(|| phase_current_adc_scale_min(config).map(|s| s * headroom))
        .flatten();
    let hw_min = match (motor_max, driver_max) {
        (Some(m), Some(d)) => Some(m.min(d)),
        (Some(m), None) => Some(m),
        (None, Some(d)) => Some(d),
        (None, None) => None,
    };
    match (hw_min, adc_max) {
        (Some(hw), Some(adc)) => Some((hw.min(adc), adc < hw)),
        (Some(hw), None) => Some((hw, false)),
        (None, Some(adc)) => Some((adc, true)),
        (None, None) => None,
    }
}

fn phase_current_trip_limit(
    config: &Value,
    effective_limit: f64,
    adc_rail_pct: f64,
) -> (f64, bool) {
    let desired = effective_limit * 1.25;
    let rail_headroom = (0.5 - adc_rail_pct * 0.01).max(0.0);
    let adc_ceiling = (rail_headroom > 0.0)
        .then(|| phase_current_adc_scale_min(config).map(|s| s * rail_headroom))
        .flatten();
    match adc_ceiling {
        Some(adc) if adc < desired => (adc.max(effective_limit), true),
        _ => (desired, false),
    }
}

fn readonly_fault_field(
    fid: &str,
    key: &str,
    label: &str,
    ty: &str,
    unit: &str,
    value: Value,
    range_text: &str,
) -> Value {
    json!({
        "key": key,
        "faultId": fid,
        "label": label,
        "type": ty,
        "unit": unit,
        "value": value,
        "disabled": true,
        "readonly": true,
        "rangeText": range_text
    })
}

fn readonly_fault_fields(config: &Value, fid: &str, kind: &str, rule: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    let offset_tol_pct =
        config["instances"]["app-fault"]["parameters"]["adcOffsetTolerancePercent"]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(2.5);
    let adc_rail_pct = config["firmwarePolicy"]["adcRailPercent"]
        .as_f64()
        .filter(|v| v.is_finite() && *v >= 0.0)
        .unwrap_or(0.2);

    match kind {
        "phase_current" => {
            if let Some((limit, adc_limited)) =
                effective_phase_current_limit(config, offset_tol_pct, adc_rail_pct)
            {
                let (trip, trip_adc_limited) =
                    phase_current_trip_limit(config, limit, adc_rail_pct);
                out.push(readonly_fault_field(
                    fid,
                    "effectiveMaxCurrentA",
                    "峰值相电流",
                    "number",
                    "A",
                    json!(round_display(limit)),
                    if adc_limited {
                        "min(电机峰值相电流, 驱动板峰值相电流, ADC 量程)"
                    } else {
                        "min(电机峰值相电流, 驱动板峰值相电流)"
                    },
                ));
                out.push(readonly_fault_field(
                    fid,
                    "phaseOvercurrentTripA",
                    "过流保护阈值",
                    "number",
                    "A",
                    json!(round_display(trip)),
                    if trip_adc_limited {
                        "min(1.25 × 峰值相电流, ADC 线性上限)"
                    } else {
                        "1.25 × 峰值相电流"
                    },
                ));
            }
        }
        "phase_current_offset" => {
            if let Some(scale) = phase_current_adc_scale_min(config) {
                out.push(readonly_fault_field(
                    fid,
                    "offsetLimitA",
                    "零偏电流上限",
                    "number",
                    "A",
                    json!(round_display(scale * offset_tol_pct * 0.01)),
                    "ADC 满量程 × 零偏容差",
                ));
            }
        }
        "gw_overtemperature" => {
            out.push(readonly_fault_field(
                fid,
                "encoderOvertemperatureC",
                "编码器过温阈值",
                "number",
                "°C",
                json!(125.0),
                "编码器固定",
            ));
        }
        "numeric" => {
            let mod_p = &config["instances"]["algo-modulation"]["parameters"];
            if let Some(d_min) = mod_p["dutyMin"]
                .as_f64()
                .filter(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0)
            {
                let effective_min = crate::generator::stm32_board::minimum_duty(config, d_min);
                out.push(readonly_fault_field(
                    fid,
                    "dutyMin",
                    "最小占空比",
                    "number",
                    "",
                    json!(round_display(effective_min)),
                    "调制器参数",
                ));
            }
            if let Some(d_max) = mod_p["dutyMax"]
                .as_f64()
                .filter(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0)
            {
                out.push(readonly_fault_field(
                    fid,
                    "dutyMax",
                    "最大占空比",
                    "number",
                    "",
                    json!(round_display(d_max)),
                    "调制器参数",
                ));
            }
        }
        "timing" => {
            let period_us = crate::control_timing::period_us(config).unwrap_or(50.0);
            let margin = rule["detection"]["marginPercent"]
                .as_f64()
                .filter(|v| v.is_finite() && (0.0..100.0).contains(v))
                .unwrap_or(20.0);
            let foc_budget = crate::control_timing::foc_budget_us(config, period_us)
                .ok()
                .flatten()
                .map(f64::from)
                .unwrap_or_else(|| round_display(period_us * (100.0 - margin) * 0.01));
            let interval_pct =
                config["instances"]["app-fault"]["parameters"]["controlIrqIntervalLimitPercent"]
                    .as_f64()
                    .filter(|v| v.is_finite() && *v >= 100.0)
                    .unwrap_or(150.0);
            let interval_limit = crate::control_timing::resolve(config, period_us)
                .ok()
                .map(|limits| f64::from(limits.interval_us))
                .unwrap_or_else(|| round_display(period_us * interval_pct * 0.01));
            out.push(readonly_fault_field(
                fid,
                "focBudgetUs",
                "FOC 中断耗时上限",
                "number",
                "μs",
                json!(foc_budget),
                "FOC 周期 × (100% - 裕量)",
            ));
            out.push(readonly_fault_field(
                fid,
                "controlIntervalLimitUs",
                "FOC 中断间隔上限",
                "number",
                "μs",
                json!(interval_limit),
                "FOC 周期 × 最大间隔",
            ));
        }
        "stall" => {
            let act = crate::model::active_equipment(config, "actuators");
            match crate::actuator::stall_curve(act) {
                Ok(points) if !points.is_empty() => {
                    let first = points[0];
                    let last = points[points.len() - 1];
                    out.push(readonly_fault_field(
                        fid,
                        "stallStartCurrentA",
                        "起始堵转电流",
                        "number",
                        "A",
                        json!(round_display(f64::from(first.current_a))),
                        "执行器 · 堵转数据最小值",
                    ));
                    out.push(readonly_fault_field(
                        fid,
                        "stallPeakCurrentA",
                        "最大堵转电流",
                        "number",
                        "A",
                        json!(round_display(f64::from(last.current_a))),
                        "执行器 · 堵转数据最大值",
                    ));
                    out.push(readonly_fault_field(
                        fid,
                        "stallMinDurationS",
                        "最短允许时间",
                        "number",
                        "s",
                        json!(round_display(f64::from(last.duration_s))),
                        "执行器 · 堵转数据",
                    ));
                }
                _ => {
                    out.push(readonly_fault_field(
                        fid,
                        "stallCurveStatus",
                        "堵转数据",
                        "text",
                        "",
                        json!("未配置(在执行器页填写)"),
                        "执行器 · 堵转数据",
                    ));
                }
            }
        }
        "calibration_0603" => {
            let cal_p = &config["instances"]["algo-calibration"]["parameters"];
            let drv = crate::model::active_equipment(config, "drivers");
            let act = crate::actuator::selected(config);
            let mut rated = f64::INFINITY;
            for candidate in [
                drv["ratedCurrentA"].as_f64(),
                act["motor"]["ratedCurrentA"].as_f64(),
            ] {
                if let Some(v) = candidate.filter(|v| v.is_finite() && *v > 0.0) {
                    rated = rated.min(v);
                }
            }
            if let Some((lim, _)) =
                effective_phase_current_limit(config, offset_tol_pct, adc_rail_pct)
            {
                rated = rated.min(lim);
            }
            if rated.is_finite() && rated > 0.0 {
                out.push(readonly_fault_field(
                    fid,
                    "frictionCurrentLimitA",
                    "辨识相电流上限",
                    "number",
                    "A",
                    json!(round_display(rated)),
                    "min(额定相电流, 峰值相电流)",
                ));
            }
            if let Some(velocity) = cal_p["frictionVelocityRadS"]
                .as_f64()
                .filter(|v| v.is_finite() && *v > 0.0)
            {
                let factor = rule["detection"]["frictionVelocityFactor"]
                    .as_f64()
                    .filter(|v| v.is_finite() && *v >= 1.0)
                    .unwrap_or(1.5);
                let margin = rule["detection"]["frictionVelocityMargin"]
                    .as_f64()
                    .filter(|v| v.is_finite() && *v >= 0.0)
                    .unwrap_or(0.02);
                out.push(readonly_fault_field(
                    fid,
                    "frictionVelocityLimitRadS",
                    "辨识速度上限",
                    "number",
                    "rad/s",
                    json!(round_display(velocity * factor + margin)),
                    "辨识速度 × 倍数 + 裕量",
                ));
            }
        }
        "calibration_060b" => {
            out.push(readonly_fault_field(
                fid,
                "frictionVelocityLevels",
                "所需速度档位",
                "integer",
                "档",
                json!(9),
                "固件固定",
            ));
        }
        "calibration_050f" => {
            let cal_p = &config["instances"]["algo-calibration"]["parameters"];
            if let Some(velocity) = cal_p["harmonicReducerTorqueRippleVelocityRadS"]
                .as_f64()
                .filter(|v| v.is_finite() && *v > 0.0)
            {
                let factor = rule["detection"]["harmonicReducerTorqueRippleMaxFactor"]
                    .as_f64()
                    .filter(|v| v.is_finite() && *v >= 1.0)
                    .unwrap_or(2.5);
                let min_lim = rule["detection"]["harmonicReducerTorqueRippleMinLimit"]
                    .as_f64()
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .unwrap_or(0.2);
                out.push(readonly_fault_field(
                    fid,
                    "harmonicReducerTorqueRippleVelocityLimitRadS",
                    "辨识速度上限",
                    "number",
                    "rad/s",
                    json!(round_display((velocity * factor).max(min_lim))),
                    "max(辨识速度 × 倍数, 下限)",
                ));
            }
        }
        _ => {}
    }
    out
}

pub(super) fn build_fault_views(
    config: &Value,
    options: &Value,
) -> (Vec<Value>, Vec<Value>, Vec<Value>) {
    let cat = configuration::catalog();
    let catalog_faults = configuration::items(&cat["faults"]);
    let slots = deployment::fault_codes::fault_word_slots(config);
    let mut selected_kinds = Vec::new();
    let mut rows = Vec::new();
    let mut threshold_cards = Vec::new();

    if let Some(faults) = config["design"]["faults"].as_array() {
        let options = options.as_array().map(Vec::as_slice).unwrap_or_default();
        let mut ordered: Vec<_> = faults.iter().collect();
        ordered.sort_by_key(|rule| {
            options
                .iter()
                .position(|o| o["value"] == rule["detection"]["kind"])
                .unwrap_or(usize::MAX)
        });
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
            let display_name = opt
                .and_then(|o| o["label"].as_str())
                .map(str::to_owned)
                .or_else(|| preset_opt.map(|p| configuration::label(&p["title"]).to_owned()))
                .or_else(|| {
                    firmware_policy::FAULTS
                        .iter()
                        .find(|(_, k, _)| *k == kind)
                        .map(|(_, _, t)| (*t).to_owned())
                })
                .unwrap_or_else(|| r["name"].as_str().unwrap_or("保护规则").to_owned());

            let reason = crate::deployment::calibration_faults::reason(kind);
            let code = deployment::fault_codes::default_code(kind)
                .map(u64::from)
                .unwrap_or(0x2001);
            let (word_index, bit_index) = deployment::fault_codes::canonical_index(kind)
                .map(|idx| {
                    let s = slots[idx];
                    (Some((s / 32) as u8), Some((s % 32) as u8))
                })
                .unwrap_or((None, None));
            let bit_label = match (word_index, bit_index) {
                (Some(w), Some(b)) => format!(
                    "{} · bit{b}",
                    rt_shared::drive_error::FAULT_WORD_TITLES[usize::from(w)]
                ),
                _ => "—".to_owned(),
            };
            let explanation = match kind {
                "phase_current" => {
                    "相电流超过过流保护阈值 (1.25 倍峰值相电流, 且不超过 ADC 线性上限)"
                }
                "phase_current_offset" => "静态零偏偏离 ADC 中点超过设定的满量程百分比",
                "adc" => "相电流采样进入 ADC 上下量程边界或采样无效",
                "timing" => {
                    "整次 FOC 中断耗时超过设定裕量上限, 或相邻 FOC 中断间隔超限, 控制与通信数据过期"
                }
                "gw_overvelocity" => "编码器上报电机超速 (状态帧 0x3B)",
                "gw_airgap" => "编码器上报电机轴安装气隙过近或过远 (状态帧 0x3B)",
                "gw_overtemperature" => "编码器温度超过 125 °C (状态帧 0x3B)",
                _ => match reason {
                    Some(r) if (0x040e..=0x0412).contains(&r.code) => {
                        firmware_policy::fault_description(kind)
                    }
                    Some(r) => crate::deployment::calibration_faults::explanation(r),
                    None => firmware_policy::fault_description(kind),
                },
            };
            let explanation = if explanation.is_empty() {
                r["description"].as_str().unwrap_or("—")
            } else {
                explanation
            };
            let explanation = explanation
                .split(". ")
                .next()
                .unwrap_or_default()
                .trim_end_matches('.')
                .split(", 立即执行")
                .next()
                .unwrap_or_default();
            let act_ui = match r["action"].as_str().unwrap_or("stop") {
                "none" => "none",
                "warning" => "warning",
                "brake" => "brake",
                _ => "stop",
            };
            let rec_ui = match r["recovery"].as_str().unwrap_or("command") {
                "automatic" => "automatic",
                "power_cycle" => "power_cycle",
                _ => "command",
            };
            let manual_only = firmware_policy::manual_recovery_required(kind);
            let mut automatic = make_prereq_opt(
                "automatic",
                "自动",
                manual_only.then_some("此故障仅支持手动恢复或复位恢复"),
            );
            if !manual_only {
                automatic["note"] = json!("自动恢复");
            }
            let rec_opts = vec![
                json!({ "value": "command", "label": "手动", "note": "手动恢复" }),
                automatic,
                json!({ "value": "power_cycle", "label": "复位", "note": "复位恢复" }),
            ];

            let group = opt.and_then(|o| o["group"].as_str()).unwrap_or("其他");
            rows.push(json!({
                "group": group,
                "subgroup": crate::deployment::calibration_faults::subgroup(kind),
                "childGroup": crate::deployment::calibration_faults::child_group(kind),
                "reason": explanation,
                "id": fid,
                "kind": kind,
                "code": code,
                "codeHex": format!("0x{code:04X}"),
                "wordIndex": word_index,
                "bitIndex": bit_index,
                "bitLabel": bit_label,
                "displayName": display_name,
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
            f_list.extend(readonly_fault_fields(config, fid, kind, r));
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

pub(super) fn build_fault_word_rows(config: &Value) -> (Vec<Value>, bool) {
    let slots = deployment::fault_codes::fault_word_slots(config);
    let customized = !deployment::fault_codes::is_default_fault_word(&slots);
    let word_options: Vec<Value> = rt_shared::drive_error::FAULT_WORD_TITLES
        .iter()
        .enumerate()
        .map(|(w, title)| json!({ "value": w, "label": format!("字 {w} · {title}") }))
        .collect();
    let bit_options: Vec<Value> = (0u8..32)
        .map(|b| json!({ "value": b, "label": format!("bit{b}") }))
        .collect();
    let active_kinds: std::collections::BTreeSet<&str> = config["design"]["faults"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| f["detection"]["kind"].as_str())
        .filter(|kind| crate::deployment::calibration_faults::applicable(config, kind))
        .collect();

    let mut entries: Vec<(usize, Value)> = deployment::fault_codes::CANONICAL_FAULTS
        .iter()
        .map(|cf| {
            let slot = slots[cf.index];
            let word = slot / 32;
            let bit = slot % 32;
            let mask = 1u32 << bit;
            let word_title = rt_shared::drive_error::FAULT_WORD_TITLES[word];
            let enabled = active_kinds.contains(cf.kind.as_str());
            let status_text = if enabled { "已启用" } else { "未启用" };
            (
                slot,
                json!({
                    "id": cf.kind,
                    "kind": cf.kind,
                    "slot": slot,
                    "wordIndex": word,
                    "wordLabel": format!("字 {word} · {word_title}"),
                    "bitIndex": bit,
                    "bitLabel": format!("bit{bit}"),
                    "maskHex": format!("0x{mask:08X}"),
                    "category": cf.category,
                    "subgroup": crate::deployment::calibration_faults::subgroup(&cf.kind),
                    "displayName": cf.title,
                    "codesText": format!("0x{:04X}", cf.code),
                    "enabled": enabled,
                    "statusText": status_text,
                    "wordOptions": word_options,
                    "bitOptions": bit_options
                }),
            )
        })
        .collect();
    entries.sort_by_key(|(slot, _)| *slot);
    let rows = entries.into_iter().map(|(_, row)| row).collect();
    (rows, customized)
}
