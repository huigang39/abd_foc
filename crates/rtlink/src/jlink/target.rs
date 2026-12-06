use rtcore::platforms::{self, Platform};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target(&'static str);
impl Default for Target {
    fn default() -> Self {
        Self::STM32H745
    }
}
impl Target {
    pub const STM32H745: Self = Self("stm32h745");
    pub const HPM5E3Y: Self = Self("hpm5e3y");
    pub fn all() -> Vec<Self> {
        platforms::registry()
            .platforms
            .iter()
            .map(|p| Self(p.id.as_str()))
            .collect()
    }
    pub fn for_mcu(mcu: &str) -> Self {
        Self(platforms::for_mcu(mcu).map_or("", |p| p.id.as_str()))
    }
    pub fn definition(self) -> Option<&'static Platform> {
        platforms::registry()
            .platforms
            .iter()
            .find(|p| p.id == self.0)
    }
    pub fn device(self) -> &'static str {
        self.definition().map_or("", |p| p.debug.device.as_str())
    }
    pub fn interface(self) -> &'static str {
        self.definition()
            .map_or("未适配", |p| p.debug.interface.name())
    }
    pub(crate) fn interface_id(self) -> i32 {
        self.definition().map_or(-1, |p| p.debug.interface.id())
    }
    pub(crate) fn mailbox(self) -> u32 {
        self.definition().map_or(0, |p| p.debug.mailbox)
    }
    pub(crate) fn parameters(self) -> u32 {
        self.definition().map_or(0, |p| p.debug.parameters)
    }
}


