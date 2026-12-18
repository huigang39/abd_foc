use super::*;
mod extensions;
mod fault_limits;

#[test]
fn fault_views_share_selector_order_without_rewriting_rules() {
    let options = build_available_feature_options(&json!({}));
    let faults = options["faults"].as_array().unwrap();
    let kinds: Vec<_> = faults.iter().map(|o| o["value"].as_str().unwrap()).collect();
    let groups: Vec<_> = faults.iter().map(|o| o["group"].as_str().unwrap()).collect();
    let mut categories = groups.clone();
    categories.dedup();
    assert_eq!(categories, ["执行器", "驱动板", "软件", "校准"]);
    assert_eq!(faults.iter().find(|o| o["value"] == "overspeed").unwrap()["group"], "软件");
    let actuator = &kinds[..groups.iter().take_while(|g| **g == "执行器").count()];
    assert!(actuator.ends_with(&[
        "encoder_timeout", "encoder_checksum", "torque_timeout", "torque_checksum",
        "gw_overspeed", "gw_airgap", "gw_overtemperature",
    ]));
    let gw: Vec<_> = faults.iter().filter(|o| o["subgroup"] == "弓望").collect();
    assert_eq!(gw.len(), 3);
    for option in gw {
        assert_eq!(option["group"], "执行器");
        assert!(option["value"].as_str().unwrap().starts_with("gw_"));
        assert!(!option["label"].as_str().unwrap().contains("弓望"));
    }

    let mut rules: Vec<_> = kinds.iter().enumerate().rev().map(|(i, kind)| json!({
        "id": format!("custom-{i}"), "code": 0x4100 + i, "description": "原有说明",
        "detection": {"kind": kind, "failureDurationMs": 11 + i}
    })).collect();
    for kind in ["legacy-b", "legacy-a"] {
        rules.push(json!({"id":kind, "detection":{"kind":kind}}));
    }
    let config = json!({"design":{"faults":rules}});
    let (selected, rows, cards) = build_fault_views(&config, &options["faults"]);
    assert_eq!(config["design"]["faults"], json!(rules));
    assert_eq!(&selected[..kinds.len()], json!(kinds).as_array().unwrap());
    assert_eq!(&selected[kinds.len()..], &[json!("legacy-b"), json!("legacy-a")]);
    assert_eq!(rows.len(), selected.len());
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(row["kind"], selected[i]);
        if i < kinds.len() {
            assert_eq!(row["group"], groups[i]);
            assert_eq!(row["id"], format!("custom-{i}"));
            assert_eq!(row["subgroup"], faults[i]["subgroup"]);
            assert_eq!(row["code"], 0x4100 + i);
            assert!(row["reason"].as_str().is_some_and(|v| !v.is_empty()));
        }
    }
    assert!(!cards.is_empty());
    let mut remaining = rows.iter();
    for card in cards {
        let row = remaining.find(|r| r["kind"] == card["kind"]).unwrap();
        assert_eq!(card["id"], row["id"]);
        for field in card["fields"].as_array().unwrap() {
            assert_eq!(field["faultId"], row["id"]);
        }
    }
}

#[test]
fn calibration_policies_are_independent_and_survive_project_roundtrip() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let sandbox = tempfile::tempdir().unwrap();
    let project = sandbox.path().join("NEO_75H_KW.rtcode.json");
    std::fs::copy(root.join("projects/NEO_75H_KW/NEO_75H_KW.rtcode.json"), &project).unwrap();
    let mut service = ProjectService::new(root, Some(&project)).unwrap();
    let doc = service.build_project_state();
    let options = configuration::items(&doc["availableOptions"]["faults"]);
    let detailed: Vec<_> = options.iter().filter(|o| o["codeHex"].is_string()).collect();
    assert_eq!(detailed.len(), 54);
    assert!(!options.iter().any(|o| o["value"] == "sensorless"));
    for (kind, title) in [("phase_current_offset", "相电流零偏异常"), ("adc", "相电流采样异常")] {
        assert!(options.iter().any(|o| o["value"] == kind && o["label"] == title));
    }
    assert!(!configuration::items(&doc["faultRows"]).iter().any(|r| r["kind"] == "sensorless"));
    let mut groups = detailed.iter().filter_map(|o|o["subgroup"].as_str()).collect::<Vec<_>>();
    groups.dedup();
    assert_eq!(groups, ["编码器标定","电角度零位校准","摩擦辨识","负载力矩倍频辨识","力矩传感器标零"]);
    let encoder: Vec<_> = detailed.iter().filter(|o| o["subgroup"] == "编码器标定")
        .map(|o| o["codeHex"].as_str().unwrap()).collect();
    assert_eq!(encoder, [
        "0xC0E1","0xC0E2","0xC0E3","0xC0E4","0xC0E5","0xC0E6","0xC0E7",
        "0xC0F0","0xC0F1","0xC0F2","0xC0F3","0xC0F4","0xC0F7"
    ]);
    assert!(doc.get("softwareFaultRows").is_none() && doc.get("calibrationFaultRows").is_none());
    let software: Vec<_> = detailed.iter().filter(|o| o["group"] == "软件").collect();
    assert_eq!(software.iter().map(|r| r["codeHex"].as_str().unwrap()).collect::<Vec<_>>(), ["0xC0F5","0xC0F6","0xC0F8","0xC0F9"]);
    assert_eq!(detailed.len() - software.len(), 50);
    for o in &detailed {
        let local = software.iter().any(|r| r["codeHex"] == o["codeHex"]);
        assert_eq!(o["group"], if local { "软件" } else { "校准" });
        if local { assert!(o.get("subgroup").is_none()); }
        assert_ne!(o["disabled"], true);
    }
    let initial = configuration::items(&doc["faultRows"]);
    assert!(!options.iter().any(|o| o["value"] == "torque_zero"));
    assert_eq!(initial.iter().filter(|o| o["subgroup"] == "力矩传感器标零").count(), 11);
    let mut selected = configuration::items(&doc["selectedFaultKinds"]).to_vec();
    for option in &detailed {
        if !selected.contains(&option["value"]) {
            selected.push(option["value"].clone());
        }
    }
    service.apply_mutation(&json!({"op":"set_selected_faults","kinds":selected})).unwrap();
    let all = service.build_project_state();
    let rules = configuration::items(&all["faultRows"]);
    for opt in &detailed {
        let row = rules.iter().find(|row| row["kind"] == opt["value"]).unwrap();
        assert_eq!(row["codeHex"], opt["codeHex"]);
        assert_eq!(row["group"], opt["group"]);
        assert_eq!(row["subgroup"], opt["subgroup"]);
        assert!(row.get("fixedCode").is_none());
        assert!(row["reason"].as_str().is_some_and(|s| !s.is_empty()));
    }
    for (hex, action, severity, recovery) in [
        ("0xC0E7","stop","error","command"), ("0xC0F7","none","warning","command"),
        ("0xC044","brake","error","command"), ("0xC045","none","warning","command"),
        ("0xC046","stop","error","power_cycle"), ("0xC052","brake","error","power_cycle"),
    ] {
        let row = rules.iter().find(|row| row["codeHex"] == hex).unwrap();
        service.apply_mutation(&json!({"op":"set_fault_rule","faultId":row["id"],
            "action":action, "severity":severity, "recovery":recovery})).unwrap();
    }
    selected.retain(|o| o != "calibration_c047");
    service.apply_mutation(&json!({"op":"set_selected_faults","kinds":selected})).unwrap();
    let compact = crate::project_v3::compact_to_v3(&service.configuration);
    let mut reopened = crate::project_v3::expand_v3_to_internal(&compact);
    configuration::normalize_project(&mut reopened);
    let view = crate::build_view(&reopened);
    let generated = crate::generator::foc::configuration(&view).unwrap();
    let policies = configuration::items(&generated["config"]["calibration_fault_policy"]);
    assert_eq!(policies.len(), 256);
    assert_eq!(policies.iter().filter(|v| **v != 0).count(), 53);
    assert_eq!(policies[0x36], 0);
    assert_eq!(policies[0x3f], 0);
    assert_eq!(policies[0xf3], 1);
    assert_eq!(policies[0xe7], 1);
    assert_eq!(policies[0xf7], 19);
    for (index, expected) in [(0x44,5),(0x45,19),(0x46,9),(0x47,0),(0x52,13)] {
        assert_eq!(policies[index], expected);
    }
}

