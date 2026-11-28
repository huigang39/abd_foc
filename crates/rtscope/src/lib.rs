pub mod fft;
pub use fft::*;
pub mod analysis;
pub use analysis::{SPECTRUM_MAX_SAMPLES, envelope, spectrum_indices, window_indices};

pub const MAX_HISTORY_SAMPLES: usize = 200_000;

use rtcore::Sample;
use std::collections::VecDeque;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Signal {
    Channel {
        index: usize,
        name: &'static str,
        unit: &'static str,
        key: &'static str,
    },
    Memory(std::sync::Arc<rtcore::MemoryVariable>),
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
}

impl Signal {
    pub fn readout_label(&self) -> &str {
        match self {
            Self::SpeedTarget => "速度",
            Self::CurrentTarget => "电流",
            Self::CommandMode => "模式",
            Self::CommandSequence => "序号",
            Self::CommandLive => "有效性",
            _ => self.label(),
        }
    }
    pub fn display_unit(&self, units: rtcore::units::DisplayUnits) -> &'static str {
        match self {
            Self::MotorSpeed | Self::SpeedTarget => units.speed.label(),
            Self::Position => units.position.label(),
            _ => self.unit(),
        }
    }
    pub fn display_scale(&self, units: rtcore::units::DisplayUnits) -> f64 {
        match self {
            Self::MotorSpeed | Self::SpeedTarget => units.speed.scale(),
            Self::Position => units.position.scale(),
            _ => 1.0,
        }
    }
    pub fn display_value(&self, sample: &Sample, units: rtcore::units::DisplayUnits) -> f64 {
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
    pub const ALL: [Self; 14] = [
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
    ];

    pub fn label(&self) -> &str {
        match self {
            Self::Channel { name, .. } => name,
            Self::Memory(v) => &v.name,
            Self::MotorSpeed => rtcore::tr!("operation.motor_speed"),
            Self::QCurrent => rtcore::tr!("operation.current_q"),
            Self::BusVoltage => rtcore::tr!("field.bus_voltage"),
            Self::SpeedTarget => "速度指令",
            Self::Position => rtcore::tr!("telemetry.position"),
            Self::ElectromagneticTorque => rtcore::tr!("telemetry.electromagnetic_torque"),
            Self::LoadTorque => rtcore::tr!("telemetry.load_torque"),
            Self::InverterTemperature => rtcore::tr!("telemetry.inverter_temperature"),
            Self::MotorTemperature => rtcore::tr!("telemetry.motor_temperature"),
            Self::CurrentTarget => "电流指令",
            Self::CommandMode => "控制模式",
            Self::CommandControlword => "控制字",
            Self::CommandSequence => "指令序号",
            Self::CommandLive => "指令有效",
        }
    }

    pub fn unit(&self) -> &'static str {
        match self {
            Self::Channel { unit, .. } => unit,
            Self::Memory(_) => "",
            Self::MotorSpeed | Self::SpeedTarget => "RPM",
            Self::QCurrent | Self::CurrentTarget => "A",
            Self::BusVoltage => "V",
            Self::Position => "rad",
            Self::ElectromagneticTorque | Self::LoadTorque => "N·m",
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
            Self::CommandMode => "mcu_command_mode",
            Self::CommandControlword => "mcu_command_controlword",
            Self::CommandSequence => "mcu_command_sequence",
            Self::CommandLive => "mcu_command_live",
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
            Self::CommandMode => sample.command_mode.map_or(f64::NAN, |v| v as f64),
            Self::CommandControlword => sample.command_controlword.map_or(f64::NAN, |v| v as f64),
            Self::CommandSequence => sample.command_sequence.map_or(f64::NAN, |v| v as f64),
            Self::CommandLive => sample.command_live.map_or(f64::NAN, |v| u8::from(v) as f64),
        }
    }

    pub fn is_command(&self) -> bool {
        matches!(
            self,
            Self::SpeedTarget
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
                    values.push(rtcore::VariableReading {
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
            Self::CommandMode => sample.command_mode = optional.map(|v| v as i8),
            Self::CommandControlword => sample.command_controlword = optional.map(|v| v as u16),
            Self::CommandSequence => sample.command_sequence = optional.map(|v| v as u32),
            Self::CommandLive => sample.command_live = optional.map(|v| v != 0.0),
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

    pub fn remove(&mut self, signal: Signal) {
        for panel in &mut self.panels {
            panel.signals.retain(|item| *item != signal);
        }
        self.panels.retain(|panel| !panel.signals.is_empty());
        self.items.retain(|item| *item != signal);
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

#[derive(Default)]
pub struct ScopeBuffer {
    samples: VecDeque<Sample>,
    session: Option<u64>,
    retention: f64,
}
#[derive(Clone, Copy, Default)]
pub struct Statistics {
    pub mean: f64,
    pub rms: f64,
    pub peak_to_peak: f64,
    pub count: usize,
}
impl ScopeBuffer {
    pub fn set_retention(&mut self, seconds: f64) {
        self.retention = if seconds.is_finite() && seconds > 0.0 {
            seconds
        } else {
            0.0
        };
        self.trim();
    }
    pub fn push(&mut self, samples: impl IntoIterator<Item = Sample>) {
        for sample in samples {
            if !sample.time.is_finite() || sample.time < 0.0 {
                continue;
            }
            if self.session != Some(sample.session) {
                self.samples.clear();
                self.session = Some(sample.session);
            }
            if self
                .samples
                .back()
                .is_some_and(|last| sample.time <= last.time)
            {
                continue;
            }
            if self.samples.len() >= MAX_HISTORY_SAMPLES {
                self.samples.pop_front();
            }
            self.samples.push_back(sample);
        }
        self.trim();
    }
    fn trim(&mut self) {
        if self.retention <= 0.0 {
            return;
        }
        let Some(end) = self.samples.back().map(|s| s.time) else {
            return;
        };
        while self
            .samples
            .front()
            .is_some_and(|s| s.time < end - self.retention)
        {
            self.samples.pop_front();
        }
    }
    pub fn clear(&mut self) {
        self.samples.clear();
        self.session = None;
    }
    pub fn samples(&self) -> &VecDeque<Sample> {
        &self.samples
    }
    pub fn len(&self) -> usize {
        self.samples.len()
    }
    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }
}
pub fn statistics(values: impl Iterator<Item = f64>) -> Statistics {
    let mut s = Statistics::default();
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    for x in values.filter(|x| x.is_finite()) {
        s.count += 1;
        s.mean += x;
        s.rms += x * x;
        min = min.min(x);
        max = max.max(x);
    }
    if s.count > 0 {
        s.mean /= s.count as f64;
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
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn optional_telemetry_is_exported_without_fabricating_zeroes() {
        let sample = Sample {
            position_rad: Some(1.25),
            inverter_temperature_c: Some(31.5),
            ..Default::default()
        };
        let signals = [
            Signal::Position,
            Signal::LoadTorque,
            Signal::InverterTemperature,
        ];
        assert_eq!(
            csv_selected(std::slice::from_ref(&sample), &signals),
            "seconds,output_position_rad,load_torque_nm,inverter_temperature_c\n0.000000,1.250000,,31.500000\n"
        );
        assert!(Signal::LoadTorque.value(&sample).is_nan());
    }
    #[test]
    fn long_captures_are_bounded_and_invalid_timestamps_cannot_break_search() {
        let mut buffer = ScopeBuffer::default();
        buffer.push((0..MAX_HISTORY_SAMPLES + 25).map(|i| Sample {
            time: i as f64,
            session: 1,
            ..Default::default()
        }));
        assert_eq!(buffer.len(), MAX_HISTORY_SAMPLES);
        assert_eq!(buffer.samples().front().unwrap().time, 25.0);
        buffer.push([
            Sample {
                time: f64::NAN,
                session: 1,
                ..Default::default()
            },
            Sample {
                time: 1.0,
                session: 1,
                ..Default::default()
            },
        ]);
        assert_eq!(buffer.samples().front().unwrap().time, 25.0);
        assert_eq!(buffer.len(), MAX_HISTORY_SAMPLES);
    }
    #[test]
    fn a_new_session_cannot_join_an_old_trace() {
        let mut b = ScopeBuffer::default();
        b.push([
            Sample {
                session: 1,
                time: 10.0,
                ..Default::default()
            },
            Sample {
                session: 2,
                time: 0.0,
                ..Default::default()
            },
        ]);
        assert_eq!(b.len(), 1);
    }
    #[test]
    fn retention_keeps_only_the_newest_saved_duration() {
        let mut b = ScopeBuffer::default();
        b.set_retention(5.0);
        b.push((0..=1000).map(|i| Sample {
            session: 1,
            time: i as f64 * 0.5,
            ..Default::default()
        }));
        assert_eq!(b.len(), 11);
        assert_eq!(b.samples().front().map(|s| s.time), Some(495.0));
    }

    #[test]
    fn zero_retention_keeps_all_history() {
        let mut b = ScopeBuffer::default();
        b.push((0..10_000).map(|i| Sample {
            session: 1,
            time: i as f64 * 0.5,
            ..Default::default()
        }));
        assert_eq!(b.len(), 10_000);
    }

    #[test]
    fn shrinking_retention_drops_older_history_immediately() {
        let mut b = ScopeBuffer::default();
        b.push((0..=100).map(|i| Sample {
            session: 1,
            time: i as f64,
            ..Default::default()
        }));
        b.set_retention(10.0);
        assert_eq!(b.len(), 11);
    }

    #[test]
    fn statistics_use_recorded_values() {
        let s = statistics([1.0, 2.0, 3.0].into_iter());
        assert_eq!(s.mean, 2.0);
        assert_eq!(s.peak_to_peak, 2.0);
        assert!((s.rms - (14.0f64 / 3.0).sqrt()).abs() < 1e-10);
    }

    #[test]
    fn normal_drop_targets_existing_panel_and_shift_alone_creates_another() {
        let mut selected = Signals::default();
        selected.add(Signal::QCurrent);
        let first = selected.panels()[0].id;
        selected.drop_on(Signal::MotorSpeed, Some(first), false);
        selected.drop_on(Signal::QCurrent, Some(first), false);
        assert_eq!(
            selected.groups(),
            vec![vec![Signal::QCurrent, Signal::MotorSpeed]]
        );
        selected.drop_on(Signal::BusVoltage, Some(first), true);
        let second = selected.panels()[1].id;
        selected.drop_on(Signal::SpeedTarget, Some(first), false);
        selected.drop_on(Signal::QCurrent, Some(second), false);
        assert_eq!(
            selected.groups(),
            vec![
                vec![Signal::QCurrent, Signal::MotorSpeed, Signal::SpeedTarget],
                vec![Signal::BusVoltage, Signal::QCurrent]
            ]
        );
        selected.remove(Signal::MotorSpeed);
        assert_eq!(selected.panels()[1].id, second);
        assert_eq!(selected.items().len(), 3);
    }

    #[test]
    fn command_signals_never_substitute_host_targets() {
        let mut sample = Sample {
            target_rpm: 99.0,
            ..Default::default()
        };
        assert!(Signal::SpeedTarget.value(&sample).is_nan());
        sample.command_speed_rpm = Some(12.0);
        assert_eq!(Signal::SpeedTarget.value(&sample), 12.0);
    }

    #[test]
    fn csv_contains_only_dropped_signals_in_their_display_order() {
        let sample = Sample {
            time: 0.5,
            iq_a: 1.25,
            speed_rpm: 300.0,
            target_rpm: 500.0,
            bus_v: 48.0,
            ..Default::default()
        };
        assert_eq!(
            csv_selected(&[sample], &[Signal::BusVoltage, Signal::QCurrent]),
            "seconds,bus_v,iq_a\n0.500000,48.000000,1.250000\n"
        );
    }
}
