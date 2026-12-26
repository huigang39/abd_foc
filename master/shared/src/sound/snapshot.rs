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

        let (eff_harmonics, eff_attack_ms, eff_decay_ms, eff_sustain, eff_release_ms) =
            self.effective_sound_profile();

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
            "torqueAxis": self.axis_mode.as_str(),
            "harmonics": if eff_harmonics { "harmonic" } else { "sine" },
            "polyphony": self.polyphony,
            "attackMs": eff_attack_ms,
            "decayMs": eff_decay_ms,
            "sustain": eff_sustain,
            "releaseMs": eff_release_ms,
            "amplitudeA": self.amplitude_a,
            "rate": self.rate,
            "effectiveRate": self.effective_rate,
            "volumePct": (self.volume * 100.0).round(),
            "bassDb": (self.tone.bass_db * 10.0).round() / 10.0,
            "midDb": (self.tone.mid_db * 10.0).round() / 10.0,
            "trebleDb": (self.tone.treble_db * 10.0).round() / 10.0,
            "effect": self.tone.primary_effect_str(),
            "effects": self.tone.active_effect_names(),
            "voicePitch": self.tone.voice_pitch_st,
            "drumMode": self.drum_mode.as_str(),
            "drumVolumePct": (self.drum_volume * 100.0).round(),
            "hasNativeDrums": !self.song.drums.is_empty(),
            "nativeDrumCount": self.song.drums.len(),
            "drums": drums_json,
            "transpose": self.transpose,
            "velocityLink": self.velocity_link.as_str(),
            "velocityLinkMaxRadS": self.velocity_link_max_rad_s,
            "velocityLinkRefRadS": self.velocity_link_ref_rad_s,
            "velocityLinkDirection": if self.velocity_link_bidirectional { "bidirectional" } else { "unidirectional" },
            "linkedVelocityRadS": self.linked_velocity_rad_s,
            "minPitch": min_p,
            "maxPitch": max_p,
            "notes": notes_json
        })
    }

    pub fn to_fast_json(&self) -> Value {
        let (_, eff_attack_ms, eff_decay_ms, eff_sustain, eff_release_ms) =
            self.effective_sound_profile();
        json!({
            "songName": self.song.name,
            "playing": self.playing,
            "paused": self.paused,
            "loop": self.loop_enabled,
            "positionS": self.position_s,
            "durationS": self.duration_s(),
            "activeHz": self.active_hz,
            "torqueAxis": self.axis_mode.as_str(),
            "attackMs": eff_attack_ms,
            "decayMs": eff_decay_ms,
            "sustain": eff_sustain,
            "releaseMs": eff_release_ms,
            "amplitudeA": self.amplitude_a,
            "rate": self.rate,
            "effectiveRate": self.effective_rate,
            "volumePct": (self.volume * 100.0).round(),
            "bassDb": (self.tone.bass_db * 10.0).round() / 10.0,
            "midDb": (self.tone.mid_db * 10.0).round() / 10.0,
            "trebleDb": (self.tone.treble_db * 10.0).round() / 10.0,
            "effect": self.tone.primary_effect_str(),
            "effects": self.tone.active_effect_names(),
            "voicePitch": self.tone.voice_pitch_st,
            "drumMode": self.drum_mode.as_str(),
            "drumVolumePct": (self.drum_volume * 100.0).round(),
            "transpose": self.transpose,
            "velocityLink": self.velocity_link.as_str(),
            "velocityLinkMaxRadS": self.velocity_link_max_rad_s,
            "velocityLinkRefRadS": self.velocity_link_ref_rad_s,
            "velocityLinkDirection": if self.velocity_link_bidirectional { "bidirectional" } else { "unidirectional" },
            "linkedVelocityRadS": self.linked_velocity_rad_s
        })
    }
}
