use super::*;

fn load_scope_profile(state: &mut RtscopeDaemonState) {
    let profile = json!({
        "name":"instrument",
        "axisGroups":{"flow":{"title":"Flow (L/s)"},"pressure":{"title":"Pressure (Pa)"}},
        "channels":[
            {"id":"supply","label":"Supply"},
            {"id":"ambient","label":"Ambient"},
            {"id":"rate","label":"Rate","unit":"rad/s","axisGroup":"flow","defaultVisible":true},
            {"id":"inlet","label":"Inlet","unit":"A","axisGroup":"pressure","defaultVisible":true},
            {"id":"outlet","label":"Outlet","axisGroup":"pressure","defaultVisible":true},
            {"id":"flags","label":"Flags","hidden":true}
        ],
        "presetTabs":[{"id":"live-test","kind":"live","title":"Test","openOnDemand":true,"channels":["rate","inlet"]}],
        "models":[{
            "id":"characteristic","tabTitle":"Curve","xLabel":"Flow","yLabel":"Pressure","xDomain":[-2.,2.,3.],
            "parameters":{
                "gain":{"paramKey":"series.gain","default":0.},
                "offset":{"paramKey":"series.offset","default":0.25}
            },
            "series":[
                {"id":"samples","label":"Observed","color":"#123456","style":"scatter","source":"measured_scatter"},
                {"id":"curve","label":"Model","color":"#654321","style":"line","expr":"gain * x + offset"}
            ]
        }]
    });
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("instrument.rtscope.json");
    fs::write(&path, profile.to_string()).unwrap();
    state.load_profile_from_path(&path).unwrap();
}

#[test]
fn scope_diagnostics_reports_sample_counts_and_channel_stats() {
    let mut state = RtscopeDaemonState::new(1000, 2.0);
    load_scope_profile(&mut state);
    state.ingest(0.0, &["rate".into(), "inlet".into()], &[-2.0, 1.0]);
    state.ingest(0.01, &["rate".into(), "inlet".into()], &[4.0, 3.0]);
    let res = state
        .execute("scope.read", &json!({"view": "diagnostics"}))
        .unwrap();
    assert_eq!(res["sampleSeq"], 2);
    assert_eq!(res["bufferedRows"], 2);
    assert_eq!(res["channelStats"]["rate"]["min"], -2.0);
    assert_eq!(res["channelStats"]["rate"]["max"], 4.0);
    assert_eq!(res["channelStats"]["rate"]["mean"], 1.0);
    assert_eq!(res["channelStats"]["inlet"]["last"], 3.0);
}

#[test]
fn falling_edge_and_summary_match_the_plotted_window() {
    let mut s = RtscopeDaemonState::new(1000, 1.);
    s.window_s = 1.;
    s.trigger_mode = "normal".into();
    s.trigger_edge = "falling".into();
    s.trigger_channel = "x".into();
    s.channels = vec!["x".into()];
    s.visible_channels = s.channels.clone();
    for row in [[1., 3.], [1.2, -1.], [1.9, 2.], [2., 900.]] {
        s.samples.push_raw_row(&row);
    }
    let frame = s.frame(false);
    assert!((frame["plot"]["triggerMarker"]["t"].as_f64().unwrap() - 1.15).abs() < 1e-10);
    assert_eq!(frame["sparklines"]["x"]["max"], 3.);
    assert_eq!(frame["statsRows"][0]["cells"][1], "2.0000");
    assert_eq!(s.frame(true)["statsRows"], frame["statsRows"]);
}

#[test]
fn full_ring_evicts_oldest_without_leaking_missing_channels_and_recovers_on_timestamp_reset() {
    let mut s = RtscopeDaemonState {
        max_points: 2,
        channels: vec!["a".into(), "b".into()],
        ..Default::default()
    };
    s.ingest_row(1., &[1, 2], [1., 2.]);
    s.ingest_row(2., &[1, 2], [3., 4.]);
    s.ingest_row(3., &[1], [5.]);
    assert_eq!(s.samples.len(), 2);
    assert_eq!(s.samples.front_time(), Some(2.0));
    assert!(s.samples.value_at(s.samples.len() - 1, 1).unwrap().is_nan());
    s.ingest_row(2.8, &[1], [9.]);
    s.ingest_row(f64::NAN, &[1], [9.]);
    assert_eq!(s.sample_seq, 3);

    let prev_clear = s.clear_seq;
    s.ingest_row(0.0, &[1, 2], [11., 22.]);
    assert_ne!(s.clear_seq, prev_clear);
    assert_eq!(s.samples.len(), 1);
    assert_eq!(s.samples.front_time(), Some(0.0));
    assert_eq!(s.samples.value_at(0, 0), Some(11.));
}

