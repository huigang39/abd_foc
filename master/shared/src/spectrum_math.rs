mod fft;
pub use fft::transform;

use std::ops::Range;
use std::sync::OnceLock;

pub const FFT_SIZES: [usize; 9] = [64, 128, 256, 512, 1024, 2048, 4096, 8192, 16384];
const MAX_FFT_SEGMENTS: usize = 32;

struct CachedHann {
    window: Vec<f64>,
    gain: f64,
}

fn cached_hann_window(size: usize) -> Option<&'static CachedHann> {
    static CACHE: OnceLock<[CachedHann; 9]> = OnceLock::new();
    let idx = FFT_SIZES.iter().position(|&s| s == size)?;
    let table = CACHE.get_or_init(|| {
        FFT_SIZES.map(|n| {
            let window: Vec<f64> = (0..n)
                .map(|k| 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / n as f64).cos())
                .collect();
            let gain = 1.0 / window.iter().sum::<f64>();
            CachedHann { window, gain }
        })
    });
    Some(&table[idx])
}

fn estimate_sample_rate_hz(
    samples: &Range<usize>,
    timestamp: &impl Fn(usize) -> f64,
) -> Option<f64> {
    let n = samples.len();
    if n < 2 {
        return None;
    }
    let total_dur = timestamp(samples.end - 1) - timestamp(samples.start);
    if !total_dur.is_finite() || total_dur <= 0.0 {
        return None;
    }
    let avg_dt = total_dur / (n - 1) as f64;
    let probes = (n - 1).min(64);
    let step = ((n - 1) / probes).max(1);
    let mut dts = [0.0f64; 64];
    let mut count = 0usize;
    let mut idx = samples.start;
    while idx + 1 < samples.end && count < 64 {
        let dt = timestamp(idx + 1) - timestamp(idx);
        if dt.is_finite() && dt > 0.0 {
            dts[count] = dt;
            count += 1;
        }
        idx += step;
    }
    if count >= 8 {
        dts[..count].sort_by(f64::total_cmp);
        let median_dt = dts[count / 2];
        if median_dt > 0.0 && avg_dt > median_dt * 2.5 {
            return Some(1.0 / median_dt);
        }
    }
    Some(1.0 / avg_dt)
}

pub struct WindowFft {
    samples: Range<usize>,
    size: usize,
    bin_hz: f64,
    static_window: Option<&'static [f64]>,
    custom_window: Vec<f64>,
    gain: f64,
    real_buf: Vec<f64>,
    re: Vec<f64>,
    im: Vec<f64>,
}

