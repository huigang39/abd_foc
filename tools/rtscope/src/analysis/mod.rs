use std::f64::consts::PI;

pub const FFT_POINTS: [usize; 10] = [128, 256, 512, 1024, 2048, 4096, 8192, 16384, 32768, 65536];
pub const DEFAULT_FFT_POINTS: usize = 512;

#[derive(Clone, Debug, Default)]
pub struct Spectrum {
    pub freqs: Vec<f64>,
    pub mags: Vec<f64>,
}

pub fn next_pow2(len: usize) -> usize {
    let mut size = 1usize;
    while size < len {
        size <<= 1;
    }
    size
}

fn hann_coefficients(len: usize) -> Vec<f64> {
    (0..len)
        .map(|index| 0.5 * (1.0 - ((2.0 * PI * index as f64) / (len - 1) as f64).cos()))
        .collect()
}

pub fn hann(samples: &[f64]) -> Vec<f64> {
    let n = samples.len();
    if n <= 1 {
        return samples.to_vec();
    }
    let coefficients = hann_coefficients(n);
    samples
        .iter()
        .zip(&coefficients)
        .map(|(sample, w)| sample * w)
        .collect()
}

fn transform(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut bits = 0usize;
    while (1usize << bits) < n {
        bits += 1;
    }
    for i in 0..n {
        let reversed = (0..bits).fold(0usize, |acc, bit| {
            acc | (((i >> bit) & 1) << (bits - 1 - bit))
        });
        if reversed > i {
            re.swap(i, reversed);
            im.swap(i, reversed);
        }
    }
    let mut width = 2usize;
    while width <= n {
        let step = width / 2;
        let angle = -2.0 * PI / width as f64;
        for start in (0..n).step_by(width) {
            for offset in 0..step {
                let twiddle = offset as f64 * angle;
                let cos = twiddle.cos();
                let sin = twiddle.sin();
                let even = start + offset;
                let odd = even + step;
                let temp_re = re[odd] * cos - im[odd] * sin;
                let temp_im = re[odd] * sin + im[odd] * cos;
                re[odd] = re[even] - temp_re;
                im[odd] = im[even] - temp_im;
                re[even] += temp_re;
                im[even] += temp_im;
            }
        }
        width <<= 1;
    }
}

pub fn spectrum(samples: &[f64], rate_hz: f64) -> Option<Spectrum> {
    if !rate_hz.is_finite()
        || rate_hz <= 0.0
        || samples.len() < 2
        || samples.iter().any(|s| !s.is_finite())
    {
        return None;
    }
    let size = next_pow2(samples.len()).min(1 << 20);
    if size < 2 {
        return None;
    }
    let length = size.min(samples.len());
    let coefficients = hann_coefficients(length);
    let window_sum: f64 = coefficients.iter().sum();
    let mean = samples[..length].iter().sum::<f64>() / length as f64;
    let mut re = vec![0.0f64; size];
    let mut im = vec![0.0f64; size];
    for (index, sample) in samples[..length].iter().enumerate() {
        re[index] = (sample - mean) * coefficients[index];
    }
    transform(&mut re, &mut im);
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


