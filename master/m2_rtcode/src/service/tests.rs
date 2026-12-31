use super::*;
mod extensions;
mod fault_limits;

#[test]
fn fault_views_share_selector_order_without_rewriting_rules() {
    let options = build_available_feature_options(&json!({}));
    let faults = options["faults"].as_array().unwrap();
    let kinds: Vec<_> = faults
        .iter()
        .map(|o| o["value"].as_str().unwrap())
        .collect();
    let groups: Vec<_> = faults
        .iter()
        .map(|o| o["group"].as_str().unwrap())
        .collect();
    let mut categories = groups.clone();
    categories.dedup();
    assert_eq!(
        categories,
        ["电流", "电压", "温度", "硬件", "软件", "传感器", "监控"]
    );
    assert_eq!(
        faults
            .iter()
            .find(|o| o["value"] == "overvelocity")
            .unwrap()["group"],
        "监控"
    );
    assert_eq!(
        faults
            .iter()
            .find(|o| o["value"] == "encoder_electrical_offset")
            .unwrap()["group"],
        "软件"
    );
    let currents: Vec<_> = faults
        .iter()
        .filter(|o| o["group"] == "电流")
        .map(|o| o["value"].as_str().unwrap())
        .collect();
    assert_eq!(currents, ["phase_current", "phase_loss"]);
    let temps: Vec<_> = faults
        .iter()
        .filter(|o| o["group"] == "温度")
        .map(|o| o["value"].as_str().unwrap())
        .collect();
    assert_eq!(temps, ["inverter_overtemperature", "motor_overtemperature"]);
    let hardware: Vec<_> = faults
        .iter()
        .filter(|o| o["group"] == "硬件")
        .map(|o| o["value"].as_str().unwrap())
        .collect();
    assert_eq!(hardware, ["adc", "phase_current_offset", "gate_driver"]);
    let sensors: Vec<_> = faults
        .iter()
        .filter(|o| o["group"] == "传感器")
        .map(|o| o["value"].as_str().unwrap())
        .collect();
    assert_eq!(
        sensors,
        [
            "encoder_timeout",
            "encoder_checksum",
            "torque_timeout",
            "torque_checksum",
            "gw_overvelocity",
            "gw_airgap",
            "gw_overtemperature",
        ]
    );
    let gw: Vec<_> = faults.iter().filter(|o| o["subgroup"] == "弓望").collect();
    assert_eq!(gw.len(), 3);
    for option in gw {
        assert_eq!(option["group"], "传感器");
        assert!(option["value"].as_str().unwrap().starts_with("gw_"));
        assert!(!option["label"].as_str().unwrap().contains("弓望"));
    }

    let mut rules: Vec<_> = kinds
        .iter()
        .enumerate()
        .rev()
        .map(|(i, kind)| {
            json!({
                "id": format!("custom-{i}"), "code": 0x4100 + i, "description": "原有说明",
                "detection": {"kind": kind, "failureDurationMs": 11 + i}
            })
        })
        .collect();
    for kind in ["legacy-b", "legacy-a"] {
        rules.push(json!({"id":kind, "detection":{"kind":kind}}));
    }
    let config = json!({"design":{"faults":rules}});
    let (selected, rows, cards) = build_fault_views(&config, &options["faults"]);
    assert_eq!(config["design"]["faults"], json!(rules));
    assert_eq!(&selected[..kinds.len()], json!(kinds).as_array().unwrap());
    assert_eq!(
        &selected[kinds.len()..],
        &[json!("legacy-b"), json!("legacy-a")]
    );
    assert_eq!(rows.len(), selected.len());
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(row["kind"], selected[i]);
        if i < kinds.len() {
            assert_eq!(row["group"], groups[i]);
            assert_eq!(row["id"], format!("custom-{i}"));
            assert_eq!(row["subgroup"], faults[i]["subgroup"]);
            assert_eq!(
                row["code"],
                crate::deployment::fault_codes::default_code(kinds[i]).unwrap()
            );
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
    let project = sandbox.path().join("project.json");
    std::fs::copy(
        root.join("projects/NEO_75H_KW/NEO_75H_KW.rtcode.json"),
        &project,
    )
    .unwrap();
    let mut service = ProjectService::new(root, Some(&project)).unwrap();
    let doc = service.build_project_state();
    let options = configuration::items(&doc["availableOptions"]["faults"]);
    assert!(options.iter().all(|o| {
        o["codeHex"].is_string() && o["tooltip"].as_str().is_some_and(|t| !t.is_empty())
    }));
    let detailed: Vec<_> = options
        .iter()
        .filter(|o| {
            o["value"]
                .as_str()
                .is_some_and(|v| v.starts_with("calibration_"))
        })
        .collect();
    assert_eq!(detailed.len(), 54);
    assert!(!options.iter().any(|o| o["value"] == "sensorless"));
    for (kind, title) in [
        ("phase_current_offset", "相电流零偏异常"),
        ("adc", "相电流采样异常"),
    ] {
        assert!(
            options
                .iter()
                .any(|o| o["value"] == kind && o["label"] == title)
        );
    }
    assert!(
        !configuration::items(&doc["faultRows"])
            .iter()
            .any(|r| r["kind"] == "sensorless")
    );
    let mut groups = detailed
        .iter()
        .filter_map(|o| o["subgroup"].as_str())
        .collect::<Vec<_>>();
    groups.dedup();
    assert_eq!(
        groups,
        [
            "无感控制",
            "编码器校准",
            "电角度零位校准",
            "摩擦与齿槽辨识",
            "谐波减速机力矩倍频辨识",
            "力矩传感器零位校准"
        ]
    );
    let encoder: Vec<_> = detailed
        .iter()
        .filter(|o| o["subgroup"] == "编码器校准" && o.get("childGroup").is_none())
        .map(|o| o["codeHex"].as_str().unwrap())
        .collect();
    assert_eq!(
        encoder,
        ["0xFF01", "0xFF02", "0xFF03", "0xFF04", "0xFF05", "0xFF06"]
    );
    let gw_encoder: Vec<_> = detailed
        .iter()
        .filter(|o| o["subgroup"] == "编码器校准" && o["childGroup"] == "弓望")
        .map(|o| o["codeHex"].as_str().unwrap())
        .collect();
    assert_eq!(
        gw_encoder,
        [
            "0xFF11", "0xFF12", "0xFF13", "0xFF14", "0xFF15", "0xFF16", "0xFF17"
        ]
    );
    let encoder_order: Vec<_> = detailed
        .iter()
        .filter(|o| o["subgroup"] == "编码器校准")
        .map(|o| o["codeHex"].as_str().unwrap())
        .collect();
    assert_eq!(
        encoder_order,
        [
            "0xFF01", "0xFF02", "0xFF03", "0xFF04", "0xFF05", "0xFF06", "0xFF11", "0xFF12",
            "0xFF13", "0xFF14", "0xFF15", "0xFF16", "0xFF17"
        ]
    );
    assert!(doc.get("softwareFaultRows").is_none() && doc.get("calibrationFaultRows").is_none());
    let software: Vec<_> = detailed.iter().filter(|o| o["group"] == "软件").collect();
    assert_eq!(
        software
            .iter()
            .map(|r| r["codeHex"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["0x6201", "0x6202", "0x6203", "0x6204"]
    );
    assert_eq!(detailed.len() - software.len(), 50);
    for o in &detailed {
        let local = software.iter().any(|r| r["codeHex"] == o["codeHex"]);
        assert_eq!(o["group"], if local { "软件" } else { "校准" });
        if local {
            assert_eq!(o["subgroup"], "无感控制");
        }
        assert_ne!(o["disabled"], true);
    }
    let initial = configuration::items(&doc["faultRows"]);
    assert!(!options.iter().any(|o| o["value"] == "torque_zero"));
    assert_eq!(
        initial
            .iter()
            .filter(|o| o["subgroup"] == "力矩传感器零位校准")
            .count(),
        11
    );
    let mut selected = configuration::items(&doc["selectedFaultKinds"]).to_vec();
    for option in &detailed {
        if !selected.contains(&option["value"]) {
            selected.push(option["value"].clone());
        }
    }
    service
        .apply_mutation(&json!({"op":"set_selected_faults","kinds":selected}))
        .unwrap();
    let all = service.build_project_state();
    let rules = configuration::items(&all["faultRows"]);
    for opt in &detailed {
        let row = rules
            .iter()
            .find(|row| row["kind"] == opt["value"])
            .unwrap();
        assert_eq!(row["codeHex"], opt["codeHex"]);
        assert_eq!(row["group"], opt["group"]);
        assert_eq!(row["subgroup"], opt["subgroup"]);
        assert!(row.get("fixedCode").is_none());
        assert!(row["reason"].as_str().is_some_and(|s| !s.is_empty()));
    }
    for (hex, action, recovery) in [
        ("0xFF17", "stop", "command"),
        ("0xFF06", "warning", "command"),
        ("0xFF86", "brake", "command"),
        ("0xFF87", "none", "command"),
        ("0xFF88", "stop", "power_cycle"),
        ("0xFF43", "brake", "power_cycle"),
    ] {
        let row = rules.iter().find(|row| row["codeHex"] == hex).unwrap();
        assert!(row.get("severityUi").is_none());
        service
            .apply_mutation(&json!({"op":"set_fault_rule","faultId":row["id"],
            "action":action, "recovery":recovery}))
            .unwrap();
    }
    selected.retain(|o| o != "calibration_ff89");
    service
        .apply_mutation(&json!({"op":"set_selected_faults","kinds":selected}))
        .unwrap();
    let compact = crate::project_schema::compact_project(&service.configuration);
    let mut reopened = crate::project_schema::expand_project(&compact);
    configuration::normalize_project(&mut reopened);
    let view = crate::build_view(&reopened);
    let generated = crate::generator::foc::configuration(&view).unwrap();
    let policies = configuration::items(&generated["config"]["calibration_fault_policy"]);
    assert_eq!(policies.len(), rt_shared::drive_error::CAL_REASON_COUNT + 1);
    assert_eq!(policies.iter().filter(|v| **v != 0).count(), 53);
    assert_eq!(policies[0], 0);
    assert_eq!(policies[0x10], 1);
    assert_eq!(policies[0x0c], 1);
    assert_eq!(policies[0x12], 3);
    for (index, expected) in [(0x1e, 5), (0x1f, 17), (0x20, 9), (0x21, 0), (0x2c, 13)] {
        assert_eq!(policies[index], expected);
    }
}

#[test]
fn sensorless_policies_are_independent_of_encoder_calibration() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("NEO_75H_KW.rtcode.json");
    std::fs::copy(
        root.join("projects/NEO_75H_KW/NEO_75H_KW.rtcode.json"),
        &project,
    )
    .unwrap();
    let mut service = ProjectService::new(root, Some(&project)).unwrap();
    let mut selected = service.build_project_state()["selectedFaultKinds"].clone();
    for kind in ["calibration_ff04", "calibration_6201", "calibration_6202"] {
        selected.as_array_mut().unwrap().push(json!(kind));
    }
    service
        .apply_mutation(&json!({"op":"set_selected_faults","kinds":selected}))
        .unwrap();
    let cal = &mut service.configuration["instances"]["algo-calibration"]["parameters"];
    cal["nonlinearSource"] = json!("forced");
    cal["procedures"]
        .as_array_mut()
        .unwrap()
        .retain(|v| v != "motor_encoder_nonlinear");
    let state = service.build_project_state();
    for key in ["/faultRows", "/availableOptions/faults"] {
        let rows = configuration::items(state.pointer(key).unwrap());
        assert!(!rows.iter().any(|r| r["codeHex"] == "0xFF04"));
        for code in ["0x6201", "0x6202"] {
            assert!(rows.iter().any(|r| r["codeHex"] == code
                && r["group"] == "软件"
                && r["subgroup"] == "无感控制"));
        }
    }
    service
        .apply_mutation(&json!({"op":"set_selected_faults","kinds":state["selectedFaultKinds"]}))
        .unwrap();
    let generate = |c: &Value| {
        crate::generator::foc::configuration(&crate::build_view(c)).unwrap()["config"]["calibration_fault_policy"].clone()
    };
    let enabled = generate(&service.configuration);
    assert_eq!(enabled[0x10], 0);
    assert_eq!(enabled[0x01], 1);
    assert_eq!(enabled[0x02], 1);
    assert_eq!(enabled[0x03], 1);
    assert_eq!(enabled[0x04], 1);
    assert_eq!(enabled[0x05], 0);
}

#[test]
fn sensorless_fault_policies_gate_the_selected_startup_method() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let src = root.join("projects/NEO_75H_KW/NEO_75H_KW.rtcode.json");
    let raw: Value = serde_json::from_slice(&std::fs::read(src).unwrap()).unwrap();
    let mut p = crate::project_schema::expand_project(&raw);
    configuration::normalize_project(&mut p);
    for rule in p["design"]["faults"].as_array_mut().unwrap() {
        if matches!(
            rule["detection"]["kind"].as_str(),
            Some(
                "calibration_6201"
                    | "calibration_6202"
                    | "calibration_6203"
                    | "calibration_6204"
                    | "calibration_6205"
            )
        ) {
            rule["action"] = json!("brake");
            rule["recovery"] = json!("power_cycle");
        }
    }
    let build = |p: &Value| crate::generator::foc::configuration(&crate::build_view(p)).unwrap();
    let sensorless_bit = crate::firmware_policy::SENSORLESS_INTERNAL_MASK;
    let ready = |v: &Value| {
        v["config"]["fault_enabled_mask"].as_u64().unwrap() & u64::from(sensorless_bit) != 0
    };
    for hfi in [false, true] {
        p["instances"]["algo-observer"]["parameters"]["sensorlessStartup"] =
            json!(if hfi { "hfi" } else { "forced" });
        let actual = build(&p);
        assert!(ready(&actual));
        assert!(
            !configuration::items(&actual["policy"]["faults"])
                .iter()
                .any(|f| f["kind"] == "sensorless")
        );
        for (i, kind) in [
            (0x01usize, "calibration_6201"),
            (0x02, "calibration_6202"),
            (0x03, "calibration_6203"),
            (0x04, "calibration_6204"),
            (0x05, "calibration_6205"),
        ] {
            assert_eq!(
                actual["config"]["calibration_fault_policy"][i],
                if i == 0x05 && !hfi { 0 } else { 13 }
            );
            let mut removed = p.clone();
            removed["design"]["faults"]
                .as_array_mut()
                .unwrap()
                .retain(|f| f["detection"]["kind"] != kind);
            let saved = crate::project_schema::compact_project(&removed);
            let restored = crate::project_schema::expand_project(&saved);
            let after = build(&restored);
            assert_eq!(ready(&after), i == 0x05 && !hfi, "{kind} hfi={hfi}");
        }
    }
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
        let exported =
            ProjectService::for_export(root.clone(), base, preset, preset, "Bench").unwrap();
        let mut interactive = ProjectService::initialize(root.clone(), base, true).unwrap();
        if base.is_none() {
            interactive.new_project();
        }
        if let Some(id) = preset {
            for op in ["apply_board_preset", "apply_actuator_preset"] {
                interactive
                    .apply_mutation(&json!({"op":op, "presetId":id}))
                    .unwrap();
            }
        }
        for (pointer, value) in [("/name", "Bench"), ("/id", "bench")] {
            interactive
                .apply_mutation(&json!({
                    "op":"set_pointer", "pointer":pointer, "value":value
                }))
                .unwrap();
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
        root.join("projects/YITA_100P_C/YITA_100P_C.rtcode.json")
            .is_file()
    );
    let state = ProjectService::initialize(root, None, true).unwrap();
    assert!(state.project_path.is_none());
    assert!(!state.is_dirty());
}

#[test]
fn external_boot_validates_the_library_independently_of_project_settings() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let project = root.join("projects/YITA_100P_C/YITA_100P_C.rtcode.json");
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
    let proj = root.join("projects/YITA_100P_C/YITA_100P_C.rtcode.json");
    let mut state = ProjectService::new(root, Some(&proj)).expect("init serve state");
    let st = state.build_project_state();
    assert_eq!(st["tool"], "rtcode");
    assert_eq!(st["projectName"], "YITA_100P_C");
    assert_eq!(st["dirty"], false);
    assert_eq!(st["validation"]["totalErrors"], 0);
    assert_eq!(st["project"]["board"]["mcu"], "HPM5E3Y");

    let raw_catalog = st["moduleCatalog"].to_string();
    assert!(
        !raw_catalog.contains("5e-324") && !raw_catalog.contains("0.000000000000"),
        "subnormal float sentinel must be sanitized"
    );

    let prof = state.execute("project.profile", &Value::Null).unwrap();
    assert_eq!(prof["schema"], "rtlink-profile/v1");
    let prof_str = prof.to_string();
    assert!(!prof_str.contains("5e-324"));
    assert!(!prof_str.contains("\"unselected\""));

    let mutated = state
        .execute(
            "project.mutate",
            &json!({ "op": "set_pointer", "pointer": "/name", "value": "YITA_100P_C_V2" }),
        )
        .unwrap();
    assert_eq!(mutated["dirty"], true);
    assert_eq!(mutated["projectName"], "YITA_100P_C_V2");
}

#[test]
fn reverting_edits_compares_against_build_and_save_independently() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = root.join("projects/NEO_75H_KW/NEO_75H_KW.rtcode.json");
    let mut state = ProjectService::initialize(root.clone(), Some(&path), true).unwrap();
    let name = state.configuration["name"].clone();
    let kv = "/instances/algo-control/parameters/torqueKv";
    let gain = state.configuration.pointer(kv).unwrap().clone();
    let edit = |s: &mut ProjectService, key: &str, value: Value, indexed: bool| {
        let result = s
            .apply_mutation(&json!({
                "op":"set_pointer", "pointer":key, "value":value, "indexedField":indexed
            }))
            .unwrap();
        (
            result["dirty"].as_bool().unwrap(),
            result["rebuildPending"].as_bool().unwrap(),
        )
    };
    let changed = json!("TEST_REVERT");
    assert_eq!(
        edit(&mut state, "/name", changed.clone(), false),
        (true, true)
    );
    assert_eq!(edit(&mut state, kv, json!(12.25), true), (true, true));
    assert_eq!(
        edit(&mut state, "/name", name.clone(), false),
        (true, false)
    );
    assert_eq!(edit(&mut state, kv, gain, true), (false, false));
    assert_eq!(
        edit(&mut state, "/name", changed.clone(), false),
        (true, true)
    );
    state.accept_build();
    assert_eq!(edit(&mut state, "/name", name, false), (false, true));
    assert_eq!(edit(&mut state, "/name", changed, false), (true, false));
    assert_eq!(
        changes::fingerprint(&json!({"b":[1],"a":0})),
        changes::fingerprint(&json!({"a":-0.0,"b":[1.0]}))
    );

    let mut loop_state = ProjectService::initialize(root, Some(&path), true).unwrap();
    let label = |doc: &Value, key: &str| {
        configuration::items(&doc["moduleCatalog"])
            .iter()
            .find(|m| m["id"] == "algo-control")
            .and_then(|m| {
                configuration::items(&m["params"])
                    .iter()
                    .find(|p| p["key"] == key)
            })
            .and_then(|p| p["label"].as_str())
            .unwrap()
            .to_owned()
    };
    let off = loop_state
        .apply_mutation(&json!({
            "op": "set_pointer",
            "pointer": "/instances/algo-control/parameters/controlLoops",
            "value": ["velocity", "position", "pd"]
        }))
        .unwrap();
    assert_eq!(off["dirty"], true);
    assert_eq!(off["rebuildPending"], true);
    assert_eq!(label(&off, "velocityDivider"), "控制任务分频系数");
    assert_eq!(label(&off, "pdDivider"), "控制任务分频系数");
    assert_eq!(label(&off, "positionDivider"), "速度环分频系数");
    let on = loop_state
        .apply_mutation(&json!({
            "op": "set_pointer",
            "pointer": "/instances/algo-control/parameters/controlLoops",
            "value": ["velocity", "position", "pd", "torque"]
        }))
        .unwrap();
    assert_eq!(on["dirty"], false);
    assert_eq!(on["rebuildPending"], false);
    assert_eq!(label(&on, "torqueDivider"), "控制任务分频系数");
    assert_eq!(label(&on, "velocityDivider"), "力矩环分频系数");
    assert_eq!(label(&on, "pdDivider"), "力矩环分频系数");
    assert_eq!(label(&on, "positionDivider"), "速度环分频系数");
}

