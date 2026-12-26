use super::audio_stream::{SOUND_PCM_SAMPLE_RATE_HZ, ulaw_encode};
use super::playback::SoundAxisMode;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;
use std::hash::{Hash, Hasher};

pub const ACOUSTIC_MIN_HZ: f64 = 80.0;
pub const ACOUSTIC_MAX_HZ: f64 = 7200.0;
pub const ACOUSTIC_MIN_POINTS: usize = 16;
pub const ACOUSTIC_MAX_POINTS: usize = 64;
pub const ACOUSTIC_MAX_BANDS: usize = 12;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcousticTargetCurve {
    Flat,
    #[default]
    Natural,
    Vocal,
}

impl AcousticTargetCurve {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Flat => "flat",
            Self::Natural => "natural",
            Self::Vocal => "vocal",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Flat => "平直",
            Self::Natural => "自然",
            Self::Vocal => "人声",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "flat" | "linear" => Some(Self::Flat),
            "natural" | "warm" | "music" | "balanced" => Some(Self::Natural),
            "vocal" | "voice" | "clarity" => Some(Self::Vocal),
            _ => None,
        }
    }

    pub fn target_db_at(self, hz: f64) -> f64 {
        let hz = hz.clamp(40.0, 8000.0);
        let log_f = hz.ln();
        let sub_roll = if hz < 150.0 {
            -6.0 * ((150.0 - hz) / 80.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
        match self {
            Self::Flat => sub_roll,
            Self::Natural => {
                let d_warm = (log_f - 320.0_f64.ln()) / 0.55;
                let warm = 1.6 * (-0.5 * d_warm * d_warm).exp();
                let d_harsh = (log_f - 3100.0_f64.ln()) / 0.42;
                let de_harsh = -1.6 * (-0.5 * d_harsh * d_harsh).exp();
                let d_air = (log_f - 5400.0_f64.ln()) / 0.35;
                let air = 0.6 * (-0.5 * d_air * d_air).exp();
                sub_roll + warm + de_harsh + air
            }
            Self::Vocal => {
                let lo_cut = if hz < 210.0 {
                    -3.5 * ((210.0 - hz) / 110.0).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let d_pres = (log_f - 2200.0_f64.ln()) / 0.52;
                let presence = 2.4 * (-0.5 * d_pres * d_pres).exp();
                let d_body = (log_f - 450.0_f64.ln()) / 0.45;
                let body = 0.8 * (-0.5 * d_body * d_body).exp();
                lo_cut + presence + body
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcousticSweepConfig {
    pub start_hz: f64,
    pub end_hz: f64,
    pub points: usize,
    pub step_ms: u32,
    pub guard_ms: u32,
    pub noise_floor_ms: u32,
    pub amplitude_a: f64,
    pub axis_mode: SoundAxisMode,
    pub target_curve: AcousticTargetCurve,
    pub max_boost_db: f64,
    pub max_cut_db: f64,
}

impl Default for AcousticSweepConfig {
    fn default() -> Self {
        Self {
            start_hz: 120.0,
            end_hz: 6400.0,
            points: 36,
            step_ms: 120,
            guard_ms: 20,
            noise_floor_ms: 350,
            amplitude_a: 0.45,
            axis_mode: SoundAxisMode::D,
            target_curve: AcousticTargetCurve::Natural,
            max_boost_db: 7.5,
            max_cut_db: 14.0,
        }
    }
}

impl AcousticSweepConfig {
    pub fn clamped(self) -> Self {
        let start = if self.start_hz.is_finite() {
            self.start_hz.clamp(ACOUSTIC_MIN_HZ, 1200.0)
        } else {
            120.0
        };
        let end = if self.end_hz.is_finite() {
            self.end_hz
                .clamp((start * 2.0).max(1000.0), ACOUSTIC_MAX_HZ)
        } else {
            6400.0
        };
        Self {
            start_hz: start,
            end_hz: end,
            points: self.points.clamp(ACOUSTIC_MIN_POINTS, ACOUSTIC_MAX_POINTS),
            step_ms: self.step_ms.clamp(70, 250),
            guard_ms: self.guard_ms.clamp(10, 60),
            noise_floor_ms: self.noise_floor_ms.clamp(150, 800),
            amplitude_a: if self.amplitude_a.is_finite() {
                self.amplitude_a.clamp(0.05, 5.0)
            } else {
                0.45
            },
            axis_mode: self.axis_mode,
            target_curve: self.target_curve,
            max_boost_db: if self.max_boost_db.is_finite() {
                self.max_boost_db.clamp(0.0, 12.0)
            } else {
                7.5
            },
            max_cut_db: if self.max_cut_db.is_finite() {
                self.max_cut_db.clamp(0.0, 18.0)
            } else {
                14.0
            },
        }
    }

    pub fn frequencies(&self) -> Vec<f64> {
        let cfg = self.clamped();
        let n = cfg.points;
        let ratio = cfg.end_hz / cfg.start_hz;
        (0..n)
            .map(|i| {
                let frac = if n > 1 {
                    i as f64 / (n - 1) as f64
                } else {
                    0.0
                };
                cfg.start_hz * ratio.powf(frac)
            })
            .collect()
    }

    pub fn total_duration_s(&self) -> f64 {
        let cfg = self.clamped();
        let total_ms = u64::from(cfg.noise_floor_ms)
            + (cfg.points as u64) * u64::from(cfg.step_ms + cfg.guard_ms);
        total_ms as f64 / 1000.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcousticSweepPoint {
    pub hz: f64,
    pub raw_dbfs: f64,
    pub rel_db: f64,
    pub noise_dbfs: f64,
    pub snr_db: f64,
    pub thd_pct: f64,
    pub comp_db: f64,
    pub predicted_db: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcousticResonancePeak {
    pub hz: f64,
    pub prominence_db: f64,
    pub rel_db: f64,
    pub q: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcousticBandKind {
    Peaking,
    LowShelf,
    HighShelf,
    HighPass,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcousticBiquadBand {
    pub kind: AcousticBandKind,
    pub fc_hz: f64,
    pub q: f64,
    pub gain_db: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BiquadCoeffs {
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
}

impl BiquadCoeffs {
    pub const fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
        }
    }

    pub fn from_band(band: AcousticBiquadBand, fs: f64) -> Self {
        let fs = fs.max(8000.0);
        let q = band.q.clamp(0.25, 12.0);
        let w0 = TAU * (band.fc_hz / fs).clamp(0.0005, 0.45);
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * q);
        match band.kind {
            AcousticBandKind::HighPass => {
                let a0 = 1.0 + alpha;
                Self {
                    b0: ((1.0 + cos_w0) * 0.5) / a0,
                    b1: (-(1.0 + cos_w0)) / a0,
                    b2: ((1.0 + cos_w0) * 0.5) / a0,
                    a1: (-2.0 * cos_w0) / a0,
                    a2: (1.0 - alpha) / a0,
                }
            }
            AcousticBandKind::Peaking => {
                if band.gain_db.abs() < 0.05 {
                    return Self::identity();
                }
                let a = 10.0_f64.powf(band.gain_db.clamp(-24.0, 24.0) / 40.0);
                let a0 = 1.0 + alpha / a;
                Self {
                    b0: (1.0 + alpha * a) / a0,
                    b1: (-2.0 * cos_w0) / a0,
                    b2: (1.0 - alpha * a) / a0,
                    a1: (-2.0 * cos_w0) / a0,
                    a2: (1.0 - alpha / a) / a0,
                }
            }
            AcousticBandKind::LowShelf => {
                if band.gain_db.abs() < 0.05 {
                    return Self::identity();
                }
                let a = 10.0_f64.powf(band.gain_db.clamp(-24.0, 24.0) / 40.0);
                let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
                let a0 = (a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
                Self {
                    b0: (a * ((a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha)) / a0,
                    b1: (2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0)) / a0,
                    b2: (a * ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha)) / a0,
                    a1: (-2.0 * ((a - 1.0) + (a + 1.0) * cos_w0)) / a0,
                    a2: ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha) / a0,
                }
            }
            AcousticBandKind::HighShelf => {
                if band.gain_db.abs() < 0.05 {
                    return Self::identity();
                }
                let a = 10.0_f64.powf(band.gain_db.clamp(-24.0, 24.0) / 40.0);
                let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
                let a0 = (a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
                Self {
                    b0: (a * ((a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha)) / a0,
                    b1: (-2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0)) / a0,
                    b2: (a * ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha)) / a0,
                    a1: (2.0 * ((a - 1.0) - (a + 1.0) * cos_w0)) / a0,
                    a2: ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha) / a0,
                }
            }
        }
    }

    pub fn magnitude_db_at(&self, hz: f64, fs: f64) -> f64 {
        let w = TAU * (hz / fs.max(8000.0)).clamp(0.0001, 0.499);
        let (sin1, cos1) = w.sin_cos();
        let (sin2, cos2) = (2.0 * w).sin_cos();
        let nr = self.b0 + self.b1 * cos1 + self.b2 * cos2;
        let ni = -(self.b1 * sin1 + self.b2 * sin2);
        let dr = 1.0 + self.a1 * cos1 + self.a2 * cos2;
        let di = -(self.a1 * sin1 + self.a2 * sin2);
        let num_sq = nr * nr + ni * ni;
        let den_sq = (dr * dr + di * di).max(1e-24);
        10.0 * (num_sq / den_sq).max(1e-12).log10()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcousticCompFilter {
    #[serde(default)]
    pub bands: Vec<AcousticBiquadBand>,
    #[serde(default)]
    pub makeup_gain_db: f64,
}

impl AcousticCompFilter {
    pub fn is_empty(&self) -> bool {
        self.bands.is_empty() && self.makeup_gain_db.abs() < 0.05
    }

    pub fn signature(&self) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.bands.len().hash(&mut h);
        for b in &self.bands {
            b.kind.hash(&mut h);
            ((b.fc_hz * 10.0).round() as i64).hash(&mut h);
            ((b.q * 100.0).round() as i64).hash(&mut h);
            ((b.gain_db * 100.0).round() as i64).hash(&mut h);
        }
        ((self.makeup_gain_db * 100.0).round() as i64).hash(&mut h);
        h.finish()
    }

    pub fn magnitude_db_at(&self, hz: f64, fs: f64) -> f64 {
        let mut total = self.makeup_gain_db;
        for &band in &self.bands {
            total += BiquadCoeffs::from_band(band, fs).magnitude_db_at(hz, fs);
        }
        total
    }

    pub fn gain_linear_at(&self, hz: f64, fs: f64) -> f64 {
        let db = self.magnitude_db_at(hz, fs).clamp(-18.0, 12.0);
        10.0_f64.powf(db / 20.0)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcousticProfile {
    pub motor_key: String,
    pub motor_label: String,
    pub calibrated_at_ms: u64,
    pub sample_rate_hz: u32,
    pub axis_mode: String,
    pub amplitude_a: f64,
    pub target_curve: AcousticTargetCurve,
    pub max_boost_db: f64,
    pub max_cut_db: f64,
    pub points: Vec<AcousticSweepPoint>,
    pub resonances: Vec<AcousticResonancePeak>,
    pub filter: AcousticCompFilter,
    pub flatness_before_db: f64,
    pub flatness_after_db: f64,
    pub avg_snr_db: f64,
    pub simulated: bool,
    pub valid: bool,
}

impl AcousticProfile {
    #[allow(clippy::too_many_arguments)]
    pub fn from_sweep(
        motor_key: String,
        motor_label: String,
        calibrated_at_ms: u64,
        sample_rate_hz: u32,
        cfg: AcousticSweepConfig,
        raw_points: Vec<AcousticSweepPoint>,
        simulated: bool,
    ) -> Self {
        let cfg = cfg.clamped();
        let mut profile = Self {
            motor_key,
            motor_label,
            calibrated_at_ms,
            sample_rate_hz: sample_rate_hz.max(8000),
            axis_mode: cfg.axis_mode.as_str().to_owned(),
            amplitude_a: cfg.amplitude_a,
            target_curve: cfg.target_curve,
            max_boost_db: cfg.max_boost_db,
            max_cut_db: cfg.max_cut_db,
            points: raw_points,
            resonances: Vec::new(),
            filter: AcousticCompFilter::default(),
            flatness_before_db: 0.0,
            flatness_after_db: 0.0,
            avg_snr_db: 0.0,
            simulated,
            valid: false,
        };
        profile.recompute_compensation(cfg.target_curve, cfg.max_boost_db, cfg.max_cut_db);
        profile
    }

    pub fn recompute_compensation(
        &mut self,
        target_curve: AcousticTargetCurve,
        max_boost_db: f64,
        max_cut_db: f64,
    ) {
        self.target_curve = target_curve;
        self.max_boost_db = if max_boost_db.is_finite() {
            max_boost_db.clamp(0.0, 12.0)
        } else {
            7.5
        };
        self.max_cut_db = if max_cut_db.is_finite() {
            max_cut_db.clamp(0.0, 18.0)
        } else {
            14.0
        };
        if self.points.is_empty() {
            self.resonances.clear();
            self.filter = AcousticCompFilter::default();
            self.flatness_before_db = 0.0;
            self.flatness_after_db = 0.0;
            self.avg_snr_db = 0.0;
            self.valid = false;
            return;
        }
        let fs = f64::from(self.sample_rate_hz.max(8000));
        let ref_db = compute_reference_dbfs(&self.points);
        for pt in &mut self.points {
            pt.rel_db = pt.raw_dbfs - ref_db;
        }
        let snrs: Vec<f64> = self.points.iter().map(|p| p.snr_db).collect();
        self.avg_snr_db = snrs.iter().sum::<f64>() / snrs.len().max(1) as f64;
        let good_pts = self.points.iter().filter(|p| p.snr_db >= 4.0).count();
        self.valid = good_pts >= (self.points.len() / 3).max(4);

        let smooth_narrow = fractional_octave_smooth(&self.points, 0.22);
        let smooth_broad = fractional_octave_smooth(&self.points, 0.70);
        self.resonances = detect_resonances(&self.points, &smooth_broad);

        let filter = fit_compensation_filter(
            &self.points,
            &smooth_narrow,
            &self.resonances,
            self.target_curve,
            self.max_boost_db,
            self.max_cut_db,
            fs,
        );

        for pt in &mut self.points {
            let comp = filter.magnitude_db_at(pt.hz, fs);
            pt.comp_db = comp;
            pt.predicted_db = pt.rel_db + comp;
        }
        self.flatness_before_db = compute_flatness_rms_db(&self.points, self.target_curve, false);
        self.flatness_after_db = compute_flatness_rms_db(&self.points, self.target_curve, true);
        self.filter = filter;
    }

    pub fn fingerprint(&self) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.motor_key.hash(&mut h);
        self.calibrated_at_ms.hash(&mut h);
        self.target_curve.hash(&mut h);
        ((self.max_boost_db * 10.0).round() as i64).hash(&mut h);
        ((self.max_cut_db * 10.0).round() as i64).hash(&mut h);
        self.points.len().hash(&mut h);
        self.filter.signature().hash(&mut h);
        h.finish()
    }
}

#[inline]
fn goertzel_windowed_rms(windowed: &[f64], w_sum: f64, fs: f64, target_hz: f64) -> f64 {
    if windowed.len() < 16
        || w_sum <= 1e-9
        || fs <= 0.0
        || target_hz <= 0.0
        || target_hz >= fs * 0.495
    {
        return 0.0;
    }
    let w_step = TAU * target_hz / fs;
    let cos_w = w_step.cos();
    let coeff = 2.0 * cos_w;
    let mut s1 = 0.0_f64;
    let mut s2 = 0.0_f64;
    for &xw in windowed {
        let s0 = xw + coeff * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    let mag_sq = (s1 * s1 + s2 * s2 - coeff * s1 * s2).max(0.0);
    let peak = 2.0 * mag_sq.sqrt() / w_sum;
    peak * std::f64::consts::FRAC_1_SQRT_2
}

fn hann_weights(m: usize) -> (Vec<f64>, f64) {
    let inv_m1 = 1.0 / (m - 1).max(1) as f64;
    let mut weights = Vec::with_capacity(m);
    let mut w_sum = 0.0_f64;
    for i in 0..m {
        let w = 0.5 * (1.0 - (TAU * i as f64 * inv_m1).cos());
        w_sum += w;
        weights.push(w);
    }
    (weights, w_sum)
}

#[inline]
fn apply_hann_f32(samples: &[f32], weights: &[f64], out: &mut Vec<f64>) {
    out.clear();
    out.reserve(samples.len());
    for (&sample, &w) in samples.iter().zip(weights.iter()) {
        let x = if sample.is_finite() {
            f64::from(sample)
        } else {
            0.0
        };
        out.push(x * w);
    }
}

pub fn goertzel_magnitude_rms(samples: &[f32], fs: f64, target_hz: f64) -> f64 {
    let m = samples.len();
    if m < 16 || fs <= 0.0 || target_hz <= 0.0 || target_hz >= fs * 0.495 {
        return 0.0;
    }
    let (weights, w_sum) = hann_weights(m);
    let mut windowed = Vec::with_capacity(m);
    apply_hann_f32(samples, &weights, &mut windowed);
    goertzel_windowed_rms(&windowed, w_sum, fs, target_hz)
}

pub fn measure_noise_floor_rms(samples: &[f32], fs: f64, freqs: &[f64]) -> Vec<f64> {
    if samples.len() < 64 {
        return vec![1e-5; freqs.len()];
    }
    let win = ((fs * 0.064).round() as usize).clamp(128, samples.len());
    let hop = (win / 2).max(64);
    let (weights, w_sum) = hann_weights(win);
    let mut windowed = Vec::with_capacity(win);
    let mut out = vec![0.0_f64; freqs.len()];
    let mut count = 0usize;
    let mut pos = 0usize;
    while pos + win <= samples.len() {
        let slice = &samples[pos..pos + win];
        apply_hann_f32(slice, &weights, &mut windowed);
        for (dst, &hz) in out.iter_mut().zip(freqs.iter()) {
            let r = goertzel_windowed_rms(&windowed, w_sum, fs, hz);
            *dst += r * r;
        }
        count += 1;
        pos += hop;
    }
    if count == 0 {
        let (full_w, full_sum) = hann_weights(samples.len());
        apply_hann_f32(samples, &full_w, &mut windowed);
        for (dst, &hz) in out.iter_mut().zip(freqs.iter()) {
            *dst = goertzel_windowed_rms(&windowed, full_sum, fs, hz).max(1e-6);
        }
    } else {
        for dst in &mut out {
            *dst = (*dst / count as f64).sqrt().max(1e-6);
        }
    }
    out
}

pub fn analyze_step_capture(
    samples: &[f32],
    fs: f64,
    hz: f64,
    noise_rms: f64,
) -> AcousticSweepPoint {
    let noise_rms = noise_rms.max(1e-6);
    let noise_dbfs = 20.0 * noise_rms.log10();
    if samples.len() < 64 {
        return AcousticSweepPoint {
            hz,
            raw_dbfs: noise_dbfs,
            rel_db: 0.0,
            noise_dbfs,
            snr_db: 0.0,
            thd_pct: 0.0,
            comp_db: 0.0,
            predicted_db: 0.0,
        };
    }

    let win = ((fs * 0.056).round() as usize).clamp(128, samples.len());
    let hop = ((fs * 0.014).round() as usize).max(64);
    let (weights, w_sum) = hann_weights(win);
    let mut windowed = Vec::with_capacity(win);
    let mut frames: Vec<(f64, f64, f64)> = Vec::new();
    let mut pos = 0usize;
    while pos + win <= samples.len() {
        let slice = &samples[pos..pos + win];
        apply_hann_f32(slice, &weights, &mut windowed);
        let m1 = goertzel_windowed_rms(&windowed, w_sum, fs, hz);
        let m2 = if hz * 2.0 < fs * 0.46 {
            goertzel_windowed_rms(&windowed, w_sum, fs, hz * 2.0)
        } else {
            0.0
        };
        let m3 = if hz * 3.0 < fs * 0.46 {
            goertzel_windowed_rms(&windowed, w_sum, fs, hz * 3.0)
        } else {
            0.0
        };
        frames.push((m1, m2, m3));
        pos += hop;
    }
    if frames.is_empty() {
        let m1 = goertzel_magnitude_rms(samples, fs, hz);
        let m2 = if hz * 2.0 < fs * 0.46 {
            goertzel_magnitude_rms(samples, fs, hz * 2.0)
        } else {
            0.0
        };
        let m3 = if hz * 3.0 < fs * 0.46 {
            goertzel_magnitude_rms(samples, fs, hz * 3.0)
        } else {
            0.0
        };
        frames.push((m1, m2, m3));
    }

    frames.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (m1, m2, m3) = if frames.len() >= 3 {
        let a = frames[1];
        let b = frames[2.min(frames.len() - 1)];
        (
            0.65 * a.0 + 0.35 * b.0,
            0.65 * a.1 + 0.35 * b.1,
            0.65 * a.2 + 0.35 * b.2,
        )
    } else if frames.len() == 2 {
        (
            0.5 * (frames[0].0 + frames[1].0),
            0.5 * (frames[0].1 + frames[1].1),
            0.5 * (frames[0].2 + frames[1].2),
        )
    } else {
        frames[0]
    };

    let raw_rms = m1.max(1e-7);
    let raw_dbfs_uncorrected = 20.0 * raw_rms.log10();
    let snr_db = (raw_dbfs_uncorrected - noise_dbfs).max(0.0);
    let clean_pow = (raw_rms * raw_rms - noise_rms * noise_rms).max(raw_rms * raw_rms * 0.04);
    let clean_dbfs = 20.0 * clean_pow.sqrt().max(1e-7).log10();
    let thd_pct = if raw_rms > noise_rms * 1.8 {
        (100.0 * (m2 * m2 + m3 * m3).sqrt() / raw_rms).clamp(0.0, 100.0)
    } else {
        0.0
    };

    AcousticSweepPoint {
        hz,
        raw_dbfs: clean_dbfs,
        rel_db: 0.0,
        noise_dbfs,
        snr_db,
        thd_pct,
        comp_db: 0.0,
        predicted_db: 0.0,
    }
}

fn compute_reference_dbfs(points: &[AcousticSweepPoint]) -> f64 {
    let mut vals: Vec<f64> = points
        .iter()
        .filter(|p| p.snr_db >= 4.0 && (220.0..=4200.0).contains(&p.hz))
        .map(|p| p.raw_dbfs)
        .collect();
    if vals.len() < 3 {
        vals = points.iter().map(|p| p.raw_dbfs).collect();
    }
    vals.sort_by(|a, b| a.total_cmp(b));
    if vals.is_empty() {
        0.0
    } else {
        vals[vals.len() / 2]
    }
}

fn fractional_octave_smooth(points: &[AcousticSweepPoint], octaves: f64) -> Vec<f64> {
    let sigma = (octaves * 0.5).max(0.04);
    let inv_2s2 = 0.5 / (sigma * sigma);
    points
        .iter()
        .map(|pi| {
            let li = pi.hz.max(20.0).log2();
            let mut num = 0.0_f64;
            let mut den = 0.0_f64;
            for pj in points {
                let d = pj.hz.max(20.0).log2() - li;
                let w = (-d * d * inv_2s2).exp();
                num += w * pj.rel_db;
                den += w;
            }
            if den > 1e-9 { num / den } else { pi.rel_db }
        })
        .collect()
}

fn detect_resonances(
    points: &[AcousticSweepPoint],
    broad_baseline: &[f64],
) -> Vec<AcousticResonancePeak> {
    if points.len() < 5 {
        return Vec::new();
    }
    let mut candidates = Vec::new();
    for i in 1..points.len() - 1 {
        let cur = points[i].rel_db;
        if points[i].snr_db < 6.0 || points[i].hz < 240.0 {
            continue;
        }
        if cur >= points[i - 1].rel_db && cur >= points[i + 1].rel_db {
            let prom = cur - broad_baseline[i];
            if prom >= 3.0 {
                let half_lvl = cur - 3.0;
                let mut f_lo = points[i - 1].hz;
                for j in (0..i).rev() {
                    if points[j].rel_db <= half_lvl {
                        let t = ((half_lvl - points[j].rel_db)
                            / (points[j + 1].rel_db - points[j].rel_db).max(0.1))
                        .clamp(0.0, 1.0);
                        f_lo = points[j].hz + t * (points[j + 1].hz - points[j].hz);
                        break;
                    }
                    f_lo = points[j].hz;
                }
                let mut f_hi = points[i + 1].hz;
                for j in (i + 1)..points.len() {
                    if points[j].rel_db <= half_lvl {
                        let t = ((half_lvl - points[j].rel_db)
                            / (points[j - 1].rel_db - points[j].rel_db).max(0.1))
                        .clamp(0.0, 1.0);
                        f_hi = points[j].hz - t * (points[j].hz - points[j - 1].hz);
                        break;
                    }
                    f_hi = points[j].hz;
                }
                let bw = (f_hi - f_lo).max(points[i].hz * 0.12);
                let q = (points[i].hz / bw).clamp(1.8, 7.5);
                candidates.push(AcousticResonancePeak {
                    hz: points[i].hz,
                    prominence_db: prom,
                    rel_db: cur,
                    q,
                });
            }
        }
    }
    candidates.sort_by(|a, b| b.prominence_db.total_cmp(&a.prominence_db));
    let mut selected: Vec<AcousticResonancePeak> = Vec::new();
    for cand in candidates {
        let too_close = selected
            .iter()
            .any(|p| (cand.hz.log2() - p.hz.log2()).abs() < 0.35);
        if !too_close {
            selected.push(cand);
            if selected.len() >= 3 {
                break;
            }
        }
    }
    selected
}

fn fit_compensation_filter(
    points: &[AcousticSweepPoint],
    smooth_narrow: &[f64],
    resonances: &[AcousticResonancePeak],
    target_curve: AcousticTargetCurve,
    max_boost_db: f64,
    max_cut_db: f64,
    fs: f64,
) -> AcousticCompFilter {
    let n = points.len();
    if n < 4 || (max_boost_db < 0.1 && max_cut_db < 0.1) {
        return AcousticCompFilter::default();
    }

    let mut desired = vec![0.0_f64; n];
    let mut weights = vec![1.0_f64; n];
    for i in 0..n {
        let pt = &points[i];
        let conf = ((pt.snr_db - 2.0) / 10.0).clamp(0.0, 1.0);
        let lo_boost_cap = ((pt.hz - 95.0) / 85.0).clamp(0.0, 1.0) * max_boost_db;
        let hi_boost_cap = if pt.hz > 5600.0 {
            ((7200.0 - pt.hz) / 1600.0).clamp(0.25, 1.0) * max_boost_db
        } else {
            max_boost_db
        };
        let boost_cap = lo_boost_cap.min(hi_boost_cap);
        let measured = 0.65 * pt.rel_db + 0.35 * smooth_narrow[i];
        let raw_inv = target_curve.target_db_at(pt.hz) - measured;
        desired[i] = (raw_inv * conf).clamp(-max_cut_db, boost_cap);
        let band_w = if (200.0..=5200.0).contains(&pt.hz) {
            1.2
        } else {
            0.55
        };
        weights[i] = band_w * (0.15 + 0.85 * conf);
    }

    let mut bands: Vec<(AcousticBiquadBand, f64, f64)> = Vec::with_capacity(ACOUSTIC_MAX_BANDS);
    for peak in resonances.iter().take(3) {
        bands.push((
            AcousticBiquadBand {
                kind: AcousticBandKind::Peaking,
                fc_hz: peak.hz,
                q: peak.q.clamp(2.2, 7.5),
                gain_db: 0.0,
            },
            -max_cut_db,
            0.0,
        ));
    }

    let f_min = points.first().map_or(150.0, |p| p.hz).clamp(140.0, 320.0);
    let f_max = points.last().map_or(5600.0, |p| p.hz).clamp(3200.0, 6200.0);
    let shape_count = (ACOUSTIC_MAX_BANDS - bands.len()).min(8);
    let ratio = f_max / f_min;
    for k in 0..shape_count {
        let frac = if shape_count > 1 {
            k as f64 / (shape_count - 1) as f64
        } else {
            0.5
        };
        let fc = f_min * ratio.powf(frac);
        let max_b = if fc < 180.0 {
            max_boost_db * 0.6
        } else {
            max_boost_db
        };
        bands.push((
            AcousticBiquadBand {
                kind: AcousticBandKind::Peaking,
                fc_hz: fc,
                q: 1.45,
                gain_db: 0.0,
            },
            -max_cut_db,
            max_b,
        ));
    }

    let basis: Vec<Vec<f64>> = bands
        .iter()
        .map(|(b, _, _)| {
            let unit = AcousticBiquadBand { gain_db: 1.0, ..*b };
            let coeffs = BiquadCoeffs::from_band(unit, fs);
            points
                .iter()
                .map(|p| coeffs.magnitude_db_at(p.hz, fs))
                .collect()
        })
        .collect();

    let mut cur_resp = vec![0.0_f64; n];
    for _iter in 0..14 {
        for (bi, (band, lo, hi)) in bands.iter_mut().enumerate() {
            let old_g = band.gain_db;
            let mut num = 0.0_f64;
            let mut den = 0.10_f64;
            for i in 0..n {
                let s = basis[bi][i];
                let err = desired[i] - cur_resp[i];
                num += weights[i] * err * s;
                den += weights[i] * s * s;
            }
            let step = (num / den) * 0.65;
            let next_g = (old_g + step).clamp(*lo, *hi);
            if (next_g - old_g).abs() < 1e-4 {
                continue;
            }
            let old_c = BiquadCoeffs::from_band(*band, fs);
            band.gain_db = next_g;
            let new_c = BiquadCoeffs::from_band(*band, fs);
            for i in 0..n {
                cur_resp[i] += new_c.magnitude_db_at(points[i].hz, fs)
                    - old_c.magnitude_db_at(points[i].hz, fs);
            }
        }
    }

    let kept: Vec<AcousticBiquadBand> = bands
        .into_iter()
        .map(|(b, _, _)| b)
        .filter(|b| b.gain_db.abs() >= 0.35)
        .collect();

    let mut raw_filter = AcousticCompFilter {
        bands: kept,
        makeup_gain_db: 0.0,
    };

    let mut mid_sum = 0.0_f64;
    let mut mid_cnt = 0usize;
    let mut max_gain = f64::NEG_INFINITY;
    for pt in points {
        let g = raw_filter.magnitude_db_at(pt.hz, fs);
        if g > max_gain {
            max_gain = g;
        }
        if (250.0..=4000.0).contains(&pt.hz) && pt.snr_db >= 4.0 {
            mid_sum += g;
            mid_cnt += 1;
        }
    }
    let mean_mid = if mid_cnt > 0 {
        mid_sum / mid_cnt as f64
    } else {
        0.0
    };
    let mut makeup = (-mean_mid).clamp(-4.5, 4.5);
    if max_gain.is_finite() && max_gain + makeup > 4.5 {
        makeup = (4.5 - max_gain).clamp(-8.0, 4.5);
    }
    raw_filter.makeup_gain_db = (makeup * 100.0).round() / 100.0;
    raw_filter
}

fn compute_flatness_rms_db(
    points: &[AcousticSweepPoint],
    target_curve: AcousticTargetCurve,
    compensated: bool,
) -> f64 {
    let mut errs = Vec::new();
    for pt in points {
        if !(200.0..=5500.0).contains(&pt.hz) || pt.snr_db < 4.0 {
            continue;
        }
        let val = if compensated {
            pt.predicted_db
        } else {
            pt.rel_db
        };
        errs.push(val - target_curve.target_db_at(pt.hz));
    }
    if errs.is_empty() {
        for pt in points {
            let val = if compensated {
                pt.predicted_db
            } else {
                pt.rel_db
            };
            errs.push(val - target_curve.target_db_at(pt.hz));
        }
    }
    if errs.is_empty() {
        return 0.0;
    }
    let mean = errs.iter().sum::<f64>() / errs.len() as f64;
    let var = errs
        .iter()
        .map(|e| {
            let d = e - mean;
            d * d
        })
        .sum::<f64>()
        / errs.len() as f64;
    var.sqrt()
}

#[derive(Clone, Debug)]
pub struct AcousticSweepGenerator {
    sample_rate_hz: u32,
    freqs: Vec<f64>,
    noise_samples: usize,
    tone_samples: usize,
    guard_samples: usize,
    fade_samples: usize,
    sample_index: usize,
    phase: f64,
    last_step_idx: Option<usize>,
}

impl AcousticSweepGenerator {
    pub fn new(sample_rate_hz: u32, cfg: AcousticSweepConfig) -> Self {
        let cfg = cfg.clamped();
        let fs = sample_rate_hz.max(8000);
        let noise_samples = ((u64::from(cfg.noise_floor_ms) * u64::from(fs)) / 1000) as usize;
        let tone_samples = ((u64::from(cfg.step_ms) * u64::from(fs)) / 1000).max(320) as usize;
        let guard_samples = ((u64::from(cfg.guard_ms) * u64::from(fs)) / 1000).max(80) as usize;
        let fade_samples = (((u64::from(fs) * 10) / 1000) as usize).clamp(32, tone_samples / 4);
        Self {
            sample_rate_hz: fs,
            freqs: cfg.frequencies(),
            noise_samples,
            tone_samples,
            guard_samples,
            fade_samples,
            sample_index: 0,
            phase: 0.0,
            last_step_idx: None,
        }
    }

    pub fn frequencies(&self) -> &[f64] {
        &self.freqs
    }

    pub fn step_stride_samples(&self) -> usize {
        self.tone_samples + self.guard_samples
    }

    pub fn noise_samples(&self) -> usize {
        self.noise_samples
    }

    pub fn total_samples(&self) -> usize {
        self.noise_samples + self.freqs.len() * self.step_stride_samples()
    }

    pub fn sample_index(&self) -> usize {
        self.sample_index
    }

    pub fn is_finished(&self) -> bool {
        self.sample_index >= self.total_samples()
    }

    pub fn current_state(&self) -> (bool, usize, f64) {
        if self.sample_index < self.noise_samples {
            return (true, 0, 0.0);
        }
        let rel = self.sample_index - self.noise_samples;
        let stride = self.step_stride_samples().max(1);
        let step = (rel / stride).min(self.freqs.len().saturating_sub(1));
        let hz = self.freqs.get(step).copied().unwrap_or(0.0);
        (false, step, hz)
    }

    pub fn progress_pct(&self) -> f64 {
        let total = self.total_samples().max(1);
        ((self.sample_index.min(total) as f64 / total as f64) * 100.0).clamp(0.0, 100.0)
    }

    pub fn next_sample(&mut self) -> f32 {
        let total = self.total_samples();
        if self.sample_index >= total {
            return 0.0;
        }
        let idx = self.sample_index;
        self.sample_index += 1;
        if idx < self.noise_samples {
            return 0.0;
        }
        let rel = idx - self.noise_samples;
        let stride = self.step_stride_samples();
        let step = rel / stride;
        let in_step = rel % stride;
        if step >= self.freqs.len() || in_step >= self.tone_samples {
            return 0.0;
        }
        if self.last_step_idx != Some(step) {
            self.last_step_idx = Some(step);
            self.phase = 0.0;
        }
        let hz = self.freqs[step];
        let env = if in_step < self.fade_samples {
            let t = in_step as f64 / self.fade_samples as f64;
            0.5 * (1.0 - (std::f64::consts::PI * t).cos())
        } else if in_step + self.fade_samples >= self.tone_samples {
            let rem = self.tone_samples.saturating_sub(in_step);
            let t = rem as f64 / self.fade_samples as f64;
            0.5 * (1.0 - (std::f64::consts::PI * t).cos())
        } else {
            1.0
        };
        let out = (self.phase.sin() * env * 0.85) as f32;
        self.phase += TAU * hz / f64::from(self.sample_rate_hz);
        if self.phase >= TAU {
            self.phase -= TAU;
        }
        out
    }

    pub fn render_ulaw(&mut self, count: usize, out: &mut Vec<u8>) {
        out.reserve(count);
        for _ in 0..count {
            out.push(ulaw_encode(self.next_sample()));
        }
    }
}

pub fn simulate_motor_acoustic_response(
    hz: f64,
    amplitude_a: f64,
    sample_count: usize,
    fs: f64,
    seed: u64,
) -> Vec<f32> {
    let mut out = Vec::with_capacity(sample_count);
    let mut rng = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    let mut next_noise = || -> f64 {
        rng = rng
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let u = ((rng >> 33) as f64) / (u32::MAX as f64) * 2.0 - 1.0;
        u * 0.0014
    };
    if hz <= 0.0 {
        for _ in 0..sample_count {
            out.push(next_noise() as f32);
        }
        return out;
    }

    let gain_db = simulated_motor_plant_db(hz);
    let gain_lin = 10.0_f64.powf(gain_db / 20.0) * (amplitude_a.clamp(0.05, 3.0) * 0.22);
    let w = TAU * hz / fs;
    let fade = (sample_count / 10).max(16);
    for i in 0..sample_count {
        let env = if i < fade {
            i as f64 / fade as f64
        } else if i + fade >= sample_count {
            (sample_count - i) as f64 / fade as f64
        } else {
            1.0
        };
        let ph = w * i as f64;
        let sig = env * gain_lin * (ph.sin() + 0.045 * (2.0 * ph).sin() + 0.018 * (3.0 * ph).sin());
        out.push((sig + next_noise()).clamp(-1.0, 1.0) as f32);
    }
    out
}

pub fn simulated_motor_plant_db(hz: f64) -> f64 {
    let f = hz.clamp(60.0, 8000.0);
    let hp_ratio = f / 260.0;
    let hp_db = -10.0 * (1.0 + 1.0 / (hp_ratio * hp_ratio * hp_ratio * hp_ratio)).log10();
    let lp_ratio = f / 5400.0;
    let lp_db = -10.0 * (1.0 + lp_ratio * lp_ratio).log10();
    let log_f = f.log2();
    let d1 = (log_f - 2250.0_f64.log2()) / 0.16;
    let res1 = 10.5 * (-0.5 * d1 * d1).exp();
    let d2 = (log_f - 4150.0_f64.log2()) / 0.19;
    let res2 = 6.5 * (-0.5 * d2 * d2).exp();
    let d_dip = (log_f - 950.0_f64.log2()) / 0.34;
    let dip = -5.5 * (-0.5 * d_dip * d_dip).exp();
    hp_db + lp_db + res1 + res2 + dip
}

pub fn default_sample_rate_hz() -> u32 {
    SOUND_PCM_SAMPLE_RATE_HZ
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goertzel_measures_exact_sine_rms_and_rejects_out_of_band_interference() {
        let fs = 16_000.0;
        let n = 1024usize;
        let f_sig = 1234.5;
        let f_int = 3200.0;
        let samples: Vec<f32> = (0..n)
            .map(|i| {
                let t = i as f64 / fs;
                (0.5 * (TAU * f_sig * t).sin() + 0.8 * (TAU * f_int * t).sin()) as f32
            })
            .collect();
        let rms = goertzel_magnitude_rms(&samples, fs, f_sig);
        let expected = 0.5 * std::f64::consts::FRAC_1_SQRT_2;
        assert!(
            (rms - expected).abs() < 0.008,
            "got rms={rms}, expected={expected}"
        );
    }

    #[test]
    fn simulated_motor_sweep_detects_resonances_and_flattens_response() {
        let fs = 16_000.0;
        let cfg = AcousticSweepConfig {
            points: 36,
            target_curve: AcousticTargetCurve::Flat,
            max_boost_db: 8.0,
            max_cut_db: 14.0,
            ..AcousticSweepConfig::default()
        };
        let freqs = cfg.frequencies();
        let silence = simulate_motor_acoustic_response(0.0, cfg.amplitude_a, 5600, fs, 11);
        let noise_rms = measure_noise_floor_rms(&silence, fs, &freqs);

        let mut raw_points = Vec::with_capacity(freqs.len());
        for (idx, &hz) in freqs.iter().enumerate() {
            let cap =
                simulate_motor_acoustic_response(hz, cfg.amplitude_a, 2200, fs, 100 + idx as u64);
            raw_points.push(analyze_step_capture(&cap, fs, hz, noise_rms[idx]));
        }

        let profile = AcousticProfile::from_sweep(
            "sim:motor1".into(),
            "Simulated Motor".into(),
            1_700_000_000_000,
            16_000,
            cfg,
            raw_points,
            true,
        );
        assert!(profile.valid, "simulated sweep must be valid");
        assert!(
            profile.avg_snr_db > 15.0,
            "expected high snr, got {}",
            profile.avg_snr_db
        );
        assert!(
            !profile.resonances.is_empty(),
            "must detect motor stator resonance peaks"
        );
        let found_main_peak = profile
            .resonances
            .iter()
            .any(|p| (p.hz - 2250.0).abs() < 420.0);
        assert!(
            found_main_peak,
            "expected peak near 2250 Hz, got {:?}",
            profile.resonances
        );
        assert!(
            profile.flatness_after_db < profile.flatness_before_db * 0.50,
            "flatness must improve sharply: before={:.2} dB after={:.2} dB",
            profile.flatness_before_db,
            profile.flatness_after_db
        );
        let cut_at_peak = profile.filter.magnitude_db_at(2250.0, fs);
        assert!(
            cut_at_peak < -4.0,
            "compensation filter must attenuate 2250 Hz peak, got {cut_at_peak:.2} dB"
        );
    }

    #[test]
    fn sweep_generator_progresses_cleanly_through_noise_and_all_steps() {
        let cfg = AcousticSweepConfig {
            points: 16,
            step_ms: 80,
            guard_ms: 20,
            noise_floor_ms: 200,
            ..AcousticSweepConfig::default()
        };
        let mut sweep = AcousticSweepGenerator::new(16_000, cfg);
        assert!(sweep.current_state().0);
        let mut buf = Vec::new();
        sweep.render_ulaw(sweep.total_samples(), &mut buf);
        assert_eq!(buf.len(), sweep.total_samples());
        assert!(sweep.is_finished());
        assert!((sweep.progress_pct() - 100.0).abs() < 1e-6);
    }
}
