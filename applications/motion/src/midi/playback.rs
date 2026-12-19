use super::{MidiSong, MidiTrackData};
use std::path::Path;

pub const SOUND_WIRE_MAGIC: f32 = 13_977_066.0;
pub const SOUND_VOICE_BASE: f32 = 14_000_000.0;
pub const SOUND_SETTINGS_MAGIC: f32 = 14_070_000.0;
pub const SOUND_LEASE_US: u32 = 100_000;
pub const MAX_VOICES: usize = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SpeedLinkMode {
    #[default]
    Off,
    MusicToSpeed,
    SpeedToMusic,
}

impl SpeedLinkMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::MusicToSpeed => "music_to_speed",
            Self::SpeedToMusic => "speed_to_music",
        }
    }

    pub fn from_str(value: &str) -> Option<Self> {
        if value.eq_ignore_ascii_case("off") {
            Some(Self::Off)
        } else if value.eq_ignore_ascii_case("music_to_speed") {
            Some(Self::MusicToSpeed)
        } else if value.eq_ignore_ascii_case("speed_to_music") {
            Some(Self::SpeedToMusic)
        } else {
            None
        }
    }
}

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
    pub speed_link: SpeedLinkMode,
    pub speed_link_max_rad_s: f64,
    pub speed_link_ref_rad_s: f64,
    pub speed_link_bidirectional: bool,
    pub linked_speed_rad_s: f64,
    pub effective_rate: f64,
    pub sequence: u32,
    pub settings_dirty: bool,
    pub stop_pulse_pending: bool,
    voice_slots: [Option<usize>; MAX_VOICES],
    voice_dirty: [bool; MAX_VOICES],
    voice_release_pending: [bool; MAX_VOICES],
    voice_robin: usize,
    filtered_abs_speed_rad_s: f64,
    mono_stalled_silent: bool,
}

impl Default for MidiRuntime {
    fn default() -> Self {
        let mut rt = Self {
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
            speed_link: SpeedLinkMode::Off,
            speed_link_max_rad_s: 1.5,
            speed_link_ref_rad_s: 1.0,
            speed_link_bidirectional: false,
            linked_speed_rad_s: 0.0,
            effective_rate: 1.0,
            sequence: 1,
            settings_dirty: true,
            stop_pulse_pending: false,
            voice_slots: [None; MAX_VOICES],
            voice_dirty: [false; MAX_VOICES],
            voice_release_pending: [false; MAX_VOICES],
            voice_robin: 0,
            filtered_abs_speed_rad_s: 0.0,
            mono_stalled_silent: false,
        };
        rt.auto_tune_track();
        rt
    }
}

impl MidiRuntime {
    pub fn auto_tune_track(&mut self) {
        let prev = (
            self.harmonics,
            self.polyphony,
            self.attack_ms,
            self.decay_ms,
            self.sustain.to_bits(),
            self.release_ms,
        );
        let Some(track) = self.current_track() else {
            self.harmonics = false;
            self.polyphony = 2;
            self.attack_ms = 8;
            self.decay_ms = 50;
            self.sustain = 0.78;
            self.release_ms = 60;
            self.settings_dirty = true;
            return;
        };
        if track.notes.is_empty() {
            return;
        }

        let mut edges: Vec<(f64, i8)> = Vec::with_capacity(track.notes.len() * 2);
        for n in &track.notes {
            edges.push((n.start_s, 1));
            edges.push((n.start_s + n.duration_s, -1));
        }
        edges.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let mut cur = 0i32;
        let mut peak_poly = 1u8;
        for (_, delta) in edges {
            cur += i32::from(delta);
            if cur > i32::from(peak_poly) {
                peak_poly = cur.min(MAX_VOICES as i32) as u8;
            }
        }
        let polyphony = if peak_poly >= 3 { 4 } else { 2 };

        let mut pitches: Vec<u8> = track.notes.iter().map(|n| n.pitch).collect();
        pitches.sort_unstable();
        let median_pitch = pitches[pitches.len() / 2];
        let eff_min = i32::from(track.min_pitch) + self.transpose;
        let eff_median = i32::from(median_pitch) + self.transpose;
        let harmonics = eff_min < 55 || eff_median < 64;

        let rate = self.rate.clamp(0.25, 4.0);
        let mut durs_ms: Vec<f64> = track
            .notes
            .iter()
            .map(|n| (n.duration_s / rate) * 1000.0)
            .collect();
        durs_ms.sort_by(f64::total_cmp);
        let p20_ms = durs_ms[(durs_ms.len() * 20 / 100).min(durs_ms.len() - 1)];
        let median_ms = durs_ms[durs_ms.len() / 2];
        let attack_ms = (p20_ms * 0.06).round().clamp(4.0, 14.0) as u8;
        let decay_ms = (median_ms * 0.25).round().clamp(25.0, 90.0) as u8;
        let sustain = if peak_poly >= 3 { 0.72 } else { 0.78 };
        let release_ms = (median_ms * 0.28).round().clamp(25.0, 80.0) as u8;

        self.polyphony = polyphony;
        self.harmonics = harmonics;
        self.attack_ms = attack_ms;
        self.decay_ms = decay_ms;
        self.sustain = sustain;
        self.release_ms = release_ms;

        let next = (
            self.harmonics,
            self.polyphony,
            self.attack_ms,
            self.decay_ms,
            self.sustain.to_bits(),
            self.release_ms,
        );
        if next != prev {
            self.settings_dirty = true;
        }
    }

