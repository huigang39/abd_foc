use std::ops::Range;

pub const FFT_SIZES: [usize; 9] = [64, 128, 256, 512, 1024, 2048, 4096, 8192, 16384];

pub fn transform(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    if n != im.len() || n <= 1 || !n.is_power_of_two() {
        return;
    }
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while (j & bit) != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2usize;
    while len <= n {
        let half = len >> 1;
        let ang = -std::f64::consts::TAU / (len as f64);
        let wlen_re = ang.cos();
        let wlen_im = ang.sin();
        let mut i = 0usize;
        while i < n {
            let mut w_re = 1.0_f64;
            let mut w_im = 0.0_f64;
            for k in 0..half {
                let u_re = re[i + k];
                let u_im = im[i + k];
                let v_re = re[i + k + half] * w_re - im[i + k + half] * w_im;
                let v_im = re[i + k + half] * w_im + im[i + k + half] * w_re;
                re[i + k] = u_re + v_re;
                im[i + k] = u_im + v_im;
                re[i + k + half] = u_re - v_re;
                im[i + k + half] = u_im - v_im;
                let next_w_re = w_re * wlen_re - w_im * wlen_im;
                w_im = w_re * wlen_im + w_im * wlen_re;
                w_re = next_w_re;
            }
            i += len;
        }
        len <<= 1;
    }
}

pub struct WindowFft {
    samples: Range<usize>,
    bin_hz: f64,
    window: Vec<f64>,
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
        let window: Vec<_> = (0..count)
            .map(|k| 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / count as f64).cos())
            .collect();
        let gain = 1. / window.iter().sum::<f64>();
        Some(Self {
            samples,
            bin_hz: fs / size as f64,
            window,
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
        let count = self.window.len();
        let segments = self.samples.len().div_ceil(size);
        let mut points = vec![[0., 0.]; size / 2 + 1];
        points[0][1] = mean.abs();
        for part in 0..segments {
            let offset =
                self.samples.start + part * (self.samples.len() - count) / (segments - 1).max(1);
            self.re[count..].fill(0.);
            self.im.fill(0.);
            for (i, weight) in self.window.iter().enumerate() {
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