#[test]
fn sensorless_policies_are_independent_of_encoder_calibration() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("NEO_75H_KW.rtcode.json");
    std::fs::copy(root.join("projects/NEO_75H_KW/NEO_75H_KW.rtcode.json"), &project).unwrap();
    let mut service = ProjectService::new(root, Some(&project)).unwrap();
    let mut selected = service.build_project_state()["selectedFaultKinds"].clone();
    for kind in ["calibration_c0f3", "calibration_c0f5", "calibration_c0f6"] {
        selected.as_array_mut().unwrap().push(json!(kind));
    }
    service.apply_mutation(&json!({"op":"set_selected_faults","kinds":selected})).unwrap();
    let cal = &mut service.configuration["instances"]["app-calibration"]["parameters"];
    cal["nonlinearSource"] = json!("forced");
    for key in ["procedures", "enabledProcedures"] {
        cal[key].as_array_mut().unwrap().retain(|v| v != "motor_encoder_nonlinear");
    }
    let state = service.build_project_state();
    for key in ["/faultRows", "/availableOptions/faults"] {
        let rows = configuration::items(state.pointer(key).unwrap());
        assert!(!rows.iter().any(|r| r["codeHex"] == "0xC0F3"));
        for code in ["0xC0F5", "0xC0F6"] {
            assert!(rows.iter().any(|r| r["codeHex"] == code && r["group"] == "软件" && r["subgroup"].is_null()));
        }
    }
    service.apply_mutation(&json!({"op":"set_selected_faults","kinds":state["selectedFaultKinds"]})).unwrap();
    let generate = |c: &Value| crate::generator::foc::configuration(&crate::build_view(c)).unwrap()["config"]["calibration_fault_policy"].clone();
    let enabled = generate(&service.configuration);
    assert_eq!(enabled[0xf3], 0);
    assert_eq!(enabled[0xf5], 1);
    assert_eq!(enabled[0xf6], 1);
    assert_eq!(enabled[0xf8], 1);
    assert_eq!(enabled[0xf9], 1);
    assert_eq!(enabled[0xfa], 0);
}

#[test]
fn sensorless_rule_migrates_once_and_gates_the_selected_startup_method() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let src = root.join("projects/NEO_75H_KW/NEO_75H_KW.rtcode.json");
    let mut old: Value = serde_json::from_slice(&std::fs::read(src).unwrap()).unwrap();
    let keep = |kind: &Value| !matches!(kind.as_str(), Some("sensorless" |
        "calibration_c0f5" | "calibration_c0f6" | "calibration_c0f8" |
        "calibration_c0f9" | "calibration_c0fa"));
    let rules = old["firmware"]["faultRules"].as_array_mut().unwrap();
    rules.retain(|r| keep(&r["detection"]["kind"]));
    let mut rule = crate::deployment::calibration_faults::legacy_sensorless_rule("sensorless").unwrap();
    rule["action"] = json!("brake");
    rule["recovery"] = json!("power_cycle");
    rules.push(rule);
    if let Some(active) = old["firmware"]["activeFaultKinds"].as_array_mut() {
        active.retain(keep);
        active.push(json!("sensorless"));
    }
    let mut p = crate::project_v3::expand_v3_to_internal(&old);
    configuration::normalize_project(&mut p);
    let build = |p:&Value| crate::generator::foc::configuration(&crate::build_view(p)).unwrap();
    let ready = |v:&Value| v["config"]["fault_enabled_mask"].as_u64().unwrap() & (1 << 30) != 0;
    for hfi in [false, true] {
        p["instances"]["algo-observer"]["parameters"]["sensorlessStartup"] = json!(if hfi {"hfi"} else {"forced"});
        let actual = build(&p);
        assert!(ready(&actual));
        assert!(!configuration::items(&actual["policy"]["faults"]).iter().any(|f| f["kind"]=="sensorless"));
        for i in [0xf5usize,0xf6,0xf8,0xf9,0xfa] {
            assert_eq!(actual["config"]["calibration_fault_policy"][i], if i==0xfa && !hfi {0} else {13});
            let mut removed = p.clone();
            let kind = format!("calibration_c0{i:02x}");
            removed["design"]["faults"].as_array_mut().unwrap().retain(|f| f["detection"]["kind"] != kind);
            let saved = crate::project_v3::compact_to_v3(&removed);
            let restored = crate::project_v3::expand_v3_to_internal(&saved);
            let after = build(&restored);
            assert_eq!(ready(&after), i==0xfa && !hfi, "{kind} hfi={hfi}");
        }
    }
    let mut legacy = crate::deployment::calibration_faults::legacy_sensorless_rule("sensorless").unwrap();
    legacy["action"] = json!("brake");
    let mut rules = vec![legacy, json!({"detection":{"kind":"calibration_c0f6"},"action":"stop"})];
    for _ in 0..2 { crate::deployment::calibration_faults::expand_sensorless(&mut rules); }
    assert_eq!(rules.len(),5);
    assert_eq!(rules[0]["action"],"stop");
    assert!(rules[1..].iter().all(|r| r["action"]=="brake"));
}

#[test]
fn old_axis_stages_merge_only_with_consistent_responses() {
    use crate::deployment::calibration_faults::{legacy_axis_rule, merge_encoder_replies};
    let left = legacy_axis_rule("calibration_c036").unwrap();
    let right = legacy_axis_rule("calibration_c03f").unwrap();
    let mut rules = vec![left, right];
    rules[0]["action"] = json!("brake");
    let mut conflicts = rules.clone();
    merge_encoder_replies(&mut conflicts);
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0]["legacyReplyRules"], json!(rules));
    rules[1]["action"] = json!("brake");
    merge_encoder_replies(&mut rules);
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0]["detection"]["kind"], "calibration_c0f3");
    assert_eq!(rules[0]["code"], 0xc0f3);
    assert_eq!(rules[0]["action"], "brake");
    assert!(rules[0].get("legacyReplyRules").is_none());
    for code in [0xc036, 0xc03f] {
        assert!(rt_shared::drive_error::calibration_detail(code).is_some());
        assert!(!rt_shared::drive_error::CALIBRATION_ERRORS.iter().any(|r| r.0 == code));
    }
}

#[test]
fn legacy_fault_labels_accept_both_colons_without_changing_other_titles() {
    use crate::deployment::calibration_faults::title;
    for label in ["弓望: 电机超速", "弓望：电机超速","电机超速"] {
        assert_eq!(title("gw_overspeed", label), "电机超速");
    }
    assert_eq!(title("overspeed","自定义: 超速"),"自定义: 超速");
    assert_eq!(title("sensorless", "无感启动 / 失锁"), rt_shared::drive_error::SENSORLESS_CONTROL_TITLE);
    assert_eq!(title("sensorless", "自定义故障名"), "自定义故障名");
    assert_eq!(title("phase_current_offset", "电流采样零偏超限"), "相电流零偏异常");
    assert_eq!(title("phase_current_offset", "自定义零偏"), "自定义零偏");
    assert_eq!(title("adc", "电流采样异常"), "相电流采样异常");
    assert_eq!(title("adc", "自定义采样"), "自定义采样");
}

#[test]
fn cli_export_preserves_blank_read_only_entries_and_preset_configuration() {
    let root = crate::workspace_root();
    let template = root.join("projects/NEO_65H_LD/NEO_65H_LD.rtcode.json");
    for (base, preset) in [
        (None, None),
        (None, Some("neo_75h_ld")),
        (Some(template.as_path()), None),
    ] {
        let exported = ProjectService::for_export(root.clone(), base, preset, preset, "Bench")
            .unwrap();
        let mut interactive = ProjectService::initialize(root.clone(), base, true).unwrap();
        if base.is_none() {
            interactive.new_project();
        }
        if let Some(id) = preset {
            for op in ["apply_board_preset", "apply_actuator_preset"] {
                interactive.apply_mutation(&json!({"op":op, "presetId":id})).unwrap();
            }
        }
        for (pointer, value) in [("/name", "Bench"), ("/id", "bench")] {
            interactive.apply_mutation(&json!({
                "op":"set_pointer", "pointer":pointer, "value":value
            })).unwrap();
        }
        assert_eq!(exported.configuration, interactive.configuration);
        if base.is_none() && preset.is_none() {
            let view = crate::build_view(&exported.configuration);
            let profile = rtlink_profile::build_rtlink_profile(&view, None);
            let rows = profile["sdo"].as_array().unwrap();
            assert!(!rows.is_empty());
            assert!(rows.iter().all(|entry| entry["writable"] == false));
        }
    }
}

#[test]
fn studio_without_a_project_does_not_load_the_cli_default() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    assert!(
        root.join("projects/YITA_100P/YITA_100P.rtcode.json")
            .is_file()
    );
    let state = ProjectService::initialize(root, None, true).unwrap();
    assert!(state.project_path.is_none());
    assert!(!state.is_dirty());
}

