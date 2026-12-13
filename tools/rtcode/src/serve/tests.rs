use super::*;

#[test]
fn serve_emits_pure_project_data_without_subnormal_floats_or_ui_bloat() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let proj = root.join("projects/YITA_100P/YITA_100P.rtcode.json");
    let mut state = ServeState::new(root, Some(&proj)).expect("init serve state");
    let st = state.build_project_state();
    assert_eq!(st["tool"], "rtcode");
    assert_eq!(st["projectName"], "YITA_100P");
    assert_eq!(st["dirty"], false);
    assert_eq!(st["validation"]["totalErrors"], 0);
    assert_eq!(st["v3"]["board"]["mcu"], "HPM5E3Y");

    let raw_catalog = st["moduleCatalog"].to_string();
    assert!(
        !raw_catalog.contains("5e-324") && !raw_catalog.contains("0.000000000000"),
        "subnormal float sentinel must be sanitized"
    );

    let prof = handle_rpc_request(
        &mut state,
        &json!({"jsonrpc": "2.0", "id": 2, "method": "project.profile"}),
    )["result"]
        .clone();
    assert_eq!(prof["schema"], "rtlink-profile/v3");
    let prof_str = prof.to_string();
    assert!(!prof_str.contains("5e-324"));
    assert!(!prof_str.contains("\"unselected\""));

    let mutated = handle_rpc_request(
        &mut state,
        &json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "project.mutate",
            "params": { "op": "set_pointer", "pointer": "/name", "value": "YITA_100P_V2" }
        }),
    );
    assert_eq!(mutated["result"]["dirty"], true);
    assert_eq!(mutated["result"]["projectName"], "YITA_100P_V2");
}

