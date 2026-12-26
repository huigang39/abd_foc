use super::acoustic::{ACOUSTIC_MAX_BANDS, AcousticCompFilter, BiquadCoeffs};
use std::f64::consts::TAU;

pub const EQ_MIN_DB: f64 = -12.0;
pub const EQ_MAX_DB: f64 = 12.0;
pub const VOICE_PITCH_MIN_ST: i8 = -12;
pub const VOICE_PITCH_MAX_ST: i8 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SoundEffect {
    AutoTune,
    Robot,
    Overdrive,
    Flanger,
    Retro,
    Radio,
    Echo,
    Reverb,
    Warm,
    Vocal,
}

impl SoundEffect {
    pub const RACK: [Self; 8] = [
        Self::AutoTune,
        Self::Robot,
        Self::Overdrive,
        Self::Flanger,
        Self::Retro,
        Self::Radio,
        Self::Echo,
        Self::Reverb,
    ];

    pub const ALL: [Self; 10] = [
        Self::AutoTune,
        Self::Robot,
        Self::Overdrive,
        Self::Flanger,
        Self::Retro,
        Self::Radio,
        Self::Echo,
        Self::Reverb,
        Self::Warm,
        Self::Vocal,
    ];

    pub const VALID_MASK: u16 = (1 << 10) - 1;

    pub fn as_str(self) -> &'static str {
        match self {
            Self::AutoTune => "autotune",
            Self::Robot => "robot",
            Self::Overdrive => "overdrive",
            Self::Flanger => "flanger",
            Self::Retro => "retro",
            Self::Radio => "radio",
            Self::Echo => "echo",
            Self::Reverb => "reverb",
            Self::Warm => "warm",
            Self::Vocal => "vocal",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "autotune" | "electro" | "edm" | "electronic" => Some(Self::AutoTune),
            "robot" | "mecha" | "vocoder" | "ringmod" => Some(Self::Robot),
            "overdrive" | "distortion" | "fuzz" | "guitar" => Some(Self::Overdrive),
            "flanger" | "chorus" | "sweep" => Some(Self::Flanger),
            "retro" | "8bit" | "lofi" | "chiptune" => Some(Self::Retro),
            "radio" | "phone" | "vintage" => Some(Self::Radio),
            "echo" | "delay" => Some(Self::Echo),
            "reverb" | "hall" | "live" => Some(Self::Reverb),
            "warm" | "tube" | "bass_warm" => Some(Self::Warm),
            "vocal" | "voice" | "clear" => Some(Self::Vocal),
            _ => None,
        }
    }

    pub fn is_off_token(value: &str) -> bool {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "off" | "none" | "flat" | "normal"
        )
    }

    pub const fn bit(self) -> u16 {
        match self {
            Self::AutoTune => 1 << 0,
            Self::Robot => 1 << 1,
            Self::Overdrive => 1 << 2,
            Self::Flanger => 1 << 3,
            Self::Retro => 1 << 4,
            Self::Radio => 1 << 5,
            Self::Echo => 1 << 6,
            Self::Reverb => 1 << 7,
            Self::Warm => 1 << 8,
            Self::Vocal => 1 << 9,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ToneSettings {
    pub bass_db: f64,
    pub mid_db: f64,
    pub treble_db: f64,
    pub effects_mask: u16,
    pub voice_pitch_st: i8,
}

impl ToneSettings {
    pub fn clamped(self) -> Self {
        let clamp_db = |v: f64| {
            if v.is_finite() {
                v.clamp(EQ_MIN_DB, EQ_MAX_DB)
            } else {
                0.0
            }
        };
        Self {
            bass_db: clamp_db(self.bass_db),
            mid_db: clamp_db(self.mid_db),
            treble_db: clamp_db(self.treble_db),
            effects_mask: self.effects_mask & SoundEffect::VALID_MASK,
            voice_pitch_st: self
                .voice_pitch_st
                .clamp(VOICE_PITCH_MIN_ST, VOICE_PITCH_MAX_ST),
        }
    }

    pub fn has(&self, fx: SoundEffect) -> bool {
        (self.effects_mask & fx.bit()) != 0
    }

    pub fn set_effect(&mut self, fx: SoundEffect, enabled: bool) {
        if enabled {
            self.effects_mask |= fx.bit();
        } else {
            self.effects_mask &= !fx.bit();
        }
    }

    pub fn toggle_effect(&mut self, fx: SoundEffect) {
        self.effects_mask ^= fx.bit();
    }

    pub fn active_effect_names(&self) -> Vec<&'static str> {
        SoundEffect::ALL
            .iter()
            .copied()
            .filter(|&fx| self.has(fx))
            .map(SoundEffect::as_str)
            .collect()
    }

    pub fn primary_effect_str(&self) -> &'static str {
        SoundEffect::ALL
            .iter()
            .copied()
            .find(|&fx| self.has(fx))
            .map_or("off", SoundEffect::as_str)
    }

    pub fn is_neutral(&self) -> bool {
        self.effects_mask == 0
            && self.voice_pitch_st == 0
            && self.bass_db.abs() < 0.05
            && self.mid_db.abs() < 0.05
            && self.treble_db.abs() < 0.05
    }

    pub fn has_eq(&self) -> bool {
        self.bass_db.abs() >= 0.05 || self.mid_db.abs() >= 0.05 || self.treble_db.abs() >= 0.05
    }

    pub fn midi_freq_gain(&self, hz: f64) -> f64 {
        let hz = hz.clamp(20.0, 8000.0);
        let log_f = hz.ln();
        let w_low = 1.0 / (1.0 + ((log_f - 260.0_f64.ln()) * 3.2).exp());
        let w_high = 1.0 / (1.0 + ((2100.0_f64.ln() - log_f) * 2.8).exp());
        let d_mid = (log_f - 900.0_f64.ln()) / 0.85;
        let w_mid = (-0.5 * d_mid * d_mid).exp();

        let mut fx_bass = 0.0;
        let mut fx_mid = 0.0;
        let mut fx_treble = 0.0;
        if self.has(SoundEffect::AutoTune) {
            fx_treble += 2.5;
            fx_mid += 1.0;
        }
        if self.has(SoundEffect::Robot) {
            fx_bass -= 2.0;
            fx_mid += 3.0;
            fx_treble += 1.5;
        }
        if self.has(SoundEffect::Overdrive) {
            fx_bass += 1.5;
            fx_mid += 3.5;
            fx_treble += 1.0;
        }
        if self.has(SoundEffect::Retro) {
            fx_bass -= 1.5;
            fx_mid += 1.5;
            fx_treble += 3.0;
        }
        if self.has(SoundEffect::Radio) {
            fx_bass -= 9.0;
            fx_mid += 4.5;
            fx_treble -= 8.5;
        }
        if self.has(SoundEffect::Warm) {
            fx_bass += 3.0;
            fx_mid += 0.5;
            fx_treble -= 2.5;
        }
        if self.has(SoundEffect::Vocal) {
            fx_bass -= 3.5;
            fx_mid += 4.0;
            fx_treble += 1.0;
        }

        let total_db = (self.bass_db + fx_bass) * w_low
            + (self.mid_db + fx_mid) * w_mid
            + (self.treble_db + fx_treble) * w_high;
        10.0_f64.powf(total_db.clamp(-18.0, 18.0) / 20.0)
    }

    pub fn midi_max_boost_gain(&self) -> f64 {
        if self.is_neutral() {
            return 1.0;
        }
        let mut peak = 1.0_f64;
        for &hz in &[80.0, 160.0, 320.0, 650.0, 950.0, 1600.0, 2800.0, 4500.0] {
            peak = peak.max(self.midi_freq_gain(hz));
        }
        peak
    }

    pub fn drum_band_gain(&self, band: u8) -> f64 {
        let hz = match band {
            0 => 100.0,
            1 => 850.0,
            _ => 3800.0,
        };
        self.midi_freq_gain(hz).clamp(0.25, 2.2)
    }

    pub fn midi_envelope_and_harmonics(
        &self,
        base_harmonics: bool,
        base_attack_ms: u8,
        base_decay_ms: u8,
        base_sustain: f64,
        base_release_ms: u8,
    ) -> (bool, u8, u8, f64, u8) {
        let mut harmonics = base_harmonics;
        let mut attack = base_attack_ms;
        let mut decay = base_decay_ms;
        let mut sustain = base_sustain;
        let mut release = base_release_ms;

        if self.has(SoundEffect::Radio) {
            harmonics = false;
            attack = attack.clamp(3, 10);
            decay = (decay / 2).max(18);
            sustain = (sustain * 0.92).clamp(0.2, 0.85);
            release = (u16::from(release) * 3 / 4).clamp(16, 120) as u8;
        }
        if self.has(SoundEffect::Warm) {
            harmonics = true;
            attack = attack.saturating_add(4).min(24);
            decay = decay.saturating_add(15).min(140);
            sustain = (sustain + 0.05).clamp(0.1, 0.92);
            release = release.saturating_add(30).min(180);
        }
        if self.has(SoundEffect::Vocal) {
            attack = attack.clamp(4, 12);
            sustain = (sustain + 0.04).clamp(0.1, 0.92);
        }
        if self.has(SoundEffect::Retro) {
            harmonics = true;
            attack = 3;
            decay = 25;
            sustain = 0.88;
            release = 22;
        }
        if self.has(SoundEffect::AutoTune)
            || self.has(SoundEffect::Robot)
            || self.has(SoundEffect::Overdrive)
        {
            harmonics = true;
            attack = attack.min(5);
            sustain = sustain.max(0.84).min(0.95);
        }
        if self.has(SoundEffect::Reverb) || self.has(SoundEffect::Echo) {
            decay = decay.saturating_add(25).min(160);
            sustain = (sustain + 0.08).clamp(0.1, 0.95);
            release = release.saturating_add(110).min(245);
        }
        (harmonics, attack, decay, sustain, release)
    }
}

