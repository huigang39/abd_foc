use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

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

pub enum IdStepOutcome {
    Running(f64),
    Completed(GravityModel),
    Failed(String),
}

pub struct GravityIdRunner {
    pub center_rad: f64,
    pub max_swing_rad: f64,
    pub ramp_speed_rad_s: f64,
    pub hold_s: f64,
    waypoints: [f64; 13],
    waypoint_index: usize,
    command_pos: f64,
    approach_dir: f64,
    hold_elapsed_s: f64,
    hold_pos_sum: f64,
    hold_effort_sum: f64,
    hold_count: usize,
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

    pub fn progress_pct(&self) -> u8 {
        let base = self.waypoint_index as f64;
        let sub = (self.hold_elapsed_s / self.hold_s).clamp(0.0, 1.0);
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
        let dt = dt_s.clamp(0.0, 0.05);
        let Some(pos) = pos_rad.filter(|v| v.is_finite()) else {
            return IdStepOutcome::Failed("位置反馈无效，已中止重力辨识".into());
        };
        if !speed_rad_s.is_finite() || speed_rad_s.abs() > 3.5 {
            return IdStepOutcome::Failed(format!(
                "重力辨识速度超限 ({speed_rad_s:.2} rad/s)，已紧急停止"
            ));
        }
        let goal = self.center_rad + self.waypoints[self.waypoint_index];
        let diff = goal - self.command_pos;
        if diff.abs() > 1e-4 {
            self.approach_dir = diff.signum();
            let max_step = self.ramp_speed_rad_s * dt;
            self.command_pos += diff.clamp(-max_step, max_step);
            self.hold_elapsed_s = 0.0;
            self.hold_pos_sum = 0.0;
            self.hold_effort_sum = 0.0;
            self.hold_count = 0;
            return IdStepOutcome::Running(self.command_pos);
        }
        self.command_pos = goal;
        self.hold_elapsed_s += dt;
        if self.hold_elapsed_s >= self.hold_s * 0.45
            && let Some(eff) = effort.filter(|v| v.is_finite())
        {
            self.hold_pos_sum += pos;
            self.hold_effort_sum += eff;
            self.hold_count += 1;
        }
        if self.hold_elapsed_s >= self.hold_s {
            if self.hold_count == 0 {
                return IdStepOutcome::Failed("驻留期间未采集到有效电流或力矩反馈".into());
            }
            let mean_pos = self.hold_pos_sum / self.hold_count as f64;
            let mean_eff = self.hold_effort_sum / self.hold_count as f64;
            self.holds.push((mean_pos, mean_eff, self.approach_dir));
            self.waypoint_index += 1;
            self.approach_dir = 0.0;
            self.hold_elapsed_s = 0.0;
            self.hold_pos_sum = 0.0;
            self.hold_effort_sum = 0.0;
            self.hold_count = 0;
            if self.waypoint_index >= self.waypoints.len() {
                return match fit_single_pendulum(&self.holds) {
                    Ok(model) => IdStepOutcome::Completed(model),
                    Err(e) => IdStepOutcome::Failed(e),
                };
            }
        }
        IdStepOutcome::Running(self.command_pos)
    }
}

pub struct GravityCompRunner {
    pub initial_effort: f64,
    pub elapsed_s: f64,
    pub max_speed_rad_s: f64,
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
            max_speed_rad_s: 8.0,
        }
    }

    pub fn step(
        &mut self,
        dt_s: f64,
        model: GravityModel,
        damping: f64,
        max_effort: f64,
        pos_rad: Option<f64>,
        speed_rad_s: f64,
    ) -> Result<f64, String> {
        let Some(pos) = pos_rad.filter(|v| v.is_finite()) else {
            return Err("位置反馈无效，已停止重力补偿".into());
        };
        if !speed_rad_s.is_finite() || speed_rad_s.abs() > self.max_speed_rad_s {
            return Err(format!(
                "速度超过保护阈值 ({speed_rad_s:.2} rad/s)，已停止重力补偿"
            ));
        }
        self.elapsed_s += dt_s.clamp(0.0, 0.05);
        let ramp = (self.elapsed_s / 0.25).clamp(0.0, 1.0);
        let desired = model.effort_at(pos, speed_rad_s, damping);
        let lim = max_effort.abs().max(0.1);
        let target = ((1.0 - ramp) * self.initial_effort + ramp * desired).clamp(-lim, lim);
        if !target.is_finite() {
            return Err("重力补偿输出异常".into());
        }
        Ok(target)
    }
}

