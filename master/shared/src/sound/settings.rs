use super::{
    DrumMode, EQ_MAX_DB, EQ_MIN_DB, MidiRuntime, SoundAxisMode, SoundEffect, SpeedLinkMode,
    ToneSettings,
};
use serde_json::Value;

impl MidiRuntime {
    pub fn set_params(&mut self, params: &Value) {
        let mut retune = false;
        let mut tone_changed = false;
        if let Some(ti) = params.get("trackIndex").and_then(crate::json_number) {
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
        if let Some(mode) = params
            .get("torqueAxis")
            .and_then(Value::as_str)
            .and_then(SoundAxisMode::parse)
        {
            self.set_axis_mode(mode);
        }
        if let Some(v) = params.get("amplitudeA").and_then(crate::json_number) {
            self.amplitude_a = v.clamp(0.05, 30.0);
            self.settings_dirty = true;
        }
        if let Some(v) = params.get("rate").and_then(crate::json_number) {
            let next = v.clamp(0.25, 4.0);
            if (next - self.rate).abs() > 1e-6 {
                self.rate = next;
                if self.speed_link != SpeedLinkMode::SpeedToMusic {
                    self.effective_rate = next;
                }
                retune = true;
            }
        }
        if let Some(v) = params.get("volumePct").and_then(crate::json_number) {
            self.volume = (v / 100.0).clamp(0.0, 1.0);
            self.settings_dirty = true;
        }
        if params.get("toneReset").and_then(Value::as_bool) == Some(true) && !self.tone.is_neutral()
        {
            self.tone = ToneSettings::default();
            tone_changed = true;
        }
        if let Some(v) = params.get("bassDb").and_then(crate::json_number) {
            let next = v.clamp(EQ_MIN_DB, EQ_MAX_DB);
            if (next - self.tone.bass_db).abs() > 1e-4 {
                self.tone.bass_db = next;
                tone_changed = true;
            }
        }
        if let Some(v) = params.get("midDb").and_then(crate::json_number) {
            let next = v.clamp(EQ_MIN_DB, EQ_MAX_DB);
            if (next - self.tone.mid_db).abs() > 1e-4 {
                self.tone.mid_db = next;
                tone_changed = true;
            }
        }
        if let Some(v) = params.get("trebleDb").and_then(crate::json_number) {
            let next = v.clamp(EQ_MIN_DB, EQ_MAX_DB);
            if (next - self.tone.treble_db).abs() > 1e-4 {
                self.tone.treble_db = next;
                tone_changed = true;
            }
        }
        if let Some(fx) = params
            .get("effect")
            .and_then(Value::as_str)
            .and_then(SoundEffect::parse)
            && fx != self.tone.effect
        {
            self.tone.effect = fx;
            tone_changed = true;
        }
        if let Some(mode) = params
            .get("drumMode")
            .and_then(Value::as_str)
            .and_then(DrumMode::parse)
        {
            self.set_drum_mode(mode);
        }
        if let Some(v) = params.get("drumVolumePct").and_then(crate::json_number) {
            self.drum_volume = (v / 100.0).clamp(0.0, 1.0);
        }
        if let Some(v) = params.get("transpose").and_then(crate::json_number) {
            let next = (v.round() as i32).clamp(-24, 24);
            if next != self.transpose {
                self.transpose = next;
                retune = true;
            }
        }
        if let Some(mode) = params
            .get("speedLink")
            .and_then(Value::as_str)
            .and_then(SpeedLinkMode::parse)
        {
            self.set_speed_link(mode);
        }
        if let Some(v) = params.get("speedLinkMaxRadS").and_then(crate::json_number) {
            self.speed_link_max_rad_s = v.clamp(0.1, 20.0);
        }
        if let Some(v) = params.get("speedLinkRefRadS").and_then(crate::json_number) {
            self.speed_link_ref_rad_s = v.clamp(0.1, 20.0);
        }
        if let Some(dir) = params.get("speedLinkDirection").and_then(Value::as_str) {
            if dir.eq_ignore_ascii_case("bidirectional") {
                self.speed_link_bidirectional = true;
            } else if dir.eq_ignore_ascii_case("unidirectional") {
                self.speed_link_bidirectional = false;
            }
        } else if let Some(bi) = params
            .get("speedLinkBidirectional")
            .and_then(Value::as_bool)
        {
            self.speed_link_bidirectional = bi;
        }
        if tone_changed {
            self.mark_tone_dirty();
        }
        if retune {
            self.auto_tune_track();
            self.rebuild_drums();
        }
    }
}
