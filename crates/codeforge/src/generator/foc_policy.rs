use super::{array, text};
use serde_json::{Value, json};

pub fn ethercat_enabled(project: &Value) -> bool {
    let module = &project["instances"]["app-communication"];
    module["enabled"] == true
        && module["runtimeEnabled"] == true
        && (module["parameters"]["bus"] == "ethercat"
            || array(&module["parameters"]["buses"])
                .iter()
                .any(|b| b["transport"] == "ethercat"))
}

pub fn configure(project: &Value, config: &mut Value) -> Result<Value, String> {
    let policy = rtcore::firmware_policy::resolve(project)?;
    rtcore::schedule::temperature_frequency_hz(project)?;
    config["task_period_us"] = json!(rtcore::schedule::background_periods_us(project)?);
    let p = |key: &str| policy[key].as_f64().unwrap();
    let period = config["sample_period_us"].as_u64().unwrap_or(0);
    let limits = rtcore::control_timing::resolve(project, period as f64).map_err(|e| e.message)?;
    config["control_interval_limit_us"] = json!(limits.interval_us);
    config["control_budget_us"] = json!(limits.budget_us);
    config["adc_rail"] = json!(p("adcRailPercent") * 0.01);
    config["motor_temperature"] = rtcore::temperature::limits(project, "motor_overtemperature")?;
    config["inverter_temperature"] =
        rtcore::temperature::limits(project, "inverter_overtemperature")?;
    let comms = &project["instances"]["app-communication"]["parameters"];
    for bus in array(&comms["buses"]) {
        if bus["transport"] != "ethercat" {
            return Err("当前固件仅实现 EtherCAT 和 J-Link，其他通信不能编译。".into());
        }
    }
    let timeout = rtcore::firmware_policy::command_timeout_us(project)?;
    config["command_timeout_us"] = json!(timeout);
    if timeout != 0 && config["task_period_us"][0].as_u64().unwrap() >= u64::from(timeout) {
        return Err("通信频率过低：任务间隔必须短于指令超时。".into());
    }
    config["calibration"] = json!({
        "start_s":p("calibrationStartS"), "ramp_s":p("calibrationRampS"),
        "sweep_s":p("calibrationSweepS"), "hold_s":p("calibrationHoldS"),
        "travel_min_rad":p("calibrationTravelMinPi") * std::f64::consts::PI,
        "travel_max_rad":p("calibrationTravelMaxPi") * std::f64::consts::PI,
        "repeat_tolerance_rad":p("calibrationRepeatDeg").to_radians(),
        "reverse_tolerance_rad":p("calibrationReverseDeg").to_radians(),
        "output_min_ratio":p("calibrationOutputMinRatio"),
        "output_max_ratio":p("calibrationOutputMaxRatio"),
        "coherence_min":p("calibrationCoherence")
    });
    let calibration = &project["instances"]["app-calibration"];
    config["calibration_enabled"] = json!(
        calibration["enabled"] == true
            && calibration["runtimeEnabled"] == true
            && array(&calibration["parameters"]["procedures"])
                .iter()
                .any(|p| p == "electrical_zero")
            && array(&calibration["parameters"]["enabledProcedures"])
                .iter()
                .any(|p| p == "electrical_zero")
    );
    let default_mode = text(&project["instances"]["app-state"]["parameters"]["cia402DefaultMode"]);
    config["default_speed_mode"] = json!(default_mode == "csv");
    if !matches!(default_mode, "none" | "unselected" | "" | "csc" | "csv") {
        return Err("默认模式仅支持电流或速度。".into());
    }
    Ok(policy)
}

