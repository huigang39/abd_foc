use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fidelity {
    Average,
    Switching,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ControlMode {
    Current,
    Speed,
    Position,
    Pd,
    Pp,
    Pv,
    Pt,
    Hm,
    If,
    Vf,
    Asc,
}
impl ControlMode {
    pub const ALL: [Self; 11] = [
        Self::Current,
        Self::Speed,
        Self::Pd,
        Self::Pp,
        Self::Pv,
        Self::Pt,
        Self::Hm,
        Self::Position,
        Self::If,
        Self::Vf,
        Self::Asc,
    ];
    pub fn index(self) -> u32 {
        Self::ALL.iter().position(|m| *m == self).unwrap() as u32
    }
    pub fn code(self) -> i8 {
        [10, 9, -128, 1, 3, 4, 6, 8, -126, -125, -124][self.index() as usize]
    }
    pub fn label(self) -> &'static str {
        [
            "CST", "CSV", "PD", "PP", "PV", "PT", "HM", "CSP", "IF", "VF", "ASC",
        ][self.index() as usize]
    }
    pub fn speed_target(self) -> bool {
        matches!(self, Self::Speed | Self::Pv | Self::If | Self::Vf)
    }
    pub fn effort_target(self) -> bool {
        matches!(self, Self::Current | Self::Pt)
    }
    pub fn position_target(self) -> bool {
        matches!(self, Self::Position | Self::Pp | Self::Pd)
    }
    pub fn has_target(self) -> bool {
        !matches!(self, Self::Hm | Self::Asc)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Excitation {
    Step,
    Sine,
    Sweep,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Modulation {
    Svpwm,
    Spwm,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Motor {
    pub pole_pairs: u32,
    pub resistance: f64,
    pub ld: f64,
    pub lq: f64,
    pub flux: f64,
    pub inertia: f64,
    pub damping: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gear {
    pub ratio: f64,
    pub efficiency: f64,
    pub elastic: bool,
    pub stiffness: f64,
    pub damping: f64,
    pub backlash_rad: f64,
    pub load_inertia: f64,
    pub load_damping: f64,
    pub friction: f64,

    pub gravity_nm: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Inverter {
    pub fidelity: Fidelity,
    pub modulation: Modulation,
    pub bus_voltage: f64,
    pub pwm_hz: u32,
    pub deadtime_ns: f64,
    pub on_resistance: f64,
    pub diode_drop: f64,
    pub duty_min: f64,
    pub duty_max: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Control {
    pub mode: ControlMode,
    pub current_kp_d: f64,
    pub current_kp_q: f64,
    pub current_ki: f64,
    pub current_limit: f64,
    pub feedforward: bool,
    pub angle_delay_cycles: f64,
    pub pwm_delay_cycles: u32,
    pub speed_kp: f64,
    pub speed_ki: f64,
    pub speed_kd: f64,
    pub speed_divider: u32,
    pub max_motor_rpm: f64,
    pub position_kp: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Experiment {
    #[serde(default = "yes")]
    pub prealigned: bool,
    #[serde(default = "room_temperature")]
    pub motor_temperature: f64,
    #[serde(default = "room_temperature")]
    pub inverter_temperature: f64,
    #[serde(default = "yes")]
    pub motor_encoder_valid: bool,
    #[serde(default = "yes")]
    pub output_encoder_valid: bool,
    #[serde(default)]
    pub forced_angle_rad: f64,
    pub excitation: Excitation,

    pub amplitude: f64,
    pub start_time: f64,
    pub frequency: f64,
    pub sweep_end_hz: f64,
    pub load_nm: f64,
    pub load_time: f64,
    pub duration: f64,
    pub substeps: u32,
    pub sample_every: u32,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub firmware: Option<crate::simulator::firmware::Firmware>,
    pub version: u32,
    pub name: String,
    pub motor: Motor,
    pub gear: Gear,
    pub inverter: Inverter,
    pub control: Control,
    pub experiment: Experiment,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            firmware: None,
            version: 1,
            name: "示例单关节（请按实物核对参数）".into(),
            motor: Motor {
                pole_pairs: 7,
                resistance: 0.3,
                ld: 0.0002,
                lq: 0.0002,
                flux: 0.012,
                inertia: 0.00008,
                damping: 0.0001,
            },
            gear: Gear {
                ratio: 9.0,
                efficiency: 0.9,
                elastic: true,
                stiffness: 200.0,
                damping: 0.4,
                backlash_rad: 0.001,
                load_inertia: 0.03,
                load_damping: 0.03,
                friction: 0.1,
                gravity_nm: 0.0,
            },
            inverter: Inverter {
                fidelity: Fidelity::Average,
                modulation: Modulation::Svpwm,
                bus_voltage: 48.0,
                pwm_hz: 10_000,
                deadtime_ns: 500.0,
                on_resistance: 0.008,
                diode_drop: 0.7,
                duty_min: 0.02,
                duty_max: 0.99,
            },
            control: Control {
                mode: ControlMode::Speed,
                current_kp_d: 1.0,
                current_kp_q: 1.0,
                current_ki: 1500.0,
                current_limit: 12.0,
                feedforward: true,
                angle_delay_cycles: 0.0,
                pwm_delay_cycles: 1,
                speed_kp: 0.08,
                speed_ki: 0.8,
                speed_kd: 0.0,
                speed_divider: 10,
                max_motor_rpm: 6000.0,
                position_kp: 12.0,
            },
            experiment: Experiment {
                prealigned: true,
                motor_temperature: 25.0,
                inverter_temperature: 25.0,
                motor_encoder_valid: true,
                output_encoder_valid: true,
                forced_angle_rad: 0.0,
                excitation: Excitation::Step,
                amplitude: 60.0,
                start_time: 0.05,
                frequency: 1.0,
                sweep_end_hz: 20.0,
                load_nm: 1.0,
                load_time: 0.8,
                duration: 3.0,
                substeps: 8,
                sample_every: 4,
            },
        }
    }
}
impl Config {
    pub fn pwm_period(&self) -> f64 {
        self.firmware
            .as_ref()
            .map_or(1.0 / self.inverter.pwm_hz as f64, |f| f.period())
    }
    pub fn dt(&self) -> f64 {
        self.pwm_period() / self.experiment.substeps as f64
    }
    pub fn sample_hz(&self) -> f64 {
        1.0 / (self.dt() * self.experiment.sample_every as f64)
    }
    pub fn target(&self, time: f64) -> f64 {
        if !self.control.mode.has_target() {
            return 0.0;
        }
        let e = &self.experiment;
        let t = time - e.start_time;
        if t < 0.0 {
            return 0.0;
        }
        let value = match e.excitation {
            Excitation::Step => 1.0,
            Excitation::Sine => (TAU * e.frequency * t).sin(),
            Excitation::Sweep => {
                let slope = (e.sweep_end_hz - e.frequency) / (e.duration - e.start_time);
                (TAU * (e.frequency * t + 0.5 * slope * t * t)).sin()
            }
        };
        e.amplitude * value
    }
    pub fn validate(&self) -> Result<(), String> {
        if let Some(firmware) = &self.firmware {
            if !firmware.period().is_finite() || firmware.period() <= 0.0 || firmware.period() > 1.0
            {
                return Err("固件采样周期无效，请从当前工程重新构建。".into());
            }
            if !firmware.supports(self.control.mode) {
                return Err("当前工程生成的固件没有启用此控制模式。".into());
            }
        } else if !matches!(
            self.control.mode,
            ControlMode::Current | ControlMode::Speed | ControlMode::Position
        ) {
            return Err("此模式需要绑定当前工程生成的固件控制链。".into());
        }
        for value in [
            self.experiment.motor_temperature,
            self.experiment.inverter_temperature,
            self.experiment.forced_angle_rad,
        ] {
            if !value.is_finite() || value.abs() > 1e6 {
                return Err("传感器初始值无效。".into());
            }
        }
        if self.version != 1 {
            return Err("不支持的仿真方案版本。".into());
        }
        let m = &self.motor;
        let g = &self.gear;
        let i = &self.inverter;
        let c = &self.control;
        let e = &self.experiment;
        for (name, value) in [
            ("相电阻", m.resistance),
            ("Ld", m.ld),
            ("Lq", m.lq),
            ("磁链", m.flux),
            ("转子惯量", m.inertia),
            ("减速比", g.ratio),
            ("负载惯量", g.load_inertia),
            ("母线电压", i.bus_voltage),
            ("电流环 d 轴 Kp", c.current_kp_d),
            ("电流环 q 轴 Kp", c.current_kp_q),
            ("电流环 Ki", c.current_ki),
            ("电流限幅", c.current_limit),
            ("电机最大转速", c.max_motor_rpm),
            ("仿真时长", e.duration),
            ("信号频率", e.frequency),
            ("扫频终止频率", e.sweep_end_hz),
        ] {
            if !value.is_finite() || value <= 0.0 || value > 1e9 {
                return Err(format!("{name}必须是有限正数（不超过 1e9）。"));
            }
        }
        for (name, value) in [
            ("电机阻尼", m.damping),
            ("刚度", g.stiffness),
            ("传动阻尼", g.damping),
            ("回差", g.backlash_rad),
            ("负载阻尼", g.load_damping),
            ("库仑摩擦", g.friction),
            ("重力矩", g.gravity_nm),
            ("死区", i.deadtime_ns),
            ("导通电阻", i.on_resistance),
            ("二极管压降", i.diode_drop),
            ("速度 Kp", c.speed_kp),
            ("速度 Ki", c.speed_ki),
            ("速度 Kd", c.speed_kd),
            ("位置 Kp", c.position_kp),
            ("角度补偿", c.angle_delay_cycles),
            ("指令开始时间", e.start_time),
            ("负载开始时间", e.load_time),
        ] {
            if !value.is_finite() || !(0.0..=1e9).contains(&value) {
                return Err(format!("{name}必须是有限非负数（不超过 1e9）。"));
            }
        }
        if !e.amplitude.is_finite()
            || !e.load_nm.is_finite()
            || e.amplitude.abs() > 1e6
            || e.load_nm.abs() > 1e6
        {
            return Err("指令或负载无效，绝对值不得超过 1e6。".into());
        }
        if !(1..=100).contains(&m.pole_pairs)
            || !(1.0..=1e4).contains(&g.ratio)
            || !g.efficiency.is_finite()
            || !(0.01..=1.0).contains(&g.efficiency)
        {
            return Err("请检查极对数（1～100）、减速比（1～10000）和效率（0.01～1）。".into());
        }
        if !(100..=100_000).contains(&i.pwm_hz)
            || !(4..=4096).contains(&e.substeps)
            || e.sample_every == 0
            || e.sample_every > e.substeps
            || c.speed_divider == 0
            || c.speed_divider > 1000
            || c.pwm_delay_cycles > 10
        {
            return Err("PWM、积分细分、记录间隔或控制分频超出范围。".into());
        }
        if i.fidelity == Fidelity::Switching
            && (e.substeps < 32 || e.substeps / e.sample_every < 16)
        {
            return Err("开关模型每个 PWM 周期至少细分 32 步，至少记录 16 点。".into());
        }
        if !i.duty_min.is_finite()
            || !i.duty_max.is_finite()
            || i.duty_min < 0.0
            || i.duty_max > 1.0
            || i.duty_min >= i.duty_max
            || i.deadtime_ns * 1e-9 / self.pwm_period() >= 0.1
        {
            return Err("请检查占空比上下限；死区应小于 PWM 周期的 10%。".into());
        }
        if (c.mode.has_target() && e.start_time >= e.duration) || e.duration > 3600.0 {
            return Err("指令开始时间应早于结束时间；单次仿真最长 3600 s。".into());
        }
        let fastest = if e.excitation == Excitation::Sweep {
            e.frequency.max(e.sweep_end_hz)
        } else {
            e.frequency
        };
        let command_hz =
            self.firmware
                .as_ref()
                .map_or(1.0 / self.pwm_period() / c.speed_divider as f64, |f| {
                    let cfg = &f.parameters["config"];
                    let command = cfg["task_period_us"][0].as_f64().unwrap_or(f64::INFINITY);
                    let control = if c.mode != ControlMode::Current {
                        cfg["task_period_us"][3].as_f64().unwrap_or(f64::INFINITY)
                    } else {
                        f.period() * 1e6 * cfg["current_divider"].as_f64().unwrap_or(1.0)
                    };
                    1e6 / command.max(control)
                });
        if c.mode.has_target() && e.excitation != Excitation::Step && fastest >= command_hz / 2.0 {
            return Err("激励频率应低于指令与控制更新频率的一半。".into());
        }
        let electrical = m.ld.min(m.lq) / (m.resistance + i.on_resistance);
        let resonance =
            (g.stiffness * (1.0 / (m.inertia * g.ratio.powi(2)) + 1.0 / g.load_inertia)).sqrt();
        let mechanical_decay =
            g.damping * (1.0 / (m.inertia * g.ratio.powi(2)) + 1.0 / g.load_inertia);
        if self.dt() > electrical / 10.0
            || (g.elastic && self.dt() * resonance.max(mechanical_decay) > 0.2)
            || self.dt() * c.max_motor_rpm * TAU / 60.0 * m.pole_pairs as f64 > 0.2
        {
            return Err("积分步长过大，请增加每 PWM 周期的积分细分。".into());
        }
        if g.elastic && g.stiffness == 0.0 {
            return Err("弹性传动需要大于零的扭转刚度。".into());
        }
        Ok(())
    }
}
fn yes() -> bool {
    true
}
fn room_temperature() -> f64 {
    25.0
}
