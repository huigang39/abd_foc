use serde_json::{Value, json};

pub fn project_document(project: &rtcore::Project) -> Value {
    let mut owned = project.clone();
    owned.ensure_configuration();
    owned.sync_configuration();
    owned.document().clone()
}

pub fn build_view(project: &Value) -> Value {
    let mut view = project.clone();
    rtcore::configuration::migrate_module_ids(&mut view);
    if view["build"]["firmwareTarget"] == "minimum-foc-v1" {
        view["build"]["firmwareTarget"] = json!("foc-v1");
    }
    if matches!(
        view["build"]["firmwareTarget"].as_str(),
        Some("foc-v1" | "minimum-foc-v1")
    ) {
        rtcore::firmware_policy::initialize(&mut view);
    }
    if let Some(drivers) = view["catalog"]["drivers"].as_array_mut() {
        for driver in drivers {
            if let Some(fields) = driver.as_object_mut() {
                fields.remove("deployment");
            }
            if !driver["busVoltageRangeV"].is_null() {
                let text = driver["busVoltageRangeV"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned();
                let (min, max) = text
                    .split_once('-')
                    .and_then(|(min, max)| {
                        Some((
                            min.trim().parse::<f64>().ok()?,
                            max.trim().parse::<f64>().ok()?,
                        ))
                    })
                    .unwrap_or((0.0, 0.0));
                driver["busVoltageMinV"] = json!(min);
                driver["busVoltageMaxV"] = json!(max);
                driver
                    .as_object_mut()
                    .expect("driver 是对象")
                    .remove("busVoltageRangeV");
            }
        }
    }
    if matches!(
        view["build"]["firmwareTarget"].as_str(),
        Some("foc-v1" | "minimum-foc-v1")
    ) {
        let timeout = rtcore::firmware_policy::command_timeout_us(&view)
            .map(|us| json!(us / 1000))
            .unwrap_or(Value::Null);
        if let Some(parameters) =
            view["instances"]["app-communication"]["parameters"].as_object_mut()
        {
            parameters.insert("timeoutMs".into(), timeout.clone());
            for bus in parameters
                .get_mut("buses")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                if let Some(bus) = bus.as_object_mut() {
                    bus.insert("timeoutMs".into(), timeout.clone());
                }
            }
        }
    }
    view
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_fault_migrates_before_transport_values_are_derived() {
        let mut project = rtcore::configuration::Configuration::example().0;
        project["instances"]["app-communication"]["parameters"]["timeoutMs"] = json!(250);
        let mut fault = rtcore::configuration::catalog()["faults"]
            .as_array()
            .unwrap()
            .iter()
            .find(|fault| fault["id"] == "command")
            .unwrap()["template"]
            .clone();
        fault["code"] = json!(20481);
        fault["detection"]
            .as_object_mut()
            .unwrap()
            .remove("timeoutMs");
        project["design"]["faults"]
            .as_array_mut()
            .unwrap()
            .push(fault);
        let view = build_view(&project);
        let migrated = view["design"]["faults"].as_array().unwrap().last().unwrap();
        assert_eq!(migrated["source"], "app-communication");
        assert_eq!(migrated["detection"]["timeoutMs"], 250);
        assert_eq!(
            view["instances"]["app-communication"]["parameters"]["timeoutMs"],
            250
        );
        assert_eq!(
            view["instances"]["app-communication"]["parameters"]["buses"][0]["timeoutMs"],
            250
        );
        let issues = crate::model_validation::validate_project(&view);
        assert!(
            issues.iter().all(|issue| !issue["id"]
                .as_str()
                .unwrap_or("")
                .contains("source-unknown")),
            "{issues:?}"
        );
        assert_eq!(build_view(&view), view);
    }
}
