use super::acoustic::AcousticCompFilter;
use super::audio_stream::{
    SOUND_PCM_SAMPLE_RATE_HZ, SPECTRUM_BANDS, SPECTRUM_FFT_SIZE, compute_pcm_spectrum, ulaw_decode,
    ulaw_encode,
};
use super::band::{BAND_ALL_TRACKS_MASK, BandPreset, BandProject, BandRole, VocalVowel};
use super::drums::DrumKind;
use super::playback::SoundAxisMode;
use super::tone::{SoundEffect, ToneProcessor, ToneSettings};
use std::collections::VecDeque;
use std::f64::consts::TAU;

pub const SOUND_PCM_PDO_MAGIC_BASE: f32 = 14_082_000.0;
pub const SOUND_PCM_PDO_MAX_BYTES: usize = 24;

pub fn pack_pcm_pdo_words(
    seq: u32,
    axis_mode: SoundAxisMode,
    active: bool,
    sample_rate_hz: u32,
    generation: u8,
    amplitude_a: f32,
    samples: &[u8],
) -> [u32; 9] {
    let count = if active {
        samples.len().min(SOUND_PCM_PDO_MAX_BYTES)
    } else {
        0
    };
    let mut padded = [0u8; SOUND_PCM_PDO_MAX_BYTES];
    padded[..count].copy_from_slice(&samples[..count]);
    let w_from = |off: usize| -> u32 {
        u32::from_le_bytes([
            padded[off],
            padded[off + 1],
            padded[off + 2],
            padded[off + 3],
        ])
    };
    let rate_code: u32 = match sample_rate_hz {
        12_000 => 1,
        8_000 => 2,
        24_000 => 3,
        _ => 0,
    };
    let amp_ma = ((amplitude_a.clamp(0.0, 30.0) * 1000.0).round() as u32).min(30_000);
    let safe_gen = u32::from(generation.max(1));
    let hdr = (count as u32)
        | (u32::from(active) << 5)
        | (rate_code << 6)
        | (amp_ma << 8)
        | (safe_gen << 24);
    let axis_bits: u32 = match axis_mode {
        SoundAxisMode::D => 0,
        SoundAxisMode::Q => 1,
        SoundAxisMode::Split => 2,
    };
    let wrapped_seq = if seq == 0 {
        1
    } else {
        ((seq - 1) % 16_777_200) + 1
    };
    let seq_f = wrapped_seq as f32;
    let magic_f = SOUND_PCM_PDO_MAGIC_BASE + axis_bits as f32;
    [
        w_from(0),
        w_from(4),
        w_from(8),
        w_from(12),
        seq_f.to_bits(),
        magic_f.to_bits(),
        hdr,
        w_from(16),
        w_from(20),
    ]
}

pub fn pack_pcm_pdo_bytes(
    seq: u32,
    axis_mode: SoundAxisMode,
    active: bool,
    sample_rate_hz: u32,
    generation: u8,
    amplitude_a: f32,
    samples: &[u8],
) -> [u8; 36] {
    let words = pack_pcm_pdo_words(
        seq,
        axis_mode,
        active,
        sample_rate_hz,
        generation,
        amplitude_a,
        samples,
    );
    let mut out = [0u8; 36];
    for (i, w) in words.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
    }
    out
}

#[derive(Clone, Copy)]
struct BandBiquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Default for BandBiquad {
    fn default() -> Self {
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
}

impl BandBiquad {
    fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    fn set_bandpass(&mut self, fs: f64, fc: f64, bw_hz: f64) {
        let clamped_fc = fc.clamp(70.0, (fs * 0.44).max(160.0));
        let q = (clamped_fc / bw_hz.max(25.0)).clamp(0.45, 24.0);
        let w0 = TAU * clamped_fc / fs;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        self.b0 = (alpha / a0) as f32;
        self.b1 = 0.0;
        self.b2 = (-alpha / a0) as f32;
        self.a1 = ((-2.0 * cos_w0) / a0) as f32;
        self.a2 = ((1.0 - alpha) / a0) as f32;
    }

    fn set_highpass(&mut self, fs: f64, fc: f64, q: f64) {
        let w0 = TAU * (fc / fs).clamp(0.0005, 0.44);
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(0.4));
        let a0 = 1.0 + alpha;
        self.b0 = (((1.0 + cos_w0) * 0.5) / a0) as f32;
        self.b1 = (-(1.0 + cos_w0) / a0) as f32;
        self.b2 = (((1.0 + cos_w0) * 0.5) / a0) as f32;
        self.a1 = ((-2.0 * cos_w0) / a0) as f32;
        self.a2 = ((1.0 - alpha) / a0) as f32;
    }

    fn set_lowpass(&mut self, fs: f64, fc: f64, q: f64) {
        let w0 = TAU * (fc / fs).clamp(0.0005, 0.44);
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(0.4));
        let a0 = 1.0 + alpha;
        self.b0 = (((1.0 - cos_w0) * 0.5) / a0) as f32;
        self.b1 = ((1.0 - cos_w0) / a0) as f32;
        self.b2 = (((1.0 - cos_w0) * 0.5) / a0) as f32;
        self.a1 = ((-2.0 * cos_w0) / a0) as f32;
        self.a2 = ((1.0 - alpha) / a0) as f32;
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        if y.is_finite() {
            y
        } else {
            self.reset();
            0.0
        }
    }
}

#[derive(Clone, Copy)]
struct KlattResonator {
    a: f32,
    b: f32,
    c: f32,
    y1: f32,
    y2: f32,
}

impl Default for KlattResonator {
    fn default() -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            y1: 0.0,
            y2: 0.0,
        }
    }
}

impl KlattResonator {
    fn reset(&mut self) {
        self.y1 = 0.0;
        self.y2 = 0.0;
    }

    fn configure(&mut self, fs: f64, fc_hz: f64, bw_hz: f64) {
        let max_fc = (fs * 0.435).max(300.0);
        let fc = fc_hz.clamp(140.0, max_fc);
        let bw = bw_hz.clamp(42.0, fs * 0.26);
        let r = (-std::f64::consts::PI * bw / fs).exp().clamp(0.0, 0.992);
        let c = -(r * r);
        let b = 2.0 * r * (TAU * fc / fs).cos();
        let a = 1.0 - b - c;
        self.a = a as f32;
        self.b = b as f32;
        self.c = c as f32;
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.a * x + self.b * self.y1 + self.c * self.y2;
        if y.is_finite() {
            self.y2 = self.y1;
            self.y1 = y;
            y
        } else {
            self.reset();
            0.0
        }
    }
}

fn pitch_to_hz(pitch: u8, shift_st: i32, max_hz: f64) -> f64 {
    let p = (i32::from(pitch) + shift_st).clamp(12, 118);
    (440.0 * 2.0_f64.powf((f64::from(p) - 69.0) / 12.0)).clamp(24.0, max_hz)
}

#[inline]
fn next_noise(prng: &mut u32) -> f32 {
    let mut x = if *prng == 0 { 0x2468_ace1 } else { *prng };
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *prng = x;
    (x as i32) as f32 / 2_147_483_648.0
}

#[inline]
fn poly_blep(t: f64, dt: f64) -> f64 {
    if dt <= 1e-7 {
        return 0.0;
    }
    if t < dt {
        let u = t / dt;
        u + u - u * u - 1.0
    } else if t > 1.0 - dt {
        let u = (t - 1.0) / dt;
        u * u + u + u + 1.0
    } else {
        0.0
    }
}

#[inline]
fn poly_blep_saw(phase_norm: f64, dt_norm: f64) -> f32 {
    let p = phase_norm.fract();
    ((2.0 * p - 1.0) - poly_blep(p, dt_norm)) as f32
}

#[inline]
fn lf_glottal_deriv(phase_norm: f64, dt_norm: f64, open_q: f64) -> (f32, f32) {
    let p = phase_norm.fract();
    let blep_saw = (2.0 * p - 1.0) - poly_blep(p, dt_norm);
    let oq = open_q.clamp(0.38, 0.74);
    if p < oq {
        let u = p / oq;
        let warped = u * (0.68 + 0.32 * u);
        let dome = (TAU * warped).sin();
        let open_win = (std::f64::consts::PI * u).sin();
        (
            (0.50 * blep_saw + 0.58 * dome) as f32,
            (open_win * open_win) as f32,
        )
    } else {
        ((0.50 * blep_saw) as f32, 0.04)
    }
}

#[inline]
fn soft_ceiling(x: f32) -> f32 {
    let ax = x.abs();
    if ax <= 0.68 {
        x
    } else {
        let excess = ax - 0.68;
        let compressed = 0.68 + 0.29 * (excess / 0.29).tanh();
        compressed.copysign(x)
    }
}

const HAT_RATIOS: [f64; 6] = [205.3, 304.4, 369.6, 522.7, 540.0, 800.0];

#[derive(Clone, Copy)]
struct BandDrumEngine {
    prng: u32,
    hp_prev: f32,
    snare_bp_lp: f32,
    snare_bp_hp: f32,
    hat_hp_prev: f32,
    duck_gain: f32,
    kick_phase: f64,
    kick_hz: f64,
    kick_end_hz: f64,
    kick_punch_env: f32,
    kick_env: f32,
    kick_amp: f32,
    kick_click: f32,
    kick_decay: f32,
    snare_phase: f64,
    snare_phase2: f64,
    snare_hz: f64,
    snare_env: f32,
    snare_noise_env: f32,
    snare_amp: f32,
    snare_is_clap: bool,
    clap_age_s: f64,
    hat_env: f32,
    hat_amp: f32,
    hat_decay: f32,
    hat_phases: [f64; 6],
    tom_phase: f64,
    tom_hz: f64,
    tom_end_hz: f64,
    tom_env: f32,
    tom_amp: f32,
    tom_decay: f32,
    tom_noise: f32,
}

impl Default for BandDrumEngine {
    fn default() -> Self {
        Self {
            prng: 0x2468_ace1,
            hp_prev: 0.0,
            snare_bp_lp: 0.0,
            snare_bp_hp: 0.0,
            hat_hp_prev: 0.0,
            duck_gain: 1.0,
            kick_phase: 0.0,
            kick_hz: 170.0,
            kick_end_hz: 54.0,
            kick_punch_env: 0.0,
            kick_env: 0.0,
            kick_amp: 0.0,
            kick_click: 0.0,
            kick_decay: 19.0,
            snare_phase: 0.0,
            snare_phase2: 0.0,
            snare_hz: 210.0,
            snare_env: 0.0,
            snare_noise_env: 0.0,
            snare_amp: 0.0,
            snare_is_clap: false,
            clap_age_s: 0.0,
            hat_env: 0.0,
            hat_amp: 0.0,
            hat_decay: 48.0,
            hat_phases: [0.0; 6],
            tom_phase: 0.0,
            tom_hz: 180.0,
            tom_end_hz: 80.0,
            tom_env: 0.0,
            tom_amp: 0.0,
            tom_decay: 20.0,
            tom_noise: 0.0,
        }
    }
}

impl BandDrumEngine {
    fn reset(&mut self) {
        *self = Self::default();
    }

    fn is_active(&self) -> bool {
        self.kick_env > 1e-4
            || self.snare_env > 1e-4
            || self.snare_noise_env > 1e-4
            || self.hat_env > 1e-4
            || self.tom_env > 1e-4
    }

    fn hp_noise(&mut self) -> f32 {
        let white = next_noise(&mut self.prng);
        let hp = white - self.hp_prev;
        self.hp_prev = self.hp_prev * 0.68 + white * 0.32;
        (hp * 0.80).clamp(-1.0, 1.0)
    }

