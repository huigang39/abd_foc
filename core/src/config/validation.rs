use crate::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}
#[derive(Clone, Debug)]
pub struct Issue {
    pub section: Section,
    pub field: &'static str,
    pub severity: Severity,
    pub message: String,
}
pub fn validate(project: &Project) -> Vec<Issue> {
    if project.configuration.is_some() {
        return crate::configuration_validation::validate(project);
    }
    let mut result = Vec::new();
    let mut error = |condition: bool, section, field, message: &str| {
        if condition {
            result.push(Issue {
                section,
                field,
                severity: Severity::Error,
                message: message.into(),
            });
        }
    };
    let invalid = |v: f64| !v.is_finite() || v <= 0.0;
    error(
        project.schema_version != 1,
        Section::Overview,
        "schema_version",
        crate::tr!("validation.unsupported_schema"),
    );
    error(
        project.name.trim().is_empty(),
        Section::Overview,
        "name",
        crate::tr!("validation.project_name_required"),
    );
    let t = &project.target;
    error(
        t.mcu.trim().is_empty(),
        Section::Target,
        "target.mcu",
        crate::tr!("validation.target_mcu_required"),
    );
    error(
        invalid(t.hse_mhz) || invalid(t.core_mhz),
        Section::Target,
        "target.clock",
        crate::tr!("validation.clock_frequency"),
    );
    error(
        t.flash_kib == 0 || t.ram_kib == 0,
        Section::Target,
        "target.memory",
        crate::tr!("validation.memory_capacity"),
    );
    error(
        t.preset == BoardPreset::NeoH745
            && (crate::configuration::canonical_mcu(&t.mcu) != "STM32H745"
                || t.hse_mhz != 25.0
                || t.core_mhz != 400.0),
        Section::Target,
        "target.preset",
        crate::tr!("validation.neo_board_requirements"),
    );
    for address in [&t.cm7_address, &t.cm4_address] {
        error(
            u32::from_str_radix(address.trim_start_matches("0x"), 16).is_err(),
            Section::Target,
            "target.address",
            crate::tr!("validation.image_address_format"),
        );
    }
    error(
        t.cm7_address == t.cm4_address,
        Section::Target,
        "target.address",
        crate::tr!("validation.image_address_overlap"),
    );
    let m = &project.motor;
    error(
        m.name.trim().is_empty(),
        Section::Motor,
        "motor.name",
        crate::tr!("validation.motor_name_required"),
    );
    error(
        m.pole_pairs == 0 || m.pole_pairs > 128,
        Section::Motor,
        "motor.pole_pairs",
        crate::tr!("validation.pole_pair_range"),
    );
    for (v, f, msg) in [
        (
            m.resistance_ohm,
            "motor.resistance",
            crate::tr!("validation.phase_resistance_required"),
        ),
        (
            m.ld_mh,
            "motor.ld",
            crate::tr!("validation.inductance_d_required"),
        ),
        (
            m.lq_mh,
            "motor.lq",
            crate::tr!("validation.inductance_q_required"),
        ),
        (
            m.rated_current_a,
            "motor.rated_current",
            crate::tr!("validation.rated_current_required"),
        ),
        (
            m.peak_current_a,
            "motor.peak_current",
            crate::tr!("validation.peak_current_required"),
        ),
        (
            m.max_speed_rpm,
            "motor.max_speed",
            crate::tr!("validation.maximum_motor_speed_required"),
        ),
        (
            m.gear_ratio,
            "motor.gear_ratio",
            crate::tr!("validation.gear_ratio"),
        ),
    ] {
        error(invalid(v), Section::Motor, f, msg);
    }
    error(
        m.rated_current_a > m.peak_current_a,
        Section::Motor,
        "motor.rated_current",
        crate::tr!("validation.rated_exceeds_peak_current"),
    );
    let p = &project.power;
    error(
        p.pwm_hz < 1000 || p.pwm_hz > 100000,
        Section::Power,
        "power.pwm_hz",
        crate::tr!("validation.pwm_frequency_range"),
    );
    error(
        ![p.min_bus_v, p.nominal_bus_v, p.max_bus_v]
            .iter()
            .all(|v| v.is_finite() && *v > 0.0)
            || !(p.min_bus_v < p.nominal_bus_v && p.nominal_bus_v < p.max_bus_v),
        Section::Power,
        "power.bus",
        crate::tr!("validation.bus_voltage_range"),
    );
    error(
        p.deadtime_ns == 0 || p.deadtime_ns as f64 >= 1e9 / p.pwm_hz.max(1) as f64 * 0.1,
        Section::Power,
        "power.deadtime",
        crate::tr!("validation.dead_time"),
    );
    error(
        !(8..=16).contains(&p.adc_bits)
            || invalid(p.adc_reference_v)
            || invalid(p.shunt_mohm)
            || invalid(p.amplifier_gain)
            || invalid(p.bus_divider),
        Section::Power,
        "power.adc",
        crate::tr!("validation.adc_scale"),
    );
    error(
        m.peak_current_a > p.adc_reference_v / (2.0 * p.shunt_mohm * 0.001 * p.amplifier_gain),
        Section::Power,
        "power.range",
        crate::tr!("validation.adc_current_range"),
    );
    let pins = p
        .pwm_pins
        .iter()
        .chain(p.current_pins.iter())
        .chain([&p.bus_pin, &p.gate_pin]);
    let mut seen = std::collections::HashSet::new();
    for pin in pins {
        error(
            pin.trim().is_empty() || !seen.insert(pin.trim().to_uppercase()),
            Section::Power,
            "power.pins",
            crate::tr!("validation.pin_conflict"),
        );
    }
    let f = &project.feedback;
    error(
        !(1..=32).contains(&f.bits) || f.timeout_us == 0 || !f.electrical_offset_rad.is_finite(),
        Section::Feedback,
        "feedback.encoder",
        crate::tr!("validation.encoder_parameters"),
    );
    error(
        f.domain == AngleDomain::OutputMechanical,
        Section::Feedback,
        "feedback.domain",
        crate::tr!("validation.commutation_angle_domain"),
    );
    if f.protocol == EncoderProtocol::Rs485 {
        error(
            f.baud == 0
                || f.frame_bytes == 0
                || u8::from_str_radix(f.request_hex.trim(), 16).is_err(),
            Section::Feedback,
            "feedback.protocol",
            crate::tr!("validation.rs485_parameters"),
        );
        for pin in [&f.tx_pin, &f.rx_pin, &f.de_pin] {
            error(
                pin.trim().is_empty() || !seen.insert(pin.trim().to_uppercase()),
                Section::Feedback,
                "feedback.pins",
                crate::tr!("validation.encoder_pin_conflict"),
            );
        }
    }
    error(
        f.output_enabled && !(1..=32).contains(&f.output_bits),
        Section::Feedback,
        "feedback.output_bits",
        crate::tr!("validation.output_encoder_bits"),
    );
    let c = &project.control;
    error(
        c.current_divider == 0 || c.speed_divider == 0,
        Section::Control,
        "control.divider",
        crate::tr!("validation.loop_dividers"),
    );
    error(
        invalid(c.current_kp) || invalid(c.current_ki),
        Section::Control,
        "control.current_pi",
        crate::tr!("validation.current_pi_gains"),
    );
    error(
        invalid(c.iq_limit_a) || c.iq_limit_a > m.peak_current_a,
        Section::Control,
        "control.iq_limit",
        crate::tr!("validation.current_q_limit"),
    );
    error(
        !c.duty_min.is_finite()
            || !c.duty_max.is_finite()
            || !(0.0 <= c.duty_min && c.duty_min < c.duty_max && c.duty_max <= 1.0),
        Section::Control,
        "control.duty",
        crate::tr!("validation.duty_range"),
    );
    if c.mode == ControlMode::Speed {
        error(
            f.domain != AngleDomain::MotorMechanical,
            Section::Feedback,
            "feedback.domain",
            crate::tr!("validation.pll_angle_domain"),
        );
        error(
            invalid(c.pll_hz) || c.pll_hz >= project.current_hz() / 2.0,
            Section::Control,
            "control.pll",
            crate::tr!("validation.pll_bandwidth"),
        );
        error(
            !c.speed_kp.is_finite()
                || c.speed_kp <= 0.0
                || !c.speed_ki.is_finite()
                || c.speed_ki < 0.0,
            Section::Control,
            "control.speed_pi",
            crate::tr!("validation.speed_pi_gains"),
        );
    }
    let s = &project.protection;
    error(
        invalid(s.overcurrent_a)
            || s.overcurrent_a < c.iq_limit_a
            || s.overcurrent_a > m.peak_current_a,
        Section::Fault,
        "safety.overcurrent",
        crate::tr!("validation.overcurrent_threshold"),
    );
    error(
        invalid(s.calibration_current_a) || s.calibration_current_a > c.iq_limit_a,
        Section::Fault,
        "safety.calibration_current",
        crate::tr!("validation.calibration_current"),
    );
    error(
        invalid(s.overspeed_rpm) || s.overspeed_rpm < m.max_speed_rpm,
        Section::Fault,
        "safety.overspeed",
        crate::tr!("validation.overspeed_threshold"),
    );
    error(
        s.command_timeout_ms == 0 || s.watchdog_ms == 0 || s.offset_duration_ms == 0,
        Section::Fault,
        "safety.timeout",
        crate::tr!("validation.safety_timeouts"),
    );
    let comm = &project.communication;
    error(
        comm.feedback_interval_ms == 0 || comm.feedback_interval_ms >= s.command_timeout_ms,
        Section::Communication,
        "communication.feedback",
        crate::tr!("validation.feedback_interval"),
    );
    error(
        !(1..=16).contains(&comm.trace_channels),
        Section::Communication,
        "communication.channels",
        crate::tr!("validation.capture_channel_range"),
    );
    error(
        comm.interface == CommandInterface::Ethercat
            && (comm.ethercat_cycle_us < 250 || comm.ethercat_cycle_us > 10000),
        Section::Communication,
        "communication.ethercat",
        crate::tr!("validation.ethercat_period"),
    );
    drop(error);
    let mut warning = |condition, section, field, message: &str| {
        if condition {
            result.push(Issue {
                section,
                field,
                severity: Severity::Warning,
                message: message.into(),
            });
        }
    };
    warning(
        project.example,
        Section::Overview,
        "example",
        crate::tr!("validation.example_parameters"),
    );
    warning(
        t.preset == BoardPreset::Custom,
        Section::Target,
        "target.preset",
        crate::tr!("validation.custom_board_adapter"),
    );
    warning(
        !s.hardware_trip,
        Section::Fault,
        "safety.hardware_trip",
        crate::tr!("validation.hardware_shutdown_missing"),
    );
    warning(
        project.build.compiler_path.trim().is_empty(),
        Section::Build,
        "build.compiler",
        crate::tr!("validation.compiler_path_missing"),
    );
    warning(
        project.build.sdk_root.trim().is_empty(),
        Section::Build,
        "build.sdk",
        crate::tr!("validation.stm32_sdk_missing"),
    );
    warning(
        comm.interface == CommandInterface::Ethercat && project.build.ssc_root.trim().is_empty(),
        Section::Build,
        "build.ssc",
        crate::tr!("validation.ssc_source_required"),
    );
    result
}