#[test]
fn loop_tables_use_selected_controller_fields_and_put_dividers_first() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = root.join("projects/NEO_75H_KW/NEO_75H_KW.rtcode.json");
    let mut state = ProjectService::initialize(root.clone(), Some(&path), true).unwrap();
    let catalog = state.build_localized_module_catalog();
    let rows = |id: &str| {
        let module = catalog.iter().find(|m| m["id"] == id).unwrap();
        configuration::items(&module["params"])
    };
    let current = &rows("algo-current")[0];
    assert_eq!(current["key"], "currentLoopDivider");
    assert_eq!(current["label"], "PWM 分频系数");
    assert_eq!(current["type"], "select");
    assert!(
        configuration::items(&current["options"])
            .iter()
            .any(|o| o["value"] == 1 && o["label"] == "1")
    );
    assert!(
        !rows("algo-current")
            .iter()
            .any(|field| field["key"] == "pwmHz")
    );
    assert_eq!(
        current["pointer"],
        "/instances/hw-peripherals/parameters/currentLoopDivider"
    );
    let control = rows("algo-control");
    let keys = control
        .iter()
        .map(|p| configuration::string(&p["key"]))
        .collect::<Vec<_>>();
    for key in [
        "torqueDivider",
        "pdDivider",
        "velocityDivider",
        "positionDivider",
    ] {
        let div = control.iter().find(|p| p["key"] == key).unwrap();
        assert_eq!(div["type"], "select", "{key}");
        assert!(
            configuration::items(&div["options"])
                .iter()
                .any(|o| o["value"] == 1 && o["label"] == "1" && o["note"].is_string()),
            "{key}"
        );
    }
    let closed_loop = control
        .iter()
        .find(|p| p["key"] == "torqueClosedLoop")
        .unwrap();
    assert_eq!(closed_loop["label"], "力矩闭环");
    assert_eq!(closed_loop["type"], "boolean");
    assert_eq!(closed_loop["value"], false);
    assert_ne!(closed_loop["disabled"], true);
    let closed_loop_only = [
        "torqueKt",
        "torqueKs",
        "torqueKv",
        "torqueSlewNmS",
        "torqueReferenceCutoffHz",
        "torqueMeasurementCutoffHz",
        "torqueRateCutoffHz",
        "torqueVelocityCutoffHz",
        "torqueOutputVelocityCutoffHz",
        "torqueDobGain",
        "torqueDobCutoffHz",
        "torqueDobSlewNmS",
        "torqueDobLimitNm",
    ];
    for key in closed_loop_only {
        let p = control.iter().find(|p| p["key"] == key).unwrap();
        assert_eq!(
            p["disabled"], true,
            "{key} should be disabled when torqueClosedLoop is false"
        );
    }
    for key in ["torqueDivider", "torqueClosedLoop", "torqueLimitNm"] {
        let p = control.iter().find(|p| p["key"] == key).unwrap();
        assert_ne!(
            p["disabled"], true,
            "{key} should stay active when torqueClosedLoop is false"
        );
    }
    let torque_limit = control
        .iter()
        .find(|p| p["key"] == "torqueLimitNm")
        .unwrap();
    assert_eq!(torque_limit["label"], "力矩限幅");
    state
        .apply_mutation(&json!({
            "op": "set_pointer",
            "pointer": "/instances/algo-control/parameters/torqueClosedLoop",
            "value": true
        }))
        .unwrap();
    let enabled_cat = state.build_localized_module_catalog();
    let enabled_ctrl = configuration::items(
        &enabled_cat
            .iter()
            .find(|m| m["id"] == "algo-control")
            .unwrap()["params"],
    );
    for key in closed_loop_only {
        let p = enabled_ctrl.iter().find(|p| p["key"] == key).unwrap();
        assert_ne!(
            p["disabled"], true,
            "{key} should enable when torqueClosedLoop is true"
        );
    }
    state
        .apply_mutation(&json!({
            "op": "set_pointer",
            "pointer": "/instances/hw-drivers/parameters/outputEncoderCapability",
            "value": "absent"
        }))
        .unwrap();
    let single_enc_cat = state.build_localized_module_catalog();
    let single_enc_ctrl = configuration::items(
        &single_enc_cat
            .iter()
            .find(|m| m["id"] == "algo-control")
            .unwrap()["params"],
    );
    assert_eq!(
        single_enc_ctrl
            .iter()
            .find(|p| p["key"] == "torqueOutputVelocityCutoffHz")
            .unwrap()["disabled"],
        true
    );
    assert_ne!(
        single_enc_ctrl
            .iter()
            .find(|p| p["key"] == "torqueVelocityCutoffHz")
            .unwrap()["disabled"],
        true
    );
    state
        .apply_mutation(&json!({
            "op": "set_pointer",
            "pointer": "/instances/hw-drivers/parameters/outputEncoderCapability",
            "value": "present"
        }))
        .unwrap();
    state
        .apply_mutation(&json!({
            "op": "set_pointer",
            "pointer": "/instances/algo-control/parameters/torqueClosedLoop",
            "value": false
        }))
        .unwrap();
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
    for key in [
        "ifCurrentA",
        "vfVoltsPerHz",
        "vfBoostV",
        "openLoopAccelerationRadS2",
    ] {
        assert!(!keys.contains(&key), "unexpected open-loop control {key}");
    }
    assert!(
        !include_str!("../../../workbench/pages/configure_algo_control.json").contains("开环调试")
    );
    let kv = control.iter().find(|p| p["key"] == "torqueKv").unwrap();
    let ptr = kv["pointer"].as_str().unwrap();
    assert_eq!(state.configuration.pointer(ptr), Some(&kv["value"]));
    state
        .apply_mutation(&json!({"op":"set_pointer","pointer":ptr,"value":12.25}))
        .unwrap();
    assert_eq!(state.configuration.pointer(ptr), Some(&json!(12.25)));
    state.configuration["instances"]["algo-control"]["parameters"]["controlLoops"] =
        json!(["velocity", "pd"]);
    let catalog = state.build_localized_module_catalog();
    let control = catalog.iter().find(|m| m["id"] == "algo-control").unwrap();
    assert!(!configuration::items(&control["params"]).iter().any(|p| {
        let key = configuration::string(&p["key"]);
        key.starts_with("torque")
    }));
}

#[test]
fn configuration_rows_and_firmware_use_the_same_sdo_indices() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = root.join("projects/NEO_75H_KW/NEO_75H_KW.rtcode.json");
    let mut state = ProjectService::new(root, Some(&path)).unwrap();
    let snapshot = state.build_project_state();
    let preview = configuration::items(&snapshot["sdoPreview"]);
    assert_eq!(preview[0]["index"], "0x1101");
    assert_eq!(preview[0]["group"], "电机参数");
    assert_eq!(
        preview.iter().find(|p| p["index"] == "0x1403").unwrap()["group"],
        "力矩传感器"
    );
    for (path, index) in [
        ("$act/motor/polePairs", "0x1101"),
        ("$act/motor/inertiaKgM2", "0x1106"),
        ("$act/motor/ratedCurrentA", "0x1107"),
        ("$act/motor/ratedVelocityRpm", "0x1109"),
        ("$act/motor/maxVelocityRpm", "0x110A"),
        ("$act/reducer/ratio", "0x1201"),
        (
            "$code/project/actuator/reducer/ratedOutputTorqueNm",
            "0x1202",
        ),
        ("$code/project/actuator/reducer/maxOutputTorqueNm", "0x1203"),
    ] {
        assert_eq!(snapshot["sdoFieldIndices"][path], index);
        let row = preview.iter().find(|p| p["index"] == index).unwrap();
        assert_eq!(row["requiresDisabled"], true);
        assert_eq!(row["integer"], index == "0x1101");
    }
    assert_eq!(
        snapshot["sdoFieldIndices"]["$act/motor/maxCurrentA"],
        "0x1108"
    );
    assert_eq!(
        snapshot["sdoFieldIndices"]["$act/torqueCalibration"],
        "0x1501"
    );
    assert_eq!(snapshot["sdoFieldIndices"]["$act/stallCurve"], "0x1601");
    let module = |id: &str| {
        configuration::items(&snapshot["moduleCatalog"])
            .iter()
            .find(|m| m["id"] == id)
            .unwrap()
    };
    let controls = configuration::items(&module("algo-control")["params"]);
    assert!(
        controls
            .iter()
            .all(|p| !configuration::string(&p["key"]).starts_with("vibration"))
    );
    for (key, expected) in [
        ("torqueDivider", "0x4201"),
        ("torqueClosedLoop", "0x4202"),
        ("torqueKt", "0x4203"),
        ("torqueKv", "0x4205"),
        ("torqueDobGain", "0x420C"),
        ("torqueDobCutoffHz", "0x420D"),
        ("torqueDobSlewNmS", "0x420E"),
        ("torqueDobLimitNm", "0x420F"),
        ("torqueLimitNm", "0x4210"),
        ("pdDivider", "0x4301"),
        ("velocityDivider", "0x4401"),
        ("positionDivider", "0x4501"),
        ("positionFullClosedLoop", "0x4502"),
    ] {
        let row = controls.iter().find(|p| p["key"] == key).unwrap();
        assert_eq!(row["sdoIndex"], expected);
    }
    let tl_preview = preview.iter().find(|p| p["index"] == "0x4202").unwrap();
    assert_eq!(tl_preview["value"], 0);
    let lim_preview = preview.iter().find(|p| p["index"] == "0x4210").unwrap();
    assert_eq!(lim_preview["label"], "力矩限幅");
    for div_idx in ["0x4201", "0x4301", "0x4401", "0x4501"] {
        let row = preview.iter().find(|p| p["index"] == div_idx).unwrap();
        assert_eq!(row["options"]["1"], "1", "{div_idx}");
    }
    state
        .apply_mutation(&json!({
            "op": "set_compiled_children",
            "moduleId": "algo-compensator",
            "types": ["friction", "harmonic_reducer_torque_harmonic", "torque_thermal_gradient"]
        }))
        .unwrap();
    let refreshed = state.build_project_state();
    let cs = configuration::items(
        &configuration::items(&refreshed["moduleCatalog"])
            .iter()
            .find(|m| m["id"] == "algo-compensator")
            .unwrap()["children"],
    );
    let field = |kind: &str, key: &str| {
        let node = cs.iter().find(|c| c["type"] == kind).unwrap();
        configuration::items(&node["fields"])
            .iter()
            .find(|f| f["key"] == key)
            .unwrap()
    };
    for (kind, key, value) in [
        ("torque_thermal_gradient", "gain", 2.5),
        ("torque_thermal_gradient", "limitNm", 3.0),
    ] {
        let row = field(kind, key);
        let index = row["sdoIndex"].as_str().unwrap();
        state
            .apply_mutation(&json!({"op":"set_pointer","pointer":row["pointer"],"value":value}))
            .unwrap();
        let updated = state.build_project_state();
        let entry = configuration::items(&updated["sdoPreview"])
            .iter()
            .find(|p| p["index"] == index)
            .unwrap();
        assert_eq!(entry["value"], value);
        assert_eq!(entry["moduleId"], "algo-compensator");
    }
    let features =
        &mut state.configuration["instances"]["algo-compensator"]["parameters"]["children"];
    let thermal = features
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|c| c["type"] == "torque_thermal_gradient")
        .unwrap();
    thermal["enabled"] = json!(false);
    let updated = state.build_project_state();
    let rows = configuration::items(&updated["sdoPreview"]);
    assert!(!rows.is_empty());
    assert!(!rows.iter().any(|r| r["group"] == "力矩传感器热梯度补偿"));
    assert!(rows.iter().any(|r| r["index"] == "0x4201"));
}

#[test]
fn planning_options_follow_profile_modes_and_survive_project_reload() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let project = root.join("projects/YITA_100P_C/YITA_100P_C.rtcode.json");
    let mut service = ProjectService::new(root, Some(&project)).unwrap();
    let fields = |doc: &Value| {
        configuration::items(&doc["moduleCatalog"])
            .iter()
            .find(|m| m["id"] == "app-state")
            .unwrap()["params"]
            .as_array()
            .unwrap()
            .clone()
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
    let time = params
        .iter()
        .find(|p| p["key"] == "profileSmoothingTimeMs")
        .unwrap();
    assert_eq!(time["value"], 50);
    assert_eq!(time["sdoIndex"], "0xB104");
    set(&mut service, "profileSmoothingTimeMs", json!(37.5));
    let project = crate::project_schema::compact_project(&service.configuration);
    let reopened = crate::project_schema::expand_project(&project);
    let view = crate::build_view(&reopened);
    let generated = crate::generator::foc::configuration(&view).unwrap();
    assert_eq!(generated["config"]["profile"]["smoothing_us"], 37500);
    let entries = rtlink_profile::runtime_preview(&view);
    assert!(
        entries
            .iter()
            .any(|e| e["index"] == "0xB104" && e["value"] == 37.5)
    );
    set(&mut service, "profileShape", json!("trapezoid"));
    let view = crate::build_view(&service.configuration);
    let generated = crate::generator::foc::configuration(&view).unwrap();
    assert_eq!(generated["config"]["profile"]["smoothing_us"], 0);
    assert!(
        rtlink_profile::runtime_preview(&view)
            .iter()
            .any(|e| e["index"] == "0xB104" && e["value"] == 0.0)
    );
    set(&mut service, "profileShape", json!("s_curve"));
    set(&mut service, "cia402Modes", json!(["csv", "cst", "csp"]));
    assert!(
        fields(&service.build_project_state())
            .iter()
            .all(|p| { p["key"] != "profileShape" && p["key"] != "profileSmoothingTimeMs" })
    );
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
    let project = root.join("projects/YITA_100P_C/YITA_100P_C.rtcode.json");
    let mut state = ProjectService::new(root, Some(&project)).unwrap();
    let doc = state.build_project_state();
    let module = configuration::items(&doc["moduleCatalog"])
        .iter()
        .find(|m| m["id"] == "algo-filter")
        .unwrap();
    let filter = configuration::items(&module["children"])
        .iter()
        .find(|c| c["type"] == "temperature_low_pass")
        .unwrap();
    let fields = configuration::items(&filter["fields"]);
    assert_eq!(fields.len(), 2);
    for (field, key, label, index, hz) in [
        (&fields[0], "motorCutoffHz", "电机", "0x8101", 0.8),
        (&fields[1], "boardCutoffHz", "驱动板", "0x8102", 2.0),
    ] {
        assert_eq!(field["key"], key);
        assert_eq!(field["label"], label);
        assert_eq!(field["sdoIndex"], index);
        state
            .apply_mutation(&json!({"op":"set_pointer","pointer":field["pointer"],"value":hz}))
            .unwrap();
    }
    let saved = crate::project_schema::compact_project(&state.configuration);
    let mut reopened = crate::project_schema::expand_project(&saved);
    configuration::normalize_project(&mut reopened);
    let view = crate::build_view(&reopened);
    let generated = crate::generator::foc::configuration(&view).unwrap();
    assert_eq!(generated["config"]["motor_temperature_cutoff_hz"], 0.8);
    assert_eq!(generated["config"]["inverter_temperature_cutoff_hz"], 2.0);
    let preview = rtlink_profile::runtime_preview(&view);
    let profile = rtlink_profile::build_rtlink_profile(&view, None);
    for (index, hz) in [("0x8101", 0.8), ("0x8102", 2.0)] {
        let row = preview.iter().find(|row| row["index"] == index).unwrap();
        assert_eq!(row["value"].as_f64().unwrap(), hz);
        let binding = format!("{index}:0x00");
        let entry = configuration::items(&profile["sdo"])
            .iter()
            .find(|entry| entry["binding"]["index"] == binding)
            .unwrap();
        assert_eq!(entry["defaultValue"], hz);
        assert_eq!(entry["label"], row["label"]);
    }
}

