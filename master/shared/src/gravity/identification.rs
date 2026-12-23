use super::model::{GravityModel, fit_single_pendulum};
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GravityIdMode {
    #[default]
    FullTurn,
    Swing,
}

impl GravityIdMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FullTurn => "full_turn",
            Self::Swing => "swing",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "full_turn" => Some(Self::FullTurn),
            "swing" => Some(Self::Swing),
            _ => None,
        }
    }
}

pub enum IdStepOutcome {
    Running(f64),
    Completed(GravityModel),
    Failed(String),
}

const MAX_FOLLOW_ERROR_RAD: f64 = 0.048;
const SLOWDOWN_RAD: f64 = MAX_FOLLOW_ERROR_RAD * 0.5;
const MAX_LEAD_RAD: f64 = MAX_FOLLOW_ERROR_RAD * 0.75;
const PROGRESS_RAD: f64 = 0.0005;
const PROGRESS_TIMEOUT_S: f64 = 0.20;
pub const POSITION_WINDOW_RAD: f64 = 0.010;
pub const STOP_VELOCITY_RAD_S: f64 = 0.030;
pub const MAX_FEEDBACK_GAP_S: f64 = 0.050;
const SETTLE_TIMEOUT_S: f64 = 2.0;

pub const FULL_TURN_BINS: usize = 72;
const FULL_TURN_MIN_BINS: usize = 65;
const FULL_TURN_LEAD_MARGIN_RAD: f64 = 0.12;
const FULL_TURN_SETTLE_S: f64 = 0.10;

#[derive(Clone, Copy, Default)]
struct AngleBin {
    weight_s: f64,
    pos_sum: f64,
    effort_sum: f64,
}

struct SwingState {
    waypoints: [f64; 13],
    approach_dir: f64,
    ramp_elapsed_s: f64,
    at_goal_s: f64,
    stable_s: Option<f64>,
    hold_pos_sum: f64,
    hold_effort_sum: f64,
}

impl SwingState {
    fn reset_hold(&mut self) {
        self.stable_s = None;
        self.hold_pos_sum = 0.0;
        self.hold_effort_sum = 0.0;
    }
}

struct FullTurnState {
    accel_rad_s2: f64,
    sweep_start: f64,
    sweep_end: f64,
    decel_start: f64,
    stop_goal: f64,
    nominal_s: f64,
    command_vel: f64,
    elapsed_s: f64,
    at_goal_s: f64,
    settle_s: f64,
    swept_rad: f64,
    bins: [AngleBin; FULL_TURN_BINS],
}

enum RunnerKind {
    Swing(SwingState),
    FullTurn(Box<FullTurnState>),
}

pub struct GravityIdRunner {
    pub center_rad: f64,
    pub max_swing_rad: f64,
    pub ramp_velocity_rad_s: f64,
    pub hold_s: f64,
    waypoint_index: usize,
    command_pos: f64,
    progress_anchor: Option<f64>,
    no_progress_s: f64,
    kind: RunnerKind,
    pub holds: Vec<(f64, f64, f64)>,
}

impl GravityIdRunner {
    pub fn new(center_rad: f64, swing_deg: f64, ramp_velocity_rad_s: f64, hold_s: f64) -> Self {
        let max_swing_rad = swing_deg.clamp(10.0, 150.0).to_radians();
        let step = max_swing_rad / 3.0;
        let waypoints = [
            0.0,
            step,
            2.0 * step,
            3.0 * step,
            2.0 * step,
            step,
            0.0,
            -step,
            -2.0 * step,
            -3.0 * step,
            -2.0 * step,
            -step,
            0.0,
        ];
        Self {
            center_rad,
            max_swing_rad,
            ramp_velocity_rad_s: ramp_velocity_rad_s.clamp(0.05, 1.5),
            hold_s: hold_s.clamp(0.5, 5.0),
            waypoint_index: 0,
            command_pos: center_rad,
            progress_anchor: None,
            no_progress_s: 0.0,
            kind: RunnerKind::Swing(SwingState {
                waypoints,
                approach_dir: 0.0,
                ramp_elapsed_s: 0.0,
                at_goal_s: 0.0,
                stable_s: None,
                hold_pos_sum: 0.0,
                hold_effort_sum: 0.0,
            }),
            holds: Vec::with_capacity(13),
        }
    }

