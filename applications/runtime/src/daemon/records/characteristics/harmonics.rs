//! Fold the recorded torque into one cycle of each selected order. These
//! are measured points, independent of the coefficients stored by the drive.
use super::{Sample, TAU, ripple_direction};
use serde_json::{Value, json};

const BINS: usize = 120;

pub(super) fn identify(samples: &[Sample]) -> Value {
    json!({
        "motor20": fold(samples, |s| Some(20. * s.x)),
        "output2": fold(samples, |s| s.output.map(|x| 2. * x)),
    })
}

fn fold(samples: &[Sample], angle: impl Fn(&Sample) -> Option<f64>) -> Value {
    let mut bins = [[(0., 0u32); BINS]; 2];
    for sample in samples {
        let Some(dir) = ripple_direction(sample) else {
            continue;
        };
        let Some(x) = angle(sample).filter(|x| x.is_finite()) else {
            continue;
        };
        let b = (x.rem_euclid(TAU) / TAU * BINS as f64) as usize;
        let (sum, n) = &mut bins[dir][b.min(BINS - 1)];
        *sum += sample.y;
        *n += 1;
    }
    let mut rows = Vec::new();
    for (i, (&(a, n), &(b, m))) in bins[0].iter().zip(&bins[1]).enumerate() {
        if n > 0 && m > 0 {
            rows.push([
                (i as f64 + 0.5) * TAU / BINS as f64,
                a / n as f64,
                b / m as f64,
            ]);
        }
    }
    if rows.len() < BINS * 9 / 10 {
        return Value::Null;
    }
    let count = rows.len() as f64;
    let mean = |i: usize| rows.iter().map(|v| v[i]).sum::<f64>() / count;
    let center = (mean(1) + mean(2)) / 2.;
    let points: Vec<_> = rows
        .iter()
        .map(|&[x, a, b]| [x, (a + b) / 2. - center])
        .collect();
    // Estimate the recorded fundamental with a separate intercept per
    // direction. Centering the basis also handles gaps in angular coverage.
    let c = rows.iter().map(|p| p[0].cos()).sum::<f64>() / count;
    let s = rows.iter().map(|p| p[0].sin()).sum::<f64>() / count;
    let (mut cc, mut ss, mut cs) = (0., 0., 0.);
    let mut rhs = [[0.; 2]; 2];
    for &[x, a, b] in &rows {
        let (sin, cos) = x.sin_cos();
        let (u, v) = (cos - c, sin - s);
        cc += u * u;
        ss += v * v;
        cs += u * v;
        for (totals, y) in rhs.iter_mut().zip([a, b]) {
            totals[0] += u * y;
            totals[1] += v * y;
        }
    }
    let det = cc * ss - cs * cs;
    if det <= 1e-9 {
        return Value::Null;
    }
    let [f, r] = rhs.map(|[u, v]| [(ss * u - cs * v) / det, (cc * v - cs * u) / det]);
    json!({"points":points, "forward":f[0].hypot(f[1]), "reverse":r[0].hypot(r[1]),
        "cos":(f[0]+r[0])/2., "sin":(f[1]+r[1])/2.})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independent_encoder_orders_require_both_passes_and_real_angles() {
        let mut samples = Vec::new();
        for (phase, n, sign) in [(1, 36_000, 1.), (3, 30_000, -1.)] {
            for i in 0..n {
                let o = sign * TAU * i as f64 / n as f64 + 0.4;
                let m = 51. * o + 0.6;
                samples.push(Sample {
                    t: i as f64 * 0.001,
                    phase,
                    progress: if phase == 1 { 12. } else { 61. },
                    x: m,
                    output: Some(o),
                    y: 0.5 * sign + 0.03 * (20. * m).cos() - 0.02 * (2. * o).sin(),
                });
            }
        }
        let all = identify(&samples);
        assert!((all["output2"]["sin"].as_f64().unwrap() + 0.02).abs() < 0.0001);
        assert!((all["motor20"]["cos"].as_f64().unwrap() - 0.03).abs() < 0.0001);
        assert!(identify(&samples[..36_000])["motor20"].is_null());
        for sample in &mut samples {
            sample.output = None;
        }
        assert!(identify(&samples)["output2"].is_null());
    }
}