pub mod configuration_validation {
    use crate::configuration::{self as c, catalog, items, label, string};
    use crate::{Issue, Project, Section, Severity};
    use serde_json::{Value, json};
    use std::collections::BTreeMap;

    fn issue(result: &mut Vec<Issue>, module: &'static str, message: String) {
        let section = match module {
            "actuator" => Section::Motor,
            "driver" | "hw-platform" => Section::Target,
            "hw-peripherals" => Section::Power,
            "hw-drivers" => Section::Feedback,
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
                        .any(|option| option["value"] == *value && option["disabled"] != true)
            }
            "multiselect" => {
                !value.is_array()
                    || items(value).iter().any(|v| {
                        !items(&field["options"])
                            .iter()
                            .any(|option| option["value"] == *v && option["disabled"] != true)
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
        if let Err(error) = crate::deployment::validate_shape(&config.0) {
            issue(&mut result, "build", error);
        }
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
        let mcu = string(&config.0["target"]["mcu"]);
        let mcu_def = c::mcu_definition(mcu);
        for core in items(&mcu_def["cores"]) {
            let core_id = string(&core["id"]);
            if let Some(definition) = items(&mcu_def["coreFields"][core_id])
                .iter()
                .find(|f| f["key"] == "clockHz")
            {
                let mut field = definition.clone();
                field["label"] = json!(crate::tr!(
                    "configuration.core_clock",
                    core = label(&core["label"])
                ));
                check_field(
                    &mut result,
                    "hw-platform",
                    &field,
                    &config.parameters("hw-platform")["coreConfigs"][core_id]["clockHz"],
                    field["required"] == true,
                );
            }
        }
        for module in [
            "algo-current",
            "algo-modulation",
            "app-state",
            "app-scheduler",
            "hw-platform",
            "hw-peripherals",
        ] {
            for field in items(&c::module(module)["params"]) {
                let parameters = config.parameters(module);
                if !c::field_visible(field, parameters) {
                    continue;
                }
                if module == "hw-platform"
                    && !matches!(string(&field["key"]), "clockSource" | "oscillatorHz")
                {
                    continue;
                }
                let mut field = c::firmware_field(&config.0, module, field);
                let choices = &mcu_def["moduleOptions"][module][string(&field["key"])];
                if choices.is_array() {
                    field["type"] = json!("select");
                    field["options"] = choices.clone();
                }
                check_field(
                    &mut result,
                    module,
                    &field,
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
        let bandwidth = config.parameters("algo-current")["bandwidthHz"].as_f64();
        if bandwidth.is_some_and(|value| value <= 0.0) {
            issue(
                &mut result,
                "algo-current",
                crate::tr!(
                    "configuration.invalid_value",
                    field = label(&c::field("algo-current", "bandwidthHz")["label"])
                ),
            );
        }
        let rate = config.parameters("hw-peripherals")["pwmHz"]
            .as_f64()
            .zip(config.parameters("hw-peripherals")["currentLoopDivider"].as_f64())
            .filter(|(_, divider)| *divider > 0.0)
            .map(|(pwm, divider)| pwm / divider);
        if bandwidth
            .zip(rate)
            .is_some_and(|(frequency, rate)| frequency >= rate / 2.0)
        {
            issue(
                &mut result,
                "algo-current",
                crate::tr!(
                    "configuration.frequency_limit",
                    field = label(&c::field("algo-current", "bandwidthHz")["label"])
                ),
            );
        }
        for module in ["algo-observer", "algo-filter", "algo-compensator"] {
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
        let resources = items(&config.parameters("hw-peripherals")["resources"]);
        let drivers_params = config.parameters("hw-drivers");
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
                        "hw-peripherals",
                        "相电流采样通道的采样相不能重复".into(),
                    );
                    break;
                }
                seen_roles.push(role);
            }
        }
        let routes = items(&mcu_def["routes"]);
        if !mcu.is_empty() {
            let gate_pin = string(&drivers_params["gateDriverEnablePin"]);
            if !gate_pin.is_empty() && gate_pin != "unselected" {
                let valid_gpio = routes
                    .iter()
                    .find(|r| r["kind"] == "gpio")
                    .is_none_or(|r| items(&r["pins"]["IO"]).contains(&json!(gate_pin)));
                if !valid_gpio {
                    issue(
                        &mut result,
                        "hw-drivers",
                        crate::tr!(
                            "configuration.invalid_value",
                            field = label(&c::field("hw-drivers", "gateDriverEnablePin")["label"])
                        ),
                    );
                }
            }
        }
        let temp_template_name = items(&catalog()["resourcePresets"])
            .iter()
            .find(|p| p["id"] == "temperature")
            .map(|p| label(&p["template"]["name"]))
            .unwrap_or_default();
        let default_temp_location = label(&catalog()["temperatureLocations"][0]);
        let generic_platform = crate::platforms::for_mcu(mcu)
            .is_some_and(|p| p.backend == crate::platforms::Backend::Generic);
        let mut ids = BTreeMap::new();
        let mut pins = BTreeMap::new();
        let mut used_instances = BTreeMap::new();
        let mut temp_locations = BTreeMap::new();
        for resource in resources {
            if string(&resource["id"]).is_empty() || ids.insert(string(&resource["id"]), true).is_some()
            {
                issue(
                    &mut result,
                    "hw-peripherals",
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
            if resource["preset"] == "temperature" {
                let raw_name = string(&resource["name"]);
                let effective_name = if raw_name.is_empty() || raw_name == temp_template_name {
                    default_temp_location
                } else {
                    raw_name
                };
                if !items(&catalog()["temperatureLocations"])
                    .iter()
                    .any(|loc| label(loc) == effective_name)
                {
                    issue(
                        &mut result,
                        "hw-peripherals",
                        crate::tr!(
                            "configuration.invalid_value",
                            field = crate::tr!("configuration.measurement_location")
                        ),
                    );
                } else if temp_locations
                    .insert(effective_name, string(&resource["id"]))
                    .is_some()
                {
                    issue(
                        &mut result,
                        "hw-peripherals",
                        crate::tr!("configuration.duplicate_id", field = effective_name),
                    );
                }
                if generic_platform
                    && !resource["role"].is_null()
                    && !string(&resource["role"]).is_empty()
                    && !matches!(string(&resource["role"]), "inverter" | "motor")
                {
                    issue(
                        &mut result,
                        "hw-peripherals",
                        crate::tr!("configuration.invalid_value", field = "采样对象"),
                    );
                }
                let is_motor = resource["role"].as_str().map_or_else(
                    || effective_name != default_temp_location,
                    |role| role == "motor",
                );
                let ntc_value = if is_motor {
                    &actuator["motor"]["ntcModel"]
                } else {
                    &resource["settings"]["ntcModel"]
                };
                if !ntc_value.is_null()
                    && !string(ntc_value).is_empty()
                    && !items(&catalog()["ntcModels"])
                        .iter()
                        .any(|o| o["value"] == *ntc_value)
                {
                    issue(
                        &mut result,
                        "hw-peripherals",
                        crate::tr!(
                            "configuration.invalid_value",
                            field = crate::tr!("configuration.ntc_model")
                        ),
                    );
                }
                if !resource["settings"]["dividerOhm"].is_null() {
                    check_field(
                        &mut result,
                        "hw-peripherals",
                        &json!({"key":"dividerOhm","label":"分压电阻","type":"number","min":1,"max":1000000}),
                        &resource["settings"]["dividerOhm"],
                        false,
                    );
                }
            }
            let route = routes
                .iter()
                .find(|r| r["kind"] == resource["kind"] && r["instance"] == resource["instance"]);
            if string(&resource["instance"]).is_empty() {
                issue(
                    &mut result,
                    "hw-peripherals",
                    crate::tr!(
                        "configuration.required_value",
                        field = string(&resource["name"])
                    ),
                );
            } else {
                if !routes.is_empty() && route.is_none() {
                    issue(
                        &mut result,
                        "hw-peripherals",
                        crate::tr!(
                            "configuration.invalid_value",
                            field = if resource["kind"] == "adc" {
                                "ADC"
                            } else {
                                crate::tr!("configuration.peripheral_instance")
                            }
                        ),
                    );
                }
                if !matches!(string(&resource["kind"]), "adc" | "gpio") {
                    let owner_name = if string(&resource["name"]).is_empty() {
                        string(&resource["id"])
                    } else {
                        string(&resource["name"])
                    };
                    if let Some(prev_owner) =
                        used_instances.insert(string(&resource["instance"]), owner_name)
                    {
                        issue(
                            &mut result,
                            "hw-peripherals",
                            crate::tr!(
                                "configuration.instance_in_use",
                                instance = string(&resource["instance"]),
                                owner = prev_owner
                            ),
                        );
                    }
                }
            }
            for (signal, pin) in resource["pins"].as_object().into_iter().flatten() {
                let pin = string(pin);
                if pin.is_empty() || pin == "none" {
                    continue;
                }
                if pins.insert(pin, string(&resource["id"])).is_some() {
                    issue(
                        &mut result,
                        "hw-peripherals",
                        crate::tr!("configuration.pin_conflict", pin = pin),
                    );
                }
                if route.is_some_and(|route| !items(&route["pins"][signal]).contains(&json!(pin))) {
                    issue(
                        &mut result,
                        "hw-peripherals",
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
                    let mut field = field.clone();
                    if let Some(route) = route
                        && route["settings"][string(&field["key"])].is_array()
                    {
                        field["options"] = route["settings"][string(&field["key"])].clone();
                        field["type"] = json!("select");
                    }
                    check_field(
                        &mut result,
                        "hw-peripherals",
                        &field,
                        &resource["settings"][string(&field["key"])],
                        true,
                    );
                }
            }
        }
        for role in items(&catalog()["sensorRoles"]) {
            let p = config.parameters("hw-drivers");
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
                    "hw-drivers",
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_workspace_projects_validate_without_errors() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("projects");
        for name in [
            "YITA_100P",
            "NEO_75H_KW",
            "NEO_75H_LD",
            "NEO_75H_SMH",
            "NEO_80E",
            "NEO_95E",
            "NEO_95E_MINI",
        ] {
            let path = root.join(name).join(format!("{name}.json"));
            let bytes = std::fs::read(&path)
                .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
            let value: serde_json::Value = serde_json::from_slice(&bytes)
                .unwrap_or_else(|e| panic!("failed to parse JSON {}: {e}", path.display()));
            let project = crate::configuration::Configuration::parse(value)
                .map(Project::from_configuration)
                .unwrap_or_else(|e| panic!("failed to load {}: {e}", path.display()));
            let errors: Vec<_> = validate(&project)
                .into_iter()
                .filter(|issue| issue.severity == Severity::Error)
                .map(|issue| format!("{:?}/{}: {}", issue.section, issue.field, issue.message))
                .collect();
            assert!(
                errors.is_empty(),
                "project {} had validation errors: {:?}",
                path.display(),
                errors
            );
        }
    }

    #[test]
    fn unselected_state_machine_is_a_validation_error() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("projects/YITA_100P/YITA_100P.json");
        let bytes = std::fs::read(&path).unwrap();
        let mut value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        value["instances"]["app-state"]["parameters"]["stateMachine"] = serde_json::json!("unselected");
        let project = crate::configuration::Configuration::parse(value)
            .map(Project::from_configuration)
            .unwrap();
        let errors: Vec<_> = validate(&project)
            .into_iter()
            .filter(|issue| issue.severity == Severity::Error)
            .collect();
        assert!(
            !errors.is_empty(),
            "unselected stateMachine must report a validation error"
        );
    }
}