#[test]
fn estimated_rate_ignores_pause_gap_and_toggle_channel_rejects_unknown_names() {
    let mut s = RtscopeDaemonState::new(4000, 1.0);
    for i in 0..50 {
        s.ingest(i as f64 * 0.001, &["iq".into()], &[1.0]);
    }
    for i in 0..50 {
        s.ingest(30.0 + i as f64 * 0.001, &["iq".into()], &[1.0]);
    }
    let rate = s.estimated_rate_hz();
    assert!(
        (rate - 1000.0).abs() < 5.0,
        "unexpected rate after pause gap: {rate}"
    );

    s.toggle_channel_visibility("does_not_exist");
    assert_eq!(s.channels, ["iq"]);
}

#[test]
fn changing_project_does_not_mix_previous_channels_or_capture_state() {
    let mut s = RtscopeDaemonState::default();
    s.apply_profile_value(&json!({"name":"left","channels":[{"id":"a","label":"A"}]}))
        .unwrap();
    s.ingest(0., &["a".to_owned()], &[12.]);
    s.single_triggered_at = Some(0.);
    s.paused = true;
    s.next_cursor_is_b = true;
    let seq = s.clear_seq;
    s.apply_profile_value(&json!({"name":"right","channels":[{"id":"b","label":"B"}]}))
        .unwrap();
    assert!(s.samples.is_empty() && !s.paused && !s.next_cursor_is_b);
    assert!(s.single_triggered_at.is_none());
    assert_ne!(s.clear_seq, seq);
    assert_eq!(s.channels, ["b"]);
    assert_eq!(s.visible_channels, ["b"]);
}

#[test]
fn evaluates_rtscope_profile_models_via_safe_math_expr_and_emits_pure_frame() {
    let mut state = RtscopeDaemonState::new(5000, 2.0);
    load_scope_profile(&mut state);

    for i in 0..2000 {
        let t = (i as f64) * 0.001;
        state.ingest(
            t,
            &["rate".into(), "inlet".into()],
            &[(t * 4.0).sin() * 5.0, (t * 4.0).sin() * 0.3],
        );
    }
    state.open_tab("live-test".into(), None, None);
    assert_eq!(state.active_tab, "live-test");

    let params = BTreeMap::from([("series.gain".into(), 1.5)]);
    let scatter = vec![[-2.0, -2.7], [2.0, 3.2]];
    state
        .open_model("characteristic", None, true, &params, &scatter)
        .expect("evaluate expression");

    let frame = state.build_scope_frame();
    assert_eq!(frame["tool"], "rtscope");
    assert_eq!(frame["plot"]["tabId"], "characteristic");
    let series = frame["plot"]["series"].as_array().unwrap();
    assert_eq!(series.len(), 2);
    assert_eq!(series[0]["style"], "scatter");
    assert_eq!(series[1]["style"], "line");
    assert_eq!(series[0]["points"], json!(scatter));
    assert_eq!(
        series[1]["points"],
        json!([[-2., -2.75], [0., 0.25], [2., 3.25]])
    );
}

