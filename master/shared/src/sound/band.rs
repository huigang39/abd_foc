use super::audio_stream::{AudioTrack, SOUND_PCM_SAMPLE_RATE_HZ, decode_audio_file};
use super::drums::{DrumKind, MidiDrumHit, PackedDrumTrigger, pack_drum_frame};
use super::playback::{
    MAX_VOICES, PackedChordVoice, SOUND_LEASE_US, VOICE_ROLE_BASS, VOICE_ROLE_HARMONY,
    VOICE_ROLE_MELODY, pack_chord_frame,
};
use super::tempo::TempoMap;
use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;

pub const BAND_TRACK_COUNT: usize = 5;
pub const BAND_ALL_TRACKS_MASK: u8 = 0x1F;
pub const BAND_MIN_BPM: f64 = 40.0;
pub const BAND_MAX_BPM: f64 = 240.0;
pub const BAND_MAX_BARS: u16 = 64;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BandRole {
    Drums,
    Bass,
    Guitar,
    #[default]
    Keys,
    Vocal,
}

impl BandRole {
    pub const ALL: [Self; BAND_TRACK_COUNT] = [
        Self::Drums,
        Self::Bass,
        Self::Guitar,
        Self::Keys,
        Self::Vocal,
    ];

    pub const fn index(self) -> usize {
        match self {
            Self::Drums => 0,
            Self::Bass => 1,
            Self::Guitar => 2,
            Self::Keys => 3,
            Self::Vocal => 4,
        }
    }

    pub const fn bit(self) -> u8 {
        1u8 << (self.index() as u8)
    }

    pub const fn from_index(idx: usize) -> Option<Self> {
        match idx {
            0 => Some(Self::Drums),
            1 => Some(Self::Bass),
            2 => Some(Self::Guitar),
            3 => Some(Self::Keys),
            4 => Some(Self::Vocal),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Drums => "drums",
            Self::Bass => "bass",
            Self::Guitar => "guitar",
            Self::Keys => "keys",
            Self::Vocal => "vocal",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Drums => "鼓组",
            Self::Bass => "贝斯",
            Self::Guitar => "吉他",
            Self::Keys => "键盘",
            Self::Vocal => "人声",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "drums" | "drum" => Some(Self::Drums),
            "bass" => Some(Self::Bass),
            "guitar" | "gtr" => Some(Self::Guitar),
            "keys" | "key" | "keyboard" | "piano" => Some(Self::Keys),
            "vocal" | "vocals" | "voice" => Some(Self::Vocal),
            _ => None,
        }
    }

    pub const fn default_pitch_range(self) -> (u8, u8) {
        match self {
            Self::Drums => (36, 60),
            Self::Bass => (28, 55),
            Self::Guitar => (40, 76),
            Self::Keys => (48, 84),
            Self::Vocal => (48, 76),
        }
    }

