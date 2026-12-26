use super::drums::{DrumKind, MidiDrumHit};
use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;

const DEMO_NOKIA_MID: &[u8] = include_bytes!("nokia.mid");

fn wire_note_id(seq: u16) -> u16 {
    ((seq.saturating_sub(1)) % 1023) + 1
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MidiNote {
    pub id: u16,
    pub pitch: u8,
    pub velocity: u8,
    pub start_s: f64,
    pub duration_s: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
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
#[serde(rename_all = "camelCase")]
pub struct MidiSong {
    pub name: String,
    pub tracks: Vec<MidiTrackData>,
    #[serde(default)]
    pub drums: Vec<MidiDrumHit>,
    #[serde(default)]
    pub beat_times_s: Vec<f64>,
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
                    id: wire_note_id((i as u16) + 1),
                    pitch: p,
                    velocity: 108,
                    start_s: t,
                    duration_s: d * 0.92,
                });
                t += d;
            }
            let beat_count = ((t / 0.5).ceil() as usize).max(1) + 1;
            let beat_times_s = (0..beat_count).map(|i| i as f64 * 0.5).collect();
            Self {
                name: "Nokia Tune (示例)".into(),
                tracks: vec![MidiTrackData {
                    title: "主旋律".into(),
                    duration_s: t,
                    min_pitch: 60,
                    max_pitch: 78,
                    notes,
                }],
                drums: Vec::new(),
                beat_times_s,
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
        let timeline = super::tempo::TempoMap::new(ppq, tempo_events);

        let mut tracks_out = Vec::new();
        let mut all_notes_merged = Vec::new();
        let mut drums_out: Vec<MidiDrumHit> = Vec::new();
        let mut max_tick = 0u64;

        for (t_idx, track) in smf.tracks.iter().enumerate() {
            let mut abs_tick = 0u64;
            let mut track_name = String::new();
            let mut active: [Option<(f64, u8)>; 128] = [None; 128];
            let mut notes = Vec::new();
            let mut note_seq = 1u16;

            for ev in track {
                abs_tick += u64::from(ev.delta.as_int());
                if abs_tick > max_tick {
                    max_tick = abs_tick;
                }
                match ev.kind {
                    TrackEventKind::Meta(MetaMessage::TrackName(raw)) if track_name.is_empty() => {
                        track_name = String::from_utf8_lossy(raw).trim().to_owned();
                    }
                    TrackEventKind::Midi { channel, message } => {
                        let cur_s = timeline.seconds_at(abs_tick);
                        if channel.as_int() == 9 {
                            if let MidiMessage::NoteOn { key, vel } = message {
                                let v = vel.as_int();
                                if v > 0
                                    && let Some(kind) = DrumKind::from_gm_key(key.as_int())
                                {
                                    drums_out.push(MidiDrumHit {
                                        kind,
                                        velocity: v,
                                        start_s: cur_s,
                                    });
                                }
                            }
                            continue;
                        }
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
                                            id: wire_note_id(note_seq),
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
                                        id: wire_note_id(note_seq),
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
                                        id: wire_note_id(note_seq),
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

        drums_out.sort_by(|a, b| a.start_s.total_cmp(&b.start_s));

        if tracks_out.is_empty() {
            if drums_out.is_empty() {
                return Err("MIDI 文件中未找到可播放的音符轨道".into());
            }
            let drum_dur = drums_out.last().map_or(0.5, |d| d.start_s + 0.25).max(0.5);
            tracks_out.push(MidiTrackData {
                title: format!("鼓轨 ({} 记)", drums_out.len()),
                duration_s: drum_dur,
                min_pitch: 48,
                max_pitch: 72,
                notes: Vec::new(),
            });
        } else if tracks_out.len() > 1 {
            all_notes_merged.sort_by(|a, b| a.start_s.total_cmp(&b.start_s));
            for (idx, n) in all_notes_merged.iter_mut().enumerate() {
                n.id = wire_note_id((idx as u16).wrapping_add(1));
            }
            let dur = all_notes_merged
                .iter()
                .map(|n| n.start_s + n.duration_s)
                .chain(drums_out.last().map(|d| d.start_s + 0.25))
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

        let max_dur = tracks_out.iter().map(|t| t.duration_s).fold(0.2, f64::max);
        let beat_ticks = ppq.max(1.0);
        let max_beats = (((max_tick as f64 / beat_ticks).ceil() as usize) + 4).min(8192);
        let mut beat_times_s = Vec::with_capacity(max_beats.min(512));
        for b in 0..max_beats {
            let t = timeline.seconds_at((b as f64 * beat_ticks).round() as u64);
            if t > max_dur + 0.05 && beat_times_s.len() >= 2 {
                break;
            }
            beat_times_s.push(t);
        }

        Ok(Self {
            name: name.to_owned(),
            tracks: tracks_out,
            drums: drums_out,
            beat_times_s,
        })
    }

    pub fn from_notes(name: String, raw_notes: Vec<(u8, f64, f64, u8)>) -> Self {
        let mut notes: Vec<MidiNote> = raw_notes
            .into_iter()
            .filter(|&(_, s, d, _)| s.is_finite() && d.is_finite() && s >= 0.0)
            .map(|(pitch, start_s, dur_s, vel)| MidiNote {
                id: 1,
                pitch: pitch.clamp(21, 108),
                velocity: vel.clamp(1, 127),
                start_s: start_s.max(0.0),
                duration_s: dur_s.clamp(0.04, 30.0),
            })
            .collect();
        notes.sort_by(|a, b| {
            a.start_s
                .total_cmp(&b.start_s)
                .then_with(|| a.pitch.cmp(&b.pitch))
        });
        for (idx, n) in notes.iter_mut().enumerate() {
            n.id = wire_note_id((idx as u16).wrapping_add(1));
        }
        let max_end = notes
            .iter()
            .map(|n| n.start_s + n.duration_s)
            .fold(0.0_f64, f64::max);
        let duration_s = (max_end + 0.5).max(4.0);
        let min_pitch = notes
            .iter()
            .map(|n| n.pitch)
            .min()
            .map_or(48, |p| p.min(52));
        let max_pitch = notes
            .iter()
            .map(|n| n.pitch)
            .max()
            .map_or(76, |p| p.max(76));
        let beat_count = ((duration_s / 0.5).ceil() as usize).clamp(2, 8192);
        let beat_times_s = (0..beat_count).map(|i| i as f64 * 0.5).collect();
        Self {
            name,
            tracks: vec![MidiTrackData {
                title: format!("编辑轨道 ({} 音符)", notes.len()),
                duration_s,
                min_pitch,
                max_pitch,
                notes,
            }],
            drums: Vec::new(),
            beat_times_s,
        }
    }
}
