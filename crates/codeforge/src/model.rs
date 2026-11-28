pub use crate::runtime_configuration::runtime_configuration;
use serde_json::{Value, json};
use std::borrow::Cow;

pub fn with_legacy_neo_irq_timing(project: &Value) -> Cow<'_, Value> {
    if project["build"]["firmwareTarget"] != "neo75h-kw-v1"
        || project["target"]["mcu"] != "STM32H745IIK6"
        || project["target"]["board"] != "NEO"
    {
        return Cow::Borrowed(project);
    }
    let Some(parameters) = project["instances"]["app-scheduler"]["parameters"].as_object() else {
        return Cow::Borrowed(project);
    };
    if (parameters.contains_key("controlIrqBudgetUs")
        || parameters.contains_key(rtcore::control_timing::BUDGET_PERCENT))
        && (parameters.contains_key("controlIrqIntervalLimitUs")
            || parameters.contains_key(rtcore::control_timing::INTERVAL_PERCENT))
    {
        return Cow::Borrowed(project);
    }
    let mut migrated = project.clone();
    let parameters = migrated["instances"]["app-scheduler"]["parameters"]
        .as_object_mut()
        .unwrap();
    if !parameters.contains_key(rtcore::control_timing::BUDGET_PERCENT) {
        parameters.entry("controlIrqBudgetUs").or_insert(json!(40));
    }
    if !parameters.contains_key(rtcore::control_timing::INTERVAL_PERCENT) {
        parameters
            .entry("controlIrqIntervalLimitUs")
            .or_insert(json!(75));
    }
    Cow::Owned(migrated)
}

pub(crate) fn assembly_configuration(assembly: &Value) -> Value {
    let mut configuration = assembly.clone();
    if let Some(fields) = configuration.as_object_mut() {
        fields.remove("manufacturer");
    }
    configuration
}

pub(crate) fn remove_measurements(project: &mut Value) {
    if let Some(fields) = project.as_object_mut() {
        fields.remove("performance");
    }
    if let Some(catalog) = project.get_mut("catalog").and_then(Value::as_object_mut) {
        catalog.remove("assemblyReports");
    }
}

pub fn max_output_speed_rad_s(project: &Value) -> Result<f64, String> {
    let actuator = active_equipment(project, "actuators");
    let positive = |value: &Value| {
        value
            .as_f64()
            .filter(|value| value.is_finite() && *value > 0.0)
    };
    let rpm =
        positive(&actuator["motor"]["maxSpeedRpm"]).ok_or("请填写当前执行器的电机最高转速。")?;
    let ratio = positive(&actuator["reducer"]["ratio"])
        .filter(|ratio| *ratio >= 1.0)
        .ok_or("请填写当前执行器的减速比（不小于 1）。")?;
    let limit = (rpm / ratio) * (std::f64::consts::PI / 30.0);
    if !limit.is_finite() || limit <= 0.0 || limit > f32::MAX as f64 || (limit as f32) == 0.0 {
        return Err("当前关节模组的输出轴速度上限无效。".into());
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
        .ok_or("请填写当前执行器的电机最高转速。")?
        * (std::f64::consts::PI / 30.0);
    if !limit.is_finite() || limit <= 0.0 || limit > f32::MAX as f64 || (limit as f32) == 0.0 {
        return Err("当前关节模组的电机速度上限无效。".into());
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
    let migrated = with_legacy_neo_irq_timing(project);
    let project = migrated.as_ref();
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
    for layer in ["hardware", "foc", "app"] {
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_neo_irq_timing_only_fills_missing_keys_on_the_known_target() {
        let original = json!({
            "build":{"firmwareTarget":"neo75h-kw-v1"},
            "target":{"mcu":"STM32H745IIK6","board":"NEO"},
            "instances":{"app-scheduler":{"parameters":{"profilingEnabled":true,"eventLogEnabled":false}}}
        });
        let migrated = with_legacy_neo_irq_timing(&original).into_owned();
        assert_eq!(
            migrated["instances"]["app-scheduler"]["parameters"]["controlIrqBudgetUs"],
            40
        );
        assert_eq!(
            migrated["instances"]["app-scheduler"]["parameters"]["controlIrqIntervalLimitUs"],
            75
        );
        assert_eq!(
            migrated["instances"]["app-scheduler"]["parameters"]["eventLogEnabled"],
            false
        );
        assert!(
            original["instances"]["app-scheduler"]["parameters"]
                .get("controlIrqBudgetUs")
                .is_none()
        );
        assert_eq!(
            configuration_fingerprint(&original),
            configuration_fingerprint(&migrated)
        );
        assert!(matches!(
            with_legacy_neo_irq_timing(&migrated),
            Cow::Borrowed(_)
        ));
        for explicit in [Value::Null, json!("40"), json!(0), json!(35)] {
            let mut project = original.clone();
            project["instances"]["app-scheduler"]["parameters"]["controlIrqBudgetUs"] =
                explicit.clone();
            let actual = with_legacy_neo_irq_timing(&project);
            assert_eq!(
                actual["instances"]["app-scheduler"]["parameters"]["controlIrqBudgetUs"],
                explicit
            );
            assert_eq!(
                actual["instances"]["app-scheduler"]["parameters"]["controlIrqIntervalLimitUs"],
                75
            );
        }
        for (section, key, value) in [
            ("build", "firmwareTarget", ""),
            ("target", "mcu", "STM32H743"),
            ("target", "board", "OTHER"),
        ] {
            let mut project = original.clone();
            project[section][key] = json!(value);
            assert!(matches!(
                with_legacy_neo_irq_timing(&project),
                Cow::Borrowed(_)
            ));
        }
        let mut malformed = original.clone();
        malformed["instances"]["app-scheduler"]["parameters"] = Value::Null;
        assert!(matches!(
            with_legacy_neo_irq_timing(&malformed),
            Cow::Borrowed(_)
        ));
    }
    #[test]
    fn json_numbers_match_javascript() {
        assert_eq!(
            canonical(&json!([1.0, 1e-7, 1e-6, -0.0, 1e21])),
            "[1,1e-7,0.000001,0,1e+21]"
        );
    }

    #[test]
    fn parsed_neo_bandwidths_keep_the_browser_fingerprints() {
        for (decimal, browser_fingerprint) in [
            ("1000.0000306883219", "cfg2-031364e8eef9d6de"),
            ("1000.000030688322", "cfg2-ef8e7a295dbf143e"),
        ] {
            let bandwidth = serde_json::from_str::<Value>(decimal).unwrap();
            let project = json!({
                "schemaVersion": 2, "target": {}, "build": {}, "design": {}, "catalog": {},
                "instances": {"foc-current": {"parameters": {"bandwidthHz": bandwidth}}},
                "layerVersions": {"selected": {}, "releases": []}, "memory": {}, "execution": {}
            });
            assert_eq!(configuration_fingerprint(&project), browser_fingerprint);
        }
    }
}
