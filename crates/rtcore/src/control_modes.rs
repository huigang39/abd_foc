use crate::{COMMISSIONING_CAPABILITIES_V1, ControlMode};

/// Modes explicitly advertised by the connected firmware. Unknown is empty.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ControlModes(u32);

impl ControlModes {
    pub const CURRENT_BIT: u32 = 1 << 6;
    pub const SPEED_BIT: u32 = 1 << 7;

    pub fn from_word(word: u32) -> Self {
        if word & 0xffff_0000 == COMMISSIONING_CAPABILITIES_V1 {
            Self(word & (Self::CURRENT_BIT | Self::SPEED_BIT))
        } else {
            Self::default()
        }
    }
    pub fn supports(self, mode: ControlMode) -> bool {
        self.0
            & match mode {
                ControlMode::Current => Self::CURRENT_BIT,
                ControlMode::Speed => Self::SPEED_BIT,
            }
            != 0
    }
    pub fn modes(self) -> impl Iterator<Item = ControlMode> {
        [ControlMode::Speed, ControlMode::Current]
            .into_iter()
            .filter(move |mode| self.supports(*mode))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unknown_and_legacy_firmware_do_not_advertise_modes() {
        for word in [0, 1, 0xff, 0x4342_00c0, COMMISSIONING_CAPABILITIES_V1 | 3] {
            assert_eq!(ControlModes::from_word(word).modes().count(), 0);
        }
        let current =
            ControlModes::from_word(COMMISSIONING_CAPABILITIES_V1 | ControlModes::CURRENT_BIT);
        assert!(current.supports(ControlMode::Current));
        assert!(!current.supports(ControlMode::Speed));
        assert_eq!(
            ControlModes::from_word(COMMISSIONING_CAPABILITIES_V1 | 0xc0)
                .modes()
                .count(),
            2
        );
    }
}