#[derive(Clone, Copy)]
struct ToneBiquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl ToneBiquad {
    fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    fn set_coeffs(&mut self, b0: f64, b1: f64, b2: f64, a1: f64, a2: f64) {
        self.b0 = b0;
        self.b1 = b1;
        self.b2 = b2;
        self.a1 = a1;
        self.a2 = a2;
    }

    fn set_identity(&mut self) {
        self.set_coeffs(1.0, 0.0, 0.0, 0.0, 0.0);
    }

    fn set_low_shelf(&mut self, fs: f64, fc: f64, q: f64, gain_db: f64) {
        if gain_db.abs() < 0.05 {
            self.set_identity();
            return;
        }
        let a = 10.0_f64.powf(gain_db / 40.0);
        let w0 = TAU * (fc / fs).clamp(0.0005, 0.45);
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * q.max(0.2));
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
        let a0 = (a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        self.set_coeffs(
            (a * ((a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha)) / a0,
            (2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0)) / a0,
            (a * ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha)) / a0,
            (-2.0 * ((a - 1.0) + (a + 1.0) * cos_w0)) / a0,
            ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha) / a0,
        );
    }

    fn set_peaking(&mut self, fs: f64, fc: f64, q: f64, gain_db: f64) {
        if gain_db.abs() < 0.05 {
            self.set_identity();
            return;
        }
        let a = 10.0_f64.powf(gain_db / 40.0);
        let w0 = TAU * (fc / fs).clamp(0.0005, 0.45);
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(0.2));
        let a0 = 1.0 + alpha / a;
        self.set_coeffs(
            (1.0 + alpha * a) / a0,
            (-2.0 * cos_w0) / a0,
            (1.0 - alpha * a) / a0,
            (-2.0 * cos_w0) / a0,
            (1.0 - alpha / a) / a0,
        );
    }

    fn set_high_shelf(&mut self, fs: f64, fc: f64, q: f64, gain_db: f64) {
        if gain_db.abs() < 0.05 {
            self.set_identity();
            return;
        }
        let a = 10.0_f64.powf(gain_db / 40.0);
        let w0 = TAU * (fc / fs).clamp(0.0005, 0.45);
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * q.max(0.2));
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
        let a0 = (a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        self.set_coeffs(
            (a * ((a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha)) / a0,
            (-2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0)) / a0,
            (a * ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha)) / a0,
            (2.0 * ((a - 1.0) - (a + 1.0) * cos_w0)) / a0,
            ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha) / a0,
        );
    }

    fn set_highpass(&mut self, fs: f64, fc: f64, q: f64) {
        let w0 = TAU * (fc / fs).clamp(0.0005, 0.45);
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(0.2));
        let a0 = 1.0 + alpha;
        self.set_coeffs(
            ((1.0 + cos_w0) * 0.5) / a0,
            (-(1.0 + cos_w0)) / a0,
            ((1.0 + cos_w0) * 0.5) / a0,
            (-2.0 * cos_w0) / a0,
            (1.0 - alpha) / a0,
        );
    }

    fn set_lowpass(&mut self, fs: f64, fc: f64, q: f64) {
        let w0 = TAU * (fc / fs).clamp(0.0005, 0.45);
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(0.2));
        let a0 = 1.0 + alpha;
        self.set_coeffs(
            ((1.0 - cos_w0) * 0.5) / a0,
            (1.0 - cos_w0) / a0,
            ((1.0 - cos_w0) * 0.5) / a0,
            (-2.0 * cos_w0) / a0,
            (1.0 - alpha) / a0,
        );
    }

    #[inline]
    fn process(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

struct CombDelay {
    buf: Vec<f32>,
    idx: usize,
    lp: f32,
}

impl CombDelay {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(8)],
            idx: 0,
            lp: 0.0,
        }
    }

    fn reset(&mut self) {
        self.buf.fill(0.0);
        self.idx = 0;
        self.lp = 0.0;
    }

    #[inline]
    fn process(&mut self, x: f32, feedback: f32, damp: f32) -> f32 {
        let delayed = self.buf[self.idx];
        self.lp = delayed * (1.0 - damp) + self.lp * damp;
        self.buf[self.idx] = x + self.lp * feedback;
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        delayed
    }
}

