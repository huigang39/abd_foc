use serde_json::{Map, Value, json};

pub const SCHEMA_V3: &str = "actuator-project/v3";

const MOTOR_KEYS: &[&str] = &[
    "polePairs",
    "statorSlots",
    "resistanceOhm",
    "inductanceDH",
    "inductanceQH",
    "fluxWb",
    "torqueConstantNmA",
    "ratedCurrentA",
    "maxCurrentA",
    "ratedSpeedRpm",
    "maxSpeedRpm",
    "ntcModel",
    "inertiaKgM2",
    "ratedTorqueNm",
    "maxTorqueNm",
    "warningTemperatureC",
    "maxTemperatureC",
];

const MOTOR_REQUIRED_NULLABLE: &[&str] = &[
    "resistanceOhm",
    "inductanceDH",
    "inductanceQH",
    "fluxWb",
    "torqueConstantNmA",
    "ratedCurrentA",
    "maxCurrentA",
    "maxSpeedRpm",
];

const REDUCER_KEYS: &[&str] = &[
    "ratio",
    "efficiency",
    "backlashArcmin",
    "ratedOutputTorqueNm",
    "maxOutputTorqueNm",
    "peakTorqueMargin",
];

const REDUCER_REQUIRED_NULLABLE: &[&str] = &[
    "efficiency",
    "backlashArcmin",
    "maxOutputTorqueNm",
];

pub(crate) const V3_BASELINE_FAULT_KINDS: &[&str] = &[
    "phase_current",
    "bus_undervoltage",
    "bus_overvoltage",
    "encoder_electrical_offset",
    "phase_current_offset",
    "adc",
    "motor_overtemperature",
    "inverter_overtemperature",
    "foc_interrupt_timeout",
    "encoder_timeout",
    "encoder_checksum",
    "gate_driver",
    "overspeed",
    "control_oscillation",
];

