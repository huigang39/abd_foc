use std::f64::consts::TAU;

pub const EQ_MIN_DB: f64 = -12.0;
pub const EQ_MAX_DB: f64 = 12.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SoundEffect {
    #[default]
    Off,
    Reverb,
    Warm,
    Vocal,
    Retro,
    Radio,
}

impl SoundEffect {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Reverb => "reverb",
            Self::Warm => "warm",
            Self::Vocal => "vocal",
            Self::Retro => "retro",
            Self::Radio => "radio",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "off" | "none" | "flat" | "normal" => Some(Self::Off),
            "reverb" | "hall" | "live" => Some(Self::Reverb),
            "warm" | "tube" | "bass_warm" => Some(Self::Warm),
            "vocal" | "voice" | "clear" => Some(Self::Vocal),
            "retro" | "8bit" | "lofi" | "chiptune" => Some(Self::Retro),
            "radio" | "phone" | "vintage" => Some(Self::Radio),
            _ => None,
        }
    }

    pub fn code(self) -> u8 {
        match self {
            Self::Off => 0,
            Self::Reverb => 1,
            Self::Warm => 2,
            Self::Vocal => 3,
            Self::Retro => 4,
            Self::Radio => 5,
        }
    }

    pub fn from_code(code: u8) -> Self {
        match code {
            1 => Self::Reverb,
            2 => Self::Warm,
            3 => Self::Vocal,
            4 => Self::Retro,
            5 => Self::Radio,
            _ => Self::Off,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToneSettings {
    pub bass_db: f64,
    pub mid_db: f64,
    pub treble_db: f64,
    pub effect: SoundEffect,
}

impl Default for ToneSettings {
    fn default() -> Self {
        Self {
            bass_db: 0.0,
            mid_db: 0.0,
            treble_db: 0.0,
            effect: SoundEffect::Off,
        }
    }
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
            effect: self.effect,
        }
    }

    pub fn is_neutral(&self) -> bool {
        self.effect == SoundEffect::Off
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

        let (fx_bass, fx_mid, fx_treble) = match self.effect {
            SoundEffect::Off | SoundEffect::Reverb => (0.0, 0.0, 0.0),
            SoundEffect::Warm => (3.0, 0.5, -2.5),
            SoundEffect::Vocal => (-3.5, 4.0, 1.0),
            SoundEffect::Retro => (-1.5, 1.5, 3.0),
            SoundEffect::Radio => (-9.0, 4.5, -8.5),
        };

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
        match self.effect {
            SoundEffect::Off => (
                base_harmonics,
                base_attack_ms,
                base_decay_ms,
                base_sustain,
                base_release_ms,
            ),
            SoundEffect::Reverb => (
                base_harmonics,
                base_attack_ms,
                base_decay_ms.saturating_add(25).min(160),
                (base_sustain + 0.08).clamp(0.1, 0.95),
                base_release_ms.saturating_add(110).min(245),
            ),
            SoundEffect::Warm => (
                true,
                base_attack_ms.saturating_add(4).min(24),
                base_decay_ms.saturating_add(15).min(140),
                (base_sustain + 0.05).clamp(0.1, 0.92),
                base_release_ms.saturating_add(30).min(180),
            ),
            SoundEffect::Vocal => (
                base_harmonics,
                base_attack_ms.clamp(4, 12),
                base_decay_ms,
                (base_sustain + 0.04).clamp(0.1, 0.92),
                base_release_ms,
            ),
            SoundEffect::Retro => (true, 3, 25, 0.88, 22),
            SoundEffect::Radio => (
                false,
                base_attack_ms.clamp(3, 10),
                (base_decay_ms / 2).max(18),
                (base_sustain * 0.92).clamp(0.2, 0.85),
                (u16::from(base_release_ms) * 3 / 4).clamp(16, 120) as u8,
            ),
        }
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

pub struct ToneProcessor {
    sample_rate_hz: f64,
    settings: ToneSettings,
    bass: ToneBiquad,
    mid: ToneBiquad,
    treble: ToneBiquad,
    fx_a: ToneBiquad,
    fx_b: ToneBiquad,
    comb1: CombDelay,
    comb2: CombDelay,
    comb3: CombDelay,
    dc_prev_x: f32,
    dc_prev_y: f32,
    retro_counter: u32,
    retro_hold: f32,
    retro_step: u32,
}

impl ToneProcessor {
    pub fn new(sample_rate_hz: u32) -> Self {
        let fs = f64::from(sample_rate_hz.max(8000));
        let len1 = ((fs * 0.0297).round() as usize).max(16);
        let len2 = ((fs * 0.0371).round() as usize).max(20);
        let len3 = ((fs * 0.0467).round() as usize).max(24);
        let retro_step = ((fs / 4500.0).round() as u32).clamp(2, 10);
        Self {
            sample_rate_hz: fs,
            settings: ToneSettings::default(),
            bass: ToneBiquad::identity(),
            mid: ToneBiquad::identity(),
            treble: ToneBiquad::identity(),
            fx_a: ToneBiquad::identity(),
            fx_b: ToneBiquad::identity(),
            comb1: CombDelay::new(len1),
            comb2: CombDelay::new(len2),
            comb3: CombDelay::new(len3),
            dc_prev_x: 0.0,
            dc_prev_y: 0.0,
            retro_counter: 0,
            retro_hold: 0.0,
            retro_step,
        }
    }

    pub fn settings(&self) -> ToneSettings {
        self.settings
    }

    pub fn reset(&mut self) {
        self.bass.reset();
        self.mid.reset();
        self.treble.reset();
        self.fx_a.reset();
        self.fx_b.reset();
        self.comb1.reset();
        self.comb2.reset();
        self.comb3.reset();
        self.dc_prev_x = 0.0;
        self.dc_prev_y = 0.0;
        self.retro_counter = 0;
        self.retro_hold = 0.0;
    }

    pub fn update(&mut self, next: ToneSettings) {
        let next = next.clamped();
        let effect_changed = next.effect != self.settings.effect;
        let bass_changed = (next.bass_db - self.settings.bass_db).abs() > 1e-4;
        let mid_changed = (next.mid_db - self.settings.mid_db).abs() > 1e-4;
        let treble_changed = (next.treble_db - self.settings.treble_db).abs() > 1e-4;
        if !effect_changed && !bass_changed && !mid_changed && !treble_changed {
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
        if effect_changed {
            self.fx_a.reset();
            self.fx_b.reset();
            self.comb1.reset();
            self.comb2.reset();
            self.comb3.reset();
            self.retro_counter = 0;
            self.retro_hold = 0.0;
            match next.effect {
                SoundEffect::Off | SoundEffect::Reverb | SoundEffect::Retro => {
                    self.fx_a.set_identity();
                    self.fx_b.set_identity();
                }
                SoundEffect::Warm => {
                    self.fx_a
                        .set_low_shelf(fs, 240.0, std::f64::consts::FRAC_1_SQRT_2, 3.5);
                    self.fx_b
                        .set_high_shelf(fs, 3200.0, std::f64::consts::FRAC_1_SQRT_2, -3.0);
                }
                SoundEffect::Vocal => {
                    self.fx_a
                        .set_highpass(fs, 210.0, std::f64::consts::FRAC_1_SQRT_2);
                    self.fx_b.set_peaking(fs, 2100.0, 0.85, 5.0);
                }
                SoundEffect::Radio => {
                    self.fx_a.set_highpass(fs, 480.0, 0.85);
                    self.fx_b.set_lowpass(fs, 2600.0, 0.85);
                }
            }
        }
        self.settings = next;
    }

    #[inline]
    pub fn process_sample(&mut self, sample: f32) -> f32 {
        if self.settings.is_neutral() {
            return sample;
        }
        let mut x = f64::from(if sample.is_finite() { sample } else { 0.0 });
        if self.settings.has_eq() {
            x = self.bass.process(x);
            x = self.mid.process(x);
            x = self.treble.process(x);
        }
        let y = match self.settings.effect {
            SoundEffect::Off => x as f32,
            SoundEffect::Reverb => {
                let dry = x as f32;
                let c1 = self.comb1.process(dry, 0.56, 0.35);
                let c2 = self.comb2.process(dry, 0.54, 0.38);
                let c3 = self.comb3.process(dry, 0.52, 0.42);
                let wet = (c1 + c2 + c3) * 0.36;
                dry * 0.78 + wet * 0.42
            }
            SoundEffect::Warm => {
                let shaped = self.fx_b.process(self.fx_a.process(x)) as f32;
                let sat = (shaped * 1.25).tanh() + 0.14 * shaped * shaped;
                let dc_free = sat - self.dc_prev_x + 0.995 * self.dc_prev_y;
                self.dc_prev_x = sat;
                self.dc_prev_y = dc_free;
                dc_free * 0.90
            }
            SoundEffect::Vocal => (self.fx_b.process(self.fx_a.process(x)) as f32) * 1.05,
            SoundEffect::Retro => {
                let raw = x as f32;
                if self.retro_counter == 0 {
                    let levels = 14.0_f32;
                    let q = (raw.clamp(-1.0, 1.0) * levels).round() / levels;
                    self.retro_hold = q;
                }
                self.retro_counter += 1;
                if self.retro_counter >= self.retro_step {
                    self.retro_counter = 0;
                }
                self.retro_hold * 0.95
            }
            SoundEffect::Radio => {
                let bp = self.fx_b.process(self.fx_a.process(x)) as f32;
                (bp * 1.85).tanh() * 0.90
            }
        };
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
    fn reverb_produces_decay_tail_after_impulse() {
        let mut proc = ToneProcessor::new(16_000);
        proc.update(ToneSettings {
            effect: SoundEffect::Reverb,
            ..ToneSettings::default()
        });
        let mut tail_energy = 0.0_f32;
        for i in 0..4000 {
            let x = if i < 80 { 0.5 } else { 0.0 };
            let y = proc.process_sample(x);
            if i > 600 {
                tail_energy += y.abs();
            }
        }
        assert!(tail_energy > 2.0, "reverb must leave audible tail");
    }

    #[test]
    fn radio_effect_attenuates_low_bass_and_high_treble() {
        let fs = 16_000;
        let mut radio = ToneProcessor::new(fs);
        radio.update(ToneSettings {
            effect: SoundEffect::Radio,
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
            effect: SoundEffect::Off,
        };
        assert!(tone.midi_freq_gain(110.0) > 1.5);
        assert!(tone.midi_freq_gain(900.0) < 0.7);
        assert!(tone.midi_freq_gain(4000.0) > 1.5);
    }
}