    fn trigger(&mut self, kind: DrumKind, velocity: u8, preset: BandPreset) {
        let amp = (f32::from(velocity.max(16)) / 127.0).sqrt();
        match kind {
            DrumKind::Kick => {
                self.kick_amp = amp * 1.12;
                match preset {
                    BandPreset::ElectronicKit => {
                        self.kick_hz = 165.0;
                        self.kick_end_hz = 48.0;
                        self.kick_decay = 13.0;
                        self.kick_click = 0.72;
                    }
                    BandPreset::RockKit => {
                        self.kick_hz = 210.0;
                        self.kick_end_hz = 56.0;
                        self.kick_decay = 19.5;
                        self.kick_click = 1.20;
                    }
                    _ => {
                        self.kick_hz = 180.0;
                        self.kick_end_hz = 54.0;
                        self.kick_decay = 18.0;
                        self.kick_click = 0.92;
                    }
                }
                self.kick_punch_env = 1.0;
                self.kick_env = 1.0;
                self.kick_phase = 0.0;
                self.duck_gain = self.duck_gain.min(1.0 - 0.26 * amp.min(1.0));
            }
            DrumKind::Snare => {
                self.snare_amp = amp
                    * if preset == BandPreset::RockKit {
                        0.96
                    } else {
                        0.88
                    };
                self.snare_is_clap = false;
                self.snare_hz = if preset == BandPreset::ElectronicKit {
                    188.0
                } else {
                    205.0
                };
                self.snare_env = 1.0;
                self.snare_noise_env = 1.0;
                self.snare_phase = 0.0;
                self.snare_phase2 = 0.0;
            }
            DrumKind::Clap => {
                self.snare_amp = amp * 0.86;
                self.snare_is_clap = true;
                self.snare_env = 0.0;
                self.snare_noise_env = 1.0;
                self.clap_age_s = 0.0;
            }
            DrumKind::ClosedHat => {
                self.hat_amp = amp * 0.48;
                self.hat_env = 1.0;
                self.hat_decay = if preset == BandPreset::ElectronicKit {
                    60.0
                } else {
                    44.0
                };
            }
            DrumKind::OpenHat => {
                self.hat_amp = amp * 0.54;
                self.hat_env = 1.0;
                self.hat_decay = 9.5;
            }
            DrumKind::LowTom => {
                self.tom_amp = amp * 0.90;
                self.tom_hz = 162.0;
                self.tom_end_hz = 74.0;
                self.tom_env = 1.0;
                self.tom_decay = 17.0;
                self.tom_noise = 0.08;
                self.tom_phase = 0.0;
            }
            DrumKind::HighTom => {
                self.tom_amp = amp * 0.85;
                self.tom_hz = 258.0;
                self.tom_end_hz = 122.0;
                self.tom_env = 1.0;
                self.tom_decay = 21.0;
                self.tom_noise = 0.08;
                self.tom_phase = 0.0;
            }
            DrumKind::Rimshot => {
                self.tom_amp = amp * 0.74;
                self.tom_hz = 980.0;
                self.tom_end_hz = 690.0;
                self.tom_env = 1.0;
                self.tom_decay = 65.0;
                self.tom_noise = 0.28;
                self.tom_phase = 0.0;
            }
        }
    }

    fn step(&mut self, dt: f64, max_hz: f64) -> (f32, f32) {
        let dt_f = dt as f32;
        if self.duck_gain < 1.0 {
            self.duck_gain = (self.duck_gain + dt_f * 15.0).min(1.0);
        }
        if !self.is_active() {
            return (0.0, self.duck_gain);
        }
        let n = self.hp_noise();
        let lp_a = ((TAU * 2600.0_f64.min(max_hz * 0.85) * dt)
            / (1.0 + TAU * 2600.0_f64.min(max_hz * 0.85) * dt)) as f32;
        self.snare_bp_lp += lp_a * (n - self.snare_bp_lp);
        let hp_a = ((TAU * 620.0 * dt) / (1.0 + TAU * 620.0 * dt)) as f32;
        self.snare_bp_hp += hp_a * (self.snare_bp_lp - self.snare_bp_hp);
        let snare_wire = (self.snare_bp_lp - self.snare_bp_hp) * 1.45;

        let mut out = 0.0_f32;
        if self.kick_env > 1e-4 {
            self.kick_hz =
                self.kick_end_hz + (self.kick_hz - self.kick_end_hz) * (1.0 - dt * 46.0).max(0.0);
            let inst_hz = self.kick_hz + 95.0 * f64::from(self.kick_punch_env);
            self.kick_phase = (self.kick_phase + TAU * inst_hz * dt) % TAU;
            let s1 = self.kick_phase.sin() as f32;
            let s2 = (2.0 * self.kick_phase).sin() as f32;
            let s3 = (3.0 * self.kick_phase).sin() as f32;
            out += self.kick_amp * self.kick_env * (0.64 * s1 + 0.26 * s2 + 0.14 * s3)
                + self.kick_amp * 0.20 * self.kick_click * snare_wire;
            self.kick_punch_env *= (1.0 - dt_f * 210.0).max(0.0);
            self.kick_env *= (1.0 - dt_f * self.kick_decay).max(0.0);
            self.kick_click *= (1.0 - dt_f * 360.0).max(0.0);
            if self.kick_env <= 1e-4 {
                self.kick_env = 0.0;
            }
        }
        if self.snare_env > 1e-4 || self.snare_noise_env > 1e-4 {
            if self.snare_is_clap {
                self.clap_age_s += dt;
                let env = if self.clap_age_s < 0.026 {
                    let local = (self.clap_age_s % 0.0085) as f32;
                    (1.0 - local * 105.0).max(0.18)
                } else {
                    self.snare_noise_env *= (1.0 - dt_f * 15.0).max(0.0);
                    self.snare_noise_env
                };
                out += self.snare_amp * 0.80 * env * (0.65 * snare_wire + 0.35 * n);
                if self.snare_noise_env <= 1e-4 {
                    self.snare_noise_env = 0.0;
                }
            } else {
                if self.snare_env > 1e-4 {
                    self.snare_hz = 142.0 + (self.snare_hz - 142.0) * (1.0 - dt * 36.0).max(0.0);
                    self.snare_phase = (self.snare_phase + TAU * self.snare_hz * dt) % TAU;
                    self.snare_phase2 =
                        (self.snare_phase2 + TAU * (self.snare_hz * 1.76) * dt) % TAU;
                    let body = 0.68 * (self.snare_phase.sin() as f32)
                        + 0.32 * (self.snare_phase2.sin() as f32);
                    out += self.snare_amp * 0.50 * self.snare_env * body;
                    self.snare_env *= (1.0 - dt_f * 28.0).max(0.0);
                    if self.snare_env <= 1e-4 {
                        self.snare_env = 0.0;
                    }
                }
                out +=
                    self.snare_amp * 0.72 * self.snare_noise_env * (0.68 * snare_wire + 0.32 * n);
                self.snare_noise_env *= (1.0 - dt_f * 16.5).max(0.0);
                if self.snare_noise_env <= 1e-4 {
                    self.snare_noise_env = 0.0;
                }
            }
        }
        if self.hat_env > 1e-4 {
            let mut metal_acc = 0.0_f32;
            for (idx, &base_f) in HAT_RATIOS.iter().enumerate() {
                let f = (base_f * 6.2).min(max_hz * (0.62 + 0.055 * idx as f64));
                self.hat_phases[idx] = (self.hat_phases[idx] + TAU * f * dt) % TAU;
                let sq = if self.hat_phases[idx] < std::f64::consts::PI {
                    1.0_f32
                } else {
                    -1.0_f32
                };
                metal_acc += sq;
            }
            let raw_metal = metal_acc * (1.0 / 6.0);
            let hp_metal = raw_metal - self.hat_hp_prev;
            self.hat_hp_prev = self.hat_hp_prev * 0.42 + raw_metal * 0.58;
            out += self.hat_amp * 0.62 * self.hat_env * (0.52 * n + 0.48 * hp_metal);
            self.hat_env *= (1.0 - dt_f * self.hat_decay).max(0.0);
            if self.hat_env <= 1e-4 {
                self.hat_env = 0.0;
            }
        }
        if self.tom_env > 1e-4 {
            self.tom_hz =
                self.tom_end_hz + (self.tom_hz - self.tom_end_hz) * (1.0 - dt * 34.0).max(0.0);
            self.tom_phase = (self.tom_phase + TAU * self.tom_hz * dt) % TAU;
            let s = self.tom_phase.sin() as f32;
            let s2 = (2.0 * self.tom_phase).sin() as f32;
            out +=
                self.tom_amp * self.tom_env * (0.76 * s + 0.24 * s2 + self.tom_noise * snare_wire);
            self.tom_env *= (1.0 - dt_f * self.tom_decay).max(0.0);
            if self.tom_env <= 1e-4 {
                self.tom_env = 0.0;
            }
        }
        (out, self.duck_gain)
    }
}

#[derive(Clone, Copy)]
struct BassVoice {
    active: bool,
    releasing: bool,
    live: bool,
    note_idx: Option<usize>,
    pitch: u8,
    velocity: f32,
    phase: f64,
    age_s: f64,
    env: f32,
    lp_state: f32,
}

impl Default for BassVoice {
    fn default() -> Self {
        Self {
            active: false,
            releasing: false,
            live: false,
            note_idx: None,
            pitch: 40,
            velocity: 0.0,
            phase: 0.0,
            age_s: 0.0,
            env: 0.0,
            lp_state: 0.0,
        }
    }
}

impl BassVoice {
    fn trigger(&mut self, note_idx: Option<usize>, pitch: u8, velocity: u8, live: bool) {
        self.active = true;
        self.releasing = false;
        self.live = live;
        self.note_idx = note_idx;
        self.pitch = pitch;
        self.velocity = (f32::from(velocity.max(20)) / 127.0).sqrt();
        self.phase = 0.0;
        self.age_s = 0.0;
        self.env = 0.0;
        self.lp_state = 0.0;
    }