#[test]
fn sdo_entries_strictly_mirror_configuration_cards_and_prerequisites() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let proj = root.join("projects/YITA_100P/YITA_100P.rtcode.json");
    let mut state = ServeState::new(root.clone(), Some(&proj)).expect("init serve state");
    let st = state.build_project_state();

    let filter_children = st["compiledChildren"]["algo-filter"].as_array().unwrap();
    assert!(filter_children.contains(&json!("temperature_low_pass")));
    assert!(!filter_children.contains(&json!("motor_temperature_low_pass")));
    assert!(!filter_children.contains(&json!("inverter_temperature_low_pass")));

    let obs_opts = st["availableOptions"]["observer"].as_array().unwrap();
    assert_eq!(obs_opts.len(), 2);
    assert_eq!(obs_opts[0]["value"], "sensorless");
    assert_eq!(obs_opts[0]["label"], "无感控制");
    let dob = obs_opts
        .iter()
        .find(|o| o["value"] == "torque_dob")
        .unwrap();
    assert_eq!(dob["disabled"], true);
    assert!(
        dob["disabledReason"]
            .as_str()
            .unwrap()
            .contains("力矩传感器")
    );

    let loop_opts = st["availableOptions"]["controlLoops"].as_array().unwrap();
    assert_eq!(
        loop_opts
            .iter()
            .map(|item| item["value"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["torque", "pd", "speed", "position"]
    );
    let tq_loop = loop_opts.iter().find(|o| o["value"] == "torque").unwrap();
    assert_eq!(tq_loop["disabled"], true);
    let pd_loop = loop_opts.iter().find(|o| o["value"] == "pd").unwrap();
    assert_eq!(pd_loop["label"], "PD环");

    let cal_opts = st["availableOptions"]["calibration"].as_array().unwrap();
    let enc_cal = cal_opts.iter().find(|o| o["value"] == "nonlinear").unwrap();
    assert_eq!(enc_cal["label"], "编码器标定");
    let rip_cal = cal_opts
        .iter()
        .find(|o| o["value"] == "torque_ripple")
        .unwrap();
    assert_eq!(rip_cal["label"], "负载力矩倍频辨识");
    assert_eq!(rip_cal["disabled"], true);

    let cal_mod = st["moduleCatalog"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == "app-calibration")
        .unwrap();
    let ez_keys: Vec<&str> = cal_mod["params"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p["key"].as_str())
        .filter(|k| k.starts_with("electricalZero"))
        .collect();
    assert_eq!(ez_keys, vec!["electricalZeroCurrentA"]);

    let prof = handle_rpc_request(
        &mut state,
        &json!({"jsonrpc": "2.0", "id": 10, "method": "project.profile"}),
    )["result"]
        .clone();
    let sdos = prof["sdo"].as_array().unwrap();
    assert!(!sdos.is_empty());
    for e in sdos {
        let id = e["id"].as_str().unwrap_or("");
        assert!(
            !id.starts_with("cal.")
                && !id.starts_with("hw-platform.")
                && !id.starts_with("hw-peripherals.")
                && id != "board.adc_reference_v",
            "unexpected non-card SDO entry: {id}"
        );
        assert!(
            !e["defaultValue"].is_null(),
            "SDO entry `{id}` must not have null defaultValue"
        );
        assert!(
            !id.contains("torqueDivider"),
            "unselected torque loop parameter leaked into SDO: {id}"
        );
    }
    let sections: Vec<&str> = sdos.iter().filter_map(|e| e["section"].as_str()).collect();
    assert!(sections.contains(&"电流采样"));
    assert!(sections.contains(&"电压采样"));
    assert!(sections.contains(&"PWM"));
    assert!(sections.contains(&"温度低通滤波器"));
    assert!(sections.contains(&"PD环"));

    let first_fault_id = st["faultRows"][0]["id"].as_str().unwrap().to_owned();
    assert!(st["faultRows"].as_array().unwrap().len() >= 10);
    for (idx, m_params) in [
        json!({"op": "set_angle_delay", "delayCycles": 1.8}),
        json!({"op": "set_current_offset_cal", "captureOnEnable": true, "offsetDurationMs": 64.0}),
        json!({"op": "set_optional_schedule_tasks", "tasks": ["sound"]}),
        json!({"op": "set_schedule_task_freq", "taskId": "sound", "frequencyHz": 1200.0}),
        json!({"op": "set_schedule_task_priority", "taskId": "diagnostics", "priority": 2}),
        json!({"op": "set_observer_selections", "selections": ["sensorless"]}),
        json!({"op": "set_sensorless_param", "value": "smo"}),
        json!({"op": "set_sensorless_child_param", "key": "gain", "value": 6.5}),
        json!({"op": "set_encoder_bitrate", "bitrate": 2_500_000.0}),
        json!({"op": "set_actuator_sensors", "sensors": ["encoder", "torque"]}),
        json!({"op": "set_torque_bitrate", "bitrate": 500_000.0}),
        json!({"op": "set_actuator_sensors", "sensors": ["encoder"]}),
        json!({"op": "set_fault_rule", "faultId": first_fault_id, "code": "0x4123", "severity": "warning", "action": "brake", "recovery": "power_cycle"}),
    ]
    .into_iter()
    .enumerate()
    {
        let resp = handle_rpc_request(
            &mut state,
            &json!({"jsonrpc": "2.0", "id": 20 + idx, "method": "project.mutate", "params": m_params}),
        );
        assert!(
            resp.get("error").is_none(),
            "project.mutate failed for {m_params}: {resp}"
        );
    }
    let updated = state.build_project_state();
    assert_eq!(updated["currentLoopExtras"]["angleDelayEnabled"], true);
    assert_eq!(updated["currentLoopExtras"]["angleDelayCycles"], 1.8);
    assert_eq!(updated["currentSamplingExtras"]["captureOnEnable"], true);
    assert_eq!(updated["driverDevices"]["encoderBitrate"], 2_500_000);
    let enc_lbls: Vec<&str> = updated["driverDevices"]["encoderOptions"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|o| o["label"].as_str())
        .collect();
    assert_eq!(enc_lbls, vec!["弓望", "金刚"]);
    let tq_lbls: Vec<&str> = updated["driverDevices"]["torqueOptions"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|o| o["label"].as_str())
        .collect();
    assert_eq!(tq_lbls, vec!["坤维", "星汇", "蓝点", "三木禾"]);
    assert!(
        updated["observerSelections"]
            .as_array()
            .unwrap()
            .contains(&json!("sensorless"))
    );
    let sl_fields = updated["sensorlessFields"].as_array().unwrap();
    let forced_f = sl_fields
        .iter()
        .find(|f| f["key"] == "startupCurrentA")
        .unwrap();
    let hfi_f = sl_fields
        .iter()
        .find(|f| f["key"] == "hfiFrequencyHz")
        .unwrap();
    assert_eq!(forced_f["disabled"], false);
    assert_eq!(hfi_f["disabled"], true);
    assert!(
        updated["optionalScheduleTasks"]
            .as_array()
            .unwrap()
            .contains(&json!("sound"))
    );

    let tpl_bytes = std::fs::read(root.join("configuration/templates/joint-module.rtstudio.json"))
        .expect("read template");
    let tpl: Value = serde_json::from_slice(&tpl_bytes).expect("parse template");
    fn collect_rtcode_rpcs(v: &Value, out: &mut Vec<(String, Option<String>)>) {
        match v {
            Value::Object(m) => {
                if m.get("action").and_then(Value::as_str) == Some("rpc")
                    && m.get("service").and_then(Value::as_str) == Some("rtcode")
                    && let Some(method) = m.get("method").and_then(Value::as_str)
                {
                    let op = m
                        .get("params")
                        .and_then(|p| p.get("op"))
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                    out.push((method.to_owned(), op));
                }
                for val in m.values() {
                    collect_rtcode_rpcs(val, out);
                }
            }
            Value::Array(arr) => {
                for item in arr {
                    collect_rtcode_rpcs(item, out);
                }
            }
            _ => {}
        }
    }
    let mut rpcs = Vec::new();
    collect_rtcode_rpcs(&tpl, &mut rpcs);
    assert!(!rpcs.is_empty());
    let known_methods = [
        "daemon.info",
        "project.state",
        "project.mutate",
        "project.open",
        "project.new",
        "project.save",
        "project.generate",
        "project.build",
        "project.profile",
        "project.scope_profile",
    ];
    let known_ops = [
        "set_pointer",
        "set_mcu",
        "apply_board_preset",
        "apply_actuator_preset",
        "open_workspace_project",
        "toggle_module",
        "toggle_child",
        "set_compiled_children",
        "set_communication_selection",
        "set_canfd_config",
        "set_board_ntc",
        "set_observer_selections",
        "set_sensorless_param",
        "set_sensorless_child_param",
        "set_encoder_bitrate",
        "set_torque_bitrate",
        "set_angle_delay",
        "set_current_offset_cal",
        "set_optional_schedule_tasks",
        "set_schedule_task_freq",
        "set_schedule_task_priority",
        "set_selected_faults",
        "set_fault_rule",
        "set_fault_detection",
        "set_calibration_features",
        "set_actuator_sensors",
        "apply_driver_device",
        "bind_sensor_interface",
        "set_flash_mode",
        "set_flash_single",
        "set_flash_start",
        "set_flash_end",
        "rescan_toolchains",
        "set_codebase",
        "set_sdk",
        "reload_schemas",
        "recheck",
        "set_boot_mode",
        "export_bundle",
    ];
    for (m, op_opt) in rpcs {
        assert!(
            known_methods.contains(&m.as_str()),
            "template references unknown rtcode RPC method: {m}"
        );
        if let Some(op) = op_opt {
            assert!(
                known_ops.contains(&op.as_str()),
                "template references unknown project.mutate op: {op}"
            );
        }
    }
}

#[test]
fn blank_project_configures_yita_100p_field_by_field_with_zero_errors() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let mut state = ServeState::new(root, None).expect("init serve state");
    let _ = handle_rpc_request(
        &mut state,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "project.new"}),
    );

    let steps = vec![
        json!({"op": "set_pointer", "pointer": "/name", "value": "YITA_100P_LIVE"}),
        json!({"op": "apply_board_preset", "presetId": "ytd-hpm5e3y"}),
        json!({"op": "set_pointer", "pointer": "/catalog/drivers/0/name", "value": "YITA_100P"}),
        json!({"op": "set_pointer", "pointer": "/catalog/drivers/0/ratedCurrentA", "value": 8.0}),
        json!({"op": "set_pointer", "pointer": "/catalog/drivers/0/maxCurrentA", "value": 10.0}),
        json!({"op": "set_pointer", "pointer": "/catalog/drivers/0/shuntResistanceOhm", "value": 0.002}),
        json!({"op": "set_pointer", "pointer": "/catalog/drivers/0/currentAmplifierGain", "value": 10.0}),
        json!({"op": "set_pointer", "pointer": "/catalog/drivers/0/phaseCurrentScale", "value": 50.0}),
        json!({"op": "set_pointer", "pointer": "/catalog/drivers/0/adcBits", "value": 16}),
        json!({"op": "set_pointer", "pointer": "/catalog/drivers/0/busVoltageV", "value": 48.0}),
        json!({"op": "set_pointer", "pointer": "/catalog/drivers/0/busVoltageScale", "value": 25.0}),
        json!({"op": "set_pointer", "pointer": "/catalog/drivers/0/pwmHz", "value": 20000}),
        json!({"op": "set_pointer", "pointer": "/instances/hw-peripherals/parameters/currentLoopDivider", "value": 1}),
        json!({"op": "set_pointer", "pointer": "/catalog/drivers/0/deadtimeNs", "value": 500}),
        json!({"op": "apply_driver_device", "role": "gate", "deviceId": "discrete"}),
        json!({"op": "set_pointer", "pointer": "/instances/hw-drivers/parameters/gateDriverEnablePin", "value": "PF06"}),
        json!({"op": "set_pointer", "pointer": "/instances/hw-drivers/parameters/gateDriverEnableLevel", "value": "low"}),
        json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/name", "value": "YITA_100P"}),
        json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/polePairs", "value": 14}),
        json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/resistanceOhm", "value": 0.095833333}),
        json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/inductanceDH", "value": 0.000089633333333}),
        json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/inductanceQH", "value": 0.0000932}),
        json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/fluxWb", "value": 0.006063}),
        json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/inertiaKgM2", "value": 0.00001}),
        json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/ratedCurrentA", "value": 6.0}),
        json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/maxCurrentA", "value": 8.0}),
        json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/ratedSpeedRpm", "value": 1000.0}),
        json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/maxSpeedRpm", "value": 3000.0}),
        json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/ntcModel", "value": "B3900_100K"}),
        json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/warningTemperatureC", "value": 85.0}),
        json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/maxTemperatureC", "value": 105.0}),
        json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/reducer/ratio", "value": 22.1538}),
        json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/ratedTorqueNm", "value": 45.0}),
        json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/reducer/maxOutputTorqueNm", "value": 90.0}),
        json!({"op": "set_actuator_sensors", "sensors": ["encoder"]}),
        json!({"op": "apply_driver_device", "role": "encoder", "deviceId": "gw"}),
        json!({"op": "bind_sensor_interface", "role": "encoder", "target": "UART0"}),
        json!({"op": "set_encoder_bitrate", "bitrate": 2_500_000.0}),
        json!({"op": "set_pointer", "pointer": "/instances/algo-current/parameters/bandwidthHz", "value": 1000.0}),
        json!({"op": "set_pointer", "pointer": "/instances/algo-current/parameters/angleSource", "value": "encoder"}),
        json!({"op": "set_angle_delay", "delayCycles": 1.5}),
        json!({"op": "set_pointer", "pointer": "/instances/algo-modulation/parameters/method", "value": "svpwm"}),
        json!({"op": "set_pointer", "pointer": "/instances/algo-modulation/parameters/dutyMin", "value": 0.05}),
        json!({"op": "set_pointer", "pointer": "/instances/algo-modulation/parameters/dutyMax", "value": 0.99}),
        json!({"op": "set_compiled_children", "moduleId": "algo-filter", "types": ["temperature_low_pass"]}),
        json!({"op": "set_pointer", "pointer": "/instances/algo-filter/parameters/children/0/parameters/cutoffHz", "value": 0.8}),
        json!({"op": "set_schedule_task_freq", "taskId": "diagnostics", "frequencyHz": 1000.0}),
        json!({"op": "set_schedule_task_freq", "taskId": "control", "frequencyHz": 4000.0}),
        json!({"op": "set_pointer", "pointer": "/instances/app-control/parameters/controlLoops", "value": ["speed", "position", "pd"]}),
        json!({"op": "set_pointer", "pointer": "/instances/app-control/parameters/positionFeedback", "value": "motor_reduction"}),
        json!({"op": "set_pointer", "pointer": "/instances/app-control/parameters/speedFeedback/motor_reduction/method", "value": "pll"}),
        json!({"op": "set_pointer", "pointer": "/instances/app-control/parameters/speedFeedback/motor_reduction/bandwidthHz", "value": 159.0}),
        json!({"op": "set_pointer", "pointer": "/instances/app-control/parameters/speedKp", "value": 7.0}),
        json!({"op": "set_pointer", "pointer": "/instances/app-control/parameters/speedKi", "value": 10.0}),
        json!({"op": "set_pointer", "pointer": "/instances/app-control/parameters/speedKd", "value": 0.0}),
        json!({"op": "set_pointer", "pointer": "/instances/app-control/parameters/positionKp", "value": 15.0}),
        json!({"op": "set_pointer", "pointer": "/instances/app-control/parameters/positionKi", "value": 0.0}),
        json!({"op": "set_pointer", "pointer": "/instances/app-control/parameters/positionKd", "value": 0.0}),
        json!({"op": "set_pointer", "pointer": "/instances/app-control/parameters/pdKp", "value": 0.5}),
        json!({"op": "set_pointer", "pointer": "/instances/app-control/parameters/pdKd", "value": 0.05}),
        json!({"op": "set_pointer", "pointer": "/instances/app-state/parameters/stateMachine", "value": "cia402"}),
        json!({"op": "set_pointer", "pointer": "/instances/app-state/parameters/cia402Modes", "value": ["pp", "pv", "pt", "csp", "csv", "cst", "pd", "asc"]}),
        json!({"op": "set_pointer", "pointer": "/instances/app-state/parameters/profileVelocityRadS", "value": 0.3}),
        json!({"op": "set_pointer", "pointer": "/instances/app-state/parameters/profileAccelerationRadS2", "value": 0.5}),
        json!({"op": "set_pointer", "pointer": "/instances/app-state/parameters/profileDecelerationRadS2", "value": 1.0}),
        json!({"op": "set_pointer", "pointer": "/instances/app-state/parameters/profileTorqueSlopeNmS", "value": 0.5}),
        json!({"op": "set_pointer", "pointer": "/instances/app-state/parameters/profilePositionWindowRad", "value": 0.02}),
        json!({"op": "set_pointer", "pointer": "/instances/app-state/parameters/profileVelocityWindowRadS", "value": 0.03}),
        json!({"op": "set_pointer", "pointer": "/instances/app-state/parameters/profileTorqueWindowNm", "value": 0.03}),
        json!({"op": "set_pointer", "pointer": "/instances/app-state/parameters/profileTargetTimeMs", "value": 100}),
        json!({"op": "set_calibration_features", "features": ["electrical_zero"]}),
        json!({"op": "set_pointer", "pointer": "/instances/app-calibration/parameters/electricalZeroCurrentA", "value": 5.0}),
        json!({"op": "set_selected_faults", "kinds": [
            "phase_current", "bus_undervoltage", "bus_overvoltage",
            "encoder_electrical_offset", "phase_current_offset", "adc",
            "motor_overtemperature", "inverter_overtemperature", "foc_interrupt_timeout",
            "encoder_timeout", "encoder_checksum", "overspeed", "control_oscillation"
        ]}),
        json!({"op": "set_pointer", "pointer": "/build/optimization", "value": "O3"}),
        json!({"op": "set_pointer", "pointer": "/build/lto", "value": true}),
        json!({"op": "set_boot_mode", "mode": "none"}),
    ];

    for (i, step) in steps.into_iter().enumerate() {
        let resp = handle_rpc_request(
            &mut state,
            &json!({"jsonrpc": "2.0", "id": 100 + i, "method": "project.mutate", "params": step}),
        );
        assert!(
            resp.get("error").is_none(),
            "step #{i} ({step}) failed: {resp}"
        );
    }

    let st = state.build_project_state();
    assert_eq!(
        st["validation"]["totalErrors"],
        0,
        "expected 0 validation errors, got: {}",
        serde_json::to_string_pretty(&st["validation"]).unwrap()
    );
    let view = crate::build_view(&state.configuration);
    let hpm_check = crate::generator::boards::hpm::inspect(&view);
    assert_eq!(
        hpm_check["ready"],
        true,
        "expected HPM5E3Y board adapter ready, got issues: {}",
        serde_json::to_string_pretty(&hpm_check["issues"]).unwrap()
    );
}

