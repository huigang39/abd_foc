use super::*;

fn yita_rtlink_path() -> PathBuf {
    crate::project_profiles::yita_dir().join("YITA_100P.rtlink.json")
}

#[test]
fn jlink_requires_valid_mailboxes_before_accepting_control() {
    let mut state = RtlinkDaemonState::new(Some(&yita_rtlink_path()), None);
    let host = state.profile.mailbox_base_address().unwrap();
    let params = sdo::address(&state.profile).unwrap();
    let read = |address: u32, data: &mut [u8]| {
        let words: &[u32] = if address == host {
            &[0x4A4C_4E4B, 1, 256]
        } else {
            assert_eq!(address, params);
            &[0x3152_4150, 1, 42, 512, 0]
        };
        for (chunk, word) in data.as_chunks_mut::<4>().0.iter_mut().zip(words) {
            chunk.copy_from_slice(&word.to_le_bytes());
        }
        Ok(())
    };
    for bad_address in [host, params] {
        let error = state
            .begin_jlink_session(
                |address, data| {
                    read(address, data)?;
                    if address == bad_address {
                        data.fill(0);
                    }
                    Ok(())
                },
                |_, _| panic!("must not write to an invalid mailbox"),
            )
            .unwrap_err();
        assert!(error.contains(&format!("0x{bad_address:08X}")));
        assert!(!state.connected);
        for method in ["device.enable", "workflow.start"] {
            let reply = handle_rpc_request(
                &mut state,
                &json!({"method":method, "params":{"id":"electrical_zero"}}),
            );
            assert!(reply["error"].is_object(), "{reply}");
        }
        assert!(state.pending_ctrl_pulses.is_empty());
        assert!(state.pending_flag_pulses.is_empty());
    }
    let result = state.begin_jlink_session(
        |address, data| {
            if address == host + 100 {
                return Err("no feedback".into());
            }
            read(address, data)
        },
        |_, _| panic!("headers alone cannot authorize a write"),
    );
    assert!(result.unwrap_err().contains("no feedback"));
    assert!(!state.connected);
}

