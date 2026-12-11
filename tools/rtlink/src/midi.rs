use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MidiNote {
    pub pitch: u8,
    pub velocity: u8,
    pub start_s: f64,
    pub duration_s: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MidiTrackData {
    pub title: String,
    pub duration_s: f64,
    pub notes: Vec<MidiNote>,
}

impl Default for MidiTrackData {
    fn default() -> Self {
        // Built-in test arpeggio so users can preview excitation immediately before loading a .mid file
        let pitches = [60u8, 64, 67, 72, 67, 64, 62, 65, 69, 74, 71, 67, 60];
        let mut notes = Vec::with_capacity(pitches.len());
        for (i, &p) in pitches.iter().enumerate() {
            notes.push(MidiNote {
                pitch: p,
                velocity: 100,
                start_s: (i as f64) * 0.25,
                duration_s: 0.22,
            });
        }
        Self {
            title: "内置测试音阶 (C-G-C)".into(),
            duration_s: (pitches.len() as f64) * 0.25 + 0.2,
            notes,
        }
    }
}

impl MidiTrackData {
    pub fn load_file(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("读取 MIDI 文件失败: {e}"))?;
        let smf = Smf::parse(&bytes).map_err(|e| format!("解析 MIDI 格式失败: {e}"))?;
        let ppq = match smf.header.timing {
            Timing::Metrical(ticks) => f64::from(ticks.as_int().max(1)),
            Timing::Timecode(fps, sub) => f64::from(fps.as_f32()) * f64::from(sub.max(1)),
        };

        let mut tempo_us_per_qn = 500_000.0; // 120 BPM default
        let mut raw_events: Vec<(u64, bool, u8, u8, Option<f64>)> = Vec::new();
        for track in &smf.tracks {
            let mut abs_tick = 0u64;
            for ev in track {
                abs_tick += u64::from(ev.delta.as_int());
                match ev.kind {
                    TrackEventKind::Meta(MetaMessage::Tempo(us)) => {
                        raw_events.push((abs_tick, false, 0, 0, Some(f64::from(us.as_int()))));
                    }
                    TrackEventKind::Midi { message, .. } => match message {
                        MidiMessage::NoteOn { key, vel } => {
                            let v = vel.as_int();
                            raw_events.push((abs_tick, v > 0, key.as_int(), v, None));
                        }
                        MidiMessage::NoteOff { key, .. } => {
                            raw_events.push((abs_tick, false, key.as_int(), 0, None));
                        }
                        _ => {}
                    },
                    _ => {}
                }
            }
        }
        raw_events.sort_by_key(|e| e.0);

        let mut cur_tick = 0u64;
        let mut cur_time_s = 0.0;
        let mut active: [Option<(f64, u8)>; 128] = [None; 128];
        let mut notes = Vec::new();

        for (tick, is_on, key, vel, tempo_change) in raw_events {
            let dt_ticks = (tick - cur_tick) as f64;
            cur_time_s += (dt_ticks / ppq) * (tempo_us_per_qn / 1_000_000.0);
            cur_tick = tick;
            if let Some(new_tempo) = tempo_change {
                tempo_us_per_qn = new_tempo.max(10_000.0);
                continue;
            }
            let idx = (key as usize).min(127);
            if is_on {
                if let Some((start, old_vel)) = active[idx].take()
                    && cur_time_s > start + 0.005
                {
                    notes.push(MidiNote {
                        pitch: key,
                        velocity: old_vel,
                        start_s: start,
                        duration_s: cur_time_s - start,
                    });
                }
                active[idx] = Some((cur_time_s, vel));
            } else if let Some((start, old_vel)) = active[idx].take()
                && cur_time_s > start + 0.005
            {
                notes.push(MidiNote {
                    pitch: key,
                    velocity: old_vel,
                    start_s: start,
                    duration_s: cur_time_s - start,
                });
            }
        }
        notes.sort_by(|a, b| a.start_s.total_cmp(&b.start_s));
        let duration_s = notes
            .iter()
            .map(|n| n.start_s + n.duration_s)
            .fold(0.5, f64::max);
        let title = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("midi.mid")
            .to_owned();
        Ok(Self {
            title,
            duration_s,
            notes,
        })
    }

    pub fn active_frequency_hz(&self, cursor_s: f64) -> Option<f64> {
        self.notes
            .iter()
            .rev()
            .find(|n| cursor_s >= n.start_s && cursor_s <= n.start_s + n.duration_s)
            .map(|n| 440.0 * 2.0_f64.powf((f64::from(n.pitch) - 69.0) / 12.0))
    }

    /// Emit generic `rtui/v1` `vector_canvas` 2D primitives for the scrolling piano roll!
    pub fn build_piano_roll_canvas(&self, cursor_s: f64, playing: bool) -> Value {
        let width = 720.0;
        let height = 168.0;
        let key_w = 42.0;
        let roll_w = width - key_w - 12.0;
        let window_s = 4.0;
        let t_min = (cursor_s - 0.8).max(0.0);
        let t_max = t_min + window_s;

        let min_pitch = self.notes.iter().map(|n| n.pitch).min().unwrap_or(55).saturating_sub(2).max(24);
        let max_pitch = (self.notes.iter().map(|n| n.pitch).max().unwrap_or(76) + 2).min(108).max(min_pitch + 12);
        let span_pitch = f64::from(max_pitch - min_pitch + 1);
        let lane_h = ((height - 20.0) / span_pitch).clamp(4.0, 14.0);

        let mut primitives = vec![
            json!({"kind": "rect", "x": 0.0, "y": 0.0, "w": width, "h": height, "radius": 8.0, "fill": "#F8FAFC", "stroke": "#E2E8F0", "strokeWidth": 1.0}),
            json!({"kind": "rect", "x": 0.0, "y": 0.0, "w": key_w, "h": height, "radius": 6.0, "fill": "#FFFFFF", "stroke": "#E2E8F0", "strokeWidth": 1.0}),
        ];

        // Piano keyboard strip on left
        for p in min_pitch..=max_pitch {
            let row = f64::from(max_pitch - p);
            let y = 10.0 + row * lane_h;
            let is_black = matches!(p % 12, 1 | 3 | 6 | 8 | 10);
            primitives.push(json!({
                "kind": "rect",
                "x": 2.0,
                "y": y,
                "w": if is_black { key_w * 0.65 } else { key_w - 4.0 },
                "h": (lane_h - 0.8).max(2.0),
                "radius": 1.5,
                "fill": if is_black { "#334155" } else { "#FFFFFF" },
                "stroke": "#CBD5E1",
                "strokeWidth": 0.5
            }));
            if p % 12 == 0 {
                primitives.push(json!({
                    "kind": "text",
                    "x": key_w - 6.0,
                    "y": y + lane_h * 0.78,
                    "align": "right",
                    "text": format!("C{}", (p / 12) as i32 - 1),
                    "color": "#64748B",
                    "size": 9.5
                }));
            }
        }

        // Visible note bars
        for n in &self.notes {
            let end_s = n.start_s + n.duration_s;
            if end_s < t_min || n.start_s > t_max || n.pitch < min_pitch || n.pitch > max_pitch {
                continue;
            }
            let x0 = key_w + 6.0 + ((n.start_s - t_min) / window_s).clamp(0.0, 1.0) * roll_w;
            let x1 = key_w + 6.0 + ((end_s - t_min) / window_s).clamp(0.0, 1.0) * roll_w;
            let row = f64::from(max_pitch - n.pitch);
            let y = 10.0 + row * lane_h;
            let active = cursor_s >= n.start_s && cursor_s <= end_s;
            primitives.push(json!({
                "kind": "rect",
                "x": x0,
                "y": y + 0.5,
                "w": (x1 - x0).max(3.0),
                "h": (lane_h - 1.2).max(2.5),
                "radius": 2.5,
                "fill": if active { "#6366F1" } else { "#93C5FD" }
            }));
        }

        // Playhead line
        let play_x = key_w + 6.0 + ((cursor_s - t_min) / window_s).clamp(0.0, 1.0) * roll_w;
        primitives.push(json!({
            "kind": "line",
            "x1": play_x, "y1": 6.0,
            "x2": play_x, "y2": height - 6.0,
            "stroke": if playing { "#EF4444" } else { "#64748B" },
            "strokeWidth": 1.8
        }));

        json!({
            "kind": "vector_canvas",
            "id": "midi.piano_roll",
            "viewBox": [0.0, 0.0, width, height],
            "height": height,
            "primitives": primitives
        })
    }
}
