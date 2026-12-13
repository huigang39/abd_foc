use super::*;

fn load_yita_scope_profile(state: &mut RtscopeDaemonState) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let path = root.join("projects/YITA_100P/YITA_100P.rtscope.json");
    state
        .load_profile_from_path(&path)
        .expect("load YITA_100P.rtscope.json");
}

#[test]
fn evaluates_rtscope_profile_models_via_safe_math_expr_and_emits_pure_frame() {
    let mut state = RtscopeDaemonState::new(5000, 2.0);
    load_yita_scope_profile(&mut state);

    for i in 0..2000 {
        let t = (i as f64) * 0.001;
        state.ingest(
            t,
            &["output_speed_rad_s".into(), "iq_a".into()],
            &[(t * 4.0).sin() * 5.0, (t * 4.0).sin() * 0.3],
        );
    }
    state.open_tab("live-friction_id".into(), None, None);
    assert_eq!(state.active_tab, "live-friction_id");

    let mut params = BTreeMap::new();
    params.insert("cal.friction_coulomb_pos_a".into(), 0.22);
    params.insert("cal.friction_coulomb_neg_a".into(), -0.20);
    params.insert("cal.friction_viscous_a_per_rad_s".into(), 0.03);
    let scatter = vec![[-6.0, -0.39], [-2.0, -0.27], [2.0, 0.29], [6.0, 0.41]];
    state
        .open_model("model-friction_id", None, true, &params, &scatter)
        .expect("evaluate friction expr model");

    let frame = state.build_scope_frame();
    assert_eq!(frame["tool"], "rtscope");
    assert_eq!(frame["plot"]["tabId"], "model-friction_id");
    let series = frame["plot"]["series"].as_array().unwrap();
    assert_eq!(series.len(), 2);
    assert_eq!(series[0]["style"], "scatter");
    assert_eq!(series[1]["style"], "line");
}

#[test]
fn dual_axis_and_profile_default_visibility_prevent_dc_offset_squashing() {
    let mut state = RtscopeDaemonState::new(4000, 2.0);
    load_yita_scope_profile(&mut state);

    for i in 0..400 {
        let t = (i as f64) * 0.005;
        state.ingest(
            t,
            &[
                "bus_voltage_v".into(),
                "inverter_temp_c".into(),
                "iq_a".into(),
                "rx_iq_a".into(),
                "output_speed_rad_s".into(),
                "statusword".into(),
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
    assert_eq!(series[0]["id"], "output_speed_rad_s");
    assert_eq!(series[0]["yAxis"], "left");
    assert_eq!(series[1]["id"], "iq_a");
    assert_eq!(series[1]["yAxis"], "right");
    assert_eq!(series[2]["id"], "rx_iq_a");
    assert_eq!(series[2]["yAxis"], "right");
    assert_eq!(plot["yLabel"], "速度 (rad/s)");
    assert_eq!(plot["y2Label"], "电流 (A)");

    let frame2 = state
        .apply_scope_action(&json!({"action": "toggle_channel", "channel": "bus_voltage_v"}))
        .unwrap();
    assert_eq!(frame2["plot"]["series"].as_array().unwrap().len(), 4);
}

#[test]
fn single_shot_trigger_and_dual_cursors_compute_exact_deltas() {
    let mut state = RtscopeDaemonState::new(4000, 1.0);
    load_yita_scope_profile(&mut state);
    state.window_s = 1.0;
    state.trigger_channel = "iq_a".into();
    state.trigger_level = 0.5;
    let _ = state
        .apply_scope_action(&json!({"action": "arm_single"}))
        .unwrap();
    assert!(state.single_armed);
    assert!(!state.paused);

    for i in 0..300 {
        let t = (i as f64) * 0.01;
        let iq = if t < 0.50 { 0.0 } else { 1.2 };
        state.ingest(t, &["iq_a".into()], &[iq]);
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
    let readout = &frame["plot"]["cursorReadout"];
    let dx = readout["dx"].as_f64().unwrap();
    let freq = readout["freqHz"].as_f64().unwrap();
    let dy = readout["deltas"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == "iq_a")
        .and_then(|d| d["dy"].as_f64())
        .unwrap();
    assert!((dx - 0.25).abs() < 1e-6);
    assert!((freq - 4.0).abs() < 1e-6);
    assert!((dy - 1.2).abs() < 1e-6);
}

#[test]
fn delta_poll_reuses_channel_definitions_until_the_schema_changes() {
    let mut state = RtscopeDaemonState::new(4096, 1.0);
    let mut call = |method: &str, params: Value| {
        handle_rpc_request(&mut state, &json!({"method":method,"params":params}))["result"].take()
    };
    call(
        "scope.ingest_batch",
        json!({"channels":["a","b"],"rows":[[0.,1.,2.],[1.,3.,4.]]}),
    );
    let first = call("scope.poll_samples", json!({}));
    assert_eq!(first["seq"], 2);
    assert_eq!(first["channelDefs"].as_array().unwrap().len(), 2);
    let known = json!({"sinceSeq":2,"knownRevision":first["uiRevision"]});
    let idle = call("scope.poll_samples", known.clone());
    assert!(idle.get("channels").is_none());
    assert!(idle.get("channelDefs").is_none());
    assert_eq!(idle["rows"], json!([]));
    call(
        "scope.ingest_batch",
        json!({"channels":["b","a"],"rows":[[2.,9.,8.]]}),
    );
    assert_eq!(
        call("scope.poll_samples", known.clone())["rows"],
        json!([[2., 8., 9.]])
    );
    call(
        "scope.ingest_batch",
        json!({"channels":["c"],"rows":[[3.,7.]]}),
    );
    let changed = call("scope.poll_samples", known);
    assert_eq!(changed["channels"], json!(["a", "b", "c"]));
    let restart = call(
        "scope.poll_samples",
        json!({"sinceSeq":900,"knownRevision":changed["uiRevision"]}),
    );
    assert_eq!(restart["reset"], true);
    assert_eq!(restart["channelDefs"], changed["channelDefs"]);
    call("scope.clear", json!({}));
    let empty = call("scope.poll_samples", json!({}));
    assert!(empty["clearSeq"] != first["clearSeq"]);
    assert_eq!(empty["rows"], json!([]));
}

#[test]
fn spectrum_uses_the_trigger_window_even_with_newer_samples() {
    let mut state = RtscopeDaemonState::new(4000, 1.);
    state.active_tab = "fft".into();
    state.channels = vec!["iq_a".into()];
    state.visible_channels = state.channels.clone();
    state.trigger_mode = "single".into();
    state.single_triggered_at = Some(1.3);
    state.window_s = 1.;
    state.samples = (0..384)
        .map(|i| {
            vec![
                i as f64 / 128.,
                if (128..=256).contains(&i) { -4. } else { 900. },
            ]
        })
        .collect();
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
