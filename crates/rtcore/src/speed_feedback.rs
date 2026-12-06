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
    let observer = &project["instances"]["alg-observer"];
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
    let sources = value.as_object().ok_or("速度计算配置必须是对象。")?;
    for (source, settings) in sources {
        if !matches!(source.as_str(), "motor_reduction" | "output_encoder") {
            return Err("速度计算配置含未知编码器来源。".into());
        }
        let fields = settings.as_object().ok_or("速度计算参数必须是对象。")?;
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
                return Err(format!("速度计算参数 {source}.{key} 无效。"));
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
    if !matches!(
        string(&project["build"]["firmwareTarget"]),
        "foc-v1" | "minimum-foc-v1"
    ) || !project["instances"]["app-control"]["parameters"].is_object()
    {
        return;
    }
    for (source, function) in [
        ("motor_reduction", "motor_pll"),
        ("output_encoder", "output_pll"),
    ] {
        let children = items(&project["instances"]["alg-observer"]["parameters"]["children"]);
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
        let observer = &mut project["instances"]["alg-observer"];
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