#[test]
fn profile_objects_follow_the_device_indices_and_configuration_pages() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let groups = [
        "执行器",
        "驱动板",
        "电流环",
        "控制环",
        "调制器",
        "观测器",
        "补偿器",
        "滤波器",
        "校准",
        "调度器",
        "状态机",
        "通信",
        "故障",
    ];
    for (name, velocity, pd) in [
        ("YITA_100P_C", "0x4402", "0x4302"),
        ("NEO_75H_LD", "0x4404", "0x4304"),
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
            let page = groups[(index >> 12) as usize - 1];
            assert_eq!(entry["group"], page, "{name} {id}");
            assert!(by_id.insert(id, hex).is_none(), "{name} {id}");
            if !preview.iter().any(|row| row["index"] == hex) {
                assert_eq!(entry["writable"], false, "{name} {id}");
            }
            previous = index;
        }
        for row in preview {
            let id = row["profileId"]
                .as_str()
                .unwrap_or_else(|| row["id"].as_str().unwrap());
            assert_eq!(by_id[id], row["index"], "{name} {id}");
        }
        assert_eq!(by_id["actuator.resistanceOhm"], "0x1102");
        assert_eq!(by_id["actuator.inertiaKgM2"], "0x1106");
        assert_eq!(by_id["board.maxCurrentA"], "0x2102");
        assert_eq!(
            by_id["algo-filter.temperature_low_pass.motorCutoffHz"],
            "0x8101"
        );
        assert_eq!(
            by_id["algo-filter.temperature_low_pass.boardCutoffHz"],
            "0x8102"
        );
        assert_eq!(by_id["algo-control.pdKp"], pd);
        assert_eq!(by_id["algo-control.velocityKp"], velocity);
        assert_eq!(by_id["app-scheduler.taskControlHz"], "0xA303");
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
    let proj = root.join("projects/YITA_100P_C/YITA_100P_C.rtcode.json");
    let mut state = ProjectService::new(root.clone(), Some(&proj)).expect("init serve state");
    let st = state.build_project_state();

    let filter_children = st["compiledChildren"]["algo-filter"].as_array().unwrap();
    assert!(filter_children.contains(&json!("temperature_low_pass")));
    assert!(!filter_children.contains(&json!("motor_temperature_low_pass")));
    assert!(!filter_children.contains(&json!("inverter_temperature_low_pass")));

    let obs_opts = st["availableOptions"]["observer"].as_array().unwrap();
    assert_eq!(obs_opts.len(), 1);
    assert_eq!(obs_opts[0]["value"], "sensorless");
    assert_eq!(obs_opts[0]["label"], "无感控制");
    let comp_opts = st["availableOptions"]["compensator"].as_array().unwrap();
    assert!(!comp_opts.iter().any(|o| o["value"] == "cogging"));
    let fric_comp = comp_opts.iter().find(|o| o["value"] == "friction").unwrap();
    assert_eq!(fric_comp["label"], "摩擦与齿槽补偿");
    assert_ne!(fric_comp["disabled"], true);

    let loop_opts = st["availableOptions"]["controlLoops"].as_array().unwrap();
    assert_eq!(
        loop_opts
            .iter()
            .map(|item| item["value"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["torque", "pd", "velocity", "position"]
    );
    let tq_loop = loop_opts.iter().find(|o| o["value"] == "torque").unwrap();
    assert_eq!(tq_loop["disabled"], true);
    let pd_loop = loop_opts.iter().find(|o| o["value"] == "pd").unwrap();
    assert_eq!(pd_loop["label"], "PD 环");

    let cal_opts = st["availableOptions"]["calibration"].as_array().unwrap();
    let enc_cal = cal_opts.iter().find(|o| o["value"] == "nonlinear").unwrap();
    assert_eq!(enc_cal["label"], "编码器校准");
    let rip_cal = cal_opts
        .iter()
        .find(|o| o["value"] == "harmonic_reducer_torque_ripple")
        .unwrap();
    assert_eq!(rip_cal["label"], "谐波减速机力矩倍频辨识");
    assert_eq!(rip_cal["disabled"], true);
    let fric_cal = cal_opts.iter().find(|o| o["value"] == "friction").unwrap();
    assert_eq!(fric_cal["label"], "摩擦与齿槽辨识");

    let cal_mod = st["moduleCatalog"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == "algo-calibration")
        .unwrap();
    let ez_keys: Vec<&str> = cal_mod["params"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p["key"].as_str())
        .filter(|k| k.starts_with("electricalZero"))
        .collect();
    assert_eq!(
        ez_keys,
        vec!["electricalZeroCurrentA", "electricalZeroVelocityRadS"]
    );

    let prof = state.execute("project.profile", &Value::Null).unwrap();
    let sdos = prof["sdo"].as_array().unwrap();
    assert!(!sdos.is_empty());
    for e in sdos {
        let id = e["id"].as_str().unwrap_or("");
        assert!(
            !id.starts_with("cal.")
                && !id.starts_with("hw-platform.")
                && !id.starts_with("hw-peripherals.")
                && id != "board.adcReferenceV",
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
    for m_params in [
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
        json!({"op": "set_fault_rule", "faultId": first_fault_id, "action": "brake", "recovery": "power_cycle"}),
    ] {
        state
            .execute("project.mutate", &m_params)
            .unwrap_or_else(|e| panic!("project.mutate failed for {m_params}: {e}"));
    }
    let updated = state.build_project_state();
    assert_eq!(
        updated["configuration"]["instances"]["algo-compensator"]["parameters"]["children"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["type"] == "angle_delay")
            .unwrap()["parameters"]["delayCycles"],
        1.8
    );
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
    assert_eq!(tq_lbls, vec!["坤维", "蓝点", "三木禾"]);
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
    assert_eq!(
        updated["availableOptions"]["scheduleTasks"][0]["label"],
        "电机发声"
    );
    let sound_row = updated["scheduleRows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == "sound")
        .expect("sound schedule row");
    assert_eq!(sound_row["name"], "电机发声");

    let wb_dir = root.join("master/workbench");
    let mut all_docs = vec![
        serde_json::from_slice::<Value>(
            &std::fs::read(wb_dir.join("workbench.rtstudio.json")).expect("read workbench"),
        )
        .expect("parse workbench"),
    ];
    for entry in std::fs::read_dir(wb_dir.join("pages")).expect("read pages") {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "json") {
            all_docs.push(serde_json::from_slice::<Value>(&std::fs::read(&path).unwrap()).unwrap());
        }
    }
    let tpl = Value::Array(all_docs);
    fn collect_rtcode_invokes(v: &Value, out: &mut Vec<(String, Option<String>)>) {
        match v {
            Value::Object(m) => {
                if m.get("action").and_then(Value::as_str) == Some("invoke")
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
                    collect_rtcode_invokes(val, out);
                }
            }
            Value::Array(arr) => {
                for item in arr {
                    collect_rtcode_invokes(item, out);
                }
            }
            _ => {}
        }
    }
    let mut invokes = Vec::new();
    collect_rtcode_invokes(&tpl, &mut invokes);
    assert!(!invokes.is_empty());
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
        "set_pwm_timer",
        "set_mcu",
        "apply_board_preset",
        "apply_actuator_preset",
        "open_workspace_project",
        "set_compiled_children",
        "set_communication_selection",
        "set_canfd_config",
        "set_board_ntc",
        "set_motor_ntc_divider",
        "set_observer_selections",
        "set_sensorless_param",
        "set_sensorless_child_param",
        "set_encoder_bitrate",
        "set_encoder_bits",
        "set_torque_bitrate",
        "set_angle_delay",
        "set_current_offset_cal",
        "set_optional_schedule_tasks",
        "set_schedule_task_freq",
        "set_schedule_task_priority",
        "set_selected_faults",
        "move_fault_bit",
        "set_fault_bit",
        "reset_fault_word",
        "set_fault_rule",
        "set_fault_detection",
        "set_calibration_features",
        "set_actuator_sensors",
        "apply_driver_device",
        "bind_sensor_interface",
        "set_flash_start",
        "set_flash_end",
        "rescan_toolchains",
        "check_components",
        "update_component",
        "reload_schemas",
        "recheck",
        "set_boot_mode",
        "set_boot_jump_address",
        "export_bundle",
    ];
    for (m, op_opt) in invokes {
        assert!(
            known_methods.contains(&m.as_str()),
            "template references unknown rtcode action method: {m}"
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
fn blank_project_configures_yita_100p_c_field_by_field_with_zero_errors() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let mut state = ProjectService::new(root, None).expect("init serve state");
    state.execute("project.new", &Value::Null).unwrap();

    let steps = vec![
        json!({"op": "set_pointer", "pointer": "/name", "value": "YITA_100P_C_LIVE"}),
        json!({"op": "apply_board_preset", "presetId": "ytd-hpm5e3y"}),
        json!({"op": "set_pointer", "pointer": "/catalog/drivers/0/name", "value": "YITA_100P_C"}),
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
        json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/name", "value": "YITA_100P_C"}),
        json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/polePairs", "value": 14}),
        json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/resistanceOhm", "value": 0.095833333}),
        json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/inductanceDH", "value": 0.000089633333333}),
        json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/inductanceQH", "value": 0.0000932}),
        json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/fluxWb", "value": 0.006063}),
        json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/inertiaKgM2", "value": 0.00001}),
        json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/ratedCurrentA", "value": 6.0}),
        json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/maxCurrentA", "value": 8.0}),
        json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/ratedVelocityRpm", "value": 1000.0}),
        json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/maxVelocityRpm", "value": 3000.0}),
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
        json!({"op": "set_pointer", "pointer": "/instances/algo-control/parameters/controlLoops", "value": ["velocity", "position", "pd"]}),
        json!({"op": "set_pointer", "pointer": "/instances/algo-control/parameters/velocityFeedbackMethod", "value": "pll"}),
        json!({"op": "set_pointer", "pointer": "/instances/algo-control/parameters/velocityFeedbackBandwidthHz", "value": 159.0}),
        json!({"op": "set_pointer", "pointer": "/instances/algo-control/parameters/velocityKp", "value": 7.0}),
        json!({"op": "set_pointer", "pointer": "/instances/algo-control/parameters/velocityKi", "value": 10.0}),
        json!({"op": "set_pointer", "pointer": "/instances/algo-control/parameters/positionKp", "value": 15.0}),
        json!({"op": "set_pointer", "pointer": "/instances/algo-control/parameters/pdKp", "value": 0.5}),
        json!({"op": "set_pointer", "pointer": "/instances/algo-control/parameters/pdKd", "value": 0.05}),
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
        json!({"op": "set_pointer", "pointer": "/instances/algo-calibration/parameters/electricalZeroCurrentA", "value": 5.0}),
        json!({"op": "set_selected_faults", "kinds": [
            "phase_current", "bus_undervoltage", "bus_overvoltage",
            "encoder_electrical_offset", "phase_current_offset", "adc",
            "motor_overtemperature", "inverter_overtemperature", "timing",
            "encoder_timeout", "encoder_checksum", "overvelocity", "control_oscillation"
        ]}),
        json!({"op": "set_pointer", "pointer": "/build/optimization", "value": "O3"}),
        json!({"op": "set_pointer", "pointer": "/build/lto", "value": true}),
        json!({"op": "set_boot_mode", "mode": "none"}),
    ];

    for (i, step) in steps.into_iter().enumerate() {
        state
            .execute("project.mutate", &step)
            .unwrap_or_else(|e| panic!("step #{i} ({step}) failed: {e}"));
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
fn all_neo_actuators_pair_cleanly_from_blank_project() {
    let root = crate::workspace_root();
    let generator = crate::generator::Generator::with_assets(&root, &root);
    let neo_ids = [
        "neo_55h_kw",
        "neo_55h_ld",
        "neo_55h_smh",
        "neo_65h_kw",
        "neo_65h_ld",
        "neo_65h_smh",
        "neo_75h_kw",
        "neo_75h_ld",
        "neo_75h_smh",
    ];

    let mut state = ProjectService::new(root, None).expect("init serve state");
    state.new_project();
    state
        .apply_mutation(&json!({"op": "apply_board_preset", "presetId": "fftai"}))
        .expect("apply fftai board preset");
    let base = state.build_project_state();
    assert_eq!(base["project"]["board"]["id"], "fftai");
    assert_eq!(base["boardPresetId"], "driver-0");

    for act_id in neo_ids {
        state
            .apply_mutation(&json!({"op": "apply_actuator_preset", "presetId": act_id}))
            .unwrap_or_else(|e| panic!("apply {act_id} failed: {e}"));
        let st = state.build_project_state();
        let expected_board = canonical_neo_board_name(&act_id.to_ascii_uppercase()).to_owned();
        assert_eq!(st["project"]["board"]["name"], expected_board);
        assert_eq!(
            st["project"]["board"]["displayLabel"],
            st["project"]["board"]["name"]
        );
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
        let v3 = crate::project_schema::compact_project(&state.configuration);
        let mut roundtripped = crate::project_schema::expand_project(&v3);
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
    let page: Value = serde_json::from_str(include_str!(
        "../../../workbench/pages/configure_actuator.json"
    ))
    .unwrap();
    let card = configuration::items(&page["blocks"])
        .iter()
        .find(|b| b["title"] == "力矩传感器")
        .unwrap();
    assert!(configuration::items(&initial["actuatorSensors"]).contains(&json!("torque")));
    let fields = configuration::items(&card["children"][0]["children"]);
    assert!(
        configuration::items(&initial["driverDevices"]["gateOptions"])
            .iter()
            .any(|opt| opt["value"] == "discrete" && opt["label"] == "分立驱动")
    );
    let calibration: Value = serde_json::from_str(include_str!(
        "../../../workbench/pages/configure_algo_calibration.json"
    ))
    .unwrap();
    assert!(
        !configuration::items(&calibration["blocks"])
            .iter()
            .any(|b| b["title"] == "力矩传感器零位校准")
    );
    for index in ["0xE401", "0xE402", "0xE403"] {
        let path = format!("$sdo/sdo.{}", &index[2..]);
        assert!(!fields.iter().any(|f| f["valuePath"] == path));
        assert!(initial["sdoFieldIndices"].get(&path).is_none());
        assert!(
            !configuration::items(&initial["sdoPreview"])
                .iter()
                .any(|e| e["index"] == index)
        );
    }
    let retired = "torqueSensorResidualStiffnessNmRad";
    assert!(!page.to_string().contains(retired));
    assert!(!calibration.to_string().contains(retired));
    assert!(
        initial["configuration"]["instances"]["hw-drivers"]["parameters"]
            .get(retired)
            .is_none()
    );
    assert!(
        !initial["sdoFieldIndices"]
            .as_object()
            .unwrap()
            .values()
            .any(|v| v == "0x1260")
    );
    for (index, value) in [("0x1404", json!(2)), ("0x1405", json!(0.01))] {
        let field = fields
            .iter()
            .find(|f| {
                f["valuePath"]
                    .as_str()
                    .is_some_and(|p| initial["sdoFieldIndices"][p] == index)
            })
            .unwrap_or_else(|| panic!("missing {index} on torque sensor card"));
        assert_eq!(field["requiresSdo"], true);
        let mut action = field["onChange"]["params"].clone();
        let pointer = action["pointer"].as_str().unwrap();
        assert_eq!(field["valuePath"], format!("$code/configuration{pointer}"));
        assert_eq!(
            initial["configuration"]
                .pointer(pointer)
                .and_then(Value::as_f64),
            Some(0.)
        );
        action["value"] = value;
        service.apply_mutation(&action).unwrap();
    }
    let project = crate::project_schema::compact_project(&service.configuration);
    let sensor = &project["actuator"]["sensors"]["torqueSensor"];
    assert_eq!(sensor["torqueSensorGain"], -1.1939);
    assert_eq!(sensor["torqueSensorResidualMode"], 2);
    let mut project = project;
    project["actuator"]["sensors"]["torqueSensor"][retired] = json!(45.5);
    let reopened = crate::project_schema::expand_project(&project);
    assert!(
        reopened["instances"]["hw-drivers"]["parameters"]
            .get(retired)
            .is_none()
    );
    let view = crate::build_view(&reopened);
    let generated = crate::generator::foc::configuration(&view).unwrap();
    let config = &generated["config"]["torque"]["residual"];
    let entries = rtlink_profile::runtime_preview(&view);
    assert!(config.get("stiffness_nm_rad").is_none());
    assert!(!entries.iter().any(|e| e["index"] == "0x1260"));
    for (idx, key, value) in [("0x1404", "mode", 2.), ("0x1405", "noise_nm", 0.01)] {
        assert_eq!(config[key].as_f64(), Some(value));
        assert!(
            entries
                .iter()
                .any(|e| e["index"] == idx && e["value"].as_f64() == Some(value))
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
        ("YITA_100P_C", false),
        ("NEO_55H_LD", true),
        ("NEO_75H_KW", true),
    ] {
        let proj = root.join(format!("projects/{name}/{name}.rtcode.json"));
        let state = ProjectService::new(root.to_path_buf(), Some(&proj)).unwrap();
        let doc = state.build_project_state();
        let rows = doc["sdoPreview"].as_array().unwrap();
        assert!(!rows.is_empty());
        assert!(
            rows.iter()
                .all(|e| e["preview"] == true && e["writable"] == false && e["sdoId"].is_number())
        );
        assert_eq!(rows.iter().any(|e| e["sdoId"] == 0x4202), torque);
        assert!(!rows.iter().any(|e| e["sdoId"] == 0x1260));
        for index in [0x1404, 0x1405] {
            let entry = rows.iter().find(|r| r["sdoId"] == index);
            assert_eq!(entry.is_some(), torque, "{name} {index:#x}");
            if let Some(row) = entry {
                assert_eq!(row["value"].as_f64(), Some(0.));
                if index == 0x1404 {
                    assert_eq!(row["integer"], true);
                    assert_eq!(row["options"]["2"], "动态滞回");
                }
            }
        }
        if name == "YITA_100P_C" {
            for id in [
                0x5102, 0x4401, 0x4501, 0x4301, 0xD101, 0xD102, 0xD201, 0xD202, 0xD203, 0xD204,
                0xD205, 0xD206,
            ]
            .into_iter()
            .chain((0xB105..=0xB10B).step_by(16))
            .chain([0xB10E])
            {
                assert!(rows.iter().any(|e| e["sdoId"] == id), "{name} {id:#x}");
            }
            for removed in [0x4440, 0x4470, 0x4530, 0x4540, 0x4601] {
                assert!(
                    !rows.iter().any(|e| e["sdoId"] == removed),
                    "{name} {removed:#x}"
                );
            }
        }
        assert!(rows.len() <= 384, "{name} exceeds the device SDO capacity");
        if name == "NEO_75H_LD" || name == "NEO_75H_KW" {
            for id in [0x110B, 0x1301, 0x1302, 0x1401, 0x1402] {
                let row = rows.iter().find(|e| e["sdoId"] == id).unwrap();
                assert_eq!(row["requiresDisabled"], true);
                assert_eq!(row["integer"], true);
                assert!(!row["label"].as_str().unwrap().contains("保存重启"));
            }
            for id in 0x8301..=0x8309 {
                assert!(
                    rows.iter().any(|e| e["sdoId"] == id),
                    "{name} missing default notch SDO {id:#x}"
                );
            }
            let filter_mod = doc["moduleCatalog"]
                .as_array()
                .unwrap()
                .iter()
                .find(|m| m["id"] == "algo-filter")
                .unwrap();
            let notch = filter_mod["children"]
                .as_array()
                .unwrap()
                .iter()
                .find(|c| c["type"] == "harmonic_reducer_load_torque_motor_velocity_notch")
                .unwrap();
            let notch_indices: Vec<&str> = notch["fields"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|f| f["sdoIndex"].as_str())
                .collect();
            assert_eq!(
                notch_indices,
                [
                    "0x8301", "0x8302", "0x8303", "0x8304", "0x8305", "0x8306", "0x8307", "0x8308",
                    "0x8309"
                ]
            );
            let mut notch_state = ProjectService::new(root.to_path_buf(), Some(&proj)).unwrap();
            let without_notch = notch_state
                .apply_mutation(&json!({
                    "op": "set_compiled_children",
                    "moduleId": "algo-filter",
                    "types": [
                        "temperature_low_pass",
                        "load_torque_low_pass"
                    ]
                }))
                .unwrap();
            let without_rows = without_notch["sdoPreview"].as_array().unwrap();
            for id in 0x8301..=0x8309 {
                assert!(
                    !without_rows.iter().any(|e| e["sdoId"] == id),
                    "{name} unexpected notch SDO {id:#x} after disabling notch"
                );
            }
            assert_eq!(
                doc["sdoFieldIndices"]["$code/driverDevices/encoderDeviceId"],
                "0x1301"
            );
        }
        for needed in [
            0x9202, 0x8101, 0x8102, 0x1101, 0x1102, 0x1103, 0x1104, 0x1105, 0x1106, 0x1107, 0x1108,
            0x1109, 0x110A, 0x1201, 0x1202, 0x1203, 0x1501, 0x1601, 0x2101, 0x2102,
        ] {
            assert!(
                rows.iter().any(|e| e["sdoId"] == needed),
                "{name} {needed:#x}"
            );
        }
        assert!(
            rows.windows(2)
                .all(|pair| pair[0]["sdoId"].as_u64() < pair[1]["sdoId"].as_u64())
        );
        for row in rows {
            assert!(!matches!(
                row["sdoId"].as_u64(),
                Some(0x9306 | 0x9307 | 0x9403 | 0x9404 | 0xDF01 | 0xE201..=0xE403)
            ));
            if row["type"] != "bool" {
                let value = row["value"].as_f64().unwrap();
                assert!(
                    (row["min"].as_f64().unwrap()..=row["max"].as_f64().unwrap()).contains(&value),
                    "{name}: {row}"
                );
            }
        }
        assert!(rows.iter().all(|e| {
            e["label"] != "可选控制环"
                && (e["label"] != "控制环"
                    || matches!(e["group"].as_str(), Some("调度任务优先级" | "调度任务频率")))
        }));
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
        json!({"schemaVersion":1}),
        json!({"schema":"rtlink-profile/v1","schemaVersion":1}),
        json!({"configuration":{"board":{},"firmware":{},"actuator":{}}}),
    ] {
        std::fs::write(project.join("project.json"), doc.to_string()).unwrap();
        assert!(state.discover_workspace_projects().is_empty());
        assert!(state.load_project(&project, false).is_err());
        assert!(state.project_path.is_none());
        assert_eq!(original, state.current_fingerprint());
    }
}

#[test]
fn external_jump_mutation_relinks_and_survives_project_reload() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let project = root.join("projects/YITA_100P_C/YITA_100P_C.rtcode.json");
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("project.json");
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
    for name in ["NEO_75H_LD", "NEO_75H_KW", "YITA_100P_C"] {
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
    assert!(!choices.iter().any(|item| item["value"] == "fftai"));
    assert!(!choices.iter().any(|item| item["value"] == "ytd-hpm5e3y"));
    for suffix in ["_kw", "_ld", "_smh"] {
        assert!(
            !choices
                .iter()
                .any(|item| item["value"].as_str().is_some_and(|v| v.ends_with(suffix))),
            "unexpected suffixed board preset for {suffix}"
        );
    }
    for removed in [
        "neo_45e",
        "neo_45h",
        "neo_50e",
        "neo_95e",
        "neo_95e_mini",
        "neo_125e",
    ] {
        assert!(
            !choices.iter().any(|item| item["value"] == removed),
            "unexpected removed board preset {removed}"
        );
    }
    for (id, note) in [
        ("driver-0", ""),
        ("neo_55h", "NEO"),
        ("neo_65h", "NEO"),
        ("neo_75h", "NEO"),
        ("neo_80e", "NEO"),
        ("neo_80e_gan", "NEO"),
        ("yita_50p_c", "YITA"),
        ("yita_100p_c", "YITA"),
        ("yita_122p_c", "YITA"),
    ] {
        let item = choices.iter().find(|item| item["value"] == id).unwrap();
        assert_eq!(item["note"], note, "{id}");
    }
    assert_eq!(
        selected_board_preset(&json!({"id": "fftai", "name": "FFTAI"})),
        "driver-0"
    );
    assert_eq!(
        selected_board_preset(&json!({"id": "neo_65h", "name": "NEO_65H"})),
        "neo_65h"
    );
    assert_eq!(
        selected_board_preset(&json!({"id": "neo_65h_ld", "name": "NEO_65H_LD"})),
        "neo_65h"
    );
    assert_eq!(
        selected_board_preset(&json!({"id": "neo_80e", "name": "NEO_80E"})),
        "neo_80e"
    );
    assert_eq!(
        selected_board_preset(&json!({"id": "neo_80e_gan", "name": "NEO_80E_GaN"})),
        "neo_80e_gan"
    );
    let actuators = build_actuator_preset_list();
    for removed in [
        "neo_45e",
        "neo_45h",
        "neo_50e",
        "neo_80e",
        "neo_95e",
        "neo_95e_mini",
        "neo_125e",
    ] {
        assert!(
            !actuators.iter().any(|item| item["value"] == removed),
            "unexpected removed actuator preset {removed}"
        );
    }
    for (id, note) in [
        ("neo_55h_ld", "谐波"),
        ("neo_75h_ld", "谐波"),
        ("yita_50p_c", "行星"),
        ("yita_100p_c", "行星"),
        ("yita_93k_e", "行星"),
        ("yita_93k_hdb", "行星"),
    ] {
        let item = actuators.iter().find(|item| item["value"] == id).unwrap();
        assert_eq!(item["note"], note, "{id}");
    }
}

#[test]
fn neo_80e_gan_board_preset_validates_and_preserves_platform_when_switching() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let generator = crate::generator::Generator::new(root.clone());
    let mut fresh = ProjectService::new(root.clone(), None).unwrap();
    fresh.new_project();
    fresh
        .apply_mutation(&json!({"op": "apply_board_preset", "presetId": "neo_80e_gan"}))
        .unwrap();
    fresh
        .apply_mutation(&json!({"op": "apply_actuator_preset", "presetId": "neo_75h_ld"}))
        .unwrap();
    let fresh_state = fresh.build_project_state();
    assert_eq!(fresh_state["boardPresetId"], "neo_80e_gan");
    assert_eq!(fresh_state["project"]["board"]["id"], "neo_80e_gan");
    assert_eq!(fresh_state["project"]["board"]["name"], "NEO_80E_GaN");
    assert_eq!(fresh_state["project"]["board"]["boardModel"], "FFTAI");
    assert_eq!(fresh_state["project"]["board"]["power"]["deadtimeNs"], 100);
    assert_eq!(
        fresh_state["validation"]["totalErrors"], 0,
        "{}",
        fresh_state["validation"]
    );
    let fresh_view = crate::build_view(&fresh.configuration);
    let inspection = generator.inspect(&fresh_view);
    assert_eq!(inspection["firmwareReady"], true, "{inspection}");

    let project = root.join("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json");
    let mut switched = ProjectService::initialize(root, Some(&project), true).unwrap();
    let build = switched.configuration["build"].clone();
    let execution = switched.configuration["execution"].clone();
    switched
        .apply_mutation(&json!({"op": "apply_board_preset", "presetId": "neo_80e_gan"}))
        .unwrap();
    let snap = switched.build_project_state();
    assert_eq!(snap["boardPresetId"], "neo_80e_gan");
    assert_eq!(snap["project"]["board"]["name"], "NEO_80E_GaN");
    assert_eq!(
        snap["project"]["board"]["power"]["shuntResistanceOhm"],
        0.002
    );
    assert_eq!(
        snap["project"]["board"]["power"]["currentAmplifierGain"],
        10.0
    );
    assert_eq!(snap["project"]["board"]["power"]["busVoltageScaleV"], 19.0);
    assert_eq!(
        snap["project"]["board"]["power"]["terminalVoltageScaleV"],
        21.0
    );
    assert_eq!(snap["project"]["board"]["power"]["deadtimeNs"], 100);
    assert_eq!(switched.configuration["build"], build);
    assert_eq!(switched.configuration["execution"], execution);
    assert_eq!(
        switched.configuration["instances"]["hw-drivers"]["parameters"]["torqueCapability"],
        "present"
    );
}

#[test]
fn clock_fields_use_the_core_label_once_and_keep_internal_ids() {
    let fields = localize_core_fields(&configuration::mcu_definition("STM32H745"));
    for (id, title) in [("cm7", "Cortex-M7"), ("cm4", "Cortex-M4")] {
        let core = configuration::items(&fields[id]);
        let field = core.iter().find(|f| f["key"] == "clockHz").unwrap();
        assert_eq!(field["label"], format!("{title} 主频"));
        assert_eq!(
            field["pointer"],
            format!("/instances/hw-platform/parameters/coreConfigs/{id}/clockHz")
        );
        assert!(!core.iter().any(|f| f["key"] == "systemTickHz"));
    }
}

#[test]
fn microsecond_timer_follows_transport_until_overridden_and_round_trips() {
    use crate::generator::stm32_board::{TIMER_POINTER, microsecond_timer};
    let root = crate::workspace_root();
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("project.json");
    std::fs::copy(
        root.join("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json"),
        &path,
    )
    .unwrap();
    let mut service = ProjectService::initialize(root.clone(), Some(&path), true).unwrap();
    let select = |value: &str| json!({"op":"set_pointer","pointer":TIMER_POINTER,"value":value});
    let initial = service.build_project_state();
    let clocks = configuration::items(&initial["clockFields"]);
    let keys: Vec<_> = clocks.iter().filter_map(|f| f["key"].as_str()).collect();
    assert_eq!(
        keys,
        ["oscillatorHz", "clockHz", "clockHz", "microsecondTimer"]
    );
    assert_eq!(clocks[1]["label"], "Cortex-M7 主频");
    assert_eq!(clocks[2]["label"], "Cortex-M4 主频");
    for core in ["cm7", "cm4"] {
        let pointer = format!("/instances/hw-platform/parameters/coreConfigs/{core}/systemTickHz");
        assert!(
            service
                .apply_mutation(&json!({"op":"set_pointer","pointer":pointer,"value":2000}))
                .is_err()
        );
        *service.configuration.pointer_mut(&pointer).unwrap() = json!(2000);
        service.normalize_current();
        assert_eq!(service.configuration.pointer(&pointer).unwrap(), 1000);
    }
    let timer = clocks.last().unwrap();
    assert_eq!(timer["pointer"], TIMER_POINTER);
    assert_eq!(timer["value"], "TIM5");
    let option_values: Vec<_> = timer["options"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|o| o["value"].as_str())
        .collect();
    assert_eq!(option_values, ["TIM2", "TIM5"]);
    assert!(service.apply_mutation(&select("auto")).is_err());
    assert!(service.apply_mutation(&select("TIM3")).is_err());
    let mut occupied = service.configuration.clone();
    occupied["instances"]["hw-peripherals"]["parameters"]["resources"]
        .as_array_mut()
        .unwrap()
        .push(json!({"instance":"TIM2","kind":"timer"}));
    assert!(microsecond_timer(&occupied, &json!("TIM2")).is_err());
    for id in ["TIM2", "TIM5"] {
        let snapshot = service.apply_mutation(&select(id)).unwrap();
        assert_eq!(snapshot["validation"]["totalErrors"], 0);
        assert_eq!(
            snapshot["project"]["board"]["clocks"]["microsecondTimer"],
            id
        );
        assert_eq!(snapshot["loopRates"], initial["loopRates"]);
        service.save_project(None).unwrap();
        service.load_project_inner(&path, false, false).unwrap();
        assert_eq!(service.configuration.pointer(TIMER_POINTER).unwrap(), id);
        let dest = tmp.path().join(id);
        crate::generator::foc::write_project(
            &root.join("slave"),
            &dest,
            &crate::build_view(&service.configuration),
        )
        .unwrap();
        let header = std::fs::read_to_string(
            dest.join("firmware/s2_hardware/board/platform/stm32h7/platform_startup.h"),
        )
        .unwrap();
        assert!(header.contains(&format!("#define PLATFORM_TIMEBASE {id}")));
        let report: Value = serde_json::from_slice(
            &std::fs::read(dest.join("build/reports/source-composition.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(report["timebase"], id.to_ascii_lowercase());
    }
    service
        .apply_mutation(&json!({"op":"set_communication_selection","buses":[]}))
        .unwrap();
    assert_eq!(
        microsecond_timer(&service.configuration, &Value::Null).unwrap(),
        "TIM2"
    );
    assert_eq!(
        service.configuration.pointer(TIMER_POINTER).unwrap(),
        "TIM5"
    );
    *service.configuration.pointer_mut(TIMER_POINTER).unwrap() = Value::Null;
    service.normalize_current();
    assert_eq!(
        service.configuration.pointer(TIMER_POINTER).unwrap(),
        "TIM2"
    );
}

#[test]
fn neo_projects_show_the_board_name_on_the_overview() {
    let root = crate::workspace_root();
    for (model, expected_board) in [
        ("NEO_55H_LD", "NEO_55H"),
        ("NEO_65H_LD", "NEO_65H"),
        ("NEO_75H_LD", "NEO_75H"),
    ] {
        let path = root.join(format!("projects/{model}/{model}.rtcode.json"));
        let service = ProjectService::initialize(root.clone(), Some(&path), true).unwrap();
        let state = service.build_project_state();
        let board = &state["project"]["board"];
        assert_eq!(board["name"], expected_board);
        assert_eq!(board["displayLabel"], expected_board);
        assert_eq!(board["boardModel"], "FFTAI");
    }
}

#[test]
fn neo_driver_variants_select_board_parameters_independently() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let project = root.join("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json");
    let mut state = ProjectService::initialize(root, Some(&project), true).unwrap();
    let initial = state.build_project_state();
    assert_eq!(initial["boardPresetId"], "neo_75h");
    assert_eq!(initial["project"]["board"]["id"], "neo_75h");
    let build = state.configuration["build"].clone();
    let execution = state.configuration["execution"].clone();
    let choices = build_board_preset_list();
    for (id, shunt, model) in [
        ("neo_65h", 0.006, "drv8353s"),
        ("neo_75h", 0.0025, "discrete"),
    ] {
        assert!(choices.iter().any(|x| x["value"] == id));
        state
            .apply_mutation(&json!({"op":"apply_board_preset","presetId":id}))
            .unwrap();
        let snapshot = state.build_project_state();
        assert_eq!(snapshot["boardPresetId"], id);
        assert_eq!(
            snapshot["project"]["board"]["name"],
            id.to_ascii_uppercase()
        );
        let pins = configuration::items(&snapshot["pinFields"]);
        for (group, count) in [
            ("current", 3),
            ("voltage", 4),
            ("temperature", 2),
            ("encoder", 3),
            ("torque", 3),
            ("pwm", 6),
            ("gate", if model == "discrete" { 1 } else { 5 }),
        ] {
            assert_eq!(
                pins.iter().filter(|pin| pin["group"] == group).count(),
                count,
                "{id}/{group}"
            );
        }
        assert_eq!(state.configuration["build"], build);
        assert_eq!(state.configuration["execution"], execution);
        assert_eq!(snapshot["validation"]["totalErrors"], 0);
        assert_eq!(
            snapshot["project"]["actuator"]["name"],
            initial["project"]["actuator"]["name"]
        );
        assert_eq!(
            snapshot["project"]["board"]["power"]["shuntResistanceOhm"],
            shunt
        );
        let instances = &snapshot["configuration"]["instances"];
        assert!(
            (instances["hw-peripherals"]["parameters"]["currentGain"]
                .as_f64()
                .unwrap()
                - shunt * 10.)
                .abs()
                < 1e-9
        );
        assert_eq!(
            snapshot["project"]["board"]["power"]["maxCurrentA"],
            if id == "neo_65h" { 13.294 } else { 33.234 }
        );
        assert_eq!(
            instances["hw-drivers"]["parameters"]["torqueSensorModel"],
            "MC_TOR_SENSOR_LD"
        );
        assert_eq!(
            instances["hw-drivers"]["parameters"]["gateDriverModel"]
                .as_str()
                .unwrap()
                .to_lowercase(),
            model
        );
        let phases = configuration::items(&instances["hw-peripherals"]["parameters"]["resources"])
            .iter()
            .filter(|r| r["preset"] == "phase-current")
            .collect::<Vec<_>>();
        assert_eq!(phases.len(), 3);
        for phase in phases {
            assert!(
                (phase["settings"]["currentGain"].as_f64().unwrap() - shunt * 10.).abs() < 1e-9
            );
        }
    }
}

#[test]
fn neo_pin_choices_update_physical_channels_and_reject_conflicts() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let project = root.join("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json");
    let mut state = ProjectService::initialize(root, Some(&project), true).unwrap();
    state.apply_mutation(&json!({"op":"set_pointer","pointer":"/catalog/drivers/0/shuntResistanceOhm","value":0.002})).unwrap();
    let cfg = state.build_project_state();
    assert_eq!(cfg["project"]["board"]["power"]["phaseCurrentScaleA"], 50.);
    assert_eq!(
        cfg["configuration"]["instances"]["hw-peripherals"]["parameters"]["resources"][1]["settings"]
            ["currentGain"],
        0.02
    );
    let select =
        |key: &str, value: &str| json!({"op":"set_peripheral_pin","key":key,"value":value});
    assert!(state.apply_mutation(&select("USART2/RX", "PA3")).is_err());
    assert!(state.apply_mutation(&select("HRTIM1/A1", "PD7")).is_err());
    for (key, pin) in [
        ("inverter-temperature/INP15", "PC1"),
        ("USART2/RX", "PA3"),
        ("USART2/TX", "PA2"),
        ("USART2/DE", "PA1"),
        ("ld-uart/TX", "PB10"),
        ("ADC1/INP0", "PC4"),
        ("ADC3-bus-voltage/INP9", "PF5"),
    ] {
        state.apply_mutation(&select(key, pin)).unwrap();
    }
    state.apply_mutation(&json!({"op":"set_pointer","pointer":"/instances/hw-drivers/parameters/gateDriverEnablePin","value":"PE2"})).unwrap();
    let a = crate::generator::foc_board::inspect(&state.configuration);
    assert_eq!(a["ready"], true, "{}", a["issues"]);
    assert_eq!(a["parameters"]["adc_channels"], json!([4, 1, 1, 4, 11, 16]));
    assert_eq!(a["parameters"]["adc_ports"], json!([3, 1, 3, 6, 3, 1]));
    assert_eq!(a["torque"]["uart"]["tx_port"], 2);
    let st = state.build_project_state();
    assert_eq!(
        st["validation"]["totalErrors"], 0,
        "{}",
        st["validation"]["errors"]
    );
    assert!(
        configuration::items(&st["pinFields"])
            .iter()
            .any(|v| v["key"] == "USART2/TX" && v["value"] == "PA2")
    );
    state
        .apply_mutation(&json!({"op":"apply_board_preset","presetId":"neo_75h_ld"}))
        .unwrap();
    assert_eq!(
        crate::generator::foc_board::inspect(&state.configuration)["parameters"]["adc_channels"],
        json!([0, 1, 1, 9, 15, 16])
    );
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
    let set =
        |pointer: &str, value: u32| json!({"op":"set_pointer","pointer":pointer,"value":value});
    let div = "/instances/hw-peripherals/parameters/currentLoopDivider";
    let pwm = "/catalog/drivers/0/pwmHz";
    state.apply_mutation(&set(pwm, 100000)).unwrap();
    assert!(
        state.build_project_state()["validation"]["totalErrors"]
            .as_u64()
            .unwrap()
            > 0
    );
    state.apply_mutation(&set(div, 5)).unwrap();
    let st = state.build_project_state();
    assert_eq!(st["validation"]["totalErrors"], 0, "{}", st["validation"]);
    assert_eq!(st["loopRates"]["currentHz"], 20000.);
    let adapter = crate::generator::foc_board::inspect(&state.configuration);
    assert_eq!(adapter["ready"], true, "{}", adapter["issues"]);
    assert_eq!(adapter["parameters"]["adc_trigger_divider"], 5);
    assert_eq!(adapter["parameters"]["pwm_hz"], 100000.);
    let values = crate::generator::foc::configuration(&state.configuration).unwrap();
    for key in [
        "sample_period_us",
        "offset_samples",
        "control_budget_us",
        "control_interval_limit_us",
        "foc_budget_us",
    ] {
        assert_eq!(base["config"][key], values["config"][key], "{key}");
    }
    assert_eq!(values["config"]["current_divider"], 1);
    assert!(values["config"]["modulation"]["duty_min"].as_f64().unwrap() > 0.1);
    let modulation = configuration::items(&st["moduleCatalog"])
        .iter()
        .find(|m| m["id"] == "algo-modulation")
        .unwrap();
    let floor = &modulation["params"][1];
    assert_eq!(floor["key"], "dutyMin");
    assert_eq!(floor["disabled"], true);
    assert!(floor["sdoIndex"].is_null());
    assert!(floor["pointer"].is_null());
    assert_eq!(floor["value"], values["config"]["modulation"]["duty_min"]);
    state.apply_mutation(&set(div, 4)).unwrap();
    state.apply_mutation(&set(pwm, 80000)).unwrap();
    assert_eq!(
        crate::generator::timing::adc_trigger_divider(&state.configuration),
        4
    );
    let values = crate::generator::foc::configuration(&state.configuration).unwrap();
    assert_eq!(values["config"]["sample_period_us"], 50);
    state.apply_mutation(&set(pwm, 40000)).unwrap();
    state.apply_mutation(&set(div, 2)).unwrap();
    let values = crate::generator::foc::configuration(&state.configuration).unwrap();
    assert_eq!(values["config"]["current_divider"], 2);
    assert_eq!(values["config"]["sample_period_us"], 25);
}

#[test]
fn reorder_fault_word_preserves_cia402_codes_and_updates_codegen_and_profile() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("NEO_75H_KW.rtcode.json");
    std::fs::copy(
        root.join("projects/NEO_75H_KW/NEO_75H_KW.rtcode.json"),
        &path,
    )
    .unwrap();
    let mut app = ProjectService::new(root, Some(&path)).unwrap();
    let state = app.build_project_state();
    let wanted: Vec<_> = configuration::items(&state["availableOptions"]["faults"])
        .iter()
        .filter(|r| r["disabled"] != true)
        .map(|r| &r["value"])
        .collect();
    app.apply_mutation(&json!({"op":"set_selected_faults","kinds":wanted}))
        .unwrap();

    let state = app.build_project_state();
    let rows = configuration::items(&state["faultRows"]);
    let word_rows = configuration::items(&state["faultWordRows"]);
    assert_eq!(
        word_rows.len(),
        rt_shared::drive_error::FAULT_CANONICAL_COUNT
    );
    assert_eq!(state["faultWordCustomized"], false);
    for r in rows {
        assert!(
            r["reason"]
                .as_str()
                .is_some_and(|s| !s.is_empty() && s != "—"),
            "{r}"
        );
    }
    let find_row = |kind: &str| rows.iter().find(|r| r["kind"] == kind).unwrap();
    assert_eq!(find_row("phase_current")["group"], "电流");
    assert_eq!(find_row("phase_current")["codeHex"], "0x2310");
    assert_eq!(find_row("bus_overvoltage")["group"], "电压");
    assert_eq!(find_row("bus_overvoltage")["codeHex"], "0x3210");
    assert_eq!(find_row("bus_undervoltage")["codeHex"], "0x3220");
    assert_eq!(find_row("inverter_overtemperature")["group"], "温度");
    assert_eq!(find_row("inverter_overtemperature")["codeHex"], "0x4210");
    assert_eq!(find_row("motor_overtemperature")["codeHex"], "0x4310");
    assert_eq!(find_row("encoder_electrical_offset")["group"], "软件");
    assert_eq!(find_row("encoder_electrical_offset")["codeHex"], "0x6120");
    assert_eq!(find_row("command")["group"], "监控");
    assert_eq!(find_row("command")["codeHex"], "0x8110");

    let original =
        crate::generator::foc::configuration(&crate::build_view(&app.configuration)).unwrap();
    assert!(original["config"].get("fault_word_bits").is_none());

    app.start_tracking();
    assert!(
        app.apply_mutation(&json!({"op":"set_fault_bit","faultId":"phase_current","bit":32}))
            .is_err()
    );
    assert!(
        app.apply_mutation(&json!({"op":"set_fault_bit","faultId":"phase_current","word":6}))
            .is_err()
    );
    assert!(
        app.apply_mutation(&json!({"op":"set_fault_bit","faultId":"unknown_kind","bit":0}))
            .is_err()
    );
    assert!(
        app.apply_mutation(
            &json!({"op":"move_fault_bit","faultId":"unknown_kind","targetId":"phase_current"})
        )
        .is_err()
    );

    app.apply_mutation(&json!({"op":"set_fault_bit","faultId":"phase_current","bit":0}))
        .unwrap();
    assert_eq!(app.build_project_state()["faultWordCustomized"], true);
    app.apply_mutation(&json!({"op":"set_fault_bit","faultId":"phase_current","bit":1}))
        .unwrap();
    assert_eq!(app.build_project_state()["faultWordCustomized"], false);
    assert_eq!(app.build_project_state()["rebuildPending"], false);

    app.apply_mutation(&json!({"op":"move_fault_bit","faultId":"encoder_electrical_offset","targetId":"phase_loss"})).unwrap();
    app.apply_mutation(
        &json!({"op":"set_fault_bit","faultId":"calibration_6201","word":0,"bit":15}),
    )
    .unwrap();
    let after_state = app.build_project_state();
    assert_eq!(after_state["validation"]["totalErrors"], 0);
    assert_eq!(
        after_state["faultWordRows"][0]["kind"],
        "encoder_electrical_offset"
    );
    assert_eq!(after_state["faultWordRows"][0]["wordIndex"], 0);
    assert_eq!(after_state["faultWordRows"][0]["maskHex"], "0x00000001");
    let cal_row = configuration::items(&after_state["faultWordRows"])
        .iter()
        .find(|r| r["kind"] == "calibration_6201")
        .unwrap();
    assert_eq!(cal_row["wordIndex"], 0);
    assert_eq!(cal_row["bitIndex"], 15);
    assert_eq!(cal_row["maskHex"], "0x00008000");
    let after_rows = configuration::items(&after_state["faultRows"]);
    assert_eq!(
        after_rows
            .iter()
            .find(|r| r["kind"] == "encoder_electrical_offset")
            .unwrap()["bitIndex"],
        0
    );
    assert_eq!(
        after_rows
            .iter()
            .find(|r| r["kind"] == "calibration_6201")
            .unwrap()["bitIndex"],
        15
    );

    let compact = crate::project_schema::compact_project(&app.configuration);
    assert_eq!(
        compact["firmware"]["faultWord"]["encoder_electrical_offset"],
        json!({"word": 0, "bit": 0})
    );
    assert_eq!(
        compact["firmware"]["faultWord"]["calibration_6201"],
        json!({"word": 0, "bit": 15})
    );
    let mut reopened = crate::project_schema::expand_project(&compact);
    configuration::normalize_project(&mut reopened);
    assert_eq!(
        build_fault_word_rows(&reopened).0,
        build_fault_word_rows(&app.configuration).0
    );

    let view = crate::build_view(&reopened);
    let generated = crate::generator::foc::configuration(&view).unwrap();
    for field in [
        "fault_enabled_mask",
        "fault_brake_mask",
        "calibration_fault_policy",
        "fault_latched_mask",
    ] {
        assert_eq!(original["config"][field], generated["config"][field]);
    }
    let bit_map = generated["config"]["fault_word_bits"].as_array().unwrap();
    assert_eq!(bit_map.len(), rt_shared::drive_error::FAULT_CANONICAL_COUNT);
    assert_eq!(bit_map[18], 1);
    assert_eq!(bit_map[23], 16);

    let profile = crate::rtlink_profile::build_rtlink_profile(&view, None);
    let diag_faults = profile["diagnostics"]["faults"].as_array().unwrap();
    assert_eq!(
        diag_faults.len(),
        rt_shared::drive_error::FAULT_CANONICAL_COUNT
    );
    assert_eq!(diag_faults[0]["id"], "encoder_electrical_offset");
    assert_eq!(diag_faults[0]["word"], 0);
    assert_eq!(diag_faults[0]["bit"], 1);
    let diag_cal = diag_faults
        .iter()
        .find(|f| f["id"] == "calibration_6201")
        .unwrap();
    assert_eq!(diag_cal["word"], 0);
    assert_eq!(diag_cal["bit"], 1u32 << 15);

    app.apply_mutation(&json!({"op":"reset_fault_word"}))
        .unwrap();
    assert_eq!(app.build_project_state()["faultWordCustomized"], false);
    assert!(
        crate::project_schema::compact_project(&app.configuration)["firmware"]
            .get("faultWord")
            .is_none()
    );
}

#[test]
fn fault_table_has_read_only_codes_and_fault_word_table_is_reorderable() {
    let doc: Value = serde_json::from_str(include_str!(
        "../../../workbench/pages/configure_app_fault.json"
    ))
    .unwrap();
    fn collect<'a>(v: &'a Value, path: &str, found: &mut Vec<&'a Value>) {
        if v["rowsPath"] == path {
            found.push(v);
        }
        if let Some(map) = v.as_object() {
            for item in map.values() {
                collect(item, path, found);
            }
        }
        if let Some(list) = v.as_array() {
            for item in list {
                collect(item, path, found);
            }
        }
    }
    let mut tables = vec![];
    collect(&doc, "$code/faultRows", &mut tables);
    assert_eq!(tables.len(), 1);
    assert!(tables[0].get("reorderable").is_none());
    assert_eq!(tables[0]["detailCardsPath"], "$code/faultThresholdCards");
    let cols = tables[0]["columns"].as_array().unwrap();
    assert_eq!(
        cols.iter()
            .map(|v| v["title"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["故障码", "名称", "原因", "触发", "恢复"]
    );
    assert_eq!(cols[0]["key"], "codeHex");
    assert!(cols[0].get("control").is_none() && cols[0].get("onChange").is_none());
    assert_eq!(cols[1]["key"], "displayName");

    let mut word_tables = vec![];
    collect(&doc, "$code/faultWordRows", &mut word_tables);
    assert_eq!(word_tables.len(), rt_shared::drive_error::FAULT_WORD_COUNT);
    for (idx, table) in word_tables.iter().enumerate() {
        assert_eq!(table["reorderable"], true);
        assert_eq!(table["reorderOp"], "move_fault_bit");
        assert_eq!(table["filter"]["key"], "wordIndex");
        assert_eq!(table["filter"]["value"], idx);
        let word_cols = table["columns"].as_array().unwrap();
        assert_eq!(word_cols[0]["key"], "wordIndex");
        assert_eq!(word_cols[0]["control"], "select");
        assert_eq!(word_cols[0]["onChange"]["params"]["op"], "set_fault_bit");
        assert_eq!(word_cols[1]["key"], "bitIndex");
        assert_eq!(word_cols[1]["control"], "select");
        assert_eq!(word_cols[1]["onChange"]["params"]["op"], "set_fault_bit");
    }

    let fault_page = &doc;
    assert!(
        !fault_page["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["kind"] == "dynamic_cards" && b["cardsPath"] == "$code/faultThresholdCards")
    );
}

#[test]
fn selecting_toolchain_syncs_compiler_and_effective_selection_matches_build() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = root.join("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json");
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
    assert_eq!(
        state.configuration["build"]["toolchainId"],
        "gcc-arm-13.3.1"
    );
    assert_eq!(after["effectiveToolchainId"], "gcc-arm-13.3.1");
}

#[test]
fn sensorless_compiles_both_observers_and_exposes_binary_observer_sdo() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = root.join("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json");
    let mut state = ProjectService::new(root, Some(&path)).unwrap();

    let snapshot = state.build_project_state();
    assert_eq!(crate::sensorless::selection(&state.configuration), "flux");

    let children = state.configuration["instances"]["algo-observer"]["parameters"]["children"]
        .as_array()
        .unwrap();
    for kind in ["flux", "smo"] {
        let child = children
            .iter()
            .find(|c| c["type"] == kind)
            .expect("observer child present");
        assert_eq!(child["compiled"], true);
        assert_eq!(child["enabled"], true);
    }

    let foc = crate::generator::foc::configuration(&crate::build_view(&state.configuration))
        .expect("foc config");
    assert_eq!(foc["fluxObserver"], true);
    assert_eq!(foc["slidingModeObserver"], true);
    assert_eq!(foc["config"]["flux_observer_enabled"], true);
    assert_eq!(foc["config"]["sliding_mode_observer_enabled"], true);
    assert_eq!(foc["config"]["sensorless"]["source"], 1);

    let preview = snapshot["sdoPreview"].as_array().unwrap();
    let obs_row = preview
        .iter()
        .find(|row| row["sdoId"] == 0x6101)
        .expect("0x6101 preview");
    assert_eq!(obs_row["min"], 1.0);
    assert_eq!(obs_row["max"], 2.0);
    assert_eq!(obs_row["options"], json!({"1": "磁链", "2": "滑模"}));
    assert_eq!(obs_row["integer"], true);
    for id in [0x6103, 0x6104, 0x6105] {
        assert!(
            preview.iter().any(|row| row["sdoId"] == id),
            "missing preview SDO 0x{id:04X}"
        );
    }

    let sl_fields = snapshot["sensorlessFields"].as_array().unwrap();
    let field = |key: &str| sl_fields.iter().find(|f| f["key"] == key).unwrap();
    assert_eq!(field("sensorlessObserver")["sdoIndex"], "0x6101");
    assert_eq!(field("sensorlessStartup")["sdoIndex"], "0x6102");
    assert_eq!(field("smo.gain")["sdoIndex"], "0x6103");
    assert_eq!(field("smo.gain")["disabled"], true);
    assert_eq!(field("smo.pllBandwidthHz")["sdoIndex"], "0x6104");
    assert_eq!(field("smo.pllBandwidthHz")["disabled"], true);
    assert_eq!(field("flux.pllBandwidthHz")["sdoIndex"], "0x6105");
    assert_eq!(field("flux.pllBandwidthHz")["disabled"], false);

    let prof = state.execute("project.profile", &Value::Null).unwrap();
    let sdo_ids: Vec<&str> = prof["sdo"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["id"].as_str())
        .collect();
    let unique_ids: std::collections::HashSet<&str> = sdo_ids.iter().copied().collect();
    assert_eq!(sdo_ids.len(), unique_ids.len());
    assert!(unique_ids.contains("algo-observer.sensorless.smoGain"));
    assert!(unique_ids.contains("algo-observer.sensorless.smoPllBandwidthHz"));
    assert!(unique_ids.contains("algo-observer.sensorless.fluxPllBandwidthHz"));

    state
        .apply_mutation(&json!({"op": "set_sensorless_param", "value": "smo"}))
        .unwrap();
    state
        .apply_mutation(
            &json!({"op": "set_sensorless_child_param", "key": "smo.gain", "value": 7.5}),
        )
        .unwrap();
    let smo_state = state.build_project_state();
    let smo_fields = smo_state["sensorlessFields"].as_array().unwrap();
    let smo_field = |key: &str| smo_fields.iter().find(|f| f["key"] == key).unwrap();
    assert_eq!(smo_field("smo.gain")["disabled"], false);
    assert_eq!(smo_field("smo.gain")["value"], 7.5);
    assert_eq!(smo_field("smo.pllBandwidthHz")["disabled"], false);
    assert_eq!(smo_field("flux.pllBandwidthHz")["disabled"], true);

    let smo_foc = crate::generator::foc::configuration(&crate::build_view(&state.configuration))
        .expect("smo foc config");
    assert_eq!(smo_foc["config"]["flux_observer_enabled"], true);
    assert_eq!(smo_foc["config"]["sliding_mode_observer_enabled"], true);
    assert_eq!(smo_foc["config"]["sensorless"]["source"], 2);

    state.configuration["instances"]["algo-current"]["parameters"]["decoupling"] = json!(false);
    state.configuration["catalog"]["actuators"][0]["motor"]["fluxWb"] = Value::Null;
    state.configuration["instances"]["algo-calibration"]["parameters"]["nonlinearSource"] =
        json!("forced");
    let smo_only_foc =
        crate::generator::foc::configuration(&crate::build_view(&state.configuration))
            .expect("smo without fluxWb");
    assert_eq!(smo_only_foc["config"]["flux_observer_enabled"], false);
    assert_eq!(
        smo_only_foc["config"]["sliding_mode_observer_enabled"],
        true
    );
    assert_eq!(smo_only_foc["config"]["sensorless"]["source"], 2);
}

#[test]
fn build_env_optimization_options_follow_selected_toolchain_and_include_notes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = root.join("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json");
    let mut state = ProjectService::new(root, Some(&path)).unwrap();
    state.toolchains_cache = vec![
        json!({
            "id": "gcc-arm-13.3.1",
            "compiler": "gcc",
            "driver": "gcc",
            "target": "arm-none-eabi",
            "version": "13.3.1",
            "supported": true,
            "displayName": "GNU Arm GCC 13.3.1",
        }),
        json!({
            "id": "gcc-arm-10.3.1",
            "compiler": "gcc",
            "driver": "gcc",
            "target": "arm-none-eabi",
            "version": "10.3.1",
            "supported": true,
            "displayName": "GNU Arm GCC 10.3.1",
        }),
        json!({
            "id": "armcc-5.06",
            "compiler": "armclang",
            "driver": "armcc",
            "target": "arm-none-eabi",
            "version": "5.06",
            "supported": true,
            "displayName": "Arm Compiler 5.06",
        }),
    ];

    let gcc13 = state
        .apply_mutation(&json!({
            "op": "set_pointer",
            "pointer": "/build/toolchainId",
            "value": "gcc-arm-13.3.1",
        }))
        .unwrap();
    let gcc13_opts = gcc13["buildEnv"]["optimizationOptions"].as_array().unwrap();
    let values: Vec<_> = gcc13_opts
        .iter()
        .map(|o| o["value"].as_str().unwrap())
        .collect();
    assert_eq!(values, vec!["O0", "Og", "O1", "O2", "O3", "Os", "Oz"]);
    assert!(
        gcc13_opts
            .iter()
            .all(|o| !o["note"].as_str().unwrap_or("").is_empty())
    );

    state
        .apply_mutation(&json!({
            "op": "set_pointer",
            "pointer": "/build/optimization",
            "value": "Oz",
        }))
        .unwrap();
    let gcc10 = state
        .apply_mutation(&json!({
            "op": "set_pointer",
            "pointer": "/build/toolchainId",
            "value": "gcc-arm-10.3.1",
        }))
        .unwrap();
    let gcc10_values: Vec<_> = gcc10["buildEnv"]["optimizationOptions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["value"].as_str().unwrap())
        .collect();
    assert_eq!(gcc10_values, vec!["O0", "Og", "O1", "O2", "O3", "Os"]);
    assert_eq!(gcc10["effectiveOptimization"], "Os");

    state
        .apply_mutation(&json!({
            "op": "set_pointer",
            "pointer": "/build/optimization",
            "value": "Og",
        }))
        .unwrap();
    let armcc = state
        .apply_mutation(&json!({
            "op": "set_pointer",
            "pointer": "/build/toolchainId",
            "value": "armcc-5.06",
        }))
        .unwrap();
    let armcc_values: Vec<_> = armcc["buildEnv"]["optimizationOptions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["value"].as_str().unwrap())
        .collect();
    assert_eq!(armcc_values, vec!["O0", "O1", "O2", "O3", "Os"]);
    assert_eq!(armcc["effectiveOptimization"], "O1");
}

#[test]
fn calibration_mode_and_friction_model_expose_sdo_and_legacy_compensator_fields_are_removed() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let project = root.join("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json");
    let mut service = ProjectService::new(root, Some(&project)).unwrap();
    let initial = service.build_project_state();

    let comp = configuration::items(&initial["moduleCatalog"])
        .iter()
        .find(|m| m["id"] == "algo-compensator")
        .unwrap();
    let comp_keys: Vec<_> = configuration::items(&comp["params"])
        .iter()
        .filter_map(|p| p["key"].as_str())
        .collect();
    for legacy in [
        "frictionModel",
        "frictionSource",
        "viscousNmPerRadS",
        "coulombNm",
        "transitionRadS",
        "maxCompensationNm",
    ] {
        assert!(!comp_keys.contains(&legacy), "legacy key {legacy} remained");
    }

    let cal = configuration::items(&initial["moduleCatalog"])
        .iter()
        .find(|m| m["id"] == "algo-calibration")
        .unwrap();
    let find_param = |st: &Value, key: &str| {
        let cal_mod = configuration::items(&st["moduleCatalog"])
            .iter()
            .find(|m| m["id"] == "algo-calibration")
            .unwrap();
        configuration::items(&cal_mod["params"])
            .iter()
            .find(|p| p["key"] == key)
            .cloned()
            .unwrap()
    };
    let find_sdo = |st: &Value, idx: &str| {
        configuration::items(&st["sdoPreview"])
            .iter()
            .find(|p| p["index"] == idx)
            .cloned()
            .unwrap()
    };

    let nl_src = find_param(&initial, "nonlinearSource");
    assert_eq!(nl_src["type"], "select");
    assert_eq!(nl_src["sdoIndex"], "0x9101");
    assert_eq!(nl_src["options"].as_array().unwrap().len(), 2);
    assert_eq!(nl_src["options"][0]["value"], "forced");
    assert_eq!(nl_src["options"][0]["label"], "强拖");
    assert_eq!(nl_src["options"][1]["label"], "无感");
    assert_eq!(nl_src["options"][1]["disabled"], false);
    assert_eq!(find_sdo(&initial, "0x9101")["value"], 1);
    assert_eq!(find_sdo(&initial, "0x9101")["max"], 1.0);
    assert_eq!(
        find_sdo(&initial, "0x9101")["options"],
        json!({"0": "强拖", "1": "无感"})
    );

    let forced = service
        .apply_mutation(&json!({
            "op": "set_pointer",
            "pointer": "/instances/algo-calibration/parameters/nonlinearSource",
            "value": "forced"
        }))
        .unwrap();
    assert_eq!(forced["validation"]["totalErrors"], 0);
    assert_eq!(find_sdo(&forced, "0x9101")["value"], 0);
    assert_eq!(find_sdo(&forced, "0x9101")["max"], 1.0);

    let fr_mod = find_param(&initial, "frictionModel");
    assert_eq!(fr_mod["type"], "select");
    assert_eq!(fr_mod["sdoIndex"], "0x9301");
    assert_eq!(find_sdo(&initial, "0x9301")["value"], 2);
    assert_eq!(
        find_sdo(&initial, "0x9301")["options"],
        json!({"0": "库仑 + 黏滞", "1": "Stribeck", "2": "LuGre"})
    );

    for (mode, expected) in [("coulomb_viscous", 0), ("stribeck", 1), ("lugre", 2)] {
        let updated = service
            .apply_mutation(&json!({
                "op": "set_pointer",
                "pointer": "/instances/algo-calibration/parameters/frictionModel",
                "value": mode
            }))
            .unwrap();
        assert_eq!(updated["validation"]["totalErrors"], 0);
        assert_eq!(find_sdo(&updated, "0x9301")["value"], expected);
    }
    let _ = cal;
}

#[test]
fn neo_gate_driver_switch_preserves_enable_pin_options_and_spi_defaults() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let project = root.join("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json");
    let mut service = ProjectService::new(root, Some(&project)).expect("open NEO_75H_LD");

    let drv = service
        .apply_mutation(&json!({
            "op": "apply_driver_device",
            "role": "gate",
            "deviceId": "drv8353"
        }))
        .unwrap();
    let hw = &drv["configuration"]["instances"]["hw-drivers"]["parameters"];
    assert_eq!(hw["gateDriverModel"], "DRV8353S");
    assert_eq!(hw["gateDriverEnablePin"], "PE1");
    assert_eq!(hw["gateDriverEnableLevel"], "high");
    assert_eq!(hw["gateDriverResource"], "drv8353-spi");
    let gpio_opts = drv["driverDevices"]["gpioPinOptions"].as_array().unwrap();
    assert!(!gpio_opts.is_empty());
    assert!(gpio_opts.iter().any(|o| o["value"] == "PE1"));
    assert_eq!(drv["driverDevices"]["gateInterfaceValue"], "SPI2");
    assert_eq!(drv["validation"]["totalErrors"], 0);

    service.configuration["instances"]["hw-drivers"]["parameters"]["gateDriverEnablePin"] =
        json!("");
    let recovered = service.build_project_state();
    assert!(
        !recovered["driverDevices"]["gpioPinOptions"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let repinned = service
        .apply_mutation(&json!({
            "op": "set_pointer",
            "pointer": "/instances/hw-drivers/parameters/gateDriverEnablePin",
            "value": "PE2"
        }))
        .unwrap();
    assert_eq!(
        repinned["configuration"]["instances"]["hw-drivers"]["parameters"]["gateDriverEnablePin"],
        "PE2"
    );

    let disc = service
        .apply_mutation(&json!({
            "op": "apply_driver_device",
            "role": "gate",
            "deviceId": "discrete"
        }))
        .unwrap();
    let hw = &disc["configuration"]["instances"]["hw-drivers"]["parameters"];
    assert_eq!(hw["gateDriverModel"], "discrete");
    assert_eq!(hw["gateDriverEnablePin"], "PE2");
    assert_eq!(hw["gateDriverEnableLevel"], "low");
    assert_eq!(hw["gateDriverResource"], "");
    assert_eq!(disc["validation"]["totalErrors"], 0);

    let indices = &drv["sdoFieldIndices"];
    for (path, expected) in [
        ("$code/driverDevices/gateDeviceId", "0x2501"),
        (
            "$code/configuration/instances/hw-drivers/parameters/gateDriverSourceHighMa",
            "0x2502",
        ),
        (
            "$code/configuration/instances/hw-drivers/parameters/gateDriverSinkHighMa",
            "0x2503",
        ),
        (
            "$code/configuration/instances/hw-drivers/parameters/gateDriverSourceLowMa",
            "0x2504",
        ),
        (
            "$code/configuration/instances/hw-drivers/parameters/gateDriverSinkLowMa",
            "0x2505",
        ),
        (
            "$code/configuration/instances/hw-drivers/parameters/gateDriverDeadtimeNs",
            "0x2506",
        ),
        (
            "$code/configuration/instances/hw-drivers/parameters/gateDriverVdsMv",
            "0x2507",
        ),
        (
            "$code/configuration/instances/hw-drivers/parameters/gateDriverDeglitchUs",
            "0x2508",
        ),
        ("$code/driverDevices/encoderInterfaceValue", "0x2601"),
        ("$code/driverDevices/torqueInterfaceValue", "0x2701"),
    ] {
        assert_eq!(indices[path], expected, "missing SDO index for {path}");
    }
    for retired in [
        "$code/project/board/power/adcBits",
        "$code/project/board/power/busVoltageV",
        "$code/pwmTimer",
        "$code/configuration/instances/hw-drivers/parameters/gateDriverEnablePin",
        "$code/configuration/instances/hw-drivers/parameters/gateDriverEnableLevel",
        "$code/driverDevices/gateInterfaceValue",
    ] {
        assert!(
            indices[retired].is_null(),
            "unexpected SDO index for {retired}"
        );
    }
    let pin_fields = drv["pinFields"].as_array().unwrap();
    assert!(pin_fields.iter().all(|f| f["sdoIndex"].is_null()));
    let periph_rows = drv["peripheralRows"].as_array().unwrap();
    assert!(periph_rows.iter().any(|r| r["instance"] == "HRTIM1"));
    assert!(periph_rows.iter().any(|r| r["instance"] == "USART2"));
    let state_mod = configuration::items(&drv["moduleCatalog"])
        .iter()
        .find(|m| m["id"] == "app-state")
        .unwrap();
    let state_params = configuration::items(&state_mod["params"]);
    assert_eq!(
        state_params
            .iter()
            .find(|p| p["key"] == "stateMachine")
            .unwrap()["sdoIndex"],
        "0xB101"
    );
    assert_eq!(
        state_params
            .iter()
            .find(|p| p["key"] == "homingMethod")
            .unwrap()["sdoIndex"],
        "0xB10C"
    );
}

#[test]
fn neo_board_switches_and_swaps_encoder_and_torque_uarts_cleanly() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let project = root.join("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json");
    let mut state = ProjectService::new(root.clone(), Some(&project)).unwrap();
    let before = state.build_project_state();
    let enc_opts: Vec<&str> = before["driverDevices"]["encoderInterfaceOptions"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|o| o["value"].as_str())
        .collect();
    let tq_opts: Vec<&str> = before["driverDevices"]["torqueInterfaceOptions"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|o| o["value"].as_str())
        .collect();
    assert_eq!(enc_opts, vec!["USART2", "USART3"]);
    assert_eq!(tq_opts, vec!["USART2", "USART3"]);
    assert_eq!(before["driverDevices"]["encoderInterfaceValue"], "USART2");
    assert_eq!(before["driverDevices"]["torqueInterfaceValue"], "USART3");

    state
        .apply_mutation(&json!({
            "op": "bind_sensor_interface",
            "role": "encoder",
            "target": "USART3"
        }))
        .unwrap();
    let swapped = state.build_project_state();
    assert_eq!(swapped["driverDevices"]["encoderInterfaceValue"], "USART3");
    assert_eq!(swapped["driverDevices"]["torqueInterfaceValue"], "USART2");
    assert_eq!(
        swapped["validation"]["totalErrors"], 0,
        "{}",
        swapped["validation"]
    );
    let rows = swapped["sdoPreview"].as_array().unwrap();
    let sdo = |id: u64| rows.iter().find(|r| r["sdoId"] == id).unwrap();
    assert_eq!(sdo(0x2601)["value"], 3);
    assert_eq!(
        sdo(0x2601)["options"],
        json!({"2": "USART2", "3": "USART3"})
    );
    assert_eq!(sdo(0x2701)["value"], 2);
    assert_eq!(
        sdo(0x2701)["options"],
        json!({"2": "USART2", "3": "USART3"})
    );

    let generator = crate::generator::Generator::with_assets(&root, &root);
    let view = crate::build_view(&state.configuration);
    let inspection = generator.inspect(&view);
    assert_eq!(inspection["firmwareReady"], true, "{inspection}");

    state
        .apply_mutation(&json!({
            "op": "bind_sensor_interface",
            "role": "torque",
            "target": "USART3"
        }))
        .unwrap();
    let restored = state.build_project_state();
    assert_eq!(restored["driverDevices"]["encoderInterfaceValue"], "USART2");
    assert_eq!(restored["driverDevices"]["torqueInterfaceValue"], "USART3");
    assert_eq!(restored["validation"]["totalErrors"], 0);
}

#[test]
fn family_ota_compatibility_and_runtime_ntc_divider_and_encoder_bits() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let load = |rel: &str| {
        ProjectService::new(root.clone(), Some(&root.join(rel)))
            .unwrap()
            .build_project_state()
    };
    let neo75 = load("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json");
    let neo65 = load("projects/NEO_65H_LD/NEO_65H_LD.rtcode.json");
    let yita100 = load("projects/YITA_100P_C/YITA_100P_C.rtcode.json");
    let yita50 = load("projects/YITA_50P_C/YITA_50P_C.rtcode.json");

    let sdo_val = |state: &Value, id: u64| {
        state["sdoPreview"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["sdoId"] == id)
            .unwrap()["value"]
            .as_f64()
            .unwrap()
    };
    assert_eq!(sdo_val(&neo75, 0x2302), 10.0);
    assert_eq!(sdo_val(&neo65, 0x2302), 30.0);
    assert_eq!(sdo_val(&neo65, 0x2104), 10.0);
    assert_eq!(sdo_val(&yita100, 0x2302), 10.0);
    assert_eq!(sdo_val(&yita100, 0x2104), 10.0);
    assert_eq!(sdo_val(&neo75, 0x1303), 17.0);
    assert_eq!(sdo_val(&neo75, 0x1304), 19.0);
    assert_eq!(sdo_val(&yita100, 0x1303), 17.0);
    assert_eq!(sdo_val(&yita100, 0x1304), 19.0);

    let yita100_boot = crate::deployment::bootloader::resolve(&yita100["configuration"])
        .unwrap()
        .unwrap();
    let yita50_boot = crate::deployment::bootloader::resolve(&yita50["configuration"])
        .unwrap()
        .unwrap();
    assert_eq!(yita100_boot.target, yita50_boot.target);
    assert_eq!(yita100_boot.layout, yita50_boot.layout);

    assert_eq!(
        neo75["configuration"]["target"],
        neo65["configuration"]["target"]
    );
    assert_ne!(
        neo75["configuration"]["target"],
        yita100["configuration"]["target"]
    );

    let mut svc = ProjectService::new(
        root.clone(),
        Some(&root.join("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json")),
    )
    .unwrap();
    svc.apply_mutation(&json!({"op": "set_motor_ntc_divider", "dividerOhm": 30000.0}))
        .unwrap();
    svc.apply_mutation(&json!({"op": "set_encoder_bits", "axis": "motor", "bits": 18}))
        .unwrap();
    svc.apply_mutation(&json!({"op": "set_encoder_bits", "axis": "output", "bits": 20}))
        .unwrap();
    let updated = svc.build_project_state();
    assert_eq!(updated["validation"]["totalErrors"], 0);
    assert_eq!(sdo_val(&updated, 0x2302), 30.0);
    assert_eq!(sdo_val(&updated, 0x1303), 18.0);
    assert_eq!(sdo_val(&updated, 0x1304), 20.0);

    let tpl = svc
        .execute("project.sdo_template", &json!({"stem": "NEO_65H_LD"}))
        .unwrap();
    assert_eq!(tpl["name"], "NEO_65H_LD");
    assert_eq!(tpl["mcu"], "STM32H745");
    assert_eq!(tpl["board"], "FFTAI");
    let tpl_rows = tpl["entries"].as_array().unwrap();
    let tpl_val = |id: u64| {
        tpl_rows.iter().find(|r| r["sdoId"] == id).unwrap()["value"]
            .as_f64()
            .unwrap()
    };
    assert_eq!(tpl_val(0x2302), 30.0);
    assert_eq!(tpl_val(0x1303), 17.0);
    assert_eq!(tpl_val(0x1304), 19.0);
    assert_eq!(svc.configuration["name"], "NEO_75H_LD");

    svc.apply_mutation(&json!({"op": "apply_board_preset", "presetId": "yita_100p_c"}))
        .unwrap();
    let switched_yita = svc.build_project_state();
    assert_eq!(
        switched_yita["validation"]["totalErrors"], 0,
        "{}",
        switched_yita["validation"]
    );
    assert!(
        !switched_yita["sdoPreview"].as_array().unwrap().is_empty(),
        "switching NEO project to YITA board must keep SDO indices populated"
    );
    assert_eq!(sdo_val(&switched_yita, 0x2104), 10.0);
}

#[test]
fn stall_fault_defaults_to_none_and_requires_actuator_stall_curve_when_enabled() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let sandbox = tempfile::tempdir().unwrap();
    let project = sandbox.path().join("project.json");
    std::fs::copy(
        root.join("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json"),
        &project,
    )
    .unwrap();
    let mut service = ProjectService::new(root, Some(&project)).unwrap();
    let doc = service.build_project_state();

    let software_faults: Vec<&str> = configuration::items(&doc["availableOptions"]["faults"])
        .iter()
        .filter(|o| o["group"] == "软件" && o["subgroup"].is_null())
        .filter_map(|o| o["value"].as_str())
        .collect();
    assert_eq!(
        software_faults,
        vec!["numeric", "timing", "encoder_electrical_offset"]
    );

    let stall_row = configuration::items(&doc["faultRows"])
        .iter()
        .find(|r| r["kind"] == "stall")
        .cloned()
        .expect("stall row");
    assert_eq!(stall_row["codeHex"], "0x8311");
    assert_eq!(stall_row["group"], "监控");
    assert_eq!(stall_row["actionUi"], "none");
    assert_eq!(doc["validation"]["totalErrors"], 0);

    let stall_id = stall_row["id"].as_str().unwrap().to_owned();
    service
        .apply_mutation(&json!({
            "op": "set_fault_rule",
            "faultId": stall_id,
            "action": "stop"
        }))
        .unwrap();
    let missing_curve = service.build_project_state();
    assert!(missing_curve["validation"]["totalErrors"].as_u64().unwrap() > 0);

    service
        .apply_mutation(&json!({
            "op": "set_pointer",
            "pointer": "/catalog/actuators/0/stallCurve",
            "value": [
                {"currentA": 12.0, "durationS": 30.0},
                {"currentA": 20.0, "durationS": 5.0},
                {"currentA": 30.0, "durationS": 1.0}
            ]
        }))
        .unwrap();
    let ready = service.build_project_state();
    assert_eq!(ready["validation"]["totalErrors"], 0);

    let v3 = crate::project_schema::compact_project(&service.configuration);
    assert_eq!(v3["actuator"]["stallCurve"].as_array().unwrap().len(), 3);
    let expanded = crate::project_schema::expand_project(&v3);
    assert_eq!(
        expanded["catalog"]["actuators"][0]["stallCurve"]
            .as_array()
            .unwrap()
            .len(),
        3
    );

    let view = crate::build_view(&service.configuration);
    let fw_cfg = crate::generator::foc::configuration(&view).unwrap();
    assert_eq!(fw_cfg["config"]["stall_enabled"], true);
    assert_eq!(fw_cfg["config"]["stall_curve"]["count"], 3);
}

#[test]
fn position_full_closed_loop_tracks_output_encoder_capability_and_sdo() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let sandbox = tempfile::tempdir().unwrap();

    let dual_path = sandbox.path().join("dual.json");
    std::fs::copy(
        root.join("projects/NEO_75H_KW/NEO_75H_KW.rtcode.json"),
        &dual_path,
    )
    .unwrap();
    let mut dual = ProjectService::new(root.clone(), Some(&dual_path)).unwrap();
    let doc = dual.build_project_state();
    let sdo_row = doc["sdoPreview"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["sdoId"] == 0x4502)
        .expect("full closed loop SDO preview");
    assert_eq!(sdo_row["value"], 0);
    assert_eq!(sdo_row["requiresDisabled"], true);
    let control_mod = doc["moduleCatalog"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == "algo-control")
        .unwrap();
    let param = control_mod["params"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["key"] == "positionFullClosedLoop")
        .unwrap();
    assert_eq!(param["sdoIndex"], "0x4502");
    assert_ne!(param["disabled"], true);

    dual.apply_mutation(&json!({
        "op": "set_pointer",
        "pointer": "/instances/algo-control/parameters/positionFullClosedLoop",
        "value": true
    }))
    .unwrap();
    let enabled_doc = dual.build_project_state();
    assert_eq!(enabled_doc["validation"]["totalErrors"], 0);
    let enabled_sdo = enabled_doc["sdoPreview"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["sdoId"] == 0x4502)
        .unwrap();
    assert_eq!(enabled_sdo["value"], 1);
    let dual_view = crate::build_view(&dual.configuration);
    let dual_fw = crate::generator::foc::configuration(&dual_view).unwrap();
    assert_eq!(dual_fw["config"]["position"]["full_closed_loop"], true);

    let single_path = sandbox.path().join("single.json");
    std::fs::copy(
        root.join("projects/YITA_100P_C/YITA_100P_C.rtcode.json"),
        &single_path,
    )
    .unwrap();
    let mut single = ProjectService::new(root, Some(&single_path)).unwrap();
    single
        .apply_mutation(&json!({
            "op": "set_pointer",
            "pointer": "/instances/hw-drivers/parameters/outputEncoderCapability",
            "value": "absent"
        }))
        .unwrap();
    let single_doc = single.build_project_state();
    let single_sdo = single_doc["sdoPreview"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["sdoId"] == 0x4502)
        .expect("full closed loop SDO stays registered when output encoder absent");
    assert_eq!(single_sdo["value"], 0);
    let single_mod = single_doc["moduleCatalog"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == "algo-control")
        .unwrap();
    let single_param = single_mod["params"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["key"] == "positionFullClosedLoop")
        .unwrap();
    assert_eq!(single_param["sdoIndex"], "0x4502");
    assert_eq!(single_param["disabled"], true);

    single
        .apply_mutation(&json!({
            "op": "set_pointer",
            "pointer": "/instances/algo-control/parameters/positionFullClosedLoop",
            "value": true
        }))
        .unwrap();
    let invalid_doc = single.build_project_state();
    assert!(invalid_doc["validation"]["totalErrors"].as_u64().unwrap() > 0);
    let single_view = crate::build_view(&single.configuration);
    assert!(crate::generator::foc::configuration(&single_view).is_err());
}

#[test]
fn neo_pwm_timer_switches_between_hrtim_tim1_and_tim8_with_sdo_and_pin_remap() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let project = root.join("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json");
    let mut app = ProjectService::new(root.to_path_buf(), Some(&project)).unwrap();

    let initial = app.build_project_state();
    assert_eq!(initial["pwmTimer"], "HRTIM1");
    assert!(initial["sdoFieldIndices"]["$code/pwmTimer"].is_null());

    for (timer, remap_sig, remap_pin) in [("TIM8", "CH1N", "PA7"), ("TIM1", "CH1N", "PB13")] {
        app.apply_mutation(&json!({ "op": "set_pwm_timer", "timer": timer }))
            .unwrap();
        let state = app.build_project_state();
        assert_eq!(state["pwmTimer"], timer);
        assert_eq!(
            state["validation"]["totalErrors"], 0,
            "{timer} validation errors: {}",
            state["validation"]
        );
        let pwm_fields: Vec<&Value> = state["pinFields"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["group"] == "pwm")
            .collect();
        assert_eq!(pwm_fields.len(), 6);
        assert!(pwm_fields.iter().any(|f| f["disabled"] == false));
        let key = pwm_fields
            .iter()
            .find(|f| {
                f["key"]
                    .as_str()
                    .is_some_and(|k| k.ends_with(&format!("/{remap_sig}")))
            })
            .unwrap()["key"]
            .as_str()
            .unwrap()
            .to_owned();
        app.apply_mutation(&json!({
            "op": "set_peripheral_pin",
            "key": key,
            "value": remap_pin
        }))
        .unwrap();
        let remapped = app.build_project_state();
        assert_eq!(remapped["validation"]["totalErrors"], 0);
        let view = crate::build_view(&app.configuration);
        let foc = crate::generator::foc::configuration(&view).unwrap();
        let expected_code = if timer == "TIM8" { 8 } else { 1 };
        assert_eq!(foc["config"]["board_pwm_timer"], expected_code);
    }

    app.apply_mutation(&json!({ "op": "set_pwm_timer", "timer": "HRTIM1" }))
        .unwrap();
    assert_eq!(app.build_project_state()["validation"]["totalErrors"], 0);
}

#[test]
fn sdo_preview_emits_divider_frequency_notes_and_timer_scoped_pwm_pins() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let project = root.join("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json");
    let app = ProjectService::new(root.to_path_buf(), Some(&project)).unwrap();
    let state = app.build_project_state();
    let sdo = |id: u64| {
        state["sdoPreview"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["sdoId"] == id)
            .cloned()
            .unwrap_or_else(|| panic!("missing sdo 0x{id:04X}"))
    };
    let pwm_div = sdo(0x3101);
    assert_eq!(pwm_div["optionNotes"]["1"], "20 kHz");
    assert_eq!(pwm_div["optionNotes"]["2"], "10 kHz");
    assert_eq!(pwm_div["optionNotes"]["20"], "1 kHz");

    let trq_div = sdo(0x4201);
    assert_eq!(trq_div["optionNotes"]["1"], "1 kHz");
    assert_eq!(trq_div["optionNotes"]["2"], "500 Hz");

    let vel_div = sdo(0x4401);
    assert_eq!(vel_div["optionNotes"]["1"], "1 kHz");

    let pos_div = sdo(0x4501);
    assert_eq!(pos_div["optionNotes"]["1"], "1 kHz");

    let default_mode = sdo(0xB102);
    assert_eq!(default_mode["options"]["0"], "等待主站指定");
    assert_eq!(default_mode["options"]["9"], "CSV");
    assert_eq!(default_mode["optionNotes"]["9"], "周期同步速度");

    let homing = sdo(0xB10C);
    assert_eq!(homing["options"]["37"], "37");
    assert_eq!(homing["optionNotes"]["37"], "当前位置设零");
}

#[test]
fn bundled_projects_seed_without_overwriting_existing_files() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let src_project = repo_root.join("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json");
    let src_bytes = std::fs::read(&src_project).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().to_path_buf();
    let bundled = root.join("catalog/projects/NEO_75H_LD");
    std::fs::create_dir_all(&bundled).unwrap();
    std::fs::write(bundled.join("NEO_75H_LD.rtcode.json"), &src_bytes).unwrap();
    let custom_bundled = root.join("catalog/projects/YITA_100P_C");
    std::fs::create_dir_all(&custom_bundled).unwrap();
    std::fs::write(custom_bundled.join("YITA_100P_C.rtcode.json"), &src_bytes).unwrap();

    let existing_dir = root.join("projects/YITA_100P_C");
    std::fs::create_dir_all(&existing_dir).unwrap();
    let existing_file = existing_dir.join("YITA_100P_C.rtcode.json");
    let custom_doc = json!({
        "schema": crate::project_schema::SCHEMA_V1,
        "schemaVersion": 1,
        "name": "YITA_100P_C",
        "board": {"mcu": "HPM5E3Y"},
        "firmware": {},
        "actuator": {}
    });
    std::fs::write(&existing_file, custom_doc.to_string()).unwrap();

    let state = ProjectService::initialize(root.clone(), None, true).unwrap();
    let seeded_file = root.join("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json");
    assert!(seeded_file.is_file());
    assert_eq!(std::fs::read(&seeded_file).unwrap(), src_bytes);
    assert_eq!(
        std::fs::read_to_string(&existing_file).unwrap(),
        custom_doc.to_string()
    );
    let listed = state.discover_workspace_projects();
    assert!(listed.iter().any(|p| p["value"] == "NEO_75H_LD"));
    assert!(listed.iter().any(|p| p["value"] == "YITA_100P_C"));
}

