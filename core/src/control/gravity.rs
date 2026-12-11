use crate::Sample;
use crate::actuator::{TorquePoint, torque_at_current};
use serde::{Deserialize, Serialize};

pub const UPDATE_HZ: u32 = 200;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GravityModel {
    pub sin_coeff: f64,
    pub cos_coeff: f64,
    pub bias: f64,
    pub fit_rms: f64,
    pub sample_count: usize,
}

impl GravityModel {
    pub fn amplitude(self) -> f64 {
        self.sin_coeff.hypot(self.cos_coeff)
    }

    pub fn zero_angle_rad(self) -> f64 {
        (-self.cos_coeff).atan2(self.sin_coeff)
    }

    pub fn effort_at(self, position_rad: f64, speed_rad_s: f64, damping: f64) -> f64 {
        self.sin_coeff * position_rad.sin() + self.cos_coeff * position_rad.cos()
            - damping * speed_rad_s
    }

    pub fn is_valid(self) -> bool {
        self.sin_coeff.is_finite()
            && self.cos_coeff.is_finite()
            && self.bias.is_finite()
            && self.amplitude() > 1e-6
    }
}

#[derive(Clone, Debug)]
pub struct GravityIdConfig {
    pub center_rad: f64,
    pub max_swing_rad: f64,
    pub ramp_speed_rad_s: f64,
    pub hold_s: f64,
    pub torque_curve: Vec<TorquePoint>,
    pub torque_per_amp: Option<f64>,
    pub use_torque_units: bool,
}

impl Default for GravityIdConfig {
    fn default() -> Self {
        Self {
            center_rad: 0.0,
            max_swing_rad: std::f64::consts::FRAC_PI_4,
            ramp_speed_rad_s: 0.25,
            hold_s: 1.2,
            torque_curve: Vec::new(),
            torque_per_amp: None,
            use_torque_units: true,
        }
    }
}

impl GravityIdConfig {
    pub fn validate(&self) -> Result<(), String> {
        if !self.center_rad.is_finite() {
            return Err("基准角度无效".into());
        }
        if !self.max_swing_rad.is_finite() || !(0.15..=2.8).contains(&self.max_swing_rad) {
            return Err("辨识摆角须在 9~160 deg 范围内".into());
        }
        if !self.ramp_speed_rad_s.is_finite() || !(0.05..=1.5).contains(&self.ramp_speed_rad_s) {
            return Err("摆动速度须在 0.05~1.5 rad/s 范围内".into());
        }
        if !self.hold_s.is_finite() || !(0.5..=5.0).contains(&self.hold_s) {
            return Err("驻留时间须在 0.5~5.0 s 范围内".into());
        }
        Ok(())
    }