    pub fn full_turn(start_rad: f64, ramp_velocity_rad_s: f64) -> Self {
        let v_cruise = ramp_velocity_rad_s.clamp(0.05, 1.5);
        let accel_rad_s2 = (v_cruise / 0.6).max(0.4);
        let decel_dist = 0.5 * v_cruise * v_cruise / accel_rad_s2;
        let lead_in_rad = decel_dist + FULL_TURN_LEAD_MARGIN_RAD;
        let sweep_start = start_rad + lead_in_rad;
        let sweep_end = sweep_start + TAU;
        let decel_start = sweep_end + MAX_FOLLOW_ERROR_RAD;
        let stop_goal = decel_start + decel_dist;
        let nominal_s = (stop_goal - start_rad) / v_cruise + v_cruise / accel_rad_s2;
        Self {
            center_rad: start_rad,
            max_swing_rad: TAU,
            ramp_velocity_rad_s: v_cruise,
            hold_s: FULL_TURN_SETTLE_S,
            waypoint_index: 0,
            command_pos: start_rad,
            progress_anchor: None,
            no_progress_s: 0.0,
            kind: RunnerKind::FullTurn(Box::new(FullTurnState {
                accel_rad_s2,
                sweep_start,
                sweep_end,
                decel_start,
                stop_goal,
                nominal_s,
                command_vel: 0.0,
                elapsed_s: 0.0,
                at_goal_s: 0.0,
                settle_s: 0.0,
                swept_rad: 0.0,
                bins: [AngleBin::default(); FULL_TURN_BINS],
            })),
            holds: Vec::with_capacity(FULL_TURN_BINS),
        }
    }

    pub fn mode(&self) -> GravityIdMode {
        match self.kind {
            RunnerKind::FullTurn(_) => GravityIdMode::FullTurn,
            RunnerKind::Swing(_) => GravityIdMode::Swing,
        }
    }

    pub fn start_at(&mut self, pos: f64) -> Result<(), String> {
        if !pos.is_finite()
            || !self.center_rad.is_finite()
            || (pos - self.center_rad).abs() > POSITION_WINDOW_RAD
        {
            return Err(format!(
                "输出轴位置 {pos:.4} rad 偏离基准 {:.4} rad, 允许偏差 {POSITION_WINDOW_RAD:.3} rad, 请确认下垂姿态并重新采集基准位置",
                self.center_rad
            ));
        }
        self.command_pos = pos;
        Ok(())
    }

    fn check_progress(&mut self, dt_s: f64, pos: f64, lead: f64, dir: f64) -> bool {
        if lead < SLOWDOWN_RAD {
            self.progress_anchor = None;
            self.no_progress_s = 0.0;
            return true;
        }
        let anchor = self.progress_anchor.get_or_insert(pos);
        if (pos - *anchor) * dir >= PROGRESS_RAD {
            *anchor = pos;
            self.no_progress_s = 0.0;
        } else {
            self.no_progress_s += dt_s;
        }
        self.no_progress_s < PROGRESS_TIMEOUT_S
    }

    pub fn total_waypoints(&self) -> usize {
        match &self.kind {
            RunnerKind::Swing(s) => s.waypoints.len(),
            RunnerKind::FullTurn(_) => FULL_TURN_BINS,
        }
    }

    pub fn waypoint_index(&self) -> usize {
        self.waypoint_index
    }

    pub fn swept_deg(&self) -> f64 {
        match &self.kind {
            RunnerKind::FullTurn(s) => s.swept_rad.to_degrees(),
            RunnerKind::Swing(_) => 0.0,
        }
    }