#[test]
fn dual_axis_and_profile_default_visibility_prevent_dc_offset_squashing() {
    let mut state = RtscopeDaemonState::new(4000, 2.0);
    load_scope_profile(&mut state);

    for i in 0..400 {
        let t = (i as f64) * 0.005;
        state.ingest(
            t,
            &[
                "supply".into(),
                "ambient".into(),
                "inlet".into(),
                "outlet".into(),
                "rate".into(),
                "flags".into(),
            ],
            &[
                48.0,
                34.2,
                (t * 6.0).sin() * 0.25,
                0.25,
                (t * 6.0).sin() * 5.0,
                567.0,
            ],
        );
    }

    let frame = state.build_scope_frame();
    let plot = &frame["plot"];
    let series = plot["series"].as_array().unwrap();
    assert_eq!(series.len(), 3);
    assert_eq!(series[0]["id"], "rate");
    assert_eq!(series[0]["yAxis"], "left");
    assert_eq!(series[1]["id"], "inlet");
    assert_eq!(series[1]["yAxis"], "right");
    assert_eq!(series[2]["id"], "outlet");
    assert_eq!(series[2]["yAxis"], "right");
    assert_eq!(plot["yLabel"], "Flow (L/s)");
    assert_eq!(plot["y2Label"], "Pressure (Pa)");

    let frame2 = state
        .apply_scope_action(&json!({"action": "toggle_channel", "channel": "supply"}))
        .unwrap();
    assert_eq!(frame2["plot"]["series"].as_array().unwrap().len(), 4);
}

#[test]
fn single_shot_trigger_and_dual_cursors_compute_exact_deltas_and_spaced_units() {
    let mut state = RtscopeDaemonState::new(4000, 1.0);
    load_scope_profile(&mut state);
    state.window_s = 1.0;
    state.trigger_channel = "inlet".into();
    state.trigger_level = 0.5;
    let _ = state
        .apply_scope_action(&json!({"action": "arm_single"}))
        .unwrap();
    assert!(state.single_armed);
    assert!(!state.paused);

    for i in 0..300 {
        let t = (i as f64) * 0.01;
        let sample = if t < 0.50 { 0.0 } else { 1.5 };
        state.ingest(t, &["inlet".into(), "rate".into()], &[sample, sample * 0.8]);
    }
    assert!(state.paused);
    assert!(!state.single_armed);
    assert!(state.single_triggered_at.is_some());

    let _ = state
        .apply_scope_action(&json!({"action": "place_cursor", "x": 0.40, "slot": "a"}))
        .unwrap();
    let frame = state
        .apply_scope_action(&json!({"action": "place_cursor", "x": 0.65, "slot": "b"}))
        .unwrap();
    let inlet_chip = frame["channelChips"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "inlet")
        .unwrap();
    assert_eq!(inlet_chip["liveText"], "1.500 A");

    let headline = frame["cursorSummary"]["headline"].as_str().unwrap();
    let details = frame["cursorSummary"]["details"].as_str().unwrap();
    assert!(headline.contains("A: 0.4000 s"), "headline={headline}");
    assert!(headline.contains("B: 0.6500 s"), "headline={headline}");
    assert!(details.contains("+1.200 rad/s"), "details={details}");

    let readout = &frame["plot"]["cursorReadout"];
    let dx = readout["dx"].as_f64().unwrap();
    let freq = readout["freqHz"].as_f64().unwrap();
    let dy = readout["deltas"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == "inlet")
        .and_then(|d| d["dy"].as_f64())
        .unwrap();
    assert!((dx - 0.25).abs() < 1e-6);
    assert!((freq - 4.0).abs() < 1e-6);
    assert!((dy - 1.5).abs() < 1e-6);
}

