use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape {
    #[default]
    Sine,
    Square,
    Triangle,
    Sawtooth,
    Trapezoid,
    LinearSweep,
    LogSweep,
}

impl Shape {
    pub const ALL: [Self; 7] = [
        Self::Sine,
        Self::Square,
        Self::Triangle,
        Self::Sawtooth,
        Self::Trapezoid,
        Self::LinearSweep,
        Self::LogSweep,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Sine => "正弦波",
            Self::Square => "方波 / 脉冲",
            Self::Triangle => "三角波",
            Self::Sawtooth => "锯齿波",
            Self::Trapezoid => "梯形波",
            Self::LinearSweep => "线性扫频",
            Self::LogSweep => "对数扫频",
        }
    }
    pub fn is_sweep(self) -> bool {
        matches!(self, Self::LinearSweep | Self::LogSweep)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Length {
    Continuous,
    #[default]
    Duration,
    Cycles,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Finish {
    #[default]
    Zero,
    Hold,
    Disable,
}
impl Finish {
    pub fn label(self) -> &'static str {
        match self {
            Self::Zero => "归零",
            Self::Hold => "保持末值",
            Self::Disable => "失能",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub shape: Shape,

    pub amplitude: f64,
    pub offset: f64,
    pub frequency_hz: f64,
    pub phase_deg: f64,
    pub duty: f64,
    pub edge_fraction: f64,
    pub invert: bool,
    pub sweep_end_hz: f64,
    pub sweep_s: f64,
    pub delay_s: f64,
    pub ramp_s: f64,
    pub length: Length,
    pub duration_s: f64,
    pub cycles: u32,
    pub finish: Finish,
    pub update_hz: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            shape: Shape::Sine,
            amplitude: 0.1,
            offset: 0.0,
            frequency_hz: 0.5,
            phase_deg: 0.0,
            duty: 0.5,
            edge_fraction: 0.1,
            invert: false,
            sweep_end_hz: 5.0,
            sweep_s: 10.0,
            delay_s: 0.0,
            ramp_s: 0.0,
            length: Length::Duration,
            duration_s: 10.0,
            cycles: 5,
            finish: Finish::Zero,
            update_hz: 1000,
        }
    }
}

impl Config {
    pub fn for_mode(mode: crate::ControlMode) -> Self {
        Self {
            amplitude: if mode.speed_target() { 60.0 / TAU } else { 0.1 },
            ..Self::default()
        }
    }
    pub fn period_s(&self) -> f64 {
        if self.shape.is_sweep() {
            self.sweep_s
        } else {
            1.0 / self.frequency_hz
        }
    }
    pub fn active_duration(&self) -> Option<f64> {
        match self.length {
            Length::Continuous => None,
            Length::Duration => Some(self.duration_s),
            Length::Cycles => Some(self.cycles as f64 * self.period_s()),
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        for value in [
            self.amplitude,
            self.offset,
            self.frequency_hz,
            self.phase_deg,
            self.duty,
            self.edge_fraction,
            self.sweep_end_hz,
            self.sweep_s,
            self.delay_s,
            self.ramp_s,
            self.duration_s,
        ] {
            if !value.is_finite() {
                return Err("波形参数必须是有限数值。".into());
            }
        }
        if self.amplitude < 0.0 || self.offset.abs() + self.amplitude > f32::MAX as f64 {
            return Err("幅值必须非负，偏置与幅值之和不能超出指令范围。".into());
        }
        if !(20..=1000).contains(&self.update_hz) {
            return Err("指令更新频率应为 20～1000 Hz。".into());
        }
        let maximum = self.update_hz as f64 / 20.0;
        if self.frequency_hz < 0.001
            || self.frequency_hz > maximum
            || (self.shape.is_sweep() && (self.sweep_end_hz < 0.001 || self.sweep_end_hz > maximum))
        {
            return Err(format!(
                "波形频率应为 0.001～{maximum} Hz（每周期至少 20 次指令更新）。"
            ));
        }
        if !(0.01..=0.99).contains(&self.duty) {
            return Err("占空比应为 1%～99%。".into());
        }
        if self.shape == Shape::Trapezoid
            && (self.edge_fraction <= 0.0 || self.edge_fraction > self.duty.min(1.0 - self.duty))
        {
            return Err("梯形波每段斜坡比例须大于 0，且不超过高、低电平的占比。".into());
        }
        let shortest = match self.shape {
            Shape::Square | Shape::Triangle => Some(self.duty.min(1.0 - self.duty)),
            Shape::Trapezoid => Some(self.edge_fraction),
            _ => None,
        };
        if shortest
            .is_some_and(|fraction| fraction / self.frequency_hz < 2.0 / self.update_hz as f64)
        {
            return Err("脉冲或斜坡至少需要两次指令更新，请降低频率或增大相应占比。".into());
        }
        if !(0.001..=86400.0).contains(&self.sweep_s)
            || !(0.0..=86400.0).contains(&self.delay_s)
            || !(0.0..=86400.0).contains(&self.ramp_s)
            || !(0.001..=86400.0).contains(&self.duration_s)
            || self.cycles == 0
            || self.cycles > 1_000_000
        {
            return Err("时长、延时或周期数超出范围。".into());
        }
        if self
            .active_duration()
            .is_some_and(|duration| duration > 86400.0 || self.ramp_s * 2.0 > duration)
        {
            return Err("波形总时长不能超过 24 小时，渐入与渐出各不能超过总时长的一半。".into());
        }
        Ok(())
    }

    pub fn value_at(&self, elapsed_s: f64) -> Option<f64> {
        if elapsed_s < self.delay_s {
            return Some(0.0);
        }
        let t = elapsed_s - self.delay_s;
        if self.active_duration().is_some_and(|duration| t >= duration) {
            return None;
        }
        let cycles = if self.shape.is_sweep() {
            let completed = (t / self.sweep_s).floor();
            let t = t.rem_euclid(self.sweep_s);
            if self.shape == Shape::LinearSweep {
                completed * (self.frequency_hz + self.sweep_end_hz) * self.sweep_s / 2.0
                    + self.frequency_hz * t
                    + (self.sweep_end_hz - self.frequency_hz) * t * t / (2.0 * self.sweep_s)
            } else {
                let slope = (self.sweep_end_hz / self.frequency_hz).ln() / self.sweep_s;
                if slope.abs() < 1e-12 {
                    self.frequency_hz * (completed * self.sweep_s + t)
                } else {
                    completed * self.frequency_hz * (slope * self.sweep_s).exp_m1() / slope
                        + self.frequency_hz * (slope * t).exp_m1() / slope
                }
            }
        } else {
            self.frequency_hz * t
        };
        let phase = (cycles + self.phase_deg / 360.0).rem_euclid(1.0);
        let normalized = match self.shape {
            Shape::Sine | Shape::LinearSweep | Shape::LogSweep => (TAU * phase).sin(),
            Shape::Square => {
                if phase < self.duty {
                    1.0
                } else {
                    -1.0
                }
            }
            Shape::Triangle => {
                if phase < self.duty {
                    -1.0 + 2.0 * phase / self.duty
                } else {
                    1.0 - 2.0 * (phase - self.duty) / (1.0 - self.duty)
                }
            }
            Shape::Sawtooth => 2.0 * phase - 1.0,
            Shape::Trapezoid => {
                if phase < self.edge_fraction {
                    -1.0 + 2.0 * phase / self.edge_fraction
                } else if phase < self.duty {
                    1.0
                } else if phase < self.duty + self.edge_fraction {
                    1.0 - 2.0 * (phase - self.duty) / self.edge_fraction
                } else {
                    -1.0
                }
            }
        };
        let envelope = if self.ramp_s > 0.0 {
            (t / self.ramp_s).min(1.0).min(
                self.active_duration()
                    .map_or(1.0, |end| (end - t) / self.ramp_s),
            )
        } else {
            1.0
        };
        Some(
            (self.offset + self.amplitude * normalized * if self.invert { -1.0 } else { 1.0 })
                * envelope,
        )
    }
}

#[derive(Clone, Debug)]
pub struct Status {
    pub config: Config,
    pub elapsed_s: f64,
    pub value: f64,
    pub updates: u64,
    pub actual_update_hz: f64,
}


