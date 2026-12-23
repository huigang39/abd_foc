use super::*;

fn fixture() -> RtlinkDaemonState {
    let mut s = RtlinkDaemonState::initialize(None, None);
    s.connected = true;
    s.rxpdo_values.insert("mode".into(), json!(9));
    s.stop_gravity();
    s.gravity.mode = rt_shared::gravity::GravityIdMode::Swing;
    s.gravity.swing_deg = 10.;
    s.gravity.ramp_velocity_rad_s = 0.1;
    s.gravity.hold_s = 0.5;
    for (key, val) in [
        ("statusword", 33.),
        ("fault_bits", 0.),
        ("valid_flags", 239.),
        ("feedback_mode", 9.),
        ("output_position_rad", 1.83),
        ("output_velocity_rad_s", 0.),
        ("load_torque_nm", 0.2),
        ("em_torque_nm", 0.3),
        ("iq_a", 0.4),
    ] {
        s.txpdo_values.insert(key.into(), val);
    }
    s
}

fn start(s: &mut RtlinkDaemonState) -> Instant {
    let t = Instant::now();
    s.observe_motion_feedback(t, Some(0));
    let reply = handle_rpc_request(s, &json!({"method": "gravity.start_id", "params": {}}));
    assert!(reply.get("error").is_none(), "{reply}");
    assert_eq!(s.rxpdo_values["target"], 1.83);
    s.txpdo_values.insert("statusword".into(), 39.);
    s.txpdo_values.insert("feedback_mode".into(), 8.);
    t
}

fn assert_stopped(s: &RtlinkDaemonState) {
    assert!(!s.gravity_running());
    assert!(s.gravity.pending_model.is_none());
    assert_eq!(s.rxpdo_values["controlword"], 6);
    assert_eq!(s.rxpdo_values["mode"], 9);
    for key in ["target", "velocity_ff", "torque_ff"] {
        assert_eq!(s.rxpdo_values[key], 0.0);
    }
}

#[test]
fn invalid_start_never_requests_enable_or_reuses_motor_angle() {
    let mut s = fixture();
    assert!(s.prepare_gravity_id(s.gravity.reference_rad).is_err());
    s.observe_motion_feedback(Instant::now(), None);
    s.gravity.reference_rad = Some(1.85);
    let res = handle_rpc_request(&mut s, &json!({"method":"gravity.start_id","params":{}}));
    assert!(
        res["error"]["message"]
            .as_str()
            .unwrap()
            .contains("偏离基准")
    );
    assert_stopped(&s);
    s.gravity.reference_rad = Some(1.831);
    s.observe_motion_feedback(Instant::now(), None);
    assert!(s.prepare_gravity_id(s.gravity.reference_rad).is_ok());
    s.txpdo_values.insert("valid_flags".into(), 235.);
    assert!(s.gravity_effort("N·m").is_err());
    s.txpdo_values.insert("valid_flags".into(), 237.);
    assert!(s.prepare_gravity_id(s.gravity.reference_rad).is_err());
    s.txpdo_values.insert("valid_flags".into(), 239.);
    s.txpdo_values.remove("output_velocity_rad_s");
    assert!(s.prepare_gravity_id(s.gravity.reference_rad).is_err());
    s.txpdo_values.insert("output_velocity_rad_s".into(), 0.);
    s.txpdo_values.remove("output_position_rad");
    s.txpdo_values.insert("motor_position_rad".into(), 1.83);
    assert!(s.prepare_gravity_id(s.gravity.reference_rad).is_err());
    assert_stopped(&s);
}

#[test]
fn preflight_checks_a_previous_reference_without_writing_or_enabling() {
    let mut s = fixture();
    s.gravity.reference_rad = Some(1.83);
    let before = s.rxpdo_values.clone();
    for (reference, ready) in [(1.805, false), (1.832, true)] {
        s.observe_motion_feedback(Instant::now(), None);
        let res = handle_rpc_request(
            &mut s,
            &json!({
                "method":"gravity.check_id", "params":{"referenceRad":reference}
            }),
        );
        assert_eq!(res["result"]["ready"], ready, "{res}");
        assert_eq!(s.rxpdo_values, before);
        assert_eq!(s.gravity.reference_rad, Some(1.83));
        assert_stopped(&s);
    }
}

