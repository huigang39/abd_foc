pub use crate::ui::cli_client::DisplayUnits;
use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NativeUnitKind {
    PosRad,
    PosDeg,
    PosRound,
    VelRadS,
    VelDegS,
    VelRpm,
}

impl NativeUnitKind {
    fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "rad" => Some(Self::PosRad),
            "deg" | "°" => Some(Self::PosDeg),
            "round" | "rev" | "r" | "圈" => Some(Self::PosRound),
            "rad/s" => Some(Self::VelRadS),
            "deg/s" | "°/s" => Some(Self::VelDegS),
            "rpm" | "RPM" | "r/min" => Some(Self::VelRpm),
            _ => None,
        }
    }
}

impl DisplayUnits {
    pub const ALL: [Self; 3] = [Self::Rad, Self::Deg, Self::Round];

    pub fn from_action_str(raw: &str) -> Self {
        match raw.trim() {
            "deg" | "deg_s" | "deg/s" | "°" => Self::Deg,
            "round" | "rev" | "rpm" | "RPM" => Self::Round,
            _ => Self::Rad,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Rad => "弧度",
            Self::Deg => "角度",
            Self::Round => "圈数",
        }
    }

    pub fn position_label(self) -> &'static str {
        match self {
            Self::Rad => "rad",
            Self::Deg => "deg",
            Self::Round => "round",
        }
    }

    pub fn velocity_label(self) -> &'static str {
        match self {
            Self::Rad => "rad/s",
            Self::Deg => "deg/s",
            Self::Round => "rpm",
        }
    }

    pub fn summary_label(self) -> String {
        format!("{} · {}", self.position_label(), self.velocity_label())
    }

    pub fn axis_group_key(native_unit: &str) -> Option<&'static str> {
        match NativeUnitKind::parse(native_unit)? {
            NativeUnitKind::PosRad | NativeUnitKind::PosDeg | NativeUnitKind::PosRound => {
                Some("position")
            }
            NativeUnitKind::VelRadS | NativeUnitKind::VelDegS | NativeUnitKind::VelRpm => {
                Some("velocity")
            }
        }
    }

    pub fn convert_unit(self, native_unit: &str) -> (String, f64) {
        let Some(kind) = NativeUnitKind::parse(native_unit) else {
            return (native_unit.trim().to_owned(), 1.0);
        };
        match kind {
            NativeUnitKind::PosRad => (
                self.position_label().to_owned(),
                match self {
                    Self::Rad => 1.0,
                    Self::Deg => 180.0 / PI,
                    Self::Round => 1.0 / TAU,
                },
            ),
            NativeUnitKind::PosDeg => (
                self.position_label().to_owned(),
                match self {
                    Self::Rad => PI / 180.0,
                    Self::Deg => 1.0,
                    Self::Round => 1.0 / 360.0,
                },
            ),
            NativeUnitKind::PosRound => (
                self.position_label().to_owned(),
                match self {
                    Self::Rad => TAU,
                    Self::Deg => 360.0,
                    Self::Round => 1.0,
                },
            ),
            NativeUnitKind::VelRadS => (
                self.velocity_label().to_owned(),
                match self {
                    Self::Rad => 1.0,
                    Self::Deg => 180.0 / PI,
                    Self::Round => 60.0 / TAU,
                },
            ),
            NativeUnitKind::VelDegS => (
                self.velocity_label().to_owned(),
                match self {
                    Self::Rad => PI / 180.0,
                    Self::Deg => 1.0,
                    Self::Round => 1.0 / 6.0,
                },
            ),
            NativeUnitKind::VelRpm => (
                self.velocity_label().to_owned(),
                match self {
                    Self::Rad => TAU / 60.0,
                    Self::Deg => 6.0,
                    Self::Round => 1.0,
                },
            ),
        }
    }

    pub fn scale_for(self, native_unit: &str) -> f64 {
        self.convert_unit(native_unit).1
    }

    pub fn label_for(self, native_unit: &str) -> String {
        self.convert_unit(native_unit).0
    }

    pub fn from_native(self, native_unit: &str, value: f64) -> f64 {
        let scale = self.scale_for(native_unit);
        if scale == 1.0 { value } else { value * scale }
    }

    pub fn to_native(self, native_unit: &str, display_value: f64) -> f64 {
        let scale = self.scale_for(native_unit);
        if scale == 1.0 {
            display_value
        } else {
            display_value / scale
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synchronized_unit_presets_convert_position_and_velocity_together() {
        assert_eq!(DisplayUnits::Rad.summary_label(), "rad · rad/s");
        assert_eq!(DisplayUnits::Deg.summary_label(), "deg · deg/s");
        assert_eq!(DisplayUnits::Round.summary_label(), "round · rpm");

        assert_eq!(DisplayUnits::Deg.label_for("rad"), "deg");
        assert_eq!(DisplayUnits::Deg.label_for("rad/s"), "deg/s");
        assert!((DisplayUnits::Deg.from_native("rad", PI) - 180.0).abs() < 1e-12);
        assert!((DisplayUnits::Deg.to_native("rad", 180.0) - PI).abs() < 1e-12);
        assert!((DisplayUnits::Deg.from_native("rad/s", PI) - 180.0).abs() < 1e-12);
        assert_eq!(DisplayUnits::Deg.scale_for("deg"), 1.0);
        assert_eq!(DisplayUnits::Deg.from_native("rpm", 10.0), 60.0);

        assert_eq!(DisplayUnits::Round.label_for("rad"), "round");
        assert_eq!(DisplayUnits::Round.label_for("rad/s"), "rpm");
        assert!((DisplayUnits::Round.from_native("rad", TAU) - 1.0).abs() < 1e-12);
        assert!((DisplayUnits::Round.from_native("rad/s", TAU) - 60.0).abs() < 1e-12);
        assert!((DisplayUnits::Round.to_native("rad/s", 60.0) - TAU).abs() < 1e-12);
        assert_eq!(DisplayUnits::Round.scale_for("rpm"), 1.0);
        assert_eq!(DisplayUnits::Round.from_native("deg", 180.0), 0.5);
        assert!((DisplayUnits::Round.from_native("deg/s", 360.0) - 60.0).abs() < 1e-12);

        for other in ["A", "N·m", "V", "°C", "Hz", ""] {
            assert_eq!(
                DisplayUnits::Round.convert_unit(other),
                (other.to_owned(), 1.0)
            );
            assert_eq!(DisplayUnits::Deg.from_native(other, 42.5), 42.5);
            assert_eq!(DisplayUnits::Deg.to_native(other, 42.5), 42.5);
        }
    }

    #[test]
    fn action_str_parsing_maps_position_and_velocity_aliases() {
        assert_eq!(DisplayUnits::from_action_str("rad"), DisplayUnits::Rad);
        assert_eq!(DisplayUnits::from_action_str("rad/s"), DisplayUnits::Rad);
        assert_eq!(DisplayUnits::from_action_str("deg"), DisplayUnits::Deg);
        assert_eq!(DisplayUnits::from_action_str("deg/s"), DisplayUnits::Deg);
        assert_eq!(DisplayUnits::from_action_str("round"), DisplayUnits::Round);
        assert_eq!(DisplayUnits::from_action_str("rpm"), DisplayUnits::Round);
    }
}
