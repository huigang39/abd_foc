use crate::configuration::{self as c, catalog, items, label, string};
use crate::{Issue, Project, Section, Severity};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn issue(result: &mut Vec<Issue>, module: &'static str, message: String) {
    let section = match module {
        "actuator" => Section::Motor,
        "driver" | "bsp-platform" => Section::Target,
        "bsp-peripherals" => Section::Power,
        "bsp-drivers" => Section::Feedback,
        "app-fault" | "app-calibration" => Section::Fault,
        "app-communication" => Section::Communication,
        "build" => Section::Build,
        _ => Section::Control,
    };
    result.push(Issue {
        section,
        field: module,
        severity: Severity::Error,
        message,
    });
}

pub fn check_field_error(field: &Value, value: &Value, required: bool) -> Option<String> {
    let title = label(&field["label"]);
    let empty_text = value.as_str().is_some_and(|s| s.trim().is_empty());
    if value.is_null() || value == "unselected" || value == "" || empty_text {
        return required.then(|| crate::tr!("configuration.required_value", field = title));
    }
    let invalid = match string(&field["type"]) {
        "number" | "integer" => value.as_f64().is_none_or(|number| {
            let scale = field["scale"].as_f64().unwrap_or(1.0);
            let shown = number / scale;
            !number.is_finite()
                || (field["type"] == "integer" && number.fract() != 0.0)
                || field["min"].as_f64().is_some_and(|min| {
                    if field["exclusiveMin"] == true {
                        shown <= min
                    } else {
                        shown < min
                    }
                })
                || field["max"].as_f64().is_some_and(|max| {
                    if field["exclusiveMax"] == true {
                        shown >= max
                    } else {
                        shown > max
                    }
                })
        }),
        "boolean" => !value.is_boolean(),
        "select" => {
            !items(&field["options"]).is_empty()
                && !items(&field["options"])
                    .iter()
                    .any(|option| option["value"] == *value)
        }
        "multiselect" => {
            !value.is_array()
                || items(value).iter().any(|v| {
                    !items(&field["options"])
                        .iter()
                        .any(|option| option["value"] == *v)
                })
        }
        "text" => !value.is_string(),
        _ => false,
    };
    invalid.then(|| crate::tr!("configuration.invalid_value", field = title))
}

pub fn equipment_fields(group: &str) -> Vec<Value> {
    items(&catalog()["equipment"][group])
        .iter()
        .map(|field| {
            let mut field = field.clone();
            let key = string(&field["key"]).to_owned();
            let key = key.as_str();
            match group {
                "motor" | "reducer" => {
                    let required = matches!(
                        key,
                        "polePairs"
                            | "resistanceOhm"
                            | "inductanceDH"
                            | "inductanceQH"
                            | "ratio"
                            | "maxCurrentA"
                    );
                    field["required"] = json!(required);
                    field["min"] = json!(0);
                    field["exclusiveMin"] = json!(required);
                }
                "driver" => {
                    let required =
                        matches!(key, "busVoltageV" | "busVoltageRangeV" | "maxCurrentA");
                    field["required"] = json!(required);
                    if matches!(key, "busVoltageV" | "maxCurrentA" | "shuntResistanceOhm" | "currentAmplifierGain" | "busVoltageScale" | "terminalVoltageScale") {
                        field["min"] = json!(0);
                        field["exclusiveMin"] = json!(true);
                    }
                }
                _ => {}
            }
            field
        })
        .collect()
}

fn check_field(
    result: &mut Vec<Issue>,
    module: &'static str,
    field: &Value,
    value: &Value,
    required: bool,
) {
    if let Some(error) = check_field_error(field, value, required) {
        issue(result, module, error);
    }
}

