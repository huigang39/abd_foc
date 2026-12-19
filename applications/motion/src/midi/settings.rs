use super::{DrumMode, MidiRuntime, SpeedLinkMode};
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
        if let Some(v) = params.get("loop").and_then(Value::as_bool) {
            self.loop_enabled = v;
        }
        if let Some(ax) = params.get("torqueAxis").and_then(Value::as_str) {
            if ax.eq_ignore_ascii_case("q") {
                self.set_torque_axis(true);
            } else if ax.eq_ignore_ascii_case("d") {
                self.set_torque_axis(false);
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
                if self.speed_link != SpeedLinkMode::SpeedToMusic {
                    self.effective_rate = next;
                }
                retune = true;
            }
        }
        if let Some(v) = params.get("volumePct").and_then(crate::number) {
            self.volume = (v / 100.0).clamp(0.0, 1.0);
            self.settings_dirty = true;
        }
        if let Some(mode) = params
            .get("drumMode")
            .and_then(Value::as_str)
            .and_then(DrumMode::from_str)
        {
            self.set_drum_mode(mode);
        }
        if let Some(v) = params.get("drumVolumePct").and_then(crate::number) {
            self.drum_volume = (v / 100.0).clamp(0.0, 1.0);
        }
        if let Some(v) = params.get("transpose").and_then(crate::number) {
            let next = (v.round() as i32).clamp(-24, 24);
            if next != self.transpose {
                self.transpose = next;
                retune = true;
            }
        }
        if let Some(mode) = params
            .get("speedLink")
            .and_then(Value::as_str)
            .and_then(SpeedLinkMode::from_str)
        {
            self.set_speed_link(mode);
        }
        if let Some(v) = params.get("speedLinkMaxRadS").and_then(crate::number) {
            self.speed_link_max_rad_s = v.clamp(0.1, 20.0);
        }
        if let Some(v) = params.get("speedLinkRefRadS").and_then(crate::number) {
            self.speed_link_ref_rad_s = v.clamp(0.1, 20.0);
        }
        if let Some(dir) = params.get("speedLinkDirection").and_then(Value::as_str) {
            if dir.eq_ignore_ascii_case("bidirectional") {
                self.speed_link_bidirectional = true;
            } else if dir.eq_ignore_ascii_case("unidirectional") {
                self.speed_link_bidirectional = false;
            }
        } else if let Some(bi) = params.get("speedLinkBidirectional").and_then(Value::as_bool) {
            self.speed_link_bidirectional = bi;
        }
        if retune {
            self.auto_tune_track();
            self.rebuild_drums();
        }
    }
}
