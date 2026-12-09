pub const CAPABILITY: u32 = 1 << 22;
pub const WIRE_MAGIC: f32 = 13977066.0;
pub const LEASE_US: u32 = 100_000;
pub const UPDATE_HZ: f64 = 500.0;
pub const VOICES: usize = 4;
pub const EQUALIZER_HZ: [f32; 8] = [65.4, 130.8, 261.6, 523.3, 1046.5, 2093.0, 4186.0, 8000.0];

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct Synthesis {
    pub attack_ms: u8,
    pub decay_ms: u8,
    pub sustain: f32,
    pub release_ms: u8,
    pub polyphony: u8,
    pub equalizer_db: [f32; 8],
}

impl Default for Synthesis {
    fn default() -> Self {
        Self {
            attack_ms: 8,
            decay_ms: 50,
            sustain: 0.8,
            release_ms: 60,
            polyphony: 4,
            equalizer_db: [0.0; 8],
        }
    }
}

impl Synthesis {
    pub fn validate(self) -> Result<(), String> {
        if self.attack_ms < 2
            || self.decay_ms < 2
            || self.release_ms < 4
            || !self.sustain.is_finite()
            || !(0.0..=1.0).contains(&self.sustain)
            || !(1..=4).contains(&self.polyphony)
            || self
                .equalizer_db
                .iter()
                .any(|v| !v.is_finite() || !(-12.0..=12.0).contains(v))
        {
            return Err("MIDI 包络或频响参数超出范围".into());
        }
        Ok(())
    }

    pub fn gain(self, frequency_hz: f32) -> f32 {
        let index = EQUALIZER_HZ.partition_point(|hz| *hz < frequency_hz);
        let db = if index == 0 {
            self.equalizer_db[0]
        } else if index == EQUALIZER_HZ.len() {
            self.equalizer_db[index - 1]
        } else {
            let fraction = (frequency_hz / EQUALIZER_HZ[index - 1]).ln()
                / (EQUALIZER_HZ[index] / EQUALIZER_HZ[index - 1]).ln();
            self.equalizer_db[index - 1]
                + fraction * (self.equalizer_db[index] - self.equalizer_db[index - 1])
        };
        10.0f32.powf(db / 20.0)
    }

    pub fn packed_envelope(self) -> u32 {
        self.attack_ms as u32 | ((self.decay_ms as u32) << 8) | ((self.release_ms as u32) << 16)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct Injection {
    pub torque_axis: bool,
    pub harmonics: bool,
}

impl Injection {
    pub fn code(self) -> u8 {
        self.torque_axis as u8 | ((self.harmonics as u8) << 1)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub struct Tone {
    pub voice: u8,
    pub note_id: u16,
    pub polyphonic: bool,
    pub synthesis: Option<Synthesis>,
    pub injection: Injection,
    pub sequence: u32,
    pub frequency_hz: f32,
    pub amplitude_a: f32,
    pub duration_us: u32,
}

impl Tone {
    pub fn validate(self) -> Result<(), String> {
        if let Some(settings) = self.synthesis {
            settings.validate()?;
        }
        if self.voice >= VOICES as u8
            || self.note_id > 1023
            || self.sequence > 16_777_215
            || !self.frequency_hz.is_finite()
            || !(0.0..=8000.0).contains(&self.frequency_hz)
            || !self.amplitude_a.is_finite()
            || self.amplitude_a < 0.0
            || self.duration_us > LEASE_US
            || self.synthesis.is_none()
                && self.amplitude_a > 0.0
                && (self.frequency_hz < 8.0 || self.duration_us == 0)
        {
            return Err("MIDI 指令超出范围".into());
        }
        Ok(())
    }

    pub fn write_values(self, values: &mut [f32; 15]) -> Result<(), String> {
        self.validate()?;
        values[10] = self.sequence as f32;
        if let Some(settings) = self.synthesis {
            values[11] = 14_070_000.0;
            values[12] = settings.packed_envelope() as f32;
            values[13] = settings.sustain;
            values[14] = self.amplitude_a;
            return Ok(());
        }
        values[11] = if self.polyphonic {
            14_000_000.0
                + (self.note_id as u32 * 16 + self.voice as u32 * 4 + self.injection.code() as u32)
                    as f32
        } else {
            WIRE_MAGIC + self.injection.code() as f32
        };
        values[12] = self.frequency_hz;
        values[13] = self.amplitude_a;
        values[14] = self.duration_us as f32;
        Ok(())
    }
}
