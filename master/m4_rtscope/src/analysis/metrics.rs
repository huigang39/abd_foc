use super::{Spectrum, spectrum};
use serde_json::{Value, json};
use std::f64::consts::TAU;

pub(crate) struct ChannelMetrics {
    count: usize,
    mean: f64,
    pub rms: f64,
    std_dev: f64,
    min: f64,
    max: f64,
    pub peak_to_peak: f64,
    p95_abs: f64,
}

pub(crate) fn compute_metrics(values: &[f64]) -> Option<ChannelMetrics> {
    let mut count = 0usize;
    let mut mean = 0.0_f64;
    let mut m2 = 0.0_f64;
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    let mut max_abs = 0.0_f64;
    let mut abs_vals = Vec::with_capacity(values.len());
    for &v in values {
        if !v.is_finite() {
            continue;
        }
        count += 1;
        let delta = v - mean;
        mean += delta / count as f64;
        m2 += delta * (v - mean);
        min = min.min(v);
        max = max.max(v);
        let a = v.abs();
        max_abs = max_abs.max(a);
        abs_vals.push(a);
    }
    if count == 0 {
        return None;
    }
    let rms = if max_abs > 0.0 {
        let inv = 1.0 / max_abs;
        let scaled_sq: f64 = abs_vals
            .iter()
            .map(|&a| {
                let s = a * inv;
                s * s
            })
            .sum();
        max_abs * (scaled_sq / count as f64).sqrt()
    } else {
        0.0
    };
    let variance = (m2 / count as f64).max(0.0);
    let p95_idx = ((count - 1) * 95) / 100;
    abs_vals.select_nth_unstable_by(p95_idx, f64::total_cmp);
    Some(ChannelMetrics {
        count,
        mean,
        rms,
        std_dev: variance.sqrt(),
        min,
        max,
        peak_to_peak: max - min,
        p95_abs: abs_vals[p95_idx],
    })
}

pub(crate) fn metrics_to_json(metrics: &ChannelMetrics, unit: &str) -> Value {
    json!({
        "count": metrics.count,
        "unit": unit,
        "mean": metrics.mean,
        "rms": metrics.rms,
        "std": metrics.std_dev,
        "min": metrics.min,
        "max": metrics.max,
        "peakToPeak": metrics.peak_to_peak,
        "p95Abs": metrics.p95_abs
    })
}

pub(crate) fn dominant_fft_peaks(values: &[f64], rate_hz: f64, top_n: usize) -> Value {
    let Some(spec) = spectrum(values, rate_hz) else {
        return json!([]);
    };
    spectrum_peaks(&spec, top_n)
}

pub(crate) fn spectrum_peaks(spec: &Spectrum, top_n: usize) -> Value {
    let mut bins: Vec<(f64, f64)> = spec
        .freqs
        .iter()
        .copied()
        .zip(spec.mags.iter().copied())
        .skip(1)
        .filter(|(f, m)| *f > 0.0 && m.is_finite())
        .collect();
    let count = top_n.max(1);
    let order = |a: &(f64, f64), b: &(f64, f64)| b.1.total_cmp(&a.1).then(a.0.total_cmp(&b.0));
    if count < bins.len() {
        bins.select_nth_unstable_by(count, order);
        bins.truncate(count);
    }
    bins.sort_unstable_by(order);
    Value::Array(
        bins.into_iter()
            .take(top_n.max(1))
            .map(|(freq, mag)| {
                json!({
                    "freqHz": freq,
                    "amplitude": mag,
                    "amplitudeDb": if mag > 0.0 { 20.0 * mag.log10() } else { -160.0 }
                })
            })
            .collect(),
    )
}

pub(crate) fn compute_tracking(
    reference: &[f64],
    measured: &[f64],
    time_s: &[f64],
    rate_hz: f64,
) -> Value {
    let mut errors = Vec::new();
    let mut ref_clean = Vec::new();
    let mut meas_clean = Vec::new();
    let mut t_clean = Vec::new();
    for ((&r, &m), &t) in reference.iter().zip(measured).zip(time_s) {
        if r.is_finite() && m.is_finite() && t.is_finite() {
            errors.push(r - m);
            ref_clean.push(r);
            meas_clean.push(m);
            t_clean.push(t);
        }
    }
    let Some(err_metrics) = compute_metrics(&errors) else {
        return Value::Null;
    };
    let mut result = json!({
        "samples": err_metrics.count,
        "rmse": err_metrics.rms,
        "meanError": err_metrics.mean,
        "p95AbsError": err_metrics.p95_abs,
        "maxAbsError": err_metrics.min.abs().max(err_metrics.max.abs())
    });

    if let Some(ref_spec) = spectrum(reference, rate_hz)
        && let Some((peak_idx, &peak_amp)) = ref_spec
            .mags
            .iter()
            .enumerate()
            .skip(1)
            .max_by(|a, b| a.1.total_cmp(b.1))
        && peak_amp > 1e-6
    {
        let freq = ref_spec.freqs[peak_idx];
        let ref_mean = ref_clean.iter().sum::<f64>() / ref_clean.len() as f64;
        let meas_mean = meas_clean.iter().sum::<f64>() / meas_clean.len() as f64;
        let (mut r_cos, mut r_sin, mut m_cos, mut m_sin) = (0.0, 0.0, 0.0, 0.0);
        let t0 = t_clean[0];
        for ((&r, &m), &t) in ref_clean.iter().zip(&meas_clean).zip(&t_clean) {
            let phase = TAU * freq * (t - t0);
            let (s, c) = phase.sin_cos();
            r_cos += (r - ref_mean) * c;
            r_sin += (r - ref_mean) * s;
            m_cos += (m - meas_mean) * c;
            m_sin += (m - meas_mean) * s;
        }
        let r_mag = r_cos.hypot(r_sin);
        let m_mag = m_cos.hypot(m_sin);
        if r_mag > 1e-9 {
            let gain = m_mag / r_mag;
            let gain_db = if gain > 0.0 {
                20.0 * gain.log10()
            } else {
                -160.0
            };
            let r_angle = r_sin.atan2(r_cos);
            let m_angle = m_sin.atan2(m_cos);
            let mut phase_deg = -(r_angle - m_angle).to_degrees();
            while phase_deg > 180.0 {
                phase_deg -= 360.0;
            }
            while phase_deg < -180.0 {
                phase_deg += 360.0;
            }
            result["fundamentalHz"] = json!(freq);
            result["gainRatio"] = json!(gain);
            result["gainDb"] = json!(gain_db);
            result["phaseDeg"] = json!(phase_deg);
        }
    }
    result
}