#[test]
fn external_boot_validates_the_library_independently_of_project_settings() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let project = root.join("projects/YITA_100P/YITA_100P.rtcode.json");
    let mut state = ProjectService::initialize(root, Some(&project), true).unwrap();
    deployment::set_boot_mode(&mut state.configuration, deployment::BootMode::External).unwrap();
    state.normalize_current();
    let snapshot = state.build_project_state();
    let environment = &snapshot["buildEnv"];
    assert_eq!(environment["bootMode"], "external");
    assert_eq!(environment["envChecks"][0]["ready"], true);
    assert_eq!(snapshot["validation"]["totalErrors"], 0);
    assert_eq!(
        environment["environmentError"].is_null(),
        environment["envChecks"][1]["ready"] == true
    );
}

#[test]
fn serve_emits_pure_project_data_without_subnormal_floats_or_ui_bloat() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let proj = root.join("projects/YITA_100P/YITA_100P.rtcode.json");
    let mut state = ProjectService::new(root, Some(&proj)).expect("init serve state");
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
fn reverting_edits_compares_against_build_and_save_independently() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = root.join("projects/NEO_75H_KW/NEO_75H_KW.rtcode.json");
    let mut state = ProjectService::initialize(root, Some(&path), true).unwrap();
    let name = state.configuration["name"].clone();
    let kv = "/instances/app-control/parameters/torqueKv";
    let gain = state.configuration.pointer(kv).unwrap().clone();
    let edit = |s: &mut ProjectService, key: &str, value: Value, indexed: bool| {
        let result = s.apply_mutation(&json!({
            "op":"set_pointer", "pointer":key, "value":value, "indexedField":indexed
        })).unwrap();
        (result["dirty"].as_bool().unwrap(), result["rebuildPending"].as_bool().unwrap())
    };
    let changed = json!("TEST_REVERT");
    assert_eq!(edit(&mut state, "/name", changed.clone(), false), (true, true));
    assert_eq!(edit(&mut state, kv, json!(12.25), true), (true, true));
    assert_eq!(edit(&mut state, "/name", name.clone(), false), (true, false));
    assert_eq!(edit(&mut state, kv, gain, true), (false, false));
    assert_eq!(edit(&mut state, "/name", changed.clone(), false), (true, true));
    state.accept_build();
    assert_eq!(edit(&mut state, "/name", name, false), (false, true));
    assert_eq!(edit(&mut state, "/name", changed, false), (true, false));
    assert_eq!(changes::fingerprint(&json!({"b":[1],"a":0})),
               changes::fingerprint(&json!({"a":-0.0,"b":[1.0]})));
}

#[test]
fn loop_tables_use_selected_controller_fields_and_put_dividers_first() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = root.join("projects/NEO_75H_KW/NEO_75H_KW.rtcode.json");
    let mut state = ProjectService::initialize(root, Some(&path), true).unwrap();
    let catalog = state.build_localized_module_catalog();
    let rows = |id: &str| {
        let module = catalog.iter().find(|m| m["id"] == id).unwrap();
        configuration::items(&module["params"])
    };
    let current = &rows("algo-current")[0];
    assert_eq!(current["key"], "currentLoopDivider");
    assert_eq!(current["label"], "PWM 分频系数");
    assert!(!rows("algo-current").iter().any(|field| field["key"] == "pwmHz"));
    assert_eq!(
        current["pointer"],
        "/instances/hw-peripherals/parameters/currentLoopDivider"
    );
    let control = rows("app-control");
    let keys = control
        .iter()
        .map(|p| configuration::string(&p["key"]))
        .collect::<Vec<_>>();
    for spec in configuration::items(&configuration::catalog()["motionLoops"]) {
        let divider = format!("{}Divider", configuration::string(&spec["id"]));
        let start = keys.iter().position(|key| *key == divider).unwrap();
        for (i, field) in configuration::items(&spec["fields"]).iter().enumerate() {
            assert_eq!(control[start + i + 1]["key"], field["key"]);
        }
    }
    assert_eq!(
        keys.len(),
        keys.iter().collect::<std::collections::HashSet<_>>().len()
    );
    assert!(!keys.contains(&"torqueKp"));
    for key in ["ifCurrentA", "vfVoltsPerHz", "vfBoostV", "openLoopAccelerationRadS2"] {
        assert!(!keys.contains(&key), "unexpected open-loop control {key}");
    }
    assert!(!include_str!("../../../../catalog/templates/joint-module.rtstudio.json")
        .contains("开环调试"));
    let kv = control.iter().find(|p| p["key"] == "torqueKv").unwrap();
    let ptr = kv["pointer"].as_str().unwrap();
    assert_eq!(state.configuration.pointer(ptr), Some(&kv["value"]));
    state
        .apply_mutation(&json!({"op":"set_pointer","pointer":ptr,"value":12.25}))
        .unwrap();
    assert_eq!(state.configuration.pointer(ptr), Some(&json!(12.25)));
    state.configuration["instances"]["app-control"]["parameters"]["controlLoops"] =
        json!(["speed", "pd"]);
    let catalog = state.build_localized_module_catalog();
    let control = catalog.iter().find(|m| m["id"] == "app-control").unwrap();
    assert!(!configuration::items(&control["params"]).iter().any(|p| {
        let key = configuration::string(&p["key"]);
        key.starts_with("torque") || key.starts_with("vibrationDamping")
    }));
}

#[test]
fn configuration_rows_and_firmware_use_the_same_sdo_indices() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = root.join("projects/NEO_75H_KW/NEO_75H_KW.rtcode.json");
    let mut state = ProjectService::new(root, Some(&path)).unwrap();
    let snapshot = state.build_project_state();
    let preview = configuration::items(&snapshot["sdoPreview"]);
    assert_eq!(preview[0]["index"], "0x1110");
    assert_eq!(preview[0]["group"], "电机参数");
    assert_eq!(preview.iter().find(|p| p["index"] == "0x1210").unwrap()["group"], "力矩传感器");
    for (path, index) in [
        ("$act/motor/polePairs", "0x1170"),
        ("$act/motor/ratedCurrentA", "0x1180"),
        ("$act/motor/ratedSpeedRpm", "0x1190"),
        ("$act/motor/maxSpeedRpm", "0x11A0"),
        ("$act/reducer/ratio", "0x1310"),
        ("$code/v3/actuator/reducer/ratedOutputTorqueNm", "0x1320"),
        ("$code/v3/actuator/reducer/maxOutputTorqueNm", "0x1330"),
    ] {
        assert_eq!(snapshot["sdoFieldIndices"][path], index);
        let row = preview.iter().find(|p| p["index"] == index).unwrap();
        assert_eq!(row["requiresDisabled"], true);
        assert_eq!(row["integer"], index == "0x1170");
    }
    assert_eq!(snapshot["sdoFieldIndices"]["$act/motor/maxCurrentA"], "0x1160");
    let module = |id: &str| {
        configuration::items(&snapshot["moduleCatalog"]).iter().find(|m| m["id"] == id).unwrap()
    };
    let controls = configuration::items(&module("app-control")["params"]);
    assert!(controls.iter().all(|p| !configuration::string(&p["key"]).starts_with("vibration")));
    for (key, expected) in [
        ("torqueDivider", "0x4210"), ("torqueKt", "0x4220"), ("torqueKv", "0x4240"),
        ("pdDivider", "0x4310"), ("speedDivider", "0x4410"), ("positionDivider", "0x4510"),
    ] {
        let row = controls.iter().find(|p| p["key"] == key).unwrap();
        assert_eq!(row["sdoIndex"], expected);
    }
    let cs = configuration::items(&module("algo-compensator")["children"]);
    let field = |kind: &str, key: &str| {
        let node = cs.iter().find(|c| c["type"] == kind).unwrap();
        configuration::items(&node["fields"]).iter().find(|f| f["key"] == key).unwrap()
    };
    for (kind, key, value) in [
        ("vibration_damping", "velocityGain", 7.5),
        ("vibration_damping", "limitNm", 7.0),
    ] {
        let row = field(kind, key);
        let index = row["sdoIndex"].as_str().unwrap();
        state.apply_mutation(&json!({"op":"set_pointer","pointer":row["pointer"],"value":value})).unwrap();
        let updated = state.build_project_state();
        let entry = configuration::items(&updated["sdoPreview"]).iter().find(|p| p["index"] == index).unwrap();
        assert_eq!(entry["value"], value);
        assert_eq!(entry["moduleId"], "algo-compensator");
    }
    let features = &mut state.configuration["instances"]["algo-compensator"]["parameters"]["children"];
    let vib = features.as_array_mut().unwrap().iter_mut().find(|c| c["type"] == "vibration_damping").unwrap();
    vib["enabled"] = json!(false);
    let updated = state.build_project_state();
    let rows = configuration::items(&updated["sdoPreview"]);
    assert!(!rows.is_empty());
    assert!(!rows.iter().any(|r| r["group"] == "振动抑制"));
    assert!(rows.iter().any(|r| r["index"] == "0x4210"));
}

