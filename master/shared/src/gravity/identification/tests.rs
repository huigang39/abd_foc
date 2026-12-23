use super::*;

#[test]
fn frozen_feedback_is_rejected_before_the_second_hold() {
    for scale in [0.0, 0.0135] {
        let mut r = GravityIdRunner::new(1.83, 10., 0.1, 1.2);
        let mut cmd = r.center_rad;
        let mut rejected = false;
        for _ in 0..900 {
            let pos = r.center_rad + scale * (cmd - r.center_rad);
            match r.step(0.002, Some(pos), 0., Some(0.1)) {
                IdStepOutcome::Running(next) => {
                    assert!((next - pos).abs() <= MAX_FOLLOW_ERROR_RAD);
                    cmd = next;
                }
                IdStepOutcome::Failed(msg) => {
                    assert!(msg.contains("跟随不足") && msg.contains("第 2 点"));
                    rejected = true;
                    break;
                }
                IdStepOutcome::Completed(_) => panic!("stationary axis produced a model"),
            }
        }
        assert!(rejected);
        assert_eq!(r.holds.len(), 1);
        assert!(cmd - r.center_rad > SLOWDOWN_RAD);
        assert!(cmd - r.center_rad < MAX_LEAD_RAD + 0.001);
    }
}

#[test]
fn slow_axis_catches_up_in_both_directions_without_crossing_the_lead_limit() {
    let mut r = GravityIdRunner::new(0.7, 15., 0.1, 0.5);
    let mut cmd = r.center_rad;
    let mut pos = cmd;
    let mut slowed = [false; 2];
    for i in 0..20_000 {
        let dt = [0.001, 0.004, 0.002][i % 3];
        let delta = (cmd - pos).clamp(-0.035 * dt, 0.035 * dt);
        pos += delta;
        match r.step(
            dt,
            Some(pos),
            delta / dt,
            Some(3. * (pos - r.center_rad).sin()),
        ) {
            IdStepOutcome::Running(next) => {
                let lead = next - pos;
                assert!(lead.abs() <= MAX_LEAD_RAD + 1e-10);
                let slope = (next - cmd) / dt;
                assert!(slope.abs() <= 0.100001);
                if lead.abs() > SLOWDOWN_RAD && slope.abs() < 0.08 {
                    slowed[usize::from(lead < 0.)] = true;
                }
                cmd = next;
            }
            IdStepOutcome::Completed(m) => {
                assert_eq!(slowed, [true; 2]);
                assert_eq!(m.sample_count, 13);
                assert!((m.amplitude() - 3.).abs() < 1e-5);
                return;
            }
            IdStepOutcome::Failed(reason) => panic!("{reason}"),
        }
    }
    panic!("slow feedback never caught up");
}

#[test]
fn reverse_motion_still_trips_the_original_hard_guard() {
    let mut r = GravityIdRunner::new(0., 10., 0.1, 0.5);
    let result = r.step(0.002, Some(-0.0481), -0.2, Some(0.));
    assert!(matches!(result, IdStepOutcome::Failed(s) if s.contains("跟随偏差超限")));
    assert!(r.holds.is_empty());
}

#[test]
fn command_never_outruns_the_measured_position_on_a_long_frame() {
    let mut r = GravityIdRunner::new(0., 10., 1.5, 0.5);
    r.waypoint_index = 1;
    let IdStepOutcome::Running(cmd) = r.step(0.05, Some(0.), 0., Some(0.)) else {
        panic!("expected a bounded command")
    };
    assert_eq!(cmd, MAX_LEAD_RAD);
    assert!(matches!(r.step(0.01, Some(0.), 0., Some(0.)), IdStepOutcome::Running(p) if p == cmd));
}

