use super::*;
fn fixture() -> Value {
    serde_json::from_str(include_str!("parity-fixture.json")).unwrap()
}
fn reference_project() -> Value {
    let mut project = neo::expected().clone();
    project["instances"]["alg-feedback"]["parameters"]["velocityEstimation"] = "difference".into();
    project
}
fn equivalent(actual: &Value, expected: &Value, path: &str) {
    match (actual, expected) {
        (Value::Number(a), Value::Number(b)) => {
            let a = a.as_f64().unwrap();
            let b = b.as_f64().unwrap();
            assert!(
                (a - b).abs() <= 1e-12 * b.abs().max(1.0),
                "{path}: {a} != {b}"
            );
        }
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{path}");
            for (i, (a, b)) in a.iter().zip(b).enumerate() {
                equivalent(a, b, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            assert_eq!(a.len(), b.len(), "{path}");
            for (key, value) in a {
                equivalent(
                    value,
                    b.get(key).unwrap_or_else(|| panic!("{path}.{key} missing")),
                    &format!("{path}.{key}"),
                );
            }
        }
        _ => assert_eq!(actual, expected, "{path}"),
    }
}
#[test]
fn native_parameters_contracts_drivers_schedule_adc_and_ethercat_match_js_reference() {
    let project = reference_project();
    let project = &project;
    let expected = fixture();
    equivalent(
        &neo_runtime::configuration(project).unwrap(),
        &expected["runtimePolicy"],
        "runtimePolicy",
    );
    assert_eq!(
        neo_runtime::render(project).unwrap(),
        expected["runtimeHeader"].as_str().unwrap()
    );
    for (id, values) in expected["values"].as_object().unwrap() {
        equivalent(&modules::values(project, id).unwrap(), values, id);
        modules::config(project, id).unwrap();
        contracts::check_layout(project, id).unwrap();
        let actual = contracts::structures(project, id)
            .unwrap()
            .into_iter()
            .map(contracts::render)
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(json!(actual), expected["structs"][id]);
    }
    equivalent(
        &json!(drivers::descriptors(project).unwrap()),
        &expected["descriptors"],
        "drivers",
    );
    equivalent(
        &json!(schedule::scheduled_tasks(project).unwrap()),
        &expected["scheduled"],
        "scheduled",
    );
    equivalent(
        &json!(schedule::scheduler_tasks(project).unwrap()),
        &expected["scheduler"],
        "scheduler",
    );
    assert!(
        schedule::validate(project).is_empty(),
        "{:?}",
        schedule::validate(project)
    );
    assert!(
        neo::inspect(project).is_empty(),
        "{:?}",
        neo::inspect(project)
    );
    equivalent(
        &neo::adc_configuration(project).unwrap(),
        &expected["adc"],
        "adc",
    );
    assert_eq!(
        neo::render_adc(project).unwrap(),
        expected["adcHeader"].as_str().unwrap()
    );
    assert_eq!(
        ethercat::sii()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>(),
        expected["sii"].as_str().unwrap()
    );
    assert_eq!(
        ethercat::esi().replace("\r\n", "\n"),
        expected["esi"].as_str().unwrap().replace("\r\n", "\n")
    );
}
#[test]
fn neo_speed_limit_is_derived_from_the_output_shaft_peak() {
    let mut project = reference_project();
    let peak = crate::model::max_output_speed_rad_s(&project).unwrap();
    assert!(
        project["instances"]["app-control"]["parameters"]
            .get("profileVelocityRadS")
            .is_none()
    );
    assert_eq!(
        modules::values(&project, "app-control").unwrap()["speed_limit"],
        peak
    );
    project["instances"]["app-control"]["parameters"]["profileVelocityRadS"] = json!(0.1);
    assert_eq!(
        modules::values(&project, "app-control").unwrap()["speed_limit"],
        peak
    );
}
#[test]
fn neo_board_diagnostics_ignore_labels_and_order_but_identify_a_changed_pin() {
    let mut project = neo::expected().clone();
    let resources = project["instances"]["bsp-peripherals"]["parameters"]["resources"]
        .as_array_mut()
        .unwrap();
    resources.reverse();
    let gate = resources
        .iter_mut()
        .find(|r| r["id"] == "GATE_DISABLE")
        .unwrap();
    gate["name"] = "预驱禁止".into();
    project["instances"]["app-control"]["parameters"]["speedKp"] = 6.25.into();
    project["instances"]["alg-modulation"]["parameters"]["dutyMax"] = 0.9.into();
    assert!(neo::inspect(&project).is_empty());
    assert_eq!(
        modules::values(&project, "alg-modulation").unwrap()["duty_max"],
        0.9
    );
    let gate = project["instances"]["bsp-peripherals"]["parameters"]["resources"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|r| r["id"] == "GATE_DISABLE")
        .unwrap();
    gate["pins"]["IO"] = "PE2".into();
    let issues = neo::inspect(&project);
    assert_eq!(issues.len(), 1);
    assert_eq!(
        issues[0]["presetPath"],
        json!(["resources", "GATE_DISABLE", "pins", "IO"])
    );
    assert!(text(&issues[0]["message"]).contains("PE1"));
    project["instances"]["bsp-platform"]["parameters"]["coreConfigs"]["cm7"]["dataCache"] =
        "enabled".into();
    assert!(
        neo::inspect(&project)
            .iter()
            .any(|issue| issue["coreKey"] == "dataCache" && issue["coreId"] == "cm7")
    );
}

#[test]
fn neo_display_edits_and_omitted_assignments_do_not_change_target_compatibility() {
    let mut project = reference_project();
    project["design"]["schedule"]["tasks"][0]["name"] = "电流任务".into();
    project["memory"]["layout"]["banks"][0]["name"] = "应用代码".into();
    project["memory"]["layout"]["banks"][0]["sectors"][0]["name"] = "硬件驱动".into();
    project["execution"]["assignments"]["alg-filter"] = "cm4".into();
    project["instances"]["app-communication"]["parameters"]["buses"][0]["name"] =
        "台架 EtherCAT".into();
    project["instances"]["app-scheduler"]["parameters"]["hardwareProfile"] = "custom".into();
    project["instances"]["app-state"]["parameters"]["cia402Modes"]
        .as_array_mut()
        .unwrap()
        .reverse();
    project["instances"]["app-calibration"]["parameters"]["procedures"]
        .as_array_mut()
        .unwrap()
        .reverse();
    project["instances"]["app-calibration"]["parameters"]["enabledProcedures"]
        .as_array_mut()
        .unwrap()
        .reverse();
    project["instances"]["app-control"]["parameters"]["speedKp"] = 6.25.into();
    assert!(
        neo::inspect(&project).is_empty(),
        "{:?}",
        neo::inspect(&project)
    );
    assert_eq!(
        modules::values(&project, "app-control").unwrap()["speed_kp"],
        6.25
    );
    project["execution"]["assignments"]["app-communication"] = "cm7".into();
    assert!(
        neo::inspect(&project)
            .iter()
            .any(|issue| issue["path"] == "execution.assignments.app-communication")
    );
    project["execution"]["assignments"]["app-communication"] = "cm4".into();
    project["design"]["schedule"]["tasks"][0]["priority"] = 1.into();
    assert!(
        neo::inspect(&project)
            .iter()
            .any(|issue| issue["path"] == "design.schedule.tasks.0.priority")
    );
    project["design"]["schedule"]["tasks"][0]["priority"] = 0.into();
    project["memory"]["layout"]["banks"][0]["baseAddress"] = 0x08000080.into();
    assert!(
        neo::inspect(&project)
            .iter()
            .any(|issue| issue["path"] == "memory.layout.banks.0.baseAddress")
    );
}

#[test]
fn neo_consumed_runtime_settings_are_editable_and_unsupported_settings_remain_precise() {
    let mut project = neo::expected().clone();
    project["instances"]["alg-feedback"]["parameters"]["velocityEstimation"] = "none".into();
    project["instances"]["app-scheduler"]["parameters"]["profilingEnabled"] = false.into();
    project["instances"]["app-scheduler"]["parameters"]["eventLogEnabled"] = false.into();
    project["instances"]["app-scheduler"]["parameters"]["controlIrqBudgetUs"] = 35.into();
    project["instances"]["app-scheduler"]["parameters"]["controlIrqIntervalLimitUs"] = 70.into();
    project["instances"]["bsp-peripherals"]["parameters"]["adcOffsetDurationMs"] = 10.into();
    project["instances"]["app-communication"]["parameters"]["timeoutMs"] = 50.into();
    project["instances"]["app-communication"]["parameters"]["buses"][0]["timeoutMs"] = 50.into();
    assert!(
        neo::inspect(&project).is_empty(),
        "{:?}",
        neo::inspect(&project)
    );
    assert_eq!(
        modules::values(&project, "app-communication").unwrap()["timeout_us"],
        50000.0
    );
    project["instances"]["alg-feedback"]["parameters"]["angleSource"] = "forced".into();
    let issue = neo::inspect(&project)
        .into_iter()
        .find(|issue| issue["path"] == "alg-feedback.angleSource")
        .unwrap();
    assert_eq!(issue["moduleId"], "alg-feedback");
    assert_eq!(issue["paramKey"], "angleSource");
    assert!(text(&issue["message"]).contains("forced"));
    assert!(text(&issue["message"]).contains("encoder"));
    project["instances"]["app-communication"]["parameters"]["timeoutMs"] = 1001.into();
    assert!(
        neo::inspect(&project)
            .iter()
            .any(|issue| issue["path"] == "app-communication.timeoutMs")
    );
}

#[test]
fn neo_runtime_policy_invalid_values_fail_inspection_at_their_parameter() {
    for (id, key, value) in [
        ("bsp-peripherals", "adcOffsetDurationMs", json!(0)),
        ("bsp-peripherals", "adcOffsetDurationMs", json!(4000)),
        ("bsp-peripherals", "adcOffsetDurationMs", Value::Null),
        ("app-fault", "adcOffsetTolerancePercent", json!(50)),
        ("app-scheduler", "profilingEnabled", Value::Null),
        ("app-scheduler", "controlIrqBudgetUs", Value::Null),
        ("app-scheduler", "controlIrqBudgetUs", json!(0)),
        ("app-scheduler", "controlIrqBudgetUs", json!(51)),
        ("app-scheduler", "controlIrqBudgetUs", json!(39.5)),
        ("app-scheduler", "controlIrqIntervalLimitUs", json!(49)),
        ("app-scheduler", "controlIrqIntervalLimitUs", json!(101)),
        ("app-scheduler", "controlIrqIntervalLimitUs", json!(75.5)),
        ("app-fault", "phaseCurrentProtectionEnabled", json!("false")),
    ] {
        let mut project = neo::expected().clone();
        project["instances"][id]["parameters"][key] = value;
        let issue = neo::inspect(&project)
            .into_iter()
            .find(|item| item["path"] == format!("{id}.{key}"))
            .unwrap();
        assert_eq!(issue["moduleId"], id);
        assert_eq!(issue["paramKey"], key);
    }
}

#[test]
fn neo_current_limit_uses_component_and_adc_bounds_without_duplicate_settings() {
    let mut project = neo::expected().clone();
    let driver_id = crate::model::active_equipment(&project, "drivers")["id"].clone();
    project["catalog"]["drivers"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|driver| driver["id"] == driver_id)
        .unwrap()["maxCurrentA"] = 6.into();
    assert_eq!(
        neo_runtime::configuration(&project).unwrap()["currentLimitA"],
        6.0
    );
    assert_eq!(
        modules::values(&project, "alg-current").unwrap()["max_current"],
        6.0
    );
    project["instances"]["app-control"]["parameters"]["currentLimitA"] = 999.into();
    project["instances"]["alg-lifecycle"]["parameters"]["maxCurrentA"] = 999.into();
    assert_eq!(
        neo_runtime::configuration(&project).unwrap()["currentLimitA"],
        6.0
    );
    assert_eq!(
        modules::values(&project, "alg-current").unwrap()["max_current"],
        6.0
    );
    project["instances"]["app-fault"]["parameters"]["adcOffsetTolerancePercent"] = 49.into();
    let bounded = neo_runtime::configuration(&project).unwrap();
    assert!(bounded["currentLimitA"].as_f64().unwrap() < 6.0);
    let driver = project["catalog"]["drivers"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|driver| driver["id"] == driver_id)
        .unwrap();
    driver["busVoltageMinV"] = 20.into();
    driver["busVoltageMaxV"] = 55.into();
    assert_eq!(
        neo_runtime::configuration(&project).unwrap()["busVoltageMinV"],
        20.0
    );
    project["catalog"]["drivers"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|driver| driver["id"] == driver_id)
        .unwrap()["busVoltageMaxV"] = 10.into();
    assert!(neo_runtime::configuration(&project).is_err());
}

#[test]
fn invalid_frames_control_gains_adc_and_scheduling_cannot_silently_generate() {
    let project = neo::expected();
    let mut p = project.clone();
    p["instances"]["bsp-drivers"]["parameters"]["motorEncoderCommands"][0]["frameBytes"] = 1.into();
    assert!(drivers::descriptors(&p).is_err());
    let mut p = project.clone();
    p["instances"]["bsp-drivers"]["parameters"]["motorEncoderCommands"][0]["requestHex"] =
        "C0 0".into();
    assert!(drivers::descriptors(&p).is_err());
    let mut p = project.clone();
    p["instances"]["app-control"]["parameters"]["speedKp"] = (-1).into();
    assert!(modules::config(&p, "app-control").is_err());
    let mut p = project.clone();
    p["instances"]["app-calibration"]["parameters"]["electricalZeroCurrentA"] = 100.into();
    assert!(modules::config(&p, "app-calibration").is_err());
    let mut p = project.clone();
    p["design"]["schedule"]["tasks"][1]["entries"]
        .as_array_mut()
        .unwrap()
        .push(json!("current.step"));
    assert!(!schedule::validate(&p).is_empty());
    let mut p = project.clone();
    p["instances"]["app-scheduler"]["parameters"]["schedulingAlgorithm"] = "fixed_priority".into();
    p["design"]["schedule"]["tasks"][1]["priority"] = 0.into();
    assert!(!schedule::validate(&p).is_empty());
    let mut p = project.clone();
    for resource in p["instances"]["bsp-peripherals"]["parameters"]["resources"]
        .as_array_mut()
        .unwrap()
    {
        if resource["kind"] == "adc" && resource["instance"] == "ADC1" {
            resource["settings"]["adcBits"] = 13.into();
            break;
        }
    }
    assert!(neo::adc_configuration(&p).is_err());
    let mut p = project.clone();
    p["instances"]["bsp-peripherals"]["parameters"]["adcOffsetDurationMs"] = 4000.into();
    assert!(!neo::inspect(&p).is_empty());
    assert_eq!(schedule::period_microseconds(1e6 / 49.0), 49.0);
    assert_ne!(schedule::period_microseconds(3000.0).fract(), 0.0);
    assert!(
        contracts::render(
            &json!({"name":"Thing","fields":[{"name":"for","type":"f32","count":1}]})
        )
        .is_err()
    );
    assert!(modules::c_value(&json!(1e100), false).is_err());
}