    pub const fn default_volume(self) -> f64 {
        match self {
            Self::Drums => 0.90,
            Self::Bass => 0.92,
            Self::Guitar => 0.82,
            Self::Keys => 0.74,
            Self::Vocal => 1.12,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BandPreset {
    AcousticKit,
    ElectronicKit,
    RockKit,
    FingerBass,
    SlapBass,
    SynthBass,
    ElectricDrive,
    CleanGuitar,
    PowerChord,
    #[default]
    ElectricPiano,
    Organ,
    SynthLead,
    Choir,
    BrightVocal,
    WarmVocal,
    RobotVocal,
}

impl BandPreset {
    pub const DRUM_OPTIONS: [Self; 3] = [Self::AcousticKit, Self::RockKit, Self::ElectronicKit];
    pub const BASS_OPTIONS: [Self; 3] = [Self::FingerBass, Self::SlapBass, Self::SynthBass];
    pub const GUITAR_OPTIONS: [Self; 3] =
        [Self::ElectricDrive, Self::CleanGuitar, Self::PowerChord];
    pub const KEYS_OPTIONS: [Self; 3] = [Self::ElectricPiano, Self::Organ, Self::SynthLead];
    pub const VOCAL_OPTIONS: [Self; 4] = [
        Self::BrightVocal,
        Self::WarmVocal,
        Self::Choir,
        Self::RobotVocal,
    ];

    pub const fn default_for(role: BandRole) -> Self {
        match role {
            BandRole::Drums => Self::RockKit,
            BandRole::Bass => Self::FingerBass,
            BandRole::Guitar => Self::ElectricDrive,
            BandRole::Keys => Self::ElectricPiano,
            BandRole::Vocal => Self::BrightVocal,
        }
    }

    pub const fn options_for(role: BandRole) -> &'static [Self] {
        match role {
            BandRole::Drums => &Self::DRUM_OPTIONS,
            BandRole::Bass => &Self::BASS_OPTIONS,
            BandRole::Guitar => &Self::GUITAR_OPTIONS,
            BandRole::Keys => &Self::KEYS_OPTIONS,
            BandRole::Vocal => &Self::VOCAL_OPTIONS,
        }
    }

    pub const fn role(self) -> BandRole {
        match self {
            Self::AcousticKit | Self::ElectronicKit | Self::RockKit => BandRole::Drums,
            Self::FingerBass | Self::SlapBass | Self::SynthBass => BandRole::Bass,
            Self::ElectricDrive | Self::CleanGuitar | Self::PowerChord => BandRole::Guitar,
            Self::ElectricPiano | Self::Organ | Self::SynthLead => BandRole::Keys,
            Self::Choir | Self::BrightVocal | Self::WarmVocal | Self::RobotVocal => BandRole::Vocal,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AcousticKit => "acoustic_kit",
            Self::ElectronicKit => "electronic_kit",
            Self::RockKit => "rock_kit",
            Self::FingerBass => "finger_bass",
            Self::SlapBass => "slap_bass",
            Self::SynthBass => "synth_bass",
            Self::ElectricDrive => "electric_drive",
            Self::CleanGuitar => "clean_guitar",
            Self::PowerChord => "power_chord",
            Self::ElectricPiano => "electric_piano",
            Self::Organ => "organ",
            Self::SynthLead => "synth_lead",
            Self::Choir => "choir",
            Self::BrightVocal => "bright_vocal",
            Self::WarmVocal => "warm_vocal",
            Self::RobotVocal => "robot_vocal",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::AcousticKit => "原声套鼓",
            Self::ElectronicKit => "电子鼓机",
            Self::RockKit => "摇滚重鼓",
            Self::FingerBass => "指弹贝斯",
            Self::SlapBass => "拍弦贝斯",
            Self::SynthBass => "合成贝斯",
            Self::ElectricDrive => "失真电吉他",
            Self::CleanGuitar => "清音吉他",
            Self::PowerChord => "强力和弦",
            Self::ElectricPiano => "电钢琴",
            Self::Organ => "摇滚风琴",
            Self::SynthLead => "合成主音",
            Self::Choir => "人声合唱",
            Self::BrightVocal => "清亮女声",
            Self::WarmVocal => "醇厚男声",
            Self::RobotVocal => "电音人声",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "acoustic_kit" | "acoustic" => Some(Self::AcousticKit),
            "electronic_kit" | "electronic" | "edm" => Some(Self::ElectronicKit),
            "rock_kit" | "rock" => Some(Self::RockKit),
            "finger_bass" | "finger" => Some(Self::FingerBass),
            "slap_bass" | "slap" => Some(Self::SlapBass),
            "synth_bass" | "synth" => Some(Self::SynthBass),
            "electric_drive" | "drive" | "electric" | "overdrive" => Some(Self::ElectricDrive),
            "clean_guitar" | "clean" => Some(Self::CleanGuitar),
            "power_chord" | "power" => Some(Self::PowerChord),
            "electric_piano" | "ep" | "piano" => Some(Self::ElectricPiano),
            "organ" => Some(Self::Organ),
            "synth_lead" | "lead" | "pad" => Some(Self::SynthLead),
            "choir" => Some(Self::Choir),
            "bright_vocal" | "bright" | "soprano" | "female" | "vocal_lead" => {
                Some(Self::BrightVocal)
            }
            "warm_vocal" | "warm" | "male" | "tenor" | "baritone" => Some(Self::WarmVocal),
            "robot_vocal" | "robot" | "vocoder" | "talkbox" => Some(Self::RobotVocal),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VocalArticulation {
    pub onset_s: f64,
    pub trans_tau_s: f64,
    pub locus: [(f64, f64); 4],
    pub nucleus: [(f64, f64); 4],
    pub coda: [(f64, f64); 4],
    pub cons_oral_gain: f32,
    pub nasal_onset: f32,
    pub nasal_sustain: f32,
    pub burst_gain: f32,
    pub burst_hz: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VocalVowel {
    #[default]
    A,
    E,
    I,
    O,
    U,
    La,
    Na,
    Da,
    Ya,
    Wa,
}

impl VocalVowel {
    pub const ALL: [Self; 10] = [
        Self::A,
        Self::E,
        Self::I,
        Self::O,
        Self::U,
        Self::La,
        Self::Na,
        Self::Da,
        Self::Ya,
        Self::Wa,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::A => "a",
            Self::E => "e",
            Self::I => "i",
            Self::O => "o",
            Self::U => "u",
            Self::La => "la",
            Self::Na => "na",
            Self::Da => "da",
            Self::Ya => "ya",
            Self::Wa => "wa",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::A => "啊 a",
            Self::E => "诶 e",
            Self::I => "衣 i",
            Self::O => "哦 o",
            Self::U => "乌 u",
            Self::La => "啦 la",
            Self::Na => "呐 na",
            Self::Da => "哒 da",
            Self::Ya => "呀 ya",
            Self::Wa => "哇 wa",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "a" | "ah" | "ha" | "啊" | "哈" => Some(Self::A),
            "e" | "eh" | "ei" | "ai" | "诶" | "唉" => Some(Self::E),
            "i" | "ee" | "yi" | "li" | "ni" | "mi" | "衣" | "伊" => Some(Self::I),
            "o" | "oh" | "ou" | "ao" | "哦" | "噢" => Some(Self::O),
            "u" | "oo" | "wu" | "lu" | "mu" | "乌" | "呜" => Some(Self::U),
            "la" | "le" | "lo" | "啦" => Some(Self::La),
            "na" | "ma" | "ne" | "me" | "no" | "mo" | "呐" | "嘛" => Some(Self::Na),
            "da" | "ba" | "ta" | "pa" | "ga" | "ka" | "哒" | "吧" => Some(Self::Da),
            "ya" | "ia" | "ye" | "yo" | "呀" => Some(Self::Ya),
            "wa" | "ua" | "wo" | "uo" | "哇" => Some(Self::Wa),
            _ => None,
        }
    }

    pub fn articulation(self, scale: f64) -> VocalArticulation {
        let raw = match self {
            Self::A => VocalArticulation {
                onset_s: 0.018,
                trans_tau_s: 0.022,
                locus: [
                    (520.0, 94.0),
                    (1380.0, 124.0),
                    (2500.0, 164.0),
                    (3260.0, 205.0),
                ],
                nucleus: [
                    (750.0, 86.0),
                    (1190.0, 106.0),
                    (2540.0, 152.0),
                    (3280.0, 195.0),
                ],
                coda: [
                    (710.0, 90.0),
                    (1240.0, 112.0),
                    (2520.0, 158.0),
                    (3260.0, 200.0),
                ],
                cons_oral_gain: 0.86,
                nasal_onset: 0.10,
                nasal_sustain: 0.07,
                burst_gain: 0.09,
                burst_hz: 1650.0,
            },
            Self::E => VocalArticulation {
                onset_s: 0.018,
                trans_tau_s: 0.022,
                locus: [
                    (540.0, 84.0),
                    (1680.0, 118.0),
                    (2520.0, 162.0),
                    (3320.0, 205.0),
                ],
                nucleus: [
                    (495.0, 74.0),
                    (1920.0, 110.0),
                    (2620.0, 154.0),
                    (3380.0, 198.0),
                ],
                coda: [
                    (420.0, 70.0),
                    (2090.0, 115.0),
                    (2740.0, 160.0),
                    (3420.0, 205.0),
                ],
                cons_oral_gain: 0.86,
                nasal_onset: 0.08,
                nasal_sustain: 0.06,
                burst_gain: 0.09,
                burst_hz: 2100.0,
            },
            Self::I => VocalArticulation {
                onset_s: 0.022,
                trans_tau_s: 0.024,
                locus: [
                    (280.0, 62.0),
                    (2380.0, 114.0),
                    (3080.0, 160.0),
                    (3520.0, 205.0),
                ],
                nucleus: [
                    (305.0, 64.0),
                    (2290.0, 116.0),
                    (3020.0, 162.0),
                    (3500.0, 205.0),
                ],
                coda: [
                    (320.0, 68.0),
                    (2220.0, 120.0),
                    (2960.0, 166.0),
                    (3460.0, 210.0),
                ],
                cons_oral_gain: 0.84,
                nasal_onset: 0.10,
                nasal_sustain: 0.07,
                burst_gain: 0.08,
                burst_hz: 2650.0,
            },
            Self::O => VocalArticulation {
                onset_s: 0.020,
                trans_tau_s: 0.024,
                locus: [
                    (560.0, 86.0),
                    (960.0, 106.0),
                    (2460.0, 162.0),
                    (3220.0, 202.0),
                ],
                nucleus: [
                    (515.0, 76.0),
                    (875.0, 94.0),
                    (2460.0, 152.0),
                    (3210.0, 195.0),
                ],
                coda: [
                    (445.0, 72.0),
                    (805.0, 92.0),
                    (2410.0, 156.0),
                    (3190.0, 200.0),
                ],
                cons_oral_gain: 0.88,
                nasal_onset: 0.09,
                nasal_sustain: 0.07,
                burst_gain: 0.07,
                burst_hz: 1150.0,
            },
            Self::U => VocalArticulation {
                onset_s: 0.024,
                trans_tau_s: 0.026,
                locus: [
                    (295.0, 62.0),
                    (740.0, 92.0),
                    (2260.0, 155.0),
                    (3150.0, 200.0),
                ],
                nucleus: [
                    (335.0, 66.0),
                    (825.0, 96.0),
                    (2330.0, 155.0),
                    (3180.0, 198.0),
                ],
                coda: [
                    (350.0, 70.0),
                    (855.0, 100.0),
                    (2350.0, 160.0),
                    (3180.0, 202.0),
                ],
                cons_oral_gain: 0.84,
                nasal_onset: 0.11,
                nasal_sustain: 0.08,
                burst_gain: 0.07,
                burst_hz: 950.0,
            },
            Self::La => VocalArticulation {
                onset_s: 0.040,
                trans_tau_s: 0.024,
                locus: [
                    (330.0, 70.0),
                    (1060.0, 114.0),
                    (2720.0, 164.0),
                    (3360.0, 205.0),
                ],
                nucleus: [
                    (755.0, 86.0),
                    (1210.0, 106.0),
                    (2550.0, 152.0),
                    (3290.0, 195.0),
                ],
                coda: [
                    (715.0, 90.0),
                    (1260.0, 112.0),
                    (2530.0, 156.0),
                    (3270.0, 200.0),
                ],
                cons_oral_gain: 0.60,
                nasal_onset: 0.24,
                nasal_sustain: 0.07,
                burst_gain: 0.08,
                burst_hz: 1850.0,
            },
            Self::Na => VocalArticulation {
                onset_s: 0.046,
                trans_tau_s: 0.025,
                locus: [
                    (275.0, 80.0),
                    (1490.0, 148.0),
                    (2520.0, 182.0),
                    (3260.0, 212.0),
                ],
                nucleus: [
                    (745.0, 86.0),
                    (1215.0, 106.0),
                    (2540.0, 152.0),
                    (3280.0, 195.0),
                ],
                coda: [
                    (705.0, 90.0),
                    (1250.0, 112.0),
                    (2520.0, 158.0),
                    (3260.0, 200.0),
                ],
                cons_oral_gain: 0.34,
                nasal_onset: 0.62,
                nasal_sustain: 0.11,
                burst_gain: 0.06,
                burst_hz: 1600.0,
            },
            Self::Da => VocalArticulation {
                onset_s: 0.018,
                trans_tau_s: 0.020,
                locus: [
                    (290.0, 78.0),
                    (1740.0, 124.0),
                    (2690.0, 164.0),
                    (3350.0, 205.0),
                ],
                nucleus: [
                    (755.0, 86.0),
                    (1195.0, 105.0),
                    (2550.0, 152.0),
                    (3290.0, 195.0),
                ],
                coda: [
                    (715.0, 90.0),
                    (1235.0, 110.0),
                    (2530.0, 156.0),
                    (3270.0, 200.0),
                ],
                cons_oral_gain: 0.16,
                nasal_onset: 0.22,
                nasal_sustain: 0.06,
                burst_gain: 0.35,
                burst_hz: 2450.0,
            },
            Self::Ya => VocalArticulation {
                onset_s: 0.048,
                trans_tau_s: 0.034,
                locus: [
                    (295.0, 64.0),
                    (2320.0, 114.0),
                    (3040.0, 160.0),
                    (3490.0, 205.0),
                ],
                nucleus: [
                    (760.0, 86.0),
                    (1210.0, 106.0),
                    (2550.0, 152.0),
                    (3290.0, 195.0),
                ],
                coda: [
                    (720.0, 90.0),
                    (1260.0, 112.0),
                    (2530.0, 156.0),
                    (3270.0, 200.0),
                ],
                cons_oral_gain: 0.82,
                nasal_onset: 0.09,
                nasal_sustain: 0.07,
                burst_gain: 0.07,
                burst_hz: 2500.0,
            },
            Self::Wa => VocalArticulation {
                onset_s: 0.048,
                trans_tau_s: 0.034,
                locus: [
                    (315.0, 66.0),
                    (745.0, 94.0),
                    (2260.0, 156.0),
                    (3170.0, 200.0),
                ],
                nucleus: [
                    (755.0, 86.0),
                    (1180.0, 105.0),
                    (2540.0, 152.0),
                    (3280.0, 195.0),
                ],
                coda: [
                    (710.0, 90.0),
                    (1215.0, 110.0),
                    (2520.0, 156.0),
                    (3260.0, 200.0),
                ],
                cons_oral_gain: 0.80,
                nasal_onset: 0.10,
                nasal_sustain: 0.07,
                burst_gain: 0.06,
                burst_hz: 1050.0,
            },
        };
        let s = scale.clamp(0.75, 1.35);
        let s_hi = 1.0 + (s - 1.0) * 0.78;
        let map_f = |arr: [(f64, f64); 4]| -> [(f64, f64); 4] {
            [
                ((arr[0].0 * s).clamp(180.0, 1400.0), arr[0].1),
                ((arr[1].0 * s).clamp(480.0, 3400.0), arr[1].1),
                ((arr[2].0 * s_hi).clamp(1400.0, 4600.0), arr[2].1),
                ((arr[3].0 * s_hi).clamp(2200.0, 5400.0), arr[3].1),
            ]
        };
        VocalArticulation {
            locus: map_f(raw.locus),
            nucleus: map_f(raw.nucleus),
            coda: map_f(raw.coda),
            burst_hz: (raw.burst_hz * s_hi).clamp(600.0, 4500.0),
            ..raw
        }
    }

    pub fn formants(self, scale: f64) -> [(f64, f64, f64); 3] {
        let art = self.articulation(scale);
        [
            (art.nucleus[0].0, art.nucleus[0].1, 1.00),
            (art.nucleus[1].0, art.nucleus[1].1, 0.76),
            (art.nucleus[2].0, art.nucleus[2].1, 0.42),
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BandNote {
    pub pitch: u8,
    pub start_beat: f64,
    pub duration_beat: f64,
    pub velocity: u8,
    #[serde(default)]
    pub vowel: VocalVowel,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BandDrumHit {
    pub kind: DrumKind,
    pub start_beat: f64,
    pub velocity: u8,
}

#[derive(Clone, Debug)]
pub struct BandVocalClip {
    pub name: String,
    pub path: Option<String>,
    pub sample_rate_hz: u32,
    pub duration_s: f64,
    pub offset_s: f64,
    pub gain: f64,
    pub ulaw_samples: Vec<u8>,
    pub waveform_peaks: Vec<u8>,
}

impl BandVocalClip {
    pub fn from_audio_track(track: AudioTrack) -> Self {
        Self {
            name: track.name,
            path: track.path,
            sample_rate_hz: track.sample_rate_hz.max(8000),
            duration_s: track.duration_s.max(0.0),
            offset_s: 0.0,
            gain: 1.0,
            ulaw_samples: track.ulaw_samples,
            waveform_peaks: track.waveform_peaks,
        }
    }

    pub fn load_path(path: &Path) -> Result<Self, String> {
        let track = decode_audio_file(path)?;
        Ok(Self::from_audio_track(track))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BandTrack {
    pub role: BandRole,
    pub preset: BandPreset,
    pub volume: f64,
    pub mute: bool,
    pub solo: bool,
    #[serde(default)]
    pub octave_shift: i8,
    #[serde(default)]
    pub motor_target: Option<u8>,
    #[serde(default)]
    pub notes: Vec<BandNote>,
    #[serde(default)]
    pub drum_hits: Vec<BandDrumHit>,
}

impl BandTrack {
    pub fn new(role: BandRole) -> Self {
        Self {
            role,
            preset: BandPreset::default_for(role),
            volume: role.default_volume(),
            mute: false,
            solo: false,
            octave_shift: 0,
            motor_target: None,
            notes: Vec::new(),
            drum_hits: Vec::new(),
        }
    }

    pub fn sort_events(&mut self) {
        self.notes.sort_by(|a, b| {
            a.start_beat
                .total_cmp(&b.start_beat)
                .then_with(|| a.pitch.cmp(&b.pitch))
        });
        self.drum_hits.sort_by(|a, b| {
            a.start_beat
                .total_cmp(&b.start_beat)
                .then_with(|| a.kind.code().cmp(&b.kind.code()))
        });
    }

    pub fn pitch_bounds(&self) -> (u8, u8) {
        let (def_lo, def_hi) = self.role.default_pitch_range();
        if self.notes.is_empty() {
            return (def_lo, def_hi);
        }
        let lo = self
            .notes
            .iter()
            .map(|n| n.pitch)
            .min()
            .unwrap_or(def_lo)
            .min(def_lo);
        let hi = self
            .notes
            .iter()
            .map(|n| n.pitch)
            .max()
            .unwrap_or(def_hi)
            .max(def_hi);
        (lo, hi)
    }

    pub fn event_count(&self) -> usize {
        if self.role == BandRole::Drums {
            self.drum_hits.len()
        } else {
            self.notes.len()
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BandProject {
    #[serde(default = "default_band_version")]
    pub version: u32,
    pub name: String,
    pub bpm: f64,
    #[serde(default = "default_beats_per_bar")]
    pub beats_per_bar: u8,
    pub bars: u16,
    pub tracks: [BandTrack; BAND_TRACK_COUNT],
    #[serde(default)]
    pub vocal_clip_path: Option<String>,
    #[serde(default)]
    pub vocal_clip_offset_s: f64,
    #[serde(default = "default_vocal_clip_gain")]
    pub vocal_clip_gain: f64,
    #[serde(skip)]
    pub vocal_clip: Option<BandVocalClip>,
}

fn default_band_version() -> u32 {
    1
}

fn default_beats_per_bar() -> u8 {
    4
}

fn default_vocal_clip_gain() -> f64 {
    1.0
}

impl Default for BandProject {
    fn default() -> Self {
        Self::demo("rock")
    }
}

impl BandProject {
    pub fn empty(name: impl Into<String>, bpm: f64, bars: u16) -> Self {
        Self {
            version: 1,
            name: name.into(),
            bpm: bpm.clamp(BAND_MIN_BPM, BAND_MAX_BPM),
            beats_per_bar: 4,
            bars: bars.clamp(1, BAND_MAX_BARS),
            tracks: [
                BandTrack::new(BandRole::Drums),
                BandTrack::new(BandRole::Bass),
                BandTrack::new(BandRole::Guitar),
                BandTrack::new(BandRole::Keys),
                BandTrack::new(BandRole::Vocal),
            ],
            vocal_clip_path: None,
            vocal_clip_offset_s: 0.0,
            vocal_clip_gain: 1.0,
            vocal_clip: None,
        }
    }

    pub fn track(&self, role: BandRole) -> &BandTrack {
        &self.tracks[role.index()]
    }

    pub fn track_mut(&mut self, role: BandRole) -> &mut BandTrack {
        &mut self.tracks[role.index()]
    }

    pub fn total_beats(&self) -> f64 {
        f64::from(self.bars.max(1)) * f64::from(self.beats_per_bar.max(1))
    }

    pub fn beat_to_s(&self, beat: f64) -> f64 {
        beat * (60.0 / self.bpm.clamp(BAND_MIN_BPM, BAND_MAX_BPM))
    }

    pub fn s_to_beat(&self, seconds: f64) -> f64 {
        seconds * (self.bpm.clamp(BAND_MIN_BPM, BAND_MAX_BPM) / 60.0)
    }

    pub fn duration_s(&self) -> f64 {
        let grid_s = self.beat_to_s(self.total_beats());
        let clip_end = self
            .vocal_clip
            .as_ref()
            .map_or(0.0, |c| (c.offset_s + c.duration_s).max(0.0));
        grid_s.max(clip_end).max(0.5)
    }

    pub fn any_solo(&self) -> bool {
        self.tracks.iter().any(|t| t.solo)
    }

    pub fn is_track_audible(&self, role: BandRole) -> bool {
        let t = self.track(role);
        if self.any_solo() {
            t.solo && !t.mute && t.volume > 1e-4
        } else {
            !t.mute && t.volume > 1e-4
        }
    }

    pub fn effective_track_mask(&self) -> u8 {
        let mut mask = 0u8;
        for role in BandRole::ALL {
            if self.is_track_audible(role) {
                mask |= role.bit();
            }
        }
        mask
    }

    pub fn set_vocal_clip(&mut self, clip: Option<BandVocalClip>) {
        if let Some(mut c) = clip {
            c.offset_s = c.offset_s.clamp(0.0, 600.0);
            c.gain = c.gain.clamp(0.0, 2.0);
            self.vocal_clip_path = c.path.clone();
            self.vocal_clip_offset_s = c.offset_s;
            self.vocal_clip_gain = c.gain;
            self.vocal_clip = Some(c);
        } else {
            self.vocal_clip_path = None;
            self.vocal_clip_offset_s = 0.0;
            self.vocal_clip_gain = 1.0;
            self.vocal_clip = None;
        }
    }

    pub fn toggle_drum_step(&mut self, kind: DrumKind, step_16th: usize, velocity: u8) -> bool {
        let max_steps = usize::from(self.bars.max(1)) * usize::from(self.beats_per_bar.max(1)) * 4;
        if step_16th >= max_steps {
            return false;
        }
        let target_beat = step_16th as f64 * 0.25;
        let hits = &mut self.track_mut(BandRole::Drums).drum_hits;
        if let Some(pos) = hits
            .iter()
            .position(|h| h.kind == kind && (h.start_beat - target_beat).abs() < 0.08)
        {
            hits.remove(pos);
            return false;
        }
        hits.push(BandDrumHit {
            kind,
            start_beat: target_beat,
            velocity: velocity.clamp(20, 127),
        });
        self.track_mut(BandRole::Drums).sort_events();
        true
    }

    pub fn apply_drum_pattern(&mut self, pattern: &str) {
        let bars = usize::from(self.bars.max(1));
        let bpb = usize::from(self.beats_per_bar.max(1));
        let mut hits = Vec::new();
        let mut add = |bar: usize, step: usize, kind: DrumKind, velocity: u8| {
            let beat = (bar * bpb) as f64 + (step as f64) * 0.25;
            hits.push(BandDrumHit {
                kind,
                start_beat: beat,
                velocity,
            });
        };
        match pattern.trim().to_ascii_lowercase().as_str() {
            "clear" | "none" | "off" => {}
            "rock" => {
                for bar in 0..bars {
                    for s in (0..16).step_by(2) {
                        let is_open = bar % 2 == 1 && s == 14;
                        add(
                            bar,
                            s,
                            if is_open {
                                DrumKind::OpenHat
                            } else {
                                DrumKind::ClosedHat
                            },
                            if s % 4 == 0 { 92 } else { 72 },
                        );
                    }
                    add(bar, 0, DrumKind::Kick, 122);
                    add(bar, 4, DrumKind::Snare, 118);
                    add(bar, 6, DrumKind::Kick, 96);
                    add(bar, 8, DrumKind::Kick, 114);
                    add(bar, 10, DrumKind::Kick, 102);
                    add(bar, 12, DrumKind::Snare, 120);
                    if bar + 1 == bars || bar % 4 == 3 {
                        add(bar, 13, DrumKind::HighTom, 96);
                        add(bar, 14, DrumKind::HighTom, 104);
                        add(bar, 15, DrumKind::LowTom, 114);
                    }
                }
            }
            "pop" => {
                for bar in 0..bars {
                    for s in (0..16).step_by(2) {
                        add(
                            bar,
                            s,
                            DrumKind::ClosedHat,
                            if s % 4 == 0 { 86 } else { 68 },
                        );
                    }
                    add(bar, 0, DrumKind::Kick, 118);
                    add(bar, 4, DrumKind::Snare, 112);
                    add(bar, 8, DrumKind::Kick, 112);
                    add(bar, 10, DrumKind::Kick, 92);
                    add(bar, 12, DrumKind::Snare, 114);
                    if bar % 2 == 1 {
                        add(bar, 14, DrumKind::OpenHat, 82);
                    }
                }
            }
            "funk" | "rnb" => {
                for bar in 0..bars {
                    for s in 0..16 {
                        if s % 2 == 0 {
                            add(
                                bar,
                                s,
                                DrumKind::ClosedHat,
                                if s % 4 == 0 { 88 } else { 64 },
                            );
                        } else if s == 3 || s == 11 {
                            add(bar, s, DrumKind::ClosedHat, 50);
                        }
                    }
                    add(bar, 0, DrumKind::Kick, 120);
                    add(bar, 3, DrumKind::Kick, 90);
                    add(bar, 4, DrumKind::Snare, 114);
                    add(bar, 4, DrumKind::Clap, 88);
                    add(bar, 7, DrumKind::Snare, 56);
                    add(bar, 10, DrumKind::Kick, 112);
                    add(bar, 12, DrumKind::Snare, 116);
                    add(bar, 12, DrumKind::Clap, 92);
                    if bar % 2 == 1 {
                        add(bar, 14, DrumKind::OpenHat, 86);
                        add(bar, 15, DrumKind::Kick, 88);
                    } else {
                        add(bar, 14, DrumKind::Rimshot, 78);
                    }
                }
            }
            "electronic" | "edm" => {
                for bar in 0..bars {
                    for beat in 0..4 {
                        let s = beat * 4;
                        add(bar, s, DrumKind::Kick, 124);
                        add(bar, s, DrumKind::ClosedHat, 72);
                        add(bar, s + 2, DrumKind::OpenHat, 92);
                        if beat == 1 || beat == 3 {
                            add(bar, s, DrumKind::Clap, 114);
                        }
                    }
                    if bar % 4 == 3 {
                        add(bar, 13, DrumKind::Snare, 88);
                        add(bar, 14, DrumKind::HighTom, 96);
                        add(bar, 15, DrumKind::LowTom, 108);
                    }
                }
            }
            _ => return,
        }
        let track = self.track_mut(BandRole::Drums);
        track.drum_hits = hits;
        track.sort_events();
    }

    pub fn apply_vocal_phrasing(&mut self, style: &str) {
        let mode = style.trim().to_ascii_lowercase();
        let tr = self.track_mut(BandRole::Vocal);
        tr.sort_events();
        phrase_vocal_notes(&mut tr.notes, &mode);
    }

    pub fn demo(kind: &str) -> Self {
        match kind.trim().to_ascii_lowercase().as_str() {
            "empty" | "blank" => Self::empty("空白乐队", 120.0, 4),
            "funk" | "electro" => Self::demo_funk(),
            "canon" | "pop" => Self::demo_canon(),
            _ => Self::demo_rock(),
        }
    }

    fn demo_rock() -> Self {
        let mut p = Self::empty("电机摇滚 (Motor Rock)", 122.0, 4);
        p.track_mut(BandRole::Drums).preset = BandPreset::RockKit;
        p.track_mut(BandRole::Bass).preset = BandPreset::FingerBass;
        p.track_mut(BandRole::Guitar).preset = BandPreset::ElectricDrive;
        p.track_mut(BandRole::Keys).preset = BandPreset::ElectricPiano;
        p.track_mut(BandRole::Vocal).preset = BandPreset::WarmVocal;
        p.apply_drum_pattern("rock");

        let bass_roots = [40u8, 40, 43, 45, 36, 36, 38, 43];
        let mut bass = Vec::new();
        for (i, &root) in bass_roots.iter().enumerate() {
            let b = i as f64 * 2.0;
            bass.push(BandNote {
                pitch: root,
                start_beat: b,
                duration_beat: 0.45,
                velocity: 118,
                vowel: VocalVowel::A,
            });
            bass.push(BandNote {
                pitch: root,
                start_beat: b + 0.5,
                duration_beat: 0.42,
                velocity: 102,
                vowel: VocalVowel::A,
            });
            bass.push(BandNote {
                pitch: root + 12,
                start_beat: b + 1.0,
                duration_beat: 0.40,
                velocity: 108,
                vowel: VocalVowel::A,
            });
            bass.push(BandNote {
                pitch: root + 7,
                start_beat: b + 1.5,
                duration_beat: 0.42,
                velocity: 104,
                vowel: VocalVowel::A,
            });
        }
        p.track_mut(BandRole::Bass).notes = bass;

        let guitar_chords: [(f64, u8); 8] = [
            (0.0, 52),
            (2.0, 52),
            (4.0, 55),
            (6.0, 57),
            (8.0, 48),
            (10.0, 48),
            (12.0, 50),
            (14.0, 55),
        ];
        let mut guitar = Vec::new();
        for &(base, root) in &guitar_chords {
            for &(off, dur, vel) in &[(0.0, 0.72, 110u8), (0.75, 0.45, 92), (1.25, 0.65, 106)] {
                for &interval in &[0u8, 7] {
                    guitar.push(BandNote {
                        pitch: root + interval,
                        start_beat: base + off,
                        duration_beat: dur,
                        velocity: vel,
                        vowel: VocalVowel::A,
                    });
                }
            }
        }
        p.track_mut(BandRole::Guitar).notes = guitar;

        let keys_chords: [(f64, [u8; 3]); 4] = [
            (0.0, [64, 67, 71]),
            (4.0, [62, 67, 71]),
            (8.0, [60, 64, 67]),
            (12.0, [62, 66, 69]),
        ];
        let mut keys = Vec::new();
        for &(bar_b, chord) in &keys_chords {
            for &hit in &[0.0, 1.5, 2.5] {
                for &note in &chord {
                    keys.push(BandNote {
                        pitch: note,
                        start_beat: bar_b + hit,
                        duration_beat: 1.1,
                        velocity: 80,
                        vowel: VocalVowel::A,
                    });
                }
            }
        }
        p.track_mut(BandRole::Keys).notes = keys;

        let vocal_line: [(u8, f64, f64, u8, VocalVowel); 13] = [
            (59, 0.50, 0.95, 112, VocalVowel::Na),
            (62, 1.50, 0.95, 116, VocalVowel::La),
            (64, 2.50, 1.35, 122, VocalVowel::Ya),
            (62, 4.50, 0.95, 114, VocalVowel::La),
            (59, 5.50, 0.95, 110, VocalVowel::Na),
            (55, 6.50, 1.30, 116, VocalVowel::O),
            (60, 8.50, 0.95, 114, VocalVowel::Wa),
            (64, 9.50, 0.95, 118, VocalVowel::La),
            (67, 10.50, 1.30, 124, VocalVowel::Ya),
            (64, 12.00, 0.72, 116, VocalVowel::Da),
            (62, 12.75, 0.72, 114, VocalVowel::La),
            (59, 13.50, 0.95, 116, VocalVowel::Na),
            (64, 14.50, 1.40, 124, VocalVowel::A),
        ];
        p.track_mut(BandRole::Vocal).notes = vocal_line
            .into_iter()
            .map(
                |(pitch, start_beat, duration_beat, velocity, vowel)| BandNote {
                    pitch,
                    start_beat,
                    duration_beat,
                    velocity,
                    vowel,
                },
            )
            .collect();
        for tr in &mut p.tracks {
            tr.sort_events();
        }
        p
    }

    fn demo_funk() -> Self {
        let mut p = Self::empty("放克电音 (Electro Funk)", 114.0, 4);
        p.track_mut(BandRole::Drums).preset = BandPreset::ElectronicKit;
        p.track_mut(BandRole::Bass).preset = BandPreset::SlapBass;
        p.track_mut(BandRole::Guitar).preset = BandPreset::CleanGuitar;
        p.track_mut(BandRole::Keys).preset = BandPreset::Organ;
        p.track_mut(BandRole::Vocal).preset = BandPreset::BrightVocal;
        p.apply_drum_pattern("funk");

        let mut bass = Vec::new();
        for bar in 0..4 {
            let b = (bar * 4) as f64;
            let root = match bar {
                0 => 45u8,
                1 => 43,
                2 => 41,
                _ => 40,
            };
            for &(off, semi, dur, vel) in &[
                (0.0, 0i8, 0.45, 122u8),
                (0.75, 12, 0.30, 114),
                (1.5, 7, 0.35, 104),
                (2.0, 0, 0.40, 116),
                (2.75, 10, 0.35, 108),
                (3.25, 12, 0.35, 118),
            ] {
                bass.push(BandNote {
                    pitch: (i16::from(root) + i16::from(semi)) as u8,
                    start_beat: b + off,
                    duration_beat: dur,
                    velocity: vel,
                    vowel: VocalVowel::A,
                });
            }
        }
        p.track_mut(BandRole::Bass).notes = bass;

        let mut guitar = Vec::new();
        let g_chords = [[60u8, 64, 69], [59, 62, 67], [57, 60, 65], [56, 59, 64]];
        for (bar, chord) in g_chords.iter().enumerate() {
            let b = (bar * 4) as f64;
            for &off in &[0.5, 1.25, 2.5, 3.5] {
                for &n in chord {
                    guitar.push(BandNote {
                        pitch: n,
                        start_beat: b + off,
                        duration_beat: 0.28,
                        velocity: 96,
                        vowel: VocalVowel::A,
                    });
                }
            }
        }
        p.track_mut(BandRole::Guitar).notes = guitar;

        let mut keys = Vec::new();
        for (bar, chord) in g_chords.iter().enumerate() {
            let b = (bar * 4) as f64;
            for &n in chord {
                keys.push(BandNote {
                    pitch: n,
                    start_beat: b,
                    duration_beat: 1.75,
                    velocity: 74,
                    vowel: VocalVowel::A,
                });
                keys.push(BandNote {
                    pitch: n,
                    start_beat: b + 2.0,
                    duration_beat: 1.6,
                    velocity: 70,
                    vowel: VocalVowel::A,
                });
            }
        }
        p.track_mut(BandRole::Keys).notes = keys;

        let vocal_line: [(u8, f64, f64, u8, VocalVowel); 13] = [
            (64, 0.25, 0.70, 114, VocalVowel::Da),
            (67, 1.00, 0.90, 118, VocalVowel::La),
            (69, 2.00, 1.35, 124, VocalVowel::Ya),
            (67, 4.25, 0.70, 114, VocalVowel::Na),
            (64, 5.00, 0.90, 116, VocalVowel::La),
            (62, 6.00, 1.30, 120, VocalVowel::O),
            (60, 8.25, 0.70, 112, VocalVowel::Wa),
            (64, 9.00, 0.90, 116, VocalVowel::La),
            (65, 10.00, 1.30, 122, VocalVowel::E),
            (64, 12.00, 0.65, 116, VocalVowel::Da),
            (67, 12.75, 0.65, 118, VocalVowel::La),
            (69, 13.50, 0.70, 120, VocalVowel::Na),
            (64, 14.25, 1.50, 124, VocalVowel::Ya),
        ];
        p.track_mut(BandRole::Vocal).notes = vocal_line
            .into_iter()
            .map(
                |(pitch, start_beat, duration_beat, velocity, vowel)| BandNote {
                    pitch,
                    start_beat,
                    duration_beat,
                    velocity,
                    vowel,
                },
            )
            .collect();
        for tr in &mut p.tracks {
            tr.sort_events();
        }
        p
    }

    fn demo_canon() -> Self {
        let mut p = Self::empty("卡农乐队 (Canon Band)", 98.0, 4);
        p.track_mut(BandRole::Drums).preset = BandPreset::AcousticKit;
        p.track_mut(BandRole::Bass).preset = BandPreset::FingerBass;
        p.track_mut(BandRole::Guitar).preset = BandPreset::CleanGuitar;
        p.track_mut(BandRole::Keys).preset = BandPreset::ElectricPiano;
        p.track_mut(BandRole::Vocal).preset = BandPreset::Choir;
        p.apply_drum_pattern("pop");

        let prog: [(u8, [u8; 3]); 8] = [
            (36, [60, 64, 67]),
            (43, [59, 62, 67]),
            (45, [60, 64, 69]),
            (40, [59, 64, 67]),
            (41, [60, 65, 69]),
            (36, [60, 64, 67]),
            (41, [60, 65, 69]),
            (43, [59, 62, 67]),
        ];
        let mut bass = Vec::new();
        let mut guitar = Vec::new();
        let mut keys = Vec::new();
        for (idx, &(root, chord)) in prog.iter().enumerate() {
            let b = idx as f64 * 2.0;
            bass.push(BandNote {
                pitch: root,
                start_beat: b,
                duration_beat: 1.85,
                velocity: 112,
                vowel: VocalVowel::A,
            });
            for (s, &n) in [chord[0], chord[1], chord[2], chord[1]].iter().enumerate() {
                guitar.push(BandNote {
                    pitch: n - 12,
                    start_beat: b + s as f64 * 0.5,
                    duration_beat: 0.46,
                    velocity: 92,
                    vowel: VocalVowel::A,
                });
            }
            for &n in &chord {
                keys.push(BandNote {
                    pitch: n,
                    start_beat: b,
                    duration_beat: 1.9,
                    velocity: 78,
                    vowel: VocalVowel::A,
                });
            }
        }
        p.track_mut(BandRole::Bass).notes = bass;
        p.track_mut(BandRole::Guitar).notes = guitar;
        p.track_mut(BandRole::Keys).notes = keys;

        let vocal_line: [(u8, f64, f64, u8, VocalVowel); 10] = [
            (64, 0.0, 1.92, 112, VocalVowel::La),
            (62, 2.0, 1.92, 110, VocalVowel::O),
            (60, 4.0, 1.92, 114, VocalVowel::Na),
            (59, 6.0, 1.85, 108, VocalVowel::E),
            (57, 8.0, 1.92, 112, VocalVowel::Ya),
            (55, 10.0, 0.95, 108, VocalVowel::La),
            (59, 11.0, 0.95, 112, VocalVowel::Na),
            (60, 12.0, 1.45, 116, VocalVowel::Wa),
            (62, 13.5, 0.50, 112, VocalVowel::La),
            (62, 14.0, 1.92, 120, VocalVowel::A),
        ];
        p.track_mut(BandRole::Vocal).notes = vocal_line
            .into_iter()
            .map(
                |(pitch, start_beat, duration_beat, velocity, vowel)| BandNote {
                    pitch,
                    start_beat,
                    duration_beat,
                    velocity,
                    vowel,
                },
            )
            .collect();
        for tr in &mut p.tracks {
            tr.sort_events();
        }
        p
    }

    pub fn from_midi_file(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("读取 MIDI 文件失败: {e}"))?;
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("MIDI 乐队")
            .to_owned();
        Self::from_midi_bytes(&name, &bytes)
    }

    pub fn from_midi_bytes(name: &str, bytes: &[u8]) -> Result<Self, String> {
        let smf = Smf::parse(bytes).map_err(|e| format!("解析 MIDI 失败: {e}"))?;
        let ppq = match smf.header.timing {
            Timing::Metrical(ticks) => f64::from(ticks.as_int().max(1)),
            Timing::Timecode(fps, sub) => f64::from(fps.as_f32()) * f64::from(sub.max(1)),
        };

        let mut tempo_events: Vec<(u64, f64)> = Vec::new();
        for track in &smf.tracks {
            let mut abs_tick = 0u64;
            for ev in track {
                abs_tick += u64::from(ev.delta.as_int());
                if let TrackEventKind::Meta(MetaMessage::Tempo(us)) = ev.kind {
                    tempo_events.push((abs_tick, f64::from(us.as_int()).max(10_000.0)));
                }
            }
        }
        let bpm = tempo_events.first().map_or(120.0, |&(_, us)| {
            (60_000_000.0 / us).clamp(BAND_MIN_BPM, BAND_MAX_BPM)
        });
        let timeline = TempoMap::new(ppq, tempo_events);

        let mut drum_hits: Vec<BandDrumHit> = Vec::new();
        let mut channel_groups: Vec<(Option<u8>, String, Vec<BandNote>)> = Vec::new();

        for track in &smf.tracks {
            let mut abs_tick = 0u64;
            let mut track_name = String::new();
            let mut programs: [Option<u8>; 16] = [None; 16];
            let mut active: [[Option<(f64, u8)>; 128]; 16] = [[None; 128]; 16];
            let mut per_ch: [Vec<BandNote>; 16] = std::array::from_fn(|_| Vec::new());

            for ev in track {
                abs_tick += u64::from(ev.delta.as_int());
                match ev.kind {
                    TrackEventKind::Meta(MetaMessage::TrackName(raw)) if track_name.is_empty() => {
                        track_name = String::from_utf8_lossy(raw).trim().to_owned();
                    }
                    TrackEventKind::Midi { channel, message } => {
                        let ch = usize::from(channel.as_int().min(15));
                        let cur_s = timeline.seconds_at(abs_tick);
                        let cur_beat = cur_s * (bpm / 60.0);
                        if ch == 9 {
                            if let MidiMessage::NoteOn { key, vel } = message {
                                let v = vel.as_int();
                                if v > 0
                                    && let Some(kind) = DrumKind::from_gm_key(key.as_int())
                                {
                                    drum_hits.push(BandDrumHit {
                                        kind,
                                        start_beat: cur_beat,
                                        velocity: v,
                                    });
                                }
                            }
                            continue;
                        }
                        match message {
                            MidiMessage::ProgramChange { program } => {
                                programs[ch] = Some(program.as_int());
                            }
                            MidiMessage::NoteOn { key, vel } => {
                                let k = key.as_int().clamp(21, 108);
                                let v = vel.as_int();
                                let idx = usize::from(k);
                                if v > 0 {
                                    if let Some((st, old_v)) = active[ch][idx].take()
                                        && cur_beat > st + 0.02
                                    {
                                        per_ch[ch].push(BandNote {
                                            pitch: k,
                                            start_beat: st,
                                            duration_beat: (cur_beat - st).clamp(0.05, 32.0),
                                            velocity: old_v,
                                            vowel: VocalVowel::A,
                                        });
                                    }
                                    active[ch][idx] = Some((cur_beat, v));
                                } else if let Some((st, old_v)) = active[ch][idx].take()
                                    && cur_beat > st + 0.02
                                {
                                    per_ch[ch].push(BandNote {
                                        pitch: k,
                                        start_beat: st,
                                        duration_beat: (cur_beat - st).clamp(0.05, 32.0),
                                        velocity: old_v,
                                        vowel: VocalVowel::A,
                                    });
                                }
                            }
                            MidiMessage::NoteOff { key, .. } => {
                                let k = key.as_int().clamp(21, 108);
                                let idx = usize::from(k);
                                if let Some((st, old_v)) = active[ch][idx].take()
                                    && cur_beat > st + 0.02
                                {
                                    per_ch[ch].push(BandNote {
                                        pitch: k,
                                        start_beat: st,
                                        duration_beat: (cur_beat - st).clamp(0.05, 32.0),
                                        velocity: old_v,
                                        vowel: VocalVowel::A,
                                    });
                                }
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }

            for ch in 0..16 {
                if !per_ch[ch].is_empty() {
                    channel_groups.push((
                        programs[ch],
                        track_name.clone(),
                        std::mem::take(&mut per_ch[ch]),
                    ));
                }
            }
        }

        if channel_groups.is_empty() && drum_hits.is_empty() {
            return Err("MIDI 文件中未找到可分配到乐队的音轨".into());
        }

        let mut project = Self::empty(name, bpm, 4);
        project.track_mut(BandRole::Drums).drum_hits = drum_hits;

        let mut max_beat = 16.0_f64;
        for h in &project.track(BandRole::Drums).drum_hits {
            if h.start_beat + 0.5 > max_beat {
                max_beat = h.start_beat + 0.5;
            }
        }

        for (prog, tname, notes) in channel_groups {
            let role = classify_midi_role(prog, &tname, &notes);
            for n in &notes {
                let end = n.start_beat + n.duration_beat;
                if end > max_beat {
                    max_beat = end;
                }
            }
            project.track_mut(role).notes.extend(notes);
        }

        let bars = ((max_beat / 4.0).ceil() as u16).clamp(1, BAND_MAX_BARS);
        project.bars = bars;
        for tr in &mut project.tracks {
            tr.sort_events();
        }
        let vocal_tr = project.track_mut(BandRole::Vocal);
        if !vocal_tr.notes.is_empty() {
            let mut pitches: Vec<u8> = vocal_tr.notes.iter().map(|n| n.pitch).collect();
            pitches.sort_unstable();
            let median = i32::from(pitches[pitches.len() / 2]);
            let oct = if median >= 85 {
                -2i8
            } else if median >= 73 {
                -1
            } else if median <= 46 {
                1
            } else {
                0
            };
            vocal_tr.octave_shift = oct;
            let eff_median = median + i32::from(oct) * 12;
            vocal_tr.preset = if eff_median < 61 {
                BandPreset::WarmVocal
            } else {
                BandPreset::BrightVocal
            };
            phrase_vocal_notes(&mut vocal_tr.notes, "lyric");
        }
        Ok(project)
    }

    pub fn save_json(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|e| format!("无法创建目录: {e}"))?;
        }
        let body =
            serde_json::to_string_pretty(self).map_err(|e| format!("序列化乐队工程失败: {e}"))?;
        std::fs::write(path, body).map_err(|e| format!("写入乐队工程失败: {e}"))
    }

    pub fn load_json(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path).map_err(|e| format!("读取乐队工程失败: {e}"))?;
        let mut proj: Self =
            serde_json::from_str(&raw).map_err(|e| format!("解析乐队工程 JSON 失败: {e}"))?;
        proj.bpm = proj.bpm.clamp(BAND_MIN_BPM, BAND_MAX_BPM);
        proj.beats_per_bar = proj.beats_per_bar.clamp(2, 8);
        proj.bars = proj.bars.clamp(1, BAND_MAX_BARS);
        for (idx, role) in BandRole::ALL.iter().enumerate() {
            proj.tracks[idx].role = *role;
            if proj.tracks[idx].preset.role() != *role {
                proj.tracks[idx].preset = BandPreset::default_for(*role);
            }
            proj.tracks[idx].volume = proj.tracks[idx].volume.clamp(0.0, 1.5);
            proj.tracks[idx].octave_shift = proj.tracks[idx].octave_shift.clamp(-2, 2);
            proj.tracks[idx].sort_events();
        }
        if let Some(ref clip_path) = proj.vocal_clip_path.clone()
            && let Ok(mut clip) = BandVocalClip::load_path(Path::new(clip_path))
        {
            clip.offset_s = proj.vocal_clip_offset_s.clamp(0.0, 600.0);
            clip.gain = proj.vocal_clip_gain.clamp(0.0, 2.0);
            proj.vocal_clip = Some(clip);
        }
        Ok(proj)
    }
}

fn classify_midi_role(program: Option<u8>, track_name: &str, notes: &[BandNote]) -> BandRole {
    let lower = track_name.to_ascii_lowercase();
    if lower.contains("bass") || lower.contains("贝斯") {
        return BandRole::Bass;
    }
    if lower.contains("guitar") || lower.contains("gtr") || lower.contains("吉他") {
        return BandRole::Guitar;
    }
    if lower.contains("vocal")
        || lower.contains("voice")
        || lower.contains("choir")
        || lower.contains("melody")
        || lower.contains("人声")
        || lower.contains("主唱")
    {
        return BandRole::Vocal;
    }
    if lower.contains("piano")
        || lower.contains("key")
        || lower.contains("organ")
        || lower.contains("synth")
        || lower.contains("pad")
        || lower.contains("键盘")
    {
        return BandRole::Keys;
    }
    if let Some(prog) = program {
        return match prog {
            32..=39 => BandRole::Bass,
            24..=31 => BandRole::Guitar,
            52..=55 | 56..=79 => BandRole::Vocal,
            _ => BandRole::Keys,
        };
    }
    if notes.is_empty() {
        return BandRole::Keys;
    }
    let mut pitches: Vec<u8> = notes.iter().map(|n| n.pitch).collect();
    pitches.sort_unstable();
    let median = pitches[pitches.len() / 2];
    if median < 48 {
        BandRole::Bass
    } else if median >= 69 {
        BandRole::Vocal
    } else {
        BandRole::Keys
    }
}

pub fn phrase_vocal_notes(notes: &mut [BandNote], style: &str) {
    let len = notes.len();
    if len == 0 {
        return;
    }
    let mode = match style {
        "la" | "hum" => 1u8,
        "pop" | "funk" | "rhythm" => 2,
        "vowel" | "pure" => 3,
        _ => 0,
    };
    for i in 0..len {
        let cur = notes[i];
        let prev_end = if i > 0 {
            notes[i - 1].start_beat + notes[i - 1].duration_beat
        } else {
            -10.0
        };
        let next_start = if i + 1 < len {
            notes[i + 1].start_beat
        } else {
            cur.start_beat + cur.duration_beat + 4.0
        };
        let phrase_head = i == 0 || (cur.start_beat - prev_end) > 0.32;
        let phrase_tail =
            i + 1 == len || (next_start - (cur.start_beat + cur.duration_beat)) > 0.32;
        let dp = if i > 0 {
            i16::from(cur.pitch) - i16::from(notes[i - 1].pitch)
        } else {
            0
        };
        notes[i].vowel = match mode {
            1 => {
                if phrase_tail && cur.duration_beat >= 1.1 {
                    if i % 2 == 0 {
                        VocalVowel::Ya
                    } else {
                        VocalVowel::A
                    }
                } else if phrase_head && i % 3 == 1 {
                    VocalVowel::Na
                } else {
                    VocalVowel::La
                }
            }
            2 => {
                if cur.duration_beat <= 0.45 {
                    if i % 2 == 0 {
                        VocalVowel::Da
                    } else {
                        VocalVowel::La
                    }
                } else if phrase_tail && cur.duration_beat >= 1.0 {
                    if dp >= 2 {
                        VocalVowel::Ya
                    } else {
                        VocalVowel::O
                    }
                } else if phrase_head {
                    [VocalVowel::Da, VocalVowel::Na, VocalVowel::Wa][i % 3]
                } else if dp >= 3 {
                    VocalVowel::Ya
                } else if dp <= -3 {
                    VocalVowel::Wa
                } else {
                    [
                        VocalVowel::La,
                        VocalVowel::Na,
                        VocalVowel::Da,
                        VocalVowel::E,
                    ][i % 4]
                }
            }
            3 => {
                if phrase_tail && cur.duration_beat >= 1.1 {
                    if i % 2 == 0 {
                        VocalVowel::A
                    } else {
                        VocalVowel::O
                    }
                } else if dp >= 3 {
                    VocalVowel::I
                } else if dp <= -3 {
                    VocalVowel::U
                } else {
                    [
                        VocalVowel::A,
                        VocalVowel::E,
                        VocalVowel::O,
                        VocalVowel::I,
                        VocalVowel::U,
                    ][i % 5]
                }
            }
            _ => {
                if phrase_head {
                    [
                        VocalVowel::Na,
                        VocalVowel::La,
                        VocalVowel::Wa,
                        VocalVowel::Ya,
                    ][(i / 2) % 4]
                } else if phrase_tail && cur.duration_beat >= 1.15 {
                    if dp >= 2 {
                        VocalVowel::Ya
                    } else if dp <= -2 {
                        VocalVowel::O
                    } else {
                        VocalVowel::A
                    }
                } else if cur.duration_beat <= 0.42 {
                    if i % 2 == 0 {
                        VocalVowel::Da
                    } else {
                        VocalVowel::La
                    }
                } else if dp >= 4 {
                    VocalVowel::Ya
                } else if dp <= -4 {
                    VocalVowel::Wa
                } else {
                    [
                        VocalVowel::La,
                        VocalVowel::E,
                        VocalVowel::Na,
                        VocalVowel::O,
                        VocalVowel::La,
                        VocalVowel::A,
                    ][i % 6]
                }
            }
        };
    }
}

pub struct BandRuntime {
    pub active: bool,
    pub project: BandProject,
    pub active_track: BandRole,
    pub active_vowel: VocalVowel,
    pub playing: bool,
    pub paused: bool,
    pub loop_enabled: bool,
    pub position_s: f64,
    pub active_hz: f64,
    pub revision: u64,
    pub sequence: u32,
    pub stop_pulse_pending: bool,
    mailbox_slots: [Option<(BandRole, usize)>; MAX_VOICES],
    mailbox_gen: [u8; MAX_VOICES],
    mailbox_refresh_s: f64,
    last_drum_beat: f64,
    drum_trigger_id: u8,
}

impl Default for BandRuntime {
    fn default() -> Self {
        Self {
            active: false,
            project: BandProject::demo("rock"),
            active_track: BandRole::Drums,
            active_vowel: VocalVowel::A,
            playing: false,
            paused: false,
            loop_enabled: true,
            position_s: 0.0,
            active_hz: 0.0,
            revision: 1,
            sequence: 1,
            stop_pulse_pending: false,
            mailbox_slots: [None; MAX_VOICES],
            mailbox_gen: [0; MAX_VOICES],
            mailbox_refresh_s: 0.0,
            last_drum_beat: -1.0,
            drum_trigger_id: 0,
        }
    }
}

impl BandRuntime {
    pub fn bump_revision(&mut self) {
        self.revision = self.revision.wrapping_add(1).max(1);
    }

    pub fn load_project(&mut self, project: BandProject) {
        self.stop();
        self.project = project;
        self.position_s = 0.0;
        self.bump_revision();
    }

    pub fn pause(&mut self) {
        if self.playing && !self.paused {
            self.paused = true;
            self.stop_pulse_pending = true;
            self.active_hz = 0.0;
            self.mailbox_slots = [None; MAX_VOICES];
        }
    }

    pub fn stop(&mut self) {
        if self.playing {
            self.stop_pulse_pending = true;
        }
        self.playing = false;
        self.paused = false;
        self.position_s = 0.0;
        self.active_hz = 0.0;
        self.mailbox_slots = [None; MAX_VOICES];
        self.last_drum_beat = -1.0;
    }

    pub fn seek(&mut self, pos_s: f64) {
        let dur = self.project.duration_s();
        self.position_s = pos_s.clamp(0.0, dur);
        self.last_drum_beat = if self.position_s <= 1e-6 {
            -1.0
        } else {
            self.project.s_to_beat(self.position_s)
        };
        self.mailbox_refresh_s = 0.0;
    }

    fn next_seq(&mut self) -> u32 {
        self.sequence = (self.sequence % 16_777_200) + 1;
        self.sequence
    }

    pub fn step_mailbox_frame(
        &mut self,
        dt_s: f64,
        injection: u32,
        peak_a: f32,
        transpose: i32,
        rate: f64,
    ) -> Option<[f32; 5]> {
        if self.stop_pulse_pending {
            self.stop_pulse_pending = false;
            self.mailbox_slots = [None; MAX_VOICES];
            let seq = self.next_seq();
            return Some(pack_chord_frame(
                seq,
                injection,
                0,
                [PackedChordVoice::default(); MAX_VOICES],
            ));
        }
        if !self.playing || self.paused {
            return None;
        }
        let dur = self.project.duration_s();
        let prev_beat = self.project.s_to_beat(self.position_s);
        self.position_s += dt_s.clamp(0.0, 0.08) * rate.clamp(0.25, 4.0);
        let mut wrapped = false;
        if self.position_s >= dur {
            if self.loop_enabled {
                self.position_s %= dur;
                wrapped = true;
            } else {
                self.stop();
                let seq = self.next_seq();
                return Some(pack_chord_frame(
                    seq,
                    injection,
                    0,
                    [PackedChordVoice::default(); MAX_VOICES],
                ));
            }
        }
        let cur_beat = self.project.s_to_beat(self.position_s);

        if self.project.is_track_audible(BandRole::Drums) {
            let drum_vol = self.project.track(BandRole::Drums).volume;
            let mut trig = PackedDrumTrigger::default();
            let lo = if self.last_drum_beat < 0.0 {
                prev_beat
            } else {
                self.last_drum_beat
            };
            let inclusive = self.last_drum_beat < 0.0;
            for hit in &self.project.track(BandRole::Drums).drum_hits {
                let in_win = if wrapped {
                    (hit.start_beat > lo && hit.start_beat <= self.project.total_beats())
                        || (hit.start_beat >= 0.0 && hit.start_beat <= cur_beat)
                } else if inclusive {
                    hit.start_beat >= lo && hit.start_beat <= cur_beat
                } else {
                    hit.start_beat > lo && hit.start_beat <= cur_beat
                };
                if in_win {
                    let scaled_vel =
                        ((f64::from(hit.velocity) * drum_vol).round() as u8).clamp(16, 127);
                    trig.merge_hit(MidiDrumHit {
                        kind: hit.kind,
                        velocity: scaled_vel,
                        start_s: self.project.beat_to_s(hit.start_beat),
                    });
                }
            }
            self.last_drum_beat = cur_beat;
            if !trig.is_empty() {
                self.drum_trigger_id = self.drum_trigger_id.wrapping_add(1).max(1);
                let seq = self.next_seq();
                return Some(pack_drum_frame(
                    seq,
                    injection,
                    trig,
                    26,
                    self.drum_trigger_id,
                    peak_a,
                ));
            }
        }

        let mut picked: Vec<(BandRole, usize, u8, u8, u8)> = Vec::new();
        for &(role, voice_role) in &[
            (BandRole::Vocal, VOICE_ROLE_MELODY),
            (BandRole::Bass, VOICE_ROLE_BASS),
            (BandRole::Guitar, VOICE_ROLE_HARMONY),
            (BandRole::Keys, VOICE_ROLE_HARMONY),
        ] {
            if !self.project.is_track_audible(role) {
                continue;
            }
            let tr = self.project.track(role);
            let vol = tr.volume.clamp(0.0, 1.5);
            for (idx, note) in tr.notes.iter().enumerate() {
                if note.start_beat > cur_beat {
                    break;
                }
                if cur_beat < note.start_beat + note.duration_beat {
                    let p = (i32::from(note.pitch) + i32::from(tr.octave_shift) * 12 + transpose)
                        .clamp(12, 118) as u8;
                    let amp6 = (((f64::from(note.velocity.max(20)) / 127.0).sqrt() * vol * 46.0)
                        .round() as u8)
                        .clamp(1, 63);
                    picked.push((role, idx, p, amp6, voice_role));
                    if picked.len() >= MAX_VOICES {
                        break;
                    }
                }
            }
            if picked.len() >= MAX_VOICES {
                break;
            }
        }

        self.active_hz = picked.first().map_or(0.0, |&(_, _, p, _, _)| {
            440.0 * 2.0_f64.powf((f64::from(p) - 69.0) / 12.0)
        });

        let mut changed = false;
        for slot in 0..MAX_VOICES {
            if let Some(cur) = self.mailbox_slots[slot]
                && !picked.iter().any(|&(r, i, _, _, _)| (r, i) == cur)
            {
                self.mailbox_slots[slot] = None;
                changed = true;
            }
        }
        for &(r, i, _, _, _) in &picked {
            if self.mailbox_slots.contains(&Some((r, i))) {
                continue;
            }
            if let Some(empty) = self.mailbox_slots.iter().position(Option::is_none) {
                self.mailbox_slots[empty] = Some((r, i));
                self.mailbox_gen[empty] = (self.mailbox_gen[empty] % 7) + 1;
                changed = true;
            }
        }

        self.mailbox_refresh_s += dt_s;
        if !changed && self.mailbox_refresh_s < 0.030 {
            return None;
        }
        self.mailbox_refresh_s = 0.0;

        let mut voices = [PackedChordVoice::default(); MAX_VOICES];
        for slot in 0..MAX_VOICES {
            if let Some(key) = self.mailbox_slots[slot]
                && let Some(&(_, _, pitch, amp6, role)) =
                    picked.iter().find(|&&(r, i, _, _, _)| (r, i) == key)
            {
                voices[slot] = PackedChordVoice {
                    pitch,
                    amp6,
                    gen3: self.mailbox_gen[slot],
                    role,
                };
            }
        }
        let seq = self.next_seq();
        Some(pack_chord_frame(seq, injection, SOUND_LEASE_US, voices))
    }

    pub fn to_fast_json(&self) -> Value {
        let mut track_volumes = serde_json::Map::with_capacity(self.project.tracks.len());
        for tr in &self.project.tracks {
            track_volumes.insert(tr.role.as_str().into(), json!((tr.volume * 100.0).round()));
        }
        json!({
            "active": self.active,
            "name": self.project.name,
            "bpm": self.project.bpm,
            "bars": self.project.bars,
            "playing": self.playing,
            "paused": self.paused,
            "loop": self.loop_enabled,
            "positionS": self.position_s,
            "positionBeat": self.project.s_to_beat(self.position_s),
            "durationS": self.project.duration_s(),
            "totalBeats": self.project.total_beats(),
            "activeTrack": self.active_track.as_str(),
            "activeVowel": self.active_vowel.as_str(),
            "activeHz": self.active_hz,
            "trackVolumes": Value::Object(track_volumes),
            "revision": self.revision
        })
    }

    pub fn to_full_json(&self) -> Value {
        let tracks_json: Vec<Value> = self
            .project
            .tracks
            .iter()
            .map(|tr| {
                let (min_p, max_p) = tr.pitch_bounds();
                let notes: Vec<Value> = tr
                    .notes
                    .iter()
                    .take(4096)
                    .map(|n| {
                        json!([
                            n.pitch,
                            (n.start_beat * 1000.0).round() / 1000.0,
                            (n.duration_beat * 1000.0).round() / 1000.0,
                            n.velocity,
                            n.vowel.as_str()
                        ])
                    })
                    .collect();
                let drum_hits: Vec<Value> = tr
                    .drum_hits
                    .iter()
                    .take(4096)
                    .map(|h| {
                        json!([
                            h.kind.code(),
                            (h.start_beat * 1000.0).round() / 1000.0,
                            h.velocity
                        ])
                    })
                    .collect();
                let preset_opts: Vec<Value> = BandPreset::options_for(tr.role)
                    .iter()
                    .map(|p| json!({"value": p.as_str(), "label": p.label()}))
                    .collect();
                json!({
                    "role": tr.role.as_str(),
                    "label": tr.role.label(),
                    "preset": tr.preset.as_str(),
                    "presetLabel": tr.preset.label(),
                    "presetOptions": preset_opts,
                    "volumePct": (tr.volume * 100.0).round(),
                    "mute": tr.mute,
                    "solo": tr.solo,
                    "audible": self.project.is_track_audible(tr.role),
                    "octaveShift": tr.octave_shift,
                    "motorTarget": tr.motor_target,
                    "minPitch": min_p,
                    "maxPitch": max_p,
                    "eventCount": tr.event_count(),
                    "notes": notes,
                    "drumHits": drum_hits
                })
            })
            .collect();

        let vocal_clip_json = if let Some(clip) = &self.project.vocal_clip {
            json!({
                "loaded": true,
                "name": clip.name,
                "path": clip.path,
                "durationS": clip.duration_s,
                "offsetS": clip.offset_s,
                "gainPct": (clip.gain * 100.0).round(),
                "sampleRateHz": clip.sample_rate_hz,
                "waveform": clip.waveform_peaks
            })
        } else {
            json!({
                "loaded": false,
                "name": "",
                "path": Value::Null,
                "durationS": 0.0,
                "offsetS": 0.0,
                "gainPct": 100.0,
                "sampleRateHz": SOUND_PCM_SAMPLE_RATE_HZ,
                "waveform": []
            })
        };

        json!({
            "active": self.active,
            "name": self.project.name,
            "bpm": self.project.bpm,
            "beatsPerBar": self.project.beats_per_bar,
            "bars": self.project.bars,
            "playing": self.playing,
            "paused": self.paused,
            "loop": self.loop_enabled,
            "positionS": self.position_s,
            "positionBeat": self.project.s_to_beat(self.position_s),
            "durationS": self.project.duration_s(),
            "totalBeats": self.project.total_beats(),
            "activeTrack": self.active_track.as_str(),
            "activeVowel": self.active_vowel.as_str(),
            "activeHz": self.active_hz,
            "revision": self.revision,
            "tracks": tracks_json,
            "vocalClip": vocal_clip_json
        })
    }
}
