use super::*;

pub(crate) const V3_BASELINE_FAULT_KINDS: &[&str] = &[
    "phase_current",
    "bus_undervoltage",
    "bus_overvoltage",
    "encoder_electrical_offset",
    "phase_current_offset",
    "adc",
    "motor_overtemperature",
    "inverter_overtemperature",
    "timing",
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
    let next_code = crate::deployment::fault_codes::default_code(kind)
        .map(u64::from)
        .filter(|c| {
            !reserved_codes.contains(c) && !existing.iter().any(|f| f["code"].as_u64() == Some(*c))
        })
        .unwrap_or_else(|| {
            (0x2001u64..)
                .find(|c| {
                    !reserved_codes.contains(c)
                        && !existing.iter().any(|f| f["code"].as_u64() == Some(*c))
                })
                .unwrap_or(0x2001)
        });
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
    tpl["id"] = json!(uniq_id);
    tpl["code"] = json!(reason.map_or(next_code, |r| u64::from(r.code)));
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

pub(super) fn build_default_v3_faults(project: &Value, reserved_codes: &[u64]) -> Vec<Value> {
    let mut faults = Vec::new();
    for &kind in V3_BASELINE_FAULT_KINDS {
        if let Some(f) = instantiate_catalog_fault(project, &faults, reserved_codes, kind) {
            faults.push(f);
        }
    }
    faults
}
