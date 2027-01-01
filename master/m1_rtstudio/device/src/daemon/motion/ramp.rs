use super::*;

#[derive(Clone, Copy, Debug, Default)]
pub struct ManualRamp {
    pub running: bool,
    pub duration_s: f64,
    pub started: Option<Instant>,
    pub start_target: f64,
    pub goal_target: f64,
    pub start_vel_ff: f64,
    pub goal_vel_ff: f64,
    pub start_trq_ff: f64,
    pub goal_trq_ff: f64,
    pub start_id: f64,
    pub goal_id: f64,
}

impl ManualRamp {
    pub fn stop(&mut self) {
        self.running = false;
        self.started = None;
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn start(
        &mut self,
        duration_s: f64,
        started: Option<Instant>,
        start: (f64, f64, f64),
        goal: (f64, f64, f64),
    ) {
        self.start_with_id(duration_s, started, start, goal, 0.0, 0.0);
    }

    pub fn start_with_id(
        &mut self,
        duration_s: f64,
        started: Option<Instant>,
        start: (f64, f64, f64),
        goal: (f64, f64, f64),
        start_id: f64,
        goal_id: f64,
    ) {
        let dur = if duration_s.is_finite() {
            duration_s.clamp(0.0, 3600.0)
        } else {
            0.0
        };
        self.duration_s = dur;
        let moved = (goal.0 - start.0).abs() > 1e-9
            || (goal.1 - start.1).abs() > 1e-9
            || (goal.2 - start.2).abs() > 1e-9
            || (goal_id - start_id).abs() > 1e-9;
        if dur <= 1e-6 || !moved {
            self.stop();
            return;
        }
        self.start_target = start.0;
        self.start_vel_ff = start.1;
        self.start_trq_ff = start.2;
        self.start_id = start_id;
        self.goal_target = goal.0;
        self.goal_vel_ff = goal.1;
        self.goal_trq_ff = goal.2;
        self.goal_id = goal_id;
        self.started = started;
        self.running = true;
    }

    pub fn eval_id_at(&self, now: Instant) -> Option<f64> {
        if !self.running || self.duration_s <= 1e-6 {
            return None;
        }
        let Some(started) = self.started else {
            return Some(self.start_id);
        };
        let elapsed = now.saturating_duration_since(started).as_secs_f64();
        if elapsed >= self.duration_s {
            return Some(self.goal_id);
        }
        let u = (elapsed / self.duration_s).clamp(0.0, 1.0);
        Some(self.start_id + (self.goal_id - self.start_id) * u)
    }

    pub fn eval_at(
        &self,
        now: Instant,
        position_mode: bool,
        target_unit: &str,
    ) -> Option<(f64, f64, f64)> {
        if !self.running || self.duration_s <= 1e-6 {
            return None;
        }
        let Some(started) = self.started else {
            return Some((self.start_target, self.start_vel_ff, self.start_trq_ff));
        };
        let elapsed = now.saturating_duration_since(started).as_secs_f64();
        if elapsed >= self.duration_s {
            return Some((self.goal_target, self.goal_vel_ff, self.goal_trq_ff));
        }
        let u = (elapsed / self.duration_s).clamp(0.0, 1.0);
        let t = self.start_target + (self.goal_target - self.start_target) * u;
        let mut v = self.start_vel_ff + (self.goal_vel_ff - self.start_vel_ff) * u;
        let q = self.start_trq_ff + (self.goal_trq_ff - self.start_trq_ff) * u;
        if position_mode {
            let rate = (self.goal_target - self.start_target) / self.duration_s;
            let rate_rad_s = match target_unit {
                "rad" | "" => rate,
                "deg" | "°" => rate.to_radians(),
                "round" | "rev" | "圈" => rate * std::f64::consts::TAU,
                _ => 0.0,
            };
            v += rate_rad_s;
        }
        Some((t, v, q))
    }

    pub fn to_fast_json(&self, now: Instant) -> Value {
        let elapsed = if self.running {
            self.started.map_or(0.0, |s| {
                now.saturating_duration_since(s)
                    .as_secs_f64()
                    .min(self.duration_s)
            })
        } else {
            0.0
        };
        json!({
            "running": self.running,
            "durationS": self.duration_s,
            "elapsedS": elapsed
        })
    }
}

impl RtlinkDaemonState {
    pub(in crate::daemon) fn step_manual_ramp(&mut self, now: Instant) {
        if !self.manual_ramp.running {
            return;
        }
        let cur_sw = self.txpdo_values.get("statusword").copied().unwrap_or(0.0) as u16;
        if (cur_sw & 0x0004) != 0 && self.manual_ramp.started.is_none() {
            self.manual_ramp.started = Some(now);
        }
        if let Some(started) = self.manual_ramp.started
            && now.saturating_duration_since(started).as_secs_f64() >= self.manual_ramp.duration_s
        {
            self.manual_ramp.stop();
            if self.motion_mode() == 1
                && self.desired_controlword() == 15
                && self.is_drive_enabled()
            {
                self.pp_setpoint.request_trigger();
            }
            self.revision += 1;
        }
    }