struct FlangerState {
    buf: Vec<f32>,
    wr: usize,
    lfo_phase: f64,
    min_delay: f32,
    depth_delay: f32,
    lfo_inc: f64,
}

impl FlangerState {
    fn new(fs: f64) -> Self {
        let max_len = ((fs * 0.016).ceil() as usize).max(64);
        Self {
            buf: vec![0.0; max_len],
            wr: 0,
            lfo_phase: 0.0,
            min_delay: (fs * 0.0012) as f32,
            depth_delay: (fs * 0.0058) as f32,
            lfo_inc: TAU * 0.42 / fs,
        }
    }

    fn reset(&mut self) {
        self.buf.fill(0.0);
        self.wr = 0;
        self.lfo_phase = 0.0;
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let len = self.buf.len();
        let lfo = 0.5 * (1.0 + self.lfo_phase.sin() as f32);
        self.lfo_phase += self.lfo_inc;
        if self.lfo_phase >= TAU {
            self.lfo_phase -= TAU;
        }
        let delay = (self.min_delay + self.depth_delay * lfo).clamp(1.0, (len - 2) as f32);
        let d_int = delay.floor() as usize;
        let frac = delay - d_int as f32;
        let i0 = (self.wr + len - d_int) % len;
        let i1 = (i0 + len - 1) % len;
        let delayed = self.buf[i0] + (self.buf[i1] - self.buf[i0]) * frac;
        self.buf[self.wr] = (x + delayed * 0.48).clamp(-1.5, 1.5);
        self.wr += 1;
        if self.wr >= len {
            self.wr = 0;
        }
        x * 0.68 + delayed * 0.56
    }
}

const PITCH_ANALYSIS_LEN: usize = 512;
const PITCH_HOP_LEN: usize = 160;
const C_MAJOR_SEMITONES: [f32; 7] = [0.0, 2.0, 4.0, 5.0, 7.0, 9.0, 11.0];

fn nearest_c_major_midi(midi: f32) -> f32 {
    let octave = (midi / 12.0).floor();
    let base = octave * 12.0;
    let mut best = base;
    let mut best_dist = f32::MAX;
    for oct_off in [-12.0_f32, 0.0, 12.0] {
        for &deg in &C_MAJOR_SEMITONES {
            let cand = base + oct_off + deg;
            let dist = (cand - midi).abs();
            if dist < best_dist {
                best_dist = dist;
                best = cand;
            }
        }
    }
    best
}

struct PitchEngine {
    buf: Vec<f32>,
    mask: usize,
    wr: usize,
    window_f: f32,
    phase: f32,
    decim_stride: usize,
    decim_count: usize,
    eff_fs: f32,
    analysis_ring: [f32; PITCH_ANALYSIS_LEN],
    analysis_wr: usize,
    hop_count: usize,
    auto_ratio: f32,
    target_auto_ratio: f32,
    smooth_ratio: f32,
    sheen: ToneBiquad,
}