    pub fn progress_pct(&self) -> u8 {
        match &self.kind {
            RunnerKind::Swing(s) => {
                let base = self.waypoint_index as f64;
                let sub = (s.stable_s.unwrap_or_default() / self.hold_s).clamp(0.0, 1.0);
                (((base + sub) / s.waypoints.len() as f64) * 100.0)
                    .round()
                    .clamp(0.0, 100.0) as u8
            }
            RunnerKind::FullTurn(s) => {
                let span = (s.stop_goal - self.center_rad).max(1e-6);
                let ratio = ((self.command_pos - self.center_rad) / span).clamp(0.0, 1.0);
                let settle_ratio = (s.settle_s / FULL_TURN_SETTLE_S).clamp(0.0, 1.0);
                (ratio * 98.0 + settle_ratio * 2.0)
                    .round()
                    .clamp(0.0, 100.0) as u8
            }
        }
    }

    pub fn step(
        &mut self,
        dt_s: f64,
        pos_rad: Option<f64>,
        velocity_rad_s: f64,
        effort: Option<f64>,
    ) -> IdStepOutcome {
        if !dt_s.is_finite() || dt_s <= 0.0 || dt_s > MAX_FEEDBACK_GAP_S {
            return IdStepOutcome::Failed("反馈时间间隔异常, 已中止\"重力辨识\"".into());
        }
        let Some(pos) = pos_rad.filter(|v| v.is_finite()) else {
            return IdStepOutcome::Failed("位置反馈无效, 已中止\"重力辨识\"".into());
        };
        if !velocity_rad_s.is_finite() || velocity_rad_s.abs() > 3.5 {
            return IdStepOutcome::Failed(format!(
                "\"重力辨识\"速度超限 ({velocity_rad_s:.2} rad/s), 已紧急停止"
            ));
        }
        let Some(eff) = effort.filter(|v| v.is_finite()) else {
            return IdStepOutcome::Failed("电流或力矩反馈无效, 已中止\"重力辨识\"".into());
        };
        match self.kind {
            RunnerKind::Swing(_) => self.step_swing(dt_s, pos, velocity_rad_s, eff),
            RunnerKind::FullTurn(_) => self.step_full_turn(dt_s, pos, velocity_rad_s, eff),
        }
    }

