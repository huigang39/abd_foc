use super::*;

fn yita_rtlink_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("projects/YITA_100P/YITA_100P.rtlink.json")
}

#[test]
fn declarative_v3_workflow_executes_writes_polls_scatter_and_commits() {
    let path = yita_rtlink_path();
    let mut state = RtlinkDaemonState::new(Some(&path), None);
    state.connected = true;

    let _ = handle_rpc_request(
        &mut state,
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "workflow.start",
            "params": { "id": "electrical_zero" }
        }),
    );
    assert_eq!(state.rxpdo_values.get("cal_command"), Some(&json!(1)));
    assert!(matches!(
        state.workflow_states.get("electrical_zero"),
        Some(WorkflowPhase::Running { .. })
    ));

    let _ = handle_rpc_request(
        &mut state,
        &json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "pdo.inject",
            "params": {
                "t": 0.5,
                "txpdo": {
                    "electrical_angle_rad": 1.2,
                    "motor_position_rad": 0.08,
                    "valid_flags": 16,
                    "calibration_progress": 55.0,
                    "pending_calibration_confirm": 0
                }
            }
        }),
    );
    assert_eq!(state.workflow_scatter["electrical_zero"].len(), 1);

    let _ = handle_rpc_request(
        &mut state,
        &json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "pdo.inject",
            "params": {
                "t": 1.0,
                "txpdo": {
                    "electrical_angle_rad": 0.0,
                    "motor_position_rad": 0.0,
                    "valid_flags": 0,
                    "calibration_progress": 100.0,
                    "pending_calibration_confirm": 5
                }
            }
        }),
    );
    assert_eq!(
        state.workflow_states.get("electrical_zero"),
        Some(&WorkflowPhase::PendingConfirm)
    );

    let _ = handle_rpc_request(
        &mut state,
        &json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "workflow.confirm",
            "params": { "id": "electrical_zero" }
        }),
    );
    assert_eq!(state.rxpdo_values.get("cal_confirm"), Some(&json!(1)));
    assert_eq!(
        state.workflow_states.get("electrical_zero"),
        Some(&WorkflowPhase::Committed)
    );
}

#[test]
fn offline_config_rpcs_succeed_and_online_device_rpcs_reject_when_disconnected() {
    let path = yita_rtlink_path();
    let mut state = RtlinkDaemonState::new(Some(&path), None);
    for (method, params) in [
        ("daemon.info", json!({})),
        ("state.fast", json!({})),
        ("state.full", json!({})),
        (
            "conn.set",
            json!({"sampleHz": 2000.0, "jlinkSpeedKhz": 8000}),
        ),
        ("conn.refresh_probes", json!({})),
        (
            "waveform.set",
            json!({"channel": "target", "patch": {"shape": "sine", "amplitude": 2.5}}),
        ),
        (
            "gravity.set_params",
            json!({"swingDeg": 60.0, "damping": 0.2}),
        ),
        ("midi.demo", json!({})),
        ("midi.set", json!({"polyphony": 4, "torqueAxis": "d"})),
        ("logs.clear", json!({})),
    ] {
        let resp = handle_rpc_request(
            &mut state,
            &json!({"jsonrpc": "2.0", "id": 10, "method": method, "params": params}),
        );
        assert!(
            resp.get("error").is_none(),
            "offline rtlink RPC `{method}` returned unexpected error: {resp}"
        );
    }

    for (method, params) in [
        ("conn.toggle_enable", json!({})),
        ("conn.clear_fault", json!({})),
        ("conn.reboot", json!({})),
        ("control.write", json!({"writes": {"rxpdo.target": 1.0}})),
        ("workflow.start", json!({"id": "electrical_zero"})),
        ("waveform.toggle", json!({"running": true})),
        ("gravity.start_id", json!({})),
        ("midi.toggle_play", json!({})),
        ("sdo.restore_defaults", json!({})),
    ] {
        let resp = handle_rpc_request(
            &mut state,
            &json!({"jsonrpc": "2.0", "id": 11, "method": method, "params": params}),
        );
        assert!(
            resp.get("error").is_some(),
            "online rtlink RPC `{method}` should be rejected when disconnected: {resp}"
        );
    }
}

#[test]
fn full_state_sanitizes_subnormal_sdo_bounds_and_contains_zero_ui_cards() {
    let path = yita_rtlink_path();
    let state = RtlinkDaemonState::new(Some(&path), None);
    let doc = state.build_full_state();
    assert_eq!(doc["tool"], "rtlink");
    let raw = doc.to_string();
    assert!(!raw.contains("5e-324"));
    assert!(!raw.contains("0.000000000000"));
    assert!(!raw.contains("form_grid"));
}