#[test]
fn restoring_the_previous_reference_never_recenters_or_enables_the_drive() {
    let mut s = fixture();
    let restore = json!({"method":"gravity.set_params","params":{"referenceRad":1.805}});
    let result = handle_rpc_request(&mut s, &restore);
    assert!(result.get("error").is_none());
    assert_eq!(s.gravity.reference_rad, Some(1.805));
    s.observe_motion_feedback(Instant::now(), None);
    let res = handle_rpc_request(&mut s, &json!({"method":"gravity.check_id"}));
    assert_eq!(res["result"]["ready"], false);
    assert!(
        res["result"]["reason"]
            .as_str()
            .unwrap()
            .contains("偏离基准")
    );
    assert_stopped(&s);
    s.txpdo_values.insert("statusword".into(), 39.);
    assert!(handle_rpc_request(&mut s, &restore)["error"].is_object());
}

#[test]
fn feedback_generation_tracks_distinct_frames_and_resets_per_session() {
    let mut s = fixture();
    let t = Instant::now() - Duration::from_secs(1);
    assert_eq!(s.build_fast_state()["feedbackFresh"], false);
    s.observe_motion_feedback(t, Some(u32::MAX));
    s.observe_motion_feedback(Instant::now(), Some(u32::MAX));
    let stale = s.build_fast_state();
    assert_eq!(stale["feedbackFresh"], false);
    assert_eq!(stale["feedbackSequence"], 1);
    s.observe_motion_feedback(Instant::now(), Some(0));
    assert_eq!(s.build_fast_state()["feedbackSequence"], 2);
    s.observe_motion_feedback(Instant::now(), None);
    s.observe_motion_feedback(Instant::now(), None);
    assert_eq!(s.build_fast_state()["feedbackSequence"], 4);
    s.reset_motion_session();
    assert_eq!(s.build_fast_state()["feedbackSequence"], 0);
    assert_eq!(s.build_fast_state()["feedbackFresh"], false);
}

#[test]
fn only_new_feedback_advances_the_ramp_and_refreshes_the_watchdog() {
    let mut s = fixture();
    s.configured_sample_hz = 1000.;
    let t = start(&mut s);
    let at = |ms| t + Duration::from_millis(ms);
    for n in 1..=52 {
        s.observe_motion_feedback(at(n * 10), Some(n as u32));
    }
    let target = || s.rxpdo_values["target"].as_f64().unwrap();
    assert!((target() - 1.831).abs() < 1e-9);
    s.observe_motion_feedback(at(525), Some(52));
    s.observe_motion_feedback(at(529), Some(52));
    assert!((s.rxpdo_values["target"].as_f64().unwrap() - 1.831).abs() < 1e-9);
    s.observe_motion_feedback(at(532), Some(53));
    assert!((s.rxpdo_values["target"].as_f64().unwrap() - 1.8322).abs() < 1e-9);
    s.observe_motion_feedback(at(572), Some(53));
    s.check_gravity_timeout(at(583));
    assert_stopped(&s);
    s.observe_motion_feedback(at(590), Some(54));
    assert_stopped(&s);
}

#[test]
fn tracking_failure_and_drive_dropout_clear_outputs_without_rearming() {
    for (key, val) in [
        ("output_position_rad", 1.75),
        ("statusword", 33.),
        ("fault_bits", 16.),
        ("feedback_mode", 9.),
        ("valid_flags", 237.),
    ] {
        let mut s = fixture();
        let t = start(&mut s);
        s.observe_motion_feedback(t + Duration::from_millis(2), Some(1));
        assert!(s.gravity_running());
        s.txpdo_values.insert(key.into(), val);
        s.rxpdo_values.insert("velocity_ff".into(), json!(0.7));
        s.rxpdo_values.insert("torque_ff".into(), json!(0.9));
        s.observe_motion_feedback(t + Duration::from_millis(4), Some(2));
        assert_stopped(&s);
        s.observe_motion_feedback(t + Duration::from_millis(6), Some(3));
        assert_stopped(&s);
    }
}

#[test]
fn waiting_for_enable_has_a_deadline_and_can_be_cancelled() {
    for cancel in [true, false] {
        let mut s = fixture();
        let t = start(&mut s);
        s.txpdo_values.insert("statusword".into(), 33.);
        if cancel {
            handle_rpc_request(&mut s, &json!({"method":"device.enable","params":{}}));
        } else {
            for i in 1..=102 {
                s.observe_motion_feedback(t + Duration::from_millis(i * 10), None);
            }
        }
        assert_stopped(&s);
    }
}

