pub use crate::runtime_configuration::runtime_configuration;
use serde_json::{Value, json};

pub(crate) fn assembly_configuration(assembly: &Value) -> Value {
    let mut configuration = assembly.clone();
    if let Some(fields) = configuration.as_object_mut() {
        fields.remove("manufacturer");
    }
    configuration
}

pub fn max_output_speed_rad_s(project: &Value) -> Result<f64, String> {
    let actuator = active_equipment(project, "actuators");
    let positive = |value: &Value| {
        value
            .as_f64()
            .filter(|value| value.is_finite() && *value > 0.0)
    };
    let rpm =
        positive(&actuator["motor"]["maxSpeedRpm"]).ok_or("请填写当前执行器的电机最高转速")?;
    let ratio = positive(&actuator["reducer"]["ratio"])
        .filter(|ratio| *ratio >= 1.0)
        .ok_or("请填写当前执行器的减速比(不小于 1)")?;
    let limit = (rpm / ratio) * (std::f64::consts::PI / 30.0);
    if !limit.is_finite() || limit <= 0.0 || limit > f32::MAX as f64 || (limit as f32) == 0.0 {
        return Err("当前关节模组的输出轴速度上限无效".into());
    }
    Ok(limit)
}

pub fn speed_loop_limit_rad_s(project: &Value, output_axis: bool) -> Result<f64, String> {
    if output_axis {
        return max_output_speed_rad_s(project);
    }
    let actuator = active_equipment(project, "actuators");
    let limit = actuator["motor"]["maxSpeedRpm"]
        .as_f64()
        .filter(|rpm| rpm.is_finite() && *rpm > 0.0)
        .ok_or("请填写当前执行器的电机最高转速")?
        * (std::f64::consts::PI / 30.0);
    if !limit.is_finite() || limit <= 0.0 || limit > f32::MAX as f64 || (limit as f32) == 0.0 {
        return Err("当前关节模组的电机轴速度上限无效".into());
    }
    Ok(limit)
}

pub fn active_equipment<'a>(project: &'a Value, group: &str) -> &'a Value {
    let catalog = &project["catalog"];
    let assembly = catalog["assemblies"].as_array().and_then(|items| {
        items
            .iter()
            .find(|a| a["id"] == catalog["activeAssemblyId"])
    });
    let (key, member) = if group == "actuators" {
        ("activeActuatorId", "actuatorId")
    } else {
        ("activeDriverId", "driverId")
    };
    let id = catalog[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| assembly.and_then(|a| a[member].as_str()));
    catalog[group]
        .as_array()
        .and_then(|items| items.iter().find(|a| a["id"].as_str() == id))
        .unwrap_or(&Value::Null)
}

pub fn configuration_fingerprint(project: &Value) -> String {
    let shelf = &project["catalog"];
    let assembly = shelf["assemblies"]
        .as_array()
        .and_then(|items| items.iter().find(|a| a["id"] == shelf["activeAssemblyId"]))
        .unwrap_or(&Value::Null);
    let catalog = json!({"activeAssemblyId":shelf["activeAssemblyId"].as_str().unwrap_or(""),
        "activeActuatorId":shelf["activeActuatorId"].as_str().filter(|s|!s.is_empty()).or(assembly["actuatorId"].as_str()).unwrap_or(""),
        "activeDriverId":shelf["activeDriverId"].as_str().filter(|s|!s.is_empty()).or(assembly["driverId"].as_str()).unwrap_or(""),
        "assembly":assembly_configuration(assembly),"actuator":active_equipment(project,"actuators"),"driver":active_equipment(project,"drivers")});
    let mut layers = json!({});
    for layer in ["hw", "algo", "app"] {
        let id = project["layerVersions"]["selected"][layer]
            .as_str()
            .unwrap_or("");
        let mut value = json!({"selectedId":id});
        if let Some(release) = project["layerVersions"]["releases"]
            .as_array()
            .and_then(|a| a.iter().find(|r| r["id"] == id && r["layer"] == layer))
        {
            for field in ["version", "interfaceVersion", "requires"] {
                if let Some(v) = release.get(field) {
                    value[field] = v.clone();
                }
            }
        }
        layers[layer] = value;
    }
    let mut value = json!({"layerVersions":layers});
    for field in [
        "firmwarePolicy",
        "schemaVersion",
        "target",
        "instances",
        "build",
        "design",
        "memory",
        "execution",
    ] {
        if let Some(v) = project.get(field) {
            value[field] = v.clone();
        }
    }
    if !shelf.is_null() {
        value["catalog"] = catalog;
    }
    let mut hash = 0xcbf29ce484222325u64;
    for unit in canonical(&value).encode_utf16() {
        hash = (hash ^ u64::from(unit)).wrapping_mul(0x100000001b3);
    }
    format!("cfg2-{hash:016x}")
}

pub fn canonical(value: &Value) -> String {
    match value {
        Value::Array(items) => format!(
            "[{}]",
            items.iter().map(canonical).collect::<Vec<_>>().join(",")
        ),
        Value::Object(items) => {
            let mut keys: Vec<_> = items.keys().collect();
            keys.sort_by_cached_key(|s| s.encode_utf16().collect::<Vec<_>>());
            format!(
                "{{{}}}",
                keys.iter()
                    .map(|key| format!(
                        "{}:{}",
                        serde_json::to_string(key).unwrap(),
                        canonical(&items[*key])
                    ))
                    .collect::<Vec<_>>()
                    .join(",")
            )
        }
        Value::Number(number) => ryu_js::Buffer::new()
            .format(number.as_f64().unwrap())
            .into(),
        _ => value.to_string(),
    }
}