#[test]
fn delta_poll_reuses_channel_definitions_until_the_schema_changes() {
    let mut state = RtscopeDaemonState::new(4096, 1.0);
    let mut call = |action: &str, params: Value| state.execute(action, &params).unwrap();
    call(
        "scope.ingest",
        json!({
            "schemaVersion": 1,
            "channelVersion": 1,
            "seq": 1,
            "channels": [{"name": "a", "unit": "A"}, {"name": "b", "unit": "rad"}],
            "rows": [[0., 1., 2.], [1., 3., 4.]]
        }),
    );
    let first = call("scope.read", json!({"view": "samples"}));
    assert_eq!(first["seq"], 2);
    assert_eq!(first["channelVersion"], 1);
    assert_eq!(first["channelDefs"].as_array().unwrap().len(), 2);
    assert_eq!(first["channelDefs"][0]["unit"], "A");
    assert_eq!(first["channelDefs"][1]["unit"], "rad");
    assert_eq!(first["presetTabs"], json!([]));
    let known = json!({"view": "samples", "sinceSeq": 2, "knownRevision": first["uiRevision"]});
    let idle = call("scope.read", known.clone());
    assert!(idle.get("channels").is_none());
    assert!(idle.get("channelDefs").is_none());
    assert!(idle.get("presetTabs").is_none());
    assert_eq!(idle["rows"], json!([]));
    call(
        "scope.ingest",
        json!({
            "schemaVersion": 1,
            "channelVersion": 1,
            "seq": 2,
            "rows": [[2., 8., 9.]]
        }),
    );
    assert_eq!(
        call("scope.read", known.clone())["rows"],
        json!([[2., 8., 9.]])
    );
    call(
        "scope.ingest",
        json!({
            "schemaVersion": 1,
            "channelVersion": 2,
            "seq": 3,
            "channels": [{"name": "c", "unit": "N·m"}],
            "rows": [[3., 7.]]
        }),
    );
    let changed = call("scope.read", known);
    assert_eq!(changed["channels"], json!(["a", "b", "c"]));
    assert_eq!(changed["channelVersion"], 2);
    let restart = call(
        "scope.read",
        json!({"view": "samples", "sinceSeq": 900, "knownRevision": changed["uiRevision"]}),
    );
    assert_eq!(restart["reset"], true);
    assert_eq!(restart["channelDefs"], changed["channelDefs"]);
    call("scope.configure", json!({"action": "clear"}));
    let empty = call("scope.read", json!({"view": "samples"}));
    assert!(empty["clearSeq"] != first["clearSeq"]);
    assert_eq!(empty["rows"], json!([]));
    let bad_ver = state.execute(
        "scope.ingest",
        &json!({"schemaVersion": 99, "channels": ["a"], "rows": [[4., 1.]]}),
    );
    assert!(bad_ver.is_err());
}

#[test]
fn spectrum_uses_the_trigger_window_even_with_newer_samples() {
    let mut state = RtscopeDaemonState::new(4000, 1.);
    state.active_tab = "fft".into();
    state.channels = vec!["inlet".into()];
    state.visible_channels = state.channels.clone();
    state.trigger_mode = "single".into();
    state.single_triggered_at = Some(1.3);
    state.window_s = 1.;
    for i in 0..384 {
        state.samples.push_raw_row(&[
            i as f64 / 128.,
            if (128..=256).contains(&i) { -4. } else { 900. },
        ]);
    }
    let out = state
        .apply_scope_action(&json!({"action":"set_fft_points","value":256}))
        .unwrap();
    assert_eq!(out["fftPoints"], 256);
    assert_eq!(out["plot"]["binHz"], 0.5);
    let series = &out["plot"]["series"][0];
    assert_eq!(series["style"], "bar");
    assert_eq!(series["mean"], -4.);
    let pts = series["points"].as_array().unwrap();
    assert_eq!(pts[0][1], 4.);
    assert!(pts[1..].iter().all(|p| p[1] == 0.));
    assert!(
        state
            .apply_scope_action(&json!({"action":"set_fft_points","value":255}))
            .is_err()
    );
}

#[test]
fn invalid_channel_names_do_not_shift_columns_during_ingestion() {
    let mut s = RtscopeDaemonState::default();
    let response = s.execute(
        "scope.ingest",
        &json!({"channels": ["a", null, "b"], "t": 0., "values": [1., 2., 3.], "rows": [[0., 1., 2., 3.]]}),
    );
    assert!(response.is_err());
    assert!(s.channels.is_empty() && s.samples.is_empty());
    let response = s
        .execute(
            "scope.ingest",
            &json!({"channels": ["a", "b", "c"], "rows": [[0., 1., null, 3.]]}),
        )
        .unwrap();
    assert_eq!(response["seq"], 1);
    assert!(s.samples.value_at(0, 1).unwrap().is_nan());
    assert_eq!(s.samples.value_at(0, 2), Some(3.));
}