#[test]
fn planning_options_follow_profile_modes_and_survive_project_reload() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let project = root.join("projects/YITA_100P/YITA_100P.rtcode.json");
    let mut service = ProjectService::new(root, Some(&project)).unwrap();
    let fields = |doc: &Value| {
        configuration::items(&doc["moduleCatalog"]).iter()
            .find(|m| m["id"] == "app-state").unwrap()["params"].as_array().unwrap().clone()
    };
    let initial = service.build_project_state();
    let params = fields(&initial);
    let shape = params.iter().find(|p| p["key"] == "profileShape").unwrap();
    assert_eq!(shape["value"], "trapezoid");
    assert_eq!(shape["options"][0]["label"], "梯形规划");
    assert_eq!(shape["options"][1]["label"], "S 型规划");
    assert!(params.iter().all(|p| p["key"] != "profileSmoothingTimeMs"));
    let set = |state: &mut ProjectService, key: &str, value: Value| {
        state.apply_mutation(&json!({
            "op":"set_pointer","pointer":format!("/instances/app-state/parameters/{key}"),"value":value
        })).unwrap();
    };
    set(&mut service, "profileShape", json!("s_curve"));
    let selected = service.build_project_state();
    let params = fields(&selected);
    let time = params.iter().find(|p| p["key"] == "profileSmoothingTimeMs").unwrap();
    assert_eq!(time["value"], 50);
    assert_eq!(time["sdoIndex"], "0xB100");
    set(&mut service, "profileSmoothingTimeMs", json!(37.5));
    let project = crate::project_v3::compact_to_v3(&service.configuration);
    let reopened = crate::project_v3::expand_v3_to_internal(&project);
    let view = crate::build_view(&reopened);
    let generated = crate::generator::foc::configuration(&view).unwrap();
    assert_eq!(generated["config"]["profile"]["smoothing_us"], 37500);
    let entries = rtlink_profile::runtime_preview(&view);
    assert!(entries.iter().any(|e| e["index"] == "0xB100" && e["value"] == 37.5));
    set(&mut service, "profileShape", json!("trapezoid"));
    let view = crate::build_view(&service.configuration);
    let generated = crate::generator::foc::configuration(&view).unwrap();
    assert_eq!(generated["config"]["profile"]["smoothing_us"], 0);
    assert!(!rtlink_profile::runtime_preview(&view).iter().any(|e| e["index"] == "0xB100"));
    set(&mut service, "profileShape", json!("s_curve"));
    set(&mut service, "cia402Modes", json!(["csv","cst","csp"]));
    assert!(fields(&service.build_project_state()).iter().all(|p| {
        p["key"] != "profileShape" && p["key"] != "profileSmoothingTimeMs"
    }));
    for bad in [
        json!({"profileShape":"unknown"}),
        json!({"profileShape":"s_curve","profileSmoothingTimeMs":0}),
        json!({"profileShape":"s_curve","profileSmoothingTimeMs":3000000}),
    ] {
        assert!(crate::control::modes::profile_smoothing_us(&bad).is_err());
    }
}

#[test]
fn temperature_filter_inputs_round_trip_to_independent_firmware_parameters() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let project = root.join("projects/YITA_100P/YITA_100P.rtcode.json");
    let mut state = ProjectService::new(root, Some(&project)).unwrap();
    let doc = state.build_project_state();
    let module = configuration::items(&doc["moduleCatalog"]).iter()
        .find(|m| m["id"] == "algo-filter").unwrap();
    let filter = configuration::items(&module["children"]).iter()
        .find(|c| c["type"] == "temperature_low_pass").unwrap();
    let fields = configuration::items(&filter["fields"]);
    assert_eq!(fields.len(), 2);
    for (field, key, label, index, hz) in [
        (&fields[0], "motorCutoffHz", "电机截止频率", "0x7310", 1.0),
        (&fields[1], "boardCutoffHz", "驱动板截止频率", "0x7320", 2.0),
    ] {
        assert_eq!(field["key"], key);
        assert_eq!(field["label"], label);
        assert_eq!(field["sdoIndex"], index);
        state.apply_mutation(&json!({"op":"set_pointer","pointer":field["pointer"],"value":hz})).unwrap();
    }
    let saved = crate::project_v3::compact_to_v3(&state.configuration);
    let mut reopened = crate::project_v3::expand_v3_to_internal(&saved);
    configuration::normalize_project(&mut reopened);
    let view = crate::build_view(&reopened);
    let generated = crate::generator::foc::configuration(&view).unwrap();
    assert_eq!(generated["config"]["motor_temperature_filter_us"], 159155);
    assert_eq!(generated["config"]["inverter_temperature_filter_us"], 79577);
    let preview = rtlink_profile::runtime_preview(&view);
    let profile = rtlink_profile::build_rtlink_profile(&view, None);
    for (index, hz) in [("0x7310", 1.0), ("0x7320", 2.0)] {
        let row = preview.iter().find(|row| row["index"] == index).unwrap();
        assert!((row["value"].as_f64().unwrap() - hz).abs() < 0.0001);
        let binding = format!("{index}:0x00");
        let entry = configuration::items(&profile["sdo"]).iter()
            .find(|entry| entry["binding"]["index"] == binding).unwrap();
        assert_eq!(entry["defaultValue"], hz);
        assert_eq!(entry["label"], row["label"]);
    }
}

