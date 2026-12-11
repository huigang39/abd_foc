#![allow(dead_code)]
pub mod analysis;
pub use rtscope::{LinePattern, cli, fft, fft::*, plot, svg};
mod display;
use display::{catalog, readout, styles};
pub use readout::{ReadoutMean, ReadoutSnapshot};
pub use catalog::SignalCatalog;
mod buffer;
mod overview;
pub use overview::Overview;
pub use buffer::ScopeBuffer;
pub use analysis::{SPECTRUM_MAX_SAMPLES, envelope, spectrum_indices, window_indices};
pub use styles::{CurveStyle, Styles};

pub const MAX_HISTORY_SAMPLES: usize = 200_000;

use crate::Sample;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Signal {
    Channel {
        index: usize,
        name: &'static str,
        unit: &'static str,
        key: &'static str,
    },
    Memory(std::sync::Arc<crate::MemoryVariable>),
    MotorSpeed,
    QCurrent,
    BusVoltage,
    SpeedTarget,
    Position,
    ElectromagneticTorque,
    LoadTorque,
    InverterTemperature,
    MotorTemperature,
    CurrentTarget,
    CommandMode,
    CommandControlword,
    CommandSequence,
    CommandLive,
    PositionTarget,
    TorqueTarget,
    MotorPosition,
    ElectricalAngle,
}