#[test]
fn background_profile_sync_ignores_foreign_project_and_live_capture() {
    let dir = tempfile::tempdir().unwrap();
    let main_path = dir.path().join("main.rtscope.json");
    let other_path = dir.path().join("other.rtscope.json");
    fs::write(
        &main_path,
        json!({"name": "main", "channels": [{"id": "a", "label": "A"}]}).to_string(),
    )
    .unwrap();
    fs::write(
        &other_path,
        json!({"name": "other", "channels": [{"id": "b", "label": "B"}]}).to_string(),
    )
    .unwrap();

    let mut s = RtscopeDaemonState::default();
    s.load_profile_from_path(&main_path).unwrap();
    s.ingest(0.1, &["a".to_owned()], &[3.5]);

    s.execute(
        "scope.configure",
        &json!({
            "background": true,
            "profile": {"name": "other", "channels": [{"id": "b", "label": "B"}]}
        }),
    )
    .unwrap();
    assert_eq!(s.profile.as_ref().unwrap().name, "main");
    assert_eq!(s.channels, ["a"]);
    assert_eq!(s.samples.len(), 1);

    s.execute(
        "scope.configure",
        &json!({"path": other_path.display().to_string(), "background": true}),
    )
    .unwrap();
    assert_eq!(s.profile.as_ref().unwrap().name, "main");
    assert_eq!(s.samples.len(), 1);
}

#[test]
fn configure_action_load_and_apply_profile_populates_channel_labels() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("neo.rtscope.json");
    let profile = json!({
        "name": "NEO_75H_LD",
        "channels": [
            {"id": "output_position_rad", "label": "输出轴位置", "unit": "rad", "color": "#8B5CF6"},
            {"id": "load_torque_nm", "label": "负载力矩", "unit": "N·m", "color": "#EF4444"},
            {"id": "iq_a", "label": "q 轴电流", "unit": "A", "color": "#0EA5E9"}
        ]
    });
    fs::write(&path, profile.to_string()).unwrap();

    let mut applied = RtscopeDaemonState::default();
    applied
        .execute(
            "scope.configure",
            &json!({"action": "apply_profile", "profile": profile}),
        )
        .unwrap();
    assert_eq!(
        applied.channel_meta("output_position_rad", 0).label,
        "输出轴位置"
    );
    assert_eq!(applied.channel_meta("load_torque_nm", 1).label, "负载力矩");
    assert_eq!(applied.channel_meta("iq_a", 2).label, "q 轴电流");

    let mut loaded = RtscopeDaemonState::default();
    loaded
        .execute(
            "scope.configure",
            &json!({"action": "load_profile", "path": path.display().to_string()}),
        )
        .unwrap();
    let delta = loaded
        .execute("scope.read", &json!({"view": "samples"}))
        .unwrap();
    let defs = delta["channelDefs"].as_array().unwrap();
    assert_eq!(defs[0]["label"], "输出轴位置");
    assert_eq!(defs[1]["label"], "负载力矩");
    assert_eq!(defs[2]["label"], "q 轴电流");
}

#[test]
fn tx_channels_default_to_solid_while_rx_and_host_commands_default_to_dashed() {
    let mut state = RtscopeDaemonState::default();
    state
        .apply_profile_value(&json!({
            "name": "legacy",
            "channels": [
                {"id": "em_torque_nm", "label": "Tx 电磁力矩", "group": "TxPDO · 输出轴", "dashed": true},
                {"id": "iq_a", "label": "Tx q 轴电流", "group": "TxPDO · 电流电压"},
                {"id": "rx_mode", "label": "Rx 控制模式", "hidden": true},
                {"id": "cmd_mode", "label": "下发控制模式", "hidden": true}
            ],
            "custom": {
                "channels": [
                    {"id": "custom_tx_override", "label": "Tx 自定义", "group": "TxPDO · 输出轴", "dashed": true}
                ]
            }
        }))
        .unwrap();

    assert!(!state.channel_meta("em_torque_nm", 0).dashed);
    assert!(!state.channel_meta("iq_a", 1).dashed);
    assert!(state.channel_meta("rx_mode", 2).dashed);
    assert!(state.channel_meta("cmd_mode", 3).dashed);
    assert!(state.channel_meta("custom_tx_override", 4).dashed);
    assert!(!state.channel_meta("joint_torque_raw", 5).dashed);
    assert!(state.channel_meta("rx_torque_nm", 6).dashed);
    assert!(state.channel_meta("cmd_torque_nm", 7).dashed);
    assert!(state.channel_meta("pd_kp", 8).dashed);
}