#[test]
fn offline_entries_never_serve_cached_readings() {
    let mut state = RtlinkDaemonState::new(Some(&yita_rtlink_path()), None);
    let first = state.build_full_state();
    assert_eq!(first["sdoSource"], "offline");
    let row = &first["sdoEntries"][0];
    let key = row["id"].as_str().unwrap();
    state.sdo_values.insert(key.to_owned(), json!(123456789));
    let doc = state.build_full_state();
    assert_eq!(doc["sdoEntries"][0]["value"], row["value"]);
    assert!(
        doc["sdoEntries"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["preview"] == true && e["writable"] == false)
    );
}

#[test]
fn disconnected_device_preserves_fast_state_and_rejects_sdo_writes() {
    let mut state = RtlinkDaemonState::new(Some(&yita_rtlink_path()), None);
    let disconnected = handle_rpc_request(
        &mut state,
        &json!({"id":1,"method":"conn.disconnect","params":{}}),
    );
    assert_eq!(disconnected["result"]["connected"], false);
    assert!(disconnected["result"]["midi"].is_object());
    let reply = handle_rpc_request(
        &mut state,
        &json!({"id":2,"method":"sdo.write","params":{"key":"param.7001","value":5}}),
    );
    assert!(reply["error"].is_object());
}

#[test]
fn midi_drag_changes_the_next_sound_frame_without_starting_a_paused_drive() {
    let mut state = RtlinkDaemonState::new(Some(&yita_rtlink_path()), None);
    state.midi.polyphony = 1;
    state.midi.playing = true;
    let seek = |state: &mut RtlinkDaemonState, position: f64| {
        let reply = handle_rpc_request(
            state,
            &json!({"id":1,"method":"midi.seek","params":{"positionS":position}}),
        );
        assert_eq!(reply["result"]["midi"]["positionS"], position);
        state.midi.step_mailbox_sound(0.004, 1.0)
    };
    let notes = state.midi.current_track().unwrap().notes.clone();
    let first = notes.first().unwrap();
    let next = notes
        .iter()
        .find(|n| n.pitch != first.pitch && n.start_s >= first.start_s + first.duration_s)
        .unwrap();
    let a = seek(&mut state, first.start_s).unwrap();
    let b = seek(&mut state, next.start_s).unwrap();
    assert!(a[2] > 0. && b[2] > 0. && a[2] != b[2]);
    assert_eq!(seek(&mut state, first.start_s).unwrap()[2], a[2]);
    state.midi.paused = true;
    assert!(seek(&mut state, next.start_s).is_none());
    assert!(state.midi.paused);
    state.midi.stop();
    state.midi.step_mailbox_sound(0.004, 1.0);
    assert!(seek(&mut state, first.start_s).is_none());
    assert!(!state.midi.playing);
}

#[test]
fn encoder_commit_requires_both_axis_flags_for_global_completion() {
    let mut state = RtlinkDaemonState::new(Some(&yita_rtlink_path()), None);
    state.connected = true;
    state
        .workflow_states
        .insert("encoder_joint".into(), WorkflowPhase::Committed);
    for bits in [0, 2, 4, 6] {
        state
            .txpdo_values
            .insert("completed_calibrations".into(), f64::from(bits));
        let wf = state
            .serialize_workflows()
            .into_iter()
            .find(|wf| wf["id"] == "encoder_joint")
            .unwrap();
        assert_eq!(wf["calibrated"], bits == 6);
        assert_eq!(wf["phase"] == "committed", bits == 6);
        for var in wf["variants"].as_array().unwrap() {
            let mask = match var["id"].as_str().unwrap() {
                "motor" => 2,
                "output" => 4,
                "all" => 6,
                _ => unreachable!(),
            };
            assert_eq!(var["calibrated"], bits & mask == mask);
        }
    }
}