#[test]
fn profile_objects_follow_the_device_indices_and_configuration_pages() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let groups = [
        "执行器", "驱动板", "电流环", "控制环", "调制器", "观测器", "滤波器",
        "补偿器", "校准", "调度器", "状态机", "通信", "故障",
    ];
    for (name, speed, pd) in [
        ("YITA_100P", "0x4420", "0x4320"),
        ("NEO_75H_LD", "0x4450", "0x4340"),
    ] {
        let project = root.join(format!("projects/{name}/{name}.rtcode.json"));
        let state = ProjectService::new(root.clone(), Some(&project)).unwrap();
        let view = crate::build_view(&state.configuration);
        let preview = rtlink_profile::runtime_preview(&view);
        let profile = rtlink_profile::build_rtlink_profile(&view, None);
        let entries = configuration::items(&profile["sdo"]);
        let mut by_id = std::collections::HashMap::new();
        let mut previous = 0;
        for entry in entries {
            let id = entry["id"].as_str().unwrap();
            let wire = entry["binding"]["index"].as_str().unwrap();
            let hex = wire.strip_suffix(":0x00").unwrap();
            let index = u16::from_str_radix(hex.strip_prefix("0x").unwrap(), 16).unwrap();
            assert!(index > previous, "{name} {id}");
            let page = match index {
                0x1240 | 0x1250 => "校准",
                _ => groups[(index >> 12) as usize - 1],
            };
            assert_eq!(entry["group"], page, "{name} {id}");
            assert!(by_id.insert(id, hex).is_none(), "{name} {id}");
            if !preview.iter().any(|row| row["index"] == hex) {
                assert_eq!(entry["writable"], false, "{name} {id}");
            }
            previous = index;
        }
        for row in preview {
            let id = row["profileId"].as_str().unwrap_or_else(|| row["id"].as_str().unwrap());
            assert_eq!(by_id[id], row["index"], "{name} {id}");
        }
        assert_eq!(by_id["actuator.resistance_ohm"], "0x1110");
        assert_eq!(by_id["actuator.inertia_kg_m2"], "0x1150");
        assert_eq!(by_id["board.max_current_a"], "0x2110");
        assert_eq!(by_id["algo-filter.temperature_low_pass.motorCutoffHz"], "0x7310");
        assert_eq!(by_id["algo-filter.temperature_low_pass.boardCutoffHz"], "0x7320");
        assert_eq!(by_id["app-control.pdKp"], pd);
        assert_eq!(by_id["app-control.speedKp"], speed);
        assert_eq!(by_id["app-scheduler.task_control_hz"], "0xA240");
    }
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
    let mut state = ProjectService::new(root.clone(), Some(&proj)).expect("init serve state");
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
    assert_eq!(pd_loop["label"], "PD 环");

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
    assert!(sections.contains(&"PD 环"));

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

    let tpl_bytes = std::fs::read(root.join("catalog/templates/joint-module.rtstudio.json"))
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
        "check_components",
        "update_component",
        "reload_schemas",
        "recheck",
        "set_boot_mode",
        "set_boot_jump_address",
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
    let mut state = ProjectService::new(root, None).expect("init serve state");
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
        json!({"op": "set_pointer", "pointer": "/instances/algo-modulation/parameters/dutyMax", "value": 0.99}),
        json!({"op": "set_compiled_children", "moduleId": "algo-filter", "types": ["temperature_low_pass"]}),
        json!({"op": "set_pointer", "pointer": "/instances/algo-filter/parameters/children/0/parameters/motorCutoffHz", "value": 0.8}),
        json!({"op": "set_pointer", "pointer": "/instances/algo-filter/parameters/children/0/parameters/boardCutoffHz", "value": 1.2}),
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

    let mut state = ProjectService::new(root, None).expect("init serve state");
    state.new_project();
    state
        .apply_mutation(&json!({"op": "apply_board_preset", "presetId": "neo"}))
        .expect("apply neo board preset");
    let base = state.build_project_state();
    assert_eq!(base["v3"]["board"]["id"], "neo");
    assert_eq!(base["boardPresetId"], "driver-0");

    for act_id in neo_ids {
        state
            .apply_mutation(&json!({"op": "apply_actuator_preset", "presetId": act_id}))
            .unwrap_or_else(|e| panic!("apply {act_id} failed: {e}"));
        let st = state.build_project_state();
        assert_eq!(st["v3"]["board"]["name"], act_id.to_ascii_uppercase());
        assert_eq!(st["v3"]["board"]["name"], st["v3"]["actuator"]["name"]);
        assert_eq!(st["v3"]["board"]["displayLabel"], st["v3"]["board"]["name"]);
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
fn torque_sensor_controls_and_calibration_readbacks_have_separate_cards() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = root.join("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json");
    let mut service = ProjectService::new(root, Some(&path)).unwrap();
    let initial = service.build_project_state();
    let template: Value = serde_json::from_str(include_str!(
        "../../../../catalog/templates/joint-module.rtstudio.json"
    )).unwrap();
    let page = configuration::items(&template["workspaces"]).iter()
        .flat_map(|w| configuration::items(&w["pages"]))
        .find(|p| p["id"] == "actuator").unwrap();
    let card = configuration::items(&page["blocks"]).iter()
        .find(|b| b["title"] == "力矩传感器").unwrap();
    assert!(configuration::items(&initial["actuatorSensors"]).contains(&json!("torque")));
    let fields = configuration::items(&card["children"][0]["children"]);
    assert!(configuration::items(&initial["driverDevices"]["gateOptions"]).iter()
        .any(|opt| opt["value"] == "discrete" && opt["label"] == "分立驱动"));
    let calibration = configuration::items(&template["workspaces"]).iter()
        .flat_map(|w| configuration::items(&w["pages"]))
        .find(|p| p["id"] == "app-calibration").unwrap();
    let results = configuration::items(&calibration["blocks"]).iter()
        .find(|b| b["title"] == "力矩传感器标零").unwrap();
    let gate = &results["when"];
    let path = gate["path"].as_str().unwrap().strip_prefix("$code").unwrap();
    assert_eq!(gate["contains"], "torque_zero");
    assert!(configuration::items(initial.pointer(path).unwrap()).contains(&gate["contains"]));
    for index in ["0x1240", "0x1250"] {
        let path = format!("$sdo/param.{}", &index[2..]);
        let rows = configuration::items(&results["children"][0]["children"]);
        let field = rows.iter().find(|f| f["valuePath"] == path).unwrap();
        assert!(!fields.iter().any(|f| f["valuePath"] == path));
        assert_eq!(initial["sdoFieldIndices"][&path], index);
        assert_eq!(field["requiresSdo"], true);
        assert_eq!(field["readonly"], true);
        assert!(field["onChange"].is_null());
        let preview = configuration::items(&initial["sdoPreview"]).iter()
            .find(|e| e["index"] == index).unwrap();
        assert_eq!(preview["moduleId"], "app-calibration");
        assert_eq!(preview["group"], results["title"]);
        assert_eq!(preview["writable"], false);
    }
    let retired = "torqueSensorResidualStiffnessNmRad";
    assert!(!template.to_string().contains(retired));
    assert!(initial["configuration"]["instances"]["hw-drivers"]["parameters"].get(retired).is_none());
    assert!(!initial["sdoFieldIndices"].as_object().unwrap().values().any(|v| v == "0x1260"));
    for (index, value) in [("0x1230", json!(2)), ("0x1270", json!(0.01))] {
        let field = fields.iter().find(|f| f["valuePath"].as_str().is_some_and(
            |p| initial["sdoFieldIndices"][p] == index
        )).unwrap_or_else(|| panic!("missing {index} on torque sensor card"));
        assert_eq!(field["requiresSdo"], true);
        let mut action = field["onChange"]["params"].clone();
        let pointer = action["pointer"].as_str().unwrap();
        assert_eq!(field["valuePath"], format!("$code/configuration{pointer}"));
        assert_eq!(initial["configuration"].pointer(pointer).and_then(Value::as_f64), Some(0.));
        action["value"] = value;
        service.apply_mutation(&action).unwrap();
    }
    let project = crate::project_v3::compact_to_v3(&service.configuration);
    let sensor = &project["actuator"]["sensors"]["torqueSensor"];
    assert_eq!(sensor["torqueSensorGain"], -1.1939);
    assert_eq!(sensor["torqueSensorResidualMode"], 2);
    let mut project = project;
    project["actuator"]["sensors"]["torqueSensor"][retired] = json!(45.5);
    let reopened = crate::project_v3::expand_v3_to_internal(&project);
    assert!(reopened["instances"]["hw-drivers"]["parameters"].get(retired).is_none());
    let view = crate::build_view(&reopened);
    let generated = crate::generator::foc::configuration(&view).unwrap();
    let config = &generated["config"]["torque"]["residual"];
    let entries = rtlink_profile::runtime_preview(&view);
    assert!(config.get("stiffness_nm_rad").is_none());
    assert!(!entries.iter().any(|e| e["index"] == "0x1260"));
    for (idx, key, value) in [
        ("0x1230", "mode", 2.), ("0x1270", "noise_nm", 0.01),
    ] {
        assert_eq!(config[key].as_f64(), Some(value));
        assert!(entries.iter().any(|e| e["index"] == idx && e["value"].as_f64() == Some(value)));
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
        let state = ProjectService::new(root.to_path_buf(), Some(&proj)).unwrap();
        let doc = state.build_project_state();
        let rows = doc["sdoPreview"].as_array().unwrap();
        assert!(!rows.is_empty());
        assert!(rows.iter().all(|e| e["preview"] == true
            && e["writable"] == false
            && e["parameterId"].is_number()));
        assert_eq!(rows.iter().any(|e| e["parameterId"] == 0x42C0), torque);
        assert!(!rows.iter().any(|e| e["parameterId"] == 0x1260));
        for index in [0x1230, 0x1240, 0x1250, 0x1270] {
            let entry = rows.iter().find(|r| r["parameterId"] == index);
            assert_eq!(entry.is_some(), torque, "{name} {index:#x}");
            if let Some(row) = entry {
                assert_eq!(row["value"].as_f64(), Some(0.));
                if index == 0x1230 {
                    assert_eq!(row["integer"], true);
                    assert_eq!(row["options"]["2"], "动态滞回");
                }
            }
        }
        if name == "YITA_100P" {
            for id in [
                0x5120, 0x4440, 0x4410, 0x4530, 0x4540, 0x4510, 0x4310, 0xD110, 0xD210, 0xD310,
                0xD320, 0xD330, 0xD410, 0xD420, 0xD430,
            ]
            .into_iter()
            .chain((0xB110..=0xB170).step_by(16))
            .chain([0xB190])
            {
                assert!(
                    rows.iter().any(|e| e["parameterId"] == id),
                    "{name} {id:#x}"
                );
            }
            assert!(!rows.iter().any(|e| e["parameterId"] == 0x4610));
        }
        assert!(rows.len() <= 192, "{name} exceeds the device SDO capacity");
        if name == "NEO_75H_LD" || name == "NEO_75H_KW" {
            for id in [0x11B0, 0x1280, 0x1290, 0x1410] {
                let row = rows.iter().find(|e| e["parameterId"] == id).unwrap();
                assert_eq!(row["requiresDisabled"], true);
                assert_eq!(row["integer"], true);
                assert!(!row["label"].as_str().unwrap().contains("保存重启"));
            }
        }
        for needed in [
            0x9220, 0x7310, 0x7320, 0x1160, 0x1110, 0x1120, 0x1130, 0x1140, 0x2110,
            0x1170, 0x1180, 0x1190, 0x11A0, 0x1310, 0x1320, 0x1330,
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
                Some(0x2120 | 0x5110 | 0x8310..=0x8370 | 0x9610 | 0x9620)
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
                .all(|e| e["label"] != "控制环" && e["label"] != "控制环开关")
        );
    }
}