#[test]
fn raw_jlink_profile_does_not_require_mailboxes() {
    let mut state = RtlinkDaemonState::new(None, None);
    state.profile.connection.mailbox = None;
    state
        .begin_jlink_session(
            |_, _| panic!("raw connection must not probe mailboxes"),
            |_, _| panic!("raw connection must not write mailboxes"),
        )
        .unwrap();
    assert!(state.connected);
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

    state.txpdo_values.insert("valid_flags".into(), 0.);
    state.txpdo_values.insert("motor_position_rad".into(), 3.49);
    state
        .txpdo_values
        .insert("electrical_angle_rad".into(), -2.77);
    state.poll_workflows();
    assert!(state.workflow_scatter["electrical_zero"].is_empty());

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
        ("device.query", json!({"view": "fast"})),
        ("device.query", json!({"view": "full"})),
        (
            "device.configure",
            json!({"sampleHz": 2000.0, "jlinkSpeedKhz": 8000}),
        ),
        ("device.discover", json!({"kind": "probes"})),
        (
            "waveform.set",
            json!({"channel": "target", "patch": {"shape": "sine", "amplitude": 2.5}}),
        ),
        (
            "gravity.set_params",
            json!({"swingDeg": 60.0, "damping": 0.2}),
        ),
        ("sound.demo", json!({})),
        ("sound.set", json!({"polyphony": 4, "torqueAxis": "d"})),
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
        ("device.enable", json!({})),
        ("device.clear_fault", json!({})),
        ("device.reboot", json!({})),
        ("pdo.write", json!({"writes": {"rxpdo.target": 1.0}})),
        ("workflow.start", json!({"id": "electrical_zero"})),
        ("waveform.toggle", json!({"running": true})),
        ("gravity.start_id", json!({})),
        ("sound.toggle_play", json!({})),
        ("sdo.restore", json!({})),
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
        &json!({"id":1,"method":"device.disconnect","params":{}}),
    );
    assert_eq!(disconnected["result"]["connected"], false);
    assert!(disconnected["result"]["sound"].is_object());
    let reply = handle_rpc_request(
        &mut state,
        &json!({"id":2,"method":"sdo.write","params":{"key":"sdo.7001","value":5}}),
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
            &json!({"id":1,"method":"sound.seek","params":{"positionS":position}}),
        );
        assert_eq!(reply["result"]["sound"]["positionS"], position);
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
fn midi_seek_scrubbing_holds_position_while_sounding_and_resumes_on_release() {
    let mut state = RtlinkDaemonState::new(Some(&yita_rtlink_path()), None);
    state.midi.polyphony = 1;
    state.midi.playing = true;
    let first = state.midi.current_track().unwrap().notes[0].clone();
    let mid = first.start_s + first.duration_s * 0.5;
    let hold = handle_rpc_request(
        &mut state,
        &json!({"id":1,"method":"sound.seek","params":{"positionS":mid,"scrubbing":true}}),
    );
    assert_eq!(hold["result"]["sound"]["positionS"], mid);
    assert_eq!(hold["result"]["sound"]["paused"], false);
    assert!(state.midi.scrubbing);
    let frame = state.midi.step_mailbox_sound(0.05, 1.0).unwrap();
    assert!(frame[2] > 20.0);
    assert_eq!(state.midi.position_s, mid);
    let release = handle_rpc_request(
        &mut state,
        &json!({"id":2,"method":"sound.seek","params":{"positionS":mid,"scrubbing":false}}),
    );
    assert_eq!(release["result"]["sound"]["positionS"], mid);
    assert!(!state.midi.scrubbing);
    let _ = state.midi.step_mailbox_sound(0.05, 1.0);
    assert!(state.midi.position_s > mid);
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
fn workflow_view_and_alignment_follow_the_profile() {
    let mut s = RtlinkDaemonState::initialize(None, None);
    s.connected = true;
    let view = json!({"labels":["collect", "fit"]});
    s.profile.workflows = vec![json!({
        "id":"custom", "alignment":true, "progressView":view,
        "poll":{"stateChannel":"txpdo.custom_stage"}
    })];
    s.workflow_states.insert(
        "custom".into(),
        WorkflowPhase::Running {
            started: Instant::now(),
            progress_tenths: 300,
            feedback_seen: true,
            prior_error: 0,
        },
    );
    s.txpdo_values.insert("custom_stage".into(), 2.);
    s.txpdo_values.insert(
        rt_shared::drive_error::FAULT_WORD_SIGNAL_IDS[ELECTRICAL_OFFSET_SLOT / 32].into(),
        (1u32 << (ELECTRICAL_OFFSET_SLOT % 32)) as f64,
    );
    let wf = &s.serialize_workflows()[0];
    assert_eq!(wf["progressView"], view);
    assert_eq!(wf["stage"], 2);
    assert_ne!(s.compute_status_summary()["state"], "fault");
    s.profile.workflows[0]["alignment"] = json!(false);
    assert_eq!(s.compute_status_summary()["state"], "fault");
}

#[test]
fn calibration_status_uses_real_faults_and_pending_does_not_mean_saved() {
    let mut state = RtlinkDaemonState::new(Some(&yita_rtlink_path()), None);
    state.connected = true;
    state.txpdo_values.insert("statusword".into(), 8.);
    let mut elec_faults = [0u32; 6];
    rt_shared::drive_error::words_set_slot(&mut elec_faults, ELECTRICAL_OFFSET_SLOT);
    state
        .diagnostics
        .accept(rt_shared::model::status::DiagnosticFrame {
            faults: elec_faults,
            ..Default::default()
        });
    assert_eq!(state.compute_status_summary()["state"], "fault");
    state.start_workflow("electrical_zero", None).unwrap();
    state.txpdo_values.insert("valid_flags".into(), 16.);
    state
        .txpdo_values
        .insert("calibration_progress".into(), 47.);
    state.poll_workflows();
    let active = state.build_fast_state();
    assert_eq!(active["statusSummary"]["state"], "calibrating");
    assert_eq!(active["statusSummary"]["faultBits"], 0);
    assert_eq!(
        active["diagnostics"]["sample"]["faults"],
        json!(elec_faults)
    );
    assert!(active.get("diagnosticProfile").is_none());
    assert!(active["diagnostics"].get("cards").is_none());
    assert_eq!(
        state.build_full_state()["diagnosticProfile"],
        state.profile.diagnostics
    );
    state.txpdo_values.insert("fault_bits".into(), 1.);
    assert_eq!(state.compute_status_summary()["state"], "fault");
    assert_eq!(state.build_fast_state()["statusSummary"]["faultBits"], 1);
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
    assert_eq!(
        state.compute_status_summary()["state"],
        "pendingConfirmation"
    );
    let results = state.serialize_workflows();
    let zero = results
        .iter()
        .find(|w| w["id"] == "electrical_zero")
        .unwrap();
    assert_eq!(zero["calibrated"], false);
    assert_eq!(zero["phase"], "pending_confirm");
    assert!(state.start_workflow("encoder_joint", None).is_err());
    state.discard_workflow("electrical_zero");
    assert_eq!(state.compute_status_summary()["state"], "fault");
    state.diagnostics.accept(Default::default());
    assert_eq!(state.compute_status_summary()["faultBits"], 0);
}

#[test]
fn warning_codes_and_fault_priority() {
    let mut state = RtlinkDaemonState::new(Some(&yita_rtlink_path()), None);
    state.connected = true;
    state
        .diagnostics
        .accept(rt_shared::model::status::DiagnosticFrame {
            warnings: [1, 0, 0, 0, 0, 0],
            ..Default::default()
        });
    assert_eq!(state.compute_status_summary()["warningBits"], 1);
    state.txpdo_values.insert("fault_bits".into(), 2147483648.);
    assert_eq!(state.compute_status_summary()["state"], "fault");
    assert_eq!(state.compute_status_summary()["faultBits"], 0x80000000u32);
    state.txpdo_values.insert("fault_bits".into(), 0.);
    state.diagnostics.accept(Default::default());
    state
        .txpdo_values
        .insert("statusword".into(), 0x8080 as f64);
    assert_eq!(
        state.compute_status_summary()["warningWords"],
        json!([0, 1u32 << 4, 0, 0, 0, 0])
    );
    state.profile.diagnostics["faults"] = json!([
        {"word": 0, "bitIndex": 3, "bit": 1u32 << 3, "slot": 3, "id": "inverter_overtemperature", "title": "驱动板过温", "category": "温度"}
    ]);
    assert_eq!(state.compute_status_summary()["warningBits"], 1u32 << 3);
}

#[test]
fn fast_and_full_snapshots_keep_common_fields_and_distinct_payloads() {
    let mut state = RtlinkDaemonState::initialize(Some(&yita_rtlink_path()), None);
    for n in 0..170 {
        state.push_log("info", "rtlink", format!("message {n}"));
    }
    state.transport = "jlink".into();
    state.jlink_probe.clear();
    state.probe_serials = vec![1234];
    let full = state.build_full_state();
    let fast = state.build_fast_state();
    for (key, value) in fast.as_object().unwrap() {
        if key != "connectionSummary" && key != "sound" {
            assert_eq!(&full[key], value, "{key}");
        }
    }
    assert_eq!(full["connection"]["probes"][0]["value"], "1234");
    assert!(full["connectionSummary"].as_str().unwrap().contains("1234"));
    assert_ne!(full["connectionSummary"], fast["connectionSummary"]);
    assert_eq!(full["logs"].as_array().unwrap().len(), 160);
    assert_eq!(full["logs"][0]["message"], "message 169.");
    assert_eq!(full["logs"][159]["message"], "message 10.");
    assert!(full["logs"][0]["timeS"].is_number());
    assert_eq!(
        full["sdoEntries"].as_array().unwrap().len(),
        state.profile.sdo.len()
    );
    assert!(full["sound"]["notes"].is_array());
    assert!(fast["sound"].get("notes").is_none());
    assert!(fast.get("sdoEntries").is_none());
}

#[test]
#[ignore = "timing harness, run with --ignored --nocapture"]
fn perf_rtlink_snapshots() {
    let mut state = RtlinkDaemonState::initialize(Some(&yita_rtlink_path()), None);
    for n in 0..160 {
        state.push_log("info", "rtlink", format!("message {n}"));
    }
    let start = Instant::now();
    for _ in 0..100 {
        std::hint::black_box(state.build_full_state());
    }
    eprintln!(
        "100 full YITA snapshots with 160 logs in {:?}",
        start.elapsed()
    );
    let start = Instant::now();
    for _ in 0..500 {
        std::hint::black_box(state.build_fast_state());
    }
    eprintln!(
        "500 fast YITA snapshots with 160 logs in {:?}",
        start.elapsed()
    );
}

#[test]
fn calibration_changes_the_stop_action_without_faking_the_drive_status() {
    let mut s = RtlinkDaemonState::new(Some(&yita_rtlink_path()), None);
    s.connected = true;
    assert!(s.has_seqlock_mailbox());
    s.txpdo_values.insert("statusword".into(), 0x40 as f64);
    let catalog = s.profile.workflows.clone();
    assert!(!catalog.is_empty());
    for wf in &catalog {
        let id = wf["id"].as_str().unwrap();
        s.start_workflow(id, None).unwrap();
        let snapshot = s.build_fast_state();
        assert_eq!(snapshot["enabled"], false);
        assert_eq!(snapshot["disableAvailable"], true, "{id}");
        let stop = handle_rpc_request(&mut s, &json!({"method":"device.disable"}));
        assert!(stop["error"].is_null(), "{id}: {stop}");
        assert_eq!(s.rxpdo_values["controlword"], 6);
        assert_eq!(s.running_calibration(), None);
        let abort = wf["onDiscard"]["writes"]["rxpdo.cal_command"]
            .as_u64()
            .unwrap() as u8;
        assert_eq!(
            s.pending_flag_pulses.iter().copied().collect::<Vec<_>>(),
            [0, abort, 0]
        );
        s.pending_flag_pulses.clear();
    }
    s.txpdo_values.insert("valid_flags".into(), 16.);
    assert_eq!(s.build_full_state()["disableAvailable"], true);
    let stop = handle_rpc_request(&mut s, &json!({"method":"device.enable"}));
    assert!(stop["error"].is_null());
    assert_eq!(s.rxpdo_values["controlword"], 6);
    assert_eq!(
        s.pending_flag_pulses.iter().copied().collect::<Vec<_>>(),
        [0, 2, 0]
    );
    s.pending_flag_pulses.clear();
    s.txpdo_values.insert("valid_flags".into(), 0.);
    s.workflow_states
        .insert("electrical_zero".into(), WorkflowPhase::PendingConfirm);
    assert!(!s.disable_available());
    let stop = handle_rpc_request(&mut s, &json!({"method":"device.disable"}));
    assert!(stop["error"].is_null());
    assert_eq!(s.rxpdo_values["controlword"], 6);
    assert!(s.pending_flag_pulses.is_empty());
    assert_eq!(
        s.workflow_states["electrical_zero"],
        WorkflowPhase::PendingConfirm
    );
}

#[test]
fn reloading_same_connected_profile_keeps_live_parameters_and_diagnostics() {
    let mut s = RtlinkDaemonState::new(Some(&yita_rtlink_path()), None);
    s.connected = true;
    s.sdo.entries = Some(vec![json!({"id": "sdo.1101", "value": 0.15})]);
    let mut frame = rt_shared::model::status::DiagnosticFrame::default();
    frame.storage.insert(
        "motion-calibration".into(),
        rt_shared::model::status::StorageUsage {
            address: 0x080C_0000,
            capacity_bytes: 0x2_0000,
            written_bytes: 120 * 1024,
            readonly: true,
        },
    );
    s.diagnostics.accept(frame);

    let same = s.profile.clone();
    s.apply_profile(same, None);
    assert!(s.sdo.entries.is_some());
    assert!(s.diagnostics.storage_readonly("motion-calibration"));

    assert!(s.start_workflow("electrical_zero", None).is_err());
    s.workflow_states
        .insert("electrical_zero".into(), WorkflowPhase::PendingConfirm);
    assert!(s.confirm_workflow("electrical_zero").is_err());

    let mut other = s.profile.clone();
    other.name = "OTHER_PROJECT".into();
    s.apply_profile(other, None);
    assert!(s.sdo.entries.is_none());
    assert!(!s.diagnostics.storage_readonly("motion-calibration"));
}

#[test]
fn virtual_actuator_full_lifecycle_seqlock_sdo_calibration_and_fault_reset() {
    let path = yita_rtlink_path();
    let shared = Arc::new(Mutex::new(RtlinkDaemonState::initialize(Some(&path), None)));
    let tick_shared = Arc::clone(&shared);
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let tick_stop = Arc::clone(&stop);
    let ticker = thread::spawn(move || {
        let mut live_jlink = None;
        let mut live_canfd = None;
        let mut live_ethercat = None;
        while !tick_stop.load(std::sync::atomic::Ordering::Relaxed) {
            if let Ok(mut g) = tick_shared.lock() {
                g.tick_hardware(&mut live_jlink, &mut live_canfd, &mut live_ethercat);
                g.track_device_faults();
            }
            thread::sleep(Duration::from_millis(5));
        }
    });

    let call = |method: &str, params: Value| -> Value {
        let req = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
        if method == "device.clear_fault" {
            fault_reset::dispatch(&shared, &req)
        } else {
            sdo::dispatch(&shared, &req)
        }
    };

    let res = call(
        "device.configure",
        json!({"transport": "virtual", "sampleHz": 200.0}),
    );
    assert!(res.get("error").is_none(), "{res}");
    let res = call("test.virtual_config", json!({"calibrationTicks": 6}));
    assert!(res.get("error").is_none(), "{res}");
    let res = call("device.connect", json!({"deviceSn": "VIRT-001"}));
    assert!(res.get("error").is_none(), "{res}");
    assert_eq!(res["result"]["connected"], true);

    thread::sleep(Duration::from_millis(50));

    let res = call("sdo.read", json!({}));
    assert!(res.get("error").is_none(), "{res}");
    let entries = res["result"]["sdoEntries"].as_array().expect("sdoEntries");
    assert!(entries.len() >= 10, "expected virtual SDO table");

    let res = call("sdo.write", json!({"key": "sdo.4402", "value": 2.5}));
    assert!(res.get("error").is_none(), "{res}");
    let res = call("sdo.save", json!({}));
    assert!(res.get("error").is_none(), "{res}");

    let res = call("sdo.write", json!({"key": "sdo.4403", "value": 99.0}));
    assert!(res.get("error").is_none(), "{res}");

    let res = call("device.reboot", json!({}));
    assert!(res.get("error").is_none(), "{res}");
    thread::sleep(Duration::from_millis(80));
    let res = call("sdo.read", json!({}));
    assert!(res.get("error").is_none(), "{res}");
    let entries = res["result"]["sdoEntries"].as_array().unwrap();
    let kp = entries.iter().find(|e| e["id"] == "sdo.4402").unwrap();
    let ki = entries.iter().find(|e| e["id"] == "sdo.4403").unwrap();
    assert_eq!(kp["value"], 2.5);
    assert_eq!(kp["savedValue"], 2.5);
    assert_eq!(ki["value"], 15.0);

    let res = call("workflow.start", json!({"id": "electrical_zero"}));
    assert!(res.get("error").is_none(), "{res}");
    let mut pending_seen = false;
    for _ in 0..80 {
        thread::sleep(Duration::from_millis(25));
        let st = call("device.query", json!({"view": "fast"}));
        if st["result"]["workflows"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|w| w["id"] == "electrical_zero" && w["phase"] == "pending_confirm")
        {
            pending_seen = true;
            break;
        }
    }
    assert!(pending_seen, "electrical_zero did not reach pendingConfirm");
    let res = call("workflow.confirm", json!({"id": "electrical_zero"}));
    assert!(res.get("error").is_none(), "{res}");
    thread::sleep(Duration::from_millis(120));
    let vstate = call("test.virtual_state", json!({}));
    assert_eq!(
        vstate["result"]["completedCalibrations"].as_u64().unwrap() & 1,
        1
    );

    let res = call("device.enable", json!({}));
    assert!(res.get("error").is_none(), "{res}");
    let mut enabled_seen = false;
    for _ in 0..40 {
        thread::sleep(Duration::from_millis(20));
        if call("device.query", json!({"view": "fast"}))["result"]["enabled"] == true {
            enabled_seen = true;
            break;
        }
    }
    assert!(enabled_seen, "virtual drive did not enable");
    let res = call(
        "pdo.write",
        json!({"writes": {"rxpdo.mode": 9, "rxpdo.target": 2.0}}),
    );
    assert!(res.get("error").is_none(), "{res}");
    thread::sleep(Duration::from_millis(120));
    let fast = call("device.query", json!({"view": "fast"}));
    let velocity = fast["result"]["txpdoValues"]["output_velocity_rad_s"]
        .as_f64()
        .unwrap_or(0.0);
    assert!(
        velocity > 0.5,
        "expected virtual output velocity > 0.5, got {velocity}"
    );

    let res = call(
        "test.inject_fault",
        json!({"faultBits": 2, "errorCode": 0x0202, "persistent": false}),
    );
    assert!(res.get("error").is_none(), "{res}");
    let mut fault_seen = false;
    for _ in 0..40 {
        thread::sleep(Duration::from_millis(20));
        let st = call("device.query", json!({"view": "fast"}));
        if st["result"]["enabled"] == false
            && st["result"]["txpdoValues"]["fault_bits"].as_f64() == Some(2.0)
        {
            fault_seen = true;
            break;
        }
    }
    assert!(fault_seen, "fault did not revoke enable");

    let res = call("device.clear_fault", json!({}));
    assert!(res.get("error").is_none(), "conn.clear_fault failed: {res}");
    let st = call("device.query", json!({"view": "fast"}));
    assert_eq!(st["result"]["txpdoValues"]["fault_bits"], 0.0);

    let res = call("device.disconnect", json!({}));
    assert!(res.get("error").is_none(), "{res}");
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    ticker.join().unwrap();
}

#[test]
fn scope_set_channels_rpc_deduplicates_and_preserves_order() {
    let mut state = RtlinkDaemonState::initialize(None, None);
    let res = rpc::handle_rpc_request(
        &mut state,
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "scope.set_channels",
            "params": {
                "channels": [" electrical_angle_rad ", "", "iq_a", "electrical_angle_rad", "rx_iq_a"]
            }
        }),
    );
    assert_eq!(res["result"]["ok"], true);
    assert_eq!(
        state.scope_preferred_channels,
        vec![
            "electrical_angle_rad".to_owned(),
            "iq_a".to_owned(),
            "rx_iq_a".to_owned()
        ]
    );
}