impl Signal {
    pub fn readout_label(&self) -> &str {
        self.label()
    }
    pub fn style_key(&self) -> String {
        match self {
            Self::Memory(v) => format!(
                "memory:{:08x}:{:?}:{}:{}",
                v.address, v.scalar, v.little_endian, v.name
            ),
            Self::Channel { key, .. } => format!("channel:{key}"),
            _ => format!("signal:{}", self.csv_name()),
        }
    }
    pub fn display_unit(&self, units: crate::units::DisplayUnits) -> &'static str {
        match self {
            Self::MotorSpeed | Self::SpeedTarget => units.speed.label(),
            Self::Position
            | Self::PositionTarget
            | Self::MotorPosition
            | Self::ElectricalAngle => units.position.label(),
            _ => self.unit(),
        }
    }
    pub fn display_scale(&self, units: crate::units::DisplayUnits) -> f64 {
        match self {
            Self::MotorSpeed | Self::SpeedTarget => units.speed.scale(),
            Self::Position
            | Self::PositionTarget
            | Self::MotorPosition
            | Self::ElectricalAngle => units.position.scale(),
            _ => 1.0,
        }
    }
    pub fn display_value(&self, sample: &Sample, units: crate::units::DisplayUnits) -> f64 {
        self.value(sample) * self.display_scale(units)
    }
    pub fn color_index(&self) -> usize {
        if let Self::Channel { index, .. } = self {
            return *index % 9;
        }
        if let Self::Memory(variable) = self {
            return variable.id as usize % 9;
        }
        Self::ALL
            .iter()
            .position(|signal| signal == self)
            .unwrap_or(0)
            % 9
    }
    pub const ALL: [Self; 18] = [
        Self::MotorSpeed,
        Self::QCurrent,
        Self::BusVoltage,
        Self::SpeedTarget,
        Self::Position,
        Self::ElectromagneticTorque,
        Self::LoadTorque,
        Self::InverterTemperature,
        Self::MotorTemperature,
        Self::CurrentTarget,
        Self::CommandMode,
        Self::CommandControlword,
        Self::CommandSequence,
        Self::CommandLive,
        Self::PositionTarget,
        Self::TorqueTarget,
        Self::MotorPosition,
        Self::ElectricalAngle,
    ];

    pub fn label(&self) -> &str {
        match self {
            Self::Channel { name, .. } => name,
            Self::Memory(v) => &v.name,
            Self::MotorSpeed => crate::tr!("operation.motor_speed"),
            Self::QCurrent => crate::tr!("operation.current_q"),
            Self::BusVoltage => crate::tr!("telemetry.bus_voltage"),
            Self::SpeedTarget => "速度指令",
            Self::Position => crate::tr!("telemetry.position"),
            Self::ElectromagneticTorque => crate::tr!("telemetry.electromagnetic_torque"),
            Self::LoadTorque => crate::tr!("telemetry.load_torque"),
            Self::InverterTemperature => crate::tr!("telemetry.inverter_temperature"),
            Self::MotorTemperature => crate::tr!("telemetry.motor_temperature"),
            Self::CurrentTarget => "电流指令",
            Self::PositionTarget => "位置指令",
            Self::TorqueTarget => "力矩指令",
            Self::CommandMode => "控制模式",
            Self::CommandControlword => "控制字",
            Self::CommandSequence => "指令序号",
            Self::CommandLive => "指令生效",
            Self::MotorPosition => "电机位置",
            Self::ElectricalAngle => "电角度",
        }
    }

    pub fn unit(&self) -> &'static str {
        match self {
            Self::Channel { unit, .. } => unit,
            Self::Memory(_) => "",
            Self::MotorSpeed | Self::SpeedTarget => "rpm",
            Self::QCurrent | Self::CurrentTarget => "A",
            Self::BusVoltage => "V",
            Self::Position
            | Self::PositionTarget
            | Self::MotorPosition
            | Self::ElectricalAngle => "rad",
            Self::ElectromagneticTorque | Self::LoadTorque | Self::TorqueTarget => "N·m",
            Self::InverterTemperature | Self::MotorTemperature => "°C",
            Self::CommandMode
            | Self::CommandControlword
            | Self::CommandSequence
            | Self::CommandLive => "",
        }
    }

    pub fn csv_name(&self) -> &str {
        match self {
            Self::Channel { key, .. } => key,
            Self::Memory(v) => &v.name,
            Self::MotorSpeed => "output_rpm",
            Self::QCurrent => "iq_a",
            Self::BusVoltage => "bus_v",
            Self::SpeedTarget => "mcu_command_speed_rpm",
            Self::Position => "output_position_rad",
            Self::ElectromagneticTorque => "electromagnetic_torque_nm",
            Self::LoadTorque => "load_torque_nm",
            Self::InverterTemperature => "inverter_temperature_c",
            Self::MotorTemperature => "motor_temperature_c",
            Self::CurrentTarget => "mcu_command_iq_a",
            Self::PositionTarget => "mcu_command_position_rad",
            Self::TorqueTarget => "mcu_command_torque_nm",
            Self::CommandMode => "mcu_command_mode",
            Self::CommandControlword => "mcu_command_controlword",
            Self::CommandSequence => "mcu_command_sequence",
            Self::CommandLive => "mcu_command_live",
            Self::MotorPosition => "motor_position_rad",
            Self::ElectricalAngle => "electrical_angle_rad",
        }
    }

    pub fn value(&self, sample: &Sample) -> f64 {
        match self {
            Self::Channel { index, .. } => sample.channels.get(*index).copied().unwrap_or(f64::NAN),
            Self::Memory(v) => sample
                .variables
                .iter()
                .find(|r| r.variable.id == v.id)
                .map_or(f64::NAN, |r| r.value),
            Self::MotorSpeed => sample.speed_rpm,
            Self::QCurrent => sample.iq_a,
            Self::BusVoltage => sample.bus_v,
            Self::SpeedTarget => sample.command_speed_rpm.unwrap_or(f64::NAN),
            Self::Position => sample.position_rad.unwrap_or(f64::NAN),
            Self::ElectromagneticTorque => sample.electromagnetic_torque_nm.unwrap_or(f64::NAN),
            Self::LoadTorque => sample.load_torque_nm.unwrap_or(f64::NAN),
            Self::InverterTemperature => sample.inverter_temperature_c.unwrap_or(f64::NAN),
            Self::MotorTemperature => sample.motor_temperature_c.unwrap_or(f64::NAN),
            Self::CurrentTarget => sample.command_iq_a.unwrap_or(f64::NAN),
            Self::PositionTarget => sample.command_position_rad.unwrap_or(f64::NAN),
            Self::TorqueTarget => sample.command_torque_nm.unwrap_or(f64::NAN),
            Self::CommandMode => sample.command_mode.map_or(f64::NAN, |v| v as f64),
            Self::CommandControlword => sample.command_controlword.map_or(f64::NAN, |v| v as f64),
            Self::CommandSequence => sample.command_sequence.map_or(f64::NAN, |v| v as f64),
            Self::CommandLive => sample.command_live.map_or(f64::NAN, |v| u8::from(v) as f64),
            Self::MotorPosition => sample.motor_position_rad,
            Self::ElectricalAngle => sample.electrical_angle_rad.unwrap_or(f64::NAN),
        }
    }

    pub fn is_command(&self) -> bool {
        matches!(
            self,
            Self::SpeedTarget
                | Self::PositionTarget
                | Self::TorqueTarget
                | Self::CurrentTarget
                | Self::CommandMode
                | Self::CommandControlword
                | Self::CommandSequence
                | Self::CommandLive
        )
    }

    pub fn assign(&self, sample: &mut Sample, value: f64) {
        let optional = value.is_finite().then_some(value);
        match self {
            Self::Channel { index, .. } => {
                let mut channels = sample.channels.to_vec();
                channels.resize(channels.len().max(*index + 1), f64::NAN);
                channels[*index] = value;
                sample.channels = channels.into();
            }
            Self::Memory(v) => {
                let mut values = sample.variables.to_vec();
                if let Some(reading) = values.iter_mut().find(|r| r.variable.id == v.id) {
                    reading.value = value;
                } else {
                    values.push(crate::VariableReading {
                        variable: v.clone(),
                        value,
                    });
                }
                sample.variables = values.into();
            }
            Self::MotorSpeed => sample.speed_rpm = value,
            Self::QCurrent => sample.iq_a = value,
            Self::BusVoltage => sample.bus_v = value,
            Self::SpeedTarget => {
                sample.command_speed_rpm = optional;
                sample.target_rpm = value;
            }
            Self::Position => {
                sample.position_rad = optional;
                sample.output_position_rad = value;
            }
            Self::ElectromagneticTorque => sample.electromagnetic_torque_nm = optional,
            Self::LoadTorque => sample.load_torque_nm = optional,
            Self::InverterTemperature => sample.inverter_temperature_c = optional,
            Self::MotorTemperature => sample.motor_temperature_c = optional,
            Self::CurrentTarget => sample.command_iq_a = optional,
            Self::PositionTarget => sample.command_position_rad = optional,
            Self::TorqueTarget => sample.command_torque_nm = optional,
            Self::CommandMode => sample.command_mode = optional.map(|v| v as i8),
            Self::CommandControlword => sample.command_controlword = optional.map(|v| v as u16),
            Self::CommandSequence => sample.command_sequence = optional.map(|v| v as u32),
            Self::CommandLive => sample.command_live = optional.map(|v| v != 0.0),
            Self::MotorPosition => sample.motor_position_rad = value,
            Self::ElectricalAngle => sample.electrical_angle_rad = optional,
        }
    }
}

