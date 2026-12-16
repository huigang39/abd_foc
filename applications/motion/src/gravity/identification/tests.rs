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
fn position_or_speed_excursion_discards_partial_dwell_and_samples() {
    for (pos, speed) in [(0.012, 0.), (0., -0.031)] {
        let mut r = GravityIdRunner::new(0., 10., 0.1, 0.5);
        for _ in 0..43 {
            r.step(0.01, Some(0.), 0., Some(99.));
        }
        r.step(0.01, Some(pos), speed, Some(99.));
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
        let speed = if i % 40 == 0 { 0.04 } else { 0. };
        if let IdStepOutcome::Failed(msg) = r.step(0.01, Some(0.), speed, Some(1.)) {
            assert!(msg.contains("稳定超时"));
            assert!(r.holds.is_empty());
            return;
        }
    }
    panic!("intermittent movement must not extend the deadline");
}

#[test]
fn jittered_feedback_preserves_ramp_speed_and_recovers_all_holds() {
    let mut r = GravityIdRunner::new(1.83, 10., 0.1, 1.2);
    let mut pos = r.center_rad;
    let mut speed = 0.;
    for tick in 0..15_000 {
        let dt = [0.001, 0.003, 0.002, 0.004][tick % 4];
        let effort = 2. * (pos - r.center_rad).sin() + 0.3;
        match r.step(dt, Some(pos), speed, Some(effort)) {
            IdStepOutcome::Running(cmd) => {
                speed = (cmd - pos) / dt;
                assert!(speed.abs() < 0.100001);
                if r.waypoint_index() == 1 && (pos - r.center_rad).abs() < 0.04 && cmd != pos {
                    assert!((speed.abs() - 0.1).abs() < 1e-9);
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
