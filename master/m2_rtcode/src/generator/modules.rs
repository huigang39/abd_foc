use super::{array, catalog, text};
use serde_json::{Value, json};

pub fn actuator(project: &Value) -> &Value {
    let catalog = &project["catalog"];
    let mut id = &catalog["activeActuatorId"];
    if text(id).is_empty()
        && let Some(assembly) = array(&catalog["assemblies"])
            .iter()
            .find(|assembly| assembly["id"] == catalog["activeAssemblyId"])
    {
        id = &assembly["actuatorId"];
    }
    array(&catalog["actuators"])
        .iter()
        .find(|item| &item["id"] == id)
        .unwrap_or(&Value::Null)
}

pub fn finite(value: &Value, label: &str) -> Result<f64, String> {
    value
        .as_f64()
        .filter(|value| value.is_finite() && (*value as f32).is_finite())
        .ok_or_else(|| format!("{label}必须为有限 float 数值"))
}

fn positive(value: &Value, label: &str) -> Result<f64, String> {
    let number = finite(value, label)?;
    if number <= 0.0 {
        Err(format!("{label}必须为已配置的正数"))
    } else {
        Ok(number)
    }
}

pub fn motion_loops(parameters: &Value) -> Vec<String> {
    array(&catalog()["motionLoops"])
        .iter()
        .filter(|spec| {
            if let Some(explicit) = parameters["controlLoops"].as_array() {
                return explicit.contains(&spec["id"]);
            }
            array(&parameters["supportedModes"]).contains(&spec["mode"])
                || array(&spec["keys"])
                    .iter()
                    .any(|key| !parameters[text(key)].is_null())
        })
        .map(|spec| text(&spec["id"]).to_string())
        .collect()
}

pub fn motion_current_limit(project: &Value) -> Result<f64, String> {
    Ok(
        positive(&actuator(project)["motor"]["maxCurrentA"], "电机峰值相电流")?.min(positive(
            &crate::model::active_equipment(project, "drivers")["maxCurrentA"],
            "驱动器峰值相电流",
        )?),
    )
}

pub fn motion_supported_modes(project: &Value) -> Vec<Value> {
    let loops = motion_loops(&project["instances"]["algo-control"]["parameters"]);
    let mut modes = vec![json!("current")];
    for spec in array(&catalog()["motionLoops"]) {
        if loops.iter().any(|id| id == text(&spec["id"])) {
            modes.push(spec["mode"].clone());
        }
    }
    if super::enabled(project, "algo-calibration") {
        modes.push(json!("calibration"));
    }
    modes
}