#[test]
fn server_shutdown_and_unlocked_csv_export_clean_up_shm_files() {
    use rt_shared::contracts::SampleChannelMeta;
    use rt_shared::shm::{ShmCommandClient, ShmSampleRingReader};
    use std::thread;
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let cmd_shm = dir.path().join("rtscope-daemon.shm");
    let csv_out = dir.path().join("exported.csv");
    let cmd_clone = cmd_shm.clone();
    let handle = thread::spawn(move || run_shm_daemon(cmd_clone, 2.0, false).unwrap());

    let mut client = None;
    for _ in 0..100 {
        if let Ok(c) = ShmCommandClient::open(&cmd_shm) {
            client = Some(c);
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    let client = client.expect("rtscope shm command server should start");
    let info = client
        .call_action("daemon.info", &Value::Null, Duration::from_secs(2))
        .unwrap();
    let samples_shm = PathBuf::from(info["shmSamplesPath"].as_str().unwrap());
    assert!(samples_shm.is_file());

    let meta = vec![SampleChannelMeta::named("iq_a", "A")];
    let ack = client
        .call_action(
            "scope.ingest",
            &json!({
                "schemaVersion": 1,
                "channelVersion": 1,
                "seq": 1,
                "channels": meta,
                "rowStride": 2,
                "rowsB64": rt_shared::f64_b64::encode_f64s(&[0.01, 1.25, 0.02, 2.50])
            }),
            Duration::from_secs(2),
        )
        .unwrap();
    assert_eq!(ack["seq"], 2);

    let mut ring_reader = ShmSampleRingReader::open(&samples_shm).unwrap();
    let snap = ring_reader.read_since(0, 64).unwrap();
    assert_eq!(snap.seq, 2);
    assert_eq!(snap.flat_rows, vec![0.01, 1.25, 0.02, 2.50]);
    drop(ring_reader);

    let exp_resp = client
        .call_action(
            "scope.configure",
            &json!({"action": "export_csv", "path": csv_out.display().to_string()}),
            Duration::from_secs(2),
        )
        .unwrap();
    assert_eq!(
        exp_resp["exportedPath"].as_str(),
        Some(csv_out.display().to_string().as_str())
    );
    assert!(csv_out.is_file());

    let stop_ack = client
        .call_action("server.shutdown", &Value::Null, Duration::from_secs(2))
        .unwrap();
    assert_eq!(stop_ack["ok"], true);
    drop(client);

    let res = handle.join().unwrap();
    assert_eq!(res["status"], "stopped");
    assert!(
        !cmd_shm.exists(),
        "command shm file should be removed on shutdown"
    );
    assert!(
        !samples_shm.exists(),
        "samples shm file should be removed on shutdown"
    );
}

#[test]
#[ignore = "timing harness, run with --ignored --nocapture"]
fn perf_scope_trigger() {
    let mut state = RtscopeDaemonState::new(200_000, 2.);
    state.channels.push("iq".into());
    for n in 0..100_000 {
        state
            .samples
            .push_raw_row(&[n as f64 / 20_000., (n % 200) as f64 - 100.]);
    }
    let start = std::time::Instant::now();
    for _ in 0..500 {
        let hit = std::hint::black_box(&state).find_recent_trigger_crossing("iq", 5.);
        assert_eq!(hit, Some(4.495));
    }
    eprintln!(
        "500 normal triggers over 100000 samples in {:?}",
        start.elapsed()
    );
}

#[test]
fn applying_external_phase_rms_profile_replaces_in_house_dq_current_channels() {
    let mut state = RtscopeDaemonState::default();
    state
        .execute(
            "scope.configure",
            &json!({
                "action": "apply_profile",
                "profile": {
                    "name": "NEO_80E",
                    "channels": [
                        {"id": "output_position_rad", "label": "Tx 输出轴位置", "unit": "rad"},
                        {"id": "id_a", "label": "Tx d 轴电流", "unit": "A"},
                        {"id": "iq_a", "label": "Tx q 轴电流", "unit": "A"},
                        {"id": "rx_id_a", "label": "Rx d 轴电流", "unit": "A", "dashed": true},
                        {"id": "rx_iq_a", "label": "Rx q 轴电流", "unit": "A", "dashed": true}
                    ]
                }
            }),
        )
        .unwrap();
    state.ingest(0.01, &["id_a".into(), "iq_a".into()], &[0.02, 1.5]);

    state
        .execute(
            "scope.configure",
            &json!({
                "action": "apply_profile",
                "profile": {
                    "name": "TCHL · TCHL_17 (TC600E)",
                    "channels": [
                        {"id": "output_position_rad", "label": "Tx 输出轴位置", "unit": "rad"},
                        {"id": "phase_current_rms_a", "label": "Tx 相电流有效值", "unit": "A"}
                    ]
                }
            }),
        )
        .unwrap();
    state.ingest(
        0.02,
        &["output_position_rad".into(), "phase_current_rms_a".into()],
        &[0.5, 2.7],
    );

    let delta = state
        .execute("scope.read", &json!({"view": "samples"}))
        .unwrap();
    let chs = delta["channels"].as_array().unwrap();
    assert_eq!(
        chs,
        &vec![json!("output_position_rad"), json!("phase_current_rms_a")]
    );
    let defs = delta["channelDefs"].as_array().unwrap();
    assert_eq!(defs[1]["id"], "phase_current_rms_a");
    assert_eq!(defs[1]["label"], "Tx 相电流有效值");
    assert!(!defs.iter().any(|d| d["id"] == "id_a" || d["id"] == "iq_a"));
}

#[test]
fn read_samples_delta_drains_large_backlog_sequentially_without_gaps() {
    let mut state = RtscopeDaemonState::new(100, 1.0);
    for i in 0..10 {
        state.ingest(
            f64::from(i) * 0.01,
            &["vel".into(), "trq".into()],
            &[f64::from(i), f64::from(i * 10)],
        );
    }
    let mut since = 0u64;
    let mut seen_clear = None;
    let mut known_rev = None;
    let mut collected_times = Vec::new();
    for _ in 0..6 {
        let d = state.read_samples_delta(since, seen_clear, known_rev, 3);
        assert!(!d.truncated);
        assert_eq!(d.row_stride, 3);
        for chunk in d.flat_rows.chunks_exact(3) {
            collected_times.push((chunk[0], chunk[1], chunk[2]));
        }
        since = d.seq;
        seen_clear = Some(d.clear_seq);
        known_rev = Some(d.ui_revision);
        if !d.has_more {
            break;
        }
    }
    assert_eq!(since, 10);
    assert_eq!(collected_times.len(), 10);
    for (i, &(t, v, q)) in collected_times.iter().enumerate() {
        assert!((t - f64::from(i as u32) * 0.01).abs() < 1e-12);
        assert!((v - f64::from(i as u32)).abs() < 1e-12);
        assert!((q - f64::from(i as u32 * 10)).abs() < 1e-12);
    }
}

#[test]
fn stream_channel_meta_overrides_generic_fallback_without_hardcoding_devices() {
    let mut state = RtscopeDaemonState::new(1024, 2.0);
    let meta = vec![rt_shared::contracts::SampleChannelMeta {
        name: "ext_rig_torque".into(),
        unit: "N·m".into(),
        label: Some("外设力矩".into()),
        group: Some("外置台架".into()),
        color: Some("#d97706".into()),
        axis_group: Some("torque".into()),
        dashed: Some(true),
    }];
    state
        .ingest_raw_rows(1, 1, Some(&meta), 2, &[0.01, 4.25])
        .unwrap();
    let resolved = state.channel_meta("ext_rig_torque", 0);
    assert_eq!(resolved.label, "外设力矩");
    assert_eq!(resolved.group, "外置台架");
    assert_eq!(resolved.unit, "N·m");
    assert_eq!(resolved.color, "#d97706");
    assert_eq!(resolved.axis_group, "torque");
    assert!(resolved.dashed);
}