    pub(in crate::daemon) fn stop_manual_ramp_hold(&mut self) -> Result<(), String> {
        if !self.connected {
            return Err("尚未连接设备".into());
        }
        if !self.manual_ramp.running {
            return Ok(());
        }
        let now = Instant::now();
        let (hold_t, hold_v, hold_q) =
            self.manual_ramp.eval_at(now, false, "").unwrap_or_else(|| {
                (
                    self.rxpdo_values
                        .get("target")
                        .and_then(as_f64)
                        .unwrap_or(0.0),
                    self.rxpdo_values
                        .get("velocity_ff")
                        .and_then(as_f64)
                        .unwrap_or(0.0),
                    self.rxpdo_values
                        .get("torque_ff")
                        .and_then(as_f64)
                        .unwrap_or(0.0),
                )
            });
        let hold_id = self.manual_ramp.eval_id_at(now).unwrap_or_else(|| {
            self.rxpdo_values
                .get("id_target")
                .and_then(as_f64)
                .unwrap_or(0.0)
        });
        self.manual_ramp.stop();
        let mut writes = serde_json::Map::new();
        writes.insert("rxpdo.target".into(), json!(hold_t));
        writes.insert("rxpdo.velocity_ff".into(), json!(hold_v));
        writes.insert("rxpdo.torque_ff".into(), json!(hold_q));
        writes.insert("rxpdo.id_target".into(), json!(hold_id));
        self.apply_declarative_writes(&writes);
        if self.motion_mode() == 1 && self.desired_controlword() == 15 && self.is_drive_enabled() {
            self.pp_setpoint.request_trigger();
        }
        self.flush_external_control_now();
        self.revision += 1;
        self.motion_reset_revision = self.revision;
        self.push_log("info", LogSource::Control, "已停止斜坡并保持当前指令");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp_fixture(mode: i64) -> RtlinkDaemonState {
        let mut state = RtlinkDaemonState::initialize(None, None);
        let mut profile = DeviceProfile::default();
        profile.panels.push(json!({"widgets":[{"bind":"rxpdo.mode","options":[
            {"value":8,"quantity":"position","unit":"rad","velocityFeedforward":true,"effortFeedforward":true},
            {"value":9,"quantity":"velocity","unit":"rad/s","velocityFeedforward":false,"effortFeedforward":true}
        ]}]}));
        state.apply_profile(profile, None);
        state.connected = true;
        state.rxpdo_values.insert("mode".into(), json!(mode));
        state.rxpdo_values.insert("controlword".into(), json!(15));
        state.rxpdo_values.insert("target".into(), json!(0.0));
        state.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
        state.rxpdo_values.insert("torque_ff".into(), json!(0.0));
        state.txpdo_values.insert("statusword".into(), 39.0);
        state.txpdo_values.insert("output_position_rad".into(), 0.0);
        state.txpdo_values.insert("valid_flags".into(), 239.0);
        state.observe_motion_feedback(Instant::now(), Some(1));
        state
    }

    #[test]
    fn position_ramp_interpolates_setpoint_and_injects_velocity_feedforward() {
        let mut s = ramp_fixture(8);
        crate::daemon::execute_state_action(
            &mut s,
            "pdo.write",
            &json!({
                "writes": { "rxpdo.target": 20.0, "rxpdo.velocity_ff": 0.0, "rxpdo.torque_ff": 4.0 },
                "rampDurationS": 10.0
            }),
        )
        .unwrap();
        assert!(s.manual_ramp.running);
        let t0 = Instant::now();
        s.manual_ramp.started = Some(t0);

        let (p_mid, v_mid, q_mid) = s
            .manual_ramp
            .eval_at(t0 + Duration::from_secs(5), true, "rad")
            .unwrap();
        assert!((p_mid - 10.0).abs() < 1e-6);
        assert!((v_mid - 2.0).abs() < 1e-6);
        assert!((q_mid - 2.0).abs() < 1e-6);

        s.step_manual_ramp(t0 + Duration::from_secs(10));
        assert!(!s.manual_ramp.running);
        assert_eq!(
            s.compute_effective_motion_commands(0x0027, 10.0),
            (20.0, 0.0, 4.0)
        );
    }

    #[test]
    fn mid_ramp_retarget_and_stop_hold_preserve_continuity() {
        let mut s = ramp_fixture(9);
        crate::daemon::execute_state_action(
            &mut s,
            "pdo.write",
            &json!({
                "writes": { "rxpdo.target": 100.0 },
                "rampDurationS": 10.0
            }),
        )
        .unwrap();
        let now = Instant::now();
        s.manual_ramp.started = Some(now - Duration::from_secs(4));

        crate::daemon::execute_state_action(&mut s, "pdo.stop_ramp", &json!({})).unwrap();
        assert!(!s.manual_ramp.running);
        let held = s.rxpdo_values["target"].as_f64().unwrap();
        assert!((held - 40.0).abs() < 0.5);
    }
}