pub struct GravityRuntime {
    pub reference_rad: Option<f64>,
    pub swing_deg: f64,
    pub ramp_speed_rad_s: f64,
    pub hold_s: f64,
    pub damping: f64,
    pub max_effort: f64,
    pub manual_sin: f64,
    pub manual_cos: f64,
    pub model: Option<GravityModel>,
    pub pending_model: Option<GravityModel>,
    pub id_runner: Option<GravityIdRunner>,
    pub comp_runner: Option<GravityCompRunner>,
    pub current_effort: f64,
    pub saved_mode: Option<i8>,
}

impl Default for GravityRuntime {
    fn default() -> Self {
        Self {
            reference_rad: None,
            swing_deg: 45.0,
            ramp_speed_rad_s: 0.25,
            hold_s: 1.2,
            damping: 0.15,
            max_effort: 10.0,
            manual_sin: 0.0,
            manual_cos: 0.0,
            model: None,
            pending_model: None,
            id_runner: None,
            comp_runner: None,
            current_effort: 0.0,
            saved_mode: None,
        }
    }
}

impl GravityRuntime {
    pub fn active_model(&self) -> Option<GravityModel> {
        let candidate = GravityModel {
            sin_coeff: self.manual_sin,
            cos_coeff: self.manual_cos,
            bias: self.model.map_or(0.0, |m| m.bias),
            fit_rms: self.model.map_or(0.0, |m| m.fit_rms),
            sample_count: self.model.map_or(0, |m| m.sample_count),
        };
        if candidate.is_valid() {
            Some(candidate)
        } else {
            self.model.filter(|m| m.is_valid())
        }
    }

    pub fn to_json(&self, effort_unit: &str) -> Value {
        let phase = if self.id_runner.is_some() {
            "identifying"
        } else if self.pending_model.is_some() {
            "pending_confirm"
        } else if self.comp_runner.is_some() {
            "compensating"
        } else {
            "idle"
        };
        let (progress_pct, wp, total_wp) = if let Some(ref r) = self.id_runner {
            (
                r.progress_pct(),
                (r.waypoint_index() + 1).min(r.total_waypoints()),
                r.total_waypoints(),
            )
        } else {
            (0, 0, 13)
        };
        let shown_model = self.pending_model.or_else(|| self.active_model());
        let ref_txt = match self.reference_rad {
            Some(r) => format!("{:.1} deg ({r:.3} rad)", r.to_degrees()),
            None => "未采集".to_owned(),
        };
        let damping_unit = if effort_unit == "A" {
            "A·s/rad"
        } else {
            "N·m·s/rad"
        };
        let summary_txt = if let Some(m) = shown_model {
            if m.sample_count > 0 {
                format!(
                    "重力幅值 {:.3} {effort_unit} · 下垂零位 {:.1} deg · 拟合误差 {:.3} {effort_unit}",
                    m.amplitude(),
                    m.zero_angle_rad().to_degrees(),
                    m.fit_rms
                )
            } else {
                format!(
                    "重力幅值 {:.3} {effort_unit} · 下垂零位 {:.1} deg",
                    m.amplitude(),
                    m.zero_angle_rad().to_degrees()
                )
            }
        } else {
            String::new()
        };

        json!({
            "phase": phase,
            "hasReference": self.reference_rad.is_some(),
            "referenceRad": self.reference_rad,
            "referenceText": ref_txt,
            "swingDeg": self.swing_deg,
            "rampSpeedRadS": self.ramp_speed_rad_s,
            "holdSeconds": self.hold_s,
            "progressPct": progress_pct,
            "waypoint": wp,
            "totalWaypoints": total_wp,
            "hasModel": self.active_model().is_some(),
            "sinCoeff": self.manual_sin,
            "cosCoeff": self.manual_cos,
            "damping": self.damping,
            "dampingUnit": damping_unit,
            "maxEffort": self.max_effort,
            "currentEffort": self.current_effort,
            "effortUnit": effort_unit,
            "summaryText": summary_txt
        })
    }
}

pub fn fit_single_pendulum(holds: &[(f64, f64, f64)]) -> Result<GravityModel, String> {
    let valid: Vec<(f64, f64, f64)> = holds
        .iter()
        .copied()
        .filter(|(a, e, d)| a.is_finite() && e.is_finite() && d.is_finite())
        .collect();
    if valid.len() < 5 {
        return Err("有效采样点不足，无法拟合单摆重力模型".into());
    }
    let has_dir = valid.iter().any(|(_, _, d)| *d > 0.1) && valid.iter().any(|(_, _, d)| *d < -0.1);
    let (sin_coeff, cos_coeff, bias, coulomb) = if has_dir {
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
        let [s, c, b, f] = solve_linear::<4>(ata, aty)
            .ok_or_else(|| "摆角跨度过小，无法唯一定位单摆重心相位".to_owned())?;
        (s, c, b, f)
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
            .ok_or_else(|| "摆角跨度过小，无法唯一定位单摆重心相位".to_owned())?;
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
}
