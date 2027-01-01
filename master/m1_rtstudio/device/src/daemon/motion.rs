pub(super) mod catalog;
pub(super) mod gravity;
mod jog;
pub(super) mod ramp;
mod reset;
pub(super) mod sensorless;
pub(super) mod sysid;
pub(super) mod trajectory;
pub(super) mod tuning;
pub(super) mod waveform;
use super::*;
pub(super) use reset::{PpPhase, PpSetpoint};
pub(super) use sensorless::step_cia402_enable;

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum CommandShaft {
    #[default]
    Output,
    Motor,
}

impl CommandShaft {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "output" | "out" | "输出轴" => Ok(Self::Output),
            "motor" | "rotor" | "电机轴" => Ok(Self::Motor),
            other => Err(format!("不支持的参考轴: {other}")),
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Output => "output",
            Self::Motor => "motor",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Output => "输出轴",
            Self::Motor => "电机轴",
        }
    }
}

#[derive(Default)]
pub(super) struct MotionFeedback {
    last_frame: Option<Instant>,
    last_sequence: Option<u32>,
    pub(super) generation: u64,
}

impl MotionFeedback {
    fn observe(&mut self, now: Instant, sequence: Option<u32>) -> Option<Duration> {
        if sequence.is_some() && sequence == self.last_sequence {
            return None;
        }
        self.last_sequence = sequence;
        self.generation = self.generation.wrapping_add(1);
        self.last_frame
            .replace(now)
            .map(|last| now.saturating_duration_since(last))
    }
}

#[derive(Clone, Default)]
pub(in crate::daemon) struct RxTorqueConverter {
    points: Vec<(f32, f32)>,
    kt_out: Option<f64>,
}

impl RxTorqueConverter {
    pub(in crate::daemon) fn current_to_torque(&self, current_a: f64) -> f64 {
        if !current_a.is_finite() {
            return f64::NAN;
        }
        if !self.points.is_empty() {
            return rt_shared::model::project::current_to_torque_nm(&self.points, current_a as f32)
                .map(f64::from)
                .unwrap_or(f64::NAN);
        }
        if let Some(kt) = self.kt_out {
            return current_a * kt;
        }
        if current_a == 0.0 { 0.0 } else { current_a }
    }
}

impl RtlinkDaemonState {
    pub(super) fn fresh_feedback(&self, now: Instant) -> bool {
        self.motion_feedback.last_frame.is_some_and(|t| {
            now.saturating_duration_since(t).as_secs_f64() <= rt_shared::gravity::MAX_FEEDBACK_GAP_S
        })
    }

    pub(super) fn observe_motion_feedback(&mut self, now: Instant, sequence: Option<u32>) {
        self.check_gravity_timeout(now);
        self.check_sysid_timeout(now);
        if let Some(elapsed) = self.motion_feedback.observe(now, sequence)
            && !elapsed.is_zero()
        {
            if self.gravity_running() {
                self.step_gravity(elapsed.as_secs_f64());
            }
            if self.sysid_running() {
                self.step_sysid(elapsed.as_secs_f64());
            }
        }
    }

    pub(super) fn motion_mode(&self) -> i64 {
        self.rxpdo_values
            .get("mode")
            .and_then(as_f64)
            .map(|v| v.round() as i64)
            .unwrap_or(9)
    }

    pub(super) fn stop_waveform(&mut self, log_message: &str) -> Result<(), String> {
        let mode = self.motion_mode();
        if self.waveform_running && self.active_motion_catalog().position_target(mode) {
            match self.neutral_target(mode) {
                Ok(position) => self.apply_neutral_target(mode, position, false),
                Err(reason) => {
                    self.waveform_running = false;
                    self.trajectory.running = false;
                    self.manual_ramp.stop();
                    self.excitation_shape = "none".into();
                    let disable = json!({"rxpdo.controlword":6,"rxpdo.velocity_ff":0.,"rxpdo.torque_ff":0.,"rxpdo.id_target":0.});
                    if let Some(obj) = disable.as_object() {
                        self.apply_declarative_writes(obj);
                    }
                    self.revision += 1;
                    let msg = format!("{reason}, 已停止波形并请求失能");
                    self.push_log("warn", LogSource::Control, &msg);
                    return Err(msg);
                }
            }
            self.motion_reset_revision = self.revision + 1;
        }
        self.waveform_running = false;
        self.push_log("info", LogSource::Control, log_message);
        self.revision += 1;
        Ok(())
    }

    pub(super) fn stop_trajectory(&mut self, log_message: &str) -> Result<(), String> {
        let mode = self.motion_mode();
        if self.trajectory.running && self.active_motion_catalog().position_target(mode) {
            match self.neutral_target(mode) {
                Ok(position) => self.apply_neutral_target(mode, position, false),
                Err(reason) => {
                    self.trajectory.running = false;
                    self.waveform_running = false;
                    self.manual_ramp.stop();
                    self.excitation_shape = "none".into();
                    let disable = json!({"rxpdo.controlword":6,"rxpdo.velocity_ff":0.,"rxpdo.torque_ff":0.,"rxpdo.id_target":0.});
                    if let Some(obj) = disable.as_object() {
                        self.apply_declarative_writes(obj);
                    }
                    self.revision += 1;
                    let msg = format!("{reason}, 已停止轨迹并请求失能");
                    self.push_log("warn", LogSource::Control, &msg);
                    return Err(msg);
                }
            }
            self.motion_reset_revision = self.revision + 1;
        }
        self.trajectory.running = false;
        self.push_log("info", LogSource::Control, log_message);
        self.revision += 1;
        Ok(())
    }

    pub(super) fn finish_single_shot_trajectory_if_done(&mut self, now: Instant) {
        if !self.trajectory.running || self.trajectory.loop_enabled {
            return;
        }
        let elapsed = now
            .saturating_duration_since(self.trajectory.started)
            .as_secs_f64();
        if !self.trajectory.is_finished(elapsed) {
            return;
        }
        let mode = self.motion_mode();
        let dur = self.trajectory.duration_s();
        let mut writes = serde_json::Map::new();
        if let Some(mut final_t) = self.trajectory.eval_target(dur) {
            if let Some((lo, hi)) = self.motion_target_bounds(mode) {
                final_t = final_t.clamp(lo, hi);
            }
            writes.insert("rxpdo.target".into(), json!(final_t));
        }
        writes.insert("rxpdo.velocity_ff".into(), json!(0.0));
        writes.insert("rxpdo.torque_ff".into(), json!(0.0));
        self.trajectory.running = false;
        self.apply_declarative_writes(&writes);
        if mode == 1 && self.desired_controlword() == 15 && self.is_drive_enabled() {
            self.pp_setpoint.request_trigger();
        }
        self.revision += 1;
        self.motion_reset_revision = self.revision;
        self.push_log("info", LogSource::Control, "CSV 轨迹单次下发已完成");
    }