#[test]
fn opening_an_unrelated_document_preserves_the_current_project() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().to_path_buf();
    let project = root.join("projects").join("fixture");
    std::fs::create_dir_all(&project).unwrap();
    let mut state = ProjectService::initialize(root, None, true).unwrap();
    let original = state.current_fingerprint();
    std::fs::write(project.join("fixture.json"), "{}").unwrap();
    std::fs::write(project.join("fixture.rtstudio.json"), "{}").unwrap();
    assert!(state.discover_workspace_projects().is_empty());
    for doc in [
        json!({"schemaVersion":3}),
        json!({"schema":"rtlink-profile/v3","schemaVersion":3}),
        json!({"configuration":{"board":{},"firmware":{},"actuator":{}}}),
    ] {
        std::fs::write(project.join("fixture.rtcode.json"), doc.to_string()).unwrap();
        assert!(state.discover_workspace_projects().is_empty());
        assert!(state.load_project(&project, false).is_err());
        assert!(state.project_path.is_none());
        assert_eq!(original, state.current_fingerprint());
    }
}

#[test]
fn external_jump_mutation_relinks_and_survives_project_reload() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let project = root.join("projects/YITA_100P/YITA_100P.rtcode.json");
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("YITA_100P.rtcode.json");
    std::fs::copy(project, &path).unwrap();
    let mut state = ProjectService::initialize(root.clone(), Some(&path), true).unwrap();
    let mutate = |address: &str| json!({"op":"set_boot_jump_address","value":address});
    state
        .apply_mutation(&json!({"op":"set_boot_mode","mode":"external"}))
        .unwrap();
    let initial = state.configuration.clone();
    for invalid in [
        "",
        "0x100000000",
        "-1",
        "0x80003000",
        "0x80010001",
        "0x80102000",
        "0x00000000",
    ] {
        assert!(state.apply_mutation(&mutate(invalid)).is_err(), "{invalid}");
        assert_eq!(state.configuration, initial);
    }
    let snapshot = state.apply_mutation(&mutate(" 0X80010000 ")).unwrap();
    assert_eq!(snapshot["buildEnv"]["bootJumpAddress"], "0x80010000");
    assert_eq!(snapshot["flashPlan"]["imageBase"], 0x8000_d000u64);
    assert_eq!(snapshot["flashPlan"]["expectedEntry"], 0x8001_0000u64);
    assert_eq!(snapshot["validation"]["totalErrors"], 0);
    assert_eq!(snapshot["flashPlan"]["segments"][0]["kib"], 52.0);
    state.save_project(None).unwrap();
    let mut reopened = ProjectService::initialize(root, Some(&path), true).unwrap();
    assert_eq!(
        reopened.build_project_state()["buildEnv"]["bootJumpAddress"],
        "0x80010000"
    );
    reopened
        .apply_mutation(&json!({"op":"set_boot_mode","mode":"none"}))
        .unwrap();
    assert!(reopened.apply_mutation(&mutate("0x8000B000")).is_err());
}

#[test]
fn external_stm32_jump_is_the_application_vector_table() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let project = root.join("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json");
    let mut state = ProjectService::initialize(root, Some(&project), true).unwrap();
    state
        .apply_mutation(&json!({"op":"set_boot_mode","mode":"external"}))
        .unwrap();
    let neo = state
        .apply_mutation(&json!({"op":"set_boot_jump_address","value":"0x08080000"}))
        .unwrap();
    assert_eq!(neo["buildEnv"]["bootJumpAddress"], "0x08080000");
    assert_eq!(neo["flashPlan"]["imageBase"], 0x0802_0000u64);
    assert_eq!(neo["flashPlan"]["bootVectorAddress"], 0x0808_0000u64);
    let snapshot = state
        .apply_mutation(&json!({"op":"set_boot_jump_address","value":"0x08040000"}))
        .unwrap();
    assert_eq!(snapshot["buildEnv"]["bootJumpAddress"], "0x08040000");
    assert_eq!(snapshot["flashPlan"]["imageBase"], 0x0804_0000u64);
    assert!(snapshot["flashPlan"]["expectedEntry"].is_null());
}

#[test]
fn programming_profile_matches_the_compiler_input_and_tracks_unsaved_edits() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for name in ["NEO_75H_LD", "NEO_75H_KW", "YITA_100P"] {
        let path = root.join(format!("projects/{name}/{name}.rtcode.json"));
        let mut state = ProjectService::new(root.clone(), Some(&path)).unwrap();
        let config = configuration::Configuration::parse(state.configuration.clone()).unwrap();
        let document = crate::project_document(&crate::Project::from_configuration(config));
        let mut input = crate::build_view(&document);
        crate::pipeline::select_toolchain(&mut input, &state.toolchains_cache);
        let expected = crate::model::configuration_fingerprint(&input);
        let profile = rtlink_profile::build_rtlink_profile(&state.profile_view(), None);
        assert_eq!(profile["projectFingerprint"], expected);
        state.configuration["build"]["lto"] = json!(state.configuration["build"]["lto"] != true);
        let changed = rtlink_profile::build_rtlink_profile(&state.profile_view(), None);
        assert_ne!(changed["projectFingerprint"], expected);
    }
}

#[test]
fn board_menu_shows_concrete_models_with_mcu_and_gate_driver() {
    let choices = build_board_preset_list();
    assert!(!choices.iter().any(|item| item["value"] == "neo"));
    for (id, note) in [
        ("driver-0", ""),
        ("neo_65h_ld", "STM32H745 · DRV8353S"),
        ("neo_75h_ld", "STM32H745 · 分立驱动"),
        ("psc3-igan", "PSC3M5 · 分立驱动"),
        ("ytd-hpm5e3y", "HPM5E3Y · 分立驱动"),
    ] {
        let item = choices.iter().find(|item| item["value"] == id).unwrap();
        assert_eq!(item["note"], note, "{id}");
    }
    for id in ["neo", "neo-driver", "neo_driver"] {
        assert_eq!(selected_board_preset(&json!({"id": id, "name": "NEO"})), "driver-0");
        assert_eq!(selected_board_preset(&json!({"id": id, "name": "NEO_65H_LD"})), "neo_65h_ld");
    }
}

#[test]
fn clock_fields_use_the_core_label_once_and_keep_internal_ids() {
    let fields = localize_core_fields(configuration::mcu_definition("STM32H745"));
    for (id, title) in [("cm7", "Cortex-M7"), ("cm4", "Cortex-M4")] {
        let core = configuration::items(&fields[id]);
        let field = core.iter().find(|f| f["key"] == "clockHz").unwrap();
        assert_eq!(field["label"], format!("{title} 主频"));
        assert_eq!(field["pointer"], format!("/instances/hw-platform/parameters/coreConfigs/{id}/clockHz"));
        assert!(!core.iter().any(|f| f["key"] == "systemTickHz"));
    }
}

#[test]
fn microsecond_timer_follows_transport_until_overridden_and_round_trips() {
    use crate::generator::stm32_board::{TIMER_POINTER, microsecond_timer};
    let root = crate::workspace_root();
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("NEO_75H_LD.rtcode.json");
    std::fs::copy(root.join("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json"), &path).unwrap();
    let mut service = ProjectService::initialize(root.clone(), Some(&path), true).unwrap();
    let select = |value: &str| json!({"op":"set_pointer","pointer":TIMER_POINTER,"value":value});
    let initial = service.build_project_state();
    let clocks = configuration::items(&initial["clockFields"]);
    let keys: Vec<_> = clocks.iter().filter_map(|f| f["key"].as_str()).collect();
    assert_eq!(keys, ["oscillatorHz", "clockHz", "clockHz", "microsecondTimer"]);
    assert_eq!(clocks[1]["label"], "Cortex-M7 主频");
    assert_eq!(clocks[2]["label"], "Cortex-M4 主频");
    for core in ["cm7", "cm4"] {
        let pointer = format!("/instances/hw-platform/parameters/coreConfigs/{core}/systemTickHz");
        assert!(service.apply_mutation(&json!({"op":"set_pointer","pointer":pointer,"value":2000})).is_err());
        *service.configuration.pointer_mut(&pointer).unwrap() = json!(2000);
        service.normalize_current();
        assert_eq!(service.configuration.pointer(&pointer).unwrap(), 1000);
    }
    let timer = clocks.last().unwrap();
    assert_eq!(timer["pointer"], TIMER_POINTER);
    assert_eq!(timer["value"], "auto");
    assert_eq!(timer["options"][0]["note"], "TIM5");
    assert!(service.apply_mutation(&select("TIM3")).is_err());
    let mut occupied = service.configuration.clone();
    occupied["instances"]["hw-peripherals"]["parameters"]["resources"]
        .as_array_mut().unwrap().push(json!({"instance":"TIM2","kind":"timer"}));
    assert!(microsecond_timer(&occupied, &json!("TIM2")).is_err());
    for id in ["TIM2", "TIM5"] {
        let snapshot = service.apply_mutation(&select(id)).unwrap();
        assert_eq!(snapshot["validation"]["totalErrors"], 0);
        assert_eq!(snapshot["v3"]["board"]["clocks"]["microsecondTimer"], id);
        assert_eq!(snapshot["loopRates"], initial["loopRates"]);
        service.save_project(None).unwrap();
        service.load_project(&path, false).unwrap();
        assert_eq!(service.configuration.pointer(TIMER_POINTER).unwrap(), id);
        let dest = tmp.path().join(id);
        crate::generator::foc::write_project(
            &root.join("codebase"), &dest, &crate::build_view(&service.configuration),
        ).unwrap();
        let header = std::fs::read_to_string(dest.join(
            "firmware/hardware/board/platform/stm32h7/platform_startup.h"
        )).unwrap();
        assert!(header.contains(&format!("#define PLATFORM_TIMEBASE {id}")));
        let report: Value = serde_json::from_slice(&std::fs::read(
            dest.join("build/reports/source-composition.json")
        ).unwrap()).unwrap();
        assert_eq!(report["timebase"], id.to_ascii_lowercase());
    }
    service.apply_mutation(&json!({"op":"set_communication_selection","buses":[]})).unwrap();
    assert_eq!(microsecond_timer(&service.configuration, &json!("auto")).unwrap(), "TIM2");
    assert_eq!(service.configuration.pointer(TIMER_POINTER).unwrap(), "TIM5");
}