#[test]
fn single_matching_ethercat_adapter_is_auto_selected_without_manual_choice() {
    let mut state = RtlinkDaemonState::initialize(None, None);
    let single = vec![json!({
        "value": r"\Device\NPF_{SINGLE-NIC}",
        "label": "以太网 · Realtek 2.5GbE",
        "note": "已连接"
    })];
    HardwareOptions {
        probes: Vec::new(),
        network: single.clone(),
        canfd: Vec::new(),
        serial: Vec::new(),
    }
    .apply(&mut state);
    assert_eq!(state.ethercat_nic, r"\Device\NPF_{SINGLE-NIC}");

    let mut multi_state = RtlinkDaemonState::initialize(None, None);
    let multi = vec![
        json!({"value": "nic-a", "label": "NIC A", "note": "已连接"}),
        json!({"value": "nic-b", "label": "NIC B", "note": "未连接"}),
    ];
    HardwareOptions {
        probes: Vec::new(),
        network: multi,
        canfd: Vec::new(),
        serial: Vec::new(),
    }
    .apply(&mut multi_state);
    assert!(multi_state.ethercat_nic.is_empty());

    let mut switch_state = RtlinkDaemonState::initialize(None, None);
    switch_state.network_adapters = single;
    let res = rpc::handle_rpc_request(
        &mut switch_state,
        &json!({"method": "device.configure", "params": {"transport": "ethercat"}}),
    );
    assert!(res.get("error").is_none());
    assert_eq!(switch_state.transport, "ethercat");
    assert_eq!(switch_state.ethercat_nic, r"\Device\NPF_{SINGLE-NIC}");
}

