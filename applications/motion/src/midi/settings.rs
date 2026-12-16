use super::MidiRuntime;
use serde_json::Value;

impl MidiRuntime {
    pub fn set_params(&mut self, params: &Value) {
        if let Some(ti) = params.get("trackIndex").and_then(crate::number) {
            let idx = (ti.round().max(0.0) as usize).min(self.song.tracks.len().saturating_sub(1));
            if idx != self.track_index {
                self.track_index = idx;
                self.position_s = 0.0;
            }
        }
        if let Some(ax) = params.get("torqueAxis").and_then(Value::as_str) {
            self.torque_axis = ax.eq_ignore_ascii_case("q");
        }
        if let Some(hm) = params.get("harmonics").and_then(Value::as_str) {
            self.harmonics = hm.eq_ignore_ascii_case("harmonic");
        }
        if let Some(poly) = params.get("polyphony").and_then(crate::number) {
            let p = match poly.round() as u8 {
                0 | 1 => 1,
                2 => 2,
                _ => 4,
            };
            if self.polyphony != p {
                self.polyphony = p;
                self.settings_dirty = true;
            }
        }
        if let Some(v) = params.get("attackMs").and_then(crate::number) {
            self.attack_ms = (v.round() as u8).clamp(2, 250);
            self.settings_dirty = true;
        }
        if let Some(v) = params.get("decayMs").and_then(crate::number) {
            self.decay_ms = (v.round() as u8).clamp(2, 250);
            self.settings_dirty = true;
        }
        if let Some(v) = params.get("sustain").and_then(crate::number) {
            self.sustain = v.clamp(0.0, 1.0);
            self.settings_dirty = true;
        }
        if let Some(v) = params.get("releaseMs").and_then(crate::number) {
            self.release_ms = (v.round() as u8).clamp(4, 250);
            self.settings_dirty = true;
        }
        if let Some(v) = params.get("amplitudeA").and_then(crate::number) {
            self.amplitude_a = v.clamp(0.05, 30.0);
            self.settings_dirty = true;
        }
        if let Some(v) = params.get("rate").and_then(crate::number) {
            self.rate = v.clamp(0.25, 4.0);
        }
        if let Some(v) = params.get("volumePct").and_then(crate::number) {
            self.volume = (v / 100.0).clamp(0.0, 1.0);
            self.settings_dirty = true;
        }
        if let Some(v) = params.get("transpose").and_then(crate::number) {
            self.transpose = (v.round() as i32).clamp(-24, 24);
        }
    }
}
