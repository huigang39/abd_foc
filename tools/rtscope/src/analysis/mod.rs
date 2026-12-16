pub(crate) mod expr;
pub(crate) mod metrics;
pub(crate) mod moments;

use std::f64::consts::TAU;

#[derive(Clone, Debug, Default)]
pub struct Spectrum {
    pub freqs: Vec<f64>,
    pub mags: Vec<f64>,
}

pub fn spectrum(samples: &[f64], rate_hz: f64) -> Option<Spectrum> {
    if !rate_hz.is_finite() || rate_hz <= 0. || samples.len() < 2 {
        return None;
    }
    let samples = &samples[..samples.len().min(1 << 20)];
    let size = samples.len().next_power_of_two();
    let mut sum = 0.;
    let mut count = 0;
    for sample in samples.iter().filter(|v| v.is_finite()) {
        sum += *sample;
        count += 1;
    }
    if count < 2 {
        return None;
    }
    let mean = sum / count as f64;
    let mut re = vec![0.; size];
    let mut im = vec![0.; size];
    let mut window_sum = 0.;
    for (i, &value) in samples.iter().enumerate() {
        if value.is_finite() {
            let weight = 0.5 * (1. - (TAU * i as f64 / (samples.len() - 1) as f64).cos());
            re[i] = (value - mean) * weight;
            window_sum += weight;
        }
    }
    crate::spectrum_math::transform(&mut re, &mut im);
    let bins = size / 2;
    let mut freqs = Vec::with_capacity(bins);
    let mut mags = Vec::with_capacity(bins);
    let scale = if window_sum > 0.0 {
        2.0 / window_sum
    } else {
        0.0
    };
    for k in 0..bins {
        let magnitude = if k == 0 {
            mean.abs()
        } else {
            re[k].hypot(im[k]) * scale
        };
        freqs.push(k as f64 * rate_hz / size as f64);
        mags.push(magnitude);
    }
    Some(Spectrum { freqs, mags })
}

pub fn spectrum_db(spec: &Spectrum) -> Vec<f64> {
    spec.mags
        .iter()
        .map(|mag| {
            if *mag <= 0.0 {
                f64::NEG_INFINITY
            } else {
                20.0 * mag.log10()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_samples_do_not_compress_the_frequency_axis() {
        let samples: Vec<_> = (0..128)
            .map(|i| {
                if i % 5 == 1 {
                    f64::NAN
                } else {
                    (TAU * i as f64 / 16.).sin()
                }
            })
            .collect();
        let spec = spectrum(&samples, 128.).unwrap();
        let peak = spec
            .mags
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap()
            .0;
        assert_eq!(spec.freqs[peak], 8.);
        assert!((spec.mags[peak] - 1.).abs() < 0.02);
    }
}
