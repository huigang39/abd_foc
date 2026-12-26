use super::*;

pub(crate) fn instantiate_catalog_fault(
    project: &Value,
    existing: &[Value],
    kind: &str,
) -> Option<Value> {
    if crate::firmware_policy::fault_prerequisite_reason(project, kind).is_some() {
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
    let reason = crate::deployment::calibration_faults::reason(kind);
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
    let title = crate::deployment::calibration_faults::title(
        kind,
        crate::configuration::label(&preset["title"]),
    )
    .to_owned();
    let mut uniq_name = title.clone();
    let mut nm_idx = 2u32;
    while existing
        .iter()
        .any(|f| f["name"].as_str() == Some(&uniq_name))
    {
        uniq_name = format!("{title} {nm_idx}");
        nm_idx += 1;
    }
    if let Some(obj) = tpl.as_object_mut() {
        obj.remove("code");
        obj.remove("severity");
    }
    tpl["id"] = json!(uniq_id);
    tpl["name"] = json!(uniq_name);
    tpl["description"] = json!(reason.map_or_else(
        || crate::firmware_policy::fault_description(kind),
        |r| r.message
    ));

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
        "overvelocity" => {
            if tpl["detection"]["maxVelocityRadS"].is_null() {
                let default_rad_s = act["motor"]["maxVelocityRpm"]
                    .as_f64()
                    .zip(act["reducer"]["ratio"].as_f64().filter(|r| *r > 0.0))
                    .map(|(rpm, ratio)| {
                        let out_rad_s = (rpm * std::f64::consts::TAU / 60.0) / ratio;
                        ((out_rad_s * 1.15 * 2.0).round() / 2.0).max(1.0)
                    })
                    .unwrap_or(25.0);
                tpl["detection"]["maxVelocityRadS"] = json!(default_rad_s);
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

pub(crate) fn build_default_faults(project: &Value) -> Vec<Value> {
    let mut faults = Vec::new();
    for cf in &*crate::deployment::fault_codes::CANONICAL_FAULTS {
        if !crate::deployment::calibration_faults::applicable(project, &cf.kind) {
            continue;
        }
        if let Some(f) = instantiate_catalog_fault(project, &faults, &cf.kind) {
            faults.push(f);
        }
    }
    faults
}

pub(crate) fn sync_default_faults(project: &mut Value, previous_defaults: &[Value]) {
    let next_defaults = build_default_faults(project);
    let mut faults = project["design"]["faults"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    for rule in &mut faults {
        let Some(kind) = rule["detection"]["kind"].as_str() else {
            continue;
        };
        let was_default = previous_defaults
            .iter()
            .find(|d| d["detection"]["kind"].as_str() == Some(kind))
            .is_some_and(|d| d["detection"] == rule["detection"]);
        if was_default
            && let Some(next) = next_defaults
                .iter()
                .find(|d| d["detection"]["kind"].as_str() == Some(kind))
        {
            rule["detection"] = next["detection"].clone();
        }
    }
    for next in next_defaults {
        let Some(kind) = next["detection"]["kind"].as_str() else {
            continue;
        };
        let existed_before = previous_defaults
            .iter()
            .any(|d| d["detection"]["kind"].as_str() == Some(kind));
        let already_present = faults
            .iter()
            .any(|f| f["detection"]["kind"].as_str() == Some(kind));
        if !existed_before && !already_present {
            faults.push(next);
        }
    }
    project["design"]["faults"] = Value::Array(faults);
}
