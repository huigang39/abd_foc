/// Versioned capability word published by the running firmware, not the local project.
/// Bit 0 remains the legacy calibration-backup capability.
pub const COMMISSIONING_CAPABILITIES_V1: u32 = 0x4341_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum CommissioningAction {
    ElectricalZero = 1,
    Gongwang = 2,
    Jingang = 3,
    OutputZero = 4,
    LoadTorqueZero = 5,
}

impl CommissioningAction {
    pub const ALL: [Self; 5] = [
        Self::ElectricalZero,
        Self::Gongwang,
        Self::Jingang,
        Self::OutputZero,
        Self::LoadTorqueZero,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::ElectricalZero => "编码器电角度零位",
            Self::Gongwang => "弓望标定",
            Self::Jingang => "金刚标定",
            Self::OutputZero => "位置标零",
            Self::LoadTorqueZero => "负载力矩标零",
        }
    }

    pub const fn is_calibration(self) -> bool {
        matches!(self, Self::ElectricalZero | Self::Gongwang | Self::Jingang)
    }

    pub const fn capability_bit(self) -> u32 {
        1 << self as u8
    }

    /// Existing ABD-FOC request flags. Encoder-specific calibration is selected
    /// by the firmware's compiled driver and must also be advertised by name.
    pub const fn request_flag(self) -> u8 {
        match self {
            Self::ElectricalZero => 1,
            Self::Gongwang | Self::Jingang => 8,
            Self::OutputZero => 16,
            Self::LoadTorqueZero => 32,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CommissioningCapabilities(u32);

impl CommissioningCapabilities {
    pub fn from_word(word: u32) -> Self {
        if word & 0xffff_0000 == COMMISSIONING_CAPABILITIES_V1 {
            Self(word)
        } else {
            Self::default()
        }
    }

    pub fn supports(self, action: CommissioningAction) -> bool {
        self.0 & action.capability_bit() != 0
    }

    pub fn actions(self) -> impl Iterator<Item = CommissioningAction> {
        CommissioningAction::ALL
            .into_iter()
            .filter(move |action| self.supports(*action))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_explicit_firmware_capabilities_expose_actions() {
        for legacy_or_unknown in [0, 1, 0xffff, 0x4342_003f] {
            assert_eq!(
                CommissioningCapabilities::from_word(legacy_or_unknown)
                    .actions()
                    .count(),
                0
            );
        }
        let capabilities = CommissioningCapabilities::from_word(
            COMMISSIONING_CAPABILITIES_V1
                | 1
                | 0x8000
                | CommissioningAction::ElectricalZero.capability_bit()
                | CommissioningAction::Gongwang.capability_bit()
                | CommissioningAction::LoadTorqueZero.capability_bit(),
        );
        assert_eq!(
            capabilities.actions().collect::<Vec<_>>(),
            vec![
                CommissioningAction::ElectricalZero,
                CommissioningAction::Gongwang,
                CommissioningAction::LoadTorqueZero,
            ]
        );
        assert!(!capabilities.supports(CommissioningAction::Jingang));
        assert!(!capabilities.supports(CommissioningAction::OutputZero));
    }
}
