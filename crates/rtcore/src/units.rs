use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpeedUnit {
    #[default]
    Rpm,
    RadiansPerSecond,
    DegreesPerSecond,
}

impl SpeedUnit {
    pub const ALL: [Self; 3] = [Self::Rpm, Self::RadiansPerSecond, Self::DegreesPerSecond];
    pub fn label(self) -> &'static str {
        match self {
            Self::Rpm => "RPM",
            Self::RadiansPerSecond => "rad/s",
            Self::DegreesPerSecond => "deg/s",
        }
    }
    pub fn scale(self) -> f64 {
        match self {
            Self::Rpm => 1.0,
            Self::RadiansPerSecond => std::f64::consts::TAU / 60.0,
            Self::DegreesPerSecond => 6.0,
        }
    }
    pub fn from_rpm(self, value: f64) -> f64 {
        value * self.scale()
    }
    pub fn to_rpm(self, value: f64) -> f64 {
        value / self.scale()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PositionUnit {
    #[default]
    Radians,
    Degrees,
    Turns,
}

impl PositionUnit {
    pub const ALL: [Self; 3] = [Self::Radians, Self::Degrees, Self::Turns];
    pub fn label(self) -> &'static str {
        match self {
            Self::Radians => "rad",
            Self::Degrees => "deg",
            Self::Turns => "圈",
        }
    }
    pub fn scale(self) -> f64 {
        match self {
            Self::Radians => 1.0,
            Self::Degrees => 180.0 / std::f64::consts::PI,
            Self::Turns => 1.0 / std::f64::consts::TAU,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplayUnits {
    pub speed: SpeedUnit,
    pub position: PositionUnit,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_values_are_preserved_when_units_change() {
        assert!((SpeedUnit::RadiansPerSecond.from_rpm(60.0) - std::f64::consts::TAU).abs() < 1e-12);
        assert_eq!(SpeedUnit::DegreesPerSecond.from_rpm(60.0), 360.0);
        assert!((PositionUnit::Degrees.scale() * std::f64::consts::PI - 180.0).abs() < 1e-12);
        assert!((PositionUnit::Turns.scale() * std::f64::consts::TAU - 1.0).abs() < 1e-12);
        for unit in SpeedUnit::ALL {
            for rpm in [-600.0, -0.1, 0.0, 0.1, 600.0] {
                assert!((unit.to_rpm(unit.from_rpm(rpm)) - rpm).abs() < 1e-10);
            }
        }
    }
}
