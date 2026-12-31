use super::configuration;
use serde_json::{Value, json};
use std::collections::HashSet;

fn matching_board<'a>(config: &Value, driver_idx: usize, boards: &'a [Value]) -> Option<&'a Value> {
    let target = &config["target"];
    let driver = &config["catalog"]["drivers"][driver_idx];
    let mcu = target["mcu"]
        .as_str()
        .filter(|v| !v.is_empty())
        .or_else(|| driver["mcu"].as_str())
        .map(configuration::canonical_mcu);
    let board_name = target["board"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| driver["board"].as_str());
    let mut compatible = boards.iter().filter(|board| {
        mcu.is_none()
            || board["driver"]["mcu"]
                .as_str()
                .map(configuration::canonical_mcu)
                == mcu
    });
    if let Some(found) = compatible
        .clone()
        .find(|board| driver["id"].as_str().is_some_and(|id| board["id"] == id))
    {
        return Some(found);
    }
    if let Some(name) = board_name {
        return compatible.find(|board| {
            board["driver"]["board"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
        });
    }
    let only = compatible.next()?;
    (mcu.is_some() && compatible.next().is_none()).then_some(only)
}

fn variant<'a>(variants: &'a Value, key: &str) -> Option<&'a Value> {
    variants
        .as_object()?
        .iter()
        .find(|(id, _)| id.eq_ignore_ascii_case(key))
        .map(|(_, v)| v)
}

fn positive(cfg: &Value, base: &Value, field: &str) -> Result<f64, String> {
    cfg.get(field)
        .unwrap_or(&base[field])
        .as_f64()
        .filter(|n| *n > 0.)
        .ok_or_else(|| format!("无效的执行器采样参数 {field}"))
}