#[test]
fn yita_board_exposes_full_sdo_parity_with_neo_and_switches_encoder_uart() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let project = root.join("projects/YITA_100P_C/YITA_100P_C.rtcode.json");
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("project.json");
    std::fs::copy(project, &path).unwrap();
    let mut app = ProjectService::initialize(root, Some(&path), true).unwrap();
    let state = app.build_project_state();

    assert_eq!(state["hasTerminalVoltage"], false);
    assert_eq!(state["pwmTimer"], "PWM0");
    assert_eq!(
        state["pwmTimerOptions"],
        json!([{"value": "PWM0", "label": "PWM0"}])
    );
    assert_eq!(
        state["driverDevices"]["gateOptions"],
        json!([{"value": "discrete", "label": "分立驱动"}])
    );
    assert_eq!(
        state["driverDevices"]["gpioPinOptions"],
        json!([{"value": "PF06", "label": "PF06"}])
    );
    let enc_opts: Vec<&str> = state["driverDevices"]["encoderInterfaceOptions"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v["value"].as_str())
        .collect();
    assert_eq!(enc_opts, ["UART0", "UART4"]);

    let rows = state["sdoPreview"].as_array().unwrap();
    let sdo = |id: u64| {
        rows.iter()
            .find(|r| r["sdoId"] == id)
            .cloned()
            .unwrap_or_else(|| panic!("missing YITA sdo 0x{id:04X}"))
    };
    for id in [
        0x1106, 0x110B, 0x1302, 0x1501, 0x1601, 0x2101, 0x2102, 0x2103, 0x2104, 0x2105, 0x2106,
        0x2107, 0x2108, 0x2109, 0x2201, 0x2301, 0x2401, 0x2402, 0x2501, 0x2601, 0xD501, 0xD502,
        0xD503,
    ] {
        let _ = sdo(id);
    }
    for absent in [0x2202, 0x2403, 0x2502, 0x2503, 0x2508, 0x2602, 0x2701] {
        assert!(
            !rows.iter().any(|r| r["sdoId"] == absent),
            "unexpected YITA sdo 0x{absent:04X}"
        );
    }

    assert_eq!(sdo(0x2401)["min"], 10.0);
    assert_eq!(sdo(0x2401)["max"], 40.0);
    assert_eq!(sdo(0x2401)["unit"], "kHz");
    assert_eq!(sdo(0x2402)["min"], 100.0);
    assert_eq!(sdo(0x2402)["max"], 2000.0);
    assert_eq!(sdo(0x2501)["options"], json!({"0": "分立驱动"}));
    assert_eq!(sdo(0x2601)["options"], json!({"0": "UART0", "4": "UART4"}));
    assert_eq!(sdo(0x2601)["value"], 0);

    for (path, index) in [
        ("$code/project/board/power/ratedCurrentA", "0x2101"),
        ("$code/project/board/power/maxCurrentA", "0x2102"),
        ("$code/project/board/power/shuntResistanceOhm", "0x2103"),
        ("$code/project/board/power/currentAmplifierGain", "0x2104"),
        ("$code/project/board/power/phaseCurrentScaleA", "0x2105"),
        ("$code/currentSamplingExtras/captureOnEnable", "0x2106"),
        ("$code/currentSamplingExtras/offsetDurationMs", "0x2107"),
        ("$code/currentSamplingExtras/pwmEnabled", "0x2108"),
        ("$code/currentSamplingExtras/pwmDutyPercent", "0x2109"),
        ("$code/project/board/power/busVoltageScaleV", "0x2201"),
        ("$code/boardNtcModel", "0x2301"),
        ("$code/driverDevices/gateDeviceId", "0x2501"),
        ("$code/driverDevices/encoderInterfaceValue", "0x2601"),
    ] {
        assert_eq!(state["sdoFieldIndices"][path], index, "{path}");
    }

    let drv_ptr = format!("/catalog/drivers/{}", app.active_equipment_index("drivers"));
    app.apply_mutation(&json!({
        "op": "set_pointer",
        "pointer": format!("{drv_ptr}/busVoltageScale"),
        "value": 24.5
    }))
    .unwrap();
    app.apply_mutation(&json!({
        "op": "set_pointer",
        "pointer": format!("{drv_ptr}/shuntResistanceOhm"),
        "value": 0.004
    }))
    .unwrap();
    app.apply_mutation(&json!({
        "op": "bind_sensor_interface",
        "role": "encoder",
        "target": "UART4"
    }))
    .unwrap();
    let view = crate::build_view(&app.configuration);
    let board_check = crate::generator::boards::hpm::inspect(&view);
    assert_eq!(board_check["ready"], true, "{}", board_check["issues"]);
    let updated = app.build_project_state();
    assert_eq!(
        updated["validation"]["totalErrors"], 0,
        "{}",
        updated["validation"]
    );
    let updated_rows = updated["sdoPreview"].as_array().unwrap();
    let u_sdo = |id: u64| updated_rows.iter().find(|r| r["sdoId"] == id).unwrap();
    assert_eq!(u_sdo(0x2201)["value"], 24.5);
    assert_eq!(u_sdo(0x2103)["value"], 0.004);
    assert_eq!(u_sdo(0x2105)["value"], 25.0);
    assert_eq!(u_sdo(0x2601)["value"], 4);
    let enc_row = updated["peripheralRows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["instance"] == "UART4")
        .expect("UART4 peripheral row");
    assert_eq!(enc_row["pinsText"], "TX: PC16 · RX: PC17 · DE: PC18");
    let enc_pins: Vec<&str> = updated["pinFields"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["group"] == "encoder")
        .filter_map(|f| f["value"].as_str())
        .collect();
    assert_eq!(enc_pins, ["PC16", "PC17", "PC18"]);
    assert!(
        !updated["pinFields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["group"] == "board")
    );
}

#[test]
fn calibration_wysiwyg_fields_sync_with_sdo_preview_and_codegen() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let project = root.join("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json");
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("project.json");
    std::fs::copy(project, &path).unwrap();
    let mut app = ProjectService::initialize(root, Some(&path), true).unwrap();
    let before = app.build_project_state();
    let cal_mod = before["moduleCatalog"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == "algo-calibration")
        .unwrap();
    let find_param = |key: &str| {
        cal_mod["params"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["key"] == key)
            .unwrap()
            .clone()
    };
    assert_eq!(find_param("nonlinearSource")["label"], "校准方式");
    assert_eq!(find_param("nonlinearCurrentA")["label"], "强拖 d 轴电流");
    assert_eq!(find_param("nonlinearVelocityRadS")["label"], "校准速度");
    assert_eq!(
        find_param("electricalZeroCurrentA")["label"],
        "强拖 d 轴电流"
    );
    assert_eq!(
        find_param("electricalZeroVelocityRadS")["label"],
        "校准速度"
    );
    assert_eq!(
        find_param("electricalZeroVelocityRadS")["sdoIndex"],
        "0x9202"
    );
    assert!(
        !cal_mod["params"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["key"] == "frictionCurrentA")
    );
    assert_eq!(find_param("frictionVelocityRadS")["label"], "速度限幅");
    assert_eq!(find_param("frictionVelocityRadS")["sdoIndex"], "0x9302");
    assert_eq!(find_param("frictionHeatRate")["label"], "目标温升率");
    assert_eq!(find_param("frictionHeatRate")["sdoIndex"], "0x9303");
    assert_eq!(find_param("frictionHeatLimitA")["label"], "d 轴电流限幅");
    assert_eq!(find_param("frictionHeatLimitA")["sdoIndex"], "0x9304");

    for (key, value) in [
        ("electricalZeroVelocityRadS", json!(0.02)),
        ("frictionHeatLimitA", json!(3.5)),
        ("frictionHeatRate", json!(0.25)),
    ] {
        app.apply_mutation(&json!({
            "op": "set_pointer",
            "pointer": format!("/instances/algo-calibration/parameters/{key}"),
            "value": value
        }))
        .unwrap();
    }
    let after = app.build_project_state();
    assert_eq!(
        after["validation"]["totalErrors"], 0,
        "{}",
        after["validation"]
    );
    let rows = after["sdoPreview"].as_array().unwrap();
    let sdo = |id: u64| rows.iter().find(|r| r["sdoId"] == id).unwrap();
    assert!((sdo(0x9202)["value"].as_f64().unwrap() - 0.02).abs() < 1e-6);
    assert_eq!(sdo(0x9202)["label"], "校准速度");
    assert_eq!(sdo(0x9303)["value"], 0.25);
    assert_eq!(sdo(0x9303)["label"], "目标温升率");
    assert_eq!(sdo(0x9304)["value"], 3.5);
    assert_eq!(sdo(0x9304)["label"], "d 轴电流限幅");
    assert_eq!(sdo(0x9501)["label"], "校准速度");
    assert_eq!(sdo(0x9502)["label"], "往返行程");
    assert_eq!(sdo(0x9503)["label"], "q 轴电流限幅");
    for removed in [0x9306, 0x9307, 0x9403, 0x9404] {
        assert!(!rows.iter().any(|r| r["sdoId"] == removed));
    }
}

