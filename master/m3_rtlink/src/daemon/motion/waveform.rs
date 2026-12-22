use super::super::as_f64;
use serde_json::{Value, json};

#[derive(Clone, Debug)]
pub struct ParametricWaveChannel {
    pub shape: String,
    pub amplitude: f64,
    pub offset: f64,
    pub frequency_hz: f64,
    pub end_frequency_hz: f64,
    pub sweep_seconds: f64,
    pub duty_pct: f64,
    pub phase_deg: f64,
}

impl Default for ParametricWaveChannel {
    fn default() -> Self {
        Self {
            shape: "none".into(),
            amplitude: 1.0,
            offset: 0.0,
            frequency_hz: 1.0,
            end_frequency_hz: 5.0,
            sweep_seconds: 0.0,
            duty_pct: 50.0,
            phase_deg: 0.0,
        }
    }
}

impl ParametricWaveChannel {
    pub fn normalize_shape(raw: &str) -> &'static str {
        match raw.trim().to_ascii_lowercase().as_str() {
            "sine" | "sin" => "sine",
            "square" | "rect" => "square",
            "triangle" | "tri" => "triangle",
            _ => "none",
        }
    }

    pub fn update_from_json(&mut self, patch: &serde_json::Map<String, Value>) {
        if let Some(s) = patch.get("shape").and_then(Value::as_str) {
            self.shape = Self::normalize_shape(s).to_owned();
        }
        if let Some(v) = patch.get("amplitude").and_then(as_f64) {
            self.amplitude = v.max(0.0);
        }
        if let Some(v) = patch.get("offset").and_then(as_f64) {
            self.offset = v;
        }
        if let Some(v) = patch.get("frequencyHz").and_then(as_f64) {
            self.frequency_hz = v.clamp(0.01, 500.0);
        }
        if let Some(v) = patch.get("endFrequencyHz").and_then(as_f64) {
            self.end_frequency_hz = v.clamp(0.01, 500.0);
        }
        if let Some(v) = patch.get("sweepSeconds").and_then(as_f64) {
            self.sweep_seconds = v.clamp(0.0, 600.0);
        }
        if let Some(v) = patch.get("dutyPct").and_then(as_f64) {
            self.duty_pct = v.clamp(0.0, 100.0);
        }
        if let Some(v) = patch.get("phaseDeg").and_then(as_f64) {
            self.phase_deg = v.clamp(-360.0, 360.0);
        }
    }

    pub fn eval_at(&self, t_s: f64) -> Option<f64> {
        if self.shape == "none" {
            return None;
        }
        let t = t_s.max(0.0);
        let phase0 = self.phase_deg.to_radians() / std::f64::consts::TAU;
        let val = match self.shape.as_str() {
            "sine" => {
                let f0 = self.frequency_hz.max(0.01);
                let f1 = self.end_frequency_hz.max(0.01);
                let cyc = if self.sweep_seconds > 0.05 && (f1 - f0).abs() > 1e-6 {
                    let u = (t / self.sweep_seconds).fract();
                    let tau = u * self.sweep_seconds;
                    f0 * tau + 0.5 * (f1 - f0) * tau * tau / self.sweep_seconds + phase0
                } else {
                    f0 * t + phase0
                };
                self.offset + self.amplitude * (std::f64::consts::TAU * cyc).sin()
            }
            "square" => {
                let u = (self.frequency_hz.max(0.01) * t + phase0).rem_euclid(1.0);
                let duty = (self.duty_pct / 100.0).clamp(0.01, 0.99);
                self.offset
                    + if u < duty {
                        self.amplitude
                    } else {
                        -self.amplitude
                    }
            }
            "triangle" => {
                let u = (self.frequency_hz.max(0.01) * t + phase0).rem_euclid(1.0);
                let rise = (self.duty_pct / 100.0).clamp(0.0, 1.0);
                let tri = if rise <= 1e-4 {
                    1.0 - 2.0 * u
                } else if rise >= 0.9999 {
                    -1.0 + 2.0 * u
                } else if u < rise {
                    -1.0 + 2.0 * (u / rise)
                } else {
                    1.0 - 2.0 * ((u - rise) / (1.0 - rise))
                };
                self.offset + self.amplitude * tri
            }
            _ => return None,
        };
        Some(val)
    }

    pub fn to_json(&self) -> Value {
        json!({
            "shape": self.shape,
            "amplitude": self.amplitude,
            "offset": self.offset,
            "frequencyHz": self.frequency_hz,
            "endFrequencyHz": self.end_frequency_hz,
            "sweepSeconds": self.sweep_seconds,
            "dutyPct": self.duty_pct,
            "phaseDeg": self.phase_deg
        })
    }

    pub fn hash_into(&self, h: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        self.shape.hash(h);
        self.amplitude.to_bits().hash(h);
        self.offset.to_bits().hash(h);
        self.frequency_hz.to_bits().hash(h);
        self.end_frequency_hz.to_bits().hash(h);
        self.sweep_seconds.to_bits().hash(h);
        self.duty_pct.to_bits().hash(h);
        self.phase_deg.to_bits().hash(h);
    }
}