impl PitchEngine {
    fn new(fs: f64) -> Self {
        let decim_stride = (fs / 16_000.0).round().max(1.0) as usize;
        let eff_fs = (fs / decim_stride as f64) as f32;
        let window_f = (fs * 0.028).round().clamp(256.0, 1600.0) as f32;
        let buf_len = ((window_f as usize) * 3).next_power_of_two().max(1024);
        let mut sheen = ToneBiquad::identity();
        sheen.set_peaking(fs, 2300.0, 0.9, 3.0);
        Self {
            buf: vec![0.0; buf_len],
            mask: buf_len - 1,
            wr: 0,
            window_f,
            phase: 0.0,
            decim_stride,
            decim_count: 0,
            eff_fs,
            analysis_ring: [0.0; PITCH_ANALYSIS_LEN],
            analysis_wr: 0,
            hop_count: 0,
            auto_ratio: 1.0,
            target_auto_ratio: 1.0,
            smooth_ratio: 1.0,
            sheen,
        }
    }

    fn reset(&mut self) {
        self.buf.fill(0.0);
        self.wr = 0;
        self.phase = 0.0;
        self.decim_count = 0;
        self.analysis_ring.fill(0.0);
        self.analysis_wr = 0;
        self.hop_count = 0;
        self.auto_ratio = 1.0;
        self.target_auto_ratio = 1.0;
        self.smooth_ratio = 1.0;
        self.sheen.reset();
    }

    fn estimate_autotune_ratio(&self) -> Option<f32> {
        let mut frame = [0.0_f32; PITCH_ANALYSIS_LEN];
        let mut sum_sq = 0.0_f32;
        for (i, dst) in frame.iter_mut().enumerate() {
            let s = self.analysis_ring[(self.analysis_wr + i) % PITCH_ANALYSIS_LEN];
            *dst = s;
            sum_sq += s * s;
        }
        let rms = (sum_sq / PITCH_ANALYSIS_LEN as f32).sqrt();
        if rms < 0.015 {
            return None;
        }

        let tau_min = ((self.eff_fs / 620.0).round() as usize).clamp(16, 120);
        let tau_max = ((self.eff_fs / 85.0).round() as usize).clamp(tau_min + 8, 240);
        let win = PITCH_ANALYSIS_LEN - tau_max - 2;
        if win < 64 {
            return None;
        }

        let diff_at = |tau: usize| -> f32 {
            let mut acc = 0.0_f32;
            let mut i = 0;
            while i < win {
                let d = frame[i] - frame[i + tau];
                acc += d * d;
                i += 2;
            }
            acc
        };

        let mut running_sum = 0.0_f32;
        let mut best_tau = 0usize;
        let mut best_cmnd = f32::MAX;
        let mut count = 0usize;
        for tau in (tau_min..=tau_max).step_by(2) {
            let d = diff_at(tau);
            running_sum += d;
            count += 1;
            let cmnd = if running_sum > 1e-9 {
                d * (count as f32) / running_sum
            } else {
                1.0
            };
            if cmnd < best_cmnd {
                best_cmnd = cmnd;
                best_tau = tau;
            }
        }
        if best_tau == 0 || best_cmnd > 0.36 {
            return None;
        }

        let lo = best_tau.saturating_sub(2).max(tau_min);
        let hi = (best_tau + 2).min(tau_max);
        let mut fine_tau = best_tau;
        let mut fine_d = f32::MAX;
        for tau in lo..=hi {
            let d = diff_at(tau);
            if d < fine_d {
                fine_d = d;
                fine_tau = tau;
            }
        }

        let refined = if fine_tau > tau_min && fine_tau < tau_max {
            let d0 = diff_at(fine_tau - 1);
            let d1 = fine_d;
            let d2 = diff_at(fine_tau + 1);
            let denom = 2.0 * (d0 - 2.0 * d1 + d2);
            if denom.abs() > 1e-9 {
                fine_tau as f32 + ((d0 - d2) / denom).clamp(-0.5, 0.5)
            } else {
                fine_tau as f32
            }
        } else {
            fine_tau as f32
        };

        let f0 = self.eff_fs / refined.max(1.0);
        if !(80.0..=660.0).contains(&f0) {
            return None;
        }
        let midi = 69.0 + 12.0 * (f0 / 440.0).log2();
        let target = nearest_c_major_midi(midi);
        let ratio = 2.0_f32.powf((target - midi) / 12.0).clamp(0.75, 1.35);
        Some(ratio)
    }

    #[inline]
    fn read_delayed(&self, delay: f32) -> f32 {
        let d_int = delay.floor() as usize;
        let frac = delay - d_int as f32;
        let i0 = self.wr.wrapping_sub(d_int) & self.mask;
        let i1 = i0.wrapping_sub(1) & self.mask;
        self.buf[i0] + (self.buf[i1] - self.buf[i0]) * frac
    }