#[derive(Clone)]
pub struct SignalPanel {
    pub id: u64,
    pub signals: Vec<Signal>,
}

#[derive(Clone, Default)]
pub struct Signals {
    items: Vec<Signal>,
    panels: Vec<SignalPanel>,
    next_id: u64,
    active: Option<u64>,
}

impl Signals {
    pub fn standard() -> Self {
        let mut signals = Self::default();
        signals.add(Signal::MotorSpeed);
        signals
    }
    pub fn items(&self) -> &[Signal] {
        &self.items
    }

    pub fn add(&mut self, signal: Signal) {
        self.drop_on(signal, self.active, false);
    }

    pub fn add_panel(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.panels.push(SignalPanel {
            id,
            signals: Vec::new(),
        });
        self.active = Some(id);
        id
    }

    pub fn remove(&mut self, signal: Signal) {
        let mut emptied = Vec::new();
        for panel in &mut self.panels {
            if panel.signals.contains(&signal) {
                panel.signals.retain(|item| *item != signal);
                if panel.signals.is_empty() {
                    emptied.push(panel.id);
                }
            }
        }
        self.panels.retain(|panel| !emptied.contains(&panel.id));
        if self.active.is_some_and(|active| !self.panels.iter().any(|p| p.id == active)) {
            self.active = self.panels.first().map(|p| p.id);
        }
        self.items.retain(|item| *item != signal);
    }

