pub const COMMISSIONING_CAPABILITIES_V1: u32 = 0x4341_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
pub enum CommissioningAction {
    ElectricalZero = 1,
    Gongwang = 2,
    Jingang = 3,
    OutputZero = 4,
    LoadTorqueZero = 5,
    EncoderMotor = 6,
    EncoderOutput = 7,
    OriginalEncoder = 8,
    Friction = 9,
    TorqueRipple = 10,
}

impl CommissioningAction {
    pub const ALL: [Self; 10] = [
        Self::OriginalEncoder,
        Self::Gongwang,
        Self::EncoderMotor,
        Self::EncoderOutput,
        Self::ElectricalZero,
        Self::Jingang,
        Self::Friction,
        Self::TorqueRipple,
        Self::OutputZero,
        Self::LoadTorqueZero,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::OriginalEncoder => "编码器联合校准",
            Self::ElectricalZero => "电角度零位校准",
            Self::Gongwang => "全部标定",
            Self::EncoderMotor => "电机轴标定",
            Self::EncoderOutput => "输出轴标定",
            Self::Jingang => "金刚标定",
            Self::OutputZero => "输出轴编码器标零",
            Self::LoadTorqueZero => "力矩传感器标零",
            Self::Friction => "摩擦辨识",
            Self::TorqueRipple => "负载力矩倍频辨识",
        }
    }

    pub const fn is_calibration(self) -> bool {
        matches!(
            self,
            Self::OriginalEncoder
                | Self::ElectricalZero
                | Self::Gongwang
                | Self::EncoderMotor
                | Self::EncoderOutput
                | Self::Jingang
                | Self::Friction
                | Self::TorqueRipple
        )
    }

    pub const fn timeout(self) -> std::time::Duration {
        std::time::Duration::from_secs(match self {
            Self::OriginalEncoder | Self::Gongwang => 375,
            Self::EncoderMotor | Self::EncoderOutput => 195,
            Self::LoadTorqueZero => 2010,
            Self::Friction => 610,
            Self::TorqueRipple => 1810,
            _ => 120,
        })
    }

    pub const fn requires_completion(self) -> bool {
        self.is_calibration() || matches!(self, Self::LoadTorqueZero)
    }

    pub const fn capability_bit(self) -> u32 {
        match self {
            Self::OriginalEncoder => 1 << 23,
            Self::Friction => 1 << 6,
            Self::Jingang => 0,
            Self::TorqueRipple => 1 << 3,
            Self::EncoderMotor | Self::EncoderOutput => Self::Gongwang.capability_bit(),
            _ => 1 << self as u8,
        }
    }

    pub const fn request_flag(self) -> u8 {
        match self {
            Self::OriginalEncoder => 0,
            Self::ElectricalZero => 1,
            Self::Gongwang | Self::Jingang => 8,
            Self::EncoderMotor => 136,
            Self::EncoderOutput => 24,
            Self::OutputZero => 16,
            Self::LoadTorqueZero => 32,
            Self::Friction => 128,
            Self::TorqueRipple => 129,
        }
    }

    pub const fn completed_mask(self) -> u32 {
        match self {
            Self::ElectricalZero => 1 << 0,
            Self::EncoderMotor => 1 << 1,
            Self::EncoderOutput => 1 << 2,
            Self::Gongwang => (1 << 1) | (1 << 2),
            Self::OriginalEncoder => (1 << 0) | (1 << 1) | (1 << 2),
            Self::Jingang => 1 << 1,
            Self::LoadTorqueZero => 1 << 3,
            Self::Friction => 1 << 4,
            Self::TorqueRipple => 1 << 5,
            Self::OutputZero => 1 << 6,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CommissioningCapabilities(u32);

impl CommissioningCapabilities {
    pub fn supports_sensorless(self) -> bool {
        self.0 & 0xff00_0000 == 0x4700_0000 && self.0 & (1 << 23) != 0
    }
    pub fn supports_sound(self) -> bool {
        matches!(
            self.0 & 0xff00_0000,
            0x4400_0000 | 0x4500_0000 | 0x4600_0000 | 0x4700_0000
        ) && self.0 & crate::sound::CAPABILITY != 0
    }
    pub fn supports_sound_synthesis(self) -> bool {
        self.0 & 0xff00_0000 == 0x4700_0000 && self.supports_sound()
    }
    pub fn supports_sound_options(self) -> bool {
        matches!(
            self.0 & 0xff00_0000,
            0x4500_0000 | 0x4600_0000 | 0x4700_0000
        ) && self.supports_sound()
    }
    pub fn from_word(word: u32) -> Self {
        if crate::control_modes::known_capabilities(word) {
            Self(word)
        } else {
            Self::default()
        }
    }

    pub fn supports(self, action: CommissioningAction) -> bool {
        if action == CommissioningAction::OriginalEncoder && self.0 & 0xff00_0000 != 0x4400_0000 {
            return false;
        }
        if action == CommissioningAction::TorqueRipple
            && !matches!(self.0 & 0xff00_0000, 0x4600_0000 | 0x4700_0000)
        {
            return false;
        }
        self.0 & action.capability_bit() != 0
    }

    pub fn actions(self) -> impl Iterator<Item = CommissioningAction> {
        CommissioningAction::ALL
            .into_iter()
            .filter(move |action| self.supports(*action))
    }
}

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CalibrationBackup {
    pub version: u32,
    pub chip_uid: String,
    pub firmware: String,
    pub values: [f32; 8],
}

impl CalibrationBackup {
    pub fn key(&self) -> String {
        format!("{}-{}", self.chip_uid, self.firmware)
    }
    pub fn validate(&self) -> Result<(), String> {
        let hex = |s: &str, len| {
            s.len() == len
                && s.bytes().all(|b| b.is_ascii_hexdigit())
                && s.bytes().any(|b| b != b'0')
        };
        let v = self.values;
        if self.version != 1
            || !hex(&self.chip_uid, 24)
            || !hex(&self.firmware, 64)
            || v.iter().any(|v| !v.is_finite())
            || v[0].abs() > std::f32::consts::PI
            || ![-1.0, 1.0].contains(&v[1])
            || ![-1.0, 1.0].contains(&v[2])
            || ![0.0, 1.0].contains(&v[3])
            || v[4] < 1.0
            || v[4] > 65535.0
            || v[4].fract() != 0.0
            || v[5] <= 0.0
            || v[6] != 1.0
            || v[7] != 1.0
        {
            return Err("校准备份无效, 请重新校准".into());
        }
        Ok(())
    }
}

pub trait CalibrationStore: Send + 'static {
    fn load(&self, key: &str) -> Result<Option<CalibrationBackup>, String>;
    fn save(&self, backup: &CalibrationBackup) -> Result<(), String>;
    fn load_completed(&self, _chip_uid: &str) -> u32 {
        0
    }
    fn save_completed(&self, _chip_uid: &str, _mask: u32) {}
}
