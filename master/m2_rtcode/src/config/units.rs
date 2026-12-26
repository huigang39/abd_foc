use serde::{Deserialize, Serialize};

pub fn display_label(unit: &str) -> &str {
    match unit {
        "cycle" | "cycles" => "周期",
        "N·m/A" | "N.m/A" | "Nm/A" => "N·m/A",
        "N*m" | "N.m" | "Nm" => "N·m",
        "N*m/rad" => "N·m/rad",
        "N*m/(rad/s)" => "N·m/(rad/s)",
        "N*m*s/rad" => "N·m·s/rad",
        "N*m/s" => "N·m/s",
        _ => unit,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VelocityUnit {
    #[default]
    Rpm,
    RadiansPerSecond,
    DegreesPerSecond,
    Hertz,
}

impl VelocityUnit {
    pub const ALL: [Self; 4] = [
        Self::Rpm,
        Self::RadiansPerSecond,
        Self::Hertz,
        Self::DegreesPerSecond,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Rpm => "rpm",
            Self::RadiansPerSecond => "rad/s",
            Self::DegreesPerSecond => "deg/s",
            Self::Hertz => "Hz",
        }
    }
    pub fn scale(self) -> f64 {
        match self {
            Self::Rpm => 1.0,
            Self::RadiansPerSecond => std::f64::consts::TAU / 60.0,
            Self::DegreesPerSecond => 6.0,
            Self::Hertz => 1.0 / 60.0,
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
#[serde(rename_all = "snake_case")]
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
    pub fn from_radians(self, value: f64) -> f64 {
        value * self.scale()
    }
    pub fn to_radians(self, value: f64) -> f64 {
        value / self.scale()
    }
}

pub fn flux_wb_per_vrms_krpm(pole_pairs: f64) -> Option<f64> {
    (pole_pairs.is_finite() && pole_pairs >= 1.0 && pole_pairs.fract() == 0.).then(|| {
        1.0 / ((3.0_f64 / 2.0).sqrt() * pole_pairs * std::f64::consts::TAU * 1000.0 / 60.0)
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DisplayUnits {
    pub velocity: VelocityUnit,
    pub position: PositionUnit,
}

impl DisplayUnits {
    pub fn target_message(self, mode: crate::ControlMode, value: f64) -> String {
        match mode {
            mode if mode.position_target() => {
                format!(
                    "{} 位置目标已下发: {:.3} {}",
                    mode.label(),
                    self.position.from_radians(value),
                    self.position.label()
                )
            }
            mode if mode.velocity_target() => crate::tr!(
                "runtime.velocity_target_accepted",
                value = format!("{:.6}", self.velocity.from_rpm(value))
                    .trim_end_matches('0')
                    .trim_end_matches('.'),
                unit = self.velocity.label()
            ),
            _ => crate::tr!(
                "runtime.current_target_accepted",
                value = format!("{value:.2}")
            ),
        }
    }
}

pub use core_policy as cache_policy;

pub mod core_policy {
    use crate::configuration::{items, mcu_definition, string};
    use serde_json::{Value, json};

    pub const STM32H745_TICK_HZ: u32 = 1_000;

    pub fn fixed_tick(mcu: &str) -> Option<u32> {
        (crate::configuration::canonical_mcu(mcu) == "STM32H745").then_some(STM32H745_TICK_HZ)
    }

    pub fn apply(mcu: &str, cores: &mut Value) {
        let definition = mcu_definition(mcu);
        for core in items(&definition["cores"]) {
            let id = string(&core["id"]);
            let Some(config) = cores.get_mut(id).and_then(Value::as_object_mut) else {
                continue;
            };
            if let Some(hz) = fixed_tick(mcu) {
                config.insert("systemTickHz".into(), json!(hz));
            }
            let platform = crate::platforms::for_mcu(mcu);
            let policy = platform.as_ref().map(|p| &p.memory_policy);
            for key in ["instructionCache", "dataCache"] {
                config.insert(
                    key.into(),
                    json!(
                        policy
                            .and_then(|p| p["cache"][id][key].as_str())
                            .unwrap_or("disabled")
                    ),
                );
            }
        }
    }

    pub fn initialize(project: &mut Value) {
        let mcu = string(&project["target"]["mcu"]).to_owned();
        if let Some(cores) = project.pointer_mut("/instances/hw-platform/parameters/coreConfigs") {
            apply(&mcu, cores);
        }
        for driver in project["catalog"]["drivers"]
            .as_array_mut()
            .into_iter()
            .flatten()
        {
            let mcu = string(&driver["mcu"]).to_owned();
            if let Some(cores) = driver.pointer_mut("/hardware/hw-platform/coreConfigs") {
                apply(&mcu, cores);
            }
        }
    }
}