    pub(in crate::daemon) fn active_reducer_ratio(&self) -> f64 {
        let raw = if let Some(tchl) = &self.tchl_active {
            f64::from(tchl.info.gear_ratio.max(1))
        } else if let Some(huayan) = &self.huayan_active {
            huayan.info.gear_ratio
        } else if let Some(yita) = &self.yita_active {
            yita.info.reduction_ratio
        } else if let Some(fsa) = &self.fsa_active {
            match &fsa.session {
                ethernet_fsa::FsaSession::V3(_) => fsa.sdo.value_of("fsa3.ratio").unwrap_or(1.0),
                ethernet_fsa::FsaSession::V2(c) => c.ctrl_config.actuator_reduction_ratio,
            }
        } else if let Some(co) = &self.canopen_active {
            co.gear_ratio
        } else {
            self.live_or_profile_sdo_number(0x1201, &["actuator.reducerRatio", "sdo.1201"])
                .unwrap_or(1.0)
        };
        if raw.is_finite() && raw > 1e-6 {
            raw
        } else {
            1.0
        }
    }

    pub(in crate::daemon) fn is_torque_unit(unit: &str) -> bool {
        matches!(unit.trim(), "N·m" | "Nm" | "N.m" | "mN·m" | "mNm" | "mN.m")
    }

    pub(in crate::daemon) fn shaft_factor_for(
        shaft: CommandShaft,
        quantity: catalog::MotionQuantity,
        unit: &str,
        ratio: f64,
    ) -> f64 {
        if shaft == CommandShaft::Output {
            return 1.0;
        }
        let r = if ratio.is_finite() && ratio > 1e-6 {
            ratio
        } else {
            1.0
        };
        match quantity {
            catalog::MotionQuantity::Position | catalog::MotionQuantity::Velocity => r,
            catalog::MotionQuantity::Effort => {
                if Self::is_torque_unit(unit) {
                    1.0 / r
                } else {
                    1.0
                }
            }
            catalog::MotionQuantity::Other => 1.0,
        }
    }

    pub(in crate::daemon) fn quantity_shaft_scale(
        &self,
        quantity: catalog::MotionQuantity,
        unit: &str,
    ) -> f64 {
        Self::shaft_factor_for(
            self.command_shaft,
            quantity,
            unit,
            self.active_reducer_ratio(),
        )
    }

    pub(in crate::daemon) fn target_shaft_scale_for(
        &self,
        shaft: CommandShaft,
        mode: i64,
        ratio: f64,
    ) -> f64 {
        if mode == -124 {
            return 1.0;
        }
        let cat = self.active_motion_catalog();
        let qty = cat.target_quantity(mode);
        let (raw_unit, _) = cat.target(mode);
        let unit = if raw_unit.is_empty() && qty == catalog::MotionQuantity::Effort {
            cat.effort_unit.as_str()
        } else {
            raw_unit
        };
        Self::shaft_factor_for(shaft, qty, unit, ratio)
    }

    pub(in crate::daemon) fn target_shaft_scale(&self, mode: i64) -> f64 {
        self.target_shaft_scale_for(self.command_shaft, mode, self.active_reducer_ratio())
    }

    pub(in crate::daemon) fn velocity_shaft_scale(&self) -> f64 {
        Self::shaft_factor_for(
            self.command_shaft,
            catalog::MotionQuantity::Velocity,
            "rad/s",
            self.active_reducer_ratio(),
        )
    }

    pub(in crate::daemon) fn effort_shaft_scale(&self) -> f64 {
        let effort_unit = self.active_motion_catalog().effort_unit.clone();
        Self::shaft_factor_for(
            self.command_shaft,
            catalog::MotionQuantity::Effort,
            &effort_unit,
            self.active_reducer_ratio(),
        )
    }

    pub(in crate::daemon) fn set_command_shaft(
        &mut self,
        next: CommandShaft,
    ) -> Result<(), String> {
        if self.command_shaft == next {
            return Ok(());
        }
        if self.gravity_running()
            || self.sysid_running()
            || self.acoustic.running
            || self.feedback_calibrating()
            || self
                .workflow_states
                .values()
                .any(|w| matches!(w, WorkflowPhase::Running { .. }))
        {
            return Err("请先停止正在执行的辨识或校准流程后再切换参考轴".into());
        }
        let prev = self.command_shaft;
        let ratio = self.active_reducer_ratio();
        let mode = self.motion_mode();
        let effort_unit = self.active_motion_catalog().effort_unit.clone();
        let conv_t = self.target_shaft_scale_for(next, mode, ratio)
            / self.target_shaft_scale_for(prev, mode, ratio);
        let conv_v =
            Self::shaft_factor_for(next, catalog::MotionQuantity::Velocity, "rad/s", ratio)
                / Self::shaft_factor_for(prev, catalog::MotionQuantity::Velocity, "rad/s", ratio);
        let conv_q =
            Self::shaft_factor_for(next, catalog::MotionQuantity::Effort, &effort_unit, ratio)
                / Self::shaft_factor_for(
                    prev,
                    catalog::MotionQuantity::Effort,
                    &effort_unit,
                    ratio,
                );

        let scale_rxpdo = |map: &mut BTreeMap<String, Value>, key: &str, factor: f64| {
            if (factor - 1.0).abs() <= 1e-15 {
                return;
            }
            if let Some(cur) = map.get(key).and_then(as_f64).filter(|v| v.is_finite()) {
                let scaled = cur * factor;
                let clean = if scaled.abs() < 1e-15 { 0.0 } else { scaled };
                map.insert(key.to_owned(), json!(clean));
            }
        };
        scale_rxpdo(&mut self.rxpdo_values, "target", conv_t);
        scale_rxpdo(&mut self.rxpdo_values, "velocity_ff", conv_v);
        scale_rxpdo(&mut self.rxpdo_values, "torque_ff", conv_q);

        if (conv_t - 1.0).abs() > 1e-15 {
            self.manual_ramp.start_target *= conv_t;
            self.manual_ramp.goal_target *= conv_t;
            self.wave_target.amplitude *= conv_t;
            self.wave_target.offset *= conv_t;
            self.excitation_amp *= conv_t;
        }
        if (conv_v - 1.0).abs() > 1e-15 {
            self.manual_ramp.start_vel_ff *= conv_v;
            self.manual_ramp.goal_vel_ff *= conv_v;
            self.wave_vel_ff.amplitude *= conv_v;
            self.wave_vel_ff.offset *= conv_v;
        }
        if (conv_q - 1.0).abs() > 1e-15 {
            self.manual_ramp.start_trq_ff *= conv_q;
            self.manual_ramp.goal_trq_ff *= conv_q;
            self.wave_trq_ff.amplitude *= conv_q;
            self.wave_trq_ff.offset *= conv_q;
        }
        if self.trajectory.is_loaded() {
            if !self.trajectory.target.column.is_empty() && (conv_t - 1.0).abs() > 1e-15 {
                self.trajectory.target.scale *= conv_t;
                self.trajectory.target.offset *= conv_t;
            }
            if !self.trajectory.velocity_ff.column.is_empty() && (conv_v - 1.0).abs() > 1e-15 {
                self.trajectory.velocity_ff.scale *= conv_v;
                self.trajectory.velocity_ff.offset *= conv_v;
            }
            if !self.trajectory.torque_ff.column.is_empty() && (conv_q - 1.0).abs() > 1e-15 {
                self.trajectory.torque_ff.scale *= conv_q;
                self.trajectory.torque_ff.offset *= conv_q;
            }
            self.trajectory.compile_generation = self.trajectory.compile_generation.wrapping_add(1);
        }

        self.command_shaft = next;
        if !self.pp_setpoint.handshake_active() {
            self.pp_setpoint.delivered_bits = None;
        }
        self.record_command_shaft_prefs();
        self.revision += 1;
        self.motion_reset_revision = self.revision;
        let ratio_str = if (ratio - ratio.round()).abs() < 1e-4 {
            format!("{:.0}", ratio.round())
        } else {
            format!("{ratio:.3}")
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_owned()
        };
        self.push_log(
            "info",
            LogSource::Control,
            format!("已切换指令参考轴至{} (减速比 {ratio_str}:1)", next.label()),
        );
        Ok(())
    }

