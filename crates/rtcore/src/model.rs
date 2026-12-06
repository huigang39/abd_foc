use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Section {
    Overview,
    Target,
    Motor,
    Power,
    Feedback,
    Control,
    #[serde(rename = "Safety")]
    Fault,
    Communication,
    Build,
    Debug,
    Scope,
}
impl Section {
    pub const ALL: [Self; 11] = [
        Self::Overview,
        Self::Target,
        Self::Motor,
        Self::Power,
        Self::Feedback,
        Self::Control,
        Self::Fault,
        Self::Communication,
        Self::Build,
        Self::Debug,
        Self::Scope,
    ];
    pub const CONFIG: [Self; 7] = [
        Self::Target,
        Self::Motor,
        Self::Power,
        Self::Feedback,
        Self::Control,
        Self::Fault,
        Self::Communication,
    ];
    pub fn title(self) -> &'static str {
        match self {
            Self::Overview => crate::tr!("model.overview_title"),
            Self::Target => crate::tr!("model.target_title"),
            Self::Motor => crate::tr!("model.motor_title"),
            Self::Power => crate::tr!("model.power_title"),
            Self::Feedback => crate::tr!("model.feedback_title"),
            Self::Control => crate::tr!("model.control_title"),
            Self::Fault => crate::tr!("model.safety_title"),
            Self::Communication => crate::tr!("model.communication_title"),
            Self::Build => crate::tr!("model.build_title"),
            Self::Debug => crate::tr!("model.debug_title"),
            Self::Scope => crate::tr!("model.scope_title"),
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::Overview => crate::tr!("model.overview_description"),
            Self::Target => crate::tr!("model.target_description"),
            Self::Motor => crate::tr!("model.motor_description"),
            Self::Power => crate::tr!("model.power_description"),
            Self::Feedback => crate::tr!("model.feedback_description"),
            Self::Control => crate::tr!("model.control_description"),
            Self::Fault => crate::tr!("model.safety_description"),
            Self::Communication => crate::tr!("model.communication_description"),
            Self::Build => crate::tr!("model.build_description"),
            Self::Debug => crate::tr!("model.debug_description"),
            Self::Scope => crate::tr!("model.scope_description"),
        }
    }
}

macro_rules! choice {
    ($name:ident { $($variant:ident => $label:expr),+ $(,)? }) => {
        #[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
        pub enum $name { $($variant),+ }
        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
            pub fn label(self)-> &'static str { match self { $(Self::$variant=>$label),+ } }
        }
    };
}
choice!(BoardPreset { NeoH745=>"NEO / STM32H745", Custom=>crate::tr!("model.custom_board") });
choice!(AngleDomain { MotorMechanical=>crate::tr!("model.motor_mechanical_angle"), OutputMechanical=>crate::tr!("configuration.output_mechanical_angle"), Electrical=>crate::tr!("model.converted_electrical_angle") });
choice!(EncoderProtocol { Rs485=>crate::tr!("model.rs485_dual_encoder"), Spi=>crate::tr!("model.spi_encoder"), Abi=>crate::tr!("model.abi_encoder") });
choice!(Direction { Positive=>crate::tr!("model.forward_direction"), Negative=>crate::tr!("model.reverse_direction") });

