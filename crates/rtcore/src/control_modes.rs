use crate::{COMMISSIONING_CAPABILITIES_V1, ControlMode};
use serde_json::Value;

pub fn migrate_configuration(project: &mut Value) {
    fn canonical(mode: &str) -> &str {
        match mode {
            "ppc" => "pp",
            "pvc" => "pv",
            "cspc" => "csp",
            "csvc" => "csv",
            "csc" => "cst",
            _ => mode,
        }
    }
    if let Some(parameters) = project.pointer_mut("/instances/app-state/parameters") {
        if let Some(modes) = parameters["cia402Modes"].as_array_mut() {
            let mut unique = Vec::new();
            for mode in modes.iter() {
                let mode = mode
                    .as_str()
                    .map(|s| Value::from(canonical(s)))
                    .unwrap_or(mode.clone());
                if !unique.contains(&mode) {
                    unique.push(mode);
                }
            }
            *modes = unique;
        }
        if let Some(mode) = parameters["cia402DefaultMode"].as_str() {
            parameters["cia402DefaultMode"] = canonical(mode).into();
        }
    }
    if let Some(mode) = project.pointer_mut("/operation/mode")
        && let Some(text) = mode.as_str()
    {
        *mode = canonical(text).into();
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ControlModes(u32);

impl ControlModes {
    pub const CURRENT_BIT: u32 = 1 << 12;
    pub const SPEED_BIT: u32 = 1 << 7;
    pub const PD_BIT: u32 = 1 << 13;
    pub const TORQUE_UNITS_BIT: u32 = 1 << 11;

    pub fn from_word(word: u32) -> Self {
        if matches!(word & 0xff00_0000, 0x4400_0000 | 0x4500_0000 | 0x4600_0000 | 0x4700_0000) {
            Self(word & 0x003f_ffff)
        } else if word & 0xffff_0000 == COMMISSIONING_CAPABILITIES_V1 {
            Self(
                word & (Self::CURRENT_BIT
                    | Self::SPEED_BIT
                    | Self::PD_BIT
                    | Self::TORQUE_UNITS_BIT),
            )
        } else {
            Self::default()
        }
    }
    pub fn supports(self, mode: ControlMode) -> bool {
        let bit = match mode {
            ControlMode::Current => 12,
            ControlMode::Speed => 7,
            ControlMode::Pd => 13,
            ControlMode::Pp => 14,
            ControlMode::Pv => 15,
            ControlMode::Pt => 16,
            ControlMode::Hm => 17,
            ControlMode::Csp => 18,
            ControlMode::If => 19,
            ControlMode::Vf => 20,
            ControlMode::Asc => 21,
        };
        self.0 & (1 << bit) != 0
    }
    pub fn modes(self) -> impl Iterator<Item = ControlMode> {
        [
            ControlMode::Pp,
            ControlMode::Pv,
            ControlMode::Pt,
            ControlMode::Csp,
            ControlMode::Speed,
            ControlMode::Current,
            ControlMode::Pd,
            ControlMode::If,
            ControlMode::Vf,
            ControlMode::Asc,
            ControlMode::Hm,
        ]
        .into_iter()
        .filter(move |mode| self.supports(*mode))
    }
    pub fn effort_unit(self) -> &'static str {
        if self.0 & Self::TORQUE_UNITS_BIT != 0 {
            "N·m"
        } else {
            "A"
        }
    }
}

pub fn known_capabilities(word: u32) -> bool {
    word & 0xffff_0000 == COMMISSIONING_CAPABILITIES_V1 || matches!(word & 0xff00_0000, 0x4400_0000 | 0x4500_0000 | 0x4600_0000 | 0x4700_0000)
}

#[derive(Default)]
pub struct SetpointTrigger {
    delivered: Option<(ControlMode, f64)>,
    pending: Option<(ControlMode, f64)>,
}
impl SetpointTrigger {
    pub fn apply(
        &mut self,
        mode: ControlMode,
        active: bool,
        target: f64,
        echo: Option<(i8, u16, u16)>,
    ) -> (u16, f64) {
        let target = if mode.has_target() { target } else { 0.0 };
        if !active || !matches!(mode, ControlMode::Pp | ControlMode::Hm) {
            *self = Self::default();
            return (0, target);
        }
        let echo = echo
            .filter(|(m, _, _)| *m == mode.code())
            .map(|(_, w, status)| (w, status));
        if let Some((m, v)) = self.pending {
            if m != mode {
                *self = Self::default();
                return (0, target);
            }
            if echo.is_some_and(|(w, status)| {
                w & 0x10 != 0 && (mode != ControlMode::Pp || status & 0x1000 != 0)
            }) {
                self.delivered = self.pending.take();
                return (0, v);
            }
            return (0x30, v);
        }
        if self.delivered != Some((mode, target))
            && echo.is_some_and(|(w, status)| {
                w & 0x10 == 0 && (mode != ControlMode::Pp || status & 0x1000 == 0)
            })
        {
            self.pending = Some((mode, target));
            return (0x30, target);
        }
        (0, target)
    }
}