    pub(in crate::daemon) fn compute_effective_command_shaft_values(
        &self,
        cur_statusword: u16,
        now_s: f64,
    ) -> (f64, f64, f64) {
        let base_target = self
            .rxpdo_values
            .get("target")
            .and_then(as_f64)
            .unwrap_or(0.0);
        let base_vel_ff = self
            .rxpdo_values
            .get("velocity_ff")
            .and_then(as_f64)
            .unwrap_or(0.0);
        let base_trq_ff = self
            .rxpdo_values
            .get("torque_ff")
            .and_then(as_f64)
            .unwrap_or(0.0);
        let mode = self.motion_mode();
        let (has_vel_ff, has_trq_ff) = self.active_motion_catalog().feedforward(mode);
        let eff_v_base = if has_vel_ff { base_vel_ff } else { 0.0 };
        let eff_q_base = if has_trq_ff { base_trq_ff } else { 0.0 };
        let clamp_pair = |v: f64, bounds: Option<(f64, f64)>| -> f64 {
            if let Some((lo, hi)) = bounds {
                v.clamp(lo, hi)
            } else {
                v
            }
        };
        let clamp_all = |(t, v, q): (f64, f64, f64)| -> (f64, f64, f64) {
            (
                clamp_pair(t, self.motion_target_bounds(mode)),
                clamp_pair(v, self.motion_velocity_bounds()),
                clamp_pair(q, self.motion_effort_bounds()),
            )
        };

        if (cur_statusword & 0x0004) != 0 {
            if self.trajectory.running {
                let tt = self.trajectory.started.elapsed().as_secs_f64();
                let eff_t = self.trajectory.eval_target(tt).unwrap_or(base_target);
                let eff_v = if has_vel_ff {
                    self.trajectory.eval_velocity_ff(tt).unwrap_or(0.0)
                } else {
                    0.0
                };
                let eff_q = if has_trq_ff {
                    self.trajectory.eval_torque_ff(tt).unwrap_or(0.0)
                } else {
                    0.0
                };
                return clamp_all((eff_t, eff_v, eff_q));
            }
            if self.waveform_running {
                let wt = self.waveform_started.elapsed().as_secs_f64();
                let eff_t = self.wave_target.eval_at(wt).unwrap_or(base_target);
                let eff_v = if has_vel_ff {
                    self.wave_vel_ff.eval_at(wt).unwrap_or(eff_v_base)
                } else {
                    0.0
                };
                let eff_q = if has_trq_ff {
                    self.wave_trq_ff.eval_at(wt).unwrap_or(eff_q_base)
                } else {
                    0.0
                };
                return clamp_all((eff_t, eff_v, eff_q));
            }
            if self.manual_ramp.running {
                let cat = self.active_motion_catalog();
                let pos_mode = cat.position_target(mode);
                let (t_unit, _) = cat.target(mode);
                if let Some((rt, rv, rq)) =
                    self.manual_ramp.eval_at(Instant::now(), pos_mode, t_unit)
                {
                    let eff_v = if has_vel_ff { rv } else { 0.0 };
                    let eff_q = if has_trq_ff { rq } else { 0.0 };
                    return clamp_all((rt, eff_v, eff_q));
                }
            }
            if self.excitation_shape != "none" {
                return clamp_all((
                    base_target + self.compute_excitation_offset(now_s),
                    eff_v_base,
                    eff_q_base,
                ));
            }
        }
        clamp_all((base_target, eff_v_base, eff_q_base))
    }

    pub(super) fn compute_effective_motion_commands(
        &self,
        cur_statusword: u16,
        now_s: f64,
    ) -> (f64, f64, f64) {
        if self.gravity.running() {
            let base_target = self
                .rxpdo_values
                .get("target")
                .and_then(as_f64)
                .unwrap_or(0.0);
            let base_vel_ff = self
                .rxpdo_values
                .get("velocity_ff")
                .and_then(as_f64)
                .unwrap_or(0.0);
            let base_trq_ff = self
                .rxpdo_values
                .get("torque_ff")
                .and_then(as_f64)
                .unwrap_or(0.0);
            return (base_target, base_vel_ff, base_trq_ff);
        }
        if self.sysid.running() {
            return self.sysid_motion_commands(now_s);
        }
        let mode = self.motion_mode();
        if (cur_statusword & 0x0004) != 0
            && !self.trajectory.running
            && !self.waveform_running
            && !self.manual_ramp.running
            && self.excitation_shape == "none"
            && self.midi.playing
            && !self.midi.paused
            && self.midi.velocity_link == rt_shared::sound::VelocityLinkMode::MusicToVelocity
            && matches!(mode, 3 | 9)
        {
            let span = self.active_motion_catalog().velocity_span.max(0.1);
            let mut velocity = self.midi.linked_velocity_rad_s.clamp(-span, span);
            if let Some((lo, hi)) = self.output_motion_velocity_bounds() {
                velocity = velocity.clamp(lo, hi);
            }
            return (velocity, 0.0, 0.0);
        }
        let (eff_t, eff_v, eff_q) =
            self.compute_effective_command_shaft_values(cur_statusword, now_s);
        if self.command_shaft == CommandShaft::Output {
            return (eff_t, eff_v, eff_q);
        }
        let k_t = self.target_shaft_scale(mode);
        let k_v = self.velocity_shaft_scale();
        let k_q = self.effort_shaft_scale();
        (eff_t / k_t, eff_v / k_v, eff_q / k_q)
    }