#[test]
fn all_sixteen_neo_actuators_pair_cleanly_from_blank_project() {
    let root = crate::workspace_root();
    let generator = crate::generator::Generator::with_assets(&root, &root);
    let neo_ids = [
        "neo_45e",
        "neo_45h",
        "neo_50e",
        "neo_55h_kw",
        "neo_55h_ld",
        "neo_55h_smh",
        "neo_65h_kw",
        "neo_65h_ld",
        "neo_65h_smh",
        "neo_75h_kw",
        "neo_75h_ld",
        "neo_75h_smh",
        "neo_80e",
        "neo_95e",
        "neo_95e_mini",
        "neo_125e",
    ];

    let mut state = ServeState::new(root, None).expect("init serve state");
    state.new_project();
    state
        .apply_mutation(&json!({"op": "apply_board_preset", "presetId": "neo"}))
        .expect("apply neo board preset");

    for act_id in neo_ids {
        state
            .apply_mutation(&json!({"op": "apply_actuator_preset", "presetId": act_id}))
            .unwrap_or_else(|e| panic!("apply {act_id} failed: {e}"));
        let st = state.build_project_state();
        assert_eq!(
            st["validation"]["totalErrors"],
            0,
            "expected 0 validation errors for {act_id}, got: {}",
            serde_json::to_string_pretty(&st["validation"]).unwrap()
        );
        let view = crate::build_view(&state.configuration);
        let inspection = generator.inspect(&view);
        assert_eq!(
            inspection["firmwareReady"],
            true,
            "expected firmwareReady=true for {act_id}, got: {}",
            serde_json::to_string_pretty(&inspection).unwrap()
        );
        let v3 = crate::project_v3::compact_to_v3(&state.configuration);
        let mut roundtripped = crate::project_v3::expand_v3_to_internal(&v3);
        crate::firmware_policy::initialize(&mut roundtripped);
        let rt_view = crate::build_view(&roundtripped);
        let rt_inspection = generator.inspect(&rt_view);
        assert_eq!(
            rt_inspection["firmwareReady"],
            true,
            "expected v3 roundtrip firmwareReady=true for {act_id}, got: {}",
            serde_json::to_string_pretty(&rt_inspection).unwrap()
        );
    }
}

