use super::*;

pub(super) struct ChannelStats {
    pub(super) mode: String,
    direction: &'static str,
    requested_hz: Option<f64>,
    count: u64,
    first_s: Option<f64>,
    last_s: f64,
    latest: f64,
    sum: f64,
    sum_sq: f64,
    min: f64,
    max: f64,
}

impl ChannelStats {
    pub(super) fn new(
        mode: impl Into<String>,
        direction: &'static str,
        requested_hz: Option<f64>,
    ) -> Self {
        Self {
            mode: mode.into(),
            direction,
            requested_hz,
            count: 0,
            first_s: None,
            last_s: 0.0,
            latest: f64::NAN,
            sum: 0.0,
            sum_sq: 0.0,
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
        }
    }

    pub(super) fn push(&mut self, t_s: f64, v: f64) {
        if !v.is_finite() {
            return;
        }
        if self.first_s.is_none() {
            self.first_s = Some(t_s);
        }
        self.last_s = t_s;
        self.count += 1;
        self.latest = v;
        self.sum += v;
        self.sum_sq += v * v;
        self.min = self.min.min(v);
        self.max = self.max.max(v);
    }

    pub(super) fn to_json(&self, total_s: f64) -> Value {
        let actual_hz = if self.count > 1 {
            let span = (self.last_s - self.first_s.unwrap_or(0.0)).max(1e-6);
            (self.count - 1) as f64 / span
        } else if self.count == 1 && total_s > 0.0 {
            1.0 / total_s
        } else {
            0.0
        };
        if self.count == 0 {
            return json!({
                "direction": self.direction,
                "mode": self.mode,
                "requestedHz": self.requested_hz,
                "actualHz": 0.0,
                "count": 0
            });
        }
        let n = self.count as f64;
        json!({
            "direction": self.direction,
            "mode": self.mode,
            "requestedHz": self.requested_hz,
            "actualHz": (actual_hz * 100.0).round() / 100.0,
            "count": self.count,
            "latest": self.latest,
            "mean": self.sum / n,
            "min": self.min,
            "max": self.max,
            "rms": (self.sum_sq / n).sqrt(),
            "peakToPeak": self.max - self.min
        })
    }
}