    fn step_swing(&mut self, dt_s: f64, pos: f64, velocity_rad_s: f64, eff: f64) -> IdStepOutcome {
        let point = self.waypoint_index + 1;
        let (goal, approach_dir) = {
            let RunnerKind::Swing(ref mut st) = self.kind else {
                unreachable!();
            };
            let goal = self.center_rad + st.waypoints[self.waypoint_index];
            let diff = goal - self.command_pos;
            if diff != 0.0 && self.waypoint_index != 0 {
                st.approach_dir = diff.signum();
            }
            (goal, st.approach_dir)
        };
        let diff = goal - self.command_pos;
        let error = (self.command_pos - pos).abs();
        if error > MAX_FOLLOW_ERROR_RAD {
            return IdStepOutcome::Failed(format!(
                "\"重力辨识\"第 {point} 点跟随偏差超限, 指令 {:.4} rad, 反馈 {pos:.4} rad, 偏差 {error:.4} rad, 限值 {MAX_FOLLOW_ERROR_RAD:.3} rad, 已中止",
                self.command_pos
            ));
        }
        let lead = (self.command_pos - pos) * approach_dir;
        if !self.check_progress(dt_s, pos, lead, approach_dir) {
            return IdStepOutcome::Failed(format!(
                "\"重力辨识\"第 {point} 点跟随不足, 已减速, 连续 {PROGRESS_TIMEOUT_S:.2} s 向目标移动不足 {PROGRESS_RAD:.4} rad, 位置偏差 {error:.4} rad, 反馈 {pos:.4} rad, 已中止"
            ));
        }
        let RunnerKind::Swing(ref mut st) = self.kind else {
            unreachable!();
        };
        if diff != 0.0 {
            st.ramp_elapsed_s += dt_s;
            let nominal_s = self.max_swing_rad / (3.0 * self.ramp_velocity_rad_s);
            if st.ramp_elapsed_s > nominal_s + SETTLE_TIMEOUT_S {
                return IdStepOutcome::Failed(format!(
                    "\"重力辨识\"第 {point} 点移动超时, 位置偏差 {error:.4} rad, 已中止"
                ));
            }
            let headroom = (MAX_LEAD_RAD - (self.command_pos - pos) * diff.signum()).max(0.0);
            let scale = (headroom / (MAX_LEAD_RAD - SLOWDOWN_RAD)).min(1.0);
            let step = (self.ramp_velocity_rad_s * scale * dt_s).min(headroom);
            let next = if diff.abs() <= step {
                goal
            } else {
                self.command_pos + step * diff.signum()
            };
            if (next - pos).abs() > MAX_FOLLOW_ERROR_RAD {
                return IdStepOutcome::Failed(format!(
                    "\"重力辨识\"第 {point} 点下一指令超出跟随偏差限值, 已中止"
                ));
            }
            self.command_pos = next;
            return IdStepOutcome::Running(next);
        }

        st.at_goal_s += dt_s;
        if st.at_goal_s > self.hold_s + SETTLE_TIMEOUT_S {
            return IdStepOutcome::Failed(format!(
                "\"重力辨识\"第 {point} 点等待稳定超时, 位置偏差 {error:.4} rad, 速度 {velocity_rad_s:.4} rad/s, 已中止"
            ));
        }
        if error > POSITION_WINDOW_RAD || velocity_rad_s.abs() > STOP_VELOCITY_RAD_S {
            st.reset_hold();
            return IdStepOutcome::Running(goal);
        }

        let Some(before) = st.stable_s.replace(0.0) else {
            return IdStepOutcome::Running(goal);
        };
        let elapsed = (before + dt_s).min(self.hold_s);
        st.stable_s = Some(elapsed);
        let sample_start = self.hold_s * 0.45;
        let weight = (elapsed - before.max(sample_start)).max(0.0);
        st.hold_pos_sum += weight * pos;
        st.hold_effort_sum += weight * eff;
        if elapsed >= self.hold_s {
            let duration = self.hold_s - sample_start;
            self.holds.push((
                st.hold_pos_sum / duration,
                st.hold_effort_sum / duration,
                st.approach_dir,
            ));
            self.waypoint_index += 1;
            st.at_goal_s = 0.0;
            st.ramp_elapsed_s = 0.0;
            st.approach_dir = 0.0;
            st.reset_hold();
            let done = self.waypoint_index >= st.waypoints.len();
            self.progress_anchor = None;
            self.no_progress_s = 0.0;
            if done {
                return match fit_single_pendulum(&self.holds) {
                    Ok(model) if model.is_valid() => IdStepOutcome::Completed(model),
                    Ok(_) => IdStepOutcome::Failed("重力辨识模型无效, 已放弃本次结果".into()),
                    Err(e) => IdStepOutcome::Failed(e),
                };
            }
        }
        IdStepOutcome::Running(self.command_pos)
    }