    fn step(&mut self, dt: f64, fs: f64, shift_st: i32, preset: BandPreset) -> f32 {
        if !self.active {
            return 0.0;
        }
        let max_hz = fs * 0.44;
        let hz = pitch_to_hz(self.pitch, shift_st, max_hz);
        self.phase = (self.phase + TAU * hz * dt) % TAU;
        self.age_s += dt;

        let (atk, rel) = match preset {
            BandPreset::SlapBass => (0.0025_f32, 0.045_f32),
            BandPreset::SynthBass => (0.004, 0.055),
            _ => (0.0045, 0.062),
        };
        if self.releasing {
            self.env -= (dt as f32) / rel;
            if self.env <= 1e-4 {
                self.active = false;
                self.env = 0.0;
                return 0.0;
            }
        } else if self.age_s < f64::from(atk) {
            self.env = (self.age_s as f32) / atk;
        } else {
            let decay_rate = if preset == BandPreset::SlapBass {
                4.0
            } else {
                1.8
            };
            let sustain = if preset == BandPreset::SlapBass {
                0.56
            } else {
                0.78
            };
            self.env = sustain
                + (1.0 - sustain) * (-(self.age_s - f64::from(atk)) * decay_rate).exp() as f32;
        }

        let p = self.phase;
        let pluck = (-self.age_s * 15.0).exp() as f32;
        let low_boost = if hz < 140.0 {
            ((140.0 - hz) / 85.0).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let mut raw = (p.sin() as f32) * (0.76 - 0.14 * low_boost);
        if hz * 2.0 < max_hz {
            let h2 = match preset {
                BandPreset::SlapBass => 0.66 + 0.34 * pluck,
                BandPreset::SynthBass => 0.56 + 0.26 * pluck,
                _ => 0.54 + 0.30 * low_boost + 0.18 * pluck,
            };
            raw += h2 * ((2.0 * p).sin() as f32);
        }
        if hz * 3.0 < max_hz {
            let h3 = match preset {
                BandPreset::SlapBass => 0.48 + 0.30 * pluck,
                BandPreset::SynthBass => 0.40 + 0.22 * pluck,
                _ => 0.34 + 0.26 * low_boost + 0.14 * pluck,
            };
            raw += h3 * ((3.0 * p).sin() as f32);
        }
        if hz * 4.0 < max_hz {
            let h4 = match preset {
                BandPreset::SlapBass => 0.30 + 0.28 * pluck,
                BandPreset::SynthBass => 0.26 + 0.18 * pluck,
                _ => 0.18 + 0.14 * low_boost + 0.12 * pluck,
            };
            raw += h4 * ((4.0 * p).sin() as f32);
        }
        if hz * 5.0 < max_hz && matches!(preset, BandPreset::SlapBass | BandPreset::SynthBass) {
            raw += (0.16 + 0.20 * pluck) * ((5.0 * p).sin() as f32);
        }

        let cutoff = match preset {
            BandPreset::SlapBass => (hz * (3.5 + 5.8 * f64::from(pluck))).min(max_hz),
            BandPreset::SynthBass => (hz * (2.8 + 5.0 * f64::from(pluck))).min(max_hz),
            _ => (hz * (2.7 + 3.4 * f64::from(pluck))).min(max_hz),
        };
        let alpha = ((TAU * cutoff * dt) / (1.0 + TAU * cutoff * dt)) as f32;
        self.lp_state += alpha * (raw - self.lp_state);
        (self.lp_state * 0.88).tanh() * self.env * self.velocity
    }
}

const MAX_KS_DELAY: usize = 1024;

#[derive(Clone)]
struct GuitarVoice {
    active: bool,
    releasing: bool,
    live: bool,
    note_idx: Option<usize>,
    pitch: u8,
    velocity: f32,
    delay_line: [f32; MAX_KS_DELAY],
    write_pos: usize,
    delay_len: f64,
    prev_out: f32,
    ap_x1: f32,
    ap_y1: f32,
    core_phase: f64,
    fifth_phase: f64,
    stagger_samples: usize,
    age_s: f64,
    env: f32,
    preset: BandPreset,
}

impl Default for GuitarVoice {
    fn default() -> Self {
        Self {
            active: false,
            releasing: false,
            live: false,
            note_idx: None,
            pitch: 52,
            velocity: 0.0,
            delay_line: [0.0; MAX_KS_DELAY],
            write_pos: 0,
            delay_len: 100.0,
            prev_out: 0.0,
            ap_x1: 0.0,
            ap_y1: 0.0,
            core_phase: 0.0,
            fifth_phase: 0.0,
            stagger_samples: 0,
            age_s: 0.0,
            env: 0.0,
            preset: BandPreset::ElectricDrive,
        }
    }
}

impl GuitarVoice {
    #[allow(clippy::too_many_arguments)]
    fn trigger(
        &mut self,
        note_idx: Option<usize>,
        pitch: u8,
        velocity: u8,
        live: bool,
        fs: f64,
        shift_st: i32,
        preset: BandPreset,
        stagger_samples: usize,
        prng: &mut u32,
    ) {
        let hz = pitch_to_hz(pitch, shift_st, fs * 0.42);
        let period = (fs / hz).clamp(6.0, (MAX_KS_DELAY - 4) as f64);
        self.active = true;
        self.releasing = false;
        self.live = live;
        self.note_idx = note_idx;
        self.pitch = pitch;
        self.velocity = (f32::from(velocity.max(20)) / 127.0).sqrt();
        self.delay_len = period;
        self.write_pos = 0;
        self.prev_out = 0.0;
        self.ap_x1 = 0.0;
        self.ap_y1 = 0.0;
        self.core_phase = 0.0;
        self.fifth_phase = 0.0;
        self.stagger_samples = stagger_samples;
        self.age_s = 0.0;
        self.env = 1.0;
        self.preset = preset;

        let fill_len = (period.ceil() as usize + 2).min(MAX_KS_DELAY);
        let mut lp = 0.0_f32;
        let pick_offset = ((period * 0.22).round() as usize).max(1);
        for i in 0..MAX_KS_DELAY {
            if i < fill_len {
                let n = next_noise(prng);
                lp = lp * 0.42 + n * 0.58;
                let phase = TAU * (i as f64) / period;
                let body = (phase.sin() as f32) * 0.36 + ((2.0 * phase).sin() as f32) * 0.14;
                self.delay_line[i] = lp * 0.80 + body;
            } else {
                self.delay_line[i] = 0.0;
            }
        }
        for i in (pick_offset..fill_len).rev() {
            self.delay_line[i] -= 0.42 * self.delay_line[i - pick_offset];
        }
        self.write_pos = fill_len % MAX_KS_DELAY;
    }

    fn step(&mut self, dt: f64, fs: f64, shift_st: i32) -> f32 {
        if !self.active {
            return 0.0;
        }
        if self.stagger_samples > 0 {
            self.stagger_samples -= 1;
            return 0.0;
        }
        self.age_s += dt;
        if self.releasing {
            self.env -= (dt as f32) / 0.055;
            if self.env <= 1e-4 {
                self.active = false;
                self.env = 0.0;
                return 0.0;
            }
        }
        let rd_pos =
            (self.write_pos as f64 + MAX_KS_DELAY as f64 - self.delay_len) % (MAX_KS_DELAY as f64);
        let i0 = rd_pos.floor() as usize % MAX_KS_DELAY;
        let i1 = (i0 + 1) % MAX_KS_DELAY;
        let frac = (rd_pos - rd_pos.floor()) as f32;
        let delayed = self.delay_line[i0] + (self.delay_line[i1] - self.delay_line[i0]) * frac;
        let damp = match self.preset {
            BandPreset::CleanGuitar => 0.9960_f32,
            _ => 0.9974_f32,
        };
        let avg = 0.56 * delayed + 0.44 * self.prev_out;
        self.prev_out = delayed;
        let disp_c = -0.18_f32;
        let dispersed = disp_c * avg + self.ap_x1 - disp_c * self.ap_y1;
        self.ap_x1 = avg;
        self.ap_y1 = if dispersed.is_finite() {
            dispersed
        } else {
            0.0
        };
        let filtered = self.ap_y1 * damp;
        self.delay_line[self.write_pos] = filtered;
        self.write_pos = (self.write_pos + 1) % MAX_KS_DELAY;

        let max_hz = fs * 0.44;
        let hz = pitch_to_hz(self.pitch, shift_st, max_hz);
        self.core_phase = (self.core_phase + TAU * hz * dt) % TAU;
        let mut sig = filtered;

        match self.preset {
            BandPreset::CleanGuitar => {
                if self.age_s > 2.4 && filtered.abs() < 1e-4 {
                    self.active = false;
                }
                let body =
                    (self.core_phase.sin() as f32) * 0.14 * ((-self.age_s * 3.0).exp() as f32);
                sig = sig * 1.12 + body;
            }
            BandPreset::ElectricDrive => {
                let sus = (-self.age_s * 1.35).exp() as f32;
                let core = (self.core_phase.sin() as f32
                    + 0.42 * (2.0 * self.core_phase).sin() as f32)
                    * 0.34
                    * sus;
                sig = sig * 0.92 + core;
            }
            BandPreset::PowerChord => {
                let f5 = (hz * 1.498_307).min(max_hz);
                self.fifth_phase = (self.fifth_phase + TAU * f5 * dt) % TAU;
                let sus = (-self.age_s * 1.15).exp() as f32;
                let root =
                    self.core_phase.sin() as f32 + 0.38 * (2.0 * self.core_phase).sin() as f32;
                let fifth =
                    self.fifth_phase.sin() as f32 + 0.28 * (2.0 * self.fifth_phase).sin() as f32;
                sig = sig * 0.82 + (root * 0.46 + fifth * 0.36) * sus;
            }
            _ => {}
        }
        sig * self.env * self.velocity
    }
}

#[derive(Clone, Copy)]
struct KeysVoice {
    active: bool,
    releasing: bool,
    live: bool,
    note_idx: Option<usize>,
    pitch: u8,
    velocity: f32,
    phase: f64,
    phase_detune: f64,
    lfo_phase: f64,
    age_s: f64,
    env: f32,
    lp_state: f32,
    lp_state2: f32,
}

impl Default for KeysVoice {
    fn default() -> Self {
        Self {
            active: false,
            releasing: false,
            live: false,
            note_idx: None,
            pitch: 60,
            velocity: 0.0,
            phase: 0.0,
            phase_detune: 0.0,
            lfo_phase: 0.0,
            age_s: 0.0,
            env: 0.0,
            lp_state: 0.0,
            lp_state2: 0.0,
        }
    }
}

impl KeysVoice {
    fn trigger(&mut self, note_idx: Option<usize>, pitch: u8, velocity: u8, live: bool) {
        self.active = true;
        self.releasing = false;
        self.live = live;
        self.note_idx = note_idx;
        self.pitch = pitch;
        self.velocity = (f32::from(velocity.max(20)) / 127.0).sqrt();
        self.phase = 0.0;
        self.phase_detune = 0.27;
        self.lfo_phase = 0.0;
        self.age_s = 0.0;
        self.env = 0.0;
        self.lp_state = 0.0;
        self.lp_state2 = 0.0;
    }