    fn live_or_profile_sdo_number(&self, sdo_id: u32, keys: &[&str]) -> Option<f64> {
        if let Some(item) = self
            .sdo
            .entries
            .iter()
            .flatten()
            .find(|e| e["sdoId"].as_u64() == Some(u64::from(sdo_id)))
            && let Some(val) = as_f64(&item["activeValue"])
                .or_else(|| as_f64(&item["value"]))
                .filter(|v| v.is_finite())
        {
            return Some(val);
        }
        if let Some(val) = keys
            .iter()
            .find_map(|k| self.sdo_values.get(*k).and_then(as_f64))
            .filter(|v| v.is_finite())
        {
            return Some(val);
        }
        let hex_prefix = format!("0x{sdo_id:04X}");
        self.profile
            .sdo
            .iter()
            .find(|e| {
                keys.iter()
                    .any(|k| e.id.as_deref() == Some(*k) || e.name == *k)
                    || e.binding
                        .as_ref()
                        .and_then(|b| b.index.as_deref())
                        .is_some_and(|idx| {
                            idx.eq_ignore_ascii_case(&hex_prefix)
                                || idx.starts_with(&format!("{hex_prefix}:"))
                        })
            })
            .and_then(|e| e.default_value.as_ref())
            .and_then(as_f64)
            .filter(|v| v.is_finite())
    }

    fn live_torque_calibration_points(&self) -> Vec<(f32, f32)> {
        if let Some(pts) = self
            .sdo
            .entries
            .iter()
            .flatten()
            .find(|e| e["sdoId"].as_u64() == Some(0x1501))
            .and_then(|e| e["points"].as_array())
        {
            let live: Vec<(f32, f32)> = pts
                .iter()
                .filter_map(|pair| {
                    let arr = pair.as_array()?;
                    let x = arr.first()?.as_f64()? as f32;
                    let y = arr.get(1)?.as_f64()? as f32;
                    (x.is_finite() && y.is_finite()).then_some((x, y))
                })
                .collect();
            if !live.is_empty() {
                return live;
            }
        }
        self.profile
            .pdo
            .torque_calibration
            .iter()
            .copied()
            .filter_map(|[x, y]| (x.is_finite() && y.is_finite()).then_some((x, y)))
            .collect()
    }

    fn fallback_output_torque_per_amp(&self) -> Option<f64> {
        let poles = self
            .live_or_profile_sdo_number(0x1101, &["actuator.polePairs"])
            .filter(|v| *v > 0.0)?;
        let flux = self
            .live_or_profile_sdo_number(0x1105, &["actuator.fluxWb"])
            .filter(|v| *v > 0.0)?;
        let ratio = self
            .live_or_profile_sdo_number(0x1201, &["actuator.reducerRatio"])
            .filter(|r| *r > 0.0)
            .unwrap_or(1.0);
        let kt = 1.5 * poles * flux * ratio;
        (kt.is_finite() && kt > 0.0).then_some(kt)
    }

