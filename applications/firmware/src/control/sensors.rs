pub mod sensorless {
    use crate::configuration::{child_definition, items, localized, string};
    use serde_json::{Value, json};

    pub fn selection(project: &Value) -> &str {
        let parameters = &project["instances"]["algo-observer"]["parameters"];
        if parameters["sensorlessObserver"] == "none" {
            return "none";
        }
        let active = |child: &&Value| {
            matches!(string(&child["type"]), "flux" | "smo")
                && child["compiled"] == true
                && child["enabled"] == true
        };
        items(&parameters["children"])
            .iter()
            .filter(active)
            .find(|child| child["type"] == parameters["sensorlessObserver"])
            .or_else(|| items(&parameters["children"]).iter().find(active))
            .map_or("none", |child| string(&child["type"]))
    }

    pub fn select(project: &mut Value, kind: &str) -> Result<(), String> {
        if !matches!(kind, "none" | "flux" | "smo") {
            return Err("请选择磁链或滑模观测器".into());
        }
        let mut children =
            items(&project["instances"]["algo-observer"]["parameters"]["children"]).to_vec();
        if kind != "none" && !children.iter().any(|child| child["type"] == kind) {
            children.push(localized(
                child_definition("algo-observer", kind)["template"].clone(),
            ));
        }
        let selected_id = children
            .iter()
            .find(|child| child["type"] == kind)
            .map(|child| string(&child["id"]).to_owned());
        let mut replacements = Vec::new();
        for child in children
            .iter_mut()
            .filter(|child| matches!(string(&child["type"]), "flux" | "smo"))
        {
            let selected = child["type"] == kind;
            child["compiled"] = json!(selected);
            child["enabled"] = json!(selected);
            if !selected && let Some(id) = &selected_id {
                let old_kind = string(&child["type"]);
                for signal in ["angle", "speed"] {
                    replacements.push((
                        format!("observer:{}:{old_kind}.{signal}", string(&child["id"])),
                        format!("observer:{id}:{kind}.{signal}"),
                    ));
                    replacements.push((format!("{old_kind}.{signal}"), format!("{kind}.{signal}")));
                }
            }
        }
        let included = children.iter().any(|child| child["compiled"] == true);
        let observer = &mut project["instances"]["algo-observer"];
        if kind != "none"
            || !matches!(
                observer["parameters"]["sensorlessObserver"].as_str(),
                Some("flux" | "smo")
            )
        {
            observer["parameters"]["sensorlessObserver"] =
                json!(if kind == "none" { "flux" } else { kind });
        }
        observer["parameters"]["children"] = json!(children);
        observer["enabled"] = json!(included);
        observer["runtimeEnabled"] = json!(included);
        if kind != "none" {
            replace_signals(&mut project["instances"], &replacements);
            let source = &mut project["instances"]["algo-current"]["parameters"]["angleSource"];
            if matches!(source.as_str(), Some("flux" | "smo")) {
                *source = json!(kind);
            }
        } else {
            let source = &mut project["instances"]["app-calibration"]["parameters"]["nonlinearSource"];
            if source
                .as_str()
                .is_some_and(|s| s.ends_with(":flux.angle") || s.ends_with(":smo.angle"))
            {
                *source = json!("forced");
            }
        }
        Ok(())
    }

    fn replace_signals(value: &mut Value, replacements: &[(String, String)]) {
        match value {
            Value::Object(map) => map
                .values_mut()
                .for_each(|v| replace_signals(v, replacements)),
            Value::Array(values) => values
                .iter_mut()
                .for_each(|v| replace_signals(v, replacements)),
            Value::String(text) => {
                if let Some((_, replacement)) = replacements.iter().find(|(old, _)| old == text) {
                    *text = replacement.clone();
                }
            }
            _ => {}
        }
    }

    pub fn migrate(project: &mut Value) {
        let observer = &project["instances"]["algo-observer"];
        if !observer["parameters"]["children"].is_array() {
            return;
        }
        let enabled = observer["enabled"].clone();
        let runtime = observer["runtimeEnabled"].clone();
        let kind = selection(project).to_owned();
        if select(project, &kind).is_ok() {
            for child in project["instances"]["algo-observer"]["parameters"]["children"]
                .as_array_mut()
                .unwrap()
            {
                let kind = string(&child["type"]);
                if matches!(kind, "flux" | "smo") {
                    let allowed = if kind == "flux" {
                        &["pllBandwidthHz"][..]
                    } else {
                        &["gain", "pllBandwidthHz"][..]
                    };
                    if let Some(parameters) = child["parameters"].as_object_mut() {
                        parameters.retain(|key, _| allowed.contains(&key.as_str()));
                        if parameters.get("pllBandwidthHz").is_none_or(Value::is_null) {
                            parameters.insert("pllBandwidthHz".into(), json!(50));
                        }
                        if allowed.contains(&"gain")
                            && parameters.get("gain").is_none_or(Value::is_null)
                        {
                            parameters.insert("gain".into(), json!(5));
                        }
                    }
                }
            }
            if enabled == false {
                project["instances"]["algo-observer"]["enabled"] = enabled;
            }
            if runtime == false {
                project["instances"]["algo-observer"]["runtimeEnabled"] = runtime;
            }
        }
    }
}

