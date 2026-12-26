use serde::{Deserialize, Serialize};

pub const SOUND_DRUM_BASE: f32 = 14_081_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DrumKind {
    Kick,
    Snare,
    Clap,
    ClosedHat,
    OpenHat,
    LowTom,
    HighTom,
    Rimshot,
}

impl DrumKind {
    pub fn code(self) -> u8 {
        match self {
            Self::Kick => 1,
            Self::Snare => 2,
            Self::Clap => 3,
            Self::ClosedHat => 4,
            Self::OpenHat => 5,
            Self::LowTom => 6,
            Self::HighTom => 7,
            Self::Rimshot => 8,
        }
    }

    pub fn from_code(code: u8) -> Option<Self> {
        match code {
            1 => Some(Self::Kick),
            2 => Some(Self::Snare),
            3 => Some(Self::Clap),
            4 => Some(Self::ClosedHat),
            5 => Some(Self::OpenHat),
            6 => Some(Self::LowTom),
            7 => Some(Self::HighTom),
            8 => Some(Self::Rimshot),
            _ => None,
        }
    }

    pub fn from_gm_key(key: u8) -> Option<Self> {
        match key {
            35 | 36 => Some(Self::Kick),
            38 | 40 => Some(Self::Snare),
            39 => Some(Self::Clap),
            42 | 44 | 54 | 69 | 70 | 82 => Some(Self::ClosedHat),
            46 | 49 | 51 | 52 | 53 | 55 | 57 | 59 => Some(Self::OpenHat),
            41 | 43 | 45 | 64 | 66 => Some(Self::LowTom),
            47 | 48 | 50 | 60 | 61 | 62 | 63 | 65 => Some(Self::HighTom),
            37 | 56 | 67 | 68 | 75 | 76 | 77 | 80 | 81 => Some(Self::Rimshot),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DrumMode {
    Off,
    #[default]
    Track,
    Metronome,
    Pop,
    Rnb,
    Electronic,
}

impl DrumMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Track => "track",
            Self::Metronome => "metronome",
            Self::Pop => "pop",
            Self::Rnb => "rnb",
            Self::Electronic => "electronic",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        if value.eq_ignore_ascii_case("off") {
            Some(Self::Off)
        } else if value.eq_ignore_ascii_case("track") || value.eq_ignore_ascii_case("auto") {
            Some(Self::Track)
        } else if value.eq_ignore_ascii_case("metronome") {
            Some(Self::Metronome)
        } else if value.eq_ignore_ascii_case("pop") {
            Some(Self::Pop)
        } else if value.eq_ignore_ascii_case("rnb") || value.eq_ignore_ascii_case("r&b") {
            Some(Self::Rnb)
        } else if value.eq_ignore_ascii_case("electronic") || value.eq_ignore_ascii_case("edm") {
            Some(Self::Electronic)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MidiDrumHit {
    pub kind: DrumKind,
    pub velocity: u8,
    pub start_s: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PackedDrumTrigger {
    pub kick_kind: u8,
    pub kick_amp6: u8,
    pub snare_kind: u8,
    pub snare_amp6: u8,
    pub hat_kind: u8,
    pub hat_amp6: u8,
    pub tom_kind: u8,
    pub tom_amp6: u8,
}

impl PackedDrumTrigger {
    pub fn is_empty(&self) -> bool {
        self.kick_amp6 == 0 && self.snare_amp6 == 0 && self.hat_amp6 == 0 && self.tom_amp6 == 0
    }

    pub fn merge_hit(&mut self, hit: MidiDrumHit) {
        let amp6 =
            (((f64::from(hit.velocity.max(16)) / 127.0).sqrt() * 63.0).round() as u8).clamp(1, 63);
        match hit.kind {
            DrumKind::Kick => {
                if amp6 >= self.kick_amp6 {
                    self.kick_kind = 1;
                    self.kick_amp6 = amp6;
                }
            }
            DrumKind::Snare => {
                if amp6 >= self.snare_amp6 {
                    self.snare_kind = 1;
                    self.snare_amp6 = amp6;
                }
            }
            DrumKind::Clap => {
                if amp6 >= self.snare_amp6 {
                    self.snare_kind = 2;
                    self.snare_amp6 = amp6;
                }
            }
            DrumKind::ClosedHat => {
                if amp6 >= self.hat_amp6 {
                    self.hat_kind = 1;
                    self.hat_amp6 = amp6;
                }
            }
            DrumKind::OpenHat => {
                if amp6 >= self.hat_amp6 {
                    self.hat_kind = 2;
                    self.hat_amp6 = amp6;
                }
            }
            DrumKind::LowTom => {
                if amp6 >= self.tom_amp6 {
                    self.tom_kind = 1;
                    self.tom_amp6 = amp6;
                }
            }
            DrumKind::HighTom => {
                if amp6 >= self.tom_amp6 {
                    self.tom_kind = 2;
                    self.tom_amp6 = amp6;
                }
            }
            DrumKind::Rimshot => {
                if amp6 >= self.tom_amp6 {
                    self.tom_kind = 3;
                    self.tom_amp6 = amp6;
                }
            }
        }
    }
}

pub fn pack_drum_frame(
    seq: u32,
    injection: u32,
    trigger: PackedDrumTrigger,
    duck_pct: u8,
    trigger_id: u8,
    peak_a: f32,
) -> [f32; 5] {
    let kick_byte = u32::from(trigger.kick_amp6 & 0x3f) | (u32::from(trigger.kick_kind & 3) << 6);
    let snare_byte =
        u32::from(trigger.snare_amp6 & 0x3f) | (u32::from(trigger.snare_kind & 3) << 6);
    let hat_byte = u32::from(trigger.hat_amp6 & 0x3f) | (u32::from(trigger.hat_kind & 3) << 6);
    let tom_byte = u32::from(trigger.tom_amp6 & 0x3f) | (u32::from(trigger.tom_kind & 3) << 6);
    let w0 = kick_byte | (snare_byte << 8) | (hat_byte << 16);
    let w1 = tom_byte | (u32::from(duck_pct.min(60)) << 8) | (u32::from(trigger_id) << 16);
    let wrapped_seq = if seq == 0 {
        0
    } else {
        ((seq - 1) % 16_777_200) + 1
    };
    [
        wrapped_seq as f32,
        SOUND_DRUM_BASE + (injection & 7) as f32,
        w0 as f32,
        w1 as f32,
        peak_a.max(0.0),
    ]
}

#[cfg(test)]
pub fn unpack_drum_frame(frame: [f32; 5]) -> Option<(u32, PackedDrumTrigger, u8, f32)> {
    if !(SOUND_DRUM_BASE..=SOUND_DRUM_BASE + 7.0).contains(&frame[1]) {
        return None;
    }
    let injection = (frame[1] - SOUND_DRUM_BASE).round() as u32;
    let w0 = frame[2] as u32;
    let w1 = frame[3] as u32;
    let trigger = PackedDrumTrigger {
        kick_amp6: (w0 & 0x3f) as u8,
        kick_kind: ((w0 >> 6) & 3) as u8,
        snare_amp6: ((w0 >> 8) & 0x3f) as u8,
        snare_kind: ((w0 >> 14) & 3) as u8,
        hat_amp6: ((w0 >> 16) & 0x3f) as u8,
        hat_kind: ((w0 >> 22) & 3) as u8,
        tom_amp6: (w1 & 0x3f) as u8,
        tom_kind: ((w1 >> 6) & 3) as u8,
    };
    let duck_pct = ((w1 >> 8) & 0xff) as u8;
    Some((injection, trigger, duck_pct, frame[4]))
}

pub fn generate_auto_drums(
    mode: DrumMode,
    beat_times_s: &[f64],
    duration_s: f64,
) -> Vec<MidiDrumHit> {
    if !matches!(
        mode,
        DrumMode::Metronome | DrumMode::Pop | DrumMode::Rnb | DrumMode::Electronic
    ) || duration_s <= 0.05
    {
        return Vec::new();
    }

    let fallback_beats: Vec<f64>;
    let beats: &[f64] = if beat_times_s.len() >= 2 {
        beat_times_s
    } else {
        let count = ((duration_s / 0.5).ceil() as usize).max(1) + 1;
        fallback_beats = (0..count).map(|i| i as f64 * 0.5).collect();
        &fallback_beats
    };

    let mut out = Vec::with_capacity(beats.len() * 4);
    for (beat_idx, &t0) in beats.iter().enumerate() {
        if t0 >= duration_s - 0.01 {
            break;
        }
        let step_s = beats
            .get(beat_idx + 1)
            .map(|&t1| (t1 - t0).clamp(0.15, 2.0))
            .unwrap_or(0.5);
        let beat_in_bar = beat_idx % 4;
        let bar_idx = beat_idx / 4;
        let mut push = |kind: DrumKind, vel: u8, frac: f64| {
            let t = t0 + step_s * frac;
            if t < duration_s - 0.005 {
                out.push(MidiDrumHit {
                    kind,
                    velocity: vel,
                    start_s: t,
                });
            }
        };

        match mode {
            DrumMode::Metronome => {
                if beat_in_bar == 0 {
                    push(DrumKind::Rimshot, 114, 0.0);
                } else {
                    push(DrumKind::ClosedHat, 78, 0.0);
                }
            }
            DrumMode::Pop => match beat_in_bar {
                0 => {
                    push(DrumKind::Kick, 118, 0.0);
                    push(DrumKind::ClosedHat, 82, 0.0);
                    push(DrumKind::ClosedHat, 66, 0.5);
                }
                1 => {
                    push(DrumKind::Snare, 110, 0.0);
                    push(DrumKind::ClosedHat, 84, 0.0);
                    push(DrumKind::ClosedHat, 68, 0.5);
                }
                2 => {
                    push(DrumKind::Kick, 110, 0.0);
                    push(DrumKind::ClosedHat, 80, 0.0);
                    push(DrumKind::Kick, 88, 0.5);
                    push(DrumKind::ClosedHat, 68, 0.5);
                }
                _ => {
                    push(DrumKind::Snare, 112, 0.0);
                    push(DrumKind::ClosedHat, 84, 0.0);
                    if bar_idx % 2 == 1 {
                        push(DrumKind::OpenHat, 78, 0.5);
                    } else {
                        push(DrumKind::ClosedHat, 70, 0.5);
                    }
                }
            },
            DrumMode::Rnb => {
                let odd_bar = bar_idx % 2 == 1;
                match beat_in_bar {
                    0 => {
                        push(DrumKind::Kick, 118, 0.0);
                        push(DrumKind::ClosedHat, 74, 0.0);
                        push(DrumKind::ClosedHat, 44, 0.28);
                        push(DrumKind::ClosedHat, 66, 0.56);
                        push(DrumKind::Kick, 82, 0.80);
                        push(DrumKind::ClosedHat, 46, 0.80);
                    }
                    1 => {
                        push(DrumKind::Snare, 108, 0.0);
                        push(DrumKind::Rimshot, 74, 0.0);
                        push(DrumKind::ClosedHat, 72, 0.0);
                        push(DrumKind::ClosedHat, 42, 0.28);
                        push(DrumKind::ClosedHat, 62, 0.56);
                        if odd_bar {
                            push(DrumKind::Snare, 46, 0.80);
                        }
                        push(DrumKind::ClosedHat, 48, 0.80);
                    }
                    2 => {
                        push(DrumKind::ClosedHat, 70, 0.0);
                        if odd_bar {
                            push(DrumKind::Kick, 92, 0.28);
                            push(DrumKind::ClosedHat, 44, 0.28);
                            push(DrumKind::ClosedHat, 64, 0.56);
                            push(DrumKind::Kick, 106, 0.80);
                            push(DrumKind::ClosedHat, 48, 0.80);
                        } else {
                            push(DrumKind::ClosedHat, 44, 0.28);
                            push(DrumKind::Kick, 102, 0.56);
                            push(DrumKind::ClosedHat, 64, 0.56);
                            push(DrumKind::ClosedHat, 46, 0.80);
                        }
                    }
                    _ => {
                        push(DrumKind::Snare, 110, 0.0);
                        if odd_bar {
                            push(DrumKind::Rimshot, 80, 0.0);
                        }
                        push(DrumKind::ClosedHat, 72, 0.0);
                        push(DrumKind::ClosedHat, 44, 0.28);
                        if bar_idx % 4 == 3 {
                            push(DrumKind::HighTom, 78, 0.56);
                            push(DrumKind::LowTom, 86, 0.80);
                        } else if odd_bar {
                            push(DrumKind::OpenHat, 68, 0.56);
                            push(DrumKind::Snare, 44, 0.80);
                        } else {
                            push(DrumKind::ClosedHat, 64, 0.56);
                            push(DrumKind::Rimshot, 58, 0.80);
                        }
                    }
                }
            }
            DrumMode::Electronic => {
                push(DrumKind::Kick, 122, 0.0);
                push(DrumKind::ClosedHat, 70, 0.0);
                push(DrumKind::ClosedHat, 52, 0.25);
                push(DrumKind::OpenHat, 88, 0.5);
                push(DrumKind::ClosedHat, 56, 0.75);
                if beat_in_bar == 1 || beat_in_bar == 3 {
                    push(DrumKind::Clap, 112, 0.0);
                }
                if beat_in_bar == 3 && bar_idx % 4 == 3 {
                    push(DrumKind::HighTom, 96, 0.5);
                    push(DrumKind::LowTom, 102, 0.75);
                }
            }
            DrumMode::Off | DrumMode::Track => {}
        }
    }

    out.sort_by(|a, b| a.start_s.total_cmp(&b.start_s));
    out
}
