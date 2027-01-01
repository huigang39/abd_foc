use rt_shared::sound::{
    BAND_ALL_TRACKS_MASK, BandProject, BandRole, BandSynth, DrumKind, ToneProcessor, ToneSettings,
    VocalVowel,
};
use std::f64::consts::TAU;
use std::sync::Arc;

pub(super) const SAMPLE_RATE: u32 = 44_100;
const SUSTAIN_FADE_DURATION_S: f64 = 1.8;
const SUSTAIN_FADE_TAU_S: f64 = 0.42;
pub(super) const CHANNELS: usize = 2;
pub(super) const BLOCK_FRAMES: usize = 1024;
const MAX_LOCAL_VOICES: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct SynthNote {
    pub pitch: u8,
    pub start_s: f64,
    pub duration_s: f64,
    pub velocity: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct SynthDrumHit {
    pub kind: u8,
    pub start_s: f64,
    pub velocity: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct SynthParams {
    pub volume: f64,
    pub drum_volume: f64,
    pub rate: f64,
    pub transpose: i32,
    pub loop_enabled: bool,
    pub attack_ms: f64,
    pub decay_ms: f64,
    pub sustain: f64,
    pub release_ms: f64,
    pub tone: ToneSettings,
}

impl Default for SynthParams {
    fn default() -> Self {
        Self {
            volume: 1.0,
            drum_volume: 0.75,
            rate: 1.0,
            transpose: 0,
            loop_enabled: false,
            attack_ms: 8.0,
            decay_ms: 50.0,
            sustain: 0.78,
            release_ms: 60.0,
            tone: ToneSettings::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct LocalPlaybackState {
    pub playing: bool,
    pub paused: bool,
    pub position_s: f64,
    pub active_hz: f64,
    pub spectrum: [u8; rt_shared::sound::SPECTRUM_BANDS],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EnvStage {
    Attack,
    Decay,
    Sustain,
    Release,
}

#[derive(Clone, Copy, Debug)]
struct Voice {
    note_index: Option<usize>,
    pitch: u8,
    velocity: f32,
    phase: f64,
    age_s: f64,
    stage: EnvStage,
    env: f32,
    release_start_env: f32,
    release_s: f64,
    release_duration_s: Option<f64>,
}

#[derive(Clone, Copy, Debug)]
struct LocalDrumEngine {
    prng: u32,
    hp_prev: f32,
    duck_gain: f32,
    kick_phase: f64,
    kick_hz: f64,
    kick_env: f32,
    kick_amp: f32,
    kick_click: f32,
    snare_phase: f64,
    snare_hz: f64,
    snare_env: f32,
    snare_noise_env: f32,
    snare_amp: f32,
    snare_is_clap: bool,
    clap_age_s: f64,
    hat_env: f32,
    hat_amp: f32,
    hat_decay: f32,
    hat_phase1: f64,
    hat_phase2: f64,
    tom_phase: f64,
    tom_hz: f64,
    tom_end_hz: f64,
    tom_env: f32,
    tom_amp: f32,
    tom_decay: f32,
    tom_noise: f32,
}

impl Default for LocalDrumEngine {
    fn default() -> Self {
        Self {
            prng: 0x2468_ace1,
            hp_prev: 0.0,
            duck_gain: 1.0,
            kick_phase: 0.0,
            kick_hz: 160.0,
            kick_env: 0.0,
            kick_amp: 0.0,
            kick_click: 0.0,
            snare_phase: 0.0,
            snare_hz: 210.0,
            snare_env: 0.0,
            snare_noise_env: 0.0,
            snare_amp: 0.0,
            snare_is_clap: false,
            clap_age_s: 0.0,
            hat_env: 0.0,
            hat_amp: 0.0,
            hat_decay: 48.0,
            hat_phase1: 0.0,
            hat_phase2: 0.0,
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

impl LocalDrumEngine {
    fn reset(&mut self) {
        *self = Self::default();
    }

    fn noise(&mut self) -> f32 {
        let mut x = if self.prng == 0 {
            0x2468_ace1
        } else {
            self.prng
        };
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.prng = x;
        let white = (x as i32) as f32 / 2_147_483_648.0;
        let hp = white - self.hp_prev;
        self.hp_prev = self.hp_prev * 0.72 + white * 0.28;
        (hp * 0.75).clamp(-1.0, 1.0)
    }

    fn trigger(&mut self, hit: SynthDrumHit) {
        let amp = (f32::from(hit.velocity.max(16)) / 127.0).sqrt();
        match hit.kind {
            1 => {
                self.kick_amp = amp * 1.15;
                self.kick_hz = 165.0;
                self.kick_env = 1.0;
                self.kick_click = 1.0;
                self.kick_phase = 0.0;
                self.duck_gain = self.duck_gain.min(1.0 - 0.28 * amp);
            }
            2 => {
                self.snare_amp = amp * 0.90;
                self.snare_is_clap = false;
                self.snare_hz = 215.0;
                self.snare_env = 1.0;
                self.snare_noise_env = 1.0;
                self.snare_phase = 0.0;
            }
            3 => {
                self.snare_amp = amp * 0.85;
                self.snare_is_clap = true;
                self.snare_env = 0.0;
                self.snare_noise_env = 1.0;
                self.clap_age_s = 0.0;
            }
            4 => {
                self.hat_amp = amp * 0.52;
                self.hat_env = 1.0;
                self.hat_decay = 48.0;
            }
            5 => {
                self.hat_amp = amp * 0.56;
                self.hat_env = 1.0;
                self.hat_decay = 9.5;
            }
            6 => {
                self.tom_amp = amp * 0.90;
                self.tom_hz = 155.0;
                self.tom_end_hz = 72.0;
                self.tom_env = 1.0;
                self.tom_decay = 18.0;
                self.tom_noise = 0.0;
                self.tom_phase = 0.0;
            }
            7 => {
                self.tom_amp = amp * 0.85;
                self.tom_hz = 250.0;
                self.tom_end_hz = 115.0;
                self.tom_env = 1.0;
                self.tom_decay = 22.0;
                self.tom_noise = 0.0;
                self.tom_phase = 0.0;
            }
            8 => {
                self.tom_amp = amp * 0.72;
                self.tom_hz = 960.0;
                self.tom_end_hz = 680.0;
                self.tom_env = 1.0;
                self.tom_decay = 65.0;
                self.tom_noise = 0.30;
                self.tom_phase = 0.0;
            }
            _ => {}
        }
    }

    fn step(&mut self, dt: f64) -> (f32, f32) {
        let dt_f = dt as f32;
        if self.duck_gain < 1.0 {
            self.duck_gain = (self.duck_gain + dt_f * 16.0).min(1.0);
        }
        let active = self.kick_env > 1e-4
            || self.snare_env > 1e-4
            || self.snare_noise_env > 1e-4
            || self.hat_env > 1e-4
            || self.tom_env > 1e-4;
        if !active {
            return (0.0, self.duck_gain);
        }
        let n = self.noise();
        let mut out = 0.0_f32;

        if self.kick_env > 1e-4 {
            self.kick_hz = 50.0 + (self.kick_hz - 50.0) * (1.0 - dt * 52.0).max(0.0);
            self.kick_phase = (self.kick_phase + TAU * self.kick_hz * dt) % TAU;
            let s = self.kick_phase.sin() as f32;
            let s2 = (2.0 * self.kick_phase).sin() as f32;
            out += self.kick_amp * self.kick_env * (0.78 * s + 0.22 * s2)
                + self.kick_amp * 0.22 * self.kick_click * n;
            self.kick_env *= (1.0 - dt_f * 19.0).max(0.0);
            self.kick_click *= (1.0 - dt_f * 380.0).max(0.0);
            if self.kick_env <= 1e-4 {
                self.kick_env = 0.0;
            }
        }
        if self.snare_env > 1e-4 || self.snare_noise_env > 1e-4 {
            if self.snare_is_clap {
                self.clap_age_s += dt;
                let env = if self.clap_age_s < 0.024 {
                    let local = (self.clap_age_s % 0.008) as f32;
                    (1.0 - local * 110.0).max(0.15)
                } else {
                    self.snare_noise_env *= (1.0 - dt_f * 15.0).max(0.0);
                    self.snare_noise_env
                };
                out += self.snare_amp * 0.78 * env * n;
                if self.snare_noise_env <= 1e-4 {
                    self.snare_noise_env = 0.0;
                }
            } else {
                if self.snare_env > 1e-4 {
                    self.snare_hz = 135.0 + (self.snare_hz - 135.0) * (1.0 - dt * 38.0).max(0.0);
                    self.snare_phase = (self.snare_phase + TAU * self.snare_hz * dt) % TAU;
                    out += self.snare_amp * 0.45 * self.snare_env * (self.snare_phase.sin() as f32);
                    self.snare_env *= (1.0 - dt_f * 30.0).max(0.0);
                    if self.snare_env <= 1e-4 {
                        self.snare_env = 0.0;
                    }
                }
                out += self.snare_amp * 0.68 * self.snare_noise_env * n;
                self.snare_noise_env *= (1.0 - dt_f * 16.0).max(0.0);
                if self.snare_noise_env <= 1e-4 {
                    self.snare_noise_env = 0.0;
                }
            }
        }
        if self.hat_env > 1e-4 {
            self.hat_phase1 = (self.hat_phase1 + TAU * 3120.0 * dt) % TAU;
            self.hat_phase2 = (self.hat_phase2 + TAU * 4670.0 * dt) % TAU;
            let metal = (self.hat_phase1.sin() * self.hat_phase2.sin()) as f32;
            out += self.hat_amp * 0.65 * self.hat_env * (0.72 * n + 0.28 * metal);
            self.hat_env *= (1.0 - dt_f * self.hat_decay).max(0.0);
            if self.hat_env <= 1e-4 {
                self.hat_env = 0.0;
            }
        }
        if self.tom_env > 1e-4 {
            self.tom_hz =
                self.tom_end_hz + (self.tom_hz - self.tom_end_hz) * (1.0 - dt * 35.0).max(0.0);
            self.tom_phase = (self.tom_phase + TAU * self.tom_hz * dt) % TAU;
            let s = self.tom_phase.sin() as f32;
            let s2 = (2.0 * self.tom_phase).sin() as f32;
            out += self.tom_amp * self.tom_env * (0.80 * s + 0.20 * s2 + self.tom_noise * n);
            self.tom_env *= (1.0 - dt_f * self.tom_decay).max(0.0);
            if self.tom_env <= 1e-4 {
                self.tom_env = 0.0;
            }
        }
        (out, self.duck_gain)
    }
}

pub(super) struct MidiSynth {
    notes: Arc<Vec<SynthNote>>,
    drums: Arc<Vec<SynthDrumHit>>,
    pcm_samples: Option<Arc<Vec<f32>>>,
    pcm_sample_rate: u32,
    duration_s: f64,
    params: SynthParams,
    playing: bool,
    paused: bool,
    scrubbing: bool,
    position_s: f64,
    clip_end_s: Option<f64>,
    last_drum_pos_s: f64,
    active_hz: f64,
    voices: Vec<Voice>,
    live_voices: Vec<Voice>,
    live_tail_frames: usize,
    triggered_notes: Vec<usize>,
    drum_engine: LocalDrumEngine,
    drain_blocks: u8,
    tone_l: ToneProcessor,
    tone_r: ToneProcessor,
    band_mode: bool,
    band_synth: BandSynth,
}

impl Default for MidiSynth {
    fn default() -> Self {
        Self {
            notes: Arc::new(Vec::new()),
            drums: Arc::new(Vec::new()),
            pcm_samples: None,
            pcm_sample_rate: 16_000,
            duration_s: 0.0,
            params: SynthParams::default(),
            playing: false,
            paused: false,
            scrubbing: false,
            position_s: 0.0,
            clip_end_s: None,
            last_drum_pos_s: -1.0,
            active_hz: 0.0,
            voices: Vec::with_capacity(MAX_LOCAL_VOICES),
            live_voices: Vec::with_capacity(MAX_LOCAL_VOICES),
            live_tail_frames: 0,
            triggered_notes: Vec::with_capacity(MAX_LOCAL_VOICES),
            drum_engine: LocalDrumEngine::default(),
            drain_blocks: 0,
            tone_l: ToneProcessor::new(SAMPLE_RATE),
            tone_r: ToneProcessor::new(SAMPLE_RATE),
            band_mode: false,
            band_synth: BandSynth::new(SAMPLE_RATE),
        }
    }
}

impl MidiSynth {
    pub(super) fn set_song(&mut self, mut notes: Vec<SynthNote>, duration_s: f64) {
        notes.sort_by(|a, b| a.start_s.total_cmp(&b.start_s));
        self.pcm_samples = None;
        self.notes = Arc::new(notes);
        self.duration_s = duration_s.max(0.0);
        self.stop();
    }

    pub(super) fn set_audio(
        &mut self,
        samples: Option<Arc<Vec<f32>>>,
        sample_rate_hz: u32,
        duration_s: f64,
    ) {
        self.pcm_samples = samples;
        self.pcm_sample_rate = sample_rate_hz.max(1);
        if self.pcm_samples.is_some() {
            self.duration_s = duration_s.max(0.0);
        }
        self.stop();
    }

    pub(super) fn set_drums(&mut self, mut drums: Vec<SynthDrumHit>) {
        drums.sort_by(|a, b| a.start_s.total_cmp(&b.start_s));
        self.drums = Arc::new(drums);
        self.last_drum_pos_s = if self.position_s <= 1e-6 {
            -1.0
        } else {
            self.position_s
        };
    }

    pub(super) fn set_band_mode(&mut self, active: bool) {
        if self.band_mode != active {
            self.band_mode = active;
            if active {
                self.stop_midi_only();
            } else {
                self.band_synth.stop();
            }
        }
    }

    pub(super) fn set_band_project(&mut self, project: BandProject, loop_enabled: bool) {
        self.band_synth.set_project(project);
        self.band_synth
            .set_playback_params(self.params.rate, self.params.transpose, loop_enabled);
        self.band_synth.set_tone(self.params.tone);
    }

    pub(super) fn set_band_live_mix(&mut self, bpm: Option<f64>, volumes: &[(BandRole, f64)]) {
        if let Some(bpm) = bpm {
            self.band_synth.set_live_bpm(bpm);
        }
        for &(role, vol) in volumes {
            self.band_synth.set_live_track_volume(role, vol);
        }
    }

    pub(super) fn band_live_note(
        &mut self,
        role: BandRole,
        pitch: u8,
        on: bool,
        velocity: u8,
        vowel: VocalVowel,
    ) {
        if on {
            self.band_synth.live_note_on(role, pitch, velocity, vowel);
        } else {
            self.band_synth.live_note_off(role, pitch);
        }
    }

    pub(super) fn band_live_drum(&mut self, kind: DrumKind, velocity: u8) {
        self.band_synth.live_drum(kind, velocity);
    }

    pub(super) fn band_live_all_off(&mut self) {
        self.band_synth.live_all_off();
    }

    fn stop_midi_only(&mut self) {
        self.playing = false;
        self.paused = false;
        self.scrubbing = false;
        self.position_s = 0.0;
        self.clip_end_s = None;
        self.last_drum_pos_s = -1.0;
        self.active_hz = 0.0;
        self.drain_blocks = 0;
        self.voices.clear();
        self.triggered_notes.clear();
        self.drum_engine.reset();
        self.tone_l.reset();
        self.tone_r.reset();
    }

    pub(super) fn has_notes(&self) -> bool {
        if self.band_mode {
            return true;
        }
        let has_pcm = self.pcm_samples.as_ref().is_some_and(|s| !s.is_empty());
        (has_pcm || !self.notes.is_empty() || !self.drums.is_empty()) && self.duration_s > 0.0
    }

    pub(super) fn set_params(&mut self, params: SynthParams) {
        let tone = params.tone.clamped();
        self.params = SynthParams {
            volume: params.volume.clamp(0.0, 1.0),
            drum_volume: params.drum_volume.clamp(0.0, 1.0),
            rate: params.rate.clamp(0.25, 4.0),
            transpose: params.transpose.clamp(-24, 24),
            loop_enabled: params.loop_enabled,
            attack_ms: params.attack_ms.clamp(3.0, 200.0),
            decay_ms: params.decay_ms.clamp(15.0, 400.0),
            sustain: params.sustain.clamp(0.1, 1.0),
            release_ms: params.release_ms.clamp(16.0, 500.0),
            tone,
        };
        self.tone_l.update(tone);
        self.tone_r.update(tone);
        self.band_synth.set_tone(tone);
        self.band_synth.set_playback_params(
            self.params.rate,
            self.params.transpose,
            self.params.loop_enabled,
        );
    }

    pub(super) fn start_or_resume(&mut self) -> bool {
        if self.band_mode {
            self.band_synth.start_or_resume();
            return true;
        }
        if !self.has_notes() {
            return false;
        }
        self.clip_end_s = None;
        if !self.playing || self.position_s >= self.duration_s - 0.02 {
            self.position_s = 0.0;
            self.last_drum_pos_s = -1.0;
            self.voices.clear();
            self.triggered_notes.clear();
            self.drum_engine.reset();
        }
        self.drain_blocks = 0;
        self.playing = true;
        self.paused = false;
        self.scrubbing = false;
        true
    }

    pub(super) fn start_clip(&mut self, start_s: f64, end_s: f64) -> bool {
        if !self.has_notes() {
            return false;
        }
        let s = start_s.clamp(0.0, (self.duration_s - 0.05).max(0.0));
        let e = end_s.clamp((s + 0.05).min(self.duration_s), self.duration_s);
        self.position_s = s;
        self.clip_end_s = Some(e);
        self.last_drum_pos_s = if s <= 1e-6 { -1.0 } else { s };
        self.voices.clear();
        self.triggered_notes.clear();
        self.drum_engine.reset();
        self.drain_blocks = 0;
        self.playing = true;
        self.paused = false;
        self.scrubbing = false;
        true
    }

    pub(super) fn pause(&mut self) {
        if self.band_mode {
            self.band_synth.pause();
            return;
        }
        self.scrubbing = false;
        if self.playing && !self.paused {
            self.paused = true;
            self.active_hz = 0.0;
            self.drain_blocks = 0;
            self.voices.clear();
            self.triggered_notes.clear();
            self.drum_engine.reset();
        }
    }

    fn live_desired_tail_frames(&self) -> usize {
        if self.params.tone.has(rt_shared::sound::SoundEffect::Echo) {
            (SAMPLE_RATE as usize) * 3 / 2
        } else if self.params.tone.has(rt_shared::sound::SoundEffect::Reverb) {
            (SAMPLE_RATE as usize) * 7 / 10
        } else {
            (SAMPLE_RATE as usize) / 12
        }
    }

    pub(super) fn live_note_on(&mut self, pitch: u8, velocity: u8) {
        self.live_tail_frames = self.live_desired_tail_frames();
        let p = pitch.clamp(21, 108);
        let vel = (f32::from(velocity.clamp(1, 127)) / 127.0).clamp(0.18, 1.0);
        for v in &mut self.live_voices {
            if v.pitch == p {
                v.age_s = 0.0;
                v.stage = EnvStage::Attack;
                v.velocity = vel;
                v.release_s = 0.0;
                v.release_duration_s = None;
                return;
            }
        }
        if self.live_voices.len() >= MAX_LOCAL_VOICES {
            if let Some(idx) = self
                .live_voices
                .iter()
                .enumerate()
                .filter(|(_, v)| v.stage == EnvStage::Release)
                .min_by(|(_, a), (_, b)| a.env.total_cmp(&b.env))
                .map(|(i, _)| i)
            {
                self.live_voices.remove(idx);
            } else {
                self.live_voices.remove(0);
            }
        }
        self.live_voices.push(Voice {
            note_index: None,
            pitch: p,
            velocity: vel,
            phase: 0.0,
            age_s: 0.0,
            stage: EnvStage::Attack,
            env: 0.0,
            release_start_env: 0.0,
            release_s: 0.0,
            release_duration_s: None,
        });
    }

    pub(super) fn live_note_off(&mut self, pitch: u8, sustain_fade: bool) {
        let p = pitch.clamp(21, 108);
        for v in &mut self.live_voices {
            if v.pitch == p {
                if sustain_fade {
                    if v.stage != EnvStage::Release {
                        v.stage = EnvStage::Release;
                        v.release_start_env = v.env;
                        v.release_s = 0.0;
                        v.release_duration_s = Some(SUSTAIN_FADE_DURATION_S);
                    }
                } else {
                    v.stage = EnvStage::Release;
                    v.release_start_env = v.env;
                    v.release_s = 0.0;
                    v.release_duration_s = None;
                }
            }
        }
    }

    pub(super) fn live_dampen_fading(&mut self) {
        for v in &mut self.live_voices {
            if v.stage == EnvStage::Release && v.release_duration_s.is_some() {
                v.release_start_env = v.env;
                v.release_s = 0.0;
                v.release_duration_s = None;
            }
        }
    }

    pub(super) fn live_all_off(&mut self) {
        for v in &mut self.live_voices {
            v.stage = EnvStage::Release;
            v.release_start_env = v.env;
            v.release_s = 0.0;
            v.release_duration_s = None;
        }
    }

    pub(super) fn has_live_voices(&self) -> bool {
        if self.band_mode {
            return self.band_synth.has_live_voices();
        }
        !self.live_voices.is_empty() || self.live_tail_frames > 0
    }

    pub(super) fn stop(&mut self) {
        self.band_synth.stop();
        self.stop_midi_only();
    }

    pub(super) fn set_scrubbing(&mut self, scrubbing: bool) {
        self.scrubbing = scrubbing && self.playing && !self.paused;
    }

    pub(super) fn seek(&mut self, pos_s: f64) {
        if self.band_mode {
            self.band_synth.seek(pos_s);
            return;
        }
        self.position_s = pos_s.clamp(0.0, self.duration_s);
        self.last_drum_pos_s = if self.position_s <= 1e-6 {
            -1.0
        } else {
            self.position_s
        };
        self.drain_blocks = 0;
        if !self.scrubbing {
            self.voices.clear();
            self.triggered_notes.clear();
            self.drum_engine.reset();
        }
        if !self.playing || self.paused {
            self.active_hz = 0.0;
        }
    }

    pub(super) fn telemetry(&self) -> LocalPlaybackState {
        if self.band_mode {
            return LocalPlaybackState {
                playing: self.band_synth.playing(),
                paused: self.band_synth.paused(),
                position_s: self.band_synth.position_s(),
                active_hz: self.band_synth.active_hz(),
                spectrum: self.band_synth.spectrum_bands(),
            };
        }
        let spectrum = if self.playing
            && !self.paused
            && let Some(pcm) = &self.pcm_samples
            && !pcm.is_empty()
        {
            let sr = self.pcm_sample_rate.max(1);
            let center = ((self.position_s * f64::from(sr)).round() as usize).min(pcm.len());
            let end = (center + rt_shared::sound::SPECTRUM_FFT_SIZE / 2).min(pcm.len());
            let start = end.saturating_sub(rt_shared::sound::SPECTRUM_FFT_SIZE);
            if self.params.tone.is_neutral() {
                rt_shared::sound::compute_pcm_spectrum(&pcm[start..end], sr)
            } else {
                let mut proc = ToneProcessor::new(sr);
                proc.update(self.params.tone);
                let shaped: Vec<f32> = pcm[start..end]
                    .iter()
                    .map(|&s| proc.process_sample(s))
                    .collect();
                rt_shared::sound::compute_pcm_spectrum(&shaped, sr)
            }
        } else {
            [0u8; rt_shared::sound::SPECTRUM_BANDS]
        };
        LocalPlaybackState {
            playing: self.playing,
            paused: self.paused,
            position_s: self.position_s,
            active_hz: self.active_hz,
            spectrum,
        }
    }

    fn pitch_to_hz(pitch: u8, transpose: i32) -> f64 {
        let shifted = (i32::from(pitch) + transpose).clamp(12, 118);
        (440.0 * 2.0_f64.powf((f64::from(shifted) - 69.0) / 12.0)).clamp(20.0, 7900.0)
    }

    fn sync_voices(&mut self) {
        let pos = self.position_s;
        if pos >= self.duration_s {
            for voice in &mut self.voices {
                if voice.stage != EnvStage::Release {
                    voice.note_index = None;
                    voice.stage = EnvStage::Release;
                    voice.release_start_env = voice.env;
                    voice.release_s = 0.0;
                }
            }
            self.triggered_notes.clear();
            self.active_hz = 0.0;
            return;
        }
        let notes = &self.notes;

        for voice in &mut self.voices {
            if voice.stage == EnvStage::Release {
                continue;
            }
            if let Some(idx) = voice.note_index {
                let ended = notes
                    .get(idx)
                    .is_none_or(|n| pos < n.start_s || pos >= n.start_s + n.duration_s);
                if ended {
                    voice.note_index = None;
                    voice.stage = EnvStage::Release;
                    voice.release_start_env = voice.env;
                    voice.release_s = 0.0;
                }
            }
        }

        self.triggered_notes.retain(|&idx| {
            notes
                .get(idx)
                .is_some_and(|n| pos >= n.start_s && pos < n.start_s + n.duration_s)
        });

        let mut highest_pitch: Option<u8> = None;
        for (idx, note) in notes.iter().enumerate() {
            if note.start_s > pos {
                break;
            }
            if pos >= note.start_s + note.duration_s {
                continue;
            }
            highest_pitch = Some(highest_pitch.map_or(note.pitch, |p| p.max(note.pitch)));
            if self.triggered_notes.contains(&idx) {
                continue;
            }
            self.triggered_notes.push(idx);
            let voice = Voice {
                note_index: Some(idx),
                pitch: note.pitch,
                velocity: (f32::from(note.velocity) / 127.0).clamp(0.18, 1.0),
                phase: 0.0,
                age_s: 0.0,
                stage: EnvStage::Attack,
                env: 0.0,
                release_start_env: 0.0,
                release_s: 0.0,
                release_duration_s: None,
            };
            if self.voices.len() < MAX_LOCAL_VOICES {
                self.voices.push(voice);
            } else if let Some(slot) = self
                .voices
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| {
                    let a_rel = a.stage == EnvStage::Release;
                    let b_rel = b.stage == EnvStage::Release;
                    b_rel.cmp(&a_rel).then_with(|| a.env.total_cmp(&b.env))
                })
                .map(|(i, _)| i)
            {
                self.voices[slot] = voice;
            }
        }

        self.active_hz = highest_pitch
            .map(|p| Self::pitch_to_hz(p, self.params.transpose))
            .unwrap_or(0.0);
    }

    pub(super) fn render_stereo_f32(&mut self, out: &mut [f32]) -> LocalPlaybackState {
        if self.band_mode {
            self.band_synth.render_stereo_f32(out, BAND_ALL_TRACKS_MASK);
            return self.telemetry();
        }
        out.fill(0.0);
        if (!self.playing || self.paused || !self.has_notes())
            && (!self.live_voices.is_empty() || self.live_tail_frames > 0)
        {
            let frames = out.len() / CHANNELS;
            let dt_audio = 1.0 / f64::from(SAMPLE_RATE);
            let attack_s = (self.params.attack_ms * 0.001).clamp(0.004, 0.025);
            let decay_s = (self.params.decay_ms * 0.001).max(0.030);
            let sustain = self.params.sustain as f32;
            let release_s = (self.params.release_ms * 0.001).max(0.055);
            let master = (self.params.volume as f32) * 0.28;
            let transpose = self.params.transpose;

            for frame in 0..frames {
                let mut left = 0.0_f32;
                let mut right = 0.0_f32;
                for voice in &mut self.live_voices {
                    let hz = Self::pitch_to_hz(voice.pitch, transpose);
                    voice.phase = (voice.phase + TAU * hz * dt_audio) % TAU;
                    voice.age_s += dt_audio;
                    match voice.stage {
                        EnvStage::Attack => {
                            let t = (voice.age_s / attack_s) as f32;
                            if t >= 1.0 {
                                voice.env = 1.0;
                                voice.stage = EnvStage::Decay;
                            } else {
                                voice.env = t;
                            }
                        }
                        EnvStage::Decay => {
                            let t = ((voice.age_s - attack_s) / decay_s) as f32;
                            if t >= 1.0 {
                                voice.env = sustain;
                                voice.stage = EnvStage::Sustain;
                            } else {
                                voice.env = 1.0 - (1.0 - sustain) * t;
                            }
                        }
                        EnvStage::Sustain => {
                            voice.env = sustain;
                        }
                        EnvStage::Release => {
                            voice.release_s += dt_audio;
                            if let Some(fade_dur) = voice.release_duration_s {
                                let decay = (-voice.release_s / SUSTAIN_FADE_TAU_S).exp() as f32;
                                if voice.release_s >= fade_dur || decay <= 0.008 {
                                    voice.env = 0.0;
                                } else {
                                    voice.env = voice.release_start_env * decay;
                                }
                            } else {
                                let t = (voice.release_s / release_s) as f32;
                                if t >= 1.0 {
                                    voice.env = 0.0;
                                } else {
                                    voice.env = voice.release_start_env * (1.0 - t);
                                }
                            }
                        }
                    }
                    if voice.env <= 1e-4 {
                        continue;
                    }
                    let p = voice.phase;
                    let bright = (-voice.age_s * 3.5).exp() as f32;
                    let wave = (p.sin() as f32)
                        + 0.28 * bright * ((2.0 * p).sin() as f32)
                        + 0.12 * bright * bright * ((3.0 * p).sin() as f32)
                        + 0.04 * bright * ((4.0 * p).sin() as f32);
                    let sample = wave * voice.env * voice.velocity;
                    let pan = ((f32::from(voice.pitch) - 60.0) / 36.0).clamp(-0.55, 0.55);
                    left += sample * (0.5 * (1.0 - pan)).sqrt();
                    right += sample * (0.5 * (1.0 + pan)).sqrt();
                }
                self.live_voices
                    .retain(|v| !(v.stage == EnvStage::Release && v.env <= 1e-4));
                if !self.live_voices.is_empty() {
                    self.live_tail_frames = self.live_desired_tail_frames();
                } else if self.live_tail_frames > 0 {
                    self.live_tail_frames -= 1;
                }
                let out_l = self.tone_l.process_sample((left * master).tanh());
                let out_r = self.tone_r.process_sample((right * master).tanh());
                out[frame * CHANNELS] = out_l;
                out[frame * CHANNELS + 1] = out_r;
            }
            self.active_hz = self
                .live_voices
                .iter()
                .filter(|v| v.stage != EnvStage::Release)
                .map(|v| Self::pitch_to_hz(v.pitch, transpose))
                .fold(0.0_f64, f64::max);
            return self.telemetry();
        }
        if !self.playing || self.paused || !self.has_notes() {
            self.active_hz = 0.0;
            return self.telemetry();
        }

        if self.drain_blocks > 0 {
            self.drain_blocks -= 1;
            self.active_hz = 0.0;
            if self.drain_blocks == 0 {
                self.stop();
            }
            return self.telemetry();
        }

        if let Some(pcm) = self.pcm_samples.clone() {
            let frames = out.len() / CHANNELS;
            let dt_audio = 1.0 / f64::from(SAMPLE_RATE);
            let sr = f64::from(self.pcm_sample_rate.max(1));
            let vol = (self.params.volume as f32) * 0.72;
            let len = pcm.len();
            self.active_hz = 0.0;
            if len == 0 {
                self.stop();
                return self.telemetry();
            }
            for frame in 0..frames {
                if self.position_s >= self.duration_s {
                    if self.params.loop_enabled && self.duration_s > 0.0 {
                        self.position_s %= self.duration_s;
                    } else {
                        self.position_s = self.duration_s;
                        self.drain_blocks = 2;
                        break;
                    }
                }
                let fidx = self.position_s * sr;
                let i0 = (fidx.floor() as usize).min(len - 1);
                let i1 = (i0 + 1).min(len - 1);
                let frac = (fidx - fidx.floor()) as f32;
                let sample = (pcm[i0] + (pcm[i1] - pcm[i0]) * frac) * vol;
                let shaped = self.tone_l.process_sample(sample);
                out[frame * CHANNELS] = shaped;
                out[frame * CHANNELS + 1] = shaped;
                if !self.scrubbing {
                    self.position_s += dt_audio;
                }
            }
            return self.telemetry();
        }

        let frames = out.len() / CHANNELS;
        let dt_audio = 1.0 / f64::from(SAMPLE_RATE);
        let dt_song = dt_audio * self.params.rate;
        let attack_s = (self.params.attack_ms * 0.001).max(0.005);
        let decay_s = (self.params.decay_ms * 0.001).max(0.015);
        let sustain = self.params.sustain as f32;
        let release_s = (self.params.release_ms * 0.001).max(0.020);
        let master = (self.params.volume as f32) * 0.24;
        let drum_gain = (self.params.volume * self.params.drum_volume) as f32 * 0.42;
        let transpose = self.params.transpose;

        let mut frame = 0usize;
        while frame < frames {
            if frame.is_multiple_of(64) {
                self.sync_voices();
                if !self.scrubbing && drum_gain > 1e-4 && !self.drums.is_empty() {
                    let pos = self.position_s;
                    let inclusive = self.last_drum_pos_s < 0.0;
                    let lo = if inclusive { 0.0 } else { self.last_drum_pos_s };
                    if pos >= lo {
                        let start = self.drums.partition_point(|h| {
                            if inclusive {
                                h.start_s < lo
                            } else {
                                h.start_s <= lo
                            }
                        });
                        for hit in &self.drums[start..] {
                            if hit.start_s > pos {
                                break;
                            }
                            self.drum_engine.trigger(*hit);
                        }
                        self.last_drum_pos_s = pos;
                    }
                }
            }
            let mut left = 0.0_f32;
            let mut right = 0.0_f32;
            for voice in &mut self.voices {
                let hz = Self::pitch_to_hz(voice.pitch, transpose);
                voice.phase = (voice.phase + TAU * hz * dt_audio) % TAU;
                voice.age_s += dt_audio;

                match voice.stage {
                    EnvStage::Attack => {
                        let t = (voice.age_s / attack_s) as f32;
                        if t >= 1.0 {
                            voice.env = 1.0;
                            voice.stage = EnvStage::Decay;
                        } else {
                            voice.env = t;
                        }
                    }
                    EnvStage::Decay => {
                        let t = ((voice.age_s - attack_s) / decay_s) as f32;
                        if t >= 1.0 {
                            voice.env = sustain;
                            voice.stage = EnvStage::Sustain;
                        } else {
                            voice.env = 1.0 - (1.0 - sustain) * t;
                        }
                    }
                    EnvStage::Sustain => {
                        voice.env = sustain;
                    }
                    EnvStage::Release => {
                        voice.release_s += dt_audio;
                        let t = (voice.release_s / release_s) as f32;
                        if t >= 1.0 {
                            voice.env = 0.0;
                        } else {
                            voice.env = voice.release_start_env * (1.0 - t);
                        }
                    }
                }

                if voice.env <= 1e-4 {
                    continue;
                }

                let p = voice.phase;
                let bright = (-voice.age_s * 3.5).exp() as f32;
                let wave = (p.sin() as f32)
                    + 0.28 * bright * ((2.0 * p).sin() as f32)
                    + 0.12 * bright * bright * ((3.0 * p).sin() as f32)
                    + 0.04 * bright * ((4.0 * p).sin() as f32);
                let sample = wave * voice.env * voice.velocity;
                let pan = ((f32::from(voice.pitch) - 60.0) / 36.0).clamp(-0.55, 0.55);
                let gain_l = (0.5 * (1.0 - pan)).sqrt();
                let gain_r = (0.5 * (1.0 + pan)).sqrt();
                left += sample * gain_l;
                right += sample * gain_r;
            }

            self.voices
                .retain(|v| !(v.stage == EnvStage::Release && v.env <= 1e-4));

            let (drum_sample, duck) = self.drum_engine.step(dt_audio);
            let drum_mix = drum_sample * drum_gain;
            let raw_l = (left * master * duck + drum_mix).tanh();
            let raw_r = (right * master * duck + drum_mix).tanh();
            out[frame * CHANNELS] = self.tone_l.process_sample(raw_l);
            out[frame * CHANNELS + 1] = self.tone_r.process_sample(raw_r);

            if !self.scrubbing {
                self.position_s += dt_song;
            }
            let end_limit = self
                .clip_end_s
                .map_or(self.duration_s, |e| e.min(self.duration_s));
            if self.position_s >= end_limit {
                if self.clip_end_s.is_none() && self.params.loop_enabled {
                    self.position_s %= self.duration_s;
                    self.last_drum_pos_s = -1.0;
                    for voice in &mut self.voices {
                        if voice.stage != EnvStage::Release {
                            voice.note_index = None;
                            voice.stage = EnvStage::Release;
                            voice.release_start_env = voice.env;
                            voice.release_s = 0.0;
                        }
                    }
                    self.triggered_notes.clear();
                    self.sync_voices();
                } else {
                    self.position_s = end_limit;
                    if self.voices.is_empty() {
                        self.active_hz = 0.0;
                        self.drain_blocks = 2;
                        break;
                    }
                    for voice in &mut self.voices {
                        if voice.stage != EnvStage::Release {
                            voice.note_index = None;
                            voice.stage = EnvStage::Release;
                            voice.release_start_env = voice.env;
                            voice.release_s = 0.0;
                        }
                    }
                }
            }
            frame += 1;
        }

        let end_limit = self
            .clip_end_s
            .map_or(self.duration_s, |e| e.min(self.duration_s));
        if self.position_s >= end_limit && self.voices.is_empty() && self.drain_blocks == 0 {
            self.active_hz = 0.0;
            self.drain_blocks = 2;
        }
        self.telemetry()
    }

    #[allow(dead_code)]
    pub(super) fn render_stereo_i16(&mut self, out: &mut [i16]) -> LocalPlaybackState {
        let mut buf = vec![0.0_f32; out.len()];
        let state = self.render_stereo_f32(&mut buf);
        for (dst, src) in out.iter_mut().zip(buf.iter()) {
            *dst = (src.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16;
        }
        state
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synth_renders_pitched_audio_and_stops_at_song_end() {
        let mut synth = MidiSynth::default();
        synth.set_song(
            vec![SynthNote {
                pitch: 69,
                start_s: 0.0,
                duration_s: 0.12,
                velocity: 110,
            }],
            0.15,
        );
        assert!(synth.start_or_resume());

        let mut buf = vec![0.0_f32; BLOCK_FRAMES * CHANNELS];
        let first = synth.render_stereo_f32(&mut buf);
        assert!(first.playing);
        assert!(!first.paused);
        assert!((first.active_hz - 440.0).abs() < 0.5);
        assert!(buf.iter().any(|s| s.abs() > 0.01));
        assert!(buf.iter().all(|s| s.is_finite() && s.abs() <= 1.0));

        synth.set_params(SynthParams {
            transpose: 12,
            ..SynthParams::default()
        });
        let shifted = synth.render_stereo_f32(&mut buf);
        assert!((shifted.active_hz - 880.0).abs() < 1.0);

        for _ in 0..20 {
            let st = synth.render_stereo_f32(&mut buf);
            if !st.playing {
                break;
            }
        }
        let done = synth.telemetry();
        assert!(!done.playing);
        assert_eq!(done.position_s, 0.0);
        assert_eq!(done.active_hz, 0.0);
    }

    #[test]
    fn synth_seek_and_pause_reset_active_frequency() {
        let mut synth = MidiSynth::default();
        synth.set_song(
            vec![SynthNote {
                pitch: 60,
                start_s: 0.5,
                duration_s: 0.5,
                velocity: 100,
            }],
            1.5,
        );
        assert!(synth.start_or_resume());
        synth.seek(0.6);
        let mut buf = vec![0.0_f32; BLOCK_FRAMES * CHANNELS];
        let active = synth.render_stereo_f32(&mut buf);
        assert!(active.active_hz > 250.0 && active.active_hz < 270.0);
        assert!(buf.iter().any(|s| s.abs() > 0.01));

        synth.pause();
        let paused = synth.telemetry();
        assert!(paused.playing && paused.paused);
        assert_eq!(paused.active_hz, 0.0);
    }

    #[test]
    fn synth_finishes_even_when_last_note_extends_past_duration() {
        let mut synth = MidiSynth::default();
        synth.set_song(
            vec![SynthNote {
                pitch: 64,
                start_s: 0.0,
                duration_s: 0.16,
                velocity: 100,
            }],
            0.12,
        );
        assert!(synth.start_or_resume());
        let mut buf = vec![0.0_f32; BLOCK_FRAMES * CHANNELS];
        for _ in 0..30 {
            let st = synth.render_stereo_f32(&mut buf);
            if !st.playing {
                break;
            }
        }
        let done = synth.telemetry();
        assert!(!done.playing);
        assert!(!done.paused);
        assert_eq!(done.position_s, 0.0);
        assert_eq!(done.active_hz, 0.0);
    }

    #[test]
    fn synth_scrubbing_sounds_note_at_cursor_without_advancing() {
        let mut synth = MidiSynth::default();
        synth.set_song(
            vec![
                SynthNote {
                    pitch: 60,
                    start_s: 0.0,
                    duration_s: 0.5,
                    velocity: 100,
                },
                SynthNote {
                    pitch: 69,
                    start_s: 0.5,
                    duration_s: 0.5,
                    velocity: 100,
                },
            ],
            1.2,
        );
        assert!(synth.start_or_resume());
        synth.set_scrubbing(true);
        synth.seek(0.2);
        let mut buf = vec![0.0_f32; BLOCK_FRAMES * CHANNELS];
        let st1 = synth.render_stereo_f32(&mut buf);
        assert_eq!(st1.position_s, 0.2);
        assert!(st1.active_hz > 255.0 && st1.active_hz < 268.0);
        assert!(buf.iter().any(|s| s.abs() > 0.01));

        synth.seek(0.7);
        let st2 = synth.render_stereo_f32(&mut buf);
        assert_eq!(st2.position_s, 0.7);
        assert!(st2.active_hz > 435.0 && st2.active_hz < 445.0);

        synth.set_scrubbing(false);
        let st3 = synth.render_stereo_f32(&mut buf);
        assert!(st3.position_s > 0.7);
    }

    #[test]
    fn synth_loops_continuously_when_loop_enabled() {
        let mut synth = MidiSynth::default();
        synth.set_song(
            vec![SynthNote {
                pitch: 69,
                start_s: 0.0,
                duration_s: 0.08,
                velocity: 100,
            }],
            0.10,
        );
        synth.set_params(SynthParams {
            loop_enabled: true,
            ..SynthParams::default()
        });
        assert!(synth.start_or_resume());

        let mut buf = vec![0.0_f32; BLOCK_FRAMES * CHANNELS];
        let mut wrapped = false;
        let mut prev_pos = 0.0;
        for _ in 0..16 {
            let st = synth.render_stereo_f32(&mut buf);
            assert!(st.playing);
            if st.position_s < prev_pos {
                wrapped = true;
            }
            prev_pos = st.position_s;
        }
        assert!(wrapped, "looping synth must wrap cursor past song end");
    }
}