#[test]
fn neo_80e_gan_flyroun_5010_sensorless_direct_drive_validates_and_generates() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let project =
        root.join("projects/NEO_80E_GaN_FLYROUN_5010/NEO_80E_GaN_FLYROUN_5010.rtcode.json");
    let sandbox = tempfile::tempdir().unwrap();
    let copy = sandbox.path().join("NEO_80E_GaN_FLYROUN_5010.rtcode.json");
    std::fs::copy(&project, &copy).unwrap();

    let service = ProjectService::new(root.clone(), Some(&copy)).unwrap();
    let state = service.build_project_state();
    assert_eq!(
        state["validation"]["totalErrors"], 0,
        "{}",
        state["validation"]
    );
    assert_eq!(
        state["validation"]["totalWarnings"], 0,
        "{}",
        state["validation"]
    );
    assert_eq!(state["sdoFieldIndices"]["$act/motor/ntcModel"], "0x110B");
    assert_eq!(
        state["sdoFieldIndices"]["$code/project/actuator/reducer/ratedOutputTorqueNm"],
        "0x1202"
    );
    let sdo_preview = state["sdoPreview"].as_array().unwrap();
    let ntc_sdo = sdo_preview
        .iter()
        .find(|row| row["sdoId"] == 0x110B)
        .expect("0x110B motor NTC SDO");
    assert_eq!(ntc_sdo["value"], 0);
    assert_eq!(ntc_sdo["options"]["0"], "未接");
    assert!(
        sdo_preview
            .iter()
            .any(|row| row["sdoId"] == 0x4502 && row["value"] == 0)
    );
    assert!(
        sdo_preview
            .iter()
            .any(|row| row["sdoId"] == 0xB104 && row["value"] == 0.0)
    );
    let cog_sdo = sdo_preview
        .iter()
        .find(|row| row["sdoId"] == 0x9305)
        .expect("0x9305 cogging q-axis current limit SDO");
    assert_eq!(cog_sdo["group"], "摩擦与齿槽辨识");
    assert_eq!(cog_sdo["label"], "q 轴电流限幅");
    assert!(!sdo_preview.iter().any(|row| row["sdoId"] == 0x9501));
    let ctrl_mod = state["moduleCatalog"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == "algo-control")
        .unwrap();
    let full_cl = ctrl_mod["params"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["key"] == "positionFullClosedLoop")
        .unwrap();
    assert_eq!(full_cl["sdoIndex"], "0x4502");

    let non_sdo_keys = [
        "dutyMin",
        "cia402Modes",
        "controlLoops",
        "activeFaultKinds",
        "faultRules",
        "children",
        "procedures",
        "buses",
        "bus",
    ];
    for module in state["moduleCatalog"].as_array().unwrap() {
        let mid = module["id"].as_str().unwrap_or("");
        if module["enabled"] != true
            || mid.starts_with("hw-")
            || matches!(
                mid,
                "app-fault" | "app-scheduler" | "app-communication" | "app-sdo"
            )
        {
            continue;
        }
        for param in module["params"].as_array().into_iter().flatten() {
            let key = param["key"].as_str().unwrap_or("");
            if non_sdo_keys.contains(&key) || (mid == "algo-control" && key.starts_with("torque")) {
                continue;
            }
            if mid == "algo-calibration"
                && (key.starts_with("electricalZero")
                    || key.starts_with("nonlinear")
                    || key.starts_with("harmonicReducerTorqueRipple")
                    || key.starts_with("torqueZero"))
            {
                assert!(
                    param["sdoIndex"].is_null(),
                    "encoder/torque calibration param {key} should not emit SDO on sensorless board: {param}"
                );
                continue;
            }
            assert!(
                param["sdoIndex"].as_str().is_some_and(|s| !s.is_empty()),
                "visible param {mid}.{key} missing sdoIndex: {param}"
            );
        }
    }
    for field in state["sensorlessFields"].as_array().unwrap() {
        assert!(
            field["sdoIndex"].as_str().is_some_and(|s| !s.is_empty()),
            "sensorless field missing sdoIndex: {field}"
        );
    }
    for card in state["faultThresholdCards"].as_array().unwrap() {
        for field in card["fields"].as_array().into_iter().flatten() {
            if field["readonly"] == true {
                continue;
            }
            assert!(
                field["sdoIndex"].as_str().is_some_and(|s| !s.is_empty()),
                "fault threshold field missing sdoIndex: {field}"
            );
        }
    }
    for field in state["pinFields"].as_array().unwrap() {
        if field["sdoSlot"].as_str().is_some_and(|s| !s.is_empty()) {
            assert!(
                field["sdoIndex"].as_str().is_some_and(|s| !s.is_empty()),
                "pin field missing sdoIndex: {field}"
            );
        }
    }
    for row in state["scheduleRows"].as_array().unwrap() {
        if row["sdoIndex"].is_string() {
            assert!(
                row["prioritySdoIndex"]
                    .as_str()
                    .is_some_and(|s| !s.is_empty())
                    || row["frequencySdoIndex"]
                        .as_str()
                        .is_some_and(|s| !s.is_empty()),
                "schedule row missing sdoIndex: {row}"
            );
        }
    }

    let v3 = crate::project_schema::compact_project(&service.configuration);
    assert_eq!(
        v3["actuator"]["sensors"]["motorEncoder"]["encoderCapability"],
        "absent"
    );
    assert_eq!(
        v3["actuator"]["sensors"]["outputEncoder"]["outputEncoderCapability"],
        "absent"
    );
    assert_eq!(v3["actuator"]["reducer"]["ratio"], 1.0);
    assert_eq!(
        v3["firmware"]["modules"]["algo-current"]["parameters"]["angleSource"],
        "flux"
    );
    let expanded = crate::project_schema::expand_project(&v3);
    let expanded_view = crate::build_view(&expanded);
    let fw_cfg = crate::generator::foc::configuration(&expanded_view).unwrap();
    assert_eq!(fw_cfg["config"]["angle_source"], 2);
    assert_eq!(fw_cfg["config"]["pole_pairs"], 7.0);
    assert_eq!(fw_cfg["config"]["ratio"], 1.0);
    assert_eq!(fw_cfg["config"]["sensorless"]["source"], 1);
    assert_eq!(fw_cfg["config"]["sensorless"]["startup"], 1);
    assert_eq!(fw_cfg["config"]["calibration_enabled"], false);
    assert_eq!(fw_cfg["config"]["motor_temperature"]["trip_c"], 0.0);

    let out = sandbox.path().join("out");
    crate::generator::foc::generate(&root.join("slave"), &out, &expanded_view).unwrap();
    let current_inc =
        std::fs::read_to_string(out.join("firmware/s3_algorithms/current_loop/config.inc"))
            .unwrap();
    assert!(current_inc.contains(".angle_source = ANGLE_SENSORLESS,"));
    let driver_cfg = std::fs::read_to_string(
        out.join("firmware/s2_hardware/board/drivers/driver_project_config.c"),
    )
    .unwrap();
    assert!(driver_cfg.contains("[ENCODER_MODEL_NONE] = &encoder_driver_none,"));
    let board_cfg = std::fs::read_to_string(
        out.join("firmware/s2_hardware/board/peripherals/board_project_config.c"),
    )
    .unwrap();
    assert!(board_cfg.contains(".temperature_models = {2, 0},"));
}