#[test]
fn offline_parameters_follow_compiled_features_and_are_read_only() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    for (name, torque) in [
        ("YITA_100P", false),
        ("NEO_125E", false),
        ("NEO_75H_KW", true),
    ] {
        let proj = root.join(format!("projects/{name}/{name}.rtcode.json"));
        let state = ServeState::new(root.to_path_buf(), Some(&proj)).unwrap();
        let doc = state.build_project_state();
        let rows = doc["sdoPreview"].as_array().unwrap();
        assert!(!rows.is_empty());
        assert!(rows.iter().all(|e| e["preview"] == true
            && e["writable"] == false
            && e["parameterId"].is_number()));
        assert_eq!(rows.iter().any(|e| e["parameterId"] == 0x6000), torque);
        if name == "YITA_100P" {
            for id in [
                0x2002, 0x4003, 0x4004, 0x4202, 0x4203, 0x4204, 0x4304, 0x7207, 0x7208, 0x7211,
                0x7212, 0x7213, 0x7221, 0x7222, 0x7223,
            ]
            .into_iter()
            .chain(0x7301..=0x7308)
            {
                assert!(
                    rows.iter().any(|e| e["parameterId"] == id),
                    "{name} {id:#x}"
                );
            }
            assert!(!rows.iter().any(|e| e["parameterId"] == 0x4401));
        }
        for needed in [
            0x5002, 0x6301, 0x6302, 0x7001, 0x7003, 0x7004, 0x7005, 0x7006, 0x7101,
        ] {
            assert!(
                rows.iter().any(|e| e["parameterId"] == needed),
                "{name} {needed:#x}"
            );
        }
        assert!(
            rows.windows(2)
                .all(|pair| pair[0]["parameterId"].as_u64() < pair[1]["parameterId"].as_u64())
        );
        for row in rows {
            assert!(!matches!(
                row["parameterId"].as_u64(),
                Some(0x7102 | 0x5101 | 0x5102)
            ));
            if row["type"] != "bool" {
                let value = row["value"].as_f64().unwrap();
                assert!(
                    (row["min"].as_f64().unwrap()..=row["max"].as_f64().unwrap()).contains(&value),
                    "{name}: {row}"
                );
            }
        }
        assert!(
            rows.iter()
                .all(|e| e["label"] != "控制环" && e["label"] != "控制环选择")
        );
    }
}
