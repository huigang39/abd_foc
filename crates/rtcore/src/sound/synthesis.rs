#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct Synthesis {
    pub attack_ms: u8,
    pub decay_ms: u8,
    pub sustain: f32,
    pub release_ms: u8,
    pub polyphony: u8,
    pub equalizer_db: [f32; 8],
}

pub const EQUALIZER_HZ: [f32; 8] = [65.4, 130.8, 261.6, 523.3, 1046.5, 2093.0, 4186.0, 8000.0];

impl Default for Synthesis {
    fn default() -> Self {
        Self { attack_ms: 8, decay_ms: 50, sustain: 0.8, release_ms: 60,
            polyphony: 4, equalizer_db: [0.0; 8] }
    }
}

impl Synthesis {
    pub fn validate(self) -> Result<(), String> {
        if self.attack_ms < 2 || self.decay_ms < 2 || self.release_ms < 4
            || !self.sustain.is_finite() || !(0.0..=1.0).contains(&self.sustain)
            || !(1..=4).contains(&self.polyphony)
            || self.equalizer_db.iter().any(|v| !v.is_finite() || !(-12.0..=12.0).contains(v))
        { return Err("MIDI 包络或频响参数超出范围。".into()); }
        Ok(())
    }

    pub fn gain(self, frequency_hz: f32) -> f32 {
        let index = EQUALIZER_HZ.partition_point(|hz| *hz < frequency_hz);
        let db = if index == 0 { self.equalizer_db[0] }
        else if index == EQUALIZER_HZ.len() { self.equalizer_db[index - 1] }
        else {
            let fraction = (frequency_hz / EQUALIZER_HZ[index - 1]).ln()
                / (EQUALIZER_HZ[index] / EQUALIZER_HZ[index - 1]).ln();
            self.equalizer_db[index - 1] + fraction * (self.equalizer_db[index] - self.equalizer_db[index - 1])
        };
        10.0f32.powf(db / 20.0)
    }

    pub fn packed_envelope(self) -> u32 {
        self.attack_ms as u32 | ((self.decay_ms as u32) << 8) | ((self.release_ms as u32) << 16)
    }
}