    fn step(&mut self, dt: f64, fs: f64, shift_st: i32, preset: BandPreset) -> f32 {
        if !self.active {
            return 0.0;
        }
        let max_hz = fs * 0.44;
        let hz = pitch_to_hz(self.pitch, shift_st, max_hz);
        let dt_norm = (hz * dt).clamp(1e-5, 0.44);
        self.phase = (self.phase + dt_norm).fract();
        self.age_s += dt;

        let (atk, rel) = match preset {
            BandPreset::Organ => (0.005_f32, 0.045_f32),
            BandPreset::SynthLead => (0.010, 0.095),
            _ => (0.0035, 0.115),
        };
        if self.releasing {
            self.env -= (dt as f32) / rel;
            if self.env <= 1e-4 {
                self.active = false;
                self.env = 0.0;
                return 0.0;
            }
        } else if self.age_s < f64::from(atk) {
            self.env = (self.age_s as f32) / atk;
        } else if preset == BandPreset::Organ {
            self.env = 0.90;
        } else if preset == BandPreset::SynthLead {
            self.env = 0.84 + 0.16 * (-(self.age_s - f64::from(atk)) * 3.2).exp() as f32;
        } else {
            self.env = 0.34 + 0.66 * (-(self.age_s - f64::from(atk)) * 2.1).exp() as f32;
        }

        let p_rad = TAU * self.phase;
        let wave = match preset {
            BandPreset::Organ => {
                self.lfo_phase = (self.lfo_phase + TAU * 6.1 * dt) % TAU;
                let rotary = 1.0 + 0.075 * (self.lfo_phase.sin() as f32);
                let mut acc = 0.68 * (p_rad.sin() as f32) + 0.22 * ((0.5 * p_rad).sin() as f32);
                if hz * 2.0 < max_hz {
                    acc += 0.42 * ((2.0 * p_rad).sin() as f32);
                }
                if hz * 3.0 < max_hz {
                    acc += 0.28 * ((3.0 * p_rad).sin() as f32);
                }
                if hz * 4.0 < max_hz {
                    acc += 0.16 * ((4.0 * p_rad).sin() as f32);
                }
                if hz * 6.0 < max_hz {
                    acc += 0.09 * ((6.0 * p_rad).sin() as f32);
                }
                acc * 0.60 * rotary
            }
            BandPreset::SynthLead => {
                let dt2 = (hz * 1.0052 * dt).clamp(1e-5, 0.44);
                self.phase_detune = (self.phase_detune + dt2).fract();
                let saw1 = poly_blep_saw(self.phase, dt_norm);
                let saw2 = poly_blep_saw(self.phase_detune, dt2);
                let raw = (saw1 + saw2) * 0.44;
                let bright = (-self.age_s * 2.8).exp();
                let fc = (hz * (2.5 + 5.2 * bright)).min(max_hz);
                let alpha = ((TAU * fc * dt) / (1.0 + TAU * fc * dt)) as f32;
                self.lp_state += alpha * (raw - self.lp_state);
                self.lp_state2 += alpha * (self.lp_state - self.lp_state2);
                self.lp_state2 * 1.18
            }
            _ => {
                let mod_env = (-self.age_s * 5.2).exp();
                let fm_idx = (1.35 * f64::from(self.velocity) + 0.30) * mod_env + 0.18;
                let fm = (p_rad + fm_idx * (2.0 * p_rad).sin()).sin() as f32;
                let bell = if hz * 7.0 < max_hz {
                    ((-self.age_s * 26.0).exp() as f32) * 0.16 * ((7.0 * p_rad).sin() as f32)
                } else if hz * 4.0 < max_hz {
                    ((-self.age_s * 22.0).exp() as f32) * 0.18 * ((4.0 * p_rad).sin() as f32)
                } else {
                    0.0
                };
                fm * 0.84 + bell
            }
        };
        wave * self.env * self.velocity
    }
}

#[derive(Clone, Copy)]
struct VocalVoice {
    active: bool,
    releasing: bool,
    live: bool,
    legato_hit: bool,
    note_idx: Option<usize>,
    pitch: u8,
    vowel: VocalVowel,
    velocity: f32,
    note_dur_s: f64,
    phase: f64,
    phase2: f64,
    phase3: f64,
    phase_sub: f64,
    vib_phase: f64,
    vib_drift: f32,
    jitter_lp: f32,
    shimmer_lp: f32,
    cur_hz: f64,
    scoop_st: f64,
    age_s: f64,
    release_age_s: f64,
    env: f32,
    release_start_env: f32,
    tilt_lp: f32,
    cur_f: [f64; 4],
    cur_bw: [f64; 4],
    r1: KlattResonator,
    r2: KlattResonator,
    r3: KlattResonator,
    r4: KlattResonator,
    nasal_res: KlattResonator,
    presence_f2: BandBiquad,
    presence_f3: BandBiquad,
    breath_bp: BandBiquad,
    burst_bp: BandBiquad,
    lip_prev: f32,
    rms_est: f32,
    ctrl_div: u8,
}

impl Default for VocalVoice {
    fn default() -> Self {
        Self {
            active: false,
            releasing: false,
            live: false,
            legato_hit: false,
            note_idx: None,
            pitch: 64,
            vowel: VocalVowel::A,
            velocity: 0.0,
            note_dur_s: 0.5,
            phase: 0.0,
            phase2: 0.31,
            phase3: 0.67,
            phase_sub: 0.0,
            vib_phase: 0.0,
            vib_drift: 0.0,
            jitter_lp: 0.0,
            shimmer_lp: 0.0,
            cur_hz: 329.6,
            scoop_st: 0.0,
            age_s: 0.0,
            release_age_s: 0.0,
            env: 0.0,
            release_start_env: 0.0,
            tilt_lp: 0.0,
            cur_f: [700.0, 1200.0, 2550.0, 3300.0],
            cur_bw: [85.0, 110.0, 155.0, 200.0],
            r1: KlattResonator::default(),
            r2: KlattResonator::default(),
            r3: KlattResonator::default(),
            r4: KlattResonator::default(),
            nasal_res: KlattResonator::default(),
            presence_f2: BandBiquad::default(),
            presence_f3: BandBiquad::default(),
            breath_bp: BandBiquad::default(),
            burst_bp: BandBiquad::default(),
            lip_prev: 0.0,
            rms_est: 0.09,
            ctrl_div: 0,
        }
    }
}

impl VocalVoice {
    fn tract_params(preset: BandPreset) -> (f64, f64, f64) {
        match preset {
            BandPreset::BrightVocal => (1.15, 0.90, 0.50),
            BandPreset::WarmVocal => (0.97, 0.94, 0.56),
            BandPreset::RobotVocal => (1.05, 0.68, 0.42),
            _ => (1.07, 1.00, 0.60),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn trigger(
        &mut self,
        note_idx: Option<usize>,
        pitch: u8,
        velocity: u8,
        vowel: VocalVowel,
        note_dur_s: f64,
        live: bool,
        legato: bool,
        fs: f64,
        shift_st: i32,
        preset: BandPreset,
    ) {
        let target_hz = pitch_to_hz(pitch, shift_st, fs * 0.40);
        let (scale, bw_mul, _) = Self::tract_params(preset);
        let art = vowel.articulation(scale);
        let warm_tract = self.active && legato;

        if !warm_tract {
            self.cur_hz = target_hz;
            self.scoop_st = if preset == BandPreset::RobotVocal {
                0.0
            } else {
                -0.36
            };
            self.phase = 0.0;
            self.phase2 = 0.31;
            self.phase3 = 0.67;
            self.phase_sub = 0.0;
            self.vib_phase = 0.0;
            self.tilt_lp = 0.0;
            self.lip_prev = 0.0;
            self.rms_est = 0.09;
            self.env = 0.0;
            for k in 0..4 {
                self.cur_f[k] = art.locus[k].0;
                self.cur_bw[k] = art.locus[k].1 * bw_mul;
            }
            self.r1.reset();
            self.r2.reset();
            self.r3.reset();
            self.r4.reset();
            self.nasal_res.reset();
            self.presence_f2.reset();
            self.presence_f3.reset();
            self.breath_bp.reset();
            self.burst_bp.reset();
        } else {
            self.scoop_st = if preset == BandPreset::RobotVocal {
                0.0
            } else {
                -0.10
            };
            self.env = self.env.clamp(0.32, 0.78);
        }

        self.active = true;
        self.releasing = false;
        self.live = live;
        self.legato_hit = warm_tract;
        self.note_idx = note_idx;
        self.pitch = pitch;
        self.vowel = vowel;
        self.velocity = (f32::from(velocity.max(20)) / 127.0).sqrt();
        self.note_dur_s = note_dur_s.clamp(0.12, 12.0);
        self.age_s = 0.0;
        self.release_age_s = 0.0;
        self.release_start_env = self.env;
        self.ctrl_div = 0;

        let nasal_hz = (262.0 * (0.85 + 0.15 * scale)).clamp(190.0, fs * 0.35);
        self.nasal_res.configure(fs, nasal_hz, 72.0);
        self.breath_bp
            .set_bandpass(fs, (2350.0 * scale).min(fs * 0.40), 1700.0);
        self.burst_bp
            .set_bandpass(fs, art.burst_hz.min(fs * 0.42), 950.0);
        self.sync_tract_filters(fs, target_hz);
    }

    fn begin_release(&mut self) {
        if !self.releasing {
            self.releasing = true;
            self.release_age_s = 0.0;
            self.release_start_env = self.env;
            self.note_idx = None;
        }
    }

    fn sync_tract_filters(&mut self, fs: f64, pitch_hz: f64) {
        let f1_floor = (pitch_hz * 1.045).min(fs * 0.34);
        let f1 = self.cur_f[0].max(f1_floor);
        let f2 = self.cur_f[1].max(f1 + 170.0);
        let f3 = self.cur_f[2].max(f2 + 240.0);
        let f4 = self.cur_f[3].max(f3 + 220.0);
        self.r1.configure(fs, f1, self.cur_bw[0]);
        self.r2.configure(fs, f2, self.cur_bw[1]);
        self.r3.configure(fs, f3, self.cur_bw[2]);
        self.r4.configure(fs, f4, self.cur_bw[3]);
        self.presence_f2
            .set_bandpass(fs, f2, (self.cur_bw[1] * 1.25).max(80.0));
        self.presence_f3
            .set_bandpass(fs, f3, (self.cur_bw[2] * 1.30).max(110.0));
    }

    fn step(&mut self, dt: f64, fs: f64, shift_st: i32, preset: BandPreset, prng: &mut u32) -> f32 {
        if !self.active {
            return 0.0;
        }
        let max_hz = fs * 0.435;
        let target_hz = pitch_to_hz(self.pitch, shift_st, max_hz * 0.85);
        let (scale, bw_mul, base_oq) = Self::tract_params(preset);
        let art = self.vowel.articulation(scale);

        let port_tau = if preset == BandPreset::RobotVocal {
            0.0045
        } else if self.legato_hit {
            0.028
        } else {
            0.014
        };
        let glide = 1.0 - (-dt / port_tau).exp();
        self.cur_hz += (target_hz - self.cur_hz) * glide;
        self.scoop_st *= (-dt / 0.032).exp();
        self.age_s += dt;

        let dt_f = dt as f32;
        if self.releasing {
            self.release_age_s += dt;
            let rel_s = 0.095_f64;
            let x = (self.release_age_s / rel_s).clamp(0.0, 1.0) as f32;
            self.env = self.release_start_env * (1.0 - x * x * (3.0 - 2.0 * x));
            if x >= 1.0 || self.env <= 1e-4 {
                self.active = false;
                self.releasing = false;
                self.env = 0.0;
                return 0.0;
            }
        } else {
            let atk = if preset == BandPreset::RobotVocal {
                0.007_f32
            } else if self.legato_hit {
                0.016_f32
            } else {
                0.026_f32
            };
            if self.age_s < f64::from(atk) {
                let x = (self.age_s as f32 / atk).clamp(0.0, 1.0);
                let target_e = x * x * (3.0 - 2.0 * x);
                self.env = self.env.max(target_e);
            } else {
                let swell =
                    0.90 + 0.10 * ((1.0 - (-(self.age_s - f64::from(atk)) * 5.0).exp()) as f32);
                self.env += (swell - self.env) * (dt_f * 26.0).min(1.0);
            }
        }

        let n_raw = next_noise(prng);
        self.jitter_lp += ((n_raw - self.jitter_lp) * (dt_f * 28.0)).clamp(-0.08, 0.08);
        self.shimmer_lp += ((n_raw - self.shimmer_lp) * (dt_f * 18.0)).clamp(-0.08, 0.08);
        self.vib_drift += ((n_raw - self.vib_drift) * (dt_f * 4.5)).clamp(-0.05, 0.05);

        let vib_st = if preset == BandPreset::RobotVocal {
            0.0
        } else {
            let base_rate = match preset {
                BandPreset::WarmVocal => 5.0,
                BandPreset::Choir => 5.15,
                _ => 5.45,
            };
            let vib_rate = base_rate + 0.45 * f64::from(self.vib_drift);
            self.vib_phase = (self.vib_phase + TAU * vib_rate * dt) % TAU;
            let ramp = ((self.age_s - 0.14) / 0.28).clamp(0.0, 1.0);
            let max_st = if preset == BandPreset::Choir {
                0.34
            } else {
                0.28
            };
            ramp * max_st * self.vib_phase.sin()
        };
        let jitter_st = if preset == BandPreset::RobotVocal {
            0.0
        } else {
            f64::from(self.jitter_lp) * 0.042
        };
        let pitch_mult = 2.0_f64.powf((self.scoop_st + vib_st + jitter_st) / 12.0);
        let hz = (self.cur_hz * pitch_mult).clamp(45.0, max_hz * 0.88);

        let coda_t = if self.note_dur_s > 0.22 {
            ((self.age_s - self.note_dur_s * 0.42) / (self.note_dur_s * 0.58)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let in_cons = self.age_s < art.onset_s;
        let fmt_tau = if in_cons {
            0.008
        } else {
            art.trans_tau_s.max(0.012)
        };
        let fmt_alpha = 1.0 - (-dt / fmt_tau).exp();
        for k in 0..4 {
            let (tf, tbw) = if in_cons {
                art.locus[k]
            } else {
                let nf = art.nucleus[k].0 + (art.coda[k].0 - art.nucleus[k].0) * coda_t;
                let nb = art.nucleus[k].1 + (art.coda[k].1 - art.nucleus[k].1) * coda_t;
                (nf, nb)
            };
            self.cur_f[k] += (tf - self.cur_f[k]) * fmt_alpha;
            self.cur_bw[k] += (tbw * bw_mul - self.cur_bw[k]) * fmt_alpha;
        }
        if self.ctrl_div == 0 {
            self.sync_tract_filters(fs, hz);
        }
        self.ctrl_div = (self.ctrl_div + 1) & 7;

        let effort = f64::from(self.velocity).clamp(0.25, 1.0);
        let oq = (base_oq - 0.08 * (effort - 0.5)).clamp(0.38, 0.70);
        let dt_norm = (hz * dt).clamp(1e-5, 0.44);
        self.phase = (self.phase + dt_norm).fract();
        let (g1, open_win) = lf_glottal_deriv(self.phase, dt_norm, oq);

        let glottal_mix = match preset {
            BandPreset::Choir => {
                let v2 = 0.9958 + 0.0022 * (self.vib_phase + 2.1).sin();
                let v3 = 1.0044 + 0.0022 * (self.vib_phase + 4.2).sin();
                let dt2 = (hz * v2 * dt).clamp(1e-5, 0.44);
                let dt3 = (hz * v3 * dt).clamp(1e-5, 0.44);
                self.phase2 = (self.phase2 + dt2).fract();
                self.phase3 = (self.phase3 + dt3).fract();
                let (g2, _) = lf_glottal_deriv(self.phase2, dt2, (oq + 0.04).min(0.72));
                let (g3, _) = lf_glottal_deriv(self.phase3, dt3, (oq - 0.03).max(0.40));
                let mut sub = 0.0_f32;
                if hz > 240.0 {
                    let dts = (0.5 * hz * dt).clamp(1e-5, 0.44);
                    self.phase_sub = (self.phase_sub + dts).fract();
                    let (gs, _) = lf_glottal_deriv(self.phase_sub, dts, 0.56);
                    sub = gs * 0.22;
                }
                g1 * 0.46 + g2 * 0.34 + g3 * 0.34 + sub
            }
            BandPreset::RobotVocal => {
                let dts = (0.5 * hz * dt).clamp(1e-5, 0.44);
                self.phase_sub = (self.phase_sub + dts).fract();
                let saw_sub = poly_blep_saw(self.phase_sub, dts);
                g1 * 0.78 + saw_sub * 0.30
            }
            BandPreset::WarmVocal => {
                let dt2 = (hz * 1.0022 * dt).clamp(1e-5, 0.44);
                self.phase2 = (self.phase2 + dt2).fract();
                let (g2, _) = lf_glottal_deriv(self.phase2, dt2, oq + 0.03);
                let chest = (TAU * self.phase).sin() as f32 * 0.16;
                g1 * 0.84 + g2 * 0.16 + chest
            }
            _ => {
                let dt2 = (hz * 1.0026 * dt).clamp(1e-5, 0.44);
                self.phase2 = (self.phase2 + dt2).fract();
                let (g2, _) = lf_glottal_deriv(self.phase2, dt2, oq + 0.02);
                g1 * 0.86 + g2 * 0.16
            }
        };

        let tilt_fc = (hz * (4.8 + 7.5 * effort)).clamp(2100.0, max_hz);
        let tilt_a = ((TAU * tilt_fc * dt) / (1.0 + TAU * tilt_fc * dt)) as f32;
        self.tilt_lp += tilt_a * (glottal_mix - self.tilt_lp);

        let asp_noise = self.breath_bp.process(n_raw);
        let asp_level = if preset == BandPreset::RobotVocal {
            0.015
        } else if preset == BandPreset::Choir {
            0.065
        } else {
            0.042
        };
        let onset_breath = (-self.age_s * 34.0).exp() as f32 * 0.08;
        let glottal_src = self.tilt_lp + asp_noise * open_win * (asp_level + onset_breath);

        let cons_prog = if self.age_s <= art.onset_s {
            0.0_f32
        } else {
            (((self.age_s - art.onset_s) / 0.024).clamp(0.0, 1.0)) as f32
        };
        let oral_artic = art.cons_oral_gain + (1.0 - art.cons_oral_gain) * cons_prog;
        let nasal_artic = art.nasal_onset + (art.nasal_sustain - art.nasal_onset) * cons_prog;

        let burst_dt = (self.age_s - art.onset_s * 0.85).abs();
        let burst_env = if art.burst_gain > 0.01 && burst_dt < 0.016 {
            let w = 1.0 - (burst_dt / 0.016) as f32;
            w * w * art.burst_gain
        } else {
            0.0
        };
        let burst_sig = if burst_env > 1e-4 {
            self.burst_bp.process(n_raw) * burst_env
        } else {
            0.0
        };

        let c1 = self.r1.process(glottal_src);
        let c2 = self.r2.process(c1);
        let c3 = self.r3.process(c2);
        let c4 = self.r4.process(c3);
        let lip = c4 - 0.70 * self.lip_prev;
        self.lip_prev = c4;

        let hi_pres = self.presence_f2.process(glottal_src) * 0.95
            + self.presence_f3.process(glottal_src) * 1.15;
        let nasal = self.nasal_res.process(self.tilt_lp) * nasal_artic;

        let raw_voice = lip * oral_artic * 0.24 + hi_pres * oral_artic * 0.34 + nasal * 0.28;

        let sq = raw_voice * raw_voice;
        let rms_a = if sq > self.rms_est {
            (dt_f * 135.0).min(0.25)
        } else {
            (dt_f * 18.0).min(0.05)
        };
        self.rms_est += (sq - self.rms_est) * rms_a;
        let level_gain = (0.36 / (self.rms_est.sqrt() + 0.08)).clamp(0.32, 2.75);

        let shimmer = if preset == BandPreset::RobotVocal {
            1.0
        } else {
            1.0 + self.shimmer_lp * 0.22 + (0.025 * self.vib_phase.sin() as f32)
        };
        let leveled = raw_voice * level_gain + burst_sig * 0.65;
        let shaped = if preset == BandPreset::RobotVocal {
            (leveled * 1.32).tanh() * 0.94
        } else {
            (leveled * 1.12).tanh()
        };
        shaped * self.env * self.velocity * shimmer
    }
}

pub struct BandSynth {
    sample_rate_hz: u32,
    project: BandProject,
    playing: bool,
    paused: bool,
    loop_enabled: bool,
    position_s: f64,
    rate: f64,
    transpose: i32,
    active_hz: f64,
    last_drum_beat: f64,
    prng: u32,
    drums: BandDrumEngine,
    bass: [BassVoice; 3],
    guitar: [GuitarVoice; 6],
    keys: [KeysVoice; 8],
    vocal: [VocalVoice; 4],
    guitar_cab_hp: BandBiquad,
    guitar_cab_lp: BandBiquad,
    keys_hp: BandBiquad,
    motor_low_hp: BandBiquad,
    accomp_mid_l: BandBiquad,
    accomp_mid_r: BandBiquad,
    vocal_env: f32,
    bus_lim_env: f32,
    tail_samples: usize,
    tone_l: ToneProcessor,
    tone_r: ToneProcessor,
    recent_pcm: VecDeque<f32>,
    spectrum: [u8; SPECTRUM_BANDS],
}

impl Default for BandSynth {
    fn default() -> Self {
        Self::new(SOUND_PCM_SAMPLE_RATE_HZ)
    }
}

impl BandSynth {
    pub fn new(sample_rate_hz: u32) -> Self {
        let rate = sample_rate_hz.max(8000);
        let fs = f64::from(rate);
        let mut guitar_cab_hp = BandBiquad::default();
        guitar_cab_hp.set_highpass(fs, 245.0, 0.707);
        let mut guitar_cab_lp = BandBiquad::default();
        guitar_cab_lp.set_lowpass(fs, 3150.0_f64.min(fs * 0.41), 0.78);
        let mut keys_hp = BandBiquad::default();
        keys_hp.set_highpass(fs, 200.0, 0.707);
        let mut motor_low_hp = BandBiquad::default();
        motor_low_hp.set_highpass(fs, 88.0, 0.72);
        let mut accomp_mid_l = BandBiquad::default();
        accomp_mid_l.set_bandpass(fs, 1450.0_f64.min(fs * 0.36), 1550.0);
        let mut accomp_mid_r = BandBiquad::default();
        accomp_mid_r.set_bandpass(fs, 1450.0_f64.min(fs * 0.36), 1550.0);
        Self {
            sample_rate_hz: rate,
            project: BandProject::default(),
            playing: false,
            paused: false,
            loop_enabled: true,
            position_s: 0.0,
            rate: 1.0,
            transpose: 0,
            active_hz: 0.0,
            last_drum_beat: -1.0,
            prng: 0x51a7_9b3d,
            drums: BandDrumEngine::default(),
            bass: [BassVoice::default(); 3],
            guitar: std::array::from_fn(|_| GuitarVoice::default()),
            keys: [KeysVoice::default(); 8],
            vocal: [VocalVoice::default(); 4],
            guitar_cab_hp,
            guitar_cab_lp,
            keys_hp,
            motor_low_hp,
            accomp_mid_l,
            accomp_mid_r,
            vocal_env: 0.0,
            bus_lim_env: 0.0,
            tail_samples: 0,
            tone_l: ToneProcessor::new(rate),
            tone_r: ToneProcessor::new(rate),
            recent_pcm: VecDeque::with_capacity(SPECTRUM_FFT_SIZE),
            spectrum: [0u8; SPECTRUM_BANDS],
        }
    }

    pub fn set_project(&mut self, project: BandProject) {
        let dur = project.duration_s();
        self.project = project;
        if self.position_s > dur {
            self.position_s = 0.0;
            self.last_drum_beat = -1.0;
        }
    }

    pub fn set_live_bpm(&mut self, bpm: f64) {
        let next_bpm = bpm.clamp(super::band::BAND_MIN_BPM, super::band::BAND_MAX_BPM);
        let cur_beat = self.project.s_to_beat(self.position_s);
        self.project.bpm = next_bpm;
        let dur = self.project.duration_s();
        self.position_s = self.project.beat_to_s(cur_beat).clamp(0.0, dur);
    }

    pub fn set_live_track_volume(&mut self, role: BandRole, volume: f64) {
        self.project.track_mut(role).volume = volume.clamp(0.0, 1.5);
    }

    pub fn project(&self) -> &BandProject {
        &self.project
    }

    pub fn set_tone(&mut self, settings: ToneSettings) {
        self.tone_l.update(settings);
        self.tone_r.update(settings);
    }

    pub fn set_acoustic_comp(&mut self, filter: Option<&AcousticCompFilter>) {
        self.tone_l.set_acoustic_comp(filter);
        self.tone_r.set_acoustic_comp(filter);
    }

    pub fn set_playback_params(&mut self, rate: f64, transpose: i32, loop_enabled: bool) {
        self.rate = rate.clamp(0.25, 4.0);
        self.transpose = transpose.clamp(-24, 24);
        self.loop_enabled = loop_enabled;
    }

    pub fn start_or_resume(&mut self) {
        let dur = self.project.duration_s();
        if !self.playing || self.position_s >= dur - 0.02 {
            self.position_s = 0.0;
            self.last_drum_beat = -1.0;
            self.release_song_voices();
        }
        self.playing = true;
        self.paused = false;
        self.tail_samples = self.desired_tail_samples();
    }

    fn clear_song_voices(&mut self) {
        for v in &mut self.bass {
            if !v.live {
                v.active = false;
                v.note_idx = None;
            }
        }
        for v in &mut self.guitar {
            if !v.live {
                v.active = false;
                v.note_idx = None;
            }
        }
        for v in &mut self.keys {
            if !v.live {
                v.active = false;
                v.note_idx = None;
            }
        }
        for v in &mut self.vocal {
            if !v.live {
                v.active = false;
                v.note_idx = None;
            }
        }
        self.drums.reset();
        self.motor_low_hp.reset();
        self.accomp_mid_l.reset();
        self.accomp_mid_r.reset();
        self.vocal_env = 0.0;
        self.bus_lim_env = 0.0;
        self.tail_samples = 0;
        self.spectrum = [0; SPECTRUM_BANDS];
        self.recent_pcm.clear();
    }

    pub fn pause(&mut self) {
        if self.playing && !self.paused {
            self.paused = true;
            self.clear_song_voices();
            self.active_hz = 0.0;
        }
    }

    pub fn stop(&mut self) {
        self.playing = false;
        self.paused = false;
        self.position_s = 0.0;
        self.last_drum_beat = -1.0;
        self.active_hz = 0.0;
        for v in &mut self.bass {
            v.active = false;
            v.note_idx = None;
        }
        for v in &mut self.guitar {
            v.active = false;
            v.note_idx = None;
        }
        for v in &mut self.keys {
            v.active = false;
            v.note_idx = None;
        }
        for v in &mut self.vocal {
            v.active = false;
            v.note_idx = None;
        }
        self.drums.reset();
        self.motor_low_hp.reset();
        self.accomp_mid_l.reset();
        self.accomp_mid_r.reset();
        self.vocal_env = 0.0;
        self.bus_lim_env = 0.0;
        self.tail_samples = 0;
        self.spectrum = [0; SPECTRUM_BANDS];
        self.recent_pcm.clear();
        self.tone_l.reset();
        self.tone_r.reset();
    }

    pub fn seek(&mut self, pos_s: f64) {
        let dur = self.project.duration_s();
        self.position_s = pos_s.clamp(0.0, dur);
        self.last_drum_beat = if self.position_s <= 1e-6 {
            -1.0
        } else {
            self.project.s_to_beat(self.position_s)
        };
        self.release_song_voices();
    }

    pub fn position_s(&self) -> f64 {
        self.position_s
    }

    pub fn playing(&self) -> bool {
        self.playing
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    pub fn active_hz(&self) -> f64 {
        self.active_hz
    }

    pub fn spectrum_bands(&self) -> [u8; SPECTRUM_BANDS] {
        self.spectrum
    }

    pub fn has_live_voices(&self) -> bool {
        self.drums.is_active()
            || self.bass.iter().any(|v| v.active)
            || self.guitar.iter().any(|v| v.active)
            || self.keys.iter().any(|v| v.active)
            || self.vocal.iter().any(|v| v.active)
            || self.tail_samples > 0
    }

    pub fn is_active(&self) -> bool {
        (self.playing && !self.paused) || self.has_live_voices()
    }

    fn desired_tail_samples(&self) -> usize {
        let s = self.tone_l.settings();
        if s.has(SoundEffect::Echo) {
            (self.sample_rate_hz as usize) * 3 / 2
        } else if s.has(SoundEffect::Reverb) {
            (self.sample_rate_hz as usize) * 7 / 10
        } else {
            (self.sample_rate_hz as usize) / 10
        }
    }

    fn release_song_voices(&mut self) {
        for v in &mut self.bass {
            if v.active && !v.live {
                v.releasing = true;
                v.note_idx = None;
            }
        }
        for v in &mut self.guitar {
            if v.active && !v.live {
                v.releasing = true;
                v.note_idx = None;
            }
        }
        for v in &mut self.keys {
            if v.active && !v.live {
                v.releasing = true;
                v.note_idx = None;
            }
        }
        for v in &mut self.vocal {
            if v.active && !v.live {
                v.begin_release();
            }
        }
    }

    pub fn live_drum(&mut self, kind: DrumKind, velocity: u8) {
        let preset = self.project.track(BandRole::Drums).preset;
        self.drums.trigger(kind, velocity, preset);
        self.tail_samples = self.desired_tail_samples();
    }

    pub fn live_note_on(&mut self, role: BandRole, pitch: u8, velocity: u8, vowel: VocalVowel) {
        self.tail_samples = self.desired_tail_samples();
        let fs = f64::from(self.sample_rate_hz);
        let shift = i32::from(self.project.track(role).octave_shift) * 12 + self.transpose;
        let preset = self.project.track(role).preset;
        match role {
            BandRole::Drums => {
                let kind = DrumKind::from_gm_key(pitch).unwrap_or_else(|| match pitch % 8 {
                    0 => DrumKind::Kick,
                    1 => DrumKind::Snare,
                    2 => DrumKind::Clap,
                    3 => DrumKind::ClosedHat,
                    4 => DrumKind::OpenHat,
                    5 => DrumKind::LowTom,
                    6 => DrumKind::HighTom,
                    _ => DrumKind::Rimshot,
                });
                self.drums.trigger(kind, velocity, preset);
            }
            BandRole::Bass => {
                for v in &mut self.bass {
                    if v.active && v.live {
                        v.releasing = true;
                    }
                }
                let slot = self.bass.iter().position(|v| !v.active).unwrap_or(0);
                self.bass[slot].trigger(None, pitch, velocity, true);
            }
            BandRole::Guitar => {
                let slot = self
                    .guitar
                    .iter()
                    .position(|v| !v.active || (v.live && v.pitch == pitch))
                    .unwrap_or(0);
                self.guitar[slot].trigger(
                    None,
                    pitch,
                    velocity,
                    true,
                    fs,
                    shift,
                    preset,
                    0,
                    &mut self.prng,
                );
            }
            BandRole::Keys => {
                let slot = self
                    .keys
                    .iter()
                    .position(|v| !v.active || (v.live && v.pitch == pitch))
                    .unwrap_or(0);
                self.keys[slot].trigger(None, pitch, velocity, true);
            }
            BandRole::Vocal => {
                let legato_slot = self
                    .vocal
                    .iter()
                    .position(|v| v.active && v.live && v.releasing && v.release_age_s < 0.08);
                let (slot, legato) = if let Some(s) = legato_slot {
                    (s, true)
                } else {
                    let s = self
                        .vocal
                        .iter()
                        .position(|v| !v.active || (v.live && v.pitch == pitch))
                        .unwrap_or(0);
                    (s, false)
                };
                self.vocal[slot].trigger(
                    None, pitch, velocity, vowel, 0.55, true, legato, fs, shift, preset,
                );
            }
        }
    }

    pub fn live_note_off(&mut self, role: BandRole, pitch: u8) {
        match role {
            BandRole::Drums => {}
            BandRole::Bass => {
                for v in &mut self.bass {
                    if v.active && v.live && v.pitch == pitch {
                        v.releasing = true;
                    }
                }
            }
            BandRole::Guitar => {
                for v in &mut self.guitar {
                    if v.active && v.live && v.pitch == pitch {
                        v.releasing = true;
                    }
                }
            }
            BandRole::Keys => {
                for v in &mut self.keys {
                    if v.active && v.live && v.pitch == pitch {
                        v.releasing = true;
                    }
                }
            }
            BandRole::Vocal => {
                for v in &mut self.vocal {
                    if v.active && v.live && v.pitch == pitch {
                        v.begin_release();
                    }
                }
            }
        }
    }

    pub fn live_all_off(&mut self) {
        for v in &mut self.bass {
            if v.live {
                v.releasing = true;
            }
        }
        for v in &mut self.guitar {
            if v.live {
                v.releasing = true;
            }
        }
        for v in &mut self.keys {
            if v.live {
                v.releasing = true;
            }
        }
        for v in &mut self.vocal {
            if v.live {
                v.begin_release();
            }
        }
    }

    pub fn reset(&mut self) {
        self.stop();
        self.live_all_off();
        for v in &mut self.bass {
            v.active = false;
        }
        for v in &mut self.guitar {
            v.active = false;
        }
        for v in &mut self.keys {
            v.active = false;
        }
        for v in &mut self.vocal {
            v.active = false;
        }
        self.guitar_cab_hp.reset();
        self.guitar_cab_lp.reset();
        self.keys_hp.reset();
        self.motor_low_hp.reset();
        self.accomp_mid_l.reset();
        self.accomp_mid_r.reset();
        self.vocal_env = 0.0;
        self.bus_lim_env = 0.0;
        self.tail_samples = 0;
        self.recent_pcm.clear();
        self.spectrum = [0u8; SPECTRUM_BANDS];
    }

    fn sync_song_events(&mut self, track_mask: u8) {
        if !self.playing || self.paused {
            return;
        }
        let cur_beat = self.project.s_to_beat(self.position_s);
        let eff_mask = self.project.effective_track_mask() & track_mask;
        let fs = f64::from(self.sample_rate_hz);

        if (eff_mask & BandRole::Drums.bit()) != 0 {
            let preset = self.project.track(BandRole::Drums).preset;
            let hits = &self.project.track(BandRole::Drums).drum_hits;
            let inclusive = self.last_drum_beat < 0.0;
            let lo = if inclusive { 0.0 } else { self.last_drum_beat };
            if cur_beat >= lo {
                let start = hits.partition_point(|h| {
                    if inclusive {
                        h.start_beat < lo
                    } else {
                        h.start_beat <= lo
                    }
                });
                for hit in &hits[start..] {
                    if hit.start_beat > cur_beat {
                        break;
                    }
                    self.drums.trigger(hit.kind, hit.velocity, preset);
                }
                self.last_drum_beat = cur_beat;
            }
        } else {
            self.last_drum_beat = cur_beat;
        }

        let bass_audible = (eff_mask & BandRole::Bass.bit()) != 0;
        {
            let notes = &self.project.track(BandRole::Bass).notes;
            for v in &mut self.bass {
                if v.active && !v.live {
                    let keep = bass_audible
                        && v.note_idx.is_some_and(|i| {
                            notes.get(i).is_some_and(|n| {
                                cur_beat >= n.start_beat
                                    && cur_beat < n.start_beat + n.duration_beat
                            })
                        });
                    if !keep {
                        v.releasing = true;
                        v.note_idx = None;
                    }
                }
            }
            if bass_audible {
                for (idx, n) in notes.iter().enumerate() {
                    if n.start_beat > cur_beat {
                        break;
                    }
                    if cur_beat >= n.start_beat + n.duration_beat {
                        continue;
                    }
                    if self
                        .bass
                        .iter()
                        .any(|v| v.active && v.note_idx == Some(idx))
                    {
                        continue;
                    }
                    for v in &mut self.bass {
                        if v.active && !v.live {
                            v.releasing = true;
                        }
                    }
                    let slot = self
                        .bass
                        .iter()
                        .position(|v| !v.active)
                        .or_else(|| self.bass.iter().position(|v| v.releasing))
                        .unwrap_or(0);
                    self.bass[slot].trigger(Some(idx), n.pitch, n.velocity, false);
                }
            }
        }

        let guitar_audible = (eff_mask & BandRole::Guitar.bit()) != 0;
        {
            let preset = self.project.track(BandRole::Guitar).preset;
            let shift =
                i32::from(self.project.track(BandRole::Guitar).octave_shift) * 12 + self.transpose;
            let notes = &self.project.track(BandRole::Guitar).notes;
            for v in &mut self.guitar {
                if v.active && !v.live {
                    let keep = guitar_audible
                        && v.note_idx.is_some_and(|i| {
                            notes.get(i).is_some_and(|n| {
                                cur_beat >= n.start_beat
                                    && cur_beat < n.start_beat + n.duration_beat
                            })
                        });
                    if !keep {
                        v.releasing = true;
                        v.note_idx = None;
                    }
                }
            }
            if guitar_audible {
                let mut strum_idx = 0usize;
                for (idx, n) in notes.iter().enumerate() {
                    if n.start_beat > cur_beat {
                        break;
                    }
                    if cur_beat >= n.start_beat + n.duration_beat {
                        continue;
                    }
                    if self
                        .guitar
                        .iter()
                        .any(|v| v.active && v.note_idx == Some(idx))
                    {
                        continue;
                    }
                    let slot = self
                        .guitar
                        .iter()
                        .position(|v| !v.active)
                        .or_else(|| self.guitar.iter().position(|v| v.releasing))
                        .unwrap_or(0);
                    let stagger = (strum_idx * ((fs * 0.009) as usize)).min((fs * 0.036) as usize);
                    strum_idx += 1;
                    self.guitar[slot].trigger(
                        Some(idx),
                        n.pitch,
                        n.velocity,
                        false,
                        fs,
                        shift,
                        preset,
                        stagger,
                        &mut self.prng,
                    );
                }
            }
        }

        let keys_audible = (eff_mask & BandRole::Keys.bit()) != 0;
        {
            let notes = &self.project.track(BandRole::Keys).notes;
            for v in &mut self.keys {
                if v.active && !v.live {
                    let keep = keys_audible
                        && v.note_idx.is_some_and(|i| {
                            notes.get(i).is_some_and(|n| {
                                cur_beat >= n.start_beat
                                    && cur_beat < n.start_beat + n.duration_beat
                            })
                        });
                    if !keep {
                        v.releasing = true;
                        v.note_idx = None;
                    }
                }
            }
            if keys_audible {
                for (idx, n) in notes.iter().enumerate() {
                    if n.start_beat > cur_beat {
                        break;
                    }
                    if cur_beat >= n.start_beat + n.duration_beat {
                        continue;
                    }
                    if self
                        .keys
                        .iter()
                        .any(|v| v.active && v.note_idx == Some(idx))
                    {
                        continue;
                    }
                    let slot = self
                        .keys
                        .iter()
                        .position(|v| !v.active)
                        .or_else(|| self.keys.iter().position(|v| v.releasing))
                        .unwrap_or(0);
                    self.keys[slot].trigger(Some(idx), n.pitch, n.velocity, false);
                }
            }
        }

        let vocal_audible = (eff_mask & BandRole::Vocal.bit()) != 0;
        {
            let preset = self.project.track(BandRole::Vocal).preset;
            let shift =
                i32::from(self.project.track(BandRole::Vocal).octave_shift) * 12 + self.transpose;
            let sec_per_beat = 60.0
                / (self
                    .project
                    .bpm
                    .clamp(super::band::BAND_MIN_BPM, super::band::BAND_MAX_BPM)
                    * self.rate.max(0.25));
            let notes = &self.project.track(BandRole::Vocal).notes;
            for v in &mut self.vocal {
                if v.active && !v.live && !v.releasing {
                    let keep = vocal_audible
                        && v.note_idx.is_some_and(|i| {
                            notes.get(i).is_some_and(|n| {
                                cur_beat >= n.start_beat
                                    && cur_beat < n.start_beat + n.duration_beat
                            })
                        });
                    if !keep {
                        v.begin_release();
                    }
                }
            }
            if vocal_audible {
                for (idx, n) in notes.iter().enumerate() {
                    if n.start_beat > cur_beat {
                        break;
                    }
                    if cur_beat >= n.start_beat + n.duration_beat {
                        continue;
                    }
                    if self
                        .vocal
                        .iter()
                        .any(|v| v.active && v.note_idx == Some(idx))
                    {
                        continue;
                    }
                    let warm_slot = self
                        .vocal
                        .iter()
                        .enumerate()
                        .filter(|(_, v)| {
                            v.active && !v.live && v.releasing && v.release_age_s < 0.14
                        })
                        .min_by(|(_, a), (_, b)| a.release_age_s.total_cmp(&b.release_age_s))
                        .map(|(i, v)| (i, v.release_age_s < 0.065));
                    let (slot, legato) = if let Some((s, leg)) = warm_slot {
                        (s, leg)
                    } else {
                        let s = self
                            .vocal
                            .iter()
                            .position(|v| !v.active)
                            .or_else(|| self.vocal.iter().position(|v| v.releasing))
                            .unwrap_or(0);
                        (s, false)
                    };
                    let dur_s = n.duration_beat * sec_per_beat;
                    self.vocal[slot].trigger(
                        Some(idx),
                        n.pitch,
                        n.velocity,
                        n.vowel,
                        dur_s,
                        false,
                        legato,
                        fs,
                        shift,
                        preset,
                    );
                }
            }
        }
    }

    fn step_sample(&mut self, track_mask: u8, stereo: bool) -> (f32, f32) {
        let fs = f64::from(self.sample_rate_hz);
        let dt = 1.0 / fs;
        let max_hz = fs * 0.44;
        let eff_mask = self.project.effective_track_mask() & track_mask;
        let stem_count = eff_mask.count_ones();
        let stem_makeup = match stem_count {
            0 | 1 => 1.28_f32,
            2 => 1.14,
            3 => 1.05,
            _ => 0.96,
        };

        let drum_vol = if (eff_mask & BandRole::Drums.bit()) != 0 || self.drums.is_active() {
            self.project.track(BandRole::Drums).volume.clamp(0.0, 1.5) as f32
        } else {
            0.0
        };
        let (drum_raw, kick_duck) = self.drums.step(dt, max_hz);
        let drum_sig = drum_raw * drum_vol * 0.62;

        let bass_preset = self.project.track(BandRole::Bass).preset;
        let bass_shift =
            i32::from(self.project.track(BandRole::Bass).octave_shift) * 12 + self.transpose;
        let bass_vol = self.project.track(BandRole::Bass).volume.clamp(0.0, 1.5) as f32;
        let mut bass_raw = 0.0_f32;
        for v in &mut self.bass {
            bass_raw += v.step(dt, fs, bass_shift, bass_preset);
        }
        let bass_sig = bass_raw * bass_vol * 0.46 * kick_duck;

        let guitar_preset = self.project.track(BandRole::Guitar).preset;
        let guitar_shift =
            i32::from(self.project.track(BandRole::Guitar).octave_shift) * 12 + self.transpose;
        let guitar_vol = self.project.track(BandRole::Guitar).volume.clamp(0.0, 1.5) as f32;
        let mut guitar_raw = 0.0_f32;
        for v in &mut self.guitar {
            guitar_raw += v.step(dt, fs, guitar_shift);
        }
        let guitar_shaped = match guitar_preset {
            BandPreset::ElectricDrive | BandPreset::PowerChord => {
                let driven = (guitar_raw * 2.4 + 0.14 * guitar_raw * guitar_raw).tanh();
                let bp = self
                    .guitar_cab_lp
                    .process(self.guitar_cab_hp.process(driven));
                bp * 0.56
            }
            _ => self.guitar_cab_hp.process(guitar_raw) * 0.66,
        };

        let keys_preset = self.project.track(BandRole::Keys).preset;
        let keys_shift =
            i32::from(self.project.track(BandRole::Keys).octave_shift) * 12 + self.transpose;
        let keys_vol = self.project.track(BandRole::Keys).volume.clamp(0.0, 1.5) as f32;
        let mut keys_raw = 0.0_f32;
        for v in &mut self.keys {
            keys_raw += v.step(dt, fs, keys_shift, keys_preset);
        }
        let keys_shaped = self.keys_hp.process(keys_raw) * 0.38;

        let vocal_preset = self.project.track(BandRole::Vocal).preset;
        let vocal_shift =
            i32::from(self.project.track(BandRole::Vocal).octave_shift) * 12 + self.transpose;
        let vocal_vol = self.project.track(BandRole::Vocal).volume.clamp(0.0, 1.5) as f32;
        let mut vocal_raw = 0.0_f32;
        for v in &mut self.vocal {
            vocal_raw += v.step(dt, fs, vocal_shift, vocal_preset, &mut self.prng);
        }
        if self.playing
            && !self.paused
            && (eff_mask & BandRole::Vocal.bit()) != 0
            && let Some(clip) = &self.project.vocal_clip
            && !clip.ulaw_samples.is_empty()
        {
            let rel_s = self.position_s - clip.offset_s;
            if rel_s >= 0.0 && rel_s < clip.duration_s {
                let fidx = rel_s * f64::from(clip.sample_rate_hz.max(8000));
                let i0 = (fidx.floor() as usize).min(clip.ulaw_samples.len() - 1);
                let i1 = (i0 + 1).min(clip.ulaw_samples.len() - 1);
                let frac = (fidx - fidx.floor()) as f32;
                let s0 = ulaw_decode(clip.ulaw_samples[i0]);
                let s1 = ulaw_decode(clip.ulaw_samples[i1]);
                vocal_raw += (s0 + (s1 - s0) * frac) * (clip.gain as f32) * 0.92;
            }
        }
        let vocal_sig = vocal_raw * vocal_vol * 0.72;

        let v_abs = vocal_sig.abs();
        let v_coeff = if v_abs > self.vocal_env {
            0.025
        } else {
            0.0018
        };
        self.vocal_env += (v_abs - self.vocal_env) * v_coeff;
        let vocal_broad_duck = (1.0 - (self.vocal_env * 0.42).min(0.24)).clamp(0.76, 1.0);
        let vocal_mid_carve = (self.vocal_env * 1.15).clamp(0.0, 0.56);
        let keys_duck = 0.68 + 0.32 * kick_duck;

        let guitar_sig = guitar_shaped * guitar_vol * vocal_broad_duck;
        let keys_sig = keys_shaped * keys_vol * keys_duck * vocal_broad_duck;

        if stereo {
            let acc_l = guitar_sig * 0.80 + keys_sig * 0.54;
            let acc_r = guitar_sig * 0.54 + keys_sig * 0.80;
            let carved_l = acc_l - vocal_mid_carve * self.accomp_mid_l.process(acc_l);
            let carved_r = acc_r - vocal_mid_carve * self.accomp_mid_r.process(acc_r);
            let l = (drum_sig + bass_sig + carved_l + vocal_sig) * stem_makeup;
            let r = (drum_sig + bass_sig + carved_r + vocal_sig) * stem_makeup;
            let peak = l.abs().max(r.abs());
            let lim_c = if peak > self.bus_lim_env {
                0.06
            } else {
                0.0012
            };
            self.bus_lim_env += (peak - self.bus_lim_env) * lim_c;
            let lim_g = if self.bus_lim_env > 0.78 {
                0.78 / self.bus_lim_env
            } else {
                1.0
            };
            let out_l = self.tone_l.process_sample(soft_ceiling(l * lim_g));
            let out_r = self.tone_r.process_sample(soft_ceiling(r * lim_g));
            (soft_ceiling(out_l), soft_ceiling(out_r))
        } else {
            let low_raw = drum_sig + bass_sig;
            let low_motor = if stem_count > 1 {
                let harmonic_bite = (low_raw * 1.35).tanh() - low_raw;
                self.motor_low_hp.process(low_raw + harmonic_bite * 0.45) * 0.88
            } else {
                let harmonic_bite = (low_raw * 1.30).tanh() - low_raw;
                low_raw * 0.92 + harmonic_bite * 0.40
            };
            let accomp = (guitar_sig + keys_sig) * 0.68;
            let carved_accomp = accomp - vocal_mid_carve * self.accomp_mid_l.process(accomp);
            let mono = (low_motor + carved_accomp + vocal_sig * 1.06) * stem_makeup;
            let peak = mono.abs();
            let lim_c = if peak > self.bus_lim_env {
                0.07
            } else {
                0.0014
            };
            self.bus_lim_env += (peak - self.bus_lim_env) * lim_c;
            let lim_g = if self.bus_lim_env > 0.76 {
                0.76 / self.bus_lim_env
            } else {
                1.0
            };
            let shaped = self.tone_l.process_sample(soft_ceiling(mono * lim_g));
            let out = soft_ceiling(shaped * 1.12);
            (out, out)
        }
    }

    fn advance_cursor(&mut self, dt_song: f64) {
        if !self.playing || self.paused {
            return;
        }
        let dur = self.project.duration_s();
        self.position_s += dt_song;
        if self.position_s >= dur {
            if self.loop_enabled {
                self.position_s %= dur;
                self.last_drum_beat = -1.0;
                self.release_song_voices();
            } else {
                self.position_s = dur;
                self.playing = false;
                self.paused = false;
                self.release_song_voices();
            }
        }
    }

    fn update_active_hz(&mut self) {
        let max_hz = f64::from(self.sample_rate_hz) * 0.44;
        let mut top = 0.0_f64;
        for (role, active_p) in [
            (
                BandRole::Vocal,
                self.vocal
                    .iter()
                    .filter(|v| v.active && !v.releasing)
                    .map(|v| v.pitch)
                    .max(),
            ),
            (
                BandRole::Guitar,
                self.guitar
                    .iter()
                    .filter(|v| v.active && !v.releasing)
                    .map(|v| v.pitch)
                    .max(),
            ),
            (
                BandRole::Keys,
                self.keys
                    .iter()
                    .filter(|v| v.active && !v.releasing)
                    .map(|v| v.pitch)
                    .max(),
            ),
            (
                BandRole::Bass,
                self.bass
                    .iter()
                    .filter(|v| v.active && !v.releasing)
                    .map(|v| v.pitch)
                    .max(),
            ),
        ] {
            if let Some(p) = active_p {
                let shift = i32::from(self.project.track(role).octave_shift) * 12 + self.transpose;
                top = pitch_to_hz(p, shift, max_hz);
                break;
            }
        }
        self.active_hz = top;
    }

    pub fn render_ulaw(&mut self, count: usize, track_mask: u8, out_ulaw: &mut Vec<u8>) {
        if count == 0 || !self.is_active() {
            return;
        }
        let dt_song = self.rate / f64::from(self.sample_rate_hz);
        out_ulaw.reserve(count);
        for i in 0..count {
            if i % 32 == 0 {
                self.sync_song_events(track_mask);
            }
            let (out, _) = self.step_sample(track_mask, false);
            out_ulaw.push(ulaw_encode(out));
            if self.recent_pcm.len() >= SPECTRUM_FFT_SIZE {
                self.recent_pcm.pop_front();
            }
            self.recent_pcm.push_back(out);
            self.advance_cursor(dt_song);
            if self.playing && !self.paused {
                self.tail_samples = self.desired_tail_samples();
            } else if self.tail_samples > 0 {
                self.tail_samples -= 1;
            }
        }
        self.update_active_hz();
        if !self.is_active() {
            self.spectrum = [0u8; SPECTRUM_BANDS];
            self.recent_pcm.clear();
            return;
        }
        let mut window = [0.0_f32; SPECTRUM_FFT_SIZE];
        let n = self.recent_pcm.len().min(SPECTRUM_FFT_SIZE);
        let dst_off = SPECTRUM_FFT_SIZE - n;
        for (i, &s) in self
            .recent_pcm
            .iter()
            .skip(self.recent_pcm.len().saturating_sub(n))
            .enumerate()
        {
            window[dst_off + i] = s;
        }
        self.spectrum = compute_pcm_spectrum(&window, self.sample_rate_hz);
    }

    pub fn render_stereo_f32(&mut self, out: &mut [f32], track_mask: u8) {
        out.fill(0.0);
        if !self.is_active() {
            self.active_hz = 0.0;
            self.spectrum = [0u8; SPECTRUM_BANDS];
            return;
        }
        let frames = out.len() / 2;
        let dt_song = self.rate / f64::from(self.sample_rate_hz);
        for frame in 0..frames {
            if frame % 64 == 0 {
                self.sync_song_events(track_mask);
            }
            let (l, r) = self.step_sample(track_mask, true);
            out[frame * 2] = l;
            out[frame * 2 + 1] = r;
            let mono = 0.5 * (l + r);
            if self.recent_pcm.len() >= SPECTRUM_FFT_SIZE {
                self.recent_pcm.pop_front();
            }
            self.recent_pcm.push_back(mono);
            self.advance_cursor(dt_song);
            if self.playing && !self.paused {
                self.tail_samples = self.desired_tail_samples();
            } else if self.tail_samples > 0 {
                self.tail_samples -= 1;
            }
        }
        self.update_active_hz();
        if !self.is_active() {
            self.spectrum = [0u8; SPECTRUM_BANDS];
            return;
        }
        let mut window = [0.0_f32; SPECTRUM_FFT_SIZE];
        let n = self.recent_pcm.len().min(SPECTRUM_FFT_SIZE);
        let dst_off = SPECTRUM_FFT_SIZE - n;
        for (i, &s) in self
            .recent_pcm
            .iter()
            .skip(self.recent_pcm.len().saturating_sub(n))
            .enumerate()
        {
            window[dst_off + i] = s;
        }
        self.spectrum = compute_pcm_spectrum(&window, self.sample_rate_hz);
    }

    pub fn render_offline_mono(
        project: &BandProject,
        sample_rate_hz: u32,
        tone: ToneSettings,
    ) -> Vec<f32> {
        let sr = sample_rate_hz.max(8000);
        let mut synth = Self::new(sr);
        synth.set_project(project.clone());
        synth.set_tone(tone);
        synth.set_playback_params(1.0, 0, false);
        synth.start_or_resume();
        let total = ((project.duration_s() + 0.35) * f64::from(sr)).round() as usize;
        let total = total.clamp(sr as usize / 4, sr as usize * 180);
        let mut out = Vec::with_capacity(total);
        let dt_song = 1.0 / f64::from(sr);
        for i in 0..total {
            if i % 32 == 0 {
                synth.sync_song_events(BAND_ALL_TRACKS_MASK);
            }
            let (s, _) = synth.step_sample(BAND_ALL_TRACKS_MASK, false);
            out.push(s);
            synth.advance_cursor(dt_song);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sound::band::BandNote;

    #[test]
    fn pcm_pdo_pack_preserves_24_raw_bytes_including_nan_patterns() {
        let mut raw = [0u8; 24];
        raw[0..4].copy_from_slice(&0x7F80_0001u32.to_le_bytes());
        raw[4..8].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
        for (i, slot) in raw[8..].iter_mut().enumerate() {
            *slot = (i as u8).wrapping_mul(17).wrapping_add(3);
        }
        let words = pack_pcm_pdo_words(42, SoundAxisMode::Split, true, 16_000, 9, 2.345, &raw);
        assert_eq!(f32::from_bits(words[4]), 42.0);
        assert_eq!(f32::from_bits(words[5]), SOUND_PCM_PDO_MAGIC_BASE + 2.0);
        assert_eq!(words[6] & 0x1f, 24);
        assert_eq!((words[6] >> 5) & 1, 1);
        assert_eq!((words[6] >> 6) & 3, 0);
        assert_eq!((words[6] >> 8) & 0xffff, 2345);
        assert_eq!((words[6] >> 24) & 0xff, 9);
        assert_eq!(words[0].to_le_bytes(), raw[0..4]);
        assert_eq!(words[1].to_le_bytes(), raw[4..8]);
        assert_eq!(words[7].to_le_bytes(), raw[16..20]);
        assert_eq!(words[8].to_le_bytes(), raw[20..24]);
    }

    #[test]
    fn band_demos_render_all_five_instruments_and_isolate_by_track_mask() {
        for demo_id in ["rock", "funk", "canon"] {
            let proj = BandProject::demo(demo_id);
            for role in BandRole::ALL {
                assert!(
                    proj.track(role).event_count() > 0,
                    "demo {demo_id} missing events on {:?}",
                    role
                );
            }
            let mut full = BandSynth::new(16_000);
            full.set_project(proj.clone());
            full.start_or_resume();
            let mut ulaw = Vec::new();
            full.render_ulaw(8_000, BAND_ALL_TRACKS_MASK, &mut ulaw);
            assert_eq!(ulaw.len(), 8_000);
            let rms_full: f32 = (ulaw
                .iter()
                .map(|&u| {
                    let s = ulaw_decode(u);
                    s * s
                })
                .sum::<f32>()
                / ulaw.len() as f32)
                .sqrt();
            assert!(rms_full > 0.08, "demo {demo_id} RMS too low: {rms_full}");

            for role in BandRole::ALL {
                let mut stem = BandSynth::new(16_000);
                stem.set_project(proj.clone());
                stem.start_or_resume();
                let mut stem_buf = Vec::new();
                stem.render_ulaw(16_000, role.bit(), &mut stem_buf);
                let energy: f32 = stem_buf.iter().map(|&u| ulaw_decode(u).abs()).sum::<f32>();
                assert!(energy > 5.0, "demo {demo_id} stem {:?} silent", role);
            }
        }
    }

    #[test]
    fn vocal_formant_vowels_produce_distinct_spectral_shapes() {
        let render_vowel = |vowel: VocalVowel| -> [u8; SPECTRUM_BANDS] {
            let mut proj = BandProject::empty("vowel", 120.0, 2);
            proj.track_mut(BandRole::Vocal).notes.push(BandNote {
                pitch: 64,
                start_beat: 0.0,
                duration_beat: 2.0,
                velocity: 118,
                vowel,
            });
            let mut synth = BandSynth::new(16_000);
            synth.set_project(proj);
            synth.start_or_resume();
            let mut out = Vec::new();
            synth.render_ulaw(4096, BandRole::Vocal.bit(), &mut out);
            synth.spectrum_bands()
        };
        let spec_a = render_vowel(VocalVowel::A);
        let spec_i = render_vowel(VocalVowel::I);
        assert!(spec_a.iter().any(|&b| b > 20));
        assert!(spec_i.iter().any(|&b| b > 20));
        let diff: u32 = spec_a
            .iter()
            .zip(spec_i.iter())
            .map(|(&a, &b)| u32::from(a.abs_diff(b)))
            .sum();
        assert!(
            diff > 30,
            "expected distinct formant spectra for A vs I, diff={diff}"
        );
    }

    #[test]
    fn vocal_syllables_and_presets_excite_upper_formants_and_coarticulate_cleanly() {
        for &preset in BandPreset::options_for(BandRole::Vocal) {
            let mut proj = BandProject::empty("singing", 120.0, 4);
            proj.track_mut(BandRole::Vocal).preset = preset;
            for (idx, &vw) in VocalVowel::ALL.iter().enumerate() {
                proj.track_mut(BandRole::Vocal).notes.push(BandNote {
                    pitch: 55 + ((idx % 6) as u8) * 2,
                    start_beat: idx as f64 * 1.2,
                    duration_beat: 1.16,
                    velocity: 116,
                    vowel: vw,
                });
            }
            for &sr in &[8_000u32, 16_000, 44_100] {
                let pcm = BandSynth::render_offline_mono(&proj, sr, ToneSettings::default());
                assert!(!pcm.is_empty());
                assert!(pcm.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
                let rms = (pcm.iter().map(|&s| s * s).sum::<f32>() / pcm.len() as f32).sqrt();
                assert!(
                    rms > 0.06,
                    "vocal preset {:?} at {sr} Hz too quiet: {rms}",
                    preset
                );
            }
        }

        let mut baritone = BandProject::empty("baritone_i", 120.0, 2);
        baritone.track_mut(BandRole::Vocal).preset = BandPreset::WarmVocal;
        baritone.track_mut(BandRole::Vocal).notes.push(BandNote {
            pitch: 50,
            start_beat: 0.0,
            duration_beat: 2.0,
            velocity: 120,
            vowel: VocalVowel::I,
        });
        let mut synth = BandSynth::new(16_000);
        synth.set_project(baritone);
        synth.start_or_resume();
        let mut out = Vec::new();
        synth.render_ulaw(4096, BandRole::Vocal.bit(), &mut out);
        let spec = synth.spectrum_bands();
        let upper_energy: u32 = spec[SPECTRUM_BANDS / 2..]
            .iter()
            .map(|&b| u32::from(b))
            .sum();
        assert!(
            upper_energy > 60,
            "low male vocal on /i/ must still excite >1.8kHz F2/F3 formants, got {upper_energy}"
        );
    }

    #[test]
    fn band_project_json_roundtrip_and_drum_step_toggle() {
        let mut proj = BandProject::empty("test", 128.0, 4);
        assert!(proj.toggle_drum_step(DrumKind::Kick, 0, 120));
        assert!(proj.toggle_drum_step(DrumKind::Snare, 4, 112));
        assert_eq!(proj.track(BandRole::Drums).drum_hits.len(), 2);
        assert!(!proj.toggle_drum_step(DrumKind::Kick, 0, 120));
        assert_eq!(proj.track(BandRole::Drums).drum_hits.len(), 1);

        let tmp = std::env::temp_dir().join("rt_band_roundtrip.band.json");
        proj.save_json(&tmp).unwrap();
        let loaded = BandProject::load_json(&tmp).unwrap();
        let _ = std::fs::remove_file(&tmp);
        assert_eq!(loaded.name, "test");
        assert!((loaded.bpm - 128.0).abs() < 1e-6);
        assert_eq!(loaded.track(BandRole::Drums).drum_hits.len(), 1);
    }
}
