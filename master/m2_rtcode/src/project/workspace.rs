use serde_json::{Value, json};

pub fn project_document(project: &crate::Project) -> Value {
    let mut owned = project.clone();
    owned.sync_configuration();
    owned.document().clone()
}

pub fn build_view(project: &Value) -> Value {
    let mut view = project.clone();
    crate::configuration::normalize_project(&mut view);
    if crate::generator::foc::is_target(&view) {
        crate::firmware_policy::initialize(&mut view);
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
        if let Some(buses) =
            view["instances"]["app-communication"]["parameters"]["buses"].as_array_mut()
        {
            for bus in buses.iter_mut().filter_map(Value::as_object_mut) {
                bus.insert("timeoutMs".into(), timeout.clone());
            }
        }
    }
    view
}
