use std::f64::consts::TAU;
use std::sync::Arc;

pub(super) const SAMPLE_RATE: u32 = 44_100;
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
pub(super) struct SynthParams {
    pub volume: f64,
    pub rate: f64,
    pub transpose: i32,
    pub attack_ms: f64,
    pub decay_ms: f64,
    pub sustain: f64,
    pub release_ms: f64,
}

impl Default for SynthParams {
    fn default() -> Self {
        Self {
            volume: 1.0,
            rate: 1.0,
            transpose: 0,
            attack_ms: 8.0,
            decay_ms: 50.0,
            sustain: 0.78,
            release_ms: 60.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct LocalPlaybackState {
    pub playing: bool,
    pub paused: bool,
    pub position_s: f64,
    pub active_hz: f64,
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
}

pub(super) struct MidiSynth {
    notes: Arc<Vec<SynthNote>>,
    duration_s: f64,
    params: SynthParams,
    playing: bool,
    paused: bool,
    position_s: f64,
    active_hz: f64,
    voices: Vec<Voice>,
    triggered_notes: Vec<usize>,
    drain_blocks: u8,
}

impl Default for MidiSynth {
    fn default() -> Self {
        Self {
            notes: Arc::new(Vec::new()),
            duration_s: 0.0,
            params: SynthParams::default(),
            playing: false,
            paused: false,
            position_s: 0.0,
            active_hz: 0.0,
            voices: Vec::with_capacity(MAX_LOCAL_VOICES),
            triggered_notes: Vec::with_capacity(MAX_LOCAL_VOICES),
            drain_blocks: 0,
        }
    }
}

impl MidiSynth {
    pub(super) fn set_song(&mut self, mut notes: Vec<SynthNote>, duration_s: f64) {
        notes.sort_by(|a, b| a.start_s.total_cmp(&b.start_s));
        self.notes = Arc::new(notes);
        self.duration_s = duration_s.max(0.0);
        self.stop();
    }

    pub(super) fn has_notes(&self) -> bool {
        !self.notes.is_empty() && self.duration_s > 0.0
    }

    pub(super) fn set_params(&mut self, params: SynthParams) {
        self.params = SynthParams {
            volume: params.volume.clamp(0.0, 1.0),
            rate: params.rate.clamp(0.25, 4.0),
            transpose: params.transpose.clamp(-24, 24),
            attack_ms: params.attack_ms.clamp(5.0, 200.0),
            decay_ms: params.decay_ms.clamp(15.0, 400.0),
            sustain: params.sustain.clamp(0.1, 1.0),
            release_ms: params.release_ms.clamp(20.0, 500.0),
        };
    }

    pub(super) fn start_or_resume(&mut self) -> bool {
        if !self.has_notes() {
            return false;
        }
        if !self.playing || self.position_s >= self.duration_s - 0.02 {
            self.position_s = 0.0;
            self.voices.clear();
            self.triggered_notes.clear();
        }
        self.drain_blocks = 0;
        self.playing = true;
        self.paused = false;
        true
    }

    pub(super) fn pause(&mut self) {
        if self.playing && !self.paused {
            self.paused = true;
            self.active_hz = 0.0;
            self.drain_blocks = 0;
            self.voices.clear();
            self.triggered_notes.clear();
        }
    }

    pub(super) fn stop(&mut self) {
        self.playing = false;
        self.paused = false;
        self.position_s = 0.0;
        self.active_hz = 0.0;
        self.drain_blocks = 0;
        self.voices.clear();
        self.triggered_notes.clear();
    }

    pub(super) fn seek(&mut self, pos_s: f64) {
        self.position_s = pos_s.clamp(0.0, self.duration_s);
        self.drain_blocks = 0;
        self.voices.clear();
        self.triggered_notes.clear();
        if !self.playing || self.paused {
            self.active_hz = 0.0;
        }
    }

    pub(super) fn telemetry(&self) -> LocalPlaybackState {
        LocalPlaybackState {
            playing: self.playing,
            paused: self.paused,
            position_s: self.position_s,
            active_hz: self.active_hz,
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
                    b_rel
                        .cmp(&a_rel)
                        .then_with(|| a.env.total_cmp(&b.env))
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
        out.fill(0.0);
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

        let frames = out.len() / CHANNELS;
        let dt_audio = 1.0 / f64::from(SAMPLE_RATE);
        let dt_song = dt_audio * self.params.rate;
        let attack_s = (self.params.attack_ms * 0.001).max(0.005);
        let decay_s = (self.params.decay_ms * 0.001).max(0.015);
        let sustain = self.params.sustain as f32;
        let release_s = (self.params.release_ms * 0.001).max(0.020);
        let master = (self.params.volume as f32) * 0.24;
        let transpose = self.params.transpose;

        let mut frame = 0usize;
        while frame < frames {
            if frame % 64 == 0 {
                self.sync_voices();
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

            out[frame * CHANNELS] = (left * master).tanh();
            out[frame * CHANNELS + 1] = (right * master).tanh();

            self.position_s += dt_song;
            if self.position_s >= self.duration_s {
                self.position_s = self.duration_s;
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
            frame += 1;
        }

        if self.position_s >= self.duration_s && self.voices.is_empty() && self.drain_blocks == 0 {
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
}
