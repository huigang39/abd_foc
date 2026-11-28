/// The protocol layout is shared; the debug interface and addresses are board-specific.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Target {
    #[default]
    Stm32h745,
    Hpm5e3y,
}
impl Target {
    pub const ALL: [Self; 2] = [Self::Stm32h745, Self::Hpm5e3y];

    pub fn for_mcu(mcu: &str) -> Self {
        if mcu.to_ascii_uppercase().starts_with("HPM5E3Y") {
            Self::Hpm5e3y
        } else {
            Self::Stm32h745
        }
    }
    pub fn device(self) -> &'static str {
        match self {
            Self::Stm32h745 => "STM32H745II",
            Self::Hpm5e3y => "HPM5E3YxGNx",
        }
    }
    pub fn interface(self) -> &'static str {
        match self {
            Self::Stm32h745 => "SWD",
            Self::Hpm5e3y => "JTAG",
        }
    }
    pub(crate) fn interface_id(self) -> i32 {
        if self == Self::Hpm5e3y { 0 } else { 1 }
    }
    pub(crate) fn mailbox(self) -> u32 {
        match self {
            Self::Stm32h745 => 0x38000100,
            Self::Hpm5e3y => 0xF0200000,
        }
    }
    pub(crate) fn parameters(self) -> u32 {
        match self {
            Self::Stm32h745 => 0x38000800,
            Self::Hpm5e3y => 0xF0200200,
        }
    }
}