#[test]
fn legacy_neo_projects_show_the_full_board_name_on_the_overview() {
    let root = crate::workspace_root();
    for model in ["NEO_125E", "NEO_45E", "NEO_45H"] {
        let path = root.join(format!("projects/{model}/{model}.rtcode.json"));
        let service = ProjectService::initialize(root.clone(), Some(&path), true).unwrap();
        let state = service.build_project_state();
        let board = &state["v3"]["board"];
        assert_eq!(board["name"], model);
        assert_eq!(board["displayLabel"], state["v3"]["actuator"]["name"]);
        assert_eq!(board["boardModel"], "NEO");
    }
}

#[test]
fn neo_driver_variants_select_board_parameters_independently() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let project = root.join("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json");
    let mut state = ProjectService::initialize(root, Some(&project), true).unwrap();
    let initial = state.build_project_state();
    assert_eq!(initial["boardPresetId"], "neo_75h_ld");
    assert_eq!(initial["v3"]["board"]["id"], "neo_75h_ld");
    let build = state.configuration["build"].clone();
    let execution = state.configuration["execution"].clone();
    let choices = build_board_preset_list();
    for (id, shunt, model) in [("neo_65h_ld",0.006,"drv8353s"), ("neo_75h_ld",0.0025,"discrete")] {
        assert!(choices.iter().any(|x|x["value"]==id));
        state.apply_mutation(&json!({"op":"apply_board_preset","presetId":id})).unwrap();
        let snapshot=state.build_project_state();
        assert_eq!(snapshot["boardPresetId"],id);
        assert_eq!(snapshot["v3"]["board"]["name"], id.to_ascii_uppercase());
        let pins = configuration::items(&snapshot["pinFields"]);
        for (group, count) in [
            ("current", 3), ("voltage", 1), ("temperature", 2), ("encoder", 3),
            ("torque", 3), ("pwm", 6), ("gate", if model == "discrete" { 0 } else { 4 }),
        ] {
            assert_eq!(pins.iter().filter(|pin| pin["group"] == group).count(), count, "{id}/{group}");
        }
        assert_eq!(state.configuration["build"], build);
        assert_eq!(state.configuration["execution"], execution);
        assert_eq!(snapshot["validation"]["totalErrors"],0);
        assert_eq!(snapshot["v3"]["actuator"]["name"],initial["v3"]["actuator"]["name"]);
        assert_eq!(snapshot["v3"]["board"]["power"]["shuntResistanceOhm"],shunt);
        let instances = &snapshot["configuration"]["instances"];
        assert!((instances["hw-peripherals"]["parameters"]["currentGain"].as_f64().unwrap()-shunt*10.).abs()<1e-9);
        assert_eq!(snapshot["v3"]["board"]["power"]["maxCurrentA"],if id=="neo_65h_ld"{13.294}else{33.234});
        assert_eq!(instances["hw-drivers"]["parameters"]["gateDriverModel"].as_str().unwrap().to_lowercase(),model);
        let phases=configuration::items(&instances["hw-peripherals"]["parameters"]["resources"]).iter().filter(|r|r["preset"]=="phase-current").collect::<Vec<_>>();
        assert_eq!(phases.len(),3);
        for phase in phases {
            assert!((phase["settings"]["currentGain"].as_f64().unwrap()-shunt*10.).abs()<1e-9);
        }
    }
}

#[test]
fn neo_pin_choices_update_physical_channels_and_reject_conflicts() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let project = root.join("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json");
    let mut state = ProjectService::initialize(root,Some(&project),true).unwrap();
    state.apply_mutation(&json!({"op":"set_pointer","pointer":"/catalog/drivers/0/shuntResistanceOhm","value":0.002})).unwrap();
    let cfg=state.build_project_state();
    assert_eq!(cfg["v3"]["board"]["power"]["phaseCurrentScaleA"],50.);
    assert_eq!(cfg["configuration"]["instances"]["hw-peripherals"]["parameters"]["resources"][1]["settings"]["currentGain"],0.02);
    let select=|key:&str,value:&str| json!({"op":"set_peripheral_pin","key":key,"value":value});
    assert!(state.apply_mutation(&select("USART2/RX","PA3")).is_err());
    assert!(state.apply_mutation(&select("HRTIM1/A1","PD7")).is_err());
    for (key,pin) in [("inverter-temperature/INP15","PC1"),("USART2/RX","PA3"),("USART2/TX","PA2"),("USART2/DE","PA1"),("ld-uart/TX","PB10"),("ADC1/INP0","PC0"),("ADC3-bus-voltage/INP9","PF5")] {
        state.apply_mutation(&select(key,pin)).unwrap();
    }
    state.apply_mutation(&json!({"op":"set_pointer","pointer":"/instances/hw-drivers/parameters/gateDriverEnablePin","value":"PE2"})).unwrap();
    let a=crate::generator::foc_board::inspect(&state.configuration);
    assert_eq!(a["ready"],true,"{}",a["issues"]);
    assert_eq!(a["parameters"]["adc_channels"],json!([10,1,1,4,11,16]));
    assert_eq!(a["parameters"]["adc_ports"],json!([3,1,3,6,3,1]));
    assert_eq!(a["torque"]["uart"]["tx_port"],2);
    let st = state.build_project_state();
    assert_eq!(st["validation"]["totalErrors"],0,"{}",st["validation"]["errors"]);
    assert!(configuration::items(&st["pinFields"]).iter().any(|v|v["key"]=="USART2/TX" && v["value"]=="PA2"));
    state.apply_mutation(&json!({"op":"apply_board_preset","presetId":"neo_75h_ld"})).unwrap();
    assert_eq!(crate::generator::foc_board::inspect(&state.configuration)["parameters"]["adc_channels"],json!([0,1,1,9,15,16]));
}

#[test]
fn neo_pwm_divider_preserves_the_actual_current_period() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let project = root.join("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json");
    let mut state = ProjectService::initialize(root, Some(&project), true).unwrap();
    let base = crate::generator::foc::configuration(&state.configuration).unwrap();
    assert!(state.apply_mutation(&json!({
        "op": "set_pointer", "pointer": "/instances/algo-modulation/parameters/dutyMin", "value": 0.07
    })).is_err());
    let set = |pointer: &str, value: u32| json!({"op":"set_pointer","pointer":pointer,"value":value});
    let div = "/instances/hw-peripherals/parameters/currentLoopDivider";
    let pwm = "/catalog/drivers/0/pwmHz";
    state.apply_mutation(&set(pwm,100000)).unwrap();
    assert!(state.build_project_state()["validation"]["totalErrors"].as_u64().unwrap()>0);
    state.apply_mutation(&set(div,5)).unwrap();
    let st = state.build_project_state();
    assert_eq!(st["validation"]["totalErrors"],0,"{}",st["validation"]);
    assert_eq!(st["loopRates"]["currentHz"],20000.);
    let adapter = crate::generator::foc_board::inspect(&state.configuration);
    assert_eq!(adapter["ready"],true,"{}",adapter["issues"]);
    assert_eq!(adapter["parameters"]["adc_trigger_divider"],5);
    assert_eq!(adapter["parameters"]["pwm_hz"],100000.);
    let values = crate::generator::foc::configuration(&state.configuration).unwrap();
    for key in ["sample_period_us","offset_samples","control_budget_us","control_interval_limit_us","foc_budget_us"] {
        assert_eq!(base["config"][key], values["config"][key],"{key}");
    }
    assert_eq!(values["config"]["current_divider"],1);
    assert!(values["config"]["modulation"]["duty_min"].as_f64().unwrap() > 0.1);
    let modulation = configuration::items(&st["moduleCatalog"]).iter()
        .find(|m| m["id"] == "algo-modulation").unwrap();
    let floor = &modulation["params"][1];
    assert_eq!(floor["key"], "dutyMin");
    assert_eq!(floor["disabled"], true);
    assert!(floor["sdoIndex"].is_null() && floor["pointer"].is_null());
    assert_eq!(floor["value"], values["config"]["modulation"]["duty_min"]);
    state.apply_mutation(&set(div,4)).unwrap();
    state.apply_mutation(&set(pwm,80000)).unwrap();
    assert_eq!(crate::generator::timing::adc_trigger_divider(&state.configuration),4);
    let values = crate::generator::foc::configuration(&state.configuration).unwrap();
    assert_eq!(values["config"]["sample_period_us"],50);
    state.apply_mutation(&set(pwm,40000)).unwrap();
    state.apply_mutation(&set(div,2)).unwrap();
    let values = crate::generator::foc::configuration(&state.configuration).unwrap();
    assert_eq!(values["config"]["current_divider"],2);
    assert_eq!(values["config"]["sample_period_us"],25);
}

