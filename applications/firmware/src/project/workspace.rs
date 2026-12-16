use serde_json::{Value, json};

pub fn project_document(project: &crate::Project) -> Value {
    let mut owned = project.clone();
    owned.ensure_configuration();
    owned.sync_configuration();
    owned.document().clone()
}

pub fn build_view(project: &Value) -> Value {
    let mut view = project.clone();
    crate::configuration::normalize_project(&mut view);
    if crate::generator::foc::is_target(&view) {
        crate::firmware_policy::initialize(&mut view);
        crate::speed_feedback::migrate(&mut view);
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
            }
            if let Some(fields) = driver.as_object_mut() {
                fields.remove("busVoltageRangeV");
            }
        }
    }
    if crate::generator::foc::is_target(&view) {
        let timeout = crate::firmware_policy::command_timeout_us(&view)
            .ok()
            .filter(|&us| us > 0)
            .map(|us| json!(us / 1000))
            .unwrap_or(Value::Null);
        if timeout.is_number() && view["design"]["protocol"].is_object() {
            view["design"]["protocol"]["timeoutMs"] = timeout.clone();
        }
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