choice!(ControlMode { Current=>"CST", Speed=>"CSV", Pd=>"PD", Pp=>"PP", Pv=>"PV", Pt=>"PT", Hm=>"HM", Csp=>"CSP", If=>"IF", Vf=>"VF", Asc=>"ASC" });
impl ControlMode {
    pub fn chinese_name(self) -> &'static str {
        match self {
            Self::Pp => "轮廓位置",
            Self::Pv => "轮廓速度",
            Self::Pt => "轮廓力矩",
            Self::Csp => "周期同步位置",
            Self::Speed => "周期同步速度",
            Self::Current => "周期同步力矩",
            Self::Pd => "位置阻抗",
            Self::If => "电流开环",
            Self::Vf => "电压频率",
            Self::Asc => "短接制动",
            Self::Hm => "回零",
        }
    }

    pub fn code(self) -> i8 {
        match self {
            Self::Current => 10,
            Self::Speed => 9,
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
            Self::Speed => "csv",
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
    pub fn speed_target(self) -> bool {
        matches!(self, Self::Speed | Self::Pv | Self::If | Self::Vf)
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
        if self.speed_target() {
            1
        } else if self.effort_target() {
            2
        } else {
            0
        }
    }
    pub fn target_unit(self, modes: crate::ControlModes) -> &'static str {
        if self.speed_target() {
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
            Self::Speed | Self::Pv => "speed",
            Self::Pd => "impedance",
            Self::Pp | Self::Csp => "position",
            _ => "current",
        }
    }
}
choice!(Modulation { Svpwm=>"SVPWM", Spwm=>"SPWM" });
choice!(CommandInterface { JlinkMailbox=>crate::tr!("model.jlink_mailbox"), Ethercat=>"EtherCAT / CiA402" });
choice!(Toolchain { ArmGcc=>"Arm GNU Toolchain", ArmClang=>"Arm Compiler 6" });
choice!(Optimization { Debug=>crate::tr!("model.debug_optimization"), Release=>crate::tr!("model.release_optimization") });

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub configuration: Option<crate::configuration::Configuration>,
    pub schema_version: u32,
    pub name: String,
    pub description: String,
    pub revision: u64,
    pub example: bool,
    pub target: Target,
    pub motor: Motor,
    pub power: Power,
    #[serde(default)]
    pub peripherals: Peripherals,
    pub feedback: Feedback,
    pub control: Control,
    #[serde(rename = "safety")]
    pub protection: ProtectionSettings,
    pub communication: Communication,
    pub build: BuildSettings,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Target {
    pub preset: BoardPreset,
    pub mcu: String,
    pub hse_mhz: f64,
    pub core_mhz: f64,
    pub flash_kib: u32,
    pub ram_kib: u32,
    pub cm7_address: String,
    pub cm4_address: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Motor {
    pub name: String,
    pub pole_pairs: u32,
    pub resistance_ohm: f64,
    pub ld_mh: f64,
    pub lq_mh: f64,
    pub rated_current_a: f64,
    pub peak_current_a: f64,
    pub max_speed_rpm: f64,
    pub gear_ratio: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Power {
    pub nominal_bus_v: f64,
    pub min_bus_v: f64,
    pub max_bus_v: f64,
    pub pwm_hz: u32,
    pub deadtime_ns: u32,
    pub adc_bits: u32,
    pub adc_reference_v: f64,
    pub shunt_mohm: f64,
    pub amplifier_gain: f64,
    pub bus_divider: f64,
    pub pwm_pins: [String; 6],
    pub current_pins: [String; 3],
    pub bus_pin: String,
    pub gate_pin: String,
    pub gate_active_low: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Feedback {
    pub protocol: EncoderProtocol,
    pub domain: AngleDomain,
    pub bits: u32,
    pub baud: u32,
    pub timeout_us: u32,
    pub direction: Direction,
    pub electrical_offset_rad: f64,
    pub output_enabled: bool,
    pub output_bits: u32,
    pub tx_pin: String,
    pub rx_pin: String,
    pub de_pin: String,
    pub request_hex: String,
    pub frame_bytes: u32,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Control {
    pub mode: ControlMode,
    pub current_divider: u32,
    pub speed_divider: u32,
    pub pll_hz: f64,
    pub current_kp: f64,
    pub current_ki: f64,
    pub speed_kp: f64,
    pub speed_ki: f64,
    pub iq_limit_a: f64,
    pub modulation: Modulation,
    pub duty_min: f64,
    pub duty_max: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProtectionSettings {
    pub overcurrent_a: f64,
    pub overspeed_rpm: f64,
    pub command_timeout_ms: u32,
    pub watchdog_ms: u32,
    pub calibration_current_a: f64,
    pub offset_duration_ms: u32,
    pub bus_protection: bool,
    pub encoder_protection: bool,
    pub hardware_trip: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Communication {
    pub interface: CommandInterface,
    pub ethercat_cycle_us: u32,
    pub slave_id: u32,
    pub feedback_interval_ms: u32,
    pub trace_channels: u32,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BuildSettings {
    pub toolchain: Toolchain,
    pub compiler_path: String,
    pub sdk_root: String,
    pub ssc_root: String,
    pub optimization: Optimization,
    pub lto: bool,
    pub debug_symbols: bool,
}
impl Project {
    pub fn document(&self) -> &serde_json::Value {
        self.configuration
            .as_ref()
            .map(|configuration| &configuration.0)
            .unwrap_or(&serde_json::Value::Null)
    }

    pub fn example() -> Self {
        Self {
            schema_version: 1,
            configuration: None,
            name: crate::tr!("model.example_project_name").into(),
            description: crate::tr!("model.example_project_description").into(),
            revision: 1,
            example: true,
            target: Target {
                preset: BoardPreset::NeoH745,
                mcu: "STM32H745IIK6".into(),
                hse_mhz: 25.0,
                core_mhz: 400.0,
                flash_kib: 2048,
                ram_kib: 1024,
                cm7_address: "0x08000000".into(),
                cm4_address: "0x08100000".into(),
            },
            motor: Motor {
                name: crate::tr!("model.example_motor_name").into(),
                pole_pairs: 7,
                resistance_ohm: 0.35,
                ld_mh: 0.2,
                lq_mh: 0.2,
                rated_current_a: 3.0,
                peak_current_a: 6.0,
                max_speed_rpm: 10000.0,
                gear_ratio: 9.0,
            },
            power: Power {
                nominal_bus_v: 24.0,
                min_bus_v: 18.0,
                max_bus_v: 30.0,
                pwm_hz: 20000,
                deadtime_ns: 500,
                adc_bits: 16,
                adc_reference_v: 3.3,
                shunt_mohm: 2.0,
                amplifier_gain: 20.0,
                bus_divider: 20.0,
                pwm_pins: ["PC6", "PC7", "PC8", "PA8", "PA9", "PA10"].map(String::from),
                current_pins: ["PA0_C", "PA1_C", "PC3_C"].map(String::from),
                bus_pin: "PF4".into(),
                gate_pin: "PE1".into(),
                gate_active_low: true,
            },
            peripherals: Peripherals::default(),
            feedback: Feedback {
                protocol: EncoderProtocol::Rs485,
                domain: AngleDomain::MotorMechanical,
                bits: 17,
                baud: 6250000,
                timeout_us: 250,
                direction: Direction::Positive,
                electrical_offset_rad: 0.0,
                output_enabled: true,
                output_bits: 19,
                tx_pin: "PD5".into(),
                rx_pin: "PD6".into(),
                de_pin: "PD4".into(),
                request_hex: "3B".into(),
                frame_bytes: 9,
            },
            control: Control {
                mode: ControlMode::Speed,
                current_divider: 1,
                speed_divider: 20,
                pll_hz: 50.0,
                current_kp: 0.7,
                current_ki: 1400.0,
                speed_kp: 0.003,
                speed_ki: 0.02,
                iq_limit_a: 3.0,
                modulation: Modulation::Svpwm,
                duty_min: 0.02,
                duty_max: 0.98,
            },
            protection: ProtectionSettings {
                overcurrent_a: 6.0,
                overspeed_rpm: 10000.0,
                command_timeout_ms: 100,
                watchdog_ms: 200,
                calibration_current_a: 1.0,
                offset_duration_ms: 200,
                bus_protection: true,
                encoder_protection: true,
                hardware_trip: false,
            },
            communication: Communication {
                interface: CommandInterface::JlinkMailbox,
                ethercat_cycle_us: 1000,
                slave_id: 1,
                feedback_interval_ms: 5,
                trace_channels: 4,
            },
            build: BuildSettings {
                toolchain: Toolchain::ArmGcc,
                compiler_path: String::new(),
                sdk_root: String::new(),
                ssc_root: String::new(),
                optimization: Optimization::Debug,
                lto: false,
                debug_symbols: true,
            },
        }
    }
    pub fn new_project() -> Self {
        let mut p = Self::example();
        p.name = crate::tr!("model.new_project_name").into();
        p.description = String::new();
        p.example = false;
        p.motor.name = String::new();
        p.motor.pole_pairs = 0;
        p.motor.resistance_ohm = 0.0;
        p.motor.ld_mh = 0.0;
        p.motor.lq_mh = 0.0;
        p.motor.rated_current_a = 0.0;
        p.motor.peak_current_a = 0.0;
        p.motor.max_speed_rpm = 0.0;
        p
    }
    pub fn configuration_document(&self) -> serde_json::Value {
        if let Some(config) = &self.configuration {
            let mut value = config.0.clone();
            value["name"] = serde_json::json!(self.name);
            value["revision"] = serde_json::json!(self.revision);
            value
        } else {
            serde_json::to_value(self).unwrap_or_default()
        }
    }
    pub fn current_hz(&self) -> f64 {
        if let Some(config) = &self.configuration {
            let board = config.parameters("bsp-peripherals");
            return board["pwmHz"]
                .as_f64()
                .zip(board["currentLoopDivider"].as_f64())
                .filter(|(_, divider)| *divider > 0.0)
                .map(|(pwm, divider)| pwm / divider)
                .unwrap_or(0.0);
        }
        self.power.pwm_hz as f64 / self.control.current_divider.max(1) as f64
    }
    pub fn speed_hz(&self) -> f64 {
        if let Some(config) = &self.configuration {
            return crate::schedule::background_frequency_hz(&config.0, "control").unwrap_or(0.0);
        }
        self.current_hz() / self.control.speed_divider.max(1) as f64
    }
    pub fn digest(&self) -> String {
        format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(self).unwrap_or_default())
        )
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AdcInput {
    pub instance: String,
    pub channel: String,
    pub sample_cycles: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TemperatureInput {
    pub location: String,
    pub sensor: String,
    pub pin: String,
    pub adc: AdcInput,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Peripherals {
    pub current_count: u32,
    pub current_adc: [AdcInput; 3],
    pub voltage_adc: AdcInput,
    pub zero_fault_percent: f64,
    pub zero_before_enable: bool,
    pub zero_before_enable_ms: u32,
    pub zero_with_pwm: bool,
    pub temperatures: Vec<TemperatureInput>,
    pub pwm_instance: String,
    pub uart_instance: String,
    pub uart_parity: String,
    pub uart_stop_bits: u32,
}

impl Default for Peripherals {
    fn default() -> Self {
        Self {
            current_count: 3,
            current_adc: [("ADC1", "INP0"), ("ADC2", "INP1"), ("ADC3", "INP1")].map(
                |(instance, channel)| AdcInput {
                    instance: instance.into(),
                    channel: channel.into(),
                    sample_cycles: 1.5,
                },
            ),
            voltage_adc: AdcInput {
                instance: "ADC3".into(),
                channel: "INP9".into(),
                sample_cycles: 1.5,
            },
            zero_fault_percent: 2.5,
            zero_before_enable: false,
            zero_before_enable_ms: 0,
            zero_with_pwm: false,
            temperatures: Vec::new(),
            pwm_instance: "HRTIM1".into(),
            uart_instance: "USART2".into(),
            uart_parity: "none".into(),
            uart_stop_bits: 1,
        }
    }
}
