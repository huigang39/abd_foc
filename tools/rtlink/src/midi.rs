use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;

pub const SOUND_WIRE_MAGIC: f32 = 13_977_066.0;
pub const SOUND_VOICE_BASE: f32 = 14_000_000.0;
pub const SOUND_SETTINGS_MAGIC: f32 = 14_070_000.0;
pub const SOUND_LEASE_US: u32 = 100_000;
pub const MAX_VOICES: usize = 4;

const DEMO_NOKIA_MID: &[u8] = include_bytes!("../../../assets/midi/nokia.mid");

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MidiNote {
    pub id: u16,
    pub pitch: u8,
    pub velocity: u8,
    pub start_s: f64,
    pub duration_s: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MidiTrackData {
    pub title: String,
    pub duration_s: f64,
    pub min_pitch: u8,
    pub max_pitch: u8,
    pub notes: Vec<MidiNote>,
}

impl MidiTrackData {
    pub fn build_piano_roll_canvas(&self, cursor_s: f64, playing: bool) -> Value {
        json!({
            "kind": "piano-roll",
            "title": self.title,
            "durationS": self.duration_s,
            "cursorS": cursor_s,
            "playing": playing,
            "minPitch": self.min_pitch,
            "maxPitch": self.max_pitch,
            "noteCount": self.notes.len()
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MidiSong {
    pub name: String,
    pub tracks: Vec<MidiTrackData>,
}

impl Default for MidiSong {
    fn default() -> Self {
        Self::from_bytes("Nokia Tune (示例)", DEMO_NOKIA_MID).unwrap_or_else(|_| {
            let pitches = [76u8, 74, 66, 68, 73, 71, 62, 64, 71, 69, 61, 64, 69];
            let durs = [
                0.15, 0.15, 0.30, 0.30, 0.15, 0.15, 0.30, 0.30, 0.15, 0.15, 0.30, 0.30, 0.60,
            ];
            let mut t = 0.0;
            let mut notes = Vec::with_capacity(pitches.len());
            for (i, (&p, &d)) in pitches.iter().zip(durs.iter()).enumerate() {
                notes.push(MidiNote {
                    id: (i as u16) & 1023,
                    pitch: p,
                    velocity: 108,
                    start_s: t,
                    duration_s: d * 0.92,
                });
                t += d;
            }
            Self {
                name: "Nokia Tune (示例)".into(),
                tracks: vec![MidiTrackData {
                    title: "主旋律".into(),
                    duration_s: t,
                    min_pitch: 60,
                    max_pitch: 78,
                    notes,
                }],
            }
        })
    }
}

impl MidiSong {
    pub fn load_file(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("读取 MIDI 文件失败: {e}"))?;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("song.mid")
            .to_owned();
        Self::from_bytes(&name, &bytes)
    }

    pub fn from_bytes(name: &str, bytes: &[u8]) -> Result<Self, String> {
        let smf = Smf::parse(bytes).map_err(|e| format!("解析 MIDI 格式失败: {e}"))?;
        let ppq = match smf.header.timing {
            Timing::Metrical(ticks) => f64::from(ticks.as_int().max(1)),
            Timing::Timecode(fps, sub) => f64::from(fps.as_f32()) * f64::from(sub.max(1)),
        };

        // Collect global tempo map across all tracks
        let mut tempo_events: Vec<(u64, f64)> = Vec::new();
        for track in &smf.tracks {
            let mut abs_tick = 0u64;
            for ev in track {
                abs_tick += u64::from(ev.delta.as_int());
                if let TrackEventKind::Meta(MetaMessage::Tempo(us)) = ev.kind {
                    tempo_events.push((abs_tick, f64::from(us.as_int()).max(10_000.0)));
                }
            }
        }
        tempo_events.sort_by_key(|e| e.0);

        let tick_to_seconds = |target_tick: u64| -> f64 {
            let mut cur_tick = 0u64;
            let mut cur_s = 0.0;
            let mut tempo_us = 500_000.0;
            for &(ev_tick, new_tempo) in &tempo_events {
                if ev_tick >= target_tick {
                    break;
                }
                if ev_tick > cur_tick {
                    cur_s += ((ev_tick - cur_tick) as f64 / ppq) * (tempo_us / 1_000_000.0);
                    cur_tick = ev_tick;
                }
                tempo_us = new_tempo;
            }
            if target_tick > cur_tick {
                cur_s += ((target_tick - cur_tick) as f64 / ppq) * (tempo_us / 1_000_000.0);
            }
            cur_s
        };

        let mut tracks_out = Vec::new();
        let mut all_notes_merged = Vec::new();

        for (t_idx, track) in smf.tracks.iter().enumerate() {
            let mut abs_tick = 0u64;
            let mut track_name = String::new();
            let mut active: [Option<(f64, u8)>; 128] = [None; 128];
            let mut notes = Vec::new();
            let mut note_seq = 1u16;

            for ev in track {
                abs_tick += u64::from(ev.delta.as_int());
                match ev.kind {
                    TrackEventKind::Meta(MetaMessage::TrackName(raw)) if track_name.is_empty() => {
                        track_name = String::from_utf8_lossy(raw).trim().to_owned();
                    }
                    TrackEventKind::Midi { message, .. } => {
                        let cur_s = tick_to_seconds(abs_tick);
                        match message {
                            MidiMessage::NoteOn { key, vel } => {
                                let k = key.as_int();
                                let v = vel.as_int();
                                let idx = usize::from(k.min(127));
                                if v > 0 {
                                    if let Some((st, old_v)) = active[idx].take()
                                        && cur_s > st + 0.004
                                    {
                                        notes.push(MidiNote {
                                            id: note_seq & 1023,
                                            pitch: k,
                                            velocity: old_v,
                                            start_s: st,
                                            duration_s: cur_s - st,
                                        });
                                        note_seq = note_seq.wrapping_add(1).max(1);
                                    }
                                    active[idx] = Some((cur_s, v));
                                } else if let Some((st, old_v)) = active[idx].take()
                                    && cur_s > st + 0.004
                                {
                                    notes.push(MidiNote {
                                        id: note_seq & 1023,
                                        pitch: k,
                                        velocity: old_v,
                                        start_s: st,
                                        duration_s: cur_s - st,
                                    });
                                    note_seq = note_seq.wrapping_add(1).max(1);
                                }
                            }
                            MidiMessage::NoteOff { key, .. } => {
                                let k = key.as_int();
                                let idx = usize::from(k.min(127));
                                if let Some((st, old_v)) = active[idx].take()
                                    && cur_s > st + 0.004
                                {
                                    notes.push(MidiNote {
                                        id: note_seq & 1023,
                                        pitch: k,
                                        velocity: old_v,
                                        start_s: st,
                                        duration_s: cur_s - st,
                                    });
                                    note_seq = note_seq.wrapping_add(1).max(1);
                                }
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }

            if !notes.is_empty() {
                notes.sort_by(|a, b| a.start_s.total_cmp(&b.start_s));
                let duration_s = notes
                    .iter()
                    .map(|n| n.start_s + n.duration_s)
                    .fold(0.2, f64::max);
                let min_p = notes.iter().map(|n| n.pitch).min().unwrap_or(48);
                let max_p = notes.iter().map(|n| n.pitch).max().unwrap_or(72);
                let title = if track_name.is_empty() {
                    format!("轨道 {} ({} 音符)", t_idx + 1, notes.len())
                } else {
                    format!("{} ({} 音符)", track_name, notes.len())
                };
                all_notes_merged.extend(notes.iter().cloned());
                tracks_out.push(MidiTrackData {
                    title,
                    duration_s,
                    min_pitch: min_p,
                    max_pitch: max_p,
                    notes,
                });
            }
        }

        if tracks_out.is_empty() {
            return Err("MIDI 文件中未找到可播放的音符轨道".into());
        }
        if tracks_out.len() > 1 {
            all_notes_merged.sort_by(|a, b| a.start_s.total_cmp(&b.start_s));
            for (idx, n) in all_notes_merged.iter_mut().enumerate() {
                n.id = ((idx as u16) + 1) & 1023;
            }
            let dur = all_notes_merged
                .iter()
                .map(|n| n.start_s + n.duration_s)
                .fold(0.2, f64::max);
            let min_p = all_notes_merged.iter().map(|n| n.pitch).min().unwrap_or(48);
            let max_p = all_notes_merged.iter().map(|n| n.pitch).max().unwrap_or(72);
            tracks_out.insert(
                0,
                MidiTrackData {
                    title: format!("全部合奏 ({} 音符)", all_notes_merged.len()),
                    duration_s: dur,
                    min_pitch: min_p,
                    max_pitch: max_p,
                    notes: all_notes_merged,
                },
            );
        }

        Ok(Self {
            name: name.to_owned(),
            tracks: tracks_out,
        })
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

    /// Advances playback clock and emits `HostMailbox.values[10..14]` when active or stopping.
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
        let max_poly = usize::from(self.polyphony.clamp(1, 4));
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
            return Some([
                seq,
                SOUND_WIRE_MAGIC + inj as f32,
                hz,
                amp,
                dur_us as f32,
            ]);
        }

        // Round-robin refresh active polyphonic voices (each voice leased up to 100 ms)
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

    pub fn to_full_json(&self) -> Value {
        let track_opts: Vec<Value> = self
            .song
            .tracks
            .iter()
            .enumerate()
            .map(|(idx, tr)| {
                json!({
                    "value": idx,
                    "label": tr.title
                })
            })
            .collect();
        let (dur_s, min_p, max_p, notes_json) = if let Some(tr) = self.current_track() {
            let arr: Vec<Value> = tr
                .notes
                .iter()
                .take(4096)
                .map(|n| {
                    json!([
                        n.pitch,
                        (n.start_s * 1000.0).round() / 1000.0,
                        (n.duration_s * 1000.0).round() / 1000.0,
                        n.velocity
                    ])
                })
                .collect();
            (tr.duration_s, tr.min_pitch, tr.max_pitch, arr)
        } else {
            (0.0, 48, 72, Vec::new())
        };

        json!({
            "songName": self.song.name,
            "trackIndex": self.track_index,
            "trackOptions": track_opts,
            "playing": self.playing,
            "paused": self.paused,
            "positionS": self.position_s,
            "durationS": dur_s,
            "activeHz": self.active_hz,
            "torqueAxis": if self.torque_axis { "q" } else { "d" },
            "harmonics": if self.harmonics { "harmonic" } else { "sine" },
            "polyphony": self.polyphony,
            "attackMs": self.attack_ms,
            "decayMs": self.decay_ms,
            "sustain": self.sustain,
            "releaseMs": self.release_ms,
            "amplitudeA": self.amplitude_a,
            "rate": self.rate,
            "volumePct": (self.volume * 100.0).round(),
            "transpose": self.transpose,
            "minPitch": min_p,
            "maxPitch": max_p,
            "notes": notes_json
        })
    }

    pub fn to_fast_json(&self) -> Value {
        json!({
            "songName": self.song.name,
            "playing": self.playing,
            "paused": self.paused,
            "positionS": self.position_s,
            "durationS": self.duration_s(),
            "activeHz": self.active_hz
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_nokia_midi_parses_and_emits_valid_mailbox_frames() {
        let mut rt = MidiRuntime::default();
        assert!(!rt.song.tracks.is_empty());
        assert!(rt.duration_s() > 1.0);
        rt.playing = true;

        // First step emits polyphonic ADSR envelope settings (`14070000`)
        let env = rt.step_mailbox_sound(0.01, 5.0).expect("envelope frame");
        assert_eq!(env[1], SOUND_SETTINGS_MAGIC);
        assert!(env[4] <= 5.0);

        // Next step emits an active polyphonic voice frame (`14000000..=14016383`)
        let voice = rt.step_mailbox_sound(0.02, 5.0).expect("voice frame");
        assert!((14_000_000.0..=14_016_383.0).contains(&voice[1]));
        assert!(voice[2] >= 20.0 && voice[2] <= 8000.0);
    }
}