    pub fn sample_effort(&self, sample: &Sample) -> Option<f64> {
        if self.use_torque_units {
            if let Some(load) = sample.load_torque_nm.filter(|v| v.is_finite()) {
                return Some(load);
            }
            if !self.torque_curve.is_empty() && sample.iq_a.is_finite() {
                let est = torque_at_current(&self.torque_curve, sample.iq_a);
                if est.is_finite() {
                    return Some(est);
                }
            }
            if let Some(kt) = self.torque_per_amp.filter(|v| v.is_finite() && *v > 0.0)
                && sample.iq_a.is_finite()
            {
                return Some(sample.iq_a * kt);
            }
            sample.electromagnetic_torque_nm.filter(|v| v.is_finite())
        } else {
            sample.iq_a.is_finite().then_some(sample.iq_a)
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct GravityCompConfig {
    pub model: GravityModel,
    pub damping: f64,
    pub max_effort: f64,
    pub max_speed_rad_s: f64,
}

impl Default for GravityCompConfig {
    fn default() -> Self {
        Self {
            model: GravityModel::default(),
            damping: 0.15,
            max_effort: 25.0,
            max_speed_rad_s: 8.0,
        }
    }
}

impl GravityCompConfig {
    pub fn validate(&self) -> Result<(), String> {
        if !self.model.is_valid() {
            return Err("请先完成重力辨识或填写有效的重力系数".into());
        }
        if !self.damping.is_finite() || !(0.0..=50.0).contains(&self.damping) {
            return Err("阻尼系数须在 0~50 范围内".into());
        }
        if !self.max_effort.is_finite() || !(0.1..=500.0).contains(&self.max_effort) {
            return Err("补偿上限须在 0.1~500 范围内".into());
        }
        if !self.max_speed_rad_s.is_finite() || !(0.5..=50.0).contains(&self.max_speed_rad_s) {
            return Err("保护转速上限须在 0.5~50 rad/s 范围内".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct GravityStatus {
    pub reference_rad: Option<f64>,
    pub identifying: bool,
    pub id_progress: f32,
    pub id_waypoint: usize,
    pub id_total_waypoints: usize,
    pub model: Option<GravityModel>,
    pub pending_model: Option<GravityModel>,
    pub holds: [[f64; 3]; 13],
    pub hold_count: usize,
    pub completed_sequence: u64,
    pub compensating: bool,
    pub current_effort: f64,
}

pub enum IdStepOutcome {
    Running(f64),
    Completed(GravityModel),
    Failed(String),
}

pub struct IdentificationRunner {
    config: GravityIdConfig,
    waypoints: [f64; 13],
    waypoint_index: usize,
    command_pos: f64,
    approach_dir: f64,
    hold_elapsed_s: f64,
    hold_pos_sum: f64,
    hold_effort_sum: f64,
    hold_count: usize,
    holds: Vec<(f64, f64, f64)>,
}

impl IdentificationRunner {
    pub fn new(config: GravityIdConfig) -> Self {
        let step = config.max_swing_rad / 3.0;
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
        let command_pos = config.center_rad;
        Self {
            config,
            waypoints,
            waypoint_index: 0,
            command_pos,
            approach_dir: 0.0,
            hold_elapsed_s: 0.0,
            hold_pos_sum: 0.0,
            hold_effort_sum: 0.0,
            hold_count: 0,
            holds: Vec::with_capacity(13),
        }
    }

    pub fn total_waypoints(&self) -> usize {
        self.waypoints.len()
    }

    pub fn waypoint_index(&self) -> usize {
        self.waypoint_index
    }

    pub fn holds(&self) -> &[(f64, f64, f64)] {
        &self.holds
    }

    pub fn progress(&self) -> f32 {
        let base = self.waypoint_index as f32;
        let sub = (self.hold_elapsed_s / self.config.hold_s).clamp(0.0, 1.0) as f32;
        ((base + sub) / self.waypoints.len() as f32).clamp(0.0, 1.0)
    }

    pub fn step(&mut self, dt: f64, sample: &Sample) -> IdStepOutcome {
        let dt = dt.clamp(0.0, 0.05);
        let Some(pos) = sample
            .position_rad
            .filter(|v| v.is_finite())
            .or_else(|| sample.output_position_rad.is_finite().then_some(sample.output_position_rad))
        else {
            return IdStepOutcome::Failed("位置反馈无效, 已中止重力辨识".into());
        };
        let speed_rad_s = sample.speed_rpm * std::f64::consts::TAU / 60.0;
        if !speed_rad_s.is_finite() || speed_rad_s.abs() > 3.5 {
            return IdStepOutcome::Failed(format!(
                "重力辨识速度超限 ({speed_rad_s:.2} rad/s), 已紧急停止"
            ));
        }
        let goal = self.config.center_rad + self.waypoints[self.waypoint_index];
        let diff = goal - self.command_pos;
        if diff.abs() > 1e-4 {
            self.approach_dir = diff.signum();
            let max_step = self.config.ramp_speed_rad_s * dt;
            self.command_pos += diff.clamp(-max_step, max_step);
            self.hold_elapsed_s = 0.0;
            self.hold_pos_sum = 0.0;
            self.hold_effort_sum = 0.0;
            self.hold_count = 0;
            return IdStepOutcome::Running(self.command_pos);
        }
        self.command_pos = goal;
        self.hold_elapsed_s += dt;
        if self.hold_elapsed_s >= self.config.hold_s * 0.45
            && let Some(effort) = self.config.sample_effort(sample)
        {
            self.hold_pos_sum += pos;
            self.hold_effort_sum += effort;
            self.hold_count += 1;
        }
        if self.hold_elapsed_s >= self.config.hold_s {
            if self.hold_count == 0 {
                return IdStepOutcome::Failed("驻留期间未采集到有效力矩或电流数据".into());
            }
            let mean_pos = self.hold_pos_sum / self.hold_count as f64;
            let mean_effort = self.hold_effort_sum / self.hold_count as f64;
            self.holds.push((mean_pos, mean_effort, self.approach_dir));
            self.waypoint_index += 1;
            self.approach_dir = 0.0;
            self.hold_elapsed_s = 0.0;
            self.hold_pos_sum = 0.0;
            self.hold_effort_sum = 0.0;
            self.hold_count = 0;
            if self.waypoint_index >= self.waypoints.len() {
                return match fit_single_pendulum(&self.holds) {
                    Ok(model) => IdStepOutcome::Completed(model),
                    Err(error) => IdStepOutcome::Failed(error),
                };
            }
        }
        IdStepOutcome::Running(self.command_pos)
    }
}

pub struct CompensationRunner {
    pub config: GravityCompConfig,
    pub pd_mode: bool,
    initial_effort: f64,
    elapsed_s: f64,
}

impl CompensationRunner {
    pub fn new(config: GravityCompConfig, initial_effort: f64, pd_mode: bool) -> Self {
        Self {
            config,
            pd_mode,
            initial_effort: if initial_effort.is_finite() {
                initial_effort.clamp(-config.max_effort, config.max_effort)
            } else {
                0.0
            },
            elapsed_s: 0.0,
        }
    }

    pub fn step(&mut self, dt: f64, sample: &Sample) -> Result<(f64, f64), String> {
        let Some(pos) = sample
            .position_rad
            .filter(|v| v.is_finite())
            .or_else(|| sample.output_position_rad.is_finite().then_some(sample.output_position_rad))
        else {
            return Err("位置反馈无效, 已停止重力补偿".into());
        };
        let speed_rad_s = sample.speed_rpm * std::f64::consts::TAU / 60.0;
        if !speed_rad_s.is_finite() || speed_rad_s.abs() > self.config.max_speed_rad_s {
            return Err(format!(
                "转速超过保护阈值 ({speed_rad_s:.2} rad/s), 已停止重力补偿"
            ));
        }
        self.elapsed_s += dt.clamp(0.0, 0.05);
        let ramp = (self.elapsed_s / 0.25).clamp(0.0, 1.0);
        let desired = if self.pd_mode {
            self.config.model.effort_at(pos, 0.0, 0.0)
        } else {
            self.config
                .model
                .effort_at(pos, speed_rad_s, self.config.damping)
        };
        let target = ((1.0 - ramp) * self.initial_effort + ramp * desired)
            .clamp(-self.config.max_effort, self.config.max_effort);
        if !target.is_finite() {
            return Err("重力补偿计算值无效".into());
        }
        Ok((pos, target))
    }
}

pub fn fit_single_pendulum(holds: &[(f64, f64, f64)]) -> Result<GravityModel, String> {
    let valid: Vec<(f64, f64, f64)> = holds
        .iter()
        .copied()
        .filter(|(angle, effort, dir)| angle.is_finite() && effort.is_finite() && dir.is_finite())
        .collect();
    if valid.len() < 5 {
        return Err("有效采样点不足, 无法拟合单摆重力模型".into());
    }
    let has_direction = valid.iter().any(|(_, _, d)| d.abs() > 0.1)
        && valid.iter().any(|(_, _, d)| *d > 0.1)
        && valid.iter().any(|(_, _, d)| *d < -0.1);
    let (sin_coeff, cos_coeff, bias, coulomb) = if has_direction {
        let mut ata = [[0.0_f64; 4]; 4];
        let mut aty = [0.0_f64; 4];
        for &(angle, effort, dir) in &valid {
            let row = [angle.sin(), angle.cos(), 1.0, dir];
            for r in 0..4 {
                aty[r] += row[r] * effort;
                for c in 0..4 {
                    ata[r][c] += row[r] * row[c];
                }
            }
        }
        if let Some([s, c, b, f]) = solve_linear::<4>(ata, aty) {
            (s, c, b, f)
        } else {
            return Err("摆角跨度过小, 无法唯一定位单摆重心相位".into());
        }
    } else {
        let mut ata = [[0.0_f64; 3]; 3];
        let mut aty = [0.0_f64; 3];
        for &(angle, effort, _) in &valid {
            let row = [angle.sin(), angle.cos(), 1.0];
            for r in 0..3 {
                aty[r] += row[r] * effort;
                for c in 0..3 {
                    ata[r][c] += row[r] * row[c];
                }
            }
        }
        let [s, c, b] = solve_linear::<3>(ata, aty)
            .ok_or_else(|| "摆角跨度过小, 无法唯一定位单摆重心相位".to_owned())?;
        (s, c, b, 0.0)
    };
    let mut err_sq = 0.0;
    for &(angle, effort, dir) in &valid {
        let pred = sin_coeff * angle.sin() + cos_coeff * angle.cos() + bias + coulomb * dir;
        let diff = effort - pred;
        err_sq += diff * diff;
    }
    let fit_rms = (err_sq / valid.len() as f64).sqrt();
    Ok(GravityModel {
        sin_coeff,
        cos_coeff,
        bias,
        fit_rms,
        sample_count: valid.len(),
    })
}

fn solve_linear<const N: usize>(mut a: [[f64; N]; N], mut b: [f64; N]) -> Option<[f64; N]> {
    for col in 0..N {
        let mut pivot = col;
        for row in (col + 1)..N {
            if a[row][col].abs() > a[pivot][col].abs() {
                pivot = row;
            }
        }
        if !a[pivot][col].is_finite() || a[pivot][col].abs() < 1e-8 {
            return None;
        }
        if pivot != col {
            a.swap(col, pivot);
            b.swap(col, pivot);
        }
        let diag = a[col][col];
        let pivot_row = a[col];
        for row in (col + 1)..N {
            let factor = a[row][col] / diag;
            a[row][col] = 0.0;
            for (dst, src) in a[row][col + 1..].iter_mut().zip(&pivot_row[col + 1..]) {
                *dst -= factor * src;
            }
            b[row] -= factor * b[col];
        }
    }
    let mut x = [0.0_f64; N];
    for row in (0..N).rev() {
        let mut sum = b[row];
        for col in (row + 1)..N {
            sum -= a[row][col] * x[col];
        }
        x[row] = sum / a[row][row];
        if !x[row].is_finite() {
            return None;
        }
    }
    Some(x)
}

#[cfg(test)]
mod tests {
    use super::*;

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
            let angle = center + k as f64 * step;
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
}
