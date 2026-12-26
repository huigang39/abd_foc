use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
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

    pub fn effort_at(self, position_rad: f64, velocity_rad_s: f64, damping: f64) -> f64 {
        self.sin_coeff * position_rad.sin() + self.cos_coeff * position_rad.cos()
            - damping * velocity_rad_s
    }

    pub fn is_valid(self) -> bool {
        self.sin_coeff.is_finite()
            && self.cos_coeff.is_finite()
            && self.bias.is_finite()
            && self.amplitude() > 1e-6
    }
}

pub fn fit_single_pendulum(holds: &[(f64, f64, f64)]) -> Result<GravityModel, String> {
    let valid: Vec<(f64, f64, f64)> = holds
        .iter()
        .copied()
        .filter(|(a, e, d)| a.is_finite() && e.is_finite() && d.is_finite())
        .collect();
    if valid.len() < 5 {
        return Err("有效采样点不足, 无法拟合单摆重力模型".into());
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
            .ok_or_else(|| "摆角跨度过小, 无法唯一定位单摆重心相位".to_owned())?;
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