    fn current_limit_a(&self) -> Option<f32> {
        let motor_peak = self
            .live_or_profile_sdo_number(0x1108, &["actuator.maxCurrentA"])
            .filter(|v| *v > 0.0);
        let board_peak = self
            .live_or_profile_sdo_number(0x2102, &["board.maxCurrentA"])
            .filter(|v| *v > 0.0);
        let curr_lim = match (motor_peak, board_peak) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) | (None, Some(a)) => Some(a),
            (None, None) => self.diagnostics.sound_current_limit_a(),
        };
        curr_lim
            .map(|v| v as f32)
            .filter(|v| v.is_finite() && *v > 0.0)
    }

    pub(in crate::daemon) fn effort_is_torque_nm(&self) -> bool {
        matches!(
            self.active_motion_catalog().effort_unit.as_str(),
            "N·m" | "Nm" | "N.m"
        )
    }

    pub(in crate::daemon) fn rx_torque_converter(&self) -> RxTorqueConverter {
        let points = self.live_torque_calibration_points();
        let kt_out = points
            .is_empty()
            .then(|| self.fallback_output_torque_per_amp())
            .flatten();
        RxTorqueConverter { points, kt_out }
    }

    pub(in crate::daemon) fn current_a_to_output_torque_nm(&self, current_a: f64) -> f64 {
        self.rx_torque_converter().current_to_torque(current_a)
    }

    pub(in crate::daemon) fn output_torque_nm_to_current_a(&self, torque_nm: f64) -> f64 {
        if !torque_nm.is_finite() {
            return f64::NAN;
        }
        let limit_a = self.current_limit_a();
        let pts = self.live_torque_calibration_points();
        if !pts.is_empty() {
            return rt_shared::model::project::torque_to_current_a(&pts, torque_nm as f32, limit_a)
                .map(f64::from)
                .unwrap_or(f64::NAN);
        }
        if let Some(kt) = self.fallback_output_torque_per_amp() {
            let mut iq = torque_nm / kt;
            if let Some(lim) = limit_a.map(f64::from) {
                iq = iq.clamp(-lim, lim);
            }
            return iq;
        }
        if torque_nm == 0.0 { 0.0 } else { torque_nm }
    }

    fn output_motion_velocity_bounds(&self) -> Option<(f64, f64)> {
        if self.tchl_active.is_none()
            && self.huayan_active.is_none()
            && let Some(max_rpm) = self
                .live_or_profile_sdo_number(0x110A, &["actuator.maxVelocityRpm"])
                .filter(|v| *v > 0.0)
        {
            let ratio = self
                .live_or_profile_sdo_number(0x1201, &["actuator.reducerRatio"])
                .filter(|r| *r > 0.0)
                .unwrap_or(1.0);
            let lim = ((max_rpm / ratio) * (std::f64::consts::TAU / 60.0)) as f32;
            if lim.is_finite() && lim > 0.0 {
                let v = f64::from(lim);
                return Some((-v, v));
            }
        }
        self.active_motion_catalog().velocity_bounds
    }

    pub(in crate::daemon) fn motion_velocity_bounds(&self) -> Option<(f64, f64)> {
        let k = self.velocity_shaft_scale();
        self.output_motion_velocity_bounds()
            .map(|(lo, hi)| (lo * k, hi * k))
    }

    fn output_motion_effort_bounds(&self) -> Option<(f64, f64)> {
        let catalog = self.active_motion_catalog();
        if self.tchl_active.is_none() && self.huayan_active.is_none() {
            let motor_peak = self
                .live_or_profile_sdo_number(0x1108, &["actuator.maxCurrentA"])
                .filter(|v| *v > 0.0);
            let board_peak = self
                .live_or_profile_sdo_number(0x2102, &["board.maxCurrentA"])
                .filter(|v| *v > 0.0);
            let curr_lim = match (motor_peak, board_peak) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (Some(a), None) | (None, Some(a)) => Some(a),
                (None, None) => self.diagnostics.sound_current_limit_a(),
            };
            if let Some(lim_a) = curr_lim
                .map(|v| v as f32)
                .filter(|v| v.is_finite() && *v > 0.0)
            {
                if catalog.effort_unit == "A" {
                    let c = f64::from(lim_a);
                    return Some((-c, c));
                }
                if matches!(catalog.effort_unit.as_str(), "N·m" | "Nm" | "N.m") {
                    let pts = self.live_torque_calibration_points();
                    if !pts.is_empty()
                        && let Some((lo, hi)) =
                            rt_shared::model::project::torque_effort_limits(&pts, lim_a)
                    {
                        return Some((f64::from(lo), f64::from(hi)));
                    }
                }
            }
        }
        catalog.effort_bounds
    }

    pub(in crate::daemon) fn motion_effort_bounds(&self) -> Option<(f64, f64)> {
        let k = self.effort_shaft_scale();
        self.output_motion_effort_bounds()
            .map(|(lo, hi)| (lo * k, hi * k))
    }

    pub(in crate::daemon) fn mode_supports_id_target(&self, mode: i64) -> bool {
        if self.tchl_active.is_some()
            || self.huayan_active.is_some()
            || self.yita_active.is_some()
            || self.fsa_active.is_some()
            || self.canopen_active.is_some()
            || self.external_device.is_some()
            || (self.ethercat_pdo_active && self.ethercat_fsaneo_tuning)
            || self.transport == "serial"
        {
            return false;
        }
        matches!(mode, 1 | 3 | 4 | 8 | 9 | 10 | -128)
    }

    pub(in crate::daemon) fn motion_id_bounds(&self) -> Option<(f64, f64)> {
        if !self.mode_supports_id_target(self.motion_mode()) {
            return None;
        }
        if let Some(lim_a) = self.current_limit_a() {
            let c = f64::from(lim_a);
            return Some((-c, c));
        }
        if let Some(lim) = self
            .live_or_profile_sdo_number(0x1106, &["sdo.1106"])
            .filter(|v| *v > 0.0)
        {
            let c = f64::from(lim as f32);
            return Some((-c, c));
        }
        let catalog = self.active_motion_catalog();
        if catalog.effort_unit == "A" {
            return catalog.effort_bounds;
        }
        None
    }

    pub(in crate::daemon) fn motion_id_span(&self) -> f64 {
        let lim_opt = self
            .motion_id_bounds()
            .map(|(_, hi)| hi)
            .filter(|v| *v > 0.0);
        let rated_opt = self
            .live_or_profile_sdo_number(0x1107, &["actuator.ratedCurrentA"])
            .filter(|v| *v > 0.0);
        let raw = match (rated_opt, lim_opt) {
            (Some(r), Some(lim)) => r.min(lim),
            (Some(r), None) => r,
            (None, Some(lim)) => lim,
            (None, None) => {
                let cat = self.active_motion_catalog();
                if cat.effort_unit == "A" {
                    cat.effort_span
                } else {
                    10.0
                }
            }
        };
        raw.max(0.1)
    }

    pub(in crate::daemon) fn motion_target_bounds(&self, mode: i64) -> Option<(f64, f64)> {
        if mode == -124 {
            return Some((0.0, 100.0));
        }
        match self.active_motion_catalog().target_quantity(mode) {
            catalog::MotionQuantity::Velocity => self.motion_velocity_bounds(),
            catalog::MotionQuantity::Effort => self.motion_effort_bounds(),
            catalog::MotionQuantity::Position | catalog::MotionQuantity::Other => {
                let k = self.target_shaft_scale(mode);
                self.active_motion_catalog()
                    .mode_bounds(mode)
                    .map(|(lo, hi)| (lo * k, hi * k))
            }
        }
    }

    pub(super) fn midi_current_limit_a(&self) -> f64 {
        if let Some(lim) = self.diagnostics.sound_current_limit_a() {
            return lim.clamp(0.05, 50.0);
        }
        let sdo_pos = |keys: &[&str]| -> Option<f64> {
            keys.iter()
                .find_map(|k| self.sdo_values.get(*k).and_then(as_f64))
                .filter(|v| v.is_finite() && *v > 0.0)
        };
        let motor_peak = sdo_pos(&["actuator.maxCurrentA"]);
        let board_peak = sdo_pos(&["board.maxCurrentA"]);
        let peak = match (motor_peak, board_peak) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) | (None, Some(a)) => Some(a),
            (None, None) => sdo_pos(&["actuator.ratedCurrentA"]),
        };
        let catalog = self.active_motion_catalog();
        let fallback = if catalog.effort_unit == "A" {
            catalog.effort_span
        } else {
            15.0
        };
        peak.unwrap_or(fallback).clamp(0.05, 50.0)
    }

    fn actual_shaft_velocity_rad_s(&self) -> Option<f64> {
        self.txpdo_values
            .get("output_velocity_rad_s")
            .copied()
            .filter(|v| v.is_finite())
            .or_else(|| {
                self.txpdo_values
                    .get("motor_velocity_rpm")
                    .copied()
                    .filter(|v| v.is_finite())
                    .map(|rpm| rpm * (std::f64::consts::TAU / 60.0))
            })
    }

    pub(super) fn step_midi(&mut self) {
        self.midi.set_output_scale(self.system_volume.gain());
        self.sync_band_runtime_from_audio();
        if self.band.playing && !self.band.paused {
            self.last_sound_step_at = Instant::now();
            return;
        }
        if self.midi.stop_pulse_pending {
            self.last_sound_step_at = Instant::now();
            let curr_lim = self.midi_current_limit_a();
            if let Some(frame) = self
                .midi
                .step_mailbox_sound_with_velocity(0.004, curr_lim, None)
            {
                self.pending_sound_frame = Some(frame);
                self.sound_frame_dirty = true;
            }
            return;
        }
        if self.midi.playing && !self.midi.paused {
            if !self.is_drive_enabled() {
                self.midi.settings_dirty = true;
                self.last_sound_step_at = Instant::now();
                return;
            }
            let was_playing = self.midi.playing;
            let use_pcm_fx = self.supports_pcm_audio() && self.midi.needs_pcm_fx();
            let elapsed_midi = self.last_sound_step_at.elapsed().as_secs_f64();
            if use_pcm_fx {
                if !self.audio.is_midi_pcm_active() {
                    self.pending_sound_frame = Some(self.midi.silence_mailbox_frame());
                    self.sound_frame_dirty = true;
                    self.audio.set_tone(self.midi.tone);
                }
                if elapsed_midi >= 0.004 || !self.audio.is_midi_pcm_active() {
                    self.last_sound_step_at = Instant::now();
                    let actual_velocity = self.actual_shaft_velocity_rad_s();
                    if let Some(frame) = self
                        .midi
                        .step_pcm_fx_frame(elapsed_midi.clamp(0.001, 0.05), actual_velocity)
                    {
                        self.audio.midi_sync_frame(&frame);
                    } else {
                        self.audio.midi_release();
                    }
                }
            } else {
                if self.audio.is_midi_pcm_active() {
                    self.audio.midi_reset();
                    self.midi.mark_tone_dirty();
                }
                let urgent_flush = !self.sound_frame_dirty && self.midi.has_urgent_frame();
                if elapsed_midi >= 0.004 || urgent_flush {
                    self.last_sound_step_at = Instant::now();
                    let curr_lim = self.midi_current_limit_a();
                    let actual_velocity = self.actual_shaft_velocity_rad_s();
                    if let Some(frame) = self.midi.step_mailbox_sound_with_velocity(
                        elapsed_midi.clamp(0.001, 0.05),
                        curr_lim,
                        actual_velocity,
                    ) {
                        self.pending_sound_frame = Some(frame);
                        self.sound_frame_dirty = true;
                    }
                }
            }
            if was_playing && !self.midi.playing && self.midi_preview_auto_disable {
                self.midi_preview_auto_disable = false;
                if self.is_drive_enabled() {
                    let mut writes = serde_json::Map::new();
                    writes.insert("rxpdo.controlword".into(), json!(0));
                    self.apply_declarative_writes(&writes);
                }
            }
        } else if self.midi.is_live_active() {
            if !self.is_drive_enabled() {
                self.midi.settings_dirty = true;
                self.last_sound_step_at = Instant::now();
                return;
            }
            let elapsed = self.last_sound_step_at.elapsed().as_secs_f64();
            let urgent = !self.sound_frame_dirty && self.midi.has_live_urgent();
            if elapsed >= 0.004 || urgent {
                self.last_sound_step_at = Instant::now();
                let curr_lim = self.midi_current_limit_a();
                if let Some(frame) = self
                    .midi
                    .step_live_mailbox_sound(elapsed.clamp(0.001, 0.05), curr_lim)
                {
                    self.pending_sound_frame = Some(frame);
                    self.sound_frame_dirty = true;
                }
            }
        } else {
            if !self.midi.playing {
                self.midi_preview_auto_disable = false;
            }
            self.midi.linked_velocity_rad_s = 0.0;
            self.last_sound_step_at = Instant::now();
        }
    }

    pub(super) fn compute_excitation_offset(&self, now_s: f64) -> f64 {
        let amp = self.excitation_amp;
        let freq = self.excitation_freq_hz.max(0.01);
        if !amp.is_finite() || amp.abs() < 1e-9 {
            return 0.0;
        }
        let phase = (now_s * freq).fract();
        match self.excitation_shape.as_str() {
            "sine" => amp * (std::f64::consts::TAU * phase).sin(),
            "square" => {
                if phase < 0.5 {
                    amp
                } else {
                    -amp
                }
            }
            "triangle" => {
                if phase < 0.25 {
                    amp * (phase * 4.0)
                } else if phase < 0.75 {
                    amp * (2.0 - phase * 4.0)
                } else {
                    amp * (phase * 4.0 - 4.0)
                }
            }
            "step" if phase < 0.5 => amp,
            _ => 0.0,
        }
    }
}