    #[inline]
    fn process(&mut self, x: f32, autotune: bool, voice_pitch_st: i8) -> f32 {
        self.buf[self.wr] = x;

        if autotune {
            self.decim_count += 1;
            if self.decim_count >= self.decim_stride {
                self.decim_count = 0;
                self.analysis_ring[self.analysis_wr] = x;
                self.analysis_wr = (self.analysis_wr + 1) % PITCH_ANALYSIS_LEN;
                self.hop_count += 1;
                if self.hop_count >= PITCH_HOP_LEN {
                    self.hop_count = 0;
                    if let Some(r) = self.estimate_autotune_ratio() {
                        self.target_auto_ratio = r;
                        self.auto_ratio += (self.target_auto_ratio - self.auto_ratio) * 0.55;
                    } else {
                        self.target_auto_ratio = 1.0;
                        self.auto_ratio += (1.0 - self.auto_ratio) * 0.15;
                    }
                }
            }
        } else {
            self.auto_ratio = 1.0;
            self.target_auto_ratio = 1.0;
        }

        let voice_ratio = if voice_pitch_st == 0 {
            1.0
        } else {
            2.0_f32.powf(f32::from(voice_pitch_st) / 12.0)
        };
        let desired_ratio = (self.auto_ratio * voice_ratio).clamp(0.5, 2.0);
        self.smooth_ratio += (desired_ratio - self.smooth_ratio) * 0.015;

        let out = if (self.smooth_ratio - 1.0).abs() < 0.002 {
            x
        } else {
            let phase_inc = (1.0 - self.smooth_ratio) / self.window_f;
            self.phase = (self.phase + phase_inc).rem_euclid(1.0);
            let p0 = self.phase;
            let p1 = (p0 + 0.5).fract();
            let s0 = self.read_delayed(p0 * self.window_f + 4.0);
            let s1 = self.read_delayed(p1 * self.window_f + 4.0);
            let w0 = (std::f32::consts::PI * p0).sin();
            let w0 = w0 * w0;
            let w1 = 1.0 - w0;
            s0 * w0 + s1 * w1
        };

        self.wr = (self.wr + 1) & self.mask;

        if autotune {
            let crisp = self.sheen.process(f64::from(out)) as f32;
            (crisp * 1.08).tanh() * 0.95
        } else {
            out
        }
    }
}

pub struct ToneProcessor {
    sample_rate_hz: f64,
    settings: ToneSettings,
    bass: ToneBiquad,
    mid: ToneBiquad,
    treble: ToneBiquad,
    warm_lo: ToneBiquad,
    warm_hi: ToneBiquad,
    vocal_hp: ToneBiquad,
    vocal_mid: ToneBiquad,
    radio_hp: ToneBiquad,
    radio_lp: ToneBiquad,
    drive_mid: ToneBiquad,
    drive_lp: ToneBiquad,
    pitch: Option<Box<PitchEngine>>,
    robot_phase: f64,
    robot_inc: f64,
    robot_comb: Option<CombDelay>,
    flanger: Option<FlangerState>,
    echo: Option<CombDelay>,
    reverb: Option<[CombDelay; 3]>,
    dc_prev_x: f32,
    dc_prev_y: f32,
    retro_counter: u32,
    retro_hold: f32,
    retro_step: u32,
    acoustic_bands: [ToneBiquad; ACOUSTIC_MAX_BANDS],
    acoustic_count: usize,
    acoustic_makeup: f64,
    acoustic_active: bool,
    acoustic_sig: u64,
}

impl ToneProcessor {
    pub fn new(sample_rate_hz: u32) -> Self {
        let fs = f64::from(sample_rate_hz.max(8000));
        let retro_step = ((fs / 4500.0).round() as u32).clamp(2, 10);
        let mut warm_lo = ToneBiquad::identity();
        warm_lo.set_low_shelf(fs, 240.0, std::f64::consts::FRAC_1_SQRT_2, 3.5);
        let mut warm_hi = ToneBiquad::identity();
        warm_hi.set_high_shelf(fs, 3200.0, std::f64::consts::FRAC_1_SQRT_2, -3.0);
        let mut vocal_hp = ToneBiquad::identity();
        vocal_hp.set_highpass(fs, 210.0, std::f64::consts::FRAC_1_SQRT_2);
        let mut vocal_mid = ToneBiquad::identity();
        vocal_mid.set_peaking(fs, 2100.0, 0.85, 5.0);
        let mut radio_hp = ToneBiquad::identity();
        radio_hp.set_highpass(fs, 480.0, 0.85);
        let mut radio_lp = ToneBiquad::identity();
        radio_lp.set_lowpass(fs, 2600.0, 0.85);
        let mut drive_mid = ToneBiquad::identity();
        drive_mid.set_peaking(fs, 1150.0, 0.9, 5.5);
        let mut drive_lp = ToneBiquad::identity();
        drive_lp.set_lowpass(fs, 3600.0, 0.75);

        Self {
            sample_rate_hz: fs,
            settings: ToneSettings::default(),
            bass: ToneBiquad::identity(),
            mid: ToneBiquad::identity(),
            treble: ToneBiquad::identity(),
            warm_lo,
            warm_hi,
            vocal_hp,
            vocal_mid,
            radio_hp,
            radio_lp,
            drive_mid,
            drive_lp,
            pitch: None,
            robot_phase: 0.0,
            robot_inc: TAU * 125.0 / fs,
            robot_comb: None,
            flanger: None,
            echo: None,
            reverb: None,
            dc_prev_x: 0.0,
            dc_prev_y: 0.0,
            retro_counter: 0,
            retro_hold: 0.0,
            retro_step,
            acoustic_bands: [ToneBiquad::identity(); ACOUSTIC_MAX_BANDS],
            acoustic_count: 0,
            acoustic_makeup: 1.0,
            acoustic_active: false,
            acoustic_sig: 0,
        }
    }

    pub fn settings(&self) -> ToneSettings {
        self.settings
    }

    pub fn is_acoustic_active(&self) -> bool {
        self.acoustic_active
    }

    pub fn is_bypass(&self) -> bool {
        self.settings.is_neutral() && !self.acoustic_active
    }

