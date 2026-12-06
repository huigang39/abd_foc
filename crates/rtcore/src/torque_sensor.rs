use serde_json::Value;

pub const SAMPLE_PERIOD_US: u32 = 1000;
pub const FRESHNESS_US: u32 = 5000;

pub fn migrate_configuration(project: &mut Value) {
    if let Some(provenance) = project.get_mut("provenance").and_then(Value::as_object_mut) {
        provenance.retain(|key, _| {
            !matches!(
                key.as_str(),
                "bsp-drivers.torqueSensorZeroNm"
                    | "bsp-drivers.torqueSensorRateHz"
                    | "bsp-drivers.torqueSensorTimeoutUs"
            )
        });
    }
    fn drivers(parameters: &mut Value) {
        if let Some(map) = parameters.as_object_mut() {
            if map.remove("torqueSensorDirection").as_ref().and_then(Value::as_str) == Some("negative") {
                let gain = map.get("torqueSensorGain").and_then(Value::as_f64).unwrap_or(1.0);
                map.insert("torqueSensorGain".into(), Value::from(-gain.abs()));
            }
            for key in [
                "torqueSensorZeroNm",
                "torqueSensorRateHz",
                "torqueSensorTimeoutUs",
            ] {
                map.remove(key);
            }
        }
    }
    if let Some(p) = project.pointer_mut("/instances/bsp-drivers/parameters") {
        drivers(p);
    }
    if let Some(boards) = project
        .pointer_mut("/catalog/drivers")
        .and_then(Value::as_array_mut)
    {
        for board in boards {
            if let Some(p) = board.pointer_mut("/hardware/bsp-drivers") {
                drivers(p);
            }
        }
    }
    if let Some(children) = project
        .pointer_mut("/instances/alg-filter/parameters/children")
        .and_then(Value::as_array_mut)
    {
        children.retain(|c| c["type"] != "load_torque_notch");
    }
    if let Some(children) = project
        .pointer_mut("/instances/alg-compensator/parameters/children")
        .and_then(Value::as_array_mut)
    {
        for child in children {
            if matches!(child["type"].as_str(), Some("friction" | "torque_harmonic"))
                && let Some(parameters) = child["parameters"].as_object_mut()
            {
                parameters.retain(|key, _| key == "gain");
            }
        }
    }
}


