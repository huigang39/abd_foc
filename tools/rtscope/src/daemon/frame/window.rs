use super::*;

impl RtscopeDaemonState {
    pub(super) fn trigger_window(&self) -> (f64, f64, Value, String) {
        let latest_t = self.samples.back().map(|r| r[0]).unwrap_or(0.0);
        let eff_trig_ch = if !self.trigger_channel.is_empty() {
            self.trigger_channel.clone()
        } else {
            self.visible_channels.first().cloned().unwrap_or_default()
        };

        let (t_min, t_max, trigger_marker) = if self.trigger_mode == "single" {
            if let Some(t_hit) = self.single_triggered_at {
                let lo = (t_hit - self.window_s * 0.30).max(0.0);
                let hi = lo + self.window_s;
                (
                    lo,
                    hi,
                    json!({
                        "t": t_hit,
                        "level": self.trigger_level,
                        "channel": eff_trig_ch,
                        "locked": true,
                        "state": if self.paused { "captured" } else { "capturing" }
                    }),
                )
            } else {
                let lo = (latest_t - self.window_s).max(0.0);
                (
                    lo,
                    lo + self.window_s,
                    json!({
                        "level": self.trigger_level,
                        "channel": eff_trig_ch,
                        "locked": false,
                        "state": if self.single_armed { "armed" } else { "idle" }
                    }),
                )
            }
        } else if self.trigger_mode == "normal" && !eff_trig_ch.is_empty() {
            if let Some(t_cross) = self.find_recent_trigger_crossing(&eff_trig_ch, latest_t) {
                let lo = (t_cross - self.window_s * 0.25).max(0.0);
                let hi = lo + self.window_s;
                (
                    lo,
                    hi,
                    json!({
                        "t": t_cross,
                        "level": self.trigger_level,
                        "channel": eff_trig_ch,
                        "locked": true,
                        "state": "trig"
                    }),
                )
            } else {
                let lo = (latest_t - self.window_s).max(0.0);
                (
                    lo,
                    lo + self.window_s,
                    json!({
                        "level": self.trigger_level,
                        "channel": eff_trig_ch,
                        "locked": false,
                        "state": "wait"
                    }),
                )
            }
        } else {
            let lo = (latest_t - self.window_s).max(0.0);
            (lo, latest_t.max(lo + 1e-3), Value::Null)
        };

        (t_min, t_max, trigger_marker, eff_trig_ch)
    }
}
