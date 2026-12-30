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
        if kind == "none" {
            children.retain(|child| !matches!(string(&child["type"]), "flux" | "smo"));
        } else {
            for observer in ["flux", "smo"] {
                if !children.iter().any(|child| child["type"] == observer) {
                    children.push(localized(
                        child_definition("algo-observer", observer)["template"].clone(),
                    ));
                }
            }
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
            let active = kind != "none";
            child["compiled"] = json!(active);
            child["enabled"] = json!(active);
            if active
                && child["type"] != kind
                && let Some(id) = &selected_id
            {
                let old_kind = string(&child["type"]);
                for signal in ["angle", "velocity"] {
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
            let source =
                &mut project["instances"]["algo-calibration"]["parameters"]["nonlinearSource"];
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

pub mod velocity_feedback {
    use serde_json::{Value, json};

    pub fn settings(project: &Value, source: &str) -> Value {
        project["instances"]["algo-control"]["parameters"]["velocityFeedback"]
            .get(source)
            .cloned()
            .unwrap_or_else(empty)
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
                    _ => false,
                };
                if !valid {
                    return Err(format!("速度计算参数 {source}.{key} 无效"));
                }
            }
        }
        Ok(())
    }
}

pub mod torque_sensor {
    pub const SAMPLE_PERIOD_US: u32 = 1000;
    pub const STARTUP_DELAY_US: u32 = 500_000;
    pub const RETRY_US: u32 = 50_000;
    pub const FRESHNESS_US: u32 = 5000;
}
