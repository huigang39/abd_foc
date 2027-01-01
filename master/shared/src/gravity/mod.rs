mod identification;
mod model;
mod pendulum;
mod runtime;

pub use identification::{
    FULL_TURN_BINS, GravityIdMode, GravityIdRunner, IdStepOutcome, MAX_FEEDBACK_GAP_S,
    POSITION_WINDOW_RAD, STOP_VELOCITY_RAD_S,
};
pub use model::{GravityModel, fit_single_pendulum};
pub use pendulum::Pendulum;
pub use runtime::{GravityRuntime, GravityStep};

pub struct GravityCompRunner {
    pub initial_effort: f64,
    pub elapsed_s: f64,
    pub max_velocity_rad_s: f64,
}

impl GravityCompRunner {
    pub fn new(initial_effort: f64, max_effort: f64) -> Self {
        let init = if initial_effort.is_finite() {
            initial_effort.clamp(-max_effort, max_effort)
        } else {
            0.0
        };
        Self {
            initial_effort: init,
            elapsed_s: 0.0,
            max_velocity_rad_s: 8.0,
        }
    }

    pub fn step(
        &mut self,
        dt_s: f64,
        model: GravityModel,
        damping: f64,
        max_effort: f64,
        pos_rad: Option<f64>,
        velocity_rad_s: f64,
    ) -> Result<f64, String> {
        let Some(pos) = pos_rad.filter(|v| v.is_finite()) else {
            return Err("位置反馈无效, 已停止重力补偿".into());
        };
        if !velocity_rad_s.is_finite() || velocity_rad_s.abs() > self.max_velocity_rad_s {
            return Err(format!(
                "速度超过保护阈值 ({velocity_rad_s:.2} rad/s), 已停止重力补偿"
            ));
        }
        self.elapsed_s += dt_s.clamp(0.0, 0.05);
        let ramp = (self.elapsed_s / 0.25).clamp(0.0, 1.0);
        let desired = model.effort_at(pos, velocity_rad_s, damping);
        let lim = max_effort.abs().max(0.1);
        let target = ((1.0 - ramp) * self.initial_effort + ramp * desired).clamp(-lim, lim);
        if !target.is_finite() {
            return Err("重力补偿输出异常".into());
        }
        Ok(target)
    }
}

#[cfg(test)]
mod tests;