pub(in crate::service::mutations) fn configure(
    config: &mut Value,
    driver_idx: usize,
    boards: &[Value],
    asset: &Value,
    cfg: &Value,
) -> Result<bool, String> {
    let sensor = asset["sensors"]["torque"].as_str().unwrap_or("").trim();
    let Some(board) =
        matching_board(config, driver_idx, boards).filter(|b| b["actuatorBindings"].is_object())
    else {
        return Ok(boards.iter().any(|b| {
            variant(&b["actuatorBindings"]["torqueSensors"], sensor)
                .is_some_and(|v| v["parameters"]["torqueCapability"] == "present")
        }));
    };
    let bindings = &board["actuatorBindings"];
    let gate_key = cfg["gateDriver"]
        .as_str()
        .or_else(|| bindings["defaultGateDriver"].as_str())
        .unwrap_or("");
    let sensor_key = if sensor.is_empty() {
        bindings["defaultTorqueSensor"].as_str().unwrap_or("")
    } else {
        sensor
    };
    let gate = variant(&bindings["gateDrivers"], gate_key)
        .ok_or_else(|| format!("当前驱动板未定义栅极驱动器 {gate_key}"))?;
    let torque = variant(&bindings["torqueSensors"], sensor_key)
        .ok_or_else(|| format!("当前板卡未定义力矩传感器 {sensor_key}"))?;
    for entry in [gate, torque] {
        if !entry["parameters"].is_object() || !entry["resources"].is_array() {
            return Err("驱动板预设缺少驱动参数或外设资源".into());
        }
    }
    let has_tq = torque["parameters"]["torqueCapability"] == "present";
    let base = &board["driver"];
    let shunt = positive(cfg, base, "shuntResistanceOhm")?;
    let amp = positive(cfg, base, "currentAmplifierGain")?;
    let scale = if cfg.get("phaseCurrentScale").is_some() {
        positive(cfg, base, "phaseCurrentScale")?
    } else {
        1.0 / (shunt * amp)
    };
    let gain = 1.0 / scale;
    if !gain.is_finite() || gain <= 0. || !scale.is_finite() {
        return Err("执行器采样增益无效".into());
    }
    if let Some(driver) = config["catalog"]["drivers"]
        .as_array_mut()
        .and_then(|a| a.get_mut(driver_idx))
    {
        driver["shuntResistanceOhm"] = json!(shunt);
        driver["currentAmplifierGain"] = json!(amp);
        driver["phaseCurrentScale"] = json!(scale);
        for key in ["busVoltageScale", "terminalVoltageScale"] {
            if let Some(v) = cfg.get(key).and_then(Value::as_f64).filter(|n| *n > 0.) {
                driver[key] = json!(v);
            } else if !base[key].is_null() {
                driver[key] = base[key].clone();
            }
        }
        for key in ["busVoltageMinV", "busVoltageMaxV"] {
            if driver[key].is_null() {
                driver[key] = base[key].clone();
            }
        }
        for key in ["ratedCurrentA", "maxCurrentA"] {
            if let Some(i) = asset["motor"][key].as_f64() {
                driver[key] = json!(i);
            }
        }
    }
    let resolved_board = if board["id"] == "fftai"
        && let Some(raw_id) = asset["id"].as_str().filter(|id| id.starts_with("neo_"))
    {
        Some((
            crate::service::fields::canonical_neo_board_id(raw_id).to_owned(),
            crate::service::fields::canonical_neo_board_name(
                asset["name"].as_str().unwrap_or(raw_id),
            )
            .to_owned(),
        ))
    } else if board["id"] == "ytd-hpm5e3y"
        && let Some(raw_id) = asset["id"].as_str().filter(|id| id.starts_with("yita_"))
    {
        Some((
            raw_id.to_owned(),
            asset["name"].as_str().unwrap_or(raw_id).to_owned(),
        ))
    } else {
        None
    };
    if let Some((board_id, board_name)) = resolved_board {
        let catalog = &mut config["catalog"];
        let old_id = catalog["drivers"][driver_idx]["id"].clone();
        catalog["drivers"][driver_idx]["id"] = json!(board_id);
        catalog["drivers"][driver_idx]["name"] = json!(board_name);
        catalog["activeDriverId"] = json!(board_id);
        if let Some(assemblies) = catalog["assemblies"].as_array_mut() {
            for a in assemblies.iter_mut().filter(|a| a["driverId"] == old_id) {
                a["driverId"] = json!(board_id);
            }
        }
    }
    let hw = &mut config["instances"]["hw-peripherals"]["parameters"];
    hw["currentGain"] = json!(gain);
    if hw["resources"].is_null() {
        hw["resources"] = json!([]);
    }
    if let Some(resources) = hw["resources"].as_array_mut() {
        let managed: HashSet<_> = ["gateDrivers", "torqueSensors"]
            .into_iter()
            .filter_map(|group| bindings[group].as_object())
            .flat_map(|group| group.values())
            .filter_map(|v| v["resources"].as_array())
            .flatten()
            .filter_map(|r| r["id"].as_str())
            .collect();
        resources.retain(|r| !r["id"].as_str().is_some_and(|id| managed.contains(id)));
        for item in resources
            .iter_mut()
            .filter(|r| r["preset"] == "phase-current")
        {
            item["settings"]["currentGain"] = json!(gain);
        }
        let default_motor_ntc_div = base["hardware"]["hw-peripherals"]["resources"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|r| {
                matches!(
                    r["id"].as_str(),
                    Some("common-temperature" | "motor-temperature")
                )
            })
            .and_then(|r| r["settings"]["dividerOhm"].as_f64())
            .filter(|n| *n > 0.);
        if let Some(divider) = cfg["motorNtcDividerOhm"]
            .as_f64()
            .filter(|n| *n > 0.)
            .or(default_motor_ntc_div)
        {
            for item in resources.iter_mut().filter(|r| {
                matches!(
                    r["id"].as_str(),
                    Some("common-temperature" | "motor-temperature")
                )
            }) {
                item["settings"]["dividerOhm"] = json!(divider);
            }
        }
        for variant in [gate, torque] {
            resources.extend(
                variant["resources"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .cloned(),
            );
        }
    }
    let drivers = &mut config["instances"]["hw-drivers"]["parameters"];
    for patch in [
        &bindings["driverParameters"],
        &gate["parameters"],
        &cfg["gateDriverParameters"],
        &torque["parameters"],
    ] {
        if let Some(params) = patch.as_object() {
            for (key, value) in params {
                drivers[key] = value.clone();
            }
        }
    }
    if has_tq && let Some(gain) = cfg["torqueSensorGain"].as_f64() {
        drivers["torqueSensorGain"] = json!(gain);
    }
    Ok(has_tq)
}
