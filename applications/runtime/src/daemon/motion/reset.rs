use super::*;

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Debug)]
pub(in crate::daemon) enum PositionEdge {
    #[default]
    Idle,
    Lower,
    Raise,
}

impl RtlinkDaemonState {
    pub(in crate::daemon) fn neutral_target(&self, mode: i64) -> Result<f64, String> {
        if !self.active_motion_catalog().position_target(mode) {
            return Ok(0.);
        }
        if !self.connected || !self.fresh_feedback(Instant::now()) {
            return Err("当前位置反馈缺失或已超时, 未修改目标".into());
        }
        let tx = &self.txpdo_values;
        if self.feedback_calibrating() {
            return Err("输出轴位置反馈无效, 未修改目标".into());
        }
        if tx
            .get("valid_flags")
            .is_some_and(|v| !v.is_finite() || *v as u32 & 2 == 0)
        {
            if self.sensorless_active() {
                return Ok(0.);
            }
            return Err("输出轴位置反馈无效, 未修改目标".into());
        }
        let position = tx
            .get("output_position_rad")
            .copied()
            .ok_or("未读取到输出轴位置, 未修改目标")?;
        let target = match self.active_motion_catalog().target(mode).0 {
            "rad" | "" => position,
            "deg" => position.to_degrees(),
            _ => return Err("位置目标与输出轴反馈单位不匹配, 未修改目标".into()),
        };
        if !(target as f32).is_finite() {
            return Err("输出轴位置数值无效, 未修改目标".into());
        }
        Ok(target)
    }

    pub(in crate::daemon) fn reset_target(&mut self, params: &Value) -> Result<(), String> {
        if !self.connected {
            return Err("尚未连接关节设备".into());
        }
        if params["deviceSessionId"] != json!(self.device_session.as_ref().map(|s| s.id))
            || as_f64(&params["expectedMode"]) != Some(self.motion_mode() as f64)
        {
            return Err("设备或模式已切换, 未修改目标".into());
        }
        if self.gravity_running()
            || self.feedback_calibrating()
            || self
                .workflow_states
                .values()
                .any(|w| matches!(w, WorkflowPhase::Running { .. }))
        {
            return Err("请先停止正在执行的控制或校准流程".into());
        }
        if self.midi.speed_link == actuator_motion::midi::SpeedLinkMode::MusicToSpeed {
            self.midi
                .set_speed_link(actuator_motion::midi::SpeedLinkMode::Off);
        }
        let mode = if params["mode"].is_null() {
            self.motion_mode()
        } else {
            let requested = as_f64(&params["mode"])
                .filter(|m| m.fract() == 0. && (-128.0..=127.0).contains(m))
                .ok_or("控制模式无效")?;
            if !self
                .active_motion_catalog()
                .options
                .iter()
                .any(|m| as_f64(&m["value"]) == Some(requested))
            {
                return Err("设备不支持该控制模式".into());
            }
            let next_mode = requested as i64;
            if let Some(tchl) = &self.tchl_active {
                let cur_mit = tchl.mit_mapped || self.motion_mode() == -6;
                let next_mit = next_mode == -6;
                if cur_mit != next_mit && self.disable_available() {
                    return Err("切换 MIT 模式需要重映射 EtherCAT PDO, 请先失能后再切换".into());
                }
            }
            next_mode
        };
        let target = self.neutral_target(mode)?;
        let position = self.active_motion_catalog().position_target(mode);
        self.apply_neutral_target(mode, target, !params["mode"].is_null());
        self.revision += 1;
        self.motion_reset_revision = self.revision;
        if position {
            let unit = self.active_motion_catalog().target(mode).0;
            self.push_log(
                "info",
                "control",
                format!("目标设为当前位置 {target:.6} {unit}, 速度和力矩前馈已清零"),
            );
        } else {
            self.push_log("info", "control", "目标与前馈已归零");
        }
        Ok(())
    }