pub fn report(project: &Value, config: &Value, policy: &Value) -> Value {
    let faults: Vec<_> = rtcore::firmware_policy::FAULTS.iter()
        .filter(|(_, kind, _)| rtcore::firmware_policy::fault_unavailable_reason(kind).is_none())
        .map(|(mask, kind, title)| {
        let entry = array(&project["design"]["faults"]).iter().find(|f| f["detection"]["kind"] == *kind);
        let enabled = config["fault_enabled_mask"].as_u64().unwrap_or(0) & u64::from(*mask) != 0;
        let latched = entry.is_some_and(|f| f["latched"] == true);
        json!({"kind":kind,"name":title,"category":rtcore::firmware_policy::fault_category(kind),"firmwareMask":mask,"projectCode":entry.map(|f| &f["code"]),
            "condition":rtcore::firmware_policy::fault_description(kind),
            "source":"project",
            "configured":entry.is_some(),"enabled":enabled,"latched":latched,
            "recovery":if latched{"command"}else{"automatic"},
            "detection":entry.map(|f| &f["detection"]),
            "action":"disable-output"})
    }).collect();
    let temperature_channels: Vec<_> =
        array(&project["instances"]["bsp-peripherals"]["parameters"]["resources"])
            .iter()
            .filter(|r| r["preset"] == "temperature" && !text(&r["instance"]).is_empty())
            .map(
                |r| json!({"id":r["id"],"name":r["name"],"dividerOhm":r["settings"]["dividerOhm"]}),
            )
            .collect();
    let mut fixed_rules = rtcore::firmware_policy::fixed_rules();
    if super::hpm_board::is_target(project) {
        fixed_rules["watchdog"] =
            json!({"instance":"EWDG0","timeoutUs":250000,"feed":"completed-control-frame"});
        fixed_rules.as_object_mut().unwrap().remove("ethercat");
    }
    json!({"version":1,"settings":policy,"settingsSource":if project.get("firmwarePolicy").is_some(){"project"}else{"documented-defaults"},
        "temperatureChannels":temperature_channels,
        "temperatureTask":array(&project["design"]["schedule"]["tasks"]).iter().find(|task| task["id"] == rtcore::schedule::TEMPERATURE_TASK),
        "temperaturePeriodUs":rtcore::schedule::temperature_period_us(project).unwrap(),
        "controlIntervalLimitUs":config["control_interval_limit_us"],"controlBudgetUs":config["control_budget_us"],
        "commandTimeoutUs":config["command_timeout_us"],"feedbackPeriodUs":config["task_period_us"][0],
        "commandTimeoutSource":"fault-command","feedbackSource":"task-communication",
        "drive":config,"memoryPolicy":super::foc_board::effective_memory_policy(project),
        "encoderTimeoutUs":{"motor":project["instances"]["bsp-drivers"]["parameters"]["motorEncoderTimeoutUs"],
            "output":project["instances"]["bsp-drivers"]["parameters"]["outputEncoderTimeoutUs"]},
        "faults":faults,"transports":{"jlink":true,"ethercat":ethercat_enabled(project)},
        "calibrationStorage":if super::hpm_board::is_target(project){"unavailable"}else{"host-backup-only"},"reservedFlashIsNotPersistence":true,
        "backgroundTasks":rtcore::schedule::BACKGROUND_TASKS.iter().zip(config["task_period_us"].as_array().unwrap()).map(|(id,period)|json!({"id":id,"periodUs":period})).collect::<Vec<_>>(),
        "execution":"adc-current-loop-with-periodic-background-tasks","hardwareVerified":false,
        "fixedRules":fixed_rules})
}