impl WindowFft {
    pub fn new(
        samples: Range<usize>,
        size: usize,
        timestamp: impl Fn(usize) -> f64,
    ) -> Option<Self> {
        if samples.len() < 16 || !FFT_SIZES.contains(&size) {
            return None;
        }
        let fs = estimate_sample_rate_hz(&samples, &timestamp)?;
        if !fs.is_finite() || fs <= 0.0 {
            return None;
        }
        let count = samples.len().min(size);
        let (static_window, custom_window, gain) = if count == size
            && let Some(cached) = cached_hann_window(size)
        {
            (Some(cached.window.as_slice()), Vec::new(), cached.gain)
        } else {
            let window: Vec<_> = (0..count)
                .map(|k| 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / count as f64).cos())
                .collect();
            let gain = 1. / window.iter().sum::<f64>();
            (None, window, gain)
        };
        let half = size / 2;
        Some(Self {
            samples,
            size,
            bin_hz: fs / size as f64,
            static_window,
            custom_window,
            gain,
            real_buf: vec![0.; size],
            re: vec![0.; half],
            im: vec![0.; half],
        })
    }

    pub fn bin_hz(&self) -> f64 {
        self.bin_hz
    }

    pub fn nyquist(&self) -> f64 {
        self.bin_hz * (self.size / 2) as f64
    }

    pub fn spectrum(
        &mut self,
        sample: impl Fn(usize) -> Option<f64>,
    ) -> Option<(f64, Vec<[f64; 2]>)> {
        let mut sum = 0.0_f64;
        let mut valid = 0usize;
        for idx in self.samples.clone() {
            if let Some(v) = sample(idx)
                && v.is_finite()
            {
                sum += v;
                valid += 1;
            }
        }
        if valid == 0 {
            return None;
        }
        let mean = sum / valid as f64;
        let size = self.size;
        let window = self.static_window.unwrap_or(&self.custom_window);
        let count = window.len();
        let segments = self.samples.len().div_ceil(size).min(MAX_FFT_SEGMENTS);
        let mut points = vec![[0., 0.]; size / 2 + 1];
        points[0][1] = mean.abs();
        self.real_buf[count..].fill(0.0);
        for part in 0..segments {
            let offset =
                self.samples.start + part * (self.samples.len() - count) / (segments - 1).max(1);
            for (i, &weight) in window.iter().enumerate() {
                let raw = sample(offset + i).filter(|v| v.is_finite()).unwrap_or(mean);
                self.real_buf[i] = (raw - mean) * weight;
            }
            fft::accumulate_real_power(&self.real_buf, &mut self.re, &mut self.im, &mut points);
        }
        let inv_seg = 1.0 / segments as f64;
        let half = size / 2;
        for (k, point) in points.iter_mut().enumerate().skip(1) {
            let scale = if k == half { self.gain } else { 2. * self.gain };
            point[0] = k as f64 * self.bin_hz;
            point[1] = (point[1] * inv_seg).sqrt() * scale;
        }
        Some((mean, points))
    }

    pub fn spectrum_precomputed(
        &mut self,
        mean: f64,
        mut fill_segment: impl FnMut(usize, &mut [f64]),
    ) -> Vec<[f64; 2]> {
        let size = self.size;
        let window = self.static_window.unwrap_or(&self.custom_window);
        let count = window.len();
        let segments = self.samples.len().div_ceil(size).min(MAX_FFT_SEGMENTS);
        let mut points = vec![[0., 0.]; size / 2 + 1];
        points[0][1] = mean.abs();
        self.real_buf[count..].fill(0.0);
        for part in 0..segments {
            let offset =
                self.samples.start + part * (self.samples.len() - count) / (segments - 1).max(1);
            fill_segment(offset, &mut self.real_buf[..count]);
            for (slot, &weight) in self.real_buf[..count].iter_mut().zip(window.iter()) {
                *slot = (*slot - mean) * weight;
            }
            fft::accumulate_real_power(&self.real_buf, &mut self.re, &mut self.im, &mut points);
        }
        let inv_seg = 1.0 / segments as f64;
        let half = size / 2;
        for (k, point) in points.iter_mut().enumerate().skip(1) {
            let scale = if k == half { self.gain } else { 2. * self.gain };
            point[0] = k as f64 * self.bin_hz;
            point[1] = (point[1] * inv_seg).sqrt() * scale;
        }
        points
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{hint::black_box, time::Instant};

    #[test]
    #[ignore = "timing, run alone with --ignored --nocapture"]
    fn benchmark_window_fft() {
        let data: Vec<_> = (0..65536).map(|i| (0.3 * i as f64).sin()).collect();
        for size in [1024, 4096, 16384] {
            let mut window = WindowFft::new(0..data.len(), size, |i| i as f64 * 0.0001).unwrap();
            let mut run = || {
                black_box(window.spectrum(|i| Some(data[i])).unwrap());
            };
            run();
            let mut samples = [0; 11];
            for time in &mut samples {
                let start = Instant::now();
                for _ in 0..5 {
                    run();
                }
                *time = start.elapsed().as_nanos() / 5;
            }
            samples.sort_unstable();
            println!(
                "window_fft, 65536 samples, size {size}: {} us",
                samples[5] / 1000
            );
        }
    }
}