#[test]
fn renumber_faults_preserves_detectors_and_all_section_slots() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("NEO_75H_KW.rtcode.json");
    std::fs::copy(root.join("projects/NEO_75H_KW/NEO_75H_KW.rtcode.json"), &path).unwrap();
    let mut app = ProjectService::new(root, Some(&path)).unwrap();
    let state = app.build_project_state();
    let wanted: Vec<_> = configuration::items(&state["availableOptions"]["faults"]).iter()
        .filter(|r| r["disabled"] != true).map(|r| &r["value"]).collect();
    app.apply_mutation(&json!({"op":"set_selected_faults","kinds":wanted})).unwrap();
    let table = |p: &Value| build_fault_views(p, &build_available_feature_options(p)["faults"]).1;
    let before = table(&app.configuration);
    let row = |kind: &str| before.iter().find(|r|r["kind"]==kind).unwrap();
    for r in &before {
        assert!(r["reason"].as_str().is_some_and(|s| !s.is_empty() && s != "—"), "{r}");
    }
    let change = |kind: &str, value: &str| json!({"op":"set_fault_rule","faultId":row(kind)["id"],"code":value});
    let drag = |kind: &str, target: &str| json!({"op":"move_fault","faultId":row(kind)["id"],"targetId":row(target)["id"]});
    for bad in ["0", "65536", "0xC036", "0xF020", "1.5", "0xC044", "xyz"] {
        assert!(app.apply_mutation(&change("calibration_c052", bad)).is_err());
    }
    for target in ["gw_airgap","calibration_c0f5","calibration_c040"] {
        assert!(app.apply_mutation(&drag("calibration_c052",target)).is_err());
    }
    assert_eq!(before, table(&app.configuration));
    let original = crate::generator::foc::configuration(&crate::build_view(&app.configuration)).unwrap();
    app.start_tracking();
    app.apply_mutation(&change("calibration_c052","0x55AB")).unwrap();
    app.apply_mutation(&change("calibration_c052","0xC052")).unwrap();
    assert_eq!(app.build_project_state()["rebuildPending"], false);
    app.apply_mutation(&drag("calibration_c052","calibration_c05d")).unwrap();
    app.apply_mutation(&drag("calibration_c052","calibration_c053")).unwrap();
    assert_eq!(app.build_project_state()["rebuildPending"], false);
    let mut expected = before.clone();
    for (a,b) in [("encoder_timeout","motor_overtemperature"),("calibration_c052","calibration_c05d"),
                  ("calibration_c0f5","timing"),("encoder_electrical_offset","calibration_travel")] {
        let from = expected.iter().position(|r| r["kind"] == a).unwrap();
        let to = expected.iter().position(|r| r["kind"] == b).unwrap();
        let moved = expected.remove(from);
        expected.insert(to,moved);
        app.apply_mutation(&drag(a,b)).unwrap();
    }
    let validation = app.build_project_state()["validation"].clone();
    assert_eq!(validation["totalErrors"], 0, "{validation}");
    let after = table(&app.configuration);
    for ((old, new), wanted) in before.iter().zip(&after).zip(&expected) {
        assert_eq!(old["code"], new["code"]);
        for field in ["id","kind","severityUi","actionUi","recovery","reason"] {
            assert_eq!(new[field],wanted[field]);
        }
    }
    app.apply_mutation(&change("calibration_c044","0x55AB")).unwrap();
    let subset: Vec<_> = wanted.iter().filter(|k| ***k != "calibration_c044").collect();
    for selection in [json!(subset), json!(wanted)] {
        app.apply_mutation(&json!({"op":"set_selected_faults","kinds":selection})).unwrap();
        assert!(app.apply_mutation(&change("timing","0x55AB")).is_err());
    }
    let compact = crate::project_v3::compact_to_v3(&app.configuration);
    let mut reopened = crate::project_v3::expand_v3_to_internal(&compact);
    configuration::normalize_project(&mut reopened);
    assert_eq!(table(&reopened),table(&app.configuration));
    let view = crate::build_view(&reopened);
    let generated = crate::generator::foc::configuration(&view).unwrap();
    for field in ["fault_enabled_mask","fault_brake_mask","calibration_fault_policy","fault_latched_mask"] {
        assert_eq!(original["config"][field], generated["config"][field]);
    }
    let codes = &generated["config"]["fault_reason_codes"];
    assert_eq!(codes[0x44],0x55ab);
    assert_eq!(codes[0xf5],row("timing")["code"]);
    assert_eq!(codes[0x01],row("encoder_electrical_offset")["code"]);
    let profile = crate::rtlink_profile::build_rtlink_profile(&view,None);
    let id = |number| rt_shared::drive_error::identity(&profile["diagnostics"], number);
    assert_eq!(id(0x55ab),0xc044);
    assert_eq!(id(0xc001),0);
    assert_eq!(id(0xc05d),0xc052);
    assert_eq!(id(row("timing")["code"].as_u64().unwrap() as u16),0xc0f5);
}

#[test]
fn fault_table_has_only_one_drag_source_and_read_only_codes() {
    let doc: Value = serde_json::from_str(include_str!(
        "../../../../catalog/templates/joint-module.rtstudio.json"
    )).unwrap();
    fn collect<'a>(v: &'a Value, found: &mut Vec<&'a Value>) {
        if v["rowsPath"] == "$code/faultRows" { found.push(v); }
        if let Some(map) = v.as_object() { for item in map.values() { collect(item, found); } }
        if let Some(list) = v.as_array() { for item in list { collect(item, found); } }
    }
    let mut tables = vec![];
    collect(&doc, &mut tables);
    assert_eq!(tables.len(), 1);
    assert_eq!(tables[0]["reorderable"], true);
    assert_eq!(tables[0]["detailCardsPath"], "$code/faultThresholdCards");
    let cols = tables[0]["columns"].as_array().unwrap();
    assert_eq!(cols.iter().map(|v| v["title"].as_str().unwrap()).collect::<Vec<_>>(),
        ["故障码", "名称", "原因", "等级", "触发", "恢复"]);
    assert_eq!(cols[0]["key"], "codeHex");
    assert!(cols[0].get("control").is_none() && cols[0].get("onChange").is_none());
    let fault_page = doc["workspaces"][0]["pages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "app-fault")
        .unwrap();
    assert!(!fault_page["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .any(|b| b["kind"] == "dynamic_cards" && b["cardsPath"] == "$code/faultThresholdCards"));
}

#[test]
fn selecting_toolchain_syncs_compiler_and_effective_selection_matches_build() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = root.join("projects/NEO_125E/NEO_125E.rtcode.json");
    let mut state = ProjectService::new(root, Some(&path)).unwrap();
    state.toolchains_cache = vec![json!({
        "id": "gcc-arm-13.3.1",
        "compiler": "gcc",
        "driver": "gcc",
        "target": "arm-none-eabi",
        "version": "13.3.1",
        "supported": true,
        "displayName": "GNU Arm GCC 13.3.1",
    })];
    state.configuration["build"]["compiler"] = json!("armclang");
    state.configuration["build"]["toolchainId"] = json!("");
    state.configuration["build"]["version"] = json!("");

    let before = state.build_project_state();
    assert_eq!(before["effectiveToolchainId"], "");

    let after = state
        .apply_mutation(&json!({
            "op": "set_pointer",
            "pointer": "/build/toolchainId",
            "value": "gcc-arm-13.3.1",
        }))
        .unwrap();
    assert_eq!(state.configuration["build"]["compiler"], "gcc");
    assert_eq!(state.configuration["build"]["version"], "13.3.1");
    assert_eq!(state.configuration["build"]["toolchainId"], "gcc-arm-13.3.1");
    assert_eq!(after["effectiveToolchainId"], "gcc-arm-13.3.1");
}
