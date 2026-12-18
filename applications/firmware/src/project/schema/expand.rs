use super::*;

pub fn expand_v3_to_internal(v3: &Value) -> Value {
    let mut out = crate::configuration::load_empty_template();
    let board = &v3["board"];
    let actuator = &v3["actuator"];
    let firmware = &v3["firmware"];
    if firmware["extensions"].is_object() {
        out["extensions"] = firmware["extensions"].clone();
    }

    let mcu = crate::configuration::canonical_mcu(board["mcu"].as_str().unwrap_or("HPM5E3Y"))
        .to_owned();
    let mcu_def = crate::configuration::mcu_definition(&mcu);

    out["schemaVersion"] = json!(2);
    out["id"] = v3
        .get("id")
        .filter(|v| v.as_str().is_some_and(|s| !s.trim().is_empty()))
        .cloned()
        .unwrap_or_else(|| json!("new-project"));
    out["name"] = v3.get("name").cloned().unwrap_or_else(|| json!(""));
    out["revision"] = v3
        .get("revision")
        .filter(|v| v.is_u64())
        .cloned()
        .unwrap_or_else(|| json!(1));
    out["updatedAt"] = v3
        .get("updatedAt")
        .filter(|v| v.as_str().is_some_and(|s| !s.is_empty()))
        .cloned()
        .unwrap_or_else(|| json!("2026-12-12T00:00:00.000Z"));

    let vendor = board["vendor"].as_str().unwrap_or("unselected");
    let board_model = board["boardModel"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| board["name"].as_str())
        .unwrap_or("");
    out["target"] = json!({
        "vendor": vendor,
        "mcu": mcu,
        "board": board_model
    });

    let mut compat = Map::new();
    compat.insert("temperatureFilterPolicy".into(), json!("configurable-v1"));
    if let Some(c_obj) = firmware["compatibility"].as_object() {
        for (k, v) in c_obj {
            compat.insert(k.clone(), v.clone());
        }
    }
    out["compatibility"] = Value::Object(compat);

    let power = &board["power"];
    let mut hw_plat_params = out["instances"]["hw-platform"]["parameters"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    if let Some(clocks) = board["clocks"].as_object() {
        for (k, v) in clocks {
            if k == "cores" && !clocks.contains_key("coreConfigs") {
                hw_plat_params.insert("coreConfigs".into(), v.clone());
            } else {
                hw_plat_params.insert(k.clone(), v.clone());
            }
        }
    }
    for k in ["flashKiB", "eraseKiB", "firmwareReserveKiB"] {
        if let Some(v) = power.get(k).filter(|v| !v.is_null()) {
            hw_plat_params.insert(k.into(), v.clone());
        }
    }
    let hw_plat_clean = filter_schema_module_params("hw-platform", &hw_plat_params);
    out["instances"]["hw-platform"] = json!({
        "enabled": true,
        "runtimeEnabled": true,
        "parameters": Value::Object(hw_plat_clean.clone())
    });

    let mut hw_periph_params = out["instances"]["hw-peripherals"]["parameters"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    if let Some(ps) = board["peripheralSettings"].as_object() {
        for (k, v) in ps {
            hw_periph_params.insert(k.clone(), v.clone());
        }
    }
    if !board["peripheralSettings"].is_object() {
        for (pk, dst) in [
            ("busVoltageV", "busVoltageV"),
            ("pwmHz", "pwmHz"),
            ("deadtimeNs", "deadtimeNs"),
            ("adcBits", "adcBits"),
            ("adcClockHz", "adcClockHz"),
            ("currentAmplifierGain", "currentGain"),
        ] {
            if let Some(v) = power.get(pk).filter(|v| !v.is_null()) {
                hw_periph_params.insert(dst.into(), v.clone());
            }
        }
    } else if let Some(v) = power.get("busVoltageV").filter(|v| !v.is_null()) {
        hw_periph_params
            .entry("busVoltageV")
            .or_insert_with(|| v.clone());
    }
    hw_periph_params.insert(
        "resources".into(),
        Value::Array(board["peripherals"].as_array().cloned().unwrap_or_default()),
    );
    let hw_periph_clean = filter_schema_module_params("hw-peripherals", &hw_periph_params);
    out["instances"]["hw-peripherals"] = json!({
        "enabled": true,
        "runtimeEnabled": true,
        "parameters": Value::Object(hw_periph_clean.clone())
    });

    let mut hw_drv_params = out["instances"]["hw-drivers"]["parameters"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    if let Some(dc) = board["driverChips"].as_object() {
        for (k, v) in dc {
            hw_drv_params.insert(k.clone(), v.clone());
        }
    }
    if let Some(me) = actuator["sensors"]["motorEncoder"].as_object() {
        for (k, v) in me {
            if k == "motorEncoderCapability" {
                hw_drv_params
                    .entry("encoderCapability")
                    .or_insert_with(|| v.clone());
            } else {
                hw_drv_params.insert(k.clone(), v.clone());
            }
        }
    }
    if let Some(oe) = actuator["sensors"]["outputEncoder"].as_object() {
        for (k, v) in oe {
            hw_drv_params.insert(k.clone(), v.clone());
        }
    }
    if let Some(ts) = actuator["sensors"]["torqueSensor"].as_object() {
        for (k, v) in ts {
            if !matches!(k.as_str(), "enabled" | "calibrationTable") {
                hw_drv_params.insert(k.clone(), v.clone());
            }
        }
    }
    let bindings = &board["bindings"];
    for (b_key, r_key) in [
        ("motorEncoder", "motorEncoderResource"),
        ("outputEncoder", "outputEncoderResource"),
        ("torqueSensor", "torqueSensorResource"),
        ("gateDriver", "gateDriverResource"),
    ] {
        let res_str = bindings[b_key].as_str().unwrap_or("");
        hw_drv_params.insert(r_key.into(), json!(res_str));
    }
    let hw_drv_clean = filter_schema_module_params("hw-drivers", &hw_drv_params);
    out["instances"]["hw-drivers"] = json!({
        "enabled": true,
        "runtimeEnabled": true,
        "parameters": Value::Object(hw_drv_clean.clone())
    });

    if let Some(fw_mods) = firmware["modules"].as_object()
        && let Some(insts) = out["instances"].as_object_mut()
    {
        for (mod_id, mod_val) in fw_mods {
            let enabled = mod_val["enabled"].as_bool().unwrap_or(true);
            let rt_enabled = mod_val["runtimeEnabled"].as_bool().unwrap_or(enabled);
            let mut merged_params = insts
                .get(mod_id)
                .and_then(|m| m["parameters"].as_object())
                .cloned()
                .unwrap_or_default();
            if let Some(p_obj) = mod_val["parameters"].as_object() {
                for (pk, pv) in p_obj {
                    merged_params.insert(pk.clone(), pv.clone());
                }
            }
            let cleaned = filter_schema_module_params(mod_id, &merged_params);
            insts.insert(
                mod_id.clone(),
                json!({
                    "enabled": enabled,
                    "runtimeEnabled": rt_enabled,
                    "parameters": Value::Object(cleaned)
                }),
            );
        }
    }

    let mut layout = if mcu_def["memory"]["layout"].is_object() {
        crate::configuration::localized(mcu_def["memory"]["layout"].clone())
    } else {
        out["memory"]["layout"].clone()
    };
    if let Some(l_obj) = layout.as_object_mut() {
        l_obj.insert("mcu".into(), json!(mcu));
        l_obj.insert("board".into(), json!(board_model));
    }

    let placement_mode = firmware["memory"]["placementMode"]
        .as_str()
        .unwrap_or("unified");
    out["memory"] = json!({
        "layout": layout.clone(),
        "placementMode": placement_mode,
        "placements": expand_regions(&mcu_def, &firmware["memory"]["placements"])
    });

    if placement_mode != "layers" {
        if let Some(images) = firmware["memory"].get("coreImages") {
            out["memory"]["firmware"] = expand_regions(&mcu_def, images);
        } else if mcu_def["memory"]["firmware"].is_object() {
            // Older v3 projects omitted the per-core image map. Only use a layout
            // explicitly provided by this MCU, never an unrelated board's sectors.
            out["memory"]["firmware"] = mcu_def["memory"]["firmware"].clone();
        }
    }

    {
        let boot_core = firmware["execution"]["bootCore"]
            .as_str()
            .or_else(|| {
                mcu_def["cores"]
                    .as_array()
                    .and_then(|c| c.first())
                    .and_then(|c| c["id"].as_str())
            })
            .unwrap_or("rv32");
        let mut exec = out["execution"].clone();
        if let Some(dst) = exec.as_object_mut() {
            dst.insert("mcu".into(), json!(mcu));
            dst.insert("bootCore".into(), json!(boot_core));
            if let Some(assigns) = dst.get_mut("assignments").and_then(Value::as_object_mut) {
                for v in assigns.values_mut() {
                    *v = json!(boot_core);
                }
                if let Some(src_assigns) = firmware["execution"]["assignments"].as_object() {
                    for (m, c) in src_assigns {
                        assigns.insert(m.clone(), c.clone());
                    }
                }
            }
            if firmware["execution"]["ipc"].is_object() {
                dst.insert("ipc".into(), firmware["execution"]["ipc"].clone());
            }
        }
        out["execution"] = exec;
    }

    if let Some(src) = firmware["build"].as_object()
        && let Some(dst) = out["build"].as_object_mut()
    {
        for (k, v) in src {
            if dst.contains_key(k)
                || matches!(k.as_str(), "firmwareTarget" | "deployment" | "bootloader")
            {
                dst.insert(k.clone(), v.clone());
            }
        }
    }
    if firmware["layerVersions"].is_object() {
        out["layerVersions"] = firmware["layerVersions"].clone();
    }
    if firmware["policy"].is_object() {
        out["firmwarePolicy"] = firmware["policy"].clone();
    }
    if let Some(sched) = firmware["schedule"].as_object()
        && let Some(custom_tasks) = sched.get("tasks").and_then(Value::as_array)
        && let Some(dst_tasks) = out["design"]["schedule"]["tasks"].as_array_mut()
    {
        for ct in custom_tasks {
            let tid = ct["id"].as_str().unwrap_or("");
            if let Some(existing) = dst_tasks
                .iter_mut()
                .find(|dt| dt["id"].as_str() == Some(tid))
            {
                *existing = ct.clone();
            } else {
                dst_tasks.push(ct.clone());
            }
        }
    }

    let act_id = actuator["id"]
        .as_str()
        .or_else(|| actuator["presetId"].as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("actuator-0");
    let act_name = actuator["name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or(act_id);
    let torque_table = actuator["sensors"]["torqueSensor"]["calibrationTable"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let torque_enabled = actuator["sensors"]["torqueSensor"]["enabled"]
        .as_bool()
        .unwrap_or(!torque_table.is_empty());

    let mut clean_motor = Map::new();
    if let Some(m_src) = actuator["motor"].as_object() {
        for &k in MOTOR_KEYS {
            if let Some(v) = m_src.get(k) {
                clean_motor.insert(k.to_owned(), v.clone());
            }
        }
        if !clean_motor.contains_key("fluxWb")
            && let Some(fl) = m_src.get("fluxLinkageWb")
        {
            clean_motor.insert("fluxWb".into(), fl.clone());
        }
        if !clean_motor.contains_key("maxCurrentA")
            && let Some(pk) = m_src.get("peakCurrentA")
        {
            clean_motor.insert("maxCurrentA".into(), pk.clone());
        }
    }
    clean_motor
        .entry("polePairs")
        .or_insert_with(|| json!(7));
    for &req in MOTOR_REQUIRED_NULLABLE {
        clean_motor.entry(req.to_owned()).or_insert(Value::Null);
    }

    let mut clean_reducer = Map::new();
    if let Some(r_src) = actuator["reducer"].as_object() {
        for &k in REDUCER_KEYS {
            if let Some(v) = r_src.get(k) {
                clean_reducer.insert(k.to_owned(), v.clone());
            }
        }
    }
    clean_reducer
        .entry("ratio")
        .or_insert_with(|| json!(1.0));
    for &req in REDUCER_REQUIRED_NULLABLE {
        clean_reducer.entry(req.to_owned()).or_insert(Value::Null);
    }

    let act_entry = json!({
        "id": act_id,
        "name": act_name,
        "motor": Value::Object(clean_motor),
        "reducer": Value::Object(clean_reducer),
        "torqueCalibration": torque_table,
        "torqueCalibrationEnabled": torque_enabled
    });

    let drv_id = board["id"]
        .as_str()
        .or_else(|| board["presetId"].as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("driver-0");
    let drv_name = board["name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or(drv_id);

    let drv_entry = json!({
        "id": drv_id,
        "name": drv_name,
        "vendor": vendor,
        "mcu": mcu,
        "board": board_model,
        "busVoltageV": power.get("busVoltageV").cloned().unwrap_or(Value::Null),
        "busVoltageMinV": power.get("busVoltageMinV").cloned().unwrap_or(Value::Null),
        "busVoltageMaxV": power.get("busVoltageMaxV").cloned().unwrap_or(Value::Null),
        "ratedCurrentA": power
            .get("ratedCurrentA")
            .filter(|v| !v.is_null())
            .cloned()
            .or_else(|| {
                power
                    .get("maxCurrentA")
                    .and_then(Value::as_f64)
                    .map(|m| json!((m * 0.5 * 10.0).round() / 10.0))
            })
            .unwrap_or(Value::Null),
        "maxCurrentA": power.get("maxCurrentA").cloned().unwrap_or(Value::Null),
        "pwmHz": power.get("pwmHz").cloned().unwrap_or(Value::Null),
        "adcBits": power.get("adcBits").cloned().unwrap_or(Value::Null),
        "adcClockHz": power.get("adcClockHz").cloned().unwrap_or(Value::Null),
        "deadtimeNs": power.get("deadtimeNs").cloned().unwrap_or(Value::Null),
        "flashKiB": power.get("flashKiB").cloned().unwrap_or(Value::Null),
        "eraseKiB": power.get("eraseKiB").cloned().unwrap_or(Value::Null),
        "firmwareReserveKiB": power.get("firmwareReserveKiB").cloned().unwrap_or(Value::Null),
        "phaseCurrentScale": power.get("phaseCurrentScaleA").or_else(|| power.get("phaseCurrentScale")).cloned().unwrap_or(Value::Null),
        "terminalVoltageScale": power.get("terminalVoltageScaleV").or_else(|| power.get("terminalVoltageScale")).cloned().unwrap_or(Value::Null),
        "busVoltageScale": power.get("busVoltageScaleV").or_else(|| power.get("busVoltageScale")).cloned().unwrap_or(Value::Null),
        "shuntResistanceOhm": power.get("shuntResistanceOhm").cloned().unwrap_or(Value::Null),
        "currentAmplifierGain": power.get("currentAmplifierGain").cloned().unwrap_or(Value::Null),
        "bindings": [],
        "memoryLayout": layout,
        "hardware": {
            "hw-platform": Value::Object(hw_plat_clean),
            "hw-peripherals": Value::Object(hw_periph_clean),
            "hw-drivers": Value::Object(hw_drv_clean)
        }
    });

    out["catalog"]["actuators"] = json!([act_entry]);
    out["catalog"]["drivers"] = json!([drv_entry]);
    out["catalog"]["activeActuatorId"] = json!(act_id);
    out["catalog"]["activeDriverId"] = json!(drv_id);
    out["operation"]["transport"] = json!("jlink");

    if let Some(proto_obj) = firmware["protocol"].as_object() {
        for (k, v) in proto_obj {
            if matches!(
                k.as_str(),
                "transport" | "nodeId" | "bitrate" | "dataBitrate" | "timeoutMs"
            ) {
                out["design"]["protocol"][k] = v.clone();
            }
        }
    }
    if out["instances"]["app-communication"]["enabled"].as_bool() == Some(true) {
        let bus = out["instances"]["app-communication"]["parameters"]["bus"]
            .as_str()
            .filter(|s| !s.is_empty() && *s != "unselected")
            .or_else(|| {
                out["design"]["protocol"]["transport"]
                    .as_str()
                    .filter(|s| !s.is_empty() && *s != "unselected")
            })
            .unwrap_or("canfd")
            .to_owned();
        let (proto_kind, title) = match bus.as_str() {
            "ethercat" => ("ethercat", "EtherCAT"),
            "shared_memory" => ("neo_shared_memory", "共享内存"),
            _ => ("raw", "CAN-FD"),
        };
        let timeout_ms = if out["design"]["protocol"]["timeoutMs"].is_number() {
            out["design"]["protocol"]["timeoutMs"].clone()
        } else if out["instances"]["app-communication"]["parameters"]["timeoutMs"].is_number() {
            out["instances"]["app-communication"]["parameters"]["timeoutMs"].clone()
        } else {
            json!(50)
        };
        let comm_params = &mut out["instances"]["app-communication"]["parameters"];
        comm_params["bus"] = json!(bus);
        comm_params["protocol"] = json!(proto_kind);
        comm_params["timeoutMs"] = timeout_ms.clone();
        if comm_params["buses"]
            .as_array()
            .is_none_or(Vec::is_empty)
        {
            comm_params["protocolBusId"] = json!("comms-1");
            comm_params["buses"] = json!([{
                "id": "comms-1",
                "name": title,
                "transport": bus,
                "protocol": proto_kind,
                "timeoutMs": timeout_ms.clone()
            }]);
        }
        out["design"]["protocol"]["transport"] = json!(bus);
        if out["design"]["protocol"]["nodeId"].is_null() {
            out["design"]["protocol"]["nodeId"] = json!(1);
        }
        if out["design"]["protocol"]["bitrate"].is_null() {
            out["design"]["protocol"]["bitrate"] = json!(1_000_000);
        }
        if out["design"]["protocol"].get("dataBitrate").is_none_or(Value::is_null) {
            out["design"]["protocol"]["dataBitrate"] = json!(4_000_000);
        }
        out["design"]["protocol"]["timeoutMs"] = timeout_ms;
    }

    {
        if firmware["faultTable"].is_object() {
            out["design"]["faultTable"] = firmware["faultTable"].clone();
        }
        let reserved_codes: Vec<u64> = firmware["faultRules"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|cf| cf["code"].as_u64())
            .collect();
        let mut faults_arr = build_default_v3_faults(&out, &reserved_codes);
        if let Some(custom_faults) = firmware["faultRules"].as_array() {
            for cf in custom_faults {
                let cf_id = cf["id"].as_str().unwrap_or("");
                let cf_kind = cf["detection"]["kind"].as_str().unwrap_or("");
                if let Some(existing) = faults_arr.iter_mut().find(|ef| {
                    ef["id"].as_str() == Some(cf_id)
                        || (!cf_kind.is_empty()
                            && ef["detection"]["kind"].as_str() == Some(cf_kind))
                }) {
                    *existing = cf.clone();
                } else {
                    faults_arr.push(cf.clone());
                }
            }
        }
        if let Some(active_kinds) = firmware["activeFaultKinds"].as_array() {
            let wanted: Vec<&str> = active_kinds.iter().filter_map(Value::as_str).collect();
            faults_arr.retain(|ef| {
                ef["detection"]["kind"]
                    .as_str()
                    .is_some_and(|k| wanted.contains(&k))
            });
            for kind in wanted {
                if !faults_arr
                    .iter()
                    .any(|ef| ef["detection"]["kind"].as_str() == Some(kind))
                    && let Some(inst) = crate::deployment::calibration_faults::legacy_axis_rule(kind)
                        .or_else(|| crate::deployment::calibration_faults::legacy_sensorless_rule(kind))
                        .or_else(|| instantiate_catalog_fault(&out, &faults_arr, &[], kind))
                {
                    faults_arr.push(inst);
                }
            }
        }
        crate::deployment::calibration_faults::expand_legacy(&mut faults_arr);
        if !firmware["faultTable"].is_object() {
            // Older files may carry unused legacy labels for fixed 0xC0xx slots.
            for rule in &mut faults_arr {
                if let Some(r) = rule["detection"]["kind"].as_str()
                    .and_then(crate::deployment::calibration_faults::reason) {
                    rule["code"] = json!(r.code);
                }
            }
        }
        out["design"]["faults"] = Value::Array(faults_arr);
    }

    out
}

fn expand_regions(mcu_def: &Value, regions: &Value) -> Value {
    let mut expanded_placements = Map::new();
    if let Some(placements) = regions.as_object() {
        for (region, p_val) in placements {
            let bank_id = p_val["bankId"].as_str().unwrap_or("xpi0");
            let sids = if let Some(range) = p_val["sectorRange"].as_array()
                && range.len() == 2
                && let (Some(s0), Some(s1)) = (range[0].as_str(), range[1].as_str())
            {
                expand_sector_range(mcu_def, bank_id, s0, s1)
            } else {
                p_val["sectorIds"].as_array().cloned().unwrap_or_default()
            };
            expanded_placements.insert(
                region.clone(),
                json!({
                    "bankId": bank_id,
                    "sectorIds": sids,
                    "budgetKiB": p_val.get("budgetKiB").cloned().unwrap_or(Value::Null)
                }),
            );
        }
    }
    Value::Object(expanded_placements)
}