    pub fn set_acoustic_comp(&mut self, filter: Option<&AcousticCompFilter>) {
        let Some(f) = filter.filter(|f| !f.is_empty()) else {
            if self.acoustic_active {
                self.acoustic_active = false;
                self.acoustic_count = 0;
                self.acoustic_makeup = 1.0;
                self.acoustic_sig = 0;
                for b in &mut self.acoustic_bands {
                    b.set_identity();
                    b.reset();
                }
            }
            return;
        };
        let sig = f.signature().max(1);
        if self.acoustic_active && self.acoustic_sig == sig {
            return;
        }
        let fs = self.sample_rate_hz;
        let count = f.bands.len().min(ACOUSTIC_MAX_BANDS);
        for (i, slot) in self.acoustic_bands.iter_mut().enumerate() {
            if i < count {
                let c = BiquadCoeffs::from_band(f.bands[i], fs);
                slot.set_coeffs(c.b0, c.b1, c.b2, c.a1, c.a2);
            } else {
                slot.set_identity();
                slot.reset();
            }
        }
        self.acoustic_count = count;
        self.acoustic_makeup = 10.0_f64.powf(f.makeup_gain_db.clamp(-12.0, 12.0) / 20.0);
        self.acoustic_active = true;
        self.acoustic_sig = sig;
    }

    pub fn reset(&mut self) {
        self.bass.reset();
        self.mid.reset();
        self.treble.reset();
        self.warm_lo.reset();
        self.warm_hi.reset();
        self.vocal_hp.reset();
        self.vocal_mid.reset();
        self.radio_hp.reset();
        self.radio_lp.reset();
        self.drive_mid.reset();
        self.drive_lp.reset();
        if let Some(p) = &mut self.pitch {
            p.reset();
        }
        self.robot_phase = 0.0;
        if let Some(c) = &mut self.robot_comb {
            c.reset();
        }
        if let Some(f) = &mut self.flanger {
            f.reset();
        }
        if let Some(e) = &mut self.echo {
            e.reset();
        }
        if let Some(r) = &mut self.reverb {
            for c in r {
                c.reset();
            }
        }
        self.dc_prev_x = 0.0;
        self.dc_prev_y = 0.0;
        self.retro_counter = 0;
        self.retro_hold = 0.0;
        for b in &mut self.acoustic_bands[..self.acoustic_count] {
            b.reset();
        }
    }

    pub fn update(&mut self, next: ToneSettings) {
        let next = next.clamped();
        let mask_changed = next.effects_mask != self.settings.effects_mask;
        let pitch_changed = next.voice_pitch_st != self.settings.voice_pitch_st;
        let bass_changed = (next.bass_db - self.settings.bass_db).abs() > 1e-4;
        let mid_changed = (next.mid_db - self.settings.mid_db).abs() > 1e-4;
        let treble_changed = (next.treble_db - self.settings.treble_db).abs() > 1e-4;
        if !mask_changed && !pitch_changed && !bass_changed && !mid_changed && !treble_changed {
            return;
        }
        let fs = self.sample_rate_hz;
        if bass_changed {
            self.bass
                .set_low_shelf(fs, 260.0, std::f64::consts::FRAC_1_SQRT_2, next.bass_db);
        }
        if mid_changed {
            self.mid.set_peaking(fs, 1000.0, 0.90, next.mid_db);
        }
        if treble_changed {
            self.treble
                .set_high_shelf(fs, 2600.0, std::f64::consts::FRAC_1_SQRT_2, next.treble_db);
        }

        let need_pitch = next.has(SoundEffect::AutoTune) || next.voice_pitch_st != 0;
        if need_pitch && self.pitch.is_none() {
            self.pitch = Some(Box::new(PitchEngine::new(fs)));
        } else if !need_pitch && let Some(p) = &mut self.pitch {
            p.reset();
        }

        if next.has(SoundEffect::Robot) && self.robot_comb.is_none() {
            let len = ((fs * 0.0078).round() as usize).max(16);
            self.robot_comb = Some(CombDelay::new(len));
        } else if !next.has(SoundEffect::Robot)
            && let Some(c) = &mut self.robot_comb
        {
            c.reset();
        }

        if next.has(SoundEffect::Flanger) && self.flanger.is_none() {
            self.flanger = Some(FlangerState::new(fs));
        } else if !next.has(SoundEffect::Flanger)
            && let Some(f) = &mut self.flanger
        {
            f.reset();
        }

        if next.has(SoundEffect::Echo) && self.echo.is_none() {
            let len = ((fs * 0.220).round() as usize).max(64);
            self.echo = Some(CombDelay::new(len));
        } else if !next.has(SoundEffect::Echo)
            && let Some(e) = &mut self.echo
        {
            e.reset();
        }

        if next.has(SoundEffect::Reverb) && self.reverb.is_none() {
            let len1 = ((fs * 0.0297).round() as usize).max(16);
            let len2 = ((fs * 0.0371).round() as usize).max(20);
            let len3 = ((fs * 0.0467).round() as usize).max(24);
            self.reverb = Some([
                CombDelay::new(len1),
                CombDelay::new(len2),
                CombDelay::new(len3),
            ]);
        } else if !next.has(SoundEffect::Reverb)
            && let Some(r) = &mut self.reverb
        {
            for c in r {
                c.reset();
            }
        }

        if mask_changed {
            if !next.has(SoundEffect::Retro) {
                self.retro_counter = 0;
                self.retro_hold = 0.0;
            }
            if !next.has(SoundEffect::Warm) {
                self.warm_lo.reset();
                self.warm_hi.reset();
                self.dc_prev_x = 0.0;
                self.dc_prev_y = 0.0;
            }
            if !next.has(SoundEffect::Vocal) {
                self.vocal_hp.reset();
                self.vocal_mid.reset();
            }
            if !next.has(SoundEffect::Radio) {
                self.radio_hp.reset();
                self.radio_lp.reset();
            }
            if !next.has(SoundEffect::Overdrive) {
                self.drive_mid.reset();
                self.drive_lp.reset();
            }
        }

        self.settings = next;
    }