pub mod speed_feedback {
    use crate::configuration::{items, string};
    use serde_json::{Value, json};

    pub fn settings(project: &Value, source: &str) -> Value {
        if let Some(settings) =
            project["instances"]["app-control"]["parameters"]["speedFeedback"].get(source)
        {
            return settings.clone();
        }
        let function = match source {
            "motor_reduction" => "motor_pll",
            "output_encoder" => "output_pll",
            _ => return empty(),
        };
        let observer = &project["instances"]["algo-observer"];
        let children: Vec<_> = items(&observer["parameters"]["children"])
            .iter()
            .filter(|child| child["type"] == function)
            .collect();
        if children.len() != 1 || children[0]["id"] != function {
            return empty();
        }
        let child = children[0];
        let enabled = observer["enabled"] == true
            && observer["runtimeEnabled"] == true
            && child["compiled"] == true
            && child["enabled"] == true;
        json!({"method":if enabled {"pll"} else {"unselected"},
            "bandwidthHz":child["parameters"]["bandwidthHz"],"filterHz":null})
    }

    pub fn empty() -> Value {
        json!({"method":"unselected","bandwidthHz":null,"filterHz":null})
    }

    pub fn validate_shape(value: &Value) -> Result<(), String> {
        if value.is_null() {
            return Ok(());
        }
        let sources = value.as_object().ok_or("速度计算配置必须是对象")?;
        for (source, settings) in sources {
            if !matches!(source.as_str(), "motor_reduction" | "output_encoder") {
                return Err("速度计算配置含未知编码器来源".into());
            }
            let fields = settings.as_object().ok_or("速度计算参数必须是对象")?;
            for (key, value) in fields {
                let valid = match key.as_str() {
                    "method" => matches!(value.as_str(), Some("unselected" | "pll" | "difference")),
                    "bandwidthHz" | "filterHz" => {
                        value.is_null() || value.as_f64().is_some_and(f64::is_finite)
                    }
                    "lowSpeedEnabled" => value.is_boolean(),
                    _ => false,
                };
                if !valid {
                    return Err(format!("速度计算参数 {source}.{key} 无效"));
                }
            }
        }
        Ok(())
    }

