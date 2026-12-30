use super::*;

pub fn compact_project(raw_internal: &Value) -> Value {
    let mut internal = raw_internal.clone();
    if !is_v1(&internal) {
        crate::configuration::normalize_project(&mut internal);
    } else {
        internal = expand_project(&internal);
    }

    let default_tpl = crate::configuration::load_empty_template();
    let tpl_plat = default_tpl["instances"]["hw-platform"]["parameters"].as_object();
    let tpl_periph = default_tpl["instances"]["hw-peripherals"]["parameters"].as_object();
    let tpl_drv = default_tpl["instances"]["hw-drivers"]["parameters"].as_object();

    let mcu = crate::configuration::canonical_mcu(
        internal["target"]["mcu"].as_str().unwrap_or("HPM5E3Y"),
    )
    .to_owned();
    let mcu_def = crate::configuration::mcu_definition(&mcu);

    let drv = crate::model::active_equipment(&internal, "drivers");
    let act = crate::model::active_equipment(&internal, "actuators");

    let hw_plat = &internal["instances"]["hw-platform"]["parameters"];
    let hw_periph = &internal["instances"]["hw-peripherals"]["parameters"];
    let hw_drv = &internal["instances"]["hw-drivers"]["parameters"];

    let mut motor_enc_raw = Map::new();
    let mut output_enc_raw = Map::new();
    let mut torque_sens_raw = Map::new();
    let mut driver_chips_raw = Map::new();

    if let Some(obj) = hw_drv.as_object() {
        for (k, v) in obj {
            if matches!(
                k.as_str(),
                "motorEncoderResource"
                    | "outputEncoderResource"
                    | "torqueSensorResource"
                    | "gateDriverResource"
            ) {
                continue;
            }
            if is_motor_encoder_key(k) {
                motor_enc_raw.insert(k.clone(), v.clone());
            } else if is_output_encoder_key(k) {
                output_enc_raw.insert(k.clone(), v.clone());
            } else if is_torque_sensor_key(k) {
                torque_sens_raw.insert(k.clone(), v.clone());
            } else {
                driver_chips_raw.insert(k.clone(), v.clone());
            }
        }
    }

    let motor_enc = prune_same_as_default(
        &motor_enc_raw,
        tpl_drv,
        &["encoderCapability", "motorEncoderModel", "encoderBits"],
    );
    let output_enc = prune_same_as_default(
        &output_enc_raw,
        tpl_drv,
        &[
            "outputEncoderCapability",
            "outputEncoderModel",
            "outputEncoderBits",
        ],
    );
    let mut torque_sens = prune_same_as_default(&torque_sens_raw, tpl_drv, &["torqueCapability"]);
    let driver_chips = prune_same_as_default(
        &driver_chips_raw,
        tpl_drv,
        &["gateDriverCapability", "gateDriverModel"],
    );

    let torque_cal_enabled = crate::actuator::torque_calibration_enabled(act);
    let torque_table = act["torqueCalibration"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    torque_sens.insert("enabled".into(), json!(torque_cal_enabled));
    if !torque_table.is_empty() {
        torque_sens.insert("calibrationTable".into(), Value::Array(torque_table));
    }

    let bindings = json!({
        "motorEncoder": non_empty_str(&hw_drv["motorEncoderResource"]),
        "outputEncoder": non_empty_str(&hw_drv["outputEncoderResource"]),
        "torqueSensor": non_empty_str(&hw_drv["torqueSensorResource"]),
        "gateDriver": non_empty_str(&hw_drv["gateDriverResource"])
    });

    let mut periph_settings_raw = Map::new();
    if let Some(obj) = hw_periph.as_object() {
        for (k, v) in obj {
            if k != "resources" {
                periph_settings_raw.insert(k.clone(), v.clone());
            }
        }
    }
    let periph_settings = prune_same_as_default(
        &periph_settings_raw,
        tpl_periph,
        &["currentTopology", "pwmHz", "deadtimeNs"],
    );

    let bus_v = drv["busVoltageV"]
        .as_f64()
        .or_else(|| hw_periph["busVoltageV"].as_f64());

    let board_id = drv["id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or("custom-board");
    let board_name = drv["name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| internal["name"].as_str())
        .unwrap_or("驱动板");
    let board_model = drv["board"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| internal["target"]["board"].as_str())
        .unwrap_or("");
    let vendor = drv["vendor"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| internal["target"]["vendor"].as_str())
        .unwrap_or("");

    let mut clocks_raw = Map::new();
    if let Some(obj) = hw_plat.as_object() {
        for (k, v) in obj {
            if !matches!(k.as_str(), "flashKiB" | "eraseKiB" | "firmwareReserveKiB") {
                clocks_raw.insert(k.clone(), v.clone());
            }
        }
    }
    let clocks = prune_same_as_default(
        &clocks_raw,
        tpl_plat,
        &["clockSource", "oscillatorHz", "coreConfigs"],
    );

    let drv_max_cur = drv.get("maxCurrentA").and_then(Value::as_f64);
    let drv_rated_cur = drv
        .get("ratedCurrentA")
        .filter(|v| !v.is_null())
        .cloned()
        .or_else(|| drv_max_cur.map(|m| json!((m * 0.5 * 10.0).round() / 10.0)))
        .unwrap_or(Value::Null);
    let raw_power = json!({
        "busVoltageV": bus_v,
        "busVoltageMinV": drv.get("busVoltageMinV").cloned().unwrap_or(Value::Null),
        "busVoltageMaxV": drv.get("busVoltageMaxV").cloned().unwrap_or(Value::Null),
        "ratedCurrentA": drv_rated_cur,
        "maxCurrentA": drv.get("maxCurrentA").cloned().unwrap_or(Value::Null),
        "pwmHz": drv.get("pwmHz").or_else(|| hw_periph.get("pwmHz")).cloned().unwrap_or(Value::Null),
        "deadtimeNs": drv.get("deadtimeNs").or_else(|| hw_periph.get("deadtimeNs")).cloned().unwrap_or(Value::Null),
        "adcBits": drv.get("adcBits").or_else(|| hw_periph.get("adcBits")).cloned().unwrap_or(Value::Null),
        "adcClockHz": drv.get("adcClockHz").or_else(|| hw_periph.get("adcClockHz")).cloned().unwrap_or(Value::Null),
        "shuntResistanceOhm": drv.get("shuntResistanceOhm").cloned().unwrap_or(Value::Null),
        "currentAmplifierGain": drv.get("currentAmplifierGain").or_else(|| hw_periph.get("currentGain")).cloned().unwrap_or(Value::Null),
        "phaseCurrentScaleA": drv.get("phaseCurrentScale").cloned().unwrap_or(Value::Null),
        "busVoltageScaleV": drv.get("busVoltageScale").cloned().unwrap_or(Value::Null),
        "terminalVoltageScaleV": drv.get("terminalVoltageScale").cloned().unwrap_or(Value::Null),
        "adcReferenceV": drv.get("adcReferenceV").or_else(|| hw_periph.get("adcReferenceV")).cloned().unwrap_or(Value::Null),
        "flashKiB": drv.get("flashKiB").or_else(|| hw_plat.get("flashKiB")).cloned().unwrap_or(Value::Null),
        "eraseKiB": drv.get("eraseKiB").or_else(|| hw_plat.get("eraseKiB")).cloned().unwrap_or(Value::Null),
        "firmwareReserveKiB": drv.get("firmwareReserveKiB").or_else(|| hw_plat.get("firmwareReserveKiB")).cloned().unwrap_or(Value::Null)
    });
    let mut power_clean = Map::new();
    if let Some(p_obj) = raw_power.as_object() {
        for (k, v) in p_obj {
            if !v.is_null() {
                power_clean.insert(k.clone(), v.clone());
            }
        }
    }

    let board = json!({
        "presetId": board_id,
        "id": board_id,
        "name": board_name,
        "boardModel": board_model,
        "vendor": vendor,
        "mcu": mcu,
        "power": Value::Object(power_clean),
        "clocks": Value::Object(clocks),
        "peripherals": hw_periph["resources"].as_array().cloned().unwrap_or_default(),
        "peripheralSettings": Value::Object(periph_settings),
        "driverChips": Value::Object(driver_chips),
        "bindings": bindings
    });

    let mut motor = Map::new();
    if let Some(m_obj) = act["motor"].as_object() {
        for (k, v) in m_obj {
            if !v.is_null() {
                motor.insert(k.clone(), v.clone());
            }
        }
    }
    let mut reducer = Map::new();
    if let Some(r_obj) = act["reducer"].as_object() {
        for (k, v) in r_obj {
            if !v.is_null() {
                reducer.insert(k.clone(), v.clone());
            }
        }
    }
    let ratio_val = reducer
        .get("ratio")
        .and_then(Value::as_f64)
        .filter(|r| r.is_finite() && *r > 0.0)
        .unwrap_or(1.0);
    reducer.entry("ratio").or_insert_with(|| json!(ratio_val));
    if !reducer.contains_key("ratedOutputTorqueNm")
        && let Some(mot_rt) = motor.get("ratedTorqueNm").and_then(Value::as_f64)
        && mot_rt.is_finite()
        && mot_rt > 0.0
    {
        let max_out = reducer
            .get("maxOutputTorqueNm")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let est =
            if ratio_val <= 1.01 || (mot_rt >= 5.0 && max_out > 0.0 && max_out <= mot_rt * 5.0) {
                mot_rt
            } else {
                let raw_out = (mot_rt * ratio_val * 10.0).round() / 10.0;
                if max_out > 0.0 && raw_out > max_out {
                    (max_out * 0.5 * 10.0).round() / 10.0
                } else {
                    raw_out
                }
            };
        reducer.insert("ratedOutputTorqueNm".into(), json!(est));
    }

    let act_id = act["id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or("custom-actuator");
    let act_name = act["name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| internal["name"].as_str())
        .unwrap_or("执行器");

    let stall_curve = act["stallCurve"].as_array().cloned().unwrap_or_default();

    let mut actuator_obj = Map::new();
    actuator_obj.insert("presetId".into(), json!(act_id));
    actuator_obj.insert("id".into(), json!(act_id));
    actuator_obj.insert("name".into(), json!(act_name));
    actuator_obj.insert("motor".into(), Value::Object(motor));
    actuator_obj.insert("reducer".into(), Value::Object(reducer));
    if !stall_curve.is_empty() {
        actuator_obj.insert("stallCurve".into(), Value::Array(stall_curve));
    }
    actuator_obj.insert(
        "sensors".into(),
        json!({
            "motorEncoder": Value::Object(motor_enc),
            "outputEncoder": Value::Object(output_enc),
            "torqueSensor": Value::Object(torque_sens)
        }),
    );
    let actuator = Value::Object(actuator_obj);

    let mut fw_modules = Map::new();
    if let Some(insts) = internal["instances"].as_object() {
        for (mod_id, mod_val) in insts {
            if matches!(
                mod_id.as_str(),
                "hw-platform" | "hw-peripherals" | "hw-drivers"
            ) {
                continue;
            }
            let enabled = mod_val["enabled"].as_bool().unwrap_or(false);
            let rt_enabled = mod_val["runtimeEnabled"].as_bool().unwrap_or(enabled);
            let tpl_mod_params = default_tpl["instances"][mod_id]["parameters"].as_object();
            let cur_params = mod_val["parameters"]
                .as_object()
                .cloned()
                .unwrap_or_default();
            let keep_keys: &[&str] = if enabled {
                &[
                    "controlLoops",
                    "stateMachine",
                    "cia402Modes",
                    "method",
                    "bandwidthHz",
                    "enabledProcedures",
                    "faultAction",
                ]
            } else {
                &[]
            };
            let pruned_params = prune_same_as_default(&cur_params, tpl_mod_params, keep_keys);
            let mut mod_entry = Map::new();
            mod_entry.insert("enabled".into(), json!(enabled));
            if rt_enabled != enabled {
                mod_entry.insert("runtimeEnabled".into(), json!(rt_enabled));
            }
            if !pruned_params.is_empty() {
                mod_entry.insert("parameters".into(), Value::Object(pruned_params));
            }
            fw_modules.insert(mod_id.clone(), Value::Object(mod_entry));
        }
    }

    let default_tasks = default_tpl["design"]["schedule"]["tasks"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let cur_schedule = &internal["design"]["schedule"];
    let mut custom_tasks = Vec::new();
    if let Some(tasks) = cur_schedule["tasks"].as_array() {
        for t in tasks {
            let tid = t["id"].as_str().unwrap_or("");
            let same = default_tasks
                .iter()
                .find(|dt| dt["id"].as_str() == Some(tid))
                .is_some_and(|dt| json_num_eq(dt, t));
            if !same {
                custom_tasks.push(t.clone());
            }
        }
    }
    let compact_schedule = if custom_tasks.is_empty() {
        json!({})
    } else {
        json!({ "tasks": custom_tasks })
    };

    let default_faults = build_default_faults(&internal);
    let default_fault_kinds: Vec<&str> = default_faults
        .iter()
        .filter_map(|df| df["detection"]["kind"].as_str())
        .collect();
    let mut custom_faults = Vec::new();
    let mut cur_fault_kinds = Vec::new();
    if let Some(cur_faults) = internal["design"]["faults"].as_array() {
        for f in cur_faults {
            if let Some(k) = f["detection"]["kind"].as_str() {
                cur_fault_kinds.push(k);
            }
            let fid = f["id"].as_str().unwrap_or("");
            let fkind = f["detection"]["kind"].as_str().unwrap_or("");
            let same_as_default = default_faults
                .iter()
                .find(|df| {
                    df["id"].as_str() == Some(fid)
                        || (!fkind.is_empty() && df["detection"]["kind"].as_str() == Some(fkind))
                })
                .is_some_and(|df| json_num_eq(df, f));
            if !same_as_default {
                custom_faults.push(f.clone());
            }
        }
    }
    let default_fault_set: std::collections::BTreeSet<&str> =
        default_fault_kinds.iter().copied().collect();
    let cur_fault_set: std::collections::BTreeSet<&str> = cur_fault_kinds.iter().copied().collect();
    let fault_kinds_changed =
        cur_fault_kinds.len() != default_fault_kinds.len() || cur_fault_set != default_fault_set;

    let boot_core = internal["execution"]["bootCore"].as_str().unwrap_or("rv32");
    let mut non_boot_assignments = Map::new();
    if let Some(assigns) = internal["execution"]["assignments"].as_object() {
        for (m, core) in assigns {
            if core.as_str() != Some(boot_core) {
                non_boot_assignments.insert(m.clone(), core.clone());
            }
        }
    }
    let mut exec_compact = Map::new();
    exec_compact.insert("bootCore".into(), json!(boot_core));
    if !non_boot_assignments.is_empty() {
        exec_compact.insert("assignments".into(), Value::Object(non_boot_assignments));
    }
    if !json_num_eq(
        &internal["execution"]["ipc"],
        &default_tpl["execution"]["ipc"],
    ) && internal["execution"]["ipc"].is_object()
    {
        exec_compact.insert("ipc".into(), internal["execution"]["ipc"].clone());
    }

    let mut build_raw = internal["build"].as_object().cloned().unwrap_or_default();
    build_raw.remove("profiles");
    let build_compact = prune_same_as_default(
        &build_raw,
        default_tpl["build"].as_object(),
        &["compiler", "optimization", "lto", "firmwareTarget"],
    );

    let mut firmware = json!({
        "modules": Value::Object(fw_modules),
        "memory": {
            "placementMode": match internal["memory"]["placementMode"].as_str() {
                Some("layers") => "layers",
                _ => "firmware",
            },
            "placements": compact_regions(&mcu_def, &internal["memory"]["placements"])
        },
        "schedule": compact_schedule,
        "faultRules": custom_faults,
        "execution": Value::Object(exec_compact),
        "build": Value::Object(build_compact),
        "policy": internal.get("firmwarePolicy").cloned().unwrap_or_else(|| json!({}))
    });
    if internal["extensions"]
        .as_object()
        .is_some_and(|m| !m.is_empty())
    {
        firmware["extensions"] = internal["extensions"].clone();
    }
    if internal["memory"]["placementMode"] != "layers" && internal["memory"]["firmware"].is_object()
    {
        firmware["memory"]["coreImages"] =
            compact_regions(&mcu_def, &internal["memory"]["firmware"]);
    }
    if internal["design"]["faultWord"].is_object() {
        let slots = crate::deployment::fault_codes::fault_word_slots(&internal);
        if !crate::deployment::fault_codes::is_default_fault_word(&slots) {
            firmware["faultWord"] = crate::deployment::fault_codes::fault_word_overrides(&slots);
        }
    }
    if fault_kinds_changed {
        firmware["activeFaultKinds"] = json!(cur_fault_kinds);
    }
    let cur_proto = &internal["design"]["protocol"];
    if cur_proto["transport"]
        .as_str()
        .is_some_and(|t| !t.is_empty() && t != "unselected")
    {
        firmware["protocol"] = json!({
            "transport": cur_proto["transport"],
            "nodeId": cur_proto.get("nodeId").cloned().unwrap_or(json!(1)),
            "bitrate": cur_proto.get("bitrate").cloned().unwrap_or(json!(1_000_000)),
            "dataBitrate": cur_proto.get("dataBitrate").cloned().unwrap_or(json!(4_000_000)),
            "timeoutMs": cur_proto.get("timeoutMs").cloned().unwrap_or(json!(50))
        });
    }

    json!({
        "schema": SCHEMA_V1,
        "schemaVersion": 1,
        "id": internal["id"].as_str().unwrap_or("project"),
        "name": internal["name"].as_str().unwrap_or("untitled"),
        "revision": internal["revision"].as_u64().unwrap_or(1),
        "updatedAt": internal["updatedAt"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("2026-12-12T00:00:00.000Z"),
        "board": board,
        "actuator": actuator,
        "firmware": firmware
    })
}

fn compact_regions(mcu_def: &Value, regions: &Value) -> Value {
    let mut compact_placements = Map::new();
    if let Some(placements) = regions.as_object() {
        for (region, p_val) in placements {
            let bank_id = p_val["bankId"].as_str().unwrap_or("xpi0");
            let sids: Vec<String> = p_val["sectorIds"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            let mut entry = Map::new();
            entry.insert("bankId".into(), json!(bank_id));
            if let Some([s0, s1]) = compress_sector_ids(mcu_def, bank_id, &sids) {
                entry.insert("sectorRange".into(), json!([s0, s1]));
            } else {
                entry.insert("sectorIds".into(), json!(sids));
            }
            if let Some(b) = p_val.get("budgetKiB").filter(|v| !v.is_null()) {
                entry.insert("budgetKiB".into(), b.clone());
            }
            compact_placements.insert(region.clone(), Value::Object(entry));
        }
    }
    Value::Object(compact_placements)
}