    fn step_full_turn(
        &mut self,
        dt_s: f64,
        pos: f64,
        velocity_rad_s: f64,
        eff: f64,
    ) -> IdStepOutcome {
        let error = (self.command_pos - pos).abs();
        if error > MAX_FOLLOW_ERROR_RAD {
            return IdStepOutcome::Failed(format!(
                "整圈重力辨识跟随偏差超限, 指令 {:.4} rad, 反馈 {pos:.4} rad, 偏差 {error:.4} rad, 限值 {MAX_FOLLOW_ERROR_RAD:.3} rad, 已中止",
                self.command_pos
            ));
        }
        let lead = self.command_pos - pos;
        if !self.check_progress(dt_s, pos, lead, 1.0) {
            return IdStepOutcome::Failed(format!(
                "整圈重力辨识跟随不足, 已减速, 连续 {PROGRESS_TIMEOUT_S:.2} s 推进不足 {PROGRESS_RAD:.4} rad, 位置偏差 {error:.4} rad, 反馈 {pos:.4} rad, 已中止"
            ));
        }

        let min_sample_velocity = (self.ramp_velocity_rad_s * 0.15).min(0.02);
        let RunnerKind::FullTurn(ref mut st) = self.kind else {
            unreachable!();
        };
        st.swept_rad = st.swept_rad.max((pos - st.sweep_start).clamp(0.0, TAU));
        if pos >= st.sweep_start
            && pos < st.sweep_end
            && self.command_pos <= st.decel_start
            && velocity_rad_s >= min_sample_velocity
        {
            let rel = pos - st.sweep_start;
            let idx = ((rel / TAU) * FULL_TURN_BINS as f64).floor() as usize;
            if idx < FULL_TURN_BINS {
                let bin = &mut st.bins[idx];
                let was_empty = bin.weight_s == 0.0;
                bin.weight_s += dt_s;
                bin.pos_sum += dt_s * pos;
                bin.effort_sum += dt_s * eff;
                if was_empty {
                    self.waypoint_index += 1;
                }
            }
        }

        let rem = st.stop_goal - self.command_pos;
        if rem > 0.0 {
            st.elapsed_s += dt_s;
            let timeout_s = st.nominal_s * 3.0 + 10.0;
            if st.elapsed_s > timeout_s {
                return IdStepOutcome::Failed(format!(
                    "整圈重力辨识运动超时, 位置偏差 {error:.4} rad, 已中止"
                ));
            }
            let v_brake = (2.0 * st.accel_rad_s2 * rem).sqrt();
            let v_profile = (st.command_vel + st.accel_rad_s2 * dt_s)
                .min(self.ramp_velocity_rad_s)
                .min(v_brake);
            let headroom = (MAX_LEAD_RAD - lead).max(0.0);
            let scale = (headroom / (MAX_LEAD_RAD - SLOWDOWN_RAD)).min(1.0);
            let step = (v_profile * scale * dt_s).min(headroom);
            let next = if rem <= step {
                st.command_vel = 0.0;
                st.stop_goal
            } else {
                st.command_vel = step / dt_s;
                self.command_pos + step
            };
            if (next - pos).abs() > MAX_FOLLOW_ERROR_RAD {
                return IdStepOutcome::Failed(
                    "整圈重力辨识下一指令超出跟随偏差限值, 已中止".into(),
                );
            }
            self.command_pos = next;
            return IdStepOutcome::Running(next);
        }

        st.at_goal_s += dt_s;
        if st.at_goal_s > SETTLE_TIMEOUT_S {
            return IdStepOutcome::Failed(format!(
                "整圈重力辨识结束等待停稳超时, 位置偏差 {error:.4} rad, 速度 {velocity_rad_s:.4} rad/s, 已中止"
            ));
        }
        if error > POSITION_WINDOW_RAD || velocity_rad_s.abs() > STOP_VELOCITY_RAD_S {
            st.settle_s = 0.0;
            return IdStepOutcome::Running(st.stop_goal);
        }
        st.settle_s += dt_s;
        if st.settle_s < FULL_TURN_SETTLE_S {
            return IdStepOutcome::Running(st.stop_goal);
        }

        self.holds.clear();
        for bin in &st.bins {
            if bin.weight_s > 0.0 {
                self.holds.push((
                    bin.pos_sum / bin.weight_s,
                    bin.effort_sum / bin.weight_s,
                    1.0,
                ));
            }
        }
        if self.holds.len() < FULL_TURN_MIN_BINS {
            return IdStepOutcome::Failed(format!(
                "整圈重力辨识有效角度覆盖不足 ({}/{FULL_TURN_BINS}), 请降低辨识速度后重试",
                self.holds.len()
            ));
        }
        match fit_single_pendulum(&self.holds) {
            Ok(model) if model.is_valid() => IdStepOutcome::Completed(model),
            Ok(_) => IdStepOutcome::Failed("重力辨识模型无效, 已放弃本次结果".into()),
            Err(e) => IdStepOutcome::Failed(e),
        }
    }
}

#[cfg(test)]
mod tests;