#[test]
fn reject_concurrent_commands_but_honor_explicit_disable() {
    let mut s = fixture();
    start(&mut s);
    for (method, params) in [
        ("pdo.write", json!({"writes":{"rxpdo.target":1.0}})),
        ("waveform.toggle", json!({"running":true})),
        ("sound.toggle_play", json!({})),
        ("workflow.start", json!({"id":"electrical_zero"})),
        ("gravity.start_id", json!({})),
    ] {
        let reply = handle_rpc_request(&mut s, &json!({"method":method,"params":params}));
        assert!(reply["error"].is_object(), "{method}");
    }
    assert_eq!(s.rxpdo_values["target"], 1.83);
    let reply = handle_rpc_request(
        &mut s,
        &json!({
            "method":"pdo.write","params":{"writes":{"rxpdo.controlword":6}}
        }),
    );
    assert!(reply.get("error").is_none());
    assert_stopped(&s);
}

#[test]
fn compensation_stops_on_missing_position_or_gap() {
    for gap_ms in [2, 60] {
        let mut s = fixture();
        s.gravity.manual_sin = 2.;
        s.gravity.max_effort = 1.05;
        let t = Instant::now();
        s.observe_motion_feedback(t, Some(0));
        let res = handle_rpc_request(&mut s, &json!({"method":"gravity.toggle_comp","params":{}}));
        assert!(res.get("error").is_none(), "{res}");
        let mode = s.rxpdo_values["mode"].as_f64().unwrap();
        s.txpdo_values.insert("statusword".into(), 39.);
        s.txpdo_values.insert("feedback_mode".into(), mode);
        for i in 1..=26 {
            s.observe_motion_feedback(t + Duration::from_millis(10 * i), None);
        }
        assert_eq!(s.rxpdo_values["target"], 1.05);
        if gap_ms == 2 {
            s.txpdo_values.remove("output_position_rad");
        }
        s.observe_motion_feedback(t + Duration::from_millis(260 + gap_ms), None);
        assert_stopped(&s);
    }
}

#[test]
fn full_turn_starts_from_any_resting_angle_and_completes_model() {
    let mut s = fixture();
    s.gravity.mode = rt_shared::gravity::GravityIdMode::FullTurn;
    s.gravity.ramp_velocity_rad_s = 0.5;
    s.gravity.reference_rad = Some(0.1);
    let mut t = start(&mut s);
    let reject = handle_rpc_request(
        &mut s,
        &json!({"method": "gravity.set_params", "params": {"idMode": "swing"}}),
    );
    assert!(reject["error"].is_object());

    let true_g = 4.2_f64;
    let true_zero = 0.55_f64;
    let mut pos = 1.83_f64;
    let mut seq = 1u32;
    let mut completed = false;
    for _ in 0..2_500 {
        t += Duration::from_millis(10);
        let cmd = s.rxpdo_values["target"].as_f64().unwrap();
        let velocity = (cmd - pos) / 0.01;
        pos = cmd;
        let torque = true_g * (pos - true_zero).sin() + 0.6;
        s.txpdo_values.insert("output_position_rad".into(), pos);
        s.txpdo_values
            .insert("output_velocity_rad_s".into(), velocity);
        s.txpdo_values.insert("load_torque_nm".into(), torque);
        s.txpdo_values.insert("em_torque_nm".into(), torque);
        s.txpdo_values.insert("iq_a".into(), torque);
        s.observe_motion_feedback(t, Some(seq));
        seq += 1;
        if !s.gravity_running() {
            completed = true;
            break;
        }
    }
    assert!(completed, "full turn did not complete: {:?}", s.logs);
    let model = s
        .gravity
        .pending_model
        .unwrap_or_else(|| panic!("full turn should produce pending model: {:?}", s.logs));
    assert_eq!(model.sample_count, rt_shared::gravity::FULL_TURN_BINS);
    assert!((model.amplitude() - true_g).abs() < 0.01);

    s.txpdo_values.insert("statusword".into(), 33.);
    s.txpdo_values.insert("feedback_mode".into(), 9.);
    s.txpdo_values.insert("output_velocity_rad_s".into(), 0.);
    s.observe_motion_feedback(Instant::now(), Some(seq));
    let restart = handle_rpc_request(&mut s, &json!({"method": "gravity.start_id", "params": {}}));
    assert!(restart.get("error").is_none(), "{restart}");
    assert!(s.gravity.identifying());
}
