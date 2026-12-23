use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlMode {
    Current,
    Velocity,
    Pd,
    Pp,
    Pv,
    Pt,
    Hm,
    Csp,
    If,
    Vf,
    Asc,
}

pub(crate) fn profile_smoothing_us(state: &serde_json::Value) -> Result<u32, &'static str> {
    match state.get("profileShape") {
        None => Ok(0),
        Some(shape) if shape == "trapezoid" => Ok(0),
        Some(shape) if shape == "s_curve" => state["profileSmoothingTimeMs"]
            .as_f64()
            .filter(|ms| (0.001..=2_147_483.0).contains(ms))
            .map(|ms| (ms * 1000.0).round() as u32)
            .ok_or("S 型规划的平滑时间应在 0.001 到 2147483 ms 之间"),
        _ => Err("请选择梯形规划或 S 型规划"),
    }
}

impl ControlMode {
    pub const ALL: &'static [Self] = &[
        Self::Current,
        Self::Velocity,
        Self::Pd,
        Self::Pp,
        Self::Pv,
        Self::Pt,
        Self::Hm,
        Self::Csp,
        Self::If,
        Self::Vf,
        Self::Asc,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Current => "CST",
            Self::Velocity => "CSV",
            Self::Pd => "PD",
            Self::Pp => "PP",
            Self::Pv => "PV",
            Self::Pt => "PT",
            Self::Hm => "HM",
            Self::Csp => "CSP",
            Self::If => "IF",
            Self::Vf => "VF",
            Self::Asc => "ASC",
        }
    }

    pub fn chinese_name(self) -> &'static str {
        match self {
            Self::Pp => "轮廓位置",
            Self::Pv => "轮廓速度",
            Self::Pt => "轮廓力矩",
            Self::Csp => "周期同步位置",
            Self::Velocity => "周期同步速度",
            Self::Current => "周期同步力矩",
            Self::Pd => "力位混合",
            Self::If => "电流开环",
            Self::Vf => "电压开环",
            Self::Asc => "主动短路制动",
            Self::Hm => "回零",
        }
    }

    pub fn code(self) -> i8 {
        match self {
            Self::Current => 10,
            Self::Velocity => 9,
            Self::Pd => -128,
            Self::Pp => 1,
            Self::Pv => 3,
            Self::Pt => 4,
            Self::Hm => 6,
            Self::Csp => 8,
            Self::If => -126,
            Self::Vf => -125,
            Self::Asc => -124,
        }
    }

    pub fn from_code(code: i8) -> Option<Self> {
        Self::ALL.iter().copied().find(|m| m.code() == code)
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Current => "cst",
            Self::Velocity => "csv",
            Self::Pd => "pd",
            Self::Pp => "pp",
            Self::Pv => "pv",
            Self::Pt => "pt",
            Self::Hm => "hm",
            Self::Csp => "csp",
            Self::If => "if",
            Self::Vf => "vf",
            Self::Asc => "asc",
        }
    }

    pub fn velocity_target(self) -> bool {
        matches!(self, Self::Velocity | Self::Pv | Self::If | Self::Vf)
    }

    pub fn effort_target(self) -> bool {
        matches!(self, Self::Current | Self::Pt)
    }

    pub fn position_target(self) -> bool {
        matches!(self, Self::Pd | Self::Pp | Self::Csp)
    }

    pub fn has_target(self) -> bool {
        !matches!(self, Self::Hm | Self::Asc)
    }

    pub fn target_slot(self) -> usize {
        if self.velocity_target() {
            1
        } else if self.effort_target() {
            2
        } else {
            0
        }
    }

    pub fn target_unit(self, modes: ControlModes) -> &'static str {
        if self.velocity_target() {
            "rpm"
        } else if self.effort_target() {
            modes.effort_unit()
        } else if self.position_target() {
            "rad"
        } else {
            ""
        }
    }

    pub fn design_mode(self) -> &'static str {
        match self {
            Self::Velocity | Self::Pv => "velocity",
            Self::Pd => "impedance",
            Self::Pp | Self::Csp => "position",
            _ => "current",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlModes(u32);

impl ControlModes {
    pub const CURRENT_BIT: u32 = 1 << 12;
    pub const VELOCITY_BIT: u32 = 1 << 7;
    pub const PD_BIT: u32 = 1 << 13;
    pub const TORQUE_UNITS_BIT: u32 = 1 << 11;

    pub fn from_word(word: u32) -> Self {
        if matches!(
            word & 0xff00_0000,
            0x4400_0000 | 0x4500_0000 | 0x4600_0000 | 0x4700_0000
        ) {
            Self(word & 0x003f_ffff)
        } else {
            Self::default()
        }
    }

    pub fn supports(self, mode: ControlMode) -> bool {
        let bit = match mode {
            ControlMode::Current => 12,
            ControlMode::Velocity => 7,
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
            ControlMode::Velocity,
            ControlMode::Current,
            ControlMode::Pd,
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
    matches!(
        word & 0xff00_0000,
        0x4400_0000 | 0x4500_0000 | 0x4600_0000 | 0x4700_0000
    )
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