    pub(in crate::daemon) fn apply_neutral_target(
        &mut self,
        mode: i64,
        target: f64,
        set_mode: bool,
    ) {
        let mut writes = serde_json::Map::new();
        if set_mode {
            writes.insert("rxpdo.mode".into(), json!(mode));
        }
        writes.insert("rxpdo.target".into(), json!(target));
        writes.insert("rxpdo.velocity_ff".into(), json!(0.));
        writes.insert("rxpdo.torque_ff".into(), json!(0.));
        let mut edge = PositionEdge::Idle;
        if mode == 1 && self.active_motion_catalog().position_target(mode) {
            let word = self
                .rxpdo_values
                .get("controlword")
                .and_then(as_f64)
                .unwrap_or(6.) as u16;
            let absolute = word & !0x70;
            if word != absolute {
                writes.insert("rxpdo.controlword".into(), json!(absolute));
            }
            if absolute == 15 && self.is_drive_enabled() {
                let last = self
                    .rxpdo_actual_values
                    .get("rx_controlword")
                    .copied()
                    .unwrap_or(0.) as u16;
                edge = if (last | word) & 0x10 != 0 {
                    PositionEdge::Lower
                } else {
                    PositionEdge::Raise
                };
            }
        }
        self.waveform_running = false;
        self.excitation_shape = "none".into();
        self.apply_declarative_writes(&writes);
        if set_mode {
            self.reconcile_sensorless(true);
        }
        self.pp_hold = edge;
    }

    pub(in crate::daemon) fn pp_controlword(&self, word: u16, status: u16) -> u16 {
        if self.pp_hold == PositionEdge::Raise
            && self.motion_mode() == 1
            && word == 15
            && status & 0x006f == 0x27
        {
            word | 0x30
        } else {
            word
        }
    }