#[test]
fn profile_sync_preserves_live_ethercat_session_and_ignores_foreign_background_builds() {
    let dir = tempfile::tempdir().unwrap();
    let main_dir = dir.path().join("projects/NEO_75H_LD");
    let foreign_dir = dir.path().join("target/verify-observer/NEO_75H_LD");
    fs::create_dir_all(&main_dir).unwrap();
    fs::create_dir_all(&foreign_dir).unwrap();

    let mut base_profile = DeviceProfile::load_from_path(&yita_rtlink_path()).unwrap();
    base_profile.name = "NEO_75H_LD".into();
    base_profile.base_dir = Some(main_dir.clone());
    base_profile.connection.transport = Some("jlink".into());
    base_profile.connection.supports_ethercat = true;

    let mut s = RtlinkDaemonState::initialize(None, None);
    s.apply_profile(base_profile.clone(), None);
    let res = rpc::handle_rpc_request(
        &mut s,
        &json!({"method": "device.configure", "params": {"transport": "ethercat"}}),
    );
    assert!(res.get("error").is_none());
    assert_eq!(s.transport, "ethercat");

    s.apply_profile(base_profile.clone(), None);
    assert_eq!(
        s.transport, "ethercat",
        "reloading an EtherCAT-capable profile must keep user-selected EtherCAT transport"
    );

    s.connected = true;
    s.ethercat_nic = "eth0".into();
    s.workflow_states.insert(
        "electrical_zero".into(),
        WorkflowPhase::Running {
            started: Instant::now(),
            progress_tenths: 50,
            feedback_seen: true,
            prior_error: 0,
        },
    );

    let mut foreign_profile = base_profile.clone();
    foreign_profile.base_dir = Some(foreign_dir.clone());
    let foreign_file = foreign_dir.join("YITA_100P.rtlink.json");
    fs::write(&foreign_file, serde_json::to_vec(&foreign_profile).unwrap()).unwrap();

    let res = rpc::handle_rpc_request(
        &mut s,
        &json!({
            "method": "device.load_description",
            "params": {"path": foreign_file.display().to_string(), "background": true}
        }),
    );
    assert!(res.get("error").is_none());
    assert_eq!(s.transport, "ethercat");
    assert_eq!(s.profile.base_dir.as_deref(), Some(main_dir.as_path()));
    assert!(matches!(
        s.workflow_states.get("electrical_zero"),
        Some(WorkflowPhase::Running { .. })
    ));

    let same_bg = rpc::handle_rpc_request(
        &mut s,
        &json!({
            "method": "device.load_description",
            "params": {"profile": base_profile, "background": true}
        }),
    );
    assert!(same_bg.get("error").is_none());
    assert_eq!(s.transport, "ethercat");
    assert!(matches!(
        s.workflow_states.get("electrical_zero"),
        Some(WorkflowPhase::Running { .. })
    ));

    s.connected = false;
    let mut jlink_only = base_profile;
    jlink_only.connection.supports_ethercat = false;
    s.apply_profile(jlink_only, None);
    assert_eq!(s.transport, "jlink");

    s.connected = true;
    s.jlink_speed_khz = 12_000;
    let mut reload_same = s.profile.clone();
    reload_same.connection.speed_khz = Some(4_000);
    s.apply_profile_with_symbols(reload_same.clone(), None, None);
    assert_eq!(s.jlink_speed_khz, 12_000);

    s.audio.mic_active = true;
    assert!(s.should_skip_background_profile(&reload_same, None));
    s.audio.mic_active = false;
    s.midi.live_note_on(60, 100);
    assert!(s.should_skip_background_profile(&reload_same, None));
    s.midi.live_all_off();
}