pub fn validate(project: &Project) -> Vec<Issue> {
    let config = project.configuration.as_ref().unwrap();
    let mut result = Vec::new();
    if let Err(error) = crate::bootloader::resolve(&config.0) {
        issue(&mut result, "build", error);
    }
    if let Err(error) = crate::communication::validate(&config.0) {
        issue(&mut result, "app-communication", error);
    }
    if let Err(error) = crate::firmware_policy::resolve(&config.0) {
        issue(&mut result, "app-fault", error);
    }
    if let Some(period) = crate::control_timing::period_us(&config.0)
        && let Err(error) = crate::control_timing::resolve(&config.0, period)
    {
        issue(&mut result, "app-fault", error.message);
    }
    if config.0["build"]["firmwareTarget"] == "foc-v1"
        && let Err(error) = crate::schedule::temperature_frequency_hz(&config.0)
    {
        issue(&mut result, "app-scheduler", error);
    }
    if config.0["build"]["firmwareTarget"] == "foc-v1"
        && let Err(error) = crate::schedule::background_periods_us(&config.0)
    {
        issue(&mut result, "app-scheduler", error);
    }
    if project.name.trim().is_empty() {
        issue(
            &mut result,
            "driver",
            crate::tr!("validation.project_name_required").into(),
        );
    }
    if string(&config.0["target"]["mcu"]).is_empty() {
        issue(
            &mut result,
            "driver",
            crate::tr!("validation.target_mcu_required").into(),
        );
    }
    for (key, error) in crate::control_loops::validate(&config.0) {
        issue(&mut result, if key.starts_with("cia402") { "app-state" } else { "app-control" }, error);
    }
    let actuator = config.selected("actuator");
    if let Err(error) = crate::actuator::enabled_torque_curve(actuator) {
        issue(&mut result, "actuator", error);
    }
    let driver = config.selected("driver");
    for (group, section) in [("motor", "motor"), ("reducer", "reducer")] {
        for field in items(&catalog()["equipment"][group]) {
            let key = string(&field["key"]);
            let mut field = field.clone();
            let required = matches!(
                key,
                "polePairs"
                    | "resistanceOhm"
                    | "inductanceDH"
                    | "inductanceQH"
                    | "ratio"
                    | "maxCurrentA"
            );
            field["min"] = json!(0);
            field["exclusiveMin"] = json!(required);
            check_field(
                &mut result,
                "actuator",
                &field,
                &actuator[section][key],
                required,
            );
        }
    }
    for field in items(&catalog()["equipment"]["driver"]) {
        check_field(
            &mut result,
            "driver",
            field,
            &driver[string(&field["key"])],
            matches!(
                string(&field["key"]),
                "busVoltageV" | "busVoltageRangeV" | "maxCurrentA"
            ),
        );
    }
    for module in [
        "alg-current",
        "alg-feedback",
        "alg-modulation",
        "app-state",
        "app-scheduler",
        "bsp-platform",
        "bsp-peripherals",
    ] {
        for field in items(&c::module(module)["params"]) {
            let parameters = config.parameters(module);
            if !c::field_visible(field, parameters) {
                continue;
            }
            if module == "bsp-platform"
                && !matches!(string(&field["key"]), "clockSource" | "oscillatorHz")
            {
                continue;
            }
            check_field(
                &mut result,
                module,
                field,
                &parameters[string(&field["key"])],
                field["required"] == true,
            );
        }
    }
    for definition in items(&catalog()["motionLoops"]) {
        if items(&config.parameters("app-control")["controlLoops"]).contains(&definition["id"]) {
            for field in items(&definition["fields"]) {
                check_field(
                    &mut result,
                    "app-control",
                    field,
                    &config.parameters("app-control")[string(&field["key"])],
                    false,
                );
            }
        }
    }
    let bandwidth = config.parameters("alg-current")["bandwidthHz"].as_f64();
    if bandwidth.is_some_and(|value| value <= 0.0) {
        issue(
            &mut result,
            "alg-current",
            crate::tr!(
                "configuration.invalid_value",
                field = label(&c::field("alg-current", "bandwidthHz")["label"])
            ),
        );
    }
    let rate = config.parameters("bsp-peripherals")["pwmHz"]
        .as_f64()
        .zip(config.parameters("bsp-peripherals")["currentLoopDivider"].as_f64())
        .filter(|(_, divider)| *divider > 0.0)
        .map(|(pwm, divider)| pwm / divider);
    if bandwidth
        .zip(rate)
        .is_some_and(|(frequency, rate)| frequency >= rate / 2.0)
    {
        issue(
            &mut result,
            "alg-current",
            crate::tr!(
                "configuration.frequency_limit",
                field = label(&c::field("alg-current", "bandwidthHz")["label"])
            ),
        );
    }
    for module in ["alg-observer", "alg-filter", "alg-compensator"] {
        for child in items(&config.parameters(module)["children"])
            .iter()
            .filter(|c| c["compiled"] == true)
        {
            let definition = c::child_definition(module, string(&child["type"]));
            if definition.is_null() {
                continue;
            }
            for field in items(&definition["fields"]) {
                if !c::field_visible(field, &child["parameters"]) {
                    continue;
                }
                let value = &child["parameters"][string(&field["key"])];
                check_field(&mut result, module, field, value, field["optional"] != true);
                if field["rateLimited"] == true
                    && value
                        .as_f64()
                        .zip(rate)
                        .is_some_and(|(frequency, rate)| frequency >= rate / 2.0)
                {
                    issue(
                        &mut result,
                        module,
                        crate::tr!(
                            "configuration.frequency_limit",
                            field = label(&field["label"])
                        ),
                    );
                }
            }
        }
    }
    let resources = items(&config.parameters("bsp-peripherals")["resources"]);
    let drivers_params = config.parameters("bsp-drivers");
    let phase_currents: Vec<_> = resources
        .iter()
        .filter(|r| r["preset"] == "phase-current")
        .collect();
    if phase_currents.len() >= 2 {
        let mut seen_roles = Vec::new();
        for (idx, r) in phase_currents.iter().enumerate() {
            let role = c::phase_current_role(r, idx);
            if seen_roles.contains(&role) {
                issue(
                    &mut result,
                    "bsp-peripherals",
                    "相电流采样通道的采样相不能重复".into(),
                );
                break;
            }
            seen_roles.push(role);
        }
    }
    let routes = items(&c::mcu_definition(string(&config.0["target"]["mcu"]))["routes"]);
    let mut ids = BTreeMap::new();
    let mut pins = BTreeMap::new();
    for resource in resources {
        if string(&resource["id"]).is_empty() || ids.insert(string(&resource["id"]), true).is_some()
        {
            issue(
                &mut result,
                "bsp-peripherals",
                crate::tr!(
                    "configuration.duplicate_id",
                    field = string(&resource["name"])
                ),
            );
        }
        let optional =
            resource["preset"] == "temperature" && string(&resource["instance"]).is_empty();
        if optional {
            continue;
        }
        let route = routes
            .iter()
            .find(|r| r["kind"] == resource["kind"] && r["instance"] == resource["instance"]);
        if string(&resource["instance"]).is_empty() {
            issue(
                &mut result,
                "bsp-peripherals",
                crate::tr!(
                    "configuration.required_value",
                    field = string(&resource["name"])
                ),
            );
        }
        for (signal, pin) in resource["pins"].as_object().into_iter().flatten() {
            let pin = string(pin);
            if pin.is_empty() || pin == "none" {
                continue;
            }
            if pins.insert(pin, string(&resource["id"])).is_some() {
                issue(
                    &mut result,
                    "bsp-peripherals",
                    crate::tr!("configuration.pin_conflict", pin = pin),
                );
            }
            if route.is_some_and(|route| !items(&route["pins"][signal]).contains(&json!(pin))) {
                issue(
                    &mut result,
                    "bsp-peripherals",
                    crate::tr!(
                        "configuration.pin_unsupported",
                        peripheral = string(&resource["instance"]),
                        signal = signal,
                        pin = pin
                    ),
                );
            }
        }
        let definition = items(&catalog()["resourceKinds"])
            .iter()
            .find(|d| d["id"] == resource["kind"]);
        let drv8353_spi = c::is_drv8353_spi_resource(drivers_params, resource);
        if let Some(definition) = definition {
            for field in items(&definition["visibleFields"]) {
                if drv8353_spi && matches!(string(&field["key"]), "mode" | "wordBits") {
                    continue;
                }
                check_field(
                    &mut result,
                    "bsp-peripherals",
                    field,
                    &resource["settings"][string(&field["key"])],
                    true,
                );
            }
        }
    }
    for role in items(&catalog()["sensorRoles"]) {
        let p = config.parameters("bsp-drivers");
        if p[string(&role["capability"])] != "present" {
            continue;
        }
        let prefix = string(&role["prefix"]);
        let reference = &p[format!("{prefix}Resource")];
        if !resources.iter().any(|r| r["id"] == *reference)
            && !(prefix == "gateDriver" && p["gateDriverModel"] == "discrete")
        {
            issue(
                &mut result,
                "bsp-drivers",
                crate::tr!(
                    "configuration.reference_unavailable",
                    field = label(&role["title"])
                ),
            );
        }
    }
    for drive in items(&catalog()["calibrationDrives"]) {
        let p = config.parameters("app-calibration");
        if !items(&p["procedures"]).contains(&drive["id"]) {
            continue;
        }
        let source = string(&drive["sourceKey"]);
        let key = string(&drive["currentKey"]);
        if p[source] == "forced" {
            check_field(
                &mut result,
                "app-calibration",
                c::field("app-calibration", key),
                &p[key],
                true,
            );
        }
    }
    if config.0["build"]["firmwareTarget"] == "foc-v1"
        && let Err(error) = crate::firmware_policy::command_timeout_us(&config.0)
    {
        issue(&mut result, "app-fault", error);
    }
    for fault in items(&config.0["design"]["faults"]) {
        let kind = string(&fault["detection"]["kind"]);
        if crate::temperature::KINDS.contains(&kind)
            && let Err(error) = crate::temperature::limits(&config.0, kind)
        {
            issue(&mut result, "app-fault", error);
        }
        if let Some(reason) = crate::firmware_policy::fault_availability(&config.0, kind) {
            issue(&mut result, "app-fault", reason.into());
        }
        if let Some(preset) = items(&catalog()["faults"])
            .iter()
            .find(|p| p["id"] == fault["detection"]["kind"])
        {
            for field in items(&preset["fields"]) {
                check_field(
                    &mut result,
                    "app-fault",
                    field,
                    &fault["detection"][string(&field["key"])],
                    true,
                );
            }
        }
    }
    result
}