#[test]
fn encoder_uses_device_progress_without_review_or_flash_commands() {
    let mut state = RtlinkDaemonState::new(Some(&yita_rtlink_path()), None);
    state.connected = true;
    state
        .txpdo_values
        .insert("pending_calibration_confirm".into(), 17.);
    state
        .txpdo_values
        .insert("calibration_progress".into(), 100.);
    state
        .start_workflow("encoder_joint", Some("output"))
        .unwrap();
    assert_eq!(state.pending_flag_pulses, VecDeque::from([0, 24, 0]));
    state.poll_workflows();
    let encoder = |s: &RtlinkDaemonState| {
        s.serialize_workflows()
            .into_iter()
            .find(|w| w["id"] == "encoder_joint")
            .unwrap()
    };
    assert_eq!(encoder(&state)["progressPct"], 0.);
    assert_eq!(encoder(&state)["requiresConfirm"], false);
    assert!(encoder(&state)["confirmLabel"].is_null());
    let Some(WorkflowPhase::Running { started, .. }) =
        state.workflow_states.get_mut("encoder_joint")
    else {
        panic!("expected a running calibration")
    };
    *started -= std::time::Duration::from_secs(7);
    assert!(encoder(&state)["elapsedSeconds"].as_u64().unwrap() >= 7);
    state.txpdo_values.insert("valid_flags".into(), 16.);
    for (stage, p) in [(5., 27.5), (9., 10.), (13., 50.), (16., 80.)] {
        state
            .txpdo_values
            .insert("pending_calibration_confirm".into(), stage);
        state.txpdo_values.insert("calibration_progress".into(), p);
        state.poll_workflows();
        assert_eq!(encoder(&state)["phase"], "running");
        assert_eq!(encoder(&state)["progressPct"], p);
        assert_eq!(encoder(&state)["stage"].as_f64(), Some(stage));
        assert!(encoder(&state)["elapsedSeconds"].as_u64().unwrap() >= 7);
    }
    state
        .txpdo_values
        .insert("pending_calibration_confirm".into(), 17.);
    state
        .txpdo_values
        .insert("calibration_progress".into(), 100.);
    state.txpdo_values.insert("valid_flags".into(), 0.);
    state
        .txpdo_values
        .insert("completed_calibrations".into(), 4.);
    state.poll_workflows();
    assert_eq!(
        state.workflow_states["encoder_joint"],
        WorkflowPhase::Committed
    );
    let result = encoder(&state);
    assert_eq!(result["phase"], "idle");
    assert!(result["elapsedSeconds"].is_null());
    assert_eq!(result["variants"][2]["calibrated"], true);
    assert!(state.confirm_workflow("encoder_joint").is_err());
    assert_eq!(state.pending_flag_pulses, VecDeque::from([0, 24, 0]));
}

#[test]
fn calibration_status_uses_real_faults_and_pending_does_not_mean_saved() {
    let mut state = RtlinkDaemonState::new(Some(&yita_rtlink_path()), None);
    state.connected = true;
    state.txpdo_values.insert("statusword".into(), 8.);
    state.diag_poller.latest.updated = Some(Instant::now());
    state.diag_poller.latest.faults = ELECTRICAL_OFFSET;
    assert_eq!(state.compute_status_summary()["tone"], "danger");
    state.start_workflow("electrical_zero", None).unwrap();
    state.txpdo_values.insert("valid_flags".into(), 16.);
    state
        .txpdo_values
        .insert("calibration_progress".into(), 47.);
    state.poll_workflows();
    let active = state.build_fast_state();
    assert_eq!(active["statusSummary"]["shortLabel"], "校准中");
    let faults = |doc: &Value| {
        doc["diagnostics"]["cards"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == "faults")
            .unwrap()["items"]
            .as_array()
            .unwrap()
            .len()
    };
    assert_eq!(faults(&active), 0);
    state.txpdo_values.insert("fault_bits".into(), 1.);
    assert_eq!(state.compute_status_summary()["label"], "故障 0x00001");
    assert_eq!(faults(&state.build_fast_state()), 1);
    state.txpdo_values.insert("fault_bits".into(), 0.);
    state
        .txpdo_values
        .insert("completed_calibrations".into(), 1.);
    state.txpdo_values.insert("valid_flags".into(), 0.);
    state
        .txpdo_values
        .insert("pending_calibration_confirm".into(), 5.);
    state
        .txpdo_values
        .insert("calibration_progress".into(), 100.);
    state.poll_workflows();
    assert_eq!(state.compute_status_summary()["shortLabel"], "待写入");
    let results = state.serialize_workflows();
    let zero = results
        .iter()
        .find(|w| w["id"] == "electrical_zero")
        .unwrap();
    assert_eq!(zero["calibrated"], false);
    assert_eq!(zero["phase"], "pending_confirm");
    assert!(state.start_workflow("encoder_joint", None).is_err());
    state.discard_workflow("electrical_zero");
    assert_eq!(state.compute_status_summary()["tone"], "danger");
    state.diag_poller.latest.faults = 0;
    assert!(
        !state.compute_status_summary()["label"]
            .as_str()
            .unwrap()
            .contains("0x0000")
    );
}

#[test]
fn warning_codes_and_fault_priority() {
    let mut state = RtlinkDaemonState::new(Some(&yita_rtlink_path()), None);
    state.connected = true;
    state.diag_poller.latest.updated = Some(Instant::now());
    state.diag_poller.latest.warnings = 1;
    assert_eq!(state.compute_status_summary()["label"], "警告 0x00001");
    state.txpdo_values.insert("fault_bits".into(), 2147483648.);
    assert_eq!(state.compute_status_summary()["label"], "故障 0x80000000");
    state.txpdo_values.insert("fault_bits".into(), 0.);
    state.diag_poller.latest.warnings = 0;
    state
        .txpdo_values
        .insert("statusword".into(), 0x8080 as f64);
    assert_eq!(state.compute_status_summary()["label"], "警告 0x100000");
}