#[test]
fn ethercat_connect_fails_without_responding_slave_and_clears_stale_selection() {
    let dir = tempfile::tempdir().unwrap();
    let mut profile = DeviceProfile::load_from_path(&yita_rtlink_path()).unwrap();
    profile.base_dir = Some(dir.path().to_path_buf());
    profile.connection.supports_ethercat = true;

    let mut state = RtlinkDaemonState::initialize(None, None);
    state.apply_profile(profile, None);
    state.transport = "ethercat".into();
    state.ethercat_nic = "nonexistent-ethercat-nic-for-test".into();
    state.ethercat_slave = 1;
    state.scanned_slaves = vec![json!({"value": 1, "label": "#1 · Stale", "note": ""})];

    let res = rpc::handle_rpc_request(
        &mut state,
        &json!({"method": "device.connect", "params": {"deviceSn": "TEST-ECAT"}}),
    );
    assert!(res.get("error").is_none());
    assert_eq!(res["result"]["connected"], false);
    assert!(!state.connected);
    assert_eq!(res["result"]["notice"]["tone"], "warning");
    assert_eq!(res["result"]["notice"]["title"], "连接 EtherCAT 失败");
    assert!(state.scanned_slaves.is_empty());
    assert_eq!(state.ethercat_slave, 0);
    assert!(
        state
            .logs
            .iter()
            .any(|l| l.source == "connect" && l.message.contains("连接 EtherCAT 失败"))
    );
}