    pub fn migrate(project: &mut Value) {
        if let Some(sources) = project["instances"]["app-control"]["parameters"]["speedFeedback"].as_object_mut() {
            for settings in sources.values_mut().filter_map(Value::as_object_mut) {
                settings.remove("lowSpeedEnabled");
            }
        }
        if !crate::generator::foc::is_target(project)
            || !project["instances"]["app-control"]["parameters"].is_object()
        {
            return;
        }
        for (source, function) in [
            ("motor_reduction", "motor_pll"),
            ("output_encoder", "output_pll"),
        ] {
            let children = items(&project["instances"]["algo-observer"]["parameters"]["children"]);
            let matching: Vec<_> = children
                .iter()
                .filter(|child| child["type"] == function)
                .collect();
            if matching.len() != 1 || matching[0]["id"] != function {
                continue;
            }
            let settings = settings(project, source);
            let motion = &mut project["instances"]["app-control"]["parameters"];
            if !motion["speedFeedback"].is_null() && !motion["speedFeedback"].is_object() {
                continue;
            }
            motion["speedFeedback"][source] = settings;
            if source == "motor_reduction"
                && matches!(string(&motion["positionFeedback"]), "" | "unselected")
            {
                motion["positionFeedback"] = json!(source);
            }
            if motion["speedFeedbackSignal"] == format!("{function}.speed") {
                motion["speedFeedbackSignal"] = json!("default");
            }
            let observer = &mut project["instances"]["algo-observer"];
            observer["parameters"]["children"]
                .as_array_mut()
                .unwrap()
                .retain(|child| child["type"] != function);
            for key in [
                "motorAngleOutput",
                "speedOutput",
                "outputAngleOutput",
                "outputSpeedOutput",
            ] {
                if string(&observer["parameters"][key]).starts_with(&format!("{function}.")) {
                    observer["parameters"][key] = json!("none");
                }
            }
            if !items(&observer["parameters"]["children"])
                .iter()
                .any(|child| child["compiled"] == true)
            {
                observer["enabled"] = json!(false);
                observer["runtimeEnabled"] = json!(false);
            }
        }
    }


}

pub mod torque_sensor {
    use serde_json::Value;

    pub const SAMPLE_PERIOD_US: u32 = 1000;
    pub const FRESHNESS_US: u32 = 5000;

    pub fn migrate_configuration(project: &mut Value) {
        if let Some(provenance) = project.get_mut("provenance").and_then(Value::as_object_mut) {
            provenance.retain(|key, _| {
                !matches!(
                    key.as_str(),
                    "hw-drivers.torqueSensorZeroNm"
                        | "hw-drivers.torqueSensorRateHz"
                        | "hw-drivers.torqueSensorTimeoutUs"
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
        if let Some(p) = project.pointer_mut("/instances/hw-drivers/parameters") {
            drivers(p);
        }
        if let Some(boards) = project
            .pointer_mut("/catalog/drivers")
            .and_then(Value::as_array_mut)
        {
            for board in boards {
                if let Some(p) = board.pointer_mut("/hardware/hw-drivers") {
                    drivers(p);
                }
            }
        }
        if let Some(children) = project
            .pointer_mut("/instances/algo-filter/parameters/children")
            .and_then(Value::as_array_mut)
        {
            children.retain(|c| c["type"] != "load_torque_notch");
        }
        if let Some(children) = project
            .pointer_mut("/instances/algo-compensator/parameters/children")
            .and_then(Value::as_array_mut)
        {
            for child in children {
                if child["type"].as_str() == Some("friction")
                    && let Some(parameters) = child["parameters"].as_object_mut()
                {
                    if let Some(legacy) = parameters.remove("limitNm") {
                        parameters.entry("limitA").or_insert(legacy);
                    }
                    parameters.retain(|key, _| matches!(key.as_str(), "gain" | "limitA"));
                    parameters
                        .entry("limitA")
                        .or_insert_with(|| serde_json::json!(1));
                } else if child["type"].as_str() == Some("torque_harmonic")
                    && let Some(parameters) = child["parameters"].as_object_mut()
                {
                    parameters.retain(|key, _| matches!(key.as_str(), "gain" | "limitNm"));
                    parameters
                        .entry("limitNm")
                        .or_insert_with(|| serde_json::json!(1));
                }
            }
        }
        // Discard obsolete reporting-only inertia settings when importing older projects.
        if let Some(params) = project.pointer_mut("/instances/app-control/parameters")
            .and_then(Value::as_object_mut)
        {
            params.retain(|key, _| !key.starts_with("torqueInertia"));
        }
        if let Some(children) = project.pointer_mut("/instances/algo-compensator/parameters/children")
            .and_then(Value::as_array_mut)
        {
            children.retain(|child| child["type"] != "torque_inertia");
        }
    }


}