#[test]
fn toggling_features_and_restoring_parameters_clears_dirty_and_rebuild_pending() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for stem in [
        "NEO_55H_KW",
        "NEO_55H_LD",
        "NEO_55H_SMH",
        "NEO_65H_KW",
        "NEO_65H_LD",
        "NEO_65H_SMH",
        "NEO_75H_KW",
        "NEO_75H_LD",
        "NEO_75H_SMH",
    ] {
        let p = root.join(format!("projects/{stem}/{stem}.rtcode.json"));
        let svc = ProjectService::new(root.clone(), Some(&p)).unwrap();
        let st = svc.build_project_state();
        let filt = st["compiledChildren"]["algo-filter"].as_array().unwrap();
        assert!(
            filt.contains(&json!("harmonic_reducer_load_torque_motor_velocity_notch")),
            "{stem} should have dynamic notch enabled"
        );
    }

    let path = root.join("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json");
    let mut state = ProjectService::initialize(root.clone(), Some(&path), true).unwrap();
    let initial = state.build_project_state();
    assert_eq!(initial["dirty"], false);
    assert_eq!(initial["rebuildPending"], false);

    let orig_comp = initial["compiledChildren"]["algo-compensator"].clone();
    assert_eq!(
        orig_comp,
        json!([
            "friction",
            "harmonic_reducer_torque_harmonic",
            "torque_thermal_gradient"
        ])
    );
    let preview = initial["sdoPreview"].as_array().unwrap();
    let sdo_group = |id: u64| {
        preview
            .iter()
            .find(|r| r["sdoId"] == id)
            .and_then(|r| r["group"].as_str())
            .unwrap()
    };
    assert_eq!(sdo_group(0x7101), "摩擦与齿槽补偿");
    assert_eq!(sdo_group(0x7102), "摩擦与齿槽补偿");
    assert_eq!(sdo_group(0x7103), "摩擦与齿槽补偿");
    assert_eq!(sdo_group(0x7104), "摩擦与齿槽补偿");
    assert_eq!(sdo_group(0x7201), "谐波减速机力矩倍频补偿");
    assert_eq!(sdo_group(0x7301), "力矩传感器热梯度补偿");
    assert_eq!(sdo_group(0x8101), "温度低通滤波器");
    assert_eq!(sdo_group(0x8201), "负载力矩低通滤波器");

    let without_fric: Vec<Value> = orig_comp
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v.as_str() != Some("friction"))
        .cloned()
        .collect();
    let s3 = state
        .apply_mutation(&json!({
            "op": "set_compiled_children",
            "moduleId": "algo-compensator",
            "types": without_fric
        }))
        .unwrap();
    assert_eq!(s3["dirty"], true);
    let mut readded = without_fric;
    readded.push(json!("friction"));
    let s4 = state
        .apply_mutation(&json!({
            "op": "set_compiled_children",
            "moduleId": "algo-compensator",
            "types": readded
        }))
        .unwrap();
    assert_eq!(s4["dirty"], false);
    assert_eq!(s4["rebuildPending"], false);
    let comp_titles: Vec<&str> = s4["moduleCatalog"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == "algo-compensator")
        .unwrap()["children"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c["title"].as_str())
        .collect();
    assert_eq!(
        comp_titles,
        [
            "摩擦与齿槽补偿",
            "谐波减速机力矩倍频补偿",
            "力矩传感器热梯度补偿"
        ]
    );

    let orig_filt = initial["compiledChildren"]["algo-filter"].clone();
    let s_f1 = state
        .apply_mutation(&json!({
            "op": "set_compiled_children",
            "moduleId": "algo-filter",
            "types": [
                "temperature_low_pass",
                "load_torque_low_pass"
            ]
        }))
        .unwrap();
    assert_eq!(s_f1["dirty"], true);
    let s_f2 = state
        .apply_mutation(&json!({
            "op": "set_compiled_children",
            "moduleId": "algo-filter",
            "types": orig_filt
        }))
        .unwrap();
    assert_eq!(s_f2["dirty"], false);
    assert_eq!(s_f2["rebuildPending"], false);

    let orig_obs = initial["observerSelections"].clone();
    let s_o1 = state
        .apply_mutation(&json!({
            "op": "set_observer_selections",
            "selections": []
        }))
        .unwrap();
    assert_eq!(s_o1["dirty"], true);
    let s_o2 = state
        .apply_mutation(&json!({
            "op": "set_observer_selections",
            "selections": orig_obs
        }))
        .unwrap();
    assert_eq!(s_o2["dirty"], false);
    assert_eq!(s_o2["rebuildPending"], false);

    let s_cc1 = state
        .apply_mutation(&json!({
            "op": "set_current_offset_cal",
            "captureOnEnable": true
        }))
        .unwrap();
    assert_eq!(s_cc1["dirty"], true);
    let s_cc2 = state
        .apply_mutation(&json!({
            "op": "set_current_offset_cal",
            "captureOnEnable": false
        }))
        .unwrap();
    assert_eq!(s_cc2["dirty"], false);
    assert_eq!(s_cc2["rebuildPending"], false);

    let orig_comm = initial["communicationSelection"].clone();
    let s_cm1 = state
        .apply_mutation(&json!({
            "op": "set_communication_selection",
            "buses": []
        }))
        .unwrap();
    assert_eq!(s_cm1["dirty"], true);
    let s_cm2 = state
        .apply_mutation(&json!({
            "op": "set_communication_selection",
            "buses": orig_comm
        }))
        .unwrap();
    assert_eq!(s_cm2["dirty"], false);
    assert_eq!(s_cm2["rebuildPending"], false);

    let orig_faults = initial["selectedFaultKinds"].clone();
    let fewer_faults: Vec<Value> = orig_faults
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v.as_str() != Some("overvelocity"))
        .cloned()
        .collect();
    let s_fl1 = state
        .apply_mutation(&json!({
            "op": "set_selected_faults",
            "kinds": fewer_faults
        }))
        .unwrap();
    assert_eq!(s_fl1["dirty"], true);
    let s_fl2 = state
        .apply_mutation(&json!({
            "op": "set_selected_faults",
            "kinds": orig_faults
        }))
        .unwrap();
    assert_eq!(s_fl2["dirty"], false);

    let orig_sensors = initial["actuatorSensors"].clone();
    let s_sn1 = state
        .apply_mutation(&json!({
            "op": "set_actuator_sensors",
            "sensors": ["encoder"]
        }))
        .unwrap();
    assert_eq!(s_sn1["dirty"], true);
    let s_sn2 = state
        .apply_mutation(&json!({
            "op": "set_actuator_sensors",
            "sensors": orig_sensors
        }))
        .unwrap();
    assert_eq!(s_sn2["dirty"], false);
    assert_eq!(s_sn2["rebuildPending"], false);

    let s_p1 = state
        .apply_mutation(&json!({
            "op": "set_pointer",
            "pointer": "/instances/algo-control/parameters/velocityKp",
            "value": 8.5
        }))
        .unwrap();
    assert_eq!(s_p1["dirty"], true);
    let s_p2 = state
        .apply_mutation(&json!({
            "op": "set_pointer",
            "pointer": "/instances/algo-control/parameters/velocityKp",
            "value": 5.0
        }))
        .unwrap();
    assert_eq!(s_p2["dirty"], false);
    assert_eq!(s_p2["rebuildPending"], false);

    let s_t1 = state
        .apply_mutation(&json!({
            "op": "set_schedule_task_freq",
            "taskId": "control",
            "frequencyHz": 2000.0
        }))
        .unwrap();
    assert_eq!(s_t1["dirty"], true);
    let s_t2 = state
        .apply_mutation(&json!({
            "op": "set_schedule_task_freq",
            "taskId": "control",
            "frequencyHz": 1000.0
        }))
        .unwrap();
    assert_eq!(s_t2["dirty"], false);
    assert_eq!(s_t2["rebuildPending"], false);
}