#[test]
fn fast_slider_rpc_updates_parameters_without_rebuilding_full_state() {
    let path = yita_rtlink_path();
    let mut state = RtlinkDaemonState::new(Some(&path), None);
    let _ = handle_rpc_request(
        &mut state,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "sound.demo", "params": {}}),
    );
    let before = state.build_full_state();
    let before_rev = before["fullRevision"].as_u64().unwrap();

    let sound_res = handle_rpc_request(
        &mut state,
        &json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "sound.set",
            "params": {"amplitudeA": 6.5, "volumePct": 82.0, "fast": true}
        }),
    );
    assert!(sound_res.get("error").is_none());
    let sound_body = &sound_res["result"];
    assert!(sound_body.get("sdoEntries").is_none());
    assert!(sound_body["sound"].get("notes").is_none());
    assert_eq!(sound_body["sound"]["amplitudeA"], 6.5);
    assert_eq!(sound_body["sound"]["volumePct"], 82.0);
    assert_eq!(sound_body["fullRevision"].as_u64(), Some(before_rev));

    let grav_res = handle_rpc_request(
        &mut state,
        &json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "gravity.set_params",
            "params": {"damping": 0.45, "fast": true}
        }),
    );
    assert!(grav_res.get("error").is_none());
    let grav_body = &grav_res["result"];
    assert!(grav_body.get("sdoEntries").is_none());
    assert_eq!(grav_body["gravity"]["damping"], 0.45);
    assert_eq!(grav_body["fullRevision"].as_u64(), Some(before_rev));
}

