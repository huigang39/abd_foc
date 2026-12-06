use serde_json::{Value, json};

pub fn initialize(project: &mut Value) {
    if project.pointer("/compatibility/temperatureFilterPolicy").and_then(Value::as_str) == Some("configurable-v1") { return; }
    let Some(instance) = project.pointer_mut("/instances/alg-filter") else { return };
    if !instance["parameters"]["children"].is_array() {
        instance["parameters"]["children"] = json!([]);
    }
    let mut added = false;
    let children = instance["parameters"]["children"].as_array_mut().unwrap();
    for (kind, name) in [("motor_temperature_low_pass", "电机温度低通"), ("inverter_temperature_low_pass", "逆变器温度低通")] {
        if !children.iter().any(|child| child["type"] == kind) {
            added = true;
            children.push(json!({"id":kind,"type":kind,"name":name,"compiled":true,"enabled":true,"routing":{},"parameters":{"cutoffHz":0.8}}));
        }
    }
    if added {
        instance["enabled"] = json!(true);
        instance["runtimeEnabled"] = json!(true);
    }
    if !project["compatibility"].is_object() { project["compatibility"] = json!({}); }
    project["compatibility"]["temperatureFilterPolicy"] = json!("configurable-v1");
}

pub fn time_constant_us(project: &Value, kind: &str) -> Result<u32, String> {
    let instance = &project["instances"]["alg-filter"];
    if instance["enabled"] != true || instance["runtimeEnabled"] != true { return Ok(0); }
    let children = crate::configuration::items(&instance["parameters"]["children"]);
    let active: Vec<_> = children.iter().filter(|child| child["type"] == kind && child["compiled"] == true && child["enabled"] == true).collect();
    if active.len() > 1 { return Err("同一温度只允许启用一个低通滤波器。".into()); }
    let Some(child) = active.first() else { return Ok(0) };
    let limit = crate::schedule::temperature_frequency_hz(project)? * 0.45;
    let hz = child["parameters"]["cutoffHz"].as_f64()
        .filter(|hz| hz.is_finite() && *hz >= 0.001 && *hz <= limit)
        .ok_or_else(|| format!("温度滤波截止频率应在 0.001～{limit} Hz。"))?;
    Ok((1_000_000.0 / (std::f64::consts::TAU * hz)).round().max(1.0) as u32)
}