#[test]
fn position_or_velocity_excursion_discards_partial_dwell_and_samples() {
    for (pos, velocity) in [(0.012, 0.), (0., -0.031)] {
        let mut r = GravityIdRunner::new(0., 10., 0.1, 0.5);
        for _ in 0..43 {
            r.step(0.01, Some(0.), 0., Some(99.));
        }
        r.step(0.01, Some(pos), velocity, Some(99.));
        assert_eq!(r.progress_pct(), 0);
        for _ in 0..50 {
            r.step(0.01, Some(0.), 0., Some(1.25));
        }
        assert!(r.holds.is_empty());
        r.step(0.01, Some(0.), 0., Some(1.25));
        assert_eq!(r.holds.len(), 1);
        assert!((r.holds[0].1 - 1.25).abs() < 1e-12);
    }
}

#[test]
fn repeated_settling_failures_have_a_deadline() {
    let mut r = GravityIdRunner::new(0., 10., 0.1, 0.5);
    for i in 0..260 {
        let velocity = if i % 40 == 0 { 0.04 } else { 0. };
        if let IdStepOutcome::Failed(msg) = r.step(0.01, Some(0.), velocity, Some(1.)) {
            assert!(msg.contains("稳定超时"));
            assert!(r.holds.is_empty());
            return;
        }
    }
    panic!("intermittent movement must not extend the deadline");
}

#[test]
fn jittered_feedback_preserves_ramp_velocity_and_recovers_all_holds() {
    let mut r = GravityIdRunner::new(1.83, 10., 0.1, 1.2);
    let mut pos = r.center_rad;
    let mut velocity = 0.;
    for tick in 0..15_000 {
        let dt = [0.001, 0.003, 0.002, 0.004][tick % 4];
        let effort = 2. * (pos - r.center_rad).sin() + 0.3;
        match r.step(dt, Some(pos), velocity, Some(effort)) {
            IdStepOutcome::Running(cmd) => {
                velocity = (cmd - pos) / dt;
                assert!(velocity.abs() < 0.100001);
                if r.waypoint_index() == 1 && (pos - r.center_rad).abs() < 0.04 && cmd != pos {
                    assert!((velocity.abs() - 0.1).abs() < 1e-9);
                }
                assert!((cmd - r.center_rad).abs() <= 10_f64.to_radians() + 1e-9);
                pos = cmd;
            }
            IdStepOutcome::Completed(m) => {
                assert_eq!(m.sample_count, 13);
                assert!((m.amplitude() - 2.).abs() < 1e-6);
                assert!((m.zero_angle_rad() - r.center_rad).abs() < 1e-6);
                return;
            }
            IdStepOutcome::Failed(msg) => panic!("{msg}"),
        }
    }
    panic!("normal tracking did not complete");
}

#[test]
fn full_turn_slow_sweep_recovers_model_with_bias_friction_and_harmonics() {
    let start = 1.42_f64;
    let v_cruise = 0.25_f64;
    let true_g = 5.2_f64;
    let true_zero = -0.83_f64;
    let mut r = GravityIdRunner::full_turn(start, v_cruise);
    assert_eq!(r.mode(), GravityIdMode::FullTurn);
    assert_eq!(r.total_waypoints(), FULL_TURN_BINS);

    let mut pos = start;
    let mut velocity = 0.0_f64;
    let mut max_velocity = 0.0_f64;
    for tick in 0..40_000 {
        let dt = [0.001, 0.003, 0.002, 0.004][tick % 4];
        let effort = true_g * (pos - true_zero).sin()
            + 0.85
            + 0.3 * velocity
            + 0.4 * (2.0 * pos + 0.5).sin();
        match r.step(dt, Some(pos), velocity, Some(effort)) {
            IdStepOutcome::Running(cmd) => {
                let next_velocity = (cmd - pos) / dt;
                assert!(next_velocity >= -1e-9);
                assert!(next_velocity <= v_cruise + 1e-6);
                max_velocity = max_velocity.max(next_velocity);
                velocity = next_velocity;
                pos = cmd;
            }
            IdStepOutcome::Completed(m) => {
                assert_eq!(m.sample_count, FULL_TURN_BINS);
                assert!((max_velocity - v_cruise).abs() < 1e-3);
                assert!(velocity.abs() <= STOP_VELOCITY_RAD_S);
                assert!((r.swept_deg() - 360.0).abs() < 0.5);
                assert!(
                    (m.amplitude() - true_g).abs() < 0.005,
                    "amp={}",
                    m.amplitude()
                );
                let angle_err = (m.zero_angle_rad() - true_zero + std::f64::consts::PI)
                    .rem_euclid(TAU)
                    - std::f64::consts::PI;
                assert!(angle_err.abs() < 1e-3, "angle_err={angle_err}");
                return;
            }
            IdStepOutcome::Failed(msg) => panic!("{msg}"),
        }
    }
    panic!("full-turn sweep did not complete");
}

