use super::model::{GravityModel, fit_single_pendulum};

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
pub const STOP_SPEED_RAD_S: f64 = 0.030;
pub const MAX_FEEDBACK_GAP_S: f64 = 0.050;
const SETTLE_TIMEOUT_S: f64 = 2.0;

pub struct GravityIdRunner {
    pub center_rad: f64,
    pub max_swing_rad: f64,
    pub ramp_speed_rad_s: f64,
    pub hold_s: f64,
    waypoints: [f64; 13],
    waypoint_index: usize,
    command_pos: f64,
    approach_dir: f64,
    ramp_elapsed_s: f64,
    progress_anchor: Option<f64>,
    no_progress_s: f64,
    at_goal_s: f64,
    stable_s: Option<f64>,
    hold_pos_sum: f64,
    hold_effort_sum: f64,
    pub holds: Vec<(f64, f64, f64)>,
}

impl GravityIdRunner {
    pub fn new(center_rad: f64, swing_deg: f64, ramp_speed_rad_s: f64, hold_s: f64) -> Self {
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
            ramp_speed_rad_s: ramp_speed_rad_s.clamp(0.05, 1.5),
            hold_s: hold_s.clamp(0.5, 5.0),
            waypoints,
            waypoint_index: 0,
            command_pos: center_rad,
            approach_dir: 0.0,
            ramp_elapsed_s: 0.0,
            progress_anchor: None,
            no_progress_s: 0.0,
            at_goal_s: 0.0,
            stable_s: None,
            hold_pos_sum: 0.0,
            hold_effort_sum: 0.0,
            holds: Vec::with_capacity(13),
        }
    }

    pub fn start_at(&mut self, pos: f64) -> Result<(), String> {
        if !pos.is_finite()
            || !self.center_rad.is_finite()
            || (pos - self.center_rad).abs() > POSITION_WINDOW_RAD
        {
            return Err(format!(
                "输出轴位置 {pos:.4} rad 偏离基准 {:.4} rad，允许偏差 {POSITION_WINDOW_RAD:.3} rad，请确认下垂姿态并重新采集基准位置",
                self.center_rad
            ));
        }
        self.command_pos = pos;
        Ok(())
    }

    fn reset_hold(&mut self) {
        self.stable_s = None;
        self.hold_pos_sum = 0.0;
        self.hold_effort_sum = 0.0;
    }

    fn check_progress(&mut self, dt_s: f64, pos: f64, lead: f64) -> bool {
        if lead < SLOWDOWN_RAD {
            self.progress_anchor = None;
            self.no_progress_s = 0.0;
            return true;
        }
        let anchor = self.progress_anchor.get_or_insert(pos);
        if (pos - *anchor) * self.approach_dir >= PROGRESS_RAD {
            *anchor = pos;
            self.no_progress_s = 0.0;
        } else {
            self.no_progress_s += dt_s;
        }
        self.no_progress_s < PROGRESS_TIMEOUT_S
    }

    pub fn total_waypoints(&self) -> usize {
        self.waypoints.len()
    }

    pub fn waypoint_index(&self) -> usize {
        self.waypoint_index
    }

    pub fn progress_pct(&self) -> u8 {
        let base = self.waypoint_index as f64;
        let sub = (self.stable_s.unwrap_or_default() / self.hold_s).clamp(0.0, 1.0);
        (((base + sub) / self.waypoints.len() as f64) * 100.0)
            .round()
            .clamp(0.0, 100.0) as u8
    }

    pub fn step(
        &mut self,
        dt_s: f64,
        pos_rad: Option<f64>,
        speed_rad_s: f64,
        effort: Option<f64>,
    ) -> IdStepOutcome {
        if !dt_s.is_finite() || dt_s <= 0.0 || dt_s > MAX_FEEDBACK_GAP_S {
            return IdStepOutcome::Failed("反馈时间间隔异常，已中止重力辨识".into());
        }
        let Some(pos) = pos_rad.filter(|v| v.is_finite()) else {
            return IdStepOutcome::Failed("位置反馈无效，已中止重力辨识".into());
        };
        if !speed_rad_s.is_finite() || speed_rad_s.abs() > 3.5 {
            return IdStepOutcome::Failed(format!(
                "重力辨识速度超限 ({speed_rad_s:.2} rad/s)，已紧急停止"
            ));
        }
        let Some(eff) = effort.filter(|v| v.is_finite()) else {
            return IdStepOutcome::Failed("电流或力矩反馈无效，已中止重力辨识".into());
        };
        let point = self.waypoint_index + 1;
        let goal = self.center_rad + self.waypoints[self.waypoint_index];
        let diff = goal - self.command_pos;
        let error = (self.command_pos - pos).abs();
        if error > MAX_FOLLOW_ERROR_RAD {
            return IdStepOutcome::Failed(format!(
                "重力辨识第 {point} 点跟随偏差超限，指令 {:.4} rad，反馈 {pos:.4} rad，偏差 {error:.4} rad，限值 {MAX_FOLLOW_ERROR_RAD:.3} rad，已中止",
                self.command_pos
            ));
        }
        if diff != 0.0 && self.waypoint_index != 0 {
            self.approach_dir = diff.signum();
        }
        let lead = (self.command_pos - pos) * self.approach_dir;
        if !self.check_progress(dt_s, pos, lead) {
            return IdStepOutcome::Failed(format!(
                "重力辨识第 {point} 点跟随不足，已减速，连续 {PROGRESS_TIMEOUT_S:.2} s 向目标移动不足 {PROGRESS_RAD:.4} rad，位置偏差 {error:.4} rad，反馈 {pos:.4} rad，已中止"
            ));
        }
        if diff != 0.0 {
            self.ramp_elapsed_s += dt_s;
            let nominal_s = self.max_swing_rad / (3.0 * self.ramp_speed_rad_s);
            if self.ramp_elapsed_s > nominal_s + SETTLE_TIMEOUT_S {
                return IdStepOutcome::Failed(format!(
                    "重力辨识第 {point} 点移动超时，位置偏差 {error:.4} rad，已中止"
                ));
            }
            let headroom = (MAX_LEAD_RAD - (self.command_pos - pos) * diff.signum()).max(0.0);
            let scale = (headroom / (MAX_LEAD_RAD - SLOWDOWN_RAD)).min(1.0);
            let step = (self.ramp_speed_rad_s * scale * dt_s).min(headroom);
            let next = if diff.abs() <= step {
                goal
            } else {
                self.command_pos + step * diff.signum()
            };
            if (next - pos).abs() > MAX_FOLLOW_ERROR_RAD {
                return IdStepOutcome::Failed(format!(
                    "重力辨识第 {point} 点下一指令超出跟随偏差限值，已中止"
                ));
            }
            self.command_pos = next;
            return IdStepOutcome::Running(next);
        }

        self.at_goal_s += dt_s;
        if self.at_goal_s > self.hold_s + SETTLE_TIMEOUT_S {
            return IdStepOutcome::Failed(format!(
                "重力辨识第 {point} 点等待稳定超时，位置偏差 {error:.4} rad，速度 {speed_rad_s:.4} rad/s，已中止"
            ));
        }
        if error > POSITION_WINDOW_RAD || speed_rad_s.abs() > STOP_SPEED_RAD_S {
            self.reset_hold();
            return IdStepOutcome::Running(goal);
        }

        let Some(before) = self.stable_s.replace(0.0) else {
            return IdStepOutcome::Running(goal);
        };
        let elapsed = (before + dt_s).min(self.hold_s);
        self.stable_s = Some(elapsed);
        let sample_start = self.hold_s * 0.45;
        let weight = (elapsed - before.max(sample_start)).max(0.0);
        self.hold_pos_sum += weight * pos;
        self.hold_effort_sum += weight * eff;
        if elapsed >= self.hold_s {
            let duration = self.hold_s - sample_start;
            self.holds.push((
                self.hold_pos_sum / duration,
                self.hold_effort_sum / duration,
                self.approach_dir,
            ));
            self.waypoint_index += 1;
            self.at_goal_s = 0.0;
            self.ramp_elapsed_s = 0.0;
            self.progress_anchor = None;
            self.no_progress_s = 0.0;
            self.approach_dir = 0.0;
            self.reset_hold();
            if self.waypoint_index >= self.waypoints.len() {
                return match fit_single_pendulum(&self.holds) {
                    Ok(model) if model.is_valid() => IdStepOutcome::Completed(model),
                    Ok(_) => IdStepOutcome::Failed("重力辨识模型无效，已放弃本次结果".into()),
                    Err(e) => IdStepOutcome::Failed(e),
                };
            }
        }
        IdStepOutcome::Running(self.command_pos)
    }
}

#[cfg(test)]
mod tests;