pub fn unsupported(project: &Value) -> Vec<(String, String)> {
    let p = |id: &str| &project["instances"][id]["parameters"];
    let mut result = Vec::new();
    let mut reject = |condition: bool, path: &str, reason: &str| {
        if condition {
            result.push((path.into(), reason.into()));
        }
    };
    for core in if super::hpm_board::is_target(project) {
        &["rv32"][..]
    } else {
        &["cm7", "cm4"][..]
    } {
        reject(
            p("bsp-safety")[format!("{core}FaultAction")] != "halt",
            "bsp-safety",
            "当前固件核异常仅支持停机，其他动作尚未实现。",
        );
        reject(
            p("bsp-safety")[format!("{core}FaultSnapshot")] == true,
            "bsp-safety",
            "异常快照尚未实现，请关闭后编译。",
        );
    }
    reject(
        p("bsp-safety")["hardwareTripCapability"] == "present"
            || !array(&p("bsp-safety")["tripPaths"]).is_empty(),
        "bsp-safety.tripPaths",
        "外部硬件保护输入尚未接入，请勿将配置视为已生效。",
    );
    reject(
        p("bsp-drivers")["gateDriverModel"] != "discrete",
        "bsp-drivers.gateDriverModel",
        "当前固件仅支持使能引脚，尚未实现栅极驱动芯片寄存器配置。",
    );
    reject(
        !matches!(text(&p("app-params")["commitStrategy"]), "" | "unselected"),
        "app-params.commitStrategy",
        "固件掉电存储尚未实现；当前仅支持电脑端校准备份。",
    );
    for key in ["motionCalibrationKiB", "parametersKiB", "runtimeRecordsKiB"] {
        reject(
            p("app-params")[key].as_f64().is_some_and(|n| n > 0.0),
            &format!("app-params.{key}"),
            "存储流程尚未实现；预留 Flash 不会自动保存数据。",
        );
    }
    for key in ["profilingEnabled", "eventLogEnabled"] {
        reject(
            p("app-scheduler")[key] == true,
            &format!("app-scheduler.{key}"),
            "当前固件尚未实现性能日志或事件记录。",
        );
    }
    reject(
        p("app-scheduler")["scheduler"] != "cooperative"
            || p("app-scheduler")["schedulingAlgorithm"] != "fixed_priority",
        "app-scheduler.scheduler",
        "当前固件使用固定 ADC 中断与后台轮询，不支持更换调度器。",
    );
    for task in array(&project["design"]["schedule"]["tasks"]) {
        let expected = match text(&task["id"]) {
            "current" => json!([
                "current",
                0,
                null,
                [
                    "peripherals.sample",
                    "feedback.step",
                    "modulation.transform",
                    "observer.step",
                    "friction.step",
                    "control.step",
                    "current.step",
                    "modulation.update",
                    "peripherals.apply"
                ]
            ]),
            "control" => json!(["control", 2, null, ["state_machine.step", "motion.step"]]),
            "communication" => json!(["periodic", 3, task["frequencyHz"], ["commands.step"]]),
            "calibration" => json!(["periodic", 4, task["frequencyHz"], ["zeroing.step"]]),
            "diagnostics" => json!(["diagnostics", 1, task["frequencyHz"], ["diagnostics.step"]]),
            rtcore::schedule::TEMPERATURE_TASK => json!(["periodic", 6, task["frequencyHz"], []]),
            _ => Value::Null,
        };
        reject(
            expected.is_null()
                || !task["budgetUs"].is_null()
                || json!([
                    task["trigger"],
                    task["priority"],
                    task["frequencyHz"],
                    task["entries"]
                ]) != expected,
            "design.schedule",
            "仅支持内置任务的频率配置，自定义入口、优先级和预算尚未接入。",
        );
    }
    let ipc = &project["execution"]["ipc"];
    reject(
        ["transport", "notification", "cachePolicy"]
            .iter()
            .any(|k| !matches!(text(&ipc[*k]), "" | "unselected"))
            || !ipc["sharedAddress"].is_null()
            || !ipc["sharedSizeKiB"].is_null(),
        "execution.ipc",
        "当前板卡使用固定共享邮箱，不支持自定义 IPC 布局。",
    );
    let calibration = &project["instances"]["app-calibration"];
    reject(
        calibration["enabled"] == true
            && array(&calibration["parameters"]["enabledProcedures"])
                .iter()
                .any(|v| v != "electrical_zero"),
        "app-calibration.enabledProcedures",
        "当前固件仅实现电角度校准。",
    );
    reject(
        ethercat_enabled(project)
            && (project["instances"]["app-state"]["enabled"] != true
                || p("app-state")["stateMachine"] != "cia402"),
        "app-state.stateMachine",
        "EtherCAT 固件需要 CiA 402 状态机。",
    );
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn inspect(p: &Value) -> Value {
        super::super::foc::inspect(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../codebase"),
            p,
        )
    }

    #[test]
    fn calibration_capability_requires_compiled_and_enabled_procedure() {
        let project = crate::example_document();
        let mut config = inspect(&project)["parameters"]["config"].clone();
        assert_eq!(config["calibration_enabled"], true);
        for (key, value) in [
            ("enabled", json!(false)),
            ("runtimeEnabled", json!(false)),
            ("procedures", json!([])),
            ("enabledProcedures", json!([])),
        ] {
            let mut project = project.clone();
            if key.ends_with("Procedures") || key == "procedures" {
                project["instances"]["app-calibration"]["parameters"][key] = value;
            } else {
                project["instances"]["app-calibration"][key] = value;
            }
            configure(&project, &mut config).unwrap();
            assert_eq!(config["calibration_enabled"], false, "{key}");
        }
    }

    #[test]
    fn percent_timing_limits_follow_the_sampling_period_and_legacy_us_still_work() {
        let mut project = crate::example_document();
        project["instances"]["bsp-peripherals"]["parameters"]["currentLoopDivider"] = json!(4);
        for (period, budget, interval) in [(50, 40, 75), (100, 80, 150)] {
            project["instances"]["bsp-peripherals"]["parameters"]["pwmHz"] =
                json!(1_000_000 / period);
            let mut config = json!({"sample_period_us":period});
            configure(&project, &mut config).unwrap();
            assert_eq!(config["control_budget_us"], budget);
            assert_eq!(config["control_interval_limit_us"], interval);
        }
        let parameters = project["instances"]["app-fault"]["parameters"]
            .as_object_mut()
            .unwrap();
        parameters.remove(rtcore::control_timing::BUDGET_PERCENT);
        parameters.remove(rtcore::control_timing::INTERVAL_PERCENT);
        parameters.insert("controlIrqBudgetUs".into(), json!(35));
        parameters.insert("controlIrqIntervalLimitUs".into(), json!(70));
        let mut config = json!({"sample_period_us":50});
        configure(&project, &mut config).unwrap();
        assert_eq!(config["control_budget_us"], 35);
        assert_eq!(config["control_interval_limit_us"], 70);
    }

    #[test]
    fn background_task_frequencies_reach_firmware_independently() {
        let mut p = crate::example_document();
        for (id, hz) in [
            ("communication", 500),
            ("diagnostics", 275),
            ("calibration", 400),
        ] {
            let before = crate::model::configuration_fingerprint(&p);
            p["design"]["schedule"]["tasks"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|task| task["id"] == id)
                .unwrap()["frequencyHz"] = json!(hz);
            assert_ne!(before, crate::model::configuration_fingerprint(&p));
        }
        p["instances"]["app-control"]["parameters"]["outerHz"] = json!(333);
        let report = inspect(&p);
        assert_eq!(report["supported"], true, "{}", report["issues"]);
        assert_eq!(
            report["parameters"]["config"]["task_period_us"],
            json!([2000, 3637, 2500, 3004])
        );
        assert_eq!(
            report["parameters"]["capabilities"]["speed"]["sampleHz"],
            333.0
        );
        assert!(
            super::super::schedule::validate(&p)
                .iter()
                .all(|issue| issue["level"] != "error")
        );
        let out = std::env::temp_dir().join(format!("abd-task-test-{}", uuid::Uuid::new_v4()));
        super::super::foc::write_project(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../codebase"),
            &out,
            &p,
        )
        .unwrap();
        let source = crate::test_support::generated_configuration(&out);
        assert!(source.contains(".task_period_us = {2000, 3637, 2500, 3004}"));
        let main =
            std::fs::read_to_string(out.join("firmware/application/runtime/main.c")).unwrap();
        let interrupt = main
            .split("void board_control_frame")
            .nth(1)
            .unwrap()
            .split("static void background_tasks")
            .next()
            .unwrap();
        assert!(interrupt.contains("drive_current_step"));
        assert!(!interrupt.contains("host_command") && !interrupt.contains("host_feedback"));
        assert!(
            out.join("firmware/application/scheduler/scheduler.c")
                .is_file()
        );
        std::fs::remove_dir_all(out).unwrap();
        for id in ["communication", "diagnostics", "calibration"] {
            let mut invalid = p.clone();
            invalid["design"]["schedule"]["tasks"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|task| task["id"] == id)
                .unwrap()["frequencyHz"] = json!(0);
            assert_eq!(inspect(&invalid)["supported"], false, "{id}");
        }
        p["design"]["schedule"]["tasks"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|task| task["id"] == "communication")
            .unwrap()["frequencyHz"] = json!(1);
        assert_eq!(inspect(&p)["supported"], true);
        p["design"]["faults"].as_array_mut().unwrap().push(json!({"id":"command-timeout","code":16,
            "name":"指令超时","source":"app-communication","severity":"error","action":"stop",
            "latched":true,"recovery":"command","description":"","detection":{"kind":"command","timeoutMs":100}}));
        let slow = inspect(&p);
        assert_eq!(slow["supported"], false);
        assert!(slow["issues"].to_string().contains("通信频率过低"));
    }

    #[test]
    fn settings_reach_generated_firmware_and_change_the_build_fingerprint() {
        let mut p = crate::example_document();
        let before = crate::model::configuration_fingerprint(&p);
        p["design"]["schedule"]["tasks"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|task| task["id"] == rtcore::schedule::TEMPERATURE_TASK)
            .unwrap()["frequencyHz"] = json!(100);
        assert_ne!(before, crate::model::configuration_fingerprint(&p));
        p["firmwarePolicy"]["calibrationSweepS"] = json!(2);
        p["firmwarePolicy"]["adcRailPercent"] = json!(0.5);
        p["design"]["schedule"]["tasks"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|task| task["id"] == "communication")
            .unwrap()["frequencyHz"] = json!(500);
        p["instances"]["app-fault"]["parameters"]["controlIrqIntervalLimitPercent"] = json!(220);
        p["instances"]["bsp-drivers"]["parameters"]["outputEncoderTimeoutUs"] = json!(500);
        let report = inspect(&p);
        assert_eq!(report["supported"], true, "{}", report["issues"]);
        assert_ne!(before, crate::model::configuration_fingerprint(&p));
        let c = &report["parameters"]["config"];
        assert_eq!(c["calibration"]["sweep_s"], 2.0);
        assert_eq!(c["adc_rail"], 0.005);
        assert_eq!(c["task_period_us"][0], 2000);
        assert_eq!(report["parameters"]["policy"]["feedbackPeriodUs"], 2000);
        assert_eq!(c["control_interval_limit_us"], 110);
        assert_eq!(
            report["parameters"]["policy"]["temperatureTask"]["frequencyHz"],
            100
        );
        assert_eq!(report["parameters"]["policy"]["temperaturePeriodUs"], 10000);
        assert_eq!(report["adapter"]["encoder"]["motor_fresh_timeout_us"], 250);
        assert_eq!(report["adapter"]["encoder"]["output_fresh_timeout_us"], 500);
        assert_eq!(report["adapter"]["encoder"]["response_timeout_us"], 500);
        let out = std::env::temp_dir().join(format!("abd-policy-test-{}", uuid::Uuid::new_v4()));
        super::super::foc::write_project(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../codebase"),
            &out,
            &p,
        )
        .unwrap();
        let source = crate::test_support::generated_configuration(&out);
        assert!(source.contains(".control_interval_limit_us = 110"));
        assert!(!source.contains("feedback_period_us"));
        assert!(source.contains(".sweep_s = 2.000000000e0f"));
        let header = std::fs::read_to_string(out.join("firmware/include/board_policy.h")).unwrap();
        assert!(header.contains("#define TEMPERATURE_PERIOD_US 10000u"));
        assert!(header.contains("#define TEMPERATURE_FRESH_US (2u * TEMPERATURE_PERIOD_US)"));
        assert!(!header.contains("DIVIDER_OHM"));
        assert!(out.join("build/reports/firmware-policy.json").is_file());
        std::fs::remove_dir_all(out).unwrap();
    }

    #[test]
    fn invalid_temperature_tasks_block_firmware_generation() {
        let project = crate::example_document();
        for invalid in [json!(0), json!(1001), Value::Null] {
            let mut p = project.clone();
            p["design"]["schedule"]["tasks"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|task| task["id"] == rtcore::schedule::TEMPERATURE_TASK)
                .unwrap()["frequencyHz"] = invalid;
            assert_eq!(inspect(&p)["supported"], false);
        }
        let mut p = project.clone();
        let tasks = p["design"]["schedule"]["tasks"].as_array_mut().unwrap();
        let duplicate = tasks
            .iter()
            .find(|task| task["id"] == rtcore::schedule::TEMPERATURE_TASK)
            .unwrap()
            .clone();
        tasks.push(duplicate);
        assert_eq!(inspect(&p)["supported"], false);
        p["design"]["schedule"]["tasks"]
            .as_array_mut()
            .unwrap()
            .retain(|task| task["id"] != rtcore::schedule::TEMPERATURE_TASK);
        assert_eq!(inspect(&p)["supported"], false);
    }

    #[test]
    fn temperature_protection_requires_real_channels_and_sensor_range() {
        let mut p = crate::example_document();
        for (index, kind) in rtcore::temperature::KINDS.into_iter().enumerate() {
            p["design"]["faults"].as_array_mut().unwrap().push(json!({
                "id":kind,"code":24576+index,"name":kind,"source":"bsp-peripherals",
                "severity":"error","action":"stop","latched":true,"recovery":"command","description":"",
                "detection":{"kind":kind,"warningC":80,"tripC":100,"recoveryC":70}
            }));
        }
        let report = inspect(&p);
        assert_eq!(report["supported"], true, "{}", report["issues"]);
        assert_eq!(
            report["parameters"]["config"]["motor_temperature"]["warning_c"],
            80.0
        );
        assert_eq!(
            report["parameters"]["config"]["inverter_temperature"]["trip_c"],
            100.0
        );
        for (kind, category) in [
            ("motor_overtemperature", "机械"),
            ("inverter_overtemperature", "硬件"),
        ] {
            let fault = array(&report["parameters"]["policy"]["faults"])
                .iter()
                .find(|f| f["kind"] == kind)
                .unwrap();
            assert_eq!(fault["category"], category);
        }
        let mut invalid = p.clone();
        invalid["design"]["faults"]
            .as_array_mut()
            .unwrap()
            .last_mut()
            .unwrap()["detection"]["tripC"] = json!(126);
        let report = inspect(&invalid);
        assert_eq!(report["supported"], false);
        assert!(report["issues"].to_string().contains("量程"));
        p["instances"]["bsp-peripherals"]["parameters"]["resources"]
            .as_array_mut()
            .unwrap()
            .retain(|r| r["preset"] != "temperature");
        let report = inspect(&p);
        assert_eq!(report["supported"], false);
        assert!(report["issues"].to_string().contains("对应温度采样通道"));
    }

    #[test]
    fn every_fault_is_selected_explicitly_and_empty_selection_disables_all() {
        let mut p = crate::example_document();
        p["design"]["faults"] = json!([]);
        let empty = inspect(&p);
        assert_eq!(empty["supported"], true, "{}", empty["issues"]);
        assert_eq!(empty["parameters"]["config"]["fault_enabled_mask"], 0);
        assert!(
            array(&empty["parameters"]["policy"]["faults"])
                .iter()
                .all(|f| f["enabled"] == false)
        );
        for (mask, kind, title) in rtcore::firmware_policy::FAULTS {
            let mut detection = json!({"kind":kind});
            if *kind == "phase_loss" {
                detection["durationMs"] = json!(50);
            }
            if *kind == "command" {
                detection["timeoutMs"] = json!(100);
            }
            if rtcore::temperature::KINDS.contains(kind) {
                detection["warningC"] = json!(80);
                detection["tripC"] = json!(100);
                detection["recoveryC"] = json!(70);
            }
            p["design"]["faults"] = json!([{"id":"selected-fault","code":mask,"name":title,"source":"app-fault",
                "severity":"error","action":"stop","latched":true,"recovery":"command","description":"","detection":detection}]);
            let report = inspect(&p);
            if let Some(reason) = rtcore::firmware_policy::fault_unavailable_reason(kind) {
                assert_eq!(report["supported"], false);
                assert!(report["issues"].to_string().contains(reason));
                continue;
            }
            assert_eq!(report["supported"], true, "{kind}: {}", report["issues"]);
            assert_eq!(report["parameters"]["config"]["fault_enabled_mask"], *mask);
            let enabled: Vec<_> = array(&report["parameters"]["policy"]["faults"])
                .iter()
                .filter(|f| f["enabled"] == true)
                .collect();
            assert_eq!(enabled.len(), 1);
            assert_eq!(enabled[0]["kind"], *kind);
        }
    }

    #[test]
    fn ethercat_is_not_included_when_the_project_disables_it() {
        let mut p = crate::example_document();
        assert!(ethercat_enabled(&p));
        p["instances"]["app-communication"]["enabled"] = json!(false);
        p["instances"]["app-communication"]["runtimeEnabled"] = json!(false);
        assert!(!ethercat_enabled(&p));
        let report = inspect(&p);
        assert_eq!(report["supported"], true, "{}", report["issues"]);
        let out = std::env::temp_dir().join(format!("abd-no-ethercat-{}", uuid::Uuid::new_v4()));
        super::super::foc::write_project(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../codebase"),
            &out,
            &p,
        )
        .unwrap();
        let features = std::fs::read_to_string(out.join("firmware/include/features.h")).unwrap();
        assert!(features.contains("#define ABD_ENABLE_ETHERCAT 0"));
        assert!(
            !out.join("firmware/application/communication/ecat.c")
                .exists()
        );
        assert!(
            out.join("firmware/hardware/platform/stm32h745/park.c")
                .is_file()
        );
        std::fs::remove_dir_all(out).unwrap();
    }

    #[test]
    fn unsupported_configuration_and_conflicting_recovery_are_rejected() {
        for (path, value) in [
            (
                "/instances/bsp-safety/parameters/cm7FaultSnapshot",
                json!(true),
            ),
            (
                "/instances/bsp-drivers/parameters/gateDriverModel",
                json!("DRV8353"),
            ),
            (
                "/instances/app-params/parameters/commitStrategy",
                json!("journal"),
            ),
            (
                "/instances/app-scheduler/parameters/profilingEnabled",
                json!(true),
            ),
            ("/design/schedule/tasks/2/frequencyHz", json!(0)),
            ("/execution/ipc/sharedAddress", json!(0x30000000u32)),
            ("/design/faults/0/recovery", json!("automatic")),
        ] {
            let mut p = crate::example_document();
            *p.pointer_mut(path).unwrap() = value;
            assert_eq!(inspect(&p)["supported"], false, "{path}");
        }
    }
}
