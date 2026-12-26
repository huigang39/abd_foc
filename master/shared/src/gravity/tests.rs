use super::*;

#[test]
fn pendulum_uses_the_same_downward_zero_as_the_model_summary() {
    let mut g = GravityRuntime::default();
    assert!(g.to_json("A")["zeroAngleRad"].is_null());
    g.reference_rad = Some(0.75);
    g.manual_cos = -2.;
    let live = g.to_json("A");
    assert_eq!(live["zeroAngleRad"], std::f64::consts::FRAC_PI_2);
    g.pending_model = Some(GravityModel {
        sin_coeff: 3.,
        ..GravityModel::default()
    });
    let preview = g.to_json("A");
    assert_eq!(preview["zeroAngleRad"], 0.);
    assert_eq!(preview["referenceRad"], 0.75);
}

#[test]
fn recovers_arbitrary_pendulum_with_hysteresis_and_bias() {
    let true_g = 6.4_f64;
    let true_zero = 0.68_f64;
    let true_sin = true_g * true_zero.cos();
    let true_cos = -true_g * true_zero.sin();
    let bias = 0.28_f64;
    let coulomb = 0.35_f64;
    let center = 0.4_f64;
    let step = 0.25_f64;
    let seq = [0, 1, 2, 3, 2, 1, 0, -1, -2, -3, -2, -1, 0];
    let mut holds = Vec::new();
    let mut prev = 0i32;
    for &k in &seq {
        let angle = center + f64::from(k) * step;
        let dir = if k > prev {
            1.0
        } else if k < prev {
            -1.0
        } else {
            0.0
        };
        let effort = true_sin * angle.sin() + true_cos * angle.cos() + bias + dir * coulomb;
        holds.push((angle, effort, dir));
        prev = k;
    }
    let model = fit_single_pendulum(&holds).expect("fit succeeded");
    assert!((model.sin_coeff - true_sin).abs() < 1e-6);
    assert!((model.cos_coeff - true_cos).abs() < 1e-6);
    assert!((model.amplitude() - true_g).abs() < 1e-6);
    assert!((model.zero_angle_rad() - true_zero).abs() < 1e-6);
    assert!(model.fit_rms < 1e-6);
}

#[test]
fn active_compensation_reports_the_active_model_until_stopped() {
    let mut runtime = GravityRuntime::default();
    runtime.manual_sin = 2.;
    runtime.pending_model = Some(GravityModel {
        cos_coeff: 4.,
        ..GravityModel::default()
    });
    runtime.start_compensation(0.);
    let snapshot = runtime.to_json("N·m");
    assert_eq!(snapshot["phase"], "compensating");
    assert_eq!(snapshot["amplitude"], 2.);
    let GravityStep::Command { target, .. } = runtime.step(0.02, 0.5, 0., None).unwrap() else {
        panic!("expected compensation output");
    };
    assert!(target > 0. && target <= runtime.max_effort);
    runtime.stop();
    assert!(!runtime.running());
    let stopped = runtime.to_json("N·m");
    assert_eq!(stopped["currentEffort"], 0.);
    assert_eq!(stopped["phase"], "pending_confirm");
    assert_eq!(stopped["amplitude"], 4.);
}

#[test]
fn identification_and_compensation_leave_no_target_on_stop() {
    let mut runtime = GravityRuntime::default();
    let runner = runtime.prepare(None, 0.3).unwrap();
    runtime.start_identification(runner);
    assert!(runtime.identifying() && !runtime.compensating());
    runtime.stop();
    assert!(!runtime.running());
    assert_eq!(runtime.to_json("A")["phase"], "idle");
    runtime.manual_sin = 1.;
    runtime.start_compensation(0.);
    assert!(!runtime.identifying() && runtime.compensating());
    assert!(runtime.step(0.01, f64::NAN, 0., None).is_err());
    runtime.stop();
    assert!(!runtime.running());
}

#[test]
fn runtime_defaults_to_full_turn_and_switches_modes() {
    let mut runtime = GravityRuntime::default();
    assert_eq!(runtime.mode, GravityIdMode::FullTurn);
    let snap = runtime.to_json("N·m");
    assert_eq!(snap["idMode"], "full_turn");
    assert_eq!(snap["totalWaypoints"], FULL_TURN_BINS);
    assert_eq!(snap["sweptDeg"], 0.0);

    runtime.set_params(&serde_json::json!({"idMode": "swing", "rampVelocityRadS": 0.4}));
    assert_eq!(runtime.mode, GravityIdMode::Swing);
    assert_eq!(runtime.ramp_velocity_rad_s, 0.4);
    let swing_snap = runtime.to_json("N·m");
    assert_eq!(swing_snap["idMode"], "swing");
    assert_eq!(swing_snap["totalWaypoints"], 13);

    runtime.set_params(&serde_json::json!({"idMode": "full_turn"}));
    assert_eq!(runtime.mode, GravityIdMode::FullTurn);
}