#[test]
fn full_turn_frozen_feedback_is_rejected_and_bounded() {
    for scale in [0.0, 0.0135] {
        let mut r = GravityIdRunner::full_turn(0.5, 0.25);
        let mut cmd = r.center_rad;
        let mut rejected = false;
        for _ in 0..1_000 {
            let pos = r.center_rad + scale * (cmd - r.center_rad);
            match r.step(0.002, Some(pos), 0.0, Some(0.1)) {
                IdStepOutcome::Running(next) => {
                    assert!((next - pos).abs() <= MAX_LEAD_RAD + 1e-9);
                    cmd = next;
                }
                IdStepOutcome::Failed(msg) => {
                    assert!(msg.contains("跟随不足"), "{msg}");
                    rejected = true;
                    break;
                }
                IdStepOutcome::Completed(_) => panic!("stationary axis produced a model"),
            }
        }
        assert!(rejected);
        assert!(cmd - r.center_rad > SLOWDOWN_RAD);
        assert!(cmd - r.center_rad <= MAX_LEAD_RAD + 1e-9);
    }
}

#[test]
fn full_turn_slow_axis_throttles_and_recovers_model() {
    let mut r = GravityIdRunner::full_turn(0.7, 0.10);
    let mut cmd = r.center_rad;
    let mut pos = cmd;
    let mut slowed = false;
    for i in 0..120_000 {
        let dt = [0.002, 0.004, 0.003][i % 3];
        let delta = (cmd - pos).clamp(-0.035 * dt, 0.035 * dt);
        pos += delta;
        let velocity = delta / dt;
        match r.step(dt, Some(pos), velocity, Some(3.0 * (pos - 0.2).sin() + 0.4)) {
            IdStepOutcome::Running(next) => {
                let lead = next - pos;
                assert!(lead.abs() <= MAX_LEAD_RAD + 1e-10);
                let slope = (next - cmd) / dt;
                assert!(slope <= 0.100001);
                if lead > SLOWDOWN_RAD && slope < 0.08 {
                    slowed = true;
                }
                cmd = next;
            }
            IdStepOutcome::Completed(m) => {
                assert!(slowed);
                assert_eq!(m.sample_count, FULL_TURN_BINS);
                assert!((m.amplitude() - 3.0).abs() < 0.005);
                return;
            }
            IdStepOutcome::Failed(msg) => panic!("{msg}"),
        }
    }
    panic!("slow full-turn axis never completed");
}

#[test]
fn full_turn_reverse_motion_and_settle_timeout_fail_safely() {
    let mut r = GravityIdRunner::full_turn(0.0, 0.25);
    let res = r.step(0.002, Some(-0.0481), -0.2, Some(0.0));
    assert!(matches!(res, IdStepOutcome::Failed(s) if s.contains("跟随偏差超限")));

    let mut r2 = GravityIdRunner::full_turn(0.0, 1.5);
    let mut cmd = 0.0;
    let mut reached_stop = false;
    for _ in 0..5_000 {
        let dt = 0.01;
        let velocity = if reached_stop { 0.05 } else { 1.2 };
        match r2.step(dt, Some(cmd), velocity, Some(2.0 * cmd.sin())) {
            IdStepOutcome::Running(next) => {
                if (next - cmd).abs() < 1e-12 {
                    reached_stop = true;
                }
                cmd = next;
            }
            IdStepOutcome::Failed(msg) => {
                assert!(msg.contains("停稳超时"), "{msg}");
                return;
            }
            IdStepOutcome::Completed(_) => panic!("oscillating axis must not complete"),
        }
    }
    panic!("settle timeout did not trigger");
}
