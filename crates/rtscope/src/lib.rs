pub mod fft;
pub use fft::*;

use rtcore::Sample;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Signal {
    MotorSpeed,
    QCurrent,
    BusVoltage,
    SpeedTarget,
}

impl Signal {
    pub const ALL: [Self; 4] = [
        Self::MotorSpeed,
        Self::QCurrent,
        Self::BusVoltage,
        Self::SpeedTarget,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::MotorSpeed => rtcore::tr!("operation.motor_speed"),
            Self::QCurrent => rtcore::tr!("operation.current_q"),
            Self::BusVoltage => rtcore::tr!("field.bus_voltage"),
            Self::SpeedTarget => rtcore::tr!("operation.speed_target"),
        }
    }

    pub fn unit(self) -> &'static str {
        match self {
            Self::MotorSpeed | Self::SpeedTarget => "rpm",
            Self::QCurrent => "A",
            Self::BusVoltage => "V",
        }
    }

    pub fn csv_name(self) -> &'static str {
        match self {
            Self::MotorSpeed => "motor_rpm",
            Self::QCurrent => "iq_a",
            Self::BusVoltage => "bus_v",
            Self::SpeedTarget => "target_motor_rpm",
        }
    }

    pub fn value(self, sample: &Sample) -> f64 {
        match self {
            Self::MotorSpeed => sample.speed_rpm,
            Self::QCurrent => sample.iq_a,
            Self::BusVoltage => sample.bus_v,
            Self::SpeedTarget => sample.target_rpm,
        }
    }
}

#[derive(Clone, Default)]
pub struct Signals(Vec<Signal>);

impl Signals {
    pub fn items(&self) -> &[Signal] {
        &self.0
    }

    pub fn add(&mut self, signal: Signal) {
        if !self.0.contains(&signal) {
            self.0.push(signal);
        }
    }

    pub fn remove(&mut self, signal: Signal) {
        self.0.retain(|item| *item != signal);
    }

    pub fn groups(&self) -> Vec<Vec<Signal>> {
        let mut groups: Vec<Vec<Signal>> = Vec::new();
        for signal in &self.0 {
            if let Some(group) = groups
                .iter_mut()
                .find(|group| group[0].unit() == signal.unit())
            {
                group.push(*signal);
            } else {
                groups.push(vec![*signal]);
            }
        }
        groups
    }
}

#[derive(Default)]
pub struct ScopeBuffer {
    samples: VecDeque<Sample>,
    session: Option<u64>,
}
#[derive(Clone, Copy, Default)]
pub struct Statistics {
    pub mean: f64,
    pub rms: f64,
    pub peak_to_peak: f64,
    pub count: usize,
}
impl ScopeBuffer {
    pub fn push(&mut self, samples: impl IntoIterator<Item = Sample>) {
        for sample in samples {
            if self.session != Some(sample.session) {
                self.samples.clear();
                self.session = Some(sample.session);
            }
            self.samples.push_back(sample);
            while self.samples.len() > 6000 {
                self.samples.pop_front();
            }
        }
    }
    pub fn clear(&mut self) {
        self.samples.clear();
    }
    pub fn window(&self, seconds: f64) -> Vec<Sample> {
        let end = self.samples.back().map_or(0.0, |s| s.time);
        self.samples
            .iter()
            .filter(|s| s.time >= end - seconds)
            .copied()
            .collect()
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
    let mut out = String::from(
        "# source=simulation; time_basis=host_monotonic; scope=visible_window\nseconds,iq_a,motor_rpm,target_motor_rpm,bus_v\n",
    );
    for s in samples {
        out.push_str(&format!(
            "{:.6},{:.6},{:.6},{:.6},{:.6}\n",
            s.time, s.iq_a, s.speed_rpm, s.target_rpm, s.bus_v
        ));
    }
    out
}

pub fn csv_selected(samples: &[Sample], signals: &[Signal]) -> String {
    let mut out = String::from("seconds");
    for signal in signals {
        out.push(',');
        out.push_str(signal.csv_name());
    }
    out.push('\n');
    for sample in samples {
        out.push_str(&format!("{:.6}", sample.time));
        for signal in signals {
            out.push_str(&format!(",{:.6}", signal.value(sample)));
        }
        out.push('\n');
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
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
    fn statistics_use_recorded_values() {
        let s = statistics([1.0, 2.0, 3.0].into_iter());
        assert_eq!(s.mean, 2.0);
        assert_eq!(s.peak_to_peak, 2.0);
        assert!((s.rms - (14.0f64 / 3.0).sqrt()).abs() < 1e-10);
    }

    #[test]
    fn dragged_signals_remain_unique_and_use_separate_unit_groups() {
        let mut selected = Signals::default();
        assert!(selected.items().is_empty());
        for signal in [
            Signal::QCurrent,
            Signal::MotorSpeed,
            Signal::QCurrent,
            Signal::SpeedTarget,
            Signal::BusVoltage,
        ] {
            selected.add(signal);
        }
        assert_eq!(
            selected.groups(),
            vec![
                vec![Signal::QCurrent],
                vec![Signal::MotorSpeed, Signal::SpeedTarget],
                vec![Signal::BusVoltage]
            ]
        );
        selected.remove(Signal::MotorSpeed);
        assert_eq!(
            selected.groups(),
            vec![
                vec![Signal::QCurrent],
                vec![Signal::SpeedTarget],
                vec![Signal::BusVoltage]
            ]
        );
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
