use serde_json::{Value, json};

pub const MAX_US: u32 = 0x7fff_ffff;

pub fn milliseconds_to_us(value: &Value, allow_zero: bool) -> Result<u32, String> {
    let us = value.as_f64().unwrap_or(f64::NAN) * 1000.0;
    if !us.is_finite()
        || us < if allow_zero { 0.0 } else { 1.0 }
        || us > MAX_US as f64
        || (us - us.round()).abs() > 0.000001
    {
        return Err("时间精度为 1 μs，最大 2147.483647 s；超时时间必须大于零。".into());
    }
    Ok(us.round() as u32)
}

pub fn resolve(project: &Value, kind: &str, key: &str, default_us: u32) -> Result<u32, String> {
    let mut faults = project["design"]["faults"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| f["detection"]["kind"] == kind);
    let Some(fault) = faults.next() else {
        return Ok(default_us);
    };
    if faults.next().is_some() {
        return Err("同一故障不能重复添加。".into());
    }
    match fault["detection"].get(key) {
        Some(value) => milliseconds_to_us(value, key == "failureDurationMs"),
        None => Ok(default_us),
    }
}

pub fn initialize(project: &mut Value) {
    let driver = &project["instances"]["bsp-drivers"]["parameters"];
    let motor = driver["motorEncoderTimeoutUs"].as_f64().unwrap_or(1000.0) / 1000.0;
    let output = driver["outputEncoderTimeoutUs"].as_f64().unwrap_or(1000.0) / 1000.0;
    for fault in project
        .pointer_mut("/design/faults")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
    {
        let defaults: &[(&str, f64)] = match fault["detection"]["kind"].as_str().unwrap_or("") {
            "encoder_timeout" => &[("motorTimeoutMs", motor), ("outputTimeoutMs", output)],
            "torque_timeout" => &[(
                "timeoutMs",
                crate::torque_sensor::FRESHNESS_US as f64 / 1000.0,
            )],
            "encoder_checksum" | "torque_checksum" => &[("failureDurationMs", 0.0)],
            _ => &[],
        };
        if let Some(detection) = fault["detection"].as_object_mut() {
            for &(key, value) in defaults {
                detection.entry(key).or_insert(json!(value));
            }
        }
    }
}