    pub fn remove_from(&mut self, panel_id: u64, signal: Signal) {
        if let Some(panel) = self
            .panels
            .iter_mut()
            .find(|panel| panel.id == panel_id)
        {
            panel.signals.retain(|item| *item != signal);
        }
        if !self
            .panels
            .iter()
            .any(|panel| panel.signals.contains(&signal))
        {
            self.items.retain(|item| *item != signal);
        }
    }

    pub fn remove_panel(&mut self, id: u64) {
        self.panels.retain(|panel| panel.id != id);
        if self.active == Some(id) {
            self.active = self.panels.first().map(|p| p.id);
        }
        self.items.retain(|item| {
            self.panels.iter().any(|panel| panel.signals.contains(item))
        });
    }

    pub fn groups(&self) -> Vec<Vec<Signal>> {
        self.panels
            .iter()
            .map(|panel| panel.signals.clone())
            .collect()
    }

    pub fn panels(&self) -> &[SignalPanel] {
        &self.panels
    }

    pub fn drop_on(&mut self, signal: Signal, target: Option<u64>, shift: bool) {
        let target = target.or(self.active);
        let index = if shift {
            None
        } else {
            self.panels
                .iter()
                .position(|panel| Some(panel.id) == target)
                .or_else(|| (!self.panels.is_empty()).then_some(0))
        };
        if let Some(index) = index {
            let panel = &mut self.panels[index];
            if !panel.signals.contains(&signal) {
                panel.signals.push(signal.clone());
            }
            self.active = Some(panel.id);
        } else {
            let id = self.next_id;
            self.next_id += 1;
            self.panels.push(SignalPanel {
                id,
                signals: vec![signal.clone()],
            });
            self.active = Some(id);
        }
        if !self.items.contains(&signal) {
            self.items.push(signal);
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct Statistics {
    pub latest: f64,
    pub mean: f64,
    pub max: f64,
    pub min: f64,
    pub rms: f64,
    pub peak_to_peak: f64,
    pub count: usize,
}
pub fn statistics(values: impl Iterator<Item = f64>) -> Statistics {
    let mut s = Statistics {
        latest: f64::NAN,
        ..Statistics::default()
    };
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    for x in values.filter(|x| x.is_finite()) {
        s.count += 1;
        s.latest = x;
        s.mean += x;
        s.rms += x * x;
        min = min.min(x);
        max = max.max(x);
    }
    if s.count > 0 {
        s.mean /= s.count as f64;
        s.max = max;
        s.min = min;
        s.rms = (s.rms / s.count as f64).sqrt();
        s.peak_to_peak = max - min;
    }
    s
}
pub fn csv(samples: &[Sample]) -> String {
    csv_selected(
        samples,
        &[
            Signal::QCurrent,
            Signal::MotorSpeed,
            Signal::SpeedTarget,
            Signal::BusVoltage,
        ],
    )
}

pub fn csv_selected(samples: &[Sample], signals: &[Signal]) -> String {
    let mut out = String::from("seconds");
    for signal in signals {
        out.push(',');
        let name = signal.csv_name();
        if name.contains([',', '"', '\n', '\r']) {
            out.push('"');
            out.push_str(&name.replace('"', "\"\""));
            out.push('"');
        } else {
            out.push_str(name);
        }
    }
    out.push('\n');
    for sample in samples {
        out.push_str(&format!("{:.6}", sample.time));
        for signal in signals {
            out.push(',');
            let value = signal.value(sample);
            if value.is_finite() {
                out.push_str(&format!("{value:.6}"));
            }
        }
        out.push('\n');
    }
    out
}

