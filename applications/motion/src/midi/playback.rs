use super::{MidiSong, MidiTrackData};
use std::path::Path;

pub const SOUND_WIRE_MAGIC: f32 = 13_977_066.0;
pub const SOUND_VOICE_BASE: f32 = 14_000_000.0;
pub const SOUND_SETTINGS_MAGIC: f32 = 14_070_000.0;
pub const SOUND_LEASE_US: u32 = 100_000;
pub const MAX_VOICES: usize = 4;

pub struct MidiRuntime {
    pub song: MidiSong,
    pub track_index: usize,
    pub playing: bool,
    pub paused: bool,
    pub position_s: f64,
    pub torque_axis: bool,
    pub harmonics: bool,
    pub polyphony: u8,
    pub attack_ms: u8,
    pub decay_ms: u8,
    pub sustain: f64,
    pub release_ms: u8,
    pub amplitude_a: f64,
    pub rate: f64,
    pub volume: f64,
    pub transpose: i32,
    pub active_hz: f64,
    pub sequence: u32,
    pub settings_dirty: bool,
    pub stop_pulse_pending: bool,
    voice_robin: usize,
}

impl Default for MidiRuntime {
    fn default() -> Self {
        Self {
            song: MidiSong::default(),
            track_index: 0,
            playing: false,
            paused: false,
            position_s: 0.0,
            torque_axis: false,
            harmonics: false,
            polyphony: 4,
            attack_ms: 8,
            decay_ms: 50,
            sustain: 0.8,
            release_ms: 60,
            amplitude_a: 0.8,
            rate: 1.0,
            volume: 1.0,
            transpose: 0,
            active_hz: 0.0,
            sequence: 1,
            settings_dirty: true,
            stop_pulse_pending: false,
            voice_robin: 0,
        }
    }
}

impl MidiRuntime {
    pub fn current_track(&self) -> Option<&MidiTrackData> {
        self.song
            .tracks
            .get(self.track_index)
            .or_else(|| self.song.tracks.first())
    }

    pub fn duration_s(&self) -> f64 {
        self.current_track().map_or(0.0, |t| t.duration_s)
    }

    pub fn load_demo(&mut self) {
        self.stop();
        self.song = MidiSong::default();
        self.track_index = 0;
        self.position_s = 0.0;
    }

    pub fn load_path(&mut self, path: &Path) -> Result<(), String> {
        let loaded = MidiSong::load_file(path)?;
        self.stop();
        self.song = loaded;
        self.track_index = 0;
        self.position_s = 0.0;
        Ok(())
    }

    pub fn stop(&mut self) {
        if self.playing {
            self.stop_pulse_pending = true;
        }
        self.playing = false;
        self.paused = false;
        self.position_s = 0.0;
        self.active_hz = 0.0;
    }

    fn next_seq(&mut self) -> u32 {
        self.sequence = (self.sequence % 16_777_200) + 1;
        self.sequence
    }

    fn injection_code(&self) -> u32 {
        u32::from(self.torque_axis) | (u32::from(self.harmonics) << 1)
    }

    fn pitch_to_hz(&self, pitch: u8) -> f32 {
        let shifted = (i32::from(pitch) + self.transpose).clamp(12, 118);
        let hz = 440.0 * 2.0_f64.powf((f64::from(shifted) - 69.0) / 12.0);
        (hz as f32).clamp(20.0, 7900.0)
    }

