use super::MidiRuntime;
use serde_json::Value;

impl MidiRuntime {
    pub fn set_params(&mut self, params: &Value) {
        let mut retune = false;
        if let Some(ti) = params.get("trackIndex").and_then(crate::number) {
            let idx = (ti.round().max(0.0) as usize).min(self.song.tracks.len().saturating_sub(1));
            if idx != self.track_index {
                self.track_index = idx;
                self.position_s = 0.0;
                self.reset_voices();
                if self.playing {
                    self.stop_pulse_pending = true;
                    self.settings_dirty = true;
                }
                retune = true;
            }
        }
        if let Some(v) = params.get("amplitudeA").and_then(crate::number) {
            self.amplitude_a = v.clamp(0.05, 30.0);
            self.settings_dirty = true;
        }
        if let Some(v) = params.get("rate").and_then(crate::number) {
            let next = v.clamp(0.25, 4.0);
            if (next - self.rate).abs() > 1e-6 {
                self.rate = next;
                retune = true;
            }
        }
        if let Some(v) = params.get("volumePct").and_then(crate::number) {
            self.volume = (v / 100.0).clamp(0.0, 1.0);
            self.settings_dirty = true;
        }
        if let Some(v) = params.get("transpose").and_then(crate::number) {
            let next = (v.round() as i32).clamp(-24, 24);
            if next != self.transpose {
                self.transpose = next;
                retune = true;
            }
        }
        if retune {
            self.auto_tune_track();
        }
    }
}
