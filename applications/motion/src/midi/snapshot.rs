use super::MidiRuntime;
use serde_json::{Value, json};

impl MidiRuntime {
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

        let drums_json: Vec<Value> = self
            .effective_drums()
            .iter()
            .take(4096)
            .map(|d| {
                json!([
                    d.kind.code(),
                    (d.start_s * 1000.0).round() / 1000.0,
                    d.velocity
                ])
            })
            .collect();

        json!({
            "songName": self.song.name,
            "trackIndex": self.track_index,
            "trackOptions": track_opts,
            "playing": self.playing,
            "paused": self.paused,
            "loop": self.loop_enabled,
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
            "effectiveRate": self.effective_rate,
            "volumePct": (self.volume * 100.0).round(),
            "drumMode": self.drum_mode.as_str(),
            "drumVolumePct": (self.drum_volume * 100.0).round(),
            "hasNativeDrums": !self.song.drums.is_empty(),
            "nativeDrumCount": self.song.drums.len(),
            "drums": drums_json,
            "transpose": self.transpose,
            "speedLink": self.speed_link.as_str(),
            "speedLinkMaxRadS": self.speed_link_max_rad_s,
            "speedLinkRefRadS": self.speed_link_ref_rad_s,
            "speedLinkDirection": if self.speed_link_bidirectional { "bidirectional" } else { "unidirectional" },
            "linkedSpeedRadS": self.linked_speed_rad_s,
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
            "loop": self.loop_enabled,
            "positionS": self.position_s,
            "durationS": self.duration_s(),
            "activeHz": self.active_hz,
            "speedLink": self.speed_link.as_str(),
            "effectiveRate": self.effective_rate,
            "linkedSpeedRadS": self.linked_speed_rad_s
        })
    }
}
