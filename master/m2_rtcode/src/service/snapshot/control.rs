use super::*;

pub(super) fn loop_rates(config: &Value) -> Value {
    let pwm = &config["instances"]["hw-peripherals"]["parameters"];
    let control = &config["instances"]["algo-control"]["parameters"];
    let divider = |value: &Value| value.as_f64().unwrap_or(1.0).max(1.0);
    let current_hz =
        pwm["pwmHz"].as_f64().unwrap_or(20_000.0) / divider(&pwm["currentLoopDivider"]);
    let ctrl_base_hz =
        crate::schedule::background_frequency_hz(config, "control").unwrap_or(4000.0);
    let torque_hz = if crate::control_loops::selected(config, "torque") {
        ctrl_base_hz / divider(&control["torqueDivider"])
    } else {
        ctrl_base_hz
    };
    let velocity_hz = torque_hz / divider(&control["velocityDivider"]);
    json!({
        "currentHz": current_hz,
        "controlBaseHz": ctrl_base_hz,
        "velocityHz": velocity_hz,
        "positionHz": velocity_hz / divider(&control["positionDivider"]),
        "pdHz": torque_hz / divider(&control["pdDivider"]),
        "torqueHz": torque_hz
    })
}

fn compensator<'a>(config: &'a Value, kind: &str) -> Option<&'a Value> {
    configuration::items(&config["instances"]["algo-compensator"]["parameters"]["children"])
        .iter()
        .find(|child| child["type"] == kind)
}

fn active(child: &Value) -> bool {
    child["compiled"] != false && child["enabled"] == true
}

pub(super) fn current_loop_extras(config: &Value) -> Value {
    let child = compensator(config, "angle_delay");
    let cycles = child
        .and_then(|c| c["parameters"]["delayCycles"].as_f64())
        .unwrap_or(1.5);
    json!({"angleDelayEnabled": child.is_some_and(active), "angleDelayCycles": cycles})
}

pub(super) fn current_sampling_extras(config: &Value) -> Value {
    let child = compensator(config, "current_calibration");
    let params = child.map(|c| &c["parameters"]).unwrap_or(&Value::Null);
    let duration = &config["instances"]["hw-peripherals"]["parameters"]["adcOffsetDurationMs"];
    json!({
        "captureOnEnable": child.is_some_and(active) && params["captureOnEnable"] == true,
        "offsetDurationMs": duration.as_f64().unwrap_or(51.2),
        "pwmEnabled": params["pwmEnabled"].as_bool().unwrap_or(false),
        "pwmDutyPercent": params["pwmDutyPercent"].as_f64().unwrap_or(50.0)
    })
}

pub(super) fn observer_selections(config: &Value) -> Value {
    let mut sels = Vec::new();
    if crate::sensorless::selection(config) != "none" {
        sels.push(json!("sensorless"));
    }
    if config["instances"]["algo-observer"]["parameters"]["children"]
        .as_array()
        .is_some_and(|arr| {
            arr.iter().any(|c| {
                c["type"].as_str() == Some("torque_dob") && c["compiled"].as_bool() != Some(false)
            })
        })
    {
        sels.push(json!("torque_dob"));
    }
    Value::Array(sels)
}

pub(super) fn compiled_children(config: &Value) -> Value {
    let mut map = serde_json::Map::new();
    for mid in ["algo-filter", "algo-compensator", "algo-observer"] {
        let types: Vec<Value> = config["instances"][mid]["parameters"]["children"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| c["compiled"].as_bool() != Some(false))
            .filter_map(|c| c["type"].as_str())
            .filter(|ty| {
                !(mid == "algo-compensator" && matches!(*ty, "angle_delay" | "current_calibration"))
            })
            .map(|s| json!(s))
            .collect();
        map.insert(mid.to_owned(), Value::Array(types));
    }
    Value::Object(map)
}

pub(super) fn calibration_features(config: &Value) -> Value {
    let procs: Vec<&str> = config["instances"]["algo-calibration"]["parameters"]["procedures"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let mut feats = Vec::new();
    if procs.contains(&"motor_encoder_nonlinear") || procs.contains(&"output_encoder_nonlinear") {
        feats.push(json!("nonlinear"));
    }
    if procs.contains(&"electrical_zero") {
        feats.push(json!("electrical_zero"));
    }
    if procs.contains(&"friction") {
        feats.push(json!("friction"));
    }
    if procs.contains(&"harmonic_reducer_torque_ripple") {
        feats.push(json!("harmonic_reducer_torque_ripple"));
    }
    Value::Array(feats)
}

pub(super) fn actuator_sensors(config: &Value) -> Value {
    let hw_drv = &config["instances"]["hw-drivers"]["parameters"];
    let mut sens = Vec::new();
    if hw_drv["encoderCapability"].as_str() == Some("present") {
        sens.push(json!("encoder"));
    }
    if hw_drv["torqueCapability"].as_str() == Some("present") {
        sens.push(json!("torque"));
    }
    Value::Array(sens)
}

pub(super) fn canfd_config(config: &Value) -> Value {
    let dp = &config["design"]["protocol"];
    json!({
        "nodeId": dp["nodeId"].as_u64().filter(|n| (1..=31).contains(n)).unwrap_or(1),
        "nominalBitrate": dp["bitrate"].as_u64().filter(|b| matches!(*b, 500_000 | 1_000_000)).unwrap_or(1_000_000),
        "dataBitrate": dp["dataBitrate"].as_u64().filter(|b| matches!(*b, 1_000_000 | 2_000_000 | 4_000_000 | 5_000_000)).unwrap_or(4_000_000)
    })
}