#[test]
fn persisted_settings_round_trip_across_restart_and_isolate_projects() {
    let dir = tempfile::tempdir().unwrap();
    let prefs_file = dir.path().join("rtlink_settings.json");
    let proj_a = dir.path().join("proj_a");
    let proj_b = dir.path().join("proj_b");
    fs::create_dir_all(&proj_a).unwrap();
    fs::create_dir_all(&proj_b).unwrap();
    let custom_elf = proj_a.join("custom.elf");
    let custom_fw = proj_a.join("custom.bin");
    fs::write(&custom_elf, b"elf").unwrap();
    fs::write(&custom_fw, b"bin").unwrap();

    let prof_a = json!({
        "schemaVersion": 1,
        "name": "PROJ_A",
        "baseDir": proj_a.display().to_string(),
        "connection": {
            "transport": "jlink",
            "device": "STM32H745II",
            "interface": "swd",
            "speedKhz": 4000,
            "supportsEthercat": true,
            "supportsCanfd": true
        },
        "pdo": { "mode": "dmr", "defaultHz": 1000.0 }
    });
    let prof_b = json!({
        "schemaVersion": 1,
        "name": "PROJ_B",
        "baseDir": proj_b.display().to_string(),
        "connection": {
            "transport": "jlink",
            "device": "STM32G474RE",
            "interface": "swd",
            "speedKhz": 4000,
            "supportsEthercat": false,
            "supportsCanfd": false
        },
        "pdo": { "mode": "dmr", "defaultHz": 1000.0 }
    });

    {
        let mut s = RtlinkDaemonState::initialize_with_prefs(None, None, Some(prefs_file.clone()));
        let _ = handle_rpc_request(
            &mut s,
            &json!({"jsonrpc": "2.0", "id": 1, "method": "device.load_description", "params": {"profile": prof_a}}),
        );
        let _ = handle_rpc_request(
            &mut s,
            &json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "device.configure",
                "params": {
                    "realtimeMode": "high_performance",
                    "jlinkProbe": "175070328",
                    "jlinkInterface": "jtag",
                    "jlinkMode": "hss",
                    "jlinkSpeedKhz": 12000,
                    "sampleHz": 2500.0,
                    "elfPath": custom_elf.display().to_string(),
                    "firmwareFile": custom_fw.display().to_string(),
                    "flashOptions": ["clear_calibration"],
                    "ethercatNic": "eth0",
                    "ethercatSlave": 2,
                    "ethercatPdoProfile": "compact",
                    "canfdAdapter": "zlg0",
                    "canfdNodeId": 7,
                    "canfdNominalBitrate": 500000,
                    "canfdDataBitrate": 2000000,
                    "canfdTermination": false,
                    "serialPort": "COM9",
                    "serialBaudRate": 921600,
                    "serialAddress": 5
                }
            }),
        );
        let _ = handle_rpc_request(
            &mut s,
            &json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "sound.set",
                "params": {
                    "torqueAxis": "q",
                    "amplitudeA": 5.0,
                    "rate": 1.25,
                    "transpose": 3,
                    "loop": true,
                    "bassDb": 4.0,
                    "midDb": -2.0,
                    "trebleDb": 3.0,
                    "effects": ["echo", "reverb"],
                    "voiceMode": "cartoon",
                    "drumMode": "pop",
                    "drumVolumePct": 90.0,
                    "velocityLink": "music_to_velocity",
                    "fast": true
                }
            }),
        );
        let _ = handle_rpc_request(
            &mut s,
            &json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "audio.mic_set",
                "params": { "gain": 1.5, "noiseGate": true, "source": "mic" }
            }),
        );
        let _ = handle_rpc_request(
            &mut s,
            &json!({
                "jsonrpc": "2.0",
                "id": 5,
                "method": "waveform.set",
                "params": {
                    "channel": "target",
                    "patch": { "shape": "square", "amplitude": 2.5, "frequencyHz": 3.0, "dutyPct": 35.0 }
                }
            }),
        );
        let _ = handle_rpc_request(
            &mut s,
            &json!({
                "jsonrpc": "2.0",
                "id": 6,
                "method": "gravity.set_params",
                "params": { "idMode": "swing", "swingDeg": 60.0, "damping": 0.4, "sinCoeff": 1.2, "cosCoeff": -0.3 }
            }),
        );
    }

    let mut restarted =
        RtlinkDaemonState::initialize_with_prefs(None, None, Some(prefs_file.clone()));
    let _ = handle_rpc_request(
        &mut restarted,
        &json!({"jsonrpc": "2.0", "id": 10, "method": "device.load_description", "params": {"profile": prof_a}}),
    );
    assert!(!restarted.connected);
    assert!(!restarted.waveform_running);
    assert!(!restarted.midi.playing);
    assert!(!restarted.audio.playing);
    assert!(!restarted.audio.mic_active);
    assert!(!restarted.gravity.running());
    assert_eq!(
        restarted.realtime_mode,
        realtime::RealtimeMode::HighPerformance
    );
    assert_eq!(restarted.jlink_probe, "175070328");
    assert_eq!(restarted.jlink_interface, "jtag");
    assert_eq!(restarted.jlink_mode, "hss");
    assert_eq!(restarted.jlink_speed_khz, 12000);
    assert!(restarted.jlink_speed_user_set);
    assert_eq!(restarted.configured_sample_hz, 2500.0);
    assert_eq!(restarted.elf_path, custom_elf.display().to_string());
    assert_eq!(restarted.firmware_file, custom_fw.display().to_string());
    assert!(!restarted.flash_overwrite_parameters);
    assert!(restarted.flash_clear_calibration);
    assert!(!restarted.flash_clear_logs);
    assert_eq!(restarted.ethercat_nic, "eth0");
    assert_eq!(restarted.ethercat_slave, 2);
    assert_eq!(restarted.ethercat_pdo_profile, "compact");
    assert_eq!(restarted.canfd_adapter, "zlg0");
    assert_eq!(restarted.canfd_node_id, 7);
    assert_eq!(restarted.canfd_nominal_bps, 500_000);
    assert_eq!(restarted.canfd_data_bps, 2_000_000);
    assert!(!restarted.canfd_termination);
    assert_eq!(restarted.serial_settings.port, "COM9");
    assert_eq!(restarted.serial_settings.baud_rate, 921_600);
    assert_eq!(restarted.serial_settings.address, 5);
    assert_eq!(restarted.midi.axis_mode, rt_shared::sound::SoundAxisMode::Q);
    assert_eq!(restarted.midi.amplitude_a, 5.0);
    assert_eq!(restarted.midi.rate, 1.25);
    assert_eq!(restarted.midi.transpose, 3);
    assert!(restarted.midi.loop_enabled);
    assert_eq!(restarted.midi.tone.bass_db, 4.0);
    assert_eq!(restarted.midi.tone.mid_db, -2.0);
    assert_eq!(restarted.midi.tone.treble_db, 3.0);
    assert_eq!(restarted.midi.tone.voice_pitch_st, 5);
    assert_eq!(restarted.midi.drum_mode, rt_shared::sound::DrumMode::Pop);
    assert!((restarted.midi.drum_volume - 0.9).abs() < 1e-6);
    assert_eq!(
        restarted.midi.velocity_link,
        rt_shared::sound::VelocityLinkMode::MusicToVelocity
    );
    assert!((restarted.audio.mic_gain - 1.5).abs() < 1e-4);
    assert!(restarted.audio.mic_noise_gate);
    assert_eq!(restarted.wave_target.shape, "square");
    assert_eq!(restarted.wave_target.amplitude, 2.5);
    assert_eq!(restarted.wave_target.frequency_hz, 3.0);
    assert_eq!(restarted.wave_target.duty_pct, 35.0);
    assert_eq!(
        restarted.gravity.mode,
        rt_shared::gravity::GravityIdMode::Swing
    );
    assert_eq!(restarted.gravity.swing_deg, 60.0);
    assert_eq!(restarted.gravity.damping, 0.4);
    assert_eq!(restarted.gravity.manual_sin, 1.2);
    assert_eq!(restarted.gravity.manual_cos, -0.3);

    let _ = handle_rpc_request(
        &mut restarted,
        &json!({"jsonrpc": "2.0", "id": 11, "method": "device.load_description", "params": {"profile": prof_b}}),
    );
    assert_eq!(
        restarted.realtime_mode,
        realtime::RealtimeMode::HighPerformance
    );
    assert_eq!(restarted.jlink_mode, "hss");
    assert!(!restarted.flash_overwrite_parameters);
    assert!(restarted.flash_clear_calibration);
    assert_eq!(restarted.midi.axis_mode, rt_shared::sound::SoundAxisMode::Q);
    assert_eq!(restarted.midi.tone.bass_db, 4.0);
    assert_eq!(restarted.jlink_device, "STM32G474RE");
    assert_eq!(restarted.jlink_interface, "swd");
    assert_eq!(restarted.jlink_speed_khz, 4000);
    assert_eq!(restarted.configured_sample_hz, 1000.0);
    assert_eq!(restarted.midi.amplitude_a, 1.0);
    assert_eq!(restarted.wave_target.shape, "sine");
    assert_eq!(restarted.gravity.swing_deg, 45.0);
}