    pub(super) fn set_torque_axis(&mut self, torque_axis: bool) {
        if self.torque_axis != torque_axis {
            self.torque_axis = torque_axis;
            for s in 0..MAX_VOICES {
                if self.voice_slots[s].is_some() {
                    self.voice_dirty[s] = true;
                }
            }
        }
    }

    pub fn set_speed_link(&mut self, mode: SpeedLinkMode) {
        if self.speed_link != mode {
            self.speed_link = mode;
            self.linked_speed_rad_s = 0.0;
            self.filtered_abs_speed_rad_s = 0.0;
            self.mono_stalled_silent = false;
            self.effective_rate = if mode == SpeedLinkMode::SpeedToMusic {
                0.0
            } else {
                self.rate
            };
        }
    }

    pub(super) fn reset_voices(&mut self) {
        self.voice_slots = [None; MAX_VOICES];
        self.voice_dirty = [false; MAX_VOICES];
        self.voice_release_pending = [false; MAX_VOICES];
        self.voice_robin = 0;
    }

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
        self.auto_tune_track();
    }

    pub fn load_path(&mut self, path: &Path) -> Result<(), String> {
        let loaded = MidiSong::load_file(path)?;
        self.stop();
        self.song = loaded;
        self.track_index = 0;
        self.position_s = 0.0;
        self.auto_tune_track();
        Ok(())
    }

    pub fn pause(&mut self) {
        if self.playing && !self.paused {
            self.paused = true;
            self.stop_pulse_pending = true;
            self.settings_dirty = true;
            self.active_hz = 0.0;
            self.linked_speed_rad_s = 0.0;
            self.filtered_abs_speed_rad_s = 0.0;
            self.mono_stalled_silent = false;
            self.effective_rate = if self.speed_link == SpeedLinkMode::SpeedToMusic {
                0.0
            } else {
                self.rate
            };
            self.reset_voices();
        }
    }

    pub fn stop(&mut self) {
        if self.playing {
            self.stop_pulse_pending = true;
        }
        self.playing = false;
        self.paused = false;
        self.position_s = 0.0;
        self.active_hz = 0.0;
        self.linked_speed_rad_s = 0.0;
        self.filtered_abs_speed_rad_s = 0.0;
        self.mono_stalled_silent = false;
        self.effective_rate = if self.speed_link == SpeedLinkMode::SpeedToMusic {
            0.0
        } else {
            self.rate
        };
        self.settings_dirty = true;
        self.reset_voices();
    }

    pub fn seek(&mut self, pos: f64) {
        let dur = self.duration_s();
        self.position_s = pos.clamp(0.0, dur.max(0.0));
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
        self.step_mailbox_sound_with_speed(dt_s, current_limit_a, None)
    }

    pub fn step_mailbox_sound_with_speed(
        &mut self,
        dt_s: f64,
        current_limit_a: f64,
        actual_speed_rad_s: Option<f64>,
    ) -> Option<[f32; 5]> {
        let max_a = current_limit_a.clamp(0.05, 50.0) as f32;
        if self.stop_pulse_pending {
            self.stop_pulse_pending = false;
            self.active_hz = 0.0;
            self.linked_speed_rad_s = 0.0;
            self.reset_voices();
            let seq = self.next_seq() as f32;
            let magic = SOUND_WIRE_MAGIC + self.injection_code() as f32;
            return Some([seq, magic, 0.0, 0.0, 0.0]);
        }
        if !self.playing || self.paused {
            self.active_hz = 0.0;
            self.linked_speed_rad_s = 0.0;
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

        let dt = dt_s.clamp(0.0, 0.08);
        let max_poly = usize::from(self.polyphony).clamp(1, MAX_VOICES);
        let inj = self.injection_code();

        let eff_rate = if self.speed_link == SpeedLinkMode::SpeedToMusic {
            let raw_abs = actual_speed_rad_s
                .filter(|v| v.is_finite())
                .map_or(0.0, f64::abs);
            let alpha = 1.0 - (-dt / 0.04).exp();
            self.filtered_abs_speed_rad_s += alpha * (raw_abs - self.filtered_abs_speed_rad_s);
            let ref_speed = self.speed_link_ref_rad_s.clamp(0.1, 20.0);
            let deadband = (ref_speed * 0.06).clamp(0.03, 0.25);
            if self.filtered_abs_speed_rad_s < deadband {
                self.effective_rate = 0.0;
                self.linked_speed_rad_s = 0.0;
                self.active_hz = 0.0;
                if max_poly <= 1 {
                    if !self.mono_stalled_silent {
                        self.mono_stalled_silent = true;
                        let seq = self.next_seq() as f32;
                        let magic = SOUND_WIRE_MAGIC + inj as f32;
                        return Some([seq, magic, 0.0, 0.0, 0.0]);
                    }
                    return None;
                }
                for s in 0..MAX_VOICES {
                    if self.voice_slots[s].is_some() {
                        self.voice_slots[s] = None;
                        self.voice_dirty[s] = false;
                        self.voice_release_pending[s] = true;
                    }
                }
                if let Some(slot) = (0..MAX_VOICES).find(|&s| self.voice_release_pending[s]) {
                    self.voice_release_pending[slot] = false;
                    let packed = (slot as u32) * 4 + inj;
                    let seq = self.next_seq() as f32;
                    return Some([seq, SOUND_VOICE_BASE + packed as f32, 0.0, 0.0, 0.0]);
                }
                return None;
            }
            self.mono_stalled_silent = false;
            ((self.filtered_abs_speed_rad_s / ref_speed) * self.rate.clamp(0.25, 4.0))
                .clamp(0.15, 4.0)
        } else {
            self.mono_stalled_silent = false;
            self.filtered_abs_speed_rad_s = 0.0;
            self.rate.clamp(0.25, 4.0)
        };
        self.effective_rate = eff_rate;

        self.position_s += dt * eff_rate;
        if self.position_s >= dur {
            self.stop();
            self.stop_pulse_pending = false;
            let seq = self.next_seq() as f32;
            let magic = SOUND_WIRE_MAGIC + self.injection_code() as f32;
            return Some([seq, magic, 0.0, 0.0, 0.0]);
        }

        let cursor = self.position_s;
        let base_amp = (self.amplitude_a * self.volume).clamp(0.0, f64::from(max_a));

        let active_notes: Vec<(usize, u16, u8, u8, f64, f64)> = self
            .current_track()
            .map(|tr| {
                let mut found: Vec<(usize, u16, u8, u8, f64, f64)> = tr
                    .notes
                    .iter()
                    .enumerate()
                    .filter(|(_, n)| cursor >= n.start_s && cursor < n.start_s + n.duration_s)
                    .map(|(idx, n)| {
                        let rem_s =
                            ((n.start_s + n.duration_s - cursor) / eff_rate.max(0.15)).max(0.008);
                        (idx, n.id, n.pitch, n.velocity, rem_s, n.start_s)
                    })
                    .collect();
                found.sort_by(|a, b| {
                    b.2.cmp(&a.2)
                        .then_with(|| b.5.total_cmp(&a.5))
                        .then_with(|| a.0.cmp(&b.0))
                });
                found.truncate(max_poly);
                found
            })
            .unwrap_or_default();

        if self.speed_link == SpeedLinkMode::MusicToSpeed {
            let raw_speed = if let Some(&(_, _, pitch, vel, _, _)) = active_notes.first() {
                let (min_p, max_p) = self
                    .current_track()
                    .map_or((48u8, 76u8), |t| (t.min_pitch, t.max_pitch));
                let span = f64::from(max_p.saturating_sub(min_p)).max(12.0);
                let pitch_norm = ((f64::from(pitch) - f64::from(min_p)) / span).clamp(0.0, 1.0);
                let vel_gain = (f64::from(vel.max(20)) / 127.0).sqrt();
                let energy = 0.65 + 0.35 * vel_gain;
                let max_speed = self.speed_link_max_rad_s.clamp(0.1, 20.0);
                if self.speed_link_bidirectional {
                    max_speed * (pitch_norm * 2.0 - 1.0) * energy
                } else {
                    max_speed * (0.2 + 0.8 * pitch_norm) * energy
                }
            } else {
                0.0
            };
            let alpha = 1.0 - (-dt / 0.06).exp();
            self.linked_speed_rad_s += alpha * (raw_speed - self.linked_speed_rad_s);
            if raw_speed == 0.0 && self.linked_speed_rad_s.abs() < 1e-3 {
                self.linked_speed_rad_s = 0.0;
            }
        } else {
            self.linked_speed_rad_s = 0.0;
        }

        if max_poly <= 1 {
            self.reset_voices();
            if active_notes.is_empty() {
                self.active_hz = 0.0;
                let seq = self.next_seq() as f32;
                let magic = SOUND_WIRE_MAGIC + inj as f32;
                return Some([seq, magic, 0.0, 0.0, 0.0]);
            }
            let (_, _, pitch, vel, rem_s, _) = active_notes[0];
            let hz = self.pitch_to_hz(pitch);
            self.active_hz = f64::from(hz);
            let vel_gain = (f64::from(vel.max(20)) / 127.0).sqrt();
            let amp = ((base_amp * vel_gain) as f32).clamp(0.0, max_a);
            let dur_us = ((rem_s * 1_000_000.0).round() as u32).clamp(15_000, SOUND_LEASE_US);
            let seq = self.next_seq() as f32;
            return Some([seq, SOUND_WIRE_MAGIC + inj as f32, hz, amp, dur_us as f32]);
        }

        for s in 0..MAX_VOICES {
            if let Some(old_idx) = self.voice_slots[s]
                && (s >= max_poly || !active_notes.iter().any(|n| n.0 == old_idx))
            {
                self.voice_slots[s] = None;
                self.voice_dirty[s] = false;
                self.voice_release_pending[s] = true;
            }
        }
        for &(idx, _, _, _, _, _) in &active_notes {
            if !self.voice_slots[..max_poly].contains(&Some(idx))
                && let Some(free) = (0..max_poly).find(|&s| self.voice_slots[s].is_none())
            {
                self.voice_slots[free] = Some(idx);
                self.voice_dirty[free] = true;
                self.voice_release_pending[free] = false;
            }
        }

        self.active_hz = active_notes
            .first()
            .map_or(0.0, |n| f64::from(self.pitch_to_hz(n.2)));

        if let Some(slot) = (0..max_poly).find(|&s| self.voice_dirty[s] && self.voice_slots[s].is_some()) {
            self.voice_dirty[slot] = false;
            return self.emit_poly_slot(slot, &active_notes, base_amp, max_a, inj);
        }
        if let Some(slot) = (0..MAX_VOICES).find(|&s| self.voice_release_pending[s]) {
            self.voice_release_pending[slot] = false;
            let packed = (slot as u32) * 4 + inj;
            let seq = self.next_seq() as f32;
            return Some([seq, SOUND_VOICE_BASE + packed as f32, 0.0, 0.0, 0.0]);
        }
        for offset in 0..max_poly {
            let slot = (self.voice_robin + offset) % max_poly;
            if self.voice_slots[slot].is_some() {
                self.voice_robin = (slot + 1) % max_poly;
                return self.emit_poly_slot(slot, &active_notes, base_amp, max_a, inj);
            }
        }
        None
    }

    fn emit_poly_slot(
        &mut self,
        slot: usize,
        active_notes: &[(usize, u16, u8, u8, f64, f64)],
        base_amp: f64,
        max_a: f32,
        inj: u32,
    ) -> Option<[f32; 5]> {
        let note_idx = self.voice_slots[slot]?;
        let &(_, note_id, pitch, vel, rem_s, _) = active_notes.iter().find(|n| n.0 == note_idx)?;
        let hz = self.pitch_to_hz(pitch);
        let voice_scale = 1.0 / (active_notes.len().max(1) as f64).sqrt();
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
