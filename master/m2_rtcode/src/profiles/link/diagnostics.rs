use super::*;

pub(super) fn build_diagnostics_descriptor(project: &Value, parameters_addr: &str) -> Value {
    let hw_periph = &project["instances"]["hw-peripherals"]["parameters"];
    let board_periph = &project["board"]["peripheralSettings"];
    let pwm_hz = board_periph["pwmHz"]
        .as_f64()
        .or_else(|| hw_periph["pwmHz"].as_f64())
        .or_else(|| project["board"]["power"]["pwmHz"].as_f64())
        .unwrap_or(20000.0)
        .max(100.0);
    let divider = board_periph["currentLoopDivider"]
        .as_f64()
        .or_else(|| hw_periph["currentLoopDivider"].as_f64())
        .unwrap_or(1.0)
        .max(1.0);
    let foc_hz = (pwm_hz / divider).round().max(100.0) as u32;
    let period_us = 1_000_000.0 / f64::from(foc_hz);
    let margin_percent = crate::control_timing::foc_margin_percent(project).unwrap_or(20.0);
    let budget_us = (period_us * (100.0 - margin_percent) / 100.0 * 100.0).round() / 100.0;

    let hw_drv = &project["instances"]["hw-drivers"]["parameters"];
    let enc_v3 = &project["actuator"]["sensors"]["motorEncoder"];
    let out_enc_v3 = &project["actuator"]["sensors"]["outputEncoder"];
    let motor_enc_present = enc_v3["encoderCapability"]
        .as_str()
        .or_else(|| hw_drv["encoderCapability"].as_str())
        == Some("present");
    let output_enc_present = out_enc_v3["outputEncoderCapability"]
        .as_str()
        .or_else(|| hw_drv["outputEncoderCapability"].as_str())
        == Some("present");
    let enc_present = motor_enc_present || output_enc_present;
    let enc_vendor = if motor_enc_present {
        enc_v3["motorEncoderVendor"]
            .as_str()
            .or_else(|| hw_drv["motorEncoderVendor"].as_str())
            .unwrap_or("")
    } else {
        out_enc_v3["outputEncoderVendor"]
            .as_str()
            .or_else(|| hw_drv["outputEncoderVendor"].as_str())
            .unwrap_or("")
    };
    let enc_model_str = if motor_enc_present {
        enc_v3["motorEncoderModel"]
            .as_str()
            .or_else(|| hw_drv["motorEncoderModel"].as_str())
            .unwrap_or("")
    } else {
        out_enc_v3["outputEncoderModel"]
            .as_str()
            .or_else(|| hw_drv["outputEncoderModel"].as_str())
            .unwrap_or("")
    };
    let (enc_name, enc_model_id) =
        if enc_vendor.eq_ignore_ascii_case("gongwang") || enc_model_str.contains("GW") {
            ("弓望编码器", 1u8)
        } else if enc_vendor.eq_ignore_ascii_case("jingang") || enc_model_str.contains("JG") {
            ("金刚编码器", 2u8)
        } else {
            ("编码器", 0u8)
        };
    let enc_hz = enc_v3["motorEncoderRateHz"]
        .as_u64()
        .or_else(|| hw_drv["motorEncoderRateHz"].as_u64())
        .or_else(|| out_enc_v3["outputEncoderRateHz"].as_u64())
        .or_else(|| hw_drv["outputEncoderRateHz"].as_u64())
        .unwrap_or(u64::from(foc_hz));

    let trq_v3 = &project["actuator"]["sensors"]["torqueSensor"];
    let trq_present = trq_v3["torqueCapability"]
        .as_str()
        .or_else(|| hw_drv["torqueCapability"].as_str())
        == Some("present");
    let trq_vendor = trq_v3["torqueVendor"]
        .as_str()
        .or_else(|| hw_drv["torqueVendor"].as_str())
        .unwrap_or("");
    let trq_model_str = trq_v3["torqueSensorModel"]
        .as_str()
        .or_else(|| hw_drv["torqueSensorModel"].as_str())
        .unwrap_or("");
    use rt_shared::model::status::{TORQUE_SENSOR_MODELS, torque_sensor_id};
    let trq_model_id = torque_sensor_id(trq_model_str).unwrap_or_else(|| {
        match trq_vendor.to_ascii_lowercase().as_str() {
            "kunwei" => 3,
            "sanmuhe" => 2,
            "xinghui" => 4,
            "landian" => 1,
            _ => 0,
        }
    });
    let mut trq_models = json!({});
    for (id, _, label) in TORQUE_SENSOR_MODELS {
        trq_models[id.to_string()] = json!(format!("{label}力矩传感器"));
    }
    let trq_name = trq_models[trq_model_id.to_string()]
        .as_str()
        .unwrap_or("力矩传感器");
    let trq_hz = trq_v3["torqueRateHz"]
        .as_u64()
        .or_else(|| hw_drv["torqueRateHz"].as_u64())
        .unwrap_or(1000);

    let slots = crate::deployment::fault_codes::fault_word_slots(project);
    let wire_slot = |id: &str| {
        crate::deployment::fault_codes::canonical_index(id)
            .map(|idx| slots[idx])
            .unwrap_or(0)
    };
    let wire_mask = |id: &str| 1u32 << (wire_slot(id) % 32);
    let mut faults: Vec<(usize, Value)> = crate::deployment::fault_codes::CANONICAL_FAULTS
        .iter()
        .map(|cf| {
            let slot = slots[cf.index];
            let word = slot / 32;
            let bit_index = slot % 32;
            (
                slot,
                json!({
                    "word": word,
                    "bitIndex": bit_index,
                    "bit": 1u32 << bit_index,
                    "slot": slot,
                    "id": cf.kind,
                    "title": cf.title,
                    "category": cf.category,
                    "code": cf.code
                }),
            )
        })
        .collect();
    faults.sort_by_key(|(slot, _)| *slot);
    let faults: Vec<Value> = faults.into_iter().map(|(_, v)| v).collect();
    let fault_words: Vec<Value> = (0..rt_shared::drive_error::FAULT_WORD_COUNT)
        .map(|i| {
            json!({
                "index": i,
                "key": rt_shared::drive_error::FAULT_WORD_KEYS[i],
                "title": rt_shared::drive_error::FAULT_WORD_TITLES[i],
                "signalId": rt_shared::drive_error::FAULT_WORD_SIGNAL_IDS[i]
            })
        })
        .collect();

    let alert_codes = json!({
        "1": "无感启动超时: 观测器未达到切换条件",
        "3": "无感观测器失锁: 角度或速度反馈无效",
        "4": "无感参数或采样周期无效",
        "11": "高频注入定位超时: 未取得稳定的转子位置信号",
        "12": "高频注入极性检测失败: 正反向响应差异不足",
        "13": "高频注入失锁: 定位信号过弱或相位波动过大"
    });

    let mut drivers = Vec::new();
    if enc_present {
        drivers.push(json!({
            "slot": 0,
            "id": "encoder",
            "name": enc_name,
            "model": enc_model_id,
            "present": true,
            "reportHz": enc_hz,
            "models": {
                "1": "弓望编码器",
                "2": "金刚编码器"
            },
            "statusBits": {
                "1": [
                    { "mask": 1, "text": "电机超速", "faultSlot": wire_slot("gw_overvelocity"), "faultMask": wire_mask("gw_overvelocity") },
                    { "mask": 4, "text": "电机轴气隙异常 (过近或过远)", "faultSlot": wire_slot("gw_airgap"), "faultMask": wire_mask("gw_airgap") },
                    { "mask": 16, "text": "编码器过温(超过 125 °C)", "faultSlot": wire_slot("gw_overtemperature"), "faultMask": wire_mask("gw_overtemperature") }
                ]
            }
        }));
    }
    if trq_present {
        drivers.push(json!({
            "slot": 1,
            "id": "torque_sensor",
            "name": trq_name,
            "model": trq_model_id,
            "present": true,
            "reportHz": trq_hz,
            "defaultFaultSlots": [wire_slot("torque_timeout"), wire_slot("torque_checksum")],
            "defaultFaultMask": wire_mask("torque_timeout") | wire_mask("torque_checksum"),
            "models": trq_models,
            "statusBits": {
                "2": [
                    { "mask": 2, "text": "传感器过热" },
                    { "mask": 4, "text": "传感器内部 CRC 校验错误" },
                    { "mask": 8, "text": "VIN 与 GND 短路" },
                    { "mask": 16, "text": "VIN 开路或与 VREF 短路" },
                    { "mask": 32, "text": "VIP 与 GND 短路" },
                    { "mask": 64, "text": "VIP 开路或与 VREF 短路" },
                    { "mask": 128, "text": "传感器内部通信中断" }
                ]
            }
        }));
    }

    for card in &mut drivers {
        let (category, model, suffix) = if card["id"] == "encoder" {
            ("encoder", enc_model_str, "编码器")
        } else {
            ("torque", trq_model_str, "力矩传感器")
        };
        for d in crate::config::catalog::extensions()
            .iter()
            .filter_map(|e| e.get("device"))
            .filter(|d| d["category"] == category)
        {
            let wire = d["wireId"].to_string();
            let label = d["title"].as_str().unwrap_or("").trim_end_matches(suffix);
            card["models"][&wire] = json!(format!("{label}{suffix}"));
            if d["statusBits"].is_array() {
                card["statusBits"][&wire] = d["statusBits"].clone();
            }
            if d["model"] == model
                || d["aliases"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|s| s == model))
            {
                card["name"] = card["models"][&wire].clone();
                card["model"] = d["wireId"].clone();
                if d["reportHz"].is_u64() {
                    card["reportHz"] = d["reportHz"].clone();
                }
            }
        }
    }
    let hw_core = project["execution"]["assignments"]["hw-peripherals"].as_str();
    let app_core = project["execution"]["assignments"]["app-scheduler"].as_str();
    let same_core = match (hw_core, app_core) {
        (Some(a), Some(b)) => a == b,
        _ => true,
    };
    let sched_params = &project["instances"]["app-scheduler"]["parameters"];
    let profiling_enabled = sched_params["profilingEnabled"] == true;
    let event_log_enabled = sched_params["eventLogEnabled"] == true;
    json!({
        "modalTitle": "状态",
        "polePairs": crate::model::active_equipment(project, "actuators")["motor"]["polePairs"],
        "note": "",
        "sdoMailboxAddress": parameters_addr,
        "ethercatPdoStart": "0x2080",
        "profilingEnabled": profiling_enabled,
        "eventLogEnabled": event_log_enabled,
        "timing": {
            "title": "FOC",
            "frequencyHz": foc_hz,
            "periodUs": (period_us * 100.0).round() / 100.0,
            "budgetUs": budget_us,
            "sameCore": same_core
        },
        "alertCodes": alert_codes,
        "drivers": drivers,
        "faultWords": fault_words,
        "faults": faults
    })
}

#[test]
fn torque_diagnostics_follow_firmware_model_ids() {
    for (id, key, name) in [
        (1, "LD", "蓝点"),
        (2, "SMH", "三木禾"),
        (3, "KW", "坤维"),
        (4, "XH", "星汇"),
    ] {
        let project = json!({"actuator":{"sensors":{"torqueSensor":{
            "torqueCapability":"present","torqueSensorModel":format!("MC_TOR_SENSOR_{key}")
        }}}});
        let profile = build_diagnostics_descriptor(&project, "");
        let driver = profile["drivers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["id"] == "torque_sensor")
            .unwrap();
        assert_eq!(driver["model"], id);
        assert_eq!(driver["name"], format!("{name}力矩传感器"));
        assert_eq!(driver["name"], driver["models"][id.to_string()]);
    }
}