#[cfg(test)]
mod shaft_tests {
    use super::*;

    fn shaft_fixture(mode: i64, effort_unit: &str, ratio: f64) -> RtlinkDaemonState {
        let mut state = RtlinkDaemonState::initialize(None, None);
        let mut profile = DeviceProfile::default();
        profile.panels.push(json!({"widgets":[{"bind":"rxpdo.mode","options":[
            {"value":1,"quantity":"position","unit":"rad","defaultSpan":6.28,"velocityFeedforward":false,"effortFeedforward":false},
            {"value":8,"quantity":"position","unit":"rad","defaultSpan":6.28,"min":-10.0,"max":10.0,"velocityFeedforward":true,"effortFeedforward":true},
            {"value":9,"quantity":"velocity","unit":"rad/s","defaultSpan":20.0,"min":-50.0,"max":50.0,"velocityFeedforward":false,"effortFeedforward":true},
            {"value":10,"quantity":"effort","unit":effort_unit,"defaultSpan":12.0,"min":-40.0,"max":40.0,"velocityFeedforward":false,"effortFeedforward":false},
            {"value":-124,"quantity":"","unit":"%","defaultSpan":100.0}
        ]}]}));
        state.apply_profile(profile, None);
        state.connected = true;
        state
            .sdo_values
            .insert("actuator.reducerRatio".into(), json!(ratio));
        state.rxpdo_values.insert("mode".into(), json!(mode));
        state.rxpdo_values.insert("controlword".into(), json!(15));
        state.rxpdo_values.insert("target".into(), json!(0.0));
        state.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
        state.rxpdo_values.insert("torque_ff".into(), json!(0.0));
        state.txpdo_values.insert("statusword".into(), 39.0);
        state.txpdo_values.insert("valid_flags".into(), 239.0);
        state
            .txpdo_values
            .insert("output_position_rad".into(), 1.25);
        state
            .txpdo_values
            .insert("output_velocity_rad_s".into(), -3.0);
        state.txpdo_values.insert("iq_a".into(), 4.5);
        state.txpdo_values.insert("load_torque_nm".into(), 20.0);
        state.observe_motion_feedback(Instant::now(), Some(1));
        state
    }