#[test]
fn boot_mode_round_trip_clears_dirty_and_preserves_layered_external_collab() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let project = root.join("projects/NEO_75H_KW/NEO_75H_KW.rtcode.json");
    let mut state = ProjectService::initialize(root, Some(&project), true).unwrap();
    let initial = state.build_project_state();
    assert_eq!(initial["dirty"], false);
    assert_eq!(initial["rebuildPending"], false);
    assert_eq!(initial["buildEnv"]["bootMode"], "external");

    let managed = state
        .apply_mutation(&json!({"op": "set_boot_mode", "mode": "managed"}))
        .unwrap();
    assert_eq!(managed["dirty"], true);
    assert_eq!(managed["rebuildPending"], true);
    assert_eq!(managed["buildEnv"]["bootMode"], "managed");

    let back_direct = state
        .apply_mutation(&json!({"op": "set_boot_mode", "mode": "external"}))
        .unwrap();
    assert_eq!(back_direct["dirty"], false);
    assert_eq!(back_direct["rebuildPending"], false);
    assert_eq!(back_direct["buildEnv"]["bootMode"], "external");

    state
        .apply_mutation(&json!({"op": "set_boot_mode", "mode": "managed"}))
        .unwrap();
    let disabled = state
        .apply_mutation(&json!({"op": "set_boot_mode", "mode": "none"}))
        .unwrap();
    assert_eq!(disabled["dirty"], true);
    assert_eq!(disabled["buildEnv"]["bootMode"], "none");
    assert_eq!(disabled["flashPlan"]["freeKib"], 0.0);
    assert_eq!(disabled["flashPlan"]["totalKib"], 2048.0);
    let fw_labels: Vec<&str> = configuration::items(&disabled["flashPlan"]["segments"])
        .iter()
        .filter(|s| s["isFirmware"] == true)
        .filter_map(|s| s["label"].as_str())
        .collect();
    assert_eq!(fw_labels, vec!["硬件层", "算法层", "应用层"]);
    assert!(
        configuration::items(&disabled["flashPlan"]["segments"])
            .iter()
            .any(|s| s["label"] == "外部 CM4" && s["kib"] == 1024.0)
    );

    let back_multi = state
        .apply_mutation(&json!({"op": "set_boot_mode", "mode": "external"}))
        .unwrap();
    assert_eq!(back_multi["dirty"], false);
    assert_eq!(back_multi["rebuildPending"], false);
    assert_eq!(back_multi["buildEnv"]["bootMode"], "external");
    assert_eq!(back_multi["flashPlan"], initial["flashPlan"]);
}

