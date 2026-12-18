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
    voice_slots: [Option<usize>; MAX_VOICES],
    voice_dirty: [bool; MAX_VOICES],
    voice_release_pending: [bool; MAX_VOICES],
    voice_robin: usize,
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
            sequence: 1,
            settings_dirty: true,
            stop_pulse_pending: false,
            voice_slots: [None; MAX_VOICES],
            voice_dirty: [false; MAX_VOICES],
            voice_release_pending: [false; MAX_VOICES],
            voice_robin: 0,
        };
        rt.auto_tune_track();
        rt
    }
}

impl MidiRuntime {
    pub fn auto_tune_track(&mut self) {
        let prev = (
            self.torque_axis,
            self.harmonics,
            self.polyphony,
            self.attack_ms,
            self.decay_ms,
            self.sustain.to_bits(),
            self.release_ms,
        );
        // Always inject on the d-axis to avoid oscillating shaft torque and mechanical rattle.
        self.torque_axis = false;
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

        // Sweep-line peak polyphony across the active track.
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
        // Use the polyphonic synthesis protocol (min 2) so even single-voice tracks
        // receive auto-tuned ADSR envelopes and clean same-pitch re-articulation,
        // while still using full single-voice headroom (1 / sqrt(1) = 1.0).
        let polyphony = if peak_poly >= 3 { 4 } else { 2 };

        // Enable band-limited 3rd/5th harmonics when the transposed register reaches
        // low-to-mid pitches where motor fundamental radiation is weak.
        let mut pitches: Vec<u8> = track.notes.iter().map(|n| n.pitch).collect();
        pitches.sort_unstable();
        let median_pitch = pitches[pitches.len() / 2];
        let eff_min = i32::from(track.min_pitch) + self.transpose;
        let eff_median = i32::from(median_pitch) + self.transpose;
        let harmonics = eff_min < 55 || eff_median < 64;

        // Scale ADSR envelope to the effective note durations at the current playback rate.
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
            self.torque_axis,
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
        let max_a = current_limit_a.clamp(0.05, 50.0) as f32;
        if self.stop_pulse_pending {
            self.stop_pulse_pending = false;
            self.active_hz = 0.0;
            self.reset_voices();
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
            self.stop_pulse_pending = false;
            let seq = self.next_seq() as f32;
            let magic = SOUND_WIRE_MAGIC + self.injection_code() as f32;
            return Some([seq, magic, 0.0, 0.0, 0.0]);
        }

        let cursor = self.position_s;
        let max_poly = usize::from(self.polyphony).clamp(1, MAX_VOICES);
        let base_amp = (self.amplitude_a * self.volume).clamp(0.0, f64::from(max_a));
        let inj = self.injection_code();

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
                            ((n.start_s + n.duration_s - cursor) / self.rate.max(0.25)).max(0.008);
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

        // Keep sounding notes pinned to their assigned firmware voice slot so
        // chord/melody changes never shift lower voices or re-trigger attacks.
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

        // Prioritize newly triggered notes, then explicit gate-off releases,
        // then round-robin lease refreshes across occupied slots.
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