    #[test]
    fn motor_shaft_scales_position_velocity_and_torque_while_preserving_current() {
        let mut s_trq = shaft_fixture(8, "N·m", 10.0);
        execute_state_action(
            &mut s_trq,
            "pdo.write",
            &json!({"writes":{"rxpdo.target":2.0,"rxpdo.velocity_ff":5.0,"rxpdo.torque_ff":15.0}}),
        )
        .unwrap();
        assert_eq!(
            s_trq.compute_effective_motion_commands(39, 0.0),
            (2.0, 5.0, 15.0)
        );

        let full =
            execute_state_action(&mut s_trq, "pdo.set_shaft", &json!({"shaft":"motor"})).unwrap();
        assert_eq!(full["commandShaft"], "motor");
        assert_eq!(full["reducerRatio"], 10.0);
        assert!((full["targetMax"].as_f64().unwrap() - 62.8).abs() < 1e-9);
        assert_eq!(full["targetBounds"], json!([-100.0, 100.0]));
        assert_eq!(full["velSpan"], json!(200.0));
        assert_eq!(full["velBounds"], json!([-500.0, 500.0]));
        assert!((full["effortSpan"].as_f64().unwrap() - 1.2).abs() < 1e-9);
        assert_eq!(full["effortBounds"], json!([-4.0, 4.0]));
        assert!((s_trq.rxpdo_values["target"].as_f64().unwrap() - 20.0).abs() < 1e-9);
        assert!((s_trq.rxpdo_values["velocity_ff"].as_f64().unwrap() - 50.0).abs() < 1e-9);
        assert!((s_trq.rxpdo_values["torque_ff"].as_f64().unwrap() - 1.5).abs() < 1e-9);

        let (wt, wv, wq) = s_trq.compute_effective_motion_commands(39, 0.0);
        assert!((wt - 2.0).abs() < 1e-9);
        assert!((wv - 5.0).abs() < 1e-9);
        assert!((wq - 15.0).abs() < 1e-9);

        execute_state_action(
            &mut s_trq,
            "pdo.write",
            &json!({"writes":{"rxpdo.target":35.0,"rxpdo.velocity_ff":-40.0,"rxpdo.torque_ff":2.5}}),
        )
        .unwrap();
        let (wt2, wv2, wq2) = s_trq.compute_effective_motion_commands(39, 0.0);
        assert!((wt2 - 3.5).abs() < 1e-9);
        assert!((wv2 - (-4.0)).abs() < 1e-9);
        assert!((wq2 - 25.0).abs() < 1e-9);

        execute_state_action(&mut s_trq, "pdo.zero", &json!({"expectedMode":8})).unwrap();
        assert!((s_trq.rxpdo_values["target"].as_f64().unwrap() - 12.5).abs() < 1e-9);
        let (wt_zero, _, _) = s_trq.compute_effective_motion_commands(39, 0.0);
        assert!((wt_zero - 1.25).abs() < 1e-9);

        let mut s_cur = shaft_fixture(9, "A", 8.0);
        execute_state_action(&mut s_cur, "pdo.set_shaft", &json!({"shaft":"motor"})).unwrap();
        assert_eq!(s_cur.motion_velocity_bounds(), Some((-400.0, 400.0)));
        assert_eq!(s_cur.motion_effort_bounds(), Some((-40.0, 40.0)));
        execute_state_action(
            &mut s_cur,
            "pdo.write",
            &json!({"writes":{"rxpdo.target":160.0,"rxpdo.torque_ff":6.0}}),
        )
        .unwrap();
        let (v_wire, _, i_wire) = s_cur.compute_effective_motion_commands(39, 0.0);
        assert!((v_wire - 20.0).abs() < 1e-9);
        assert!((i_wire - 6.0).abs() < 1e-9);
    }

    #[test]
    fn toggling_shaft_seamlessly_converts_ramp_waveform_trajectory_and_pp_idle() {
        let mut s = shaft_fixture(8, "N·m", 20.0);
        execute_state_action(
            &mut s,
            "waveform.set",
            &json!({
                "target": {"shape":"square","amplitude":1.5,"offset":0.5,"frequencyHz":0.1,"dutyPct":50.0},
                "velocityFf": {"shape":"square","amplitude":4.0,"offset":-1.0,"frequencyHz":0.1,"dutyPct":50.0},
                "torqueFf": {"shape":"square","amplitude":10.0,"offset":6.0,"frequencyHz":0.1,"dutyPct":50.0}
            }),
        )
        .unwrap();
        execute_state_action(&mut s, "waveform.toggle", &json!({"running":true})).unwrap();
        let before = s.compute_effective_motion_commands(39, 0.1);
        execute_state_action(&mut s, "pdo.set_shaft", &json!({"shaft":"motor"})).unwrap();
        assert!((s.wave_target.amplitude - 30.0).abs() < 1e-9);
        assert!((s.wave_target.offset - 10.0).abs() < 1e-9);
        assert!((s.wave_vel_ff.amplitude - 80.0).abs() < 1e-9);
        assert!((s.wave_trq_ff.amplitude - 0.5).abs() < 1e-9);
        assert!((s.wave_trq_ff.offset - 0.3).abs() < 1e-9);
        let after = s.compute_effective_motion_commands(39, 0.1);
        assert!((after.0 - before.0).abs() < 1e-9);
        assert!((after.1 - before.1).abs() < 1e-9);
        assert!((after.2 - before.2).abs() < 1e-9);

        let cap_pos = execute_state_action(
            &mut s,
            "waveform.capture_offset",
            &json!({"channel":"target","expectedMode":8}),
        )
        .unwrap();
        assert_eq!(cap_pos["offset"], 25.0);
        let cap_vel = execute_state_action(
            &mut s,
            "waveform.capture_offset",
            &json!({"channel":"velocityFf","expectedMode":8}),
        )
        .unwrap();
        assert_eq!(cap_vel["offset"], -60.0);
        let cap_trq = execute_state_action(
            &mut s,
            "waveform.capture_offset",
            &json!({"channel":"torqueFf","expectedMode":8}),
        )
        .unwrap();
        assert_eq!(cap_trq["offset"], 1.0);

        execute_state_action(&mut s, "waveform.toggle", &json!({"running":false})).unwrap();
        execute_state_action(
            &mut s,
            "trajectory.load",
            &json!({"name":"motor_pos.csv","csvText":"t,pos_rad\n0.0,10.0\n1.0,30.0\n"}),
        )
        .unwrap();
        assert!((s.trajectory.eval_target(0.5).unwrap() - 20.0).abs() < 1e-9);
        s.trajectory.running = true;
        s.trajectory.started = Instant::now();
        let (traj_wire_motor, _, _) = s.compute_effective_motion_commands(39, 0.0);
        assert!((traj_wire_motor - 0.5).abs() < 0.05);
        execute_state_action(&mut s, "pdo.set_shaft", &json!({"shaft":"output"})).unwrap();
        assert!((s.trajectory.target.scale - 0.05).abs() < 1e-9);
        let (traj_wire_out, _, _) = s.compute_effective_motion_commands(39, 0.0);
        assert!((traj_wire_out - traj_wire_motor).abs() < 0.05);

        let mut s_pp = shaft_fixture(1, "A", 101.0);
        s_pp.rxpdo_values.insert("target".into(), json!(1.234567));
        let t0 = Instant::now();
        s_pp.observe_pp_feedback(0x0027, Some(1), Some(0x000f), t0);
        let (cw0, _, next0) = s_pp.plan_pp_command(15, 0x0027, 1, 1.234567, t0);
        assert_eq!(cw0, 15);
        s_pp.pp_setpoint = next0;
        execute_state_action(&mut s_pp, "pdo.set_shaft", &json!({"shaft":"motor"})).unwrap();
        let (eff_pp, _, _) = s_pp.compute_effective_motion_commands(0x0027, 0.0);
        let (cw1, _, _) = s_pp.plan_pp_command(15, 0x0027, 1, eff_pp as f32, t0);
        assert_eq!(cw1, 15);
    }