pub(crate) fn instantiate_catalog_fault(
    project: &Value,
    existing: &[Value],
    reserved_codes: &[u64],
    kind: &str,
) -> Option<Value> {
    if crate::firmware_policy::fault_availability(project, kind).is_some() {
        return None;
    }
    let hw_drv = &project["instances"]["hw-drivers"]["parameters"];
    if kind.starts_with("encoder_") && hw_drv["encoderCapability"].as_str() != Some("present") {
        return None;
    }
    if kind == "sensorless" && crate::sensorless::selection(project) == "none" {
        return None;
    }
    let catalog = crate::configuration::catalog();
    let preset = catalog["faults"]
        .as_array()?
        .iter()
        .find(|p| p["id"].as_str() == Some(kind))?;
    if !preset["template"].is_object() {
        return None;
    }

    let mut tpl = preset["template"].clone();
    let base_id = tpl["id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("fault-{kind}"));
    let mut uniq_id = base_id.clone();
    let mut n = 2u32;
    while existing.iter().any(|f| f["id"].as_str() == Some(&uniq_id)) {
        uniq_id = format!("{base_id}-{n}");
        n += 1;
    }
    let next_code = (0x4001u64..)
        .find(|c| {
            !reserved_codes.contains(c)
                && !existing.iter().any(|f| f["code"].as_u64() == Some(*c))
        })
        .unwrap_or(0x4001);
    let title = crate::configuration::label(&preset["title"]).to_owned();
    let mut uniq_name = title.clone();
    let mut nm_idx = 2u32;
    while existing
        .iter()
        .any(|f| f["name"].as_str() == Some(&uniq_name))
    {
        uniq_name = format!("{title} {nm_idx}");
        nm_idx += 1;
    }
    tpl["id"] = json!(uniq_id);
    tpl["code"] = json!(next_code);
    tpl["name"] = json!(uniq_name);
    tpl["description"] = json!(crate::firmware_policy::fault_description(kind));

    // Populate valid non-null detection thresholds from active driver & actuator equipment
    let drv = crate::model::active_equipment(project, "drivers");
    let act = crate::model::active_equipment(project, "actuators");
    match kind {
        "bus_undervoltage" => {
            if tpl["detection"]["thresholdV"].is_null() {
                let min_v = drv["busVoltageMinV"]
                    .as_f64()
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .unwrap_or(18.0);
                tpl["detection"]["thresholdV"] = json!(min_v);
            }
        }
        "bus_overvoltage" => {
            if tpl["detection"]["thresholdV"].is_null() {
                let max_v = drv["busVoltageMaxV"]
                    .as_f64()
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .unwrap_or(60.0);
                tpl["detection"]["thresholdV"] = json!(max_v);
            }
        }
        "motor_overtemperature" => {
            let warn = act["motor"]["warningTemperatureC"]
                .as_f64()
                .filter(|v| v.is_finite())
                .unwrap_or(85.0);
            let trip = act["motor"]["maxTemperatureC"]
                .as_f64()
                .filter(|v| v.is_finite() && *v > warn + 1.0)
                .unwrap_or((warn + 20.0).max(105.0));
            let rec = (warn - 10.0).min(warn - 2.0);
            if tpl["detection"]["warningC"].is_null() {
                tpl["detection"]["warningC"] = json!(warn);
            }
            if tpl["detection"]["tripC"].is_null() {
                tpl["detection"]["tripC"] = json!(trip);
            }
            if tpl["detection"]["recoveryC"].is_null() {
                tpl["detection"]["recoveryC"] = json!(rec);
            }
        }
        "inverter_overtemperature" => {
            if tpl["detection"]["warningC"].is_null() {
                tpl["detection"]["warningC"] = json!(80.0);
            }
            if tpl["detection"]["tripC"].is_null() {
                tpl["detection"]["tripC"] = json!(105.0);
            }
            if tpl["detection"]["recoveryC"].is_null() {
                tpl["detection"]["recoveryC"] = json!(70.0);
            }
        }
        "phase_loss" => {
            if tpl["detection"]["durationMs"].is_null() {
                tpl["detection"]["durationMs"] = json!(50.0);
            }
        }
        "overspeed" => {
            if tpl["detection"]["maxSpeedRadS"].is_null() {
                let default_rad_s = act["motor"]["maxSpeedRpm"]
                    .as_f64()
                    .zip(act["reducer"]["ratio"].as_f64().filter(|r| *r > 0.0))
                    .map(|(rpm, ratio)| {
                        let out_rad_s = (rpm * std::f64::consts::TAU / 60.0) / ratio;
                        ((out_rad_s * 1.15 * 2.0).round() / 2.0).max(1.0)
                    })
                    .unwrap_or(25.0);
                tpl["detection"]["maxSpeedRadS"] = json!(default_rad_s);
            }
            if tpl["detection"]["durationMs"].is_null() {
                tpl["detection"]["durationMs"] = json!(15.0);
            }
        }
        "control_oscillation" => {
            if tpl["detection"]["amplitudeA"].is_null() {
                let default_amp = act["motor"]["maxCurrentA"]
                    .as_f64()
                    .or_else(|| drv["maxCurrentA"].as_f64())
                    .filter(|i| i.is_finite() && *i > 0.0)
                    .map(|i| ((i * 0.15 * 10.0).round() / 10.0).max(1.5))
                    .unwrap_or(3.0);
                tpl["detection"]["amplitudeA"] = json!(default_amp);
            }
            if tpl["detection"]["minCycles"].is_null() {
                tpl["detection"]["minCycles"] = json!(4);
            }
            if tpl["detection"]["windowMs"].is_null() {
                tpl["detection"]["windowMs"] = json!(250.0);
            }
        }
        _ => {}
    }

    Some(tpl)
}

fn build_default_v3_faults(project: &Value, reserved_codes: &[u64]) -> Vec<Value> {
    let mut faults = Vec::new();
    for &kind in V3_BASELINE_FAULT_KINDS {
        if let Some(f) = instantiate_catalog_fault(project, &faults, reserved_codes, kind) {
            faults.push(f);
        }
    }
    faults
}

pub fn is_v3(doc: &Value) -> bool {
    doc["schemaVersion"].as_u64() == Some(3)
        || doc["schema"].as_str() == Some(SCHEMA_V3)
        || (doc.get("board").is_some_and(Value::is_object)
            && doc.get("actuator").is_some_and(Value::is_object)
            && doc.get("firmware").is_some_and(Value::is_object)
            && doc.get("instances").is_none())
}

fn is_motor_encoder_key(k: &str) -> bool {
    matches!(k, "encoderCapability" | "encoderBits") || k.starts_with("motorEncoder")
}

fn is_output_encoder_key(k: &str) -> bool {
    k.starts_with("outputEncoder")
}

fn is_torque_sensor_key(k: &str) -> bool {
    k == "torqueCapability" || k.starts_with("torqueSensor")
}

fn non_empty_str(v: &Value) -> Option<String> {
    v.as_str().filter(|s| !s.is_empty()).map(str::to_owned)
}

fn compress_sector_ids(mcu_def: &Value, bank_id: &str, sids: &[String]) -> Option<[String; 2]> {
    if sids.is_empty() {
        return None;
    }
    if sids.len() == 1 {
        return Some([sids[0].clone(), sids[0].clone()]);
    }
    let banks = mcu_def["memory"]["layout"]["banks"].as_array()?;
    let bank = banks
        .iter()
        .find(|b| b["id"].as_str() == Some(bank_id))
        .or_else(|| banks.first())?;
    let all_ids: Vec<&str> = bank["sectors"]
        .as_array()?
        .iter()
        .filter_map(|s| s["id"].as_str())
        .collect();
    let i0 = all_ids.iter().position(|s| *s == sids[0])?;
    let i1 = all_ids.iter().position(|s| *s == sids[sids.len() - 1])?;
    if i0 <= i1 && all_ids[i0..=i1].len() == sids.len() {
        let matches_all = all_ids[i0..=i1]
            .iter()
            .zip(sids.iter())
            .all(|(a, b)| *a == b.as_str());
        if matches_all {
            return Some([sids[0].clone(), sids[sids.len() - 1].clone()]);
        }
    }
    None
}

fn expand_sector_range(mcu_def: &Value, bank_id: &str, start_id: &str, end_id: &str) -> Vec<Value> {
    if let Some(banks) = mcu_def["memory"]["layout"]["banks"].as_array()
        && let Some(bank) = banks
            .iter()
            .find(|b| b["id"].as_str() == Some(bank_id))
            .or_else(|| banks.first())
        && let Some(sectors) = bank["sectors"].as_array()
    {
        let all_ids: Vec<&str> = sectors.iter().filter_map(|s| s["id"].as_str()).collect();
        if let (Some(i0), Some(i1)) = (
            all_ids.iter().position(|s| *s == start_id),
            all_ids.iter().position(|s| *s == end_id),
        ) {
            let (lo, hi) = if i0 <= i1 { (i0, i1) } else { (i1, i0) };
            return all_ids[lo..=hi].iter().map(|s| json!(s)).collect();
        }
    }
    if start_id == end_id {
        vec![json!(start_id)]
    } else {
        vec![json!(start_id), json!(end_id)]
    }
}

fn filter_schema_module_params(mod_id: &str, raw: &Map<String, Value>) -> Map<String, Value> {
    let catalog = crate::configuration::catalog();
    let Some(modules) = catalog["modules"].as_array() else {
        return raw.clone();
    };
    let Some(module) = modules.iter().find(|m| m["id"].as_str() == Some(mod_id)) else {
        return raw.clone();
    };
    let Some(params) = module["params"].as_array() else {
        return raw.clone();
    };
    let mut filtered = Map::new();
    for p in params {
        if let Some(key) = p["key"].as_str()
            && let Some(val) = raw.get(key)
        {
            filtered.insert(key.to_owned(), val.clone());
        }
    }
    filtered
}

fn prune_same_as_default(
    src: &Map<String, Value>,
    defaults: Option<&Map<String, Value>>,
    always_keep: &[&str],
) -> Map<String, Value> {
    let mut out = Map::new();
    for (k, v) in src {
        if always_keep.contains(&k.as_str()) {
            out.insert(k.clone(), v.clone());
            continue;
        }
        let same = defaults
            .and_then(|d| d.get(k))
            .is_some_and(|dv| dv == v);
        if !same && !v.is_null() {
            out.insert(k.clone(), v.clone());
        } else if !same && defaults.and_then(|d| d.get(k)).is_some_and(|dv| !dv.is_null()) {
            // Explicitly overridden to null when template default was non-null!
            out.insert(k.clone(), Value::Null);
        }
    }
    out
}

/// Compacts an internal normalized `rtcode` configuration into a clean ~260-line `actuator-project/v3` JSON.
pub fn compact_to_v3(raw_internal: &Value) -> Value {
    let mut internal = raw_internal.clone();
    if !is_v3(&internal) {
        crate::configuration::migrate_module_ids(&mut internal);
    } else {
        internal = expand_v3_to_internal(&internal);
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

    // 1. Decompose `hw-drivers` into actuator sensors vs board driver chips & bindings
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
                    | "motorEncoderCapability"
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
        if !motor_enc_raw.contains_key("encoderCapability")
            && let Some(legacy_cap) = obj.get("motorEncoderCapability")
        {
            motor_enc_raw.insert("encoderCapability".into(), legacy_cap.clone());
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
        &["outputEncoderCapability", "outputEncoderModel", "outputEncoderBits"],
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

    // 2. Board section (`power`, `clocks`, `peripherals`, `peripheralSettings`, `driverChips`, `bindings`)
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
        .or_else(|| drv["nominalVoltageV"].as_f64())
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
        "phaseCurrentScaleA": drv.get("phaseCurrentScale").or_else(|| drv.get("adcFullScaleCurrentA")).cloned().unwrap_or(Value::Null),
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

    // 3. Actuator section (`motor`, `reducer`, `sensors`)
    let mut motor = Map::new();
    if let Some(m_obj) = act["motor"].as_object() {
        for (k, v) in m_obj {
            if v.is_null() {
                continue;
            }
            let norm_k = match k.as_str() {
                "fluxLinkageWb" => "fluxWb",
                "peakCurrentA" => "maxCurrentA",
                other => other,
            };
            motor.insert(norm_k.to_owned(), v.clone());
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
        let est = if ratio_val <= 1.01 || (mot_rt >= 5.0 && max_out > 0.0 && max_out <= mot_rt * 5.0)
        {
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

    let actuator = json!({
        "presetId": act_id,
        "id": act_id,
        "name": act_name,
        "motor": Value::Object(motor),
        "reducer": Value::Object(reducer),
        "sensors": {
            "motorEncoder": Value::Object(motor_enc),
            "outputEncoder": Value::Object(output_enc),
            "torqueSensor": Value::Object(torque_sens)
        }
    });

    // 4. Firmware section (`modules`, compact `memory.placements`, `schedule`, custom `faultRules`, `execution`, `build`, `policy`)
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
            let cur_params = mod_val["parameters"].as_object().cloned().unwrap_or_default();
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

    let mut compact_placements = Map::new();
    if let Some(placements) = internal["memory"]["placements"].as_object() {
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
            if let Some([s0, s1]) = compress_sector_ids(&mcu_def, bank_id, &sids) {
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

    // Extract only project-customized schedule tasks & fault rules relative to empty template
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
                .is_some_and(|dt| dt == t);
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

    let default_faults = build_default_v3_faults(&internal, &[]);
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
                .is_some_and(|df| df == f);
            if !same_as_default {
                custom_faults.push(f.clone());
            }
        }
    }
    let fault_kinds_changed = cur_fault_kinds != default_fault_kinds;

    let boot_core = internal["execution"]["bootCore"]
        .as_str()
        .unwrap_or("rv32");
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
    if internal["execution"]["ipc"] != default_tpl["execution"]["ipc"]
        && internal["execution"]["ipc"].is_object()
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
            "placementMode": internal["memory"]["placementMode"].as_str().unwrap_or("unified"),
            "placements": Value::Object(compact_placements)
        },
        "schedule": compact_schedule,
        "faultRules": custom_faults,
        "execution": Value::Object(exec_compact),
        "build": Value::Object(build_compact),
        "policy": internal.get("firmwarePolicy").cloned().unwrap_or_else(|| json!({}))
    });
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
        "schema": SCHEMA_V3,
        "schemaVersion": 3,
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

/// Expands a compact `actuator-project/v3` JSON back into the full normalized internal compiler representation.
pub fn expand_v3_to_internal(v3: &Value) -> Value {
    let mut out = crate::configuration::load_empty_template();
    let board = &v3["board"];
    let actuator = &v3["actuator"];
    let firmware = &v3["firmware"];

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

    // Modern v3 projects always use configurable-v1 temperature filter policy
    let mut compat = Map::new();
    compat.insert("temperatureFilterPolicy".into(), json!("configurable-v1"));
    if let Some(c_obj) = firmware["compatibility"].as_object() {
        for (k, v) in c_obj {
            compat.insert(k.clone(), v.clone());
        }
    }
    out["compatibility"] = Value::Object(compat);

    // 1. Reconstruct `hw-platform`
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

    // 2. Reconstruct `hw-peripherals`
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

    // 3. Reconstruct `hw-drivers` from `board.driverChips`, `actuator.sensors`, and `board.bindings`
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

    // 4. Restore `algo-*` and `app-*` firmware modules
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

    // 5. Hydrate MCU static `memory.layout` & expand `sectorRange` -> `sectorIds`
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
    let mut expanded_placements = Map::new();
    if let Some(placements) = firmware["memory"]["placements"].as_object() {
        for (region, p_val) in placements {
            let bank_id = p_val["bankId"].as_str().unwrap_or("xpi0");
            let sids = if let Some(range) = p_val["sectorRange"].as_array()
                && range.len() == 2
                && let (Some(s0), Some(s1)) = (range[0].as_str(), range[1].as_str())
            {
                expand_sector_range(&mcu_def, bank_id, s0, s1)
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
    out["memory"] = json!({
        "layout": layout.clone(),
        "placementMode": placement_mode,
        "placements": Value::Object(expanded_placements)
    });

    // 6. Reconstruct `execution`, `build`, `layerVersions`, `firmwarePolicy`, `design.schedule` & `design.faultRules`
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

    // 7. Reconstruct strict-shape `catalog.actuators` & `catalog.drivers`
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

    // 8. Reconstruct baseline & custom `design.faults` now that `catalog` & `instances` are ready
    {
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
                    && let Some(inst) = instantiate_catalog_fault(&out, &faults_arr, &[], kind)
                {
                    faults_arr.push(inst);
                }
            }
        }
        out["design"]["faults"] = Value::Array(faults_arr);
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yita_100p_v3_validates_strict_and_preserves_custom_blocks() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        let yita_path = root.join("projects/YITA_100P/YITA_100P.rtcode.json");
        let raw: Value = serde_json::from_slice(
            &std::fs::read(&yita_path).expect("read YITA_100P.rtcode.json"),
        )
        .expect("parse YITA_100P.rtcode.json");
        assert!(is_v3(&raw), "YITA_100P.rtcode.json must be actuator-project/v3");

        let inspect_res = crate::cli::run(
            &[
                "inspect".into(),
                "--project".into(),
                yita_path.display().to_string(),
                "--strict".into(),
            ],
            None,
        )
        .expect("strict inspect passes on v3 YITA_100P");
        assert_eq!(inspect_res["supported"], true);
        assert_eq!(inspect_res["sourceReady"], true);

        // Verify custom block preservation when rewriting .rtlink.json & .rtscope.json
        let tmp = tempfile::tempdir().unwrap();
        let view = crate::build_view(&raw);
        let (link_p, scope_p) =
            crate::rtlink_profile::write_companion_profiles_and_notify(tmp.path(), &view, None)
                .unwrap();

        let mut link_doc: Value = serde_json::from_slice(&std::fs::read(&link_p).unwrap()).unwrap();
        link_doc["custom"]["sdo"] = json!([{"id": "user.gain", "name": "user_gain"}]);
        std::fs::write(&link_p, serde_json::to_vec_pretty(&link_doc).unwrap()).unwrap();

        let mut scope_doc: Value =
            serde_json::from_slice(&std::fs::read(&scope_p).unwrap()).unwrap();
        scope_doc["custom"]["channels"] = json!([{"id": "user_ch", "label": "自定义通道"}]);
        std::fs::write(&scope_p, serde_json::to_vec_pretty(&scope_doc).unwrap()).unwrap();

        // Re-exporting preserves user custom extensions!
        let _ = crate::rtlink_profile::write_companion_profiles_and_notify(tmp.path(), &view, None)
            .unwrap();
        let link_after: Value = serde_json::from_slice(&std::fs::read(&link_p).unwrap()).unwrap();
        let scope_after: Value = serde_json::from_slice(&std::fs::read(&scope_p).unwrap()).unwrap();
        assert_eq!(link_after["custom"]["sdo"][0]["id"], "user.gain");
        assert_eq!(scope_after["custom"]["channels"][0]["id"], "user_ch");
    }
}