    pub fn step_mailbox_sound(&mut self, dt_s: f64, current_limit_a: f64) -> Option<[f32; 5]> {
        let max_a = current_limit_a.clamp(0.05, 50.0) as f32;
        if self.stop_pulse_pending {
            self.stop_pulse_pending = false;
            self.active_hz = 0.0;
            let seq = self.next_seq() as f32;
            let magic = SOUND_WIRE_MAGIC + self.injection_code() as f32;
            return Some([seq, magic, 0.0, 0.0, 0.0]);
        }
        if !self.playing || self.paused {
            self.active_hz = 0.0;
            return None;
        }

        if self.settings_dirty && self.polyphony > 1 {
            self.settings_dirty = false;
            let seq = self.next_seq() as f32;
            let packed_env = u32::from(self.attack_ms.max(2))
                | (u32::from(self.decay_ms.max(2)) << 8)
                | (u32::from(self.release_ms.max(4)) << 16);
            let peak = ((self.amplitude_a * self.volume) as f32).clamp(0.0, max_a);
            return Some([
                seq,
                SOUND_SETTINGS_MAGIC,
                packed_env as f32,
                (self.sustain as f32).clamp(0.0, 1.0),
                peak,
            ]);
        }

        let dur = self.duration_s();
        if dur <= 0.01 {
            self.stop();
            return None;
        }

        self.position_s += dt_s.clamp(0.0, 0.08) * self.rate.clamp(0.25, 4.0);
        if self.position_s >= dur {
            self.stop();
            let seq = self.next_seq() as f32;
            let magic = SOUND_WIRE_MAGIC + self.injection_code() as f32;
            return Some([seq, magic, 0.0, 0.0, 0.0]);
        }

        let cursor = self.position_s;
        let max_poly = usize::from(self.polyphony).clamp(1, MAX_VOICES);
        let base_amp = (self.amplitude_a * self.volume).clamp(0.0, f64::from(max_a));
        let inj = self.injection_code();

        let active_notes: Vec<(u16, u8, u8, f64)> = self
            .current_track()
            .map(|tr| {
                let mut found: Vec<(u16, u8, u8, f64)> = tr
                    .notes
                    .iter()
                    .filter(|n| cursor >= n.start_s && cursor < n.start_s + n.duration_s)
                    .map(|n| {
                        let rem_s =
                            ((n.start_s + n.duration_s - cursor) / self.rate.max(0.25)).max(0.008);
                        (n.id, n.pitch, n.velocity, rem_s)
                    })
                    .collect();
                found.sort_by(|a, b| b.1.cmp(&a.1));
                found.truncate(max_poly);
                found
            })
            .unwrap_or_default();

        if active_notes.is_empty() {
            self.active_hz = 0.0;
            let seq = self.next_seq() as f32;
            let magic = SOUND_WIRE_MAGIC + inj as f32;
            return Some([seq, magic, 0.0, 0.0, 0.0]);
        }

        if max_poly <= 1 {
            let (_, pitch, vel, rem_s) = active_notes[0];
            let hz = self.pitch_to_hz(pitch);
            self.active_hz = f64::from(hz);
            let vel_gain = (f64::from(vel.max(20)) / 127.0).sqrt();
            let amp = ((base_amp * vel_gain) as f32).clamp(0.0, max_a);
            let dur_us = ((rem_s * 1_000_000.0).round() as u32).clamp(15_000, SOUND_LEASE_US);
            let seq = self.next_seq() as f32;
            return Some([seq, SOUND_WIRE_MAGIC + inj as f32, hz, amp, dur_us as f32]);
        }

        let slot = self.voice_robin % active_notes.len();
        self.voice_robin = self.voice_robin.wrapping_add(1);
        let (note_id, pitch, vel, rem_s) = active_notes[slot];
        let hz = self.pitch_to_hz(pitch);
        self.active_hz = f64::from(self.pitch_to_hz(active_notes[0].1));
        let voice_scale = 1.0 / (active_notes.len() as f64).sqrt();
        let vel_gain = (f64::from(vel.max(20)) / 127.0).sqrt();
        let amp = ((base_amp * vel_gain * voice_scale) as f32).clamp(0.0, max_a);
        let dur_us = ((rem_s * 1_000_000.0).round() as u32).clamp(20_000, SOUND_LEASE_US);
        let packed = u32::from(note_id & 1023) * 16 + (slot as u32 % 4) * 4 + inj;
        let seq = self.next_seq() as f32;
        Some([
            seq,
            SOUND_VOICE_BASE + packed as f32,
            hz,
            amp,
            dur_us as f32,
        ])
    }
}