    #[test]
    fn d_axis_current_works_across_closed_loop_modes_shaft_switch_waveform_and_zero() {
        let mut s = shaft_fixture(9, "N·m", 20.0);
        s.sdo_values
            .insert("actuator.ratedCurrentA".into(), json!(10.889));
        s.sdo_values
            .insert("actuator.maxCurrentA".into(), json!(33.234));

        execute_state_action(
            &mut s,
            "waveform.set",
            &json!({
                "target": {"shape":"square","amplitude":0.5,"offset":0.0,"frequencyHz":0.1,"dutyPct":50.0}
            }),
        )
        .unwrap();
        execute_state_action(&mut s, "waveform.toggle", &json!({"running":true})).unwrap();
        assert!(s.waveform_running);

        let full = execute_state_action(
            &mut s,
            "pdo.write",
            &json!({"writes":{"rxpdo.id_target":8.5}}),
        )
        .unwrap();
        assert!(
            s.waveform_running,
            "setting id_target alone must keep waveform running"
        );
        assert_eq!(full["modeHasId"], true);
        assert!((full["idSpan"].as_f64().unwrap() - 10.889).abs() < 1e-6);
        assert!((s.sysid_id_command(0.1) - 8.5).abs() < 1e-6);
        let pkt = s.build_host_command_preview_packet(0.1);
        let wire_id = f32::from_le_bytes([pkt[52], pkt[53], pkt[54], pkt[55]]);
        assert!((wire_id - 8.5).abs() < 1e-5);

        let motor_full =
            execute_state_action(&mut s, "pdo.set_shaft", &json!({"shaft":"motor"})).unwrap();
        assert!((motor_full["idSpan"].as_f64().unwrap() - 10.889).abs() < 1e-6);
        assert!((s.sysid_id_command(0.1) - 8.5).abs() < 1e-6);

        execute_state_action(
            &mut s,
            "pdo.write",
            &json!({"writes":{"rxpdo.id_target":50.0}}),
        )
        .unwrap();
        assert!((s.sysid_id_command(0.1) - 33.234).abs() < 1e-3);

        execute_state_action(&mut s, "pdo.zero", &json!({"expectedMode":9})).unwrap();
        assert_eq!(s.rxpdo_values["id_target"], 0.0);
        assert_eq!(s.sysid_id_command(0.1), 0.0);
    }

    #[test]
    fn switching_between_waveform_trajectory_and_manual_takes_over_without_stopping_first() {
        let mut s = shaft_fixture(9, "A", 1.0);
        s.rxpdo_values.insert("controlword".into(), json!(15));
        s.txpdo_values.insert("statusword".into(), 39.0);

        execute_state_action(
            &mut s,
            "waveform.set",
            &json!({
                "target": {"shape":"square","amplitude":5.0,"offset":1.0,"frequencyHz":0.1,"dutyPct":50.0}
            }),
        )
        .unwrap();
        execute_state_action(&mut s, "waveform.toggle", &json!({"running": true})).unwrap();
        assert!(s.waveform_running);
        assert!((s.compute_effective_motion_commands(39, 0.0).0 - 6.0).abs() < 1e-6);

        let fast = execute_state_action(
            &mut s,
            "pdo.write",
            &json!({
                "writes": {"rxpdo.target": 2.5, "rxpdo.velocity_ff": 0.0, "rxpdo.torque_ff": 0.0},
                "rampDurationS": 0.0
            }),
        )
        .unwrap();
        assert!(!s.waveform_running);
        assert!(!s.trajectory.running);
        assert!(!s.manual_ramp.running);
        assert_eq!(fast["waveforms"]["running"], false);
        assert!((s.compute_effective_motion_commands(39, 0.0).0 - 2.5).abs() < 1e-6);

        execute_state_action(
            &mut s,
            "trajectory.load",
            &json!({"name":"vel.csv","csvText":"t,vel_rad_s\n0.0,12.0\n1.0,12.0\n"}),
        )
        .unwrap();
        execute_state_action(&mut s, "trajectory.toggle", &json!({"running": true})).unwrap();
        assert!(s.trajectory.running);
        assert!(!s.waveform_running);
        assert!((s.compute_effective_motion_commands(39, 0.0).0 - 12.0).abs() < 1e-6);

        execute_state_action(
            &mut s,
            "pdo.write",
            &json!({"writes": {"rxpdo.id_target": 1.5}}),
        )
        .unwrap();
        assert!(s.trajectory.running);

        let fast_after_traj = execute_state_action(
            &mut s,
            "pdo.write",
            &json!({
                "writes": {"rxpdo.target": -3.0, "rxpdo.velocity_ff": 0.0, "rxpdo.torque_ff": 0.0},
                "rampDurationS": 0.0
            }),
        )
        .unwrap();
        assert!(!s.trajectory.running);
        assert!(!s.waveform_running);
        assert_eq!(fast_after_traj["trajectory"]["running"], false);
        assert!((s.compute_effective_motion_commands(39, 0.0).0 - (-3.0)).abs() < 1e-6);

        execute_state_action(&mut s, "waveform.toggle", &json!({"running": true})).unwrap();
        assert!(s.waveform_running);
        execute_state_action(&mut s, "trajectory.toggle", &json!({"running": true})).unwrap();
        assert!(s.trajectory.running);
        assert!(!s.waveform_running);
        execute_state_action(&mut s, "waveform.toggle", &json!({"running": true})).unwrap();
        assert!(s.waveform_running);
        assert!(!s.trajectory.running);

        execute_state_action(
            &mut s,
            "pdo.write",
            &json!({
                "writes": {"rxpdo.target": 0.0, "rxpdo.velocity_ff": 0.0, "rxpdo.torque_ff": 0.0},
                "rampDurationS": 2.0
            }),
        )
        .unwrap();
        assert!(!s.waveform_running);
        assert!(!s.trajectory.running);
        assert!(s.manual_ramp.running);
        assert!((s.manual_ramp.start_target - 6.0).abs() < 1e-6);
        assert!((s.manual_ramp.goal_target - 0.0).abs() < 1e-6);
    }
}