    #[inline]
    pub fn process_sample(&mut self, sample: f32) -> f32 {
        if self.is_bypass() {
            return sample;
        }
        let mut y = if sample.is_finite() { sample } else { 0.0 };
        if !self.settings.is_neutral() {
            let mut x = f64::from(y);
            if self.settings.has_eq() {
                x = self.bass.process(x);
                x = self.mid.process(x);
                x = self.treble.process(x);
            }
            y = x as f32;

            let autotune = self.settings.has(SoundEffect::AutoTune);
            if (autotune || self.settings.voice_pitch_st != 0)
                && let Some(pitch) = &mut self.pitch
            {
                y = pitch.process(y, autotune, self.settings.voice_pitch_st);
            }

            if self.settings.has(SoundEffect::Robot) {
                let p = self.robot_phase;
                self.robot_phase += self.robot_inc;
                if self.robot_phase >= TAU {
                    self.robot_phase -= TAU;
                }
                let carrier = (p.sin() + 0.28 * (2.0 * p).sin()) as f32;
                let ring = y * carrier;
                let metallic = self
                    .robot_comb
                    .as_mut()
                    .map_or(0.0, |c| c.process(y * 0.65 + ring * 0.35, 0.58, 0.25));
                y = y * 0.24 + ring * 0.62 + metallic * 0.38;
            }

            if self.settings.has(SoundEffect::Overdrive) {
                let pre = self.drive_mid.process(f64::from(y)) as f32;
                let fuzz = ((pre * 4.2 + 0.16).tanh() - 0.16_f32.tanh()) * 0.92;
                let cab = self.drive_lp.process(f64::from(fuzz)) as f32;
                y = y * 0.15 + cab * 0.85;
            }

            if self.settings.has(SoundEffect::Warm) {
                let shaped = self.warm_hi.process(self.warm_lo.process(f64::from(y))) as f32;
                let sat = (shaped * 1.25).tanh() + 0.14 * shaped * shaped;
                let dc_free = sat - self.dc_prev_x + 0.995 * self.dc_prev_y;
                self.dc_prev_x = sat;
                self.dc_prev_y = dc_free;
                y = dc_free * 0.90;
            }

            if self.settings.has(SoundEffect::Vocal) {
                y = (self.vocal_mid.process(self.vocal_hp.process(f64::from(y))) as f32) * 1.05;
            }

            if self.settings.has(SoundEffect::Retro) {
                if self.retro_counter == 0 {
                    let levels = 14.0_f32;
                    self.retro_hold = (y.clamp(-1.0, 1.0) * levels).round() / levels;
                }
                self.retro_counter += 1;
                if self.retro_counter >= self.retro_step {
                    self.retro_counter = 0;
                }
                y = self.retro_hold * 0.95;
            }

            if self.settings.has(SoundEffect::Radio) {
                let bp = self.radio_lp.process(self.radio_hp.process(f64::from(y))) as f32;
                y = (bp * 1.85).tanh() * 0.90;
            }

            if self.settings.has(SoundEffect::Flanger)
                && let Some(flanger) = &mut self.flanger
            {
                y = flanger.process(y);
            }

            if self.settings.has(SoundEffect::Echo)
                && let Some(echo) = &mut self.echo
            {
                let delayed = echo.process(y, 0.44, 0.30);
                y = y * 0.80 + delayed * 0.48;
            }

            if self.settings.has(SoundEffect::Reverb)
                && let Some(reverb) = &mut self.reverb
            {
                let dry = y;
                let c1 = reverb[0].process(dry, 0.56, 0.35);
                let c2 = reverb[1].process(dry, 0.54, 0.38);
                let c3 = reverb[2].process(dry, 0.52, 0.42);
                let wet = (c1 + c2 + c3) * 0.36;
                y = dry * 0.78 + wet * 0.42;
            }
        }

        if self.acoustic_active {
            let mut ax = f64::from(y);
            for b in &mut self.acoustic_bands[..self.acoustic_count] {
                ax = b.process(ax);
            }
            y = (ax * self.acoustic_makeup) as f32;
        }

        if y.abs() > 0.85 {
            (y * 1.05).tanh() * 0.96
        } else {
            y
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measure_sine_rms(proc: &mut ToneProcessor, hz: f64, fs: u32) -> f32 {
        proc.reset();
        let n = (fs as usize) / 4;
        let settle = n / 3;
        let mut sum_sq = 0.0_f64;
        let mut cnt = 0usize;
        for i in 0..n {
            let s = (TAU * hz * i as f64 / f64::from(fs)).sin() as f32 * 0.25;
            let y = proc.process_sample(s);
            if i >= settle {
                sum_sq += f64::from(y) * f64::from(y);
                cnt += 1;
            }
        }
        (sum_sq / cnt.max(1) as f64).sqrt() as f32
    }

    #[test]
    fn three_band_eq_shapes_bass_mid_and_treble_independently() {
        let fs = 16_000;
        let mut flat = ToneProcessor::new(fs);
        let base_lo = measure_sine_rms(&mut flat, 120.0, fs);
        let base_mid = measure_sine_rms(&mut flat, 1000.0, fs);
        let base_hi = measure_sine_rms(&mut flat, 4500.0, fs);

        let mut bass_boost = ToneProcessor::new(fs);
        bass_boost.update(ToneSettings {
            bass_db: 9.0,
            ..ToneSettings::default()
        });
        assert!(measure_sine_rms(&mut bass_boost, 120.0, fs) > base_lo * 1.8);
        assert!((measure_sine_rms(&mut bass_boost, 4500.0, fs) / base_hi - 1.0).abs() < 0.15);

        let mut mid_cut = ToneProcessor::new(fs);
        mid_cut.update(ToneSettings {
            mid_db: -9.0,
            ..ToneSettings::default()
        });
        assert!(measure_sine_rms(&mut mid_cut, 1000.0, fs) < base_mid * 0.55);

        let mut treble_boost = ToneProcessor::new(fs);
        treble_boost.update(ToneSettings {
            treble_db: 9.0,
            ..ToneSettings::default()
        });
        assert!(measure_sine_rms(&mut treble_boost, 4500.0, fs) > base_hi * 1.8);
    }

    #[test]
    fn reverb_and_echo_produce_audible_tails() {
        let mut rev = ToneProcessor::new(16_000);
        rev.update(ToneSettings {
            effects_mask: SoundEffect::Reverb.bit(),
            ..ToneSettings::default()
        });
        let mut tail_energy = 0.0_f32;
        for i in 0..4000 {
            let x = if i < 80 { 0.5 } else { 0.0 };
            let y = rev.process_sample(x);
            if i > 600 {
                tail_energy += y.abs();
            }
        }
        assert!(tail_energy > 2.0, "reverb must leave audible tail");

        let mut echo = ToneProcessor::new(16_000);
        echo.update(ToneSettings {
            effects_mask: SoundEffect::Echo.bit(),
            ..ToneSettings::default()
        });
        let mut echo_energy = 0.0_f32;
        for i in 0..8000 {
            let x = if i < 120 { 0.6 } else { 0.0 };
            let y = echo.process_sample(x);
            if (3400..=4000).contains(&i) {
                echo_energy += y.abs();
            }
        }
        assert!(echo_energy > 8.0, "echo must repeat impulse around 220ms");
    }

    #[test]
    fn stackable_effects_autotune_robot_pitch_echo_stay_bounded_and_distinct() {
        let fs = 16_000;
        let mut stacked = ToneProcessor::new(fs);
        stacked.update(ToneSettings {
            effects_mask: SoundEffect::AutoTune.bit()
                | SoundEffect::Robot.bit()
                | SoundEffect::Overdrive.bit()
                | SoundEffect::Flanger.bit()
                | SoundEffect::Echo.bit()
                | SoundEffect::Reverb.bit(),
            voice_pitch_st: 5,
            ..ToneSettings::default()
        });
        let mut max_abs = 0.0_f32;
        let mut energy = 0.0_f32;
        for i in 0..8000 {
            let s = (TAU * 250.0 * i as f64 / f64::from(fs)).sin() as f32 * 0.4;
            let y = stacked.process_sample(s);
            assert!(y.is_finite(), "stacked effects must never emit NaN/Inf");
            max_abs = max_abs.max(y.abs());
            energy += y.abs();
        }
        assert!(max_abs <= 1.0, "soft limiter must keep output <= 1.0");
        assert!(energy > 50.0, "stacked effects must produce audio energy");
    }

    #[test]
    fn radio_effect_attenuates_low_bass_and_high_treble() {
        let fs = 16_000;
        let mut radio = ToneProcessor::new(fs);
        radio.update(ToneSettings {
            effects_mask: SoundEffect::Radio.bit(),
            ..ToneSettings::default()
        });
        let lo = measure_sine_rms(&mut radio, 120.0, fs);
        let mid = measure_sine_rms(&mut radio, 1200.0, fs);
        let hi = measure_sine_rms(&mut radio, 5500.0, fs);
        assert!(mid > lo * 3.0);
        assert!(mid > hi * 2.5);
    }

    #[test]
    fn midi_freq_gain_tracks_bass_mid_treble_settings() {
        let tone = ToneSettings {
            bass_db: 6.0,
            mid_db: -6.0,
            treble_db: 6.0,
            ..ToneSettings::default()
        };
        assert!(tone.midi_freq_gain(110.0) > 1.5);
        assert!(tone.midi_freq_gain(900.0) < 0.7);
        assert!(tone.midi_freq_gain(4000.0) > 1.5);
    }

    #[test]
    fn acoustic_compensation_filter_applies_exact_biquad_gain_in_tone_processor() {
        use super::super::acoustic::{AcousticBandKind, AcousticBiquadBand, AcousticCompFilter};
        let fs = 16_000;
        let filter = AcousticCompFilter {
            bands: vec![
                AcousticBiquadBand {
                    kind: AcousticBandKind::Peaking,
                    fc_hz: 2250.0,
                    q: 3.5,
                    gain_db: -10.0,
                },
                AcousticBiquadBand {
                    kind: AcousticBandKind::Peaking,
                    fc_hz: 600.0,
                    q: 1.5,
                    gain_db: 6.0,
                },
            ],
            makeup_gain_db: 0.0,
        };
        let mut flat = ToneProcessor::new(fs);
        let mut comp = ToneProcessor::new(fs);
        comp.set_acoustic_comp(Some(&filter));
        assert!(comp.is_acoustic_active());
        assert!(!comp.is_bypass());

        let base_peak = measure_sine_rms(&mut flat, 2250.0, fs);
        let comp_peak = measure_sine_rms(&mut comp, 2250.0, fs);
        let meas_cut_db = 20.0 * f64::from(comp_peak / base_peak).log10();
        let pred_cut_db = filter.magnitude_db_at(2250.0, f64::from(fs));
        assert!(
            (meas_cut_db - pred_cut_db).abs() < 0.6,
            "measured={meas_cut_db:.2} dB vs predicted={pred_cut_db:.2} dB"
        );

        let base_lo = measure_sine_rms(&mut flat, 600.0, fs);
        let comp_lo = measure_sine_rms(&mut comp, 600.0, fs);
        let meas_boost_db = 20.0 * f64::from(comp_lo / base_lo).log10();
        let pred_boost_db = filter.magnitude_db_at(600.0, f64::from(fs));
        assert!(
            (meas_boost_db - pred_boost_db).abs() < 0.6,
            "measured={meas_boost_db:.2} dB vs predicted={pred_boost_db:.2} dB"
        );

        comp.set_acoustic_comp(None);
        assert!(comp.is_bypass());
    }
}