#[test]
fn virtual_actuator_pp_mode_requires_setpoint_edge_and_tracks_multiple_targets() {
    let path = yita_rtlink_path();
    let shared = Arc::new(Mutex::new(RtlinkDaemonState::initialize(Some(&path), None)));
    let tick_shared = Arc::clone(&shared);
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let tick_stop = Arc::clone(&stop);
    let ticker = thread::spawn(move || {
        let mut live_jlink = None;
        let mut live_canfd = None;
        let mut live_ethercat = None;
        while !tick_stop.load(std::sync::atomic::Ordering::Relaxed) {
            if let Ok(mut g) = tick_shared.lock() {
                g.tick_hardware(&mut live_jlink, &mut live_canfd, &mut live_ethercat);
            }
            thread::sleep(Duration::from_millis(5));
        }
    });

    let call = |method: &str, params: Value| -> Value {
        let req = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
        sdo::dispatch(&shared, &req)
    };

    assert!(
        call(
            "device.configure",
            json!({"transport": "virtual", "sampleHz": 200.0}),
        )
        .get("error")
        .is_none()
    );
    assert!(
        call("device.connect", json!({"deviceSn": "VIRT-PP"}))
            .get("error")
            .is_none()
    );
    thread::sleep(Duration::from_millis(40));

    assert!(
        call("pdo.write", json!({"writes": {"rxpdo.mode": 1}}))
            .get("error")
            .is_none()
    );
    assert!(call("device.enable", json!({})).get("error").is_none());
    let mut enabled_pp = false;
    for _ in 0..40 {
        thread::sleep(Duration::from_millis(20));
        let st = call("device.query", json!({"view": "fast"}));
        if st["result"]["enabled"] == true && st["result"]["txpdoValues"]["feedback_mode"] == 1.0 {
            enabled_pp = true;
            break;
        }
    }
    assert!(enabled_pp, "virtual drive did not enable in PP mode");

    let start_pos = call("device.query", json!({"view": "fast"}))["result"]["txpdoValues"]
        ["output_position_rad"]
        .as_f64()
        .unwrap();

    assert!(
        call(
            "pdo.write",
            json!({"writes": {"rxpdo.target": start_pos + 0.8}})
        )
        .get("error")
        .is_none()
    );
    let mut moved_fwd = false;
    for _ in 0..80 {
        thread::sleep(Duration::from_millis(20));
        let pos = call("device.query", json!({"view": "fast"}))["result"]["txpdoValues"]
            ["output_position_rad"]
            .as_f64()
            .unwrap_or(0.0);
        if pos > start_pos + 0.45 {
            moved_fwd = true;
            break;
        }
    }
    assert!(moved_fwd, "PP mode failed to move to first target");

    assert!(
        call(
            "pdo.write",
            json!({"writes": {"rxpdo.target": start_pos - 0.6}})
        )
        .get("error")
        .is_none()
    );
    let mut moved_back = false;
    for _ in 0..100 {
        thread::sleep(Duration::from_millis(20));
        let pos = call("device.query", json!({"view": "fast"}))["result"]["txpdoValues"]
            ["output_position_rad"]
            .as_f64()
            .unwrap_or(0.0);
        if pos < start_pos - 0.2 {
            moved_back = true;
            break;
        }
    }
    assert!(moved_back, "PP mode failed to move to second target");

    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = ticker.join();
}