#[test]
fn torque_zero_calibration_feature_and_cia402_fault_ordering_round_trip() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let sandbox = tempfile::tempdir().unwrap();
    let project = sandbox.path().join("NEO_75H_KW.rtcode.json");
    std::fs::copy(
        root.join("projects/NEO_75H_KW/NEO_75H_KW.rtcode.json"),
        &project,
    )
    .unwrap();
    let mut app = ProjectService::new(root, Some(&project)).unwrap();
    let initial = app.build_project_state();

    let notch = initial["availableOptions"]["filter"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["value"] == "harmonic_reducer_load_torque_motor_velocity_notch")
        .unwrap();
    assert_eq!(notch["label"], "谐波减速机力矩倍频动态陷波器");
    assert!(notch["tooltip"].as_str().is_some_and(|t| !t.is_empty()));

    let fault_codes: Vec<u16> = initial["faultRows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            u16::from_str_radix(r["codeHex"].as_str().unwrap().trim_start_matches("0x"), 16)
                .unwrap()
        })
        .collect();
    assert!(
        fault_codes.windows(2).all(|w| w[0] < w[1]),
        "faultRows must be strictly ascending in CiA 402 order: {fault_codes:04X?}"
    );

    assert!(
        initial["calibrationFeatures"]
            .as_array()
            .unwrap()
            .contains(&json!("torque_zero"))
    );

    for (key, value) in [
        ("torqueZeroVelocityRadS", json!(0.08)),
        ("torqueZeroTravelRad", json!(0.15)),
        ("torqueZeroCurrentA", json!(2.5)),
    ] {
        app.apply_mutation(&json!({
            "op": "set_pointer",
            "pointer": format!("/instances/algo-calibration/parameters/{key}"),
            "value": value
        }))
        .unwrap();
    }
    let tuned = app.build_project_state();
    assert_eq!(tuned["validation"]["totalErrors"], 0);
    let rows = tuned["sdoPreview"].as_array().unwrap();
    let sdo = |id: u64| rows.iter().find(|r| r["sdoId"] == id).unwrap();
    assert!((sdo(0x9501)["value"].as_f64().unwrap() - 0.08).abs() < 1e-6);
    assert!((sdo(0x9502)["value"].as_f64().unwrap() - 0.15).abs() < 1e-6);
    assert!((sdo(0x9503)["value"].as_f64().unwrap() - 2.5).abs() < 1e-6);

    let cfg = crate::generator::foc::configuration(&crate::build_view(&app.configuration)).unwrap();
    assert!(
        (cfg["config"]["torque"]["zero"]["velocity_rad_s"]
            .as_f64()
            .unwrap()
            - 0.08)
            .abs()
            < 1e-6
    );
    assert!(
        (cfg["config"]["torque"]["zero"]["travel_rad"]
            .as_f64()
            .unwrap()
            - 0.15)
            .abs()
            < 1e-6
    );
    assert!(
        (cfg["config"]["torque"]["zero"]["current_a"]
            .as_f64()
            .unwrap()
            - 2.5)
            .abs()
            < 1e-6
    );

    let untoggled = app
        .apply_mutation(&json!({
            "op": "set_calibration_features",
            "features": ["nonlinear", "electrical_zero", "friction", "harmonic_reducer_torque_ripple"]
        }))
        .unwrap();
    assert!(
        !untoggled["calibrationFeatures"]
            .as_array()
            .unwrap()
            .contains(&json!("torque_zero"))
    );
    assert!(
        !untoggled["sdoPreview"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| matches!(r["sdoId"].as_u64(), Some(0x9501..=0x9503)))
    );
}
