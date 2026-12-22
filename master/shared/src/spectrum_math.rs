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

pub struct WindowFft {
    samples: Range<usize>,
    bin_hz: f64,
    static_window: Option<&'static [f64]>,
    custom_window: Vec<f64>,
    gain: f64,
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
        let duration = timestamp(samples.end - 1) - timestamp(samples.start);
        if !duration.is_finite() || duration <= 0. {
            return None;
        }
        let fs = (samples.len() - 1) as f64 / duration;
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
        Some(Self {
            samples,
            bin_hz: fs / size as f64,
            static_window,
            custom_window,
            gain,
            re: vec![0.; size],
            im: vec![0.; size],
        })
    }

    pub fn bin_hz(&self) -> f64 {
        self.bin_hz
    }
    pub fn nyquist(&self) -> f64 {
        self.bin_hz * (self.re.len() / 2) as f64
    }

    pub fn spectrum(
        &mut self,
        sample: impl Fn(usize) -> Option<f64>,
    ) -> Option<(f64, Vec<[f64; 2]>)> {
        let values = |i| sample(i).filter(|v| v.is_finite());
        let mut mean = 0.;
        let mut valid = 0usize;
        for value in self.samples.clone().filter_map(values) {
            valid += 1;
            mean += (value - mean) / valid as f64;
        }
        if valid == 0 {
            return None;
        }
        let size = self.re.len();
        let window = self.static_window.unwrap_or(&self.custom_window);
        let count = window.len();
        let segments = self.samples.len().div_ceil(size).min(MAX_FFT_SEGMENTS);
        let mut points = vec![[0., 0.]; size / 2 + 1];
        points[0][1] = mean.abs();
        for part in 0..segments {
            let offset =
                self.samples.start + part * (self.samples.len() - count) / (segments - 1).max(1);
            self.re[count..].fill(0.);
            self.im.fill(0.);
            for (i, weight) in window.iter().enumerate() {
                self.re[i] = (values(offset + i).unwrap_or(mean) - mean) * weight;
            }
            transform(&mut self.re, &mut self.im);
            for (k, point) in points.iter_mut().enumerate().skip(1) {
                point[1] += self.re[k] * self.re[k] + self.im[k] * self.im[k];
            }
        }
        for (k, point) in points.iter_mut().enumerate().skip(1) {
            let scale = if k == size / 2 {
                self.gain
            } else {
                2. * self.gain
            };
            point[0] = k as f64 * self.bin_hz;
            point[1] = (point[1] / segments as f64).sqrt() * scale;
        }
        Some((mean, points))
    }
}

#[cfg(test)]
mod tests;