    pub(in crate::daemon) fn pp_sent(&mut self, word: u16) {
        self.pp_hold = match (
            self.pp_hold,
            word & !motion::sensorless::SENSORLESS_CONTROLWORD,
        ) {
            (PositionEdge::Lower, 15) => PositionEdge::Raise,
            _ => PositionEdge::Idle,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(mode: i64) -> RtlinkDaemonState {
        let mut state = RtlinkDaemonState::initialize(None, None);
        let mut profile = DeviceProfile::default();
        profile
            .panels
            .push(json!({"widgets":[{"bind":"rxpdo.mode","options":[
                {"value":1,"quantity":"position","unit":"rad"},
                {"value":8,"quantity":"position","unit":"rad"},
                {"value":-128,"quantity":"position","unit":"rad"},
                {"value":9,"quantity":"velocity","unit":"rad/s"},
                {"value":72,"quantity":"position","unit":"deg"},
                {"value":73,"quantity":"position","unit":"mm"}
            ]}]}));
        state.apply_profile(profile, None);
        state.connected = true;
        state.rxpdo_values = [
            ("mode", json!(mode)),
            ("target", json!(2.5)),
            ("velocity_ff", json!(1.2)),
            ("torque_ff", json!(-1.)),
            ("controlword", json!(15)),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();
        state
            .txpdo_values
            .insert("output_position_rad".into(), -260.098);
        state.txpdo_values.insert("motor_position_rad".into(), 2.98);
        state.txpdo_values.insert("statusword".into(), 39.);
        state.txpdo_values.insert("valid_flags".into(), 239.);
        state
    }

    #[test]
    fn position_reset_latches_latest_multiturn_feedback_and_cancels_excitation() {
        for mode in [1, 8, -128, 72] {
            let mut s = fixture(mode);
            s.waveform_running = true;
            s.excitation_shape = "sine".into();
            s.step_gravity(Instant::now(), Some(1));
            let result = handle_rpc_request(
                &mut s,
                &json!({
                    "method":"control.zero","params":{"expectedMode":mode}
                }),
            );
            assert!(result["error"].is_null(), "{result}");
            let expected = if mode == 72 {
                (-260.098_f64).to_degrees()
            } else {
                -260.098
            };
            assert_eq!(result["result"]["rxpdoValues"]["target"], expected);
            assert_eq!(result["result"]["motionResetRevision"], s.revision);
            assert!(!s.waveform_running);
            s.txpdo_values.insert("output_position_rad".into(), 1.25);
            assert_eq!(
                s.compute_effective_motion_commands(39, 0.2),
                (expected, 0., 0.)
            );
            assert_eq!(s.rxpdo_values["controlword"], 15);
        }
    }

    #[test]
    fn position_mode_change_is_atomic_and_never_falls_back_to_zero() {
        let mut s = fixture(9);
        let change = json!({"expectedMode":9,"mode":8});
        let original = s.rxpdo_values.clone();
        s.step_gravity(Instant::now() - Duration::from_secs(1), None);
        assert!(s.reset_target(&change).is_err());
        s.step_gravity(Instant::now(), None);
        assert!(s.reset_target(&json!({"expectedMode":8})).is_err());
        assert!(
            s.reset_target(&json!({"expectedMode":9,"deviceSessionId":1}))
                .is_err()
        );
        assert!(
            s.reset_target(&json!({"expectedMode":9,"mode":73}))
                .is_err()
        );
        s.txpdo_values.insert("valid_flags".into(), 237.);
        assert!(s.reset_target(&change).is_err());
        s.txpdo_values.insert("valid_flags".into(), 239.);
        s.txpdo_values
            .insert("output_position_rad".into(), f64::NAN);
        assert!(s.reset_target(&change).is_err());
        s.txpdo_values.remove("output_position_rad");
        assert!(s.reset_target(&change).is_err());
        assert_eq!(s.rxpdo_values, original);
        s.txpdo_values.insert("output_position_rad".into(), 136.75);
        s.reset_target(&change).unwrap();
        assert_eq!(s.motion_mode(), 8);
        assert_eq!(s.rxpdo_values["target"], 136.75);
        s.reset_target(&json!({"expectedMode":8,"mode":9})).unwrap();
        assert_eq!(s.compute_effective_motion_commands(39, 1.), (0., 0., 0.));
    }

    #[test]
    fn non_position_targets_are_zero_without_pose_and_explicit_zero_is_still_valid() {
        for mode in [3, 4, 9, 10] {
            let mut s = fixture(mode);
            s.txpdo_values.remove("output_position_rad");
            s.reset_target(&json!({"expectedMode":mode})).unwrap();
            for key in ["target", "velocity_ff", "torque_ff"] {
                assert_eq!(s.rxpdo_values[key], 0.);
            }
        }
        let mut s = fixture(8);
        let response = handle_rpc_request(
            &mut s,
            &json!({"method":"control.write",
            "params":{"writes":{"rxpdo.target":0.0}}}),
        );
        assert!(response["error"].is_null());
        assert_eq!(s.rxpdo_values["target"], 0.);
    }

    #[test]
    fn pp_hold_sets_immediate_absolute_edge_and_never_queues_enable() {
        let mut s = fixture(1);
        s.rxpdo_values.insert("controlword".into(), json!(0x5f));
        s.step_gravity(Instant::now(), None);
        s.reset_target(&json!({"expectedMode":1})).unwrap();
        assert_eq!(s.rxpdo_values["controlword"], 15);
        assert_eq!(s.pp_controlword(15, 39), 15);
        s.pp_sent(15);
        assert_eq!(s.pp_controlword(15, 39), 0x3f);
        assert_eq!(s.pp_controlword(6, 39), 6);
        assert_eq!(s.pp_controlword(15, 33), 15);
        s.pp_sent(0x3f);
        assert_eq!(s.pp_controlword(15, 39), 15);
        assert!(s.pending_ctrl_pulses.is_empty());
        s.reset_target(&json!({"expectedMode":1})).unwrap();
        s.apply_declarative_writes(json!({"rxpdo.controlword":6}).as_object().unwrap());
        assert_eq!(s.pp_hold, PositionEdge::Idle);
    }

    #[test]
    fn stop_and_reenable_capture_separate_positions_and_disable_survives_lost_pose() {
        let mut s = fixture(8);
        s.waveform_running = true;
        s.step_gravity(Instant::now(), None);
        let stop = json!({"method":"waveform.toggle","params":{"running":false}});
        assert!(handle_rpc_request(&mut s, &stop)["error"].is_null());
        assert_eq!(s.rxpdo_values["target"], -260.098);
        s.txpdo_values.remove("output_position_rad");
        let toggle = json!({"method":"conn.toggle_enable"});
        assert!(handle_rpc_request(&mut s, &toggle)["error"].is_null());
        assert_eq!(s.rxpdo_values["controlword"], 6);
        s.txpdo_values.insert("statusword".into(), 33.);
        assert!(handle_rpc_request(&mut s, &toggle)["error"].is_object());
        assert_eq!(s.rxpdo_values["controlword"], 6);
        s.txpdo_values.insert("output_position_rad".into(), 8.9);
        s.step_gravity(Instant::now(), None);
        assert!(handle_rpc_request(&mut s, &toggle)["error"].is_null());
        assert_eq!(s.rxpdo_values["target"], 8.9);
        assert_eq!(s.rxpdo_values["controlword"], 15);
    }

    #[test]
    fn zero_works_during_midi_and_disengages_music_to_speed() {
        let mut s = fixture(9);
        s.midi.playing = true;
        s.midi
            .set_speed_link(actuator_motion::midi::SpeedLinkMode::MusicToSpeed);
        s.midi.linked_speed_rad_s = 1.8;
        let (eff_t, _, _) = s.compute_effective_motion_commands(39, 0.0);
        assert!(eff_t > 1.0);
        let reply = handle_rpc_request(
            &mut s,
            &json!({"method":"control.zero","params":{"expectedMode":9}}),
        );
        assert!(reply["error"].is_null(), "{reply}");
        assert!(s.midi.playing, "zeroing target must not stop MIDI playback");
        assert_eq!(s.midi.speed_link, actuator_motion::midi::SpeedLinkMode::Off);
        assert_eq!(s.rxpdo_values["target"], 0.);
        assert_eq!(s.compute_effective_motion_commands(39, 0.0), (0., 0., 0.));
    }

    #[test]
    fn midi_current_limit_uses_firmware_and_sdo_not_torque_span() {
        let mut s = fixture(9);
        let mut profile = DeviceProfile::default();
        profile
            .panels
            .push(json!({"widgets":[{"bind":"rxpdo.mode","options":[
                {"value":9,"quantity":"velocity","unit":"rad/s","defaultSpan":5.0},
                {"value":10,"quantity":"effort","unit":"N·m","defaultSpan":1.05}
            ]}]}));
        s.apply_profile(profile, None);
        assert_eq!(s.midi_current_limit_a(), 15.0);
        s.sdo_values
            .insert("actuator.ratedCurrentA".into(), json!(10.889));
        assert!((s.midi_current_limit_a() - 10.889).abs() < 1e-6);
        s.sdo_values
            .insert("actuator.maxCurrentA".into(), json!(33.234));
        s.sdo_values.insert("board.maxCurrentA".into(), json!(25.0));
        assert!((s.midi_current_limit_a() - 25.0).abs() < 1e-6);
        s.diagnostics
            .accept(actuator_model::status::DiagnosticFrame {
                sound: Some(actuator_model::status::SoundDiagnostics {
                    amplitude_a: 2.0,
                    available_a: 20.0,
                    current_limit_a: 22.5,
                }),
                ..Default::default()
            });
        assert!((s.midi_current_limit_a() - 22.5).abs() < 1e-6);
    }
}
