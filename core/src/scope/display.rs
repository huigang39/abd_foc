pub(super) mod catalog {
    use crate::scope::Signal;
    use crate::{MemoryVariable, Sample};
    use std::sync::Arc;

    #[derive(Default)]
    pub struct SignalCatalog {
        variables: Vec<Arc<MemoryVariable>>,
        shape: Vec<Arc<MemoryVariable>>,
        standard: u32,
    }

    impl SignalCatalog {
        pub fn observe(&mut self, sample: &Sample) {
            if self.standard != (1 << Signal::ALL.len()) - 1 {
                for (index, signal) in Signal::ALL.iter().enumerate() {
                    if self.standard & (1 << index) == 0 && signal.value(sample).is_finite() {
                        self.standard |= 1 << index;
                    }
                }
            }
            if self.shape.len() == sample.variables.len()
                && self
                    .shape
                    .iter()
                    .zip(sample.variables.iter())
                    .all(|(known, reading)| {
                        Arc::ptr_eq(known, &reading.variable) || known == &reading.variable
                    })
            {
                return;
            }
            self.shape.clear();
            for reading in sample.variables.iter() {
                self.shape.push(reading.variable.clone());
                if let Some(known) = self
                    .variables
                    .iter_mut()
                    .find(|known| known.id == reading.variable.id)
                {
                    *known = reading.variable.clone();
                } else {
                    self.variables.push(reading.variable.clone());
                }
            }
        }

        pub fn signals(&self) -> Vec<Signal> {
            Signal::ALL
                .into_iter()
                .enumerate()
                .filter_map(|(index, signal)| (self.standard & (1 << index) != 0).then_some(signal))
                .chain(self.variables.iter().cloned().map(Signal::Memory))
                .collect()
        }

        pub fn clear(&mut self) {
            *self = Self::default();
        }
    }


}
pub(super) mod readout {
    use crate::scope::Signal;
    use crate::Sample;
    use std::collections::VecDeque;

    const CHANNELS: usize = Signal::ALL.len();

    #[derive(Clone, Copy)]
    pub struct ReadoutSnapshot {
        values: [f64; CHANNELS],
    }

    impl ReadoutSnapshot {
        pub fn value(&self, signal: &Signal) -> f64 {
            Signal::ALL
                .iter()
                .position(|s| s == signal)
                .map_or(f64::NAN, |index| self.values[index])
        }
    }

    #[derive(Default)]
    pub struct ReadoutMean {
        session: Option<u64>,
        end: Option<f64>,
        rows: VecDeque<(f64, [f64; CHANNELS])>,
        sums: [f64; CHANNELS],
        counts: [usize; CHANNELS],
    }

    impl ReadoutMean {
        pub fn update(&mut self, samples: &VecDeque<Sample>) {
            let Some(last) = samples.back().filter(|s| s.time.is_finite()) else {
                *self = Self::default();
                return;
            };
            if self.session != Some(last.session) || self.end.is_some_and(|end| last.time < end) {
                *self = Self::default();
            }
            self.session = Some(last.session);
            let start = last.time - 1.0;
            while self.rows.front().is_some_and(|row| row.0 < start) {
                let (_, values) = self.rows.pop_front().unwrap();
                for (index, value) in values
                    .into_iter()
                    .enumerate()
                    .filter(|(_, v)| v.is_finite())
                {
                    self.counts[index] -= 1;
                    self.sums[index] = if self.counts[index] == 0 {
                        0.0
                    } else {
                        self.sums[index] - value
                    };
                }
            }
            let begin = crate::scope::analysis::first_index(samples, |time| {
                time < start || self.end.is_some_and(|end| time <= end)
            });
            for sample in samples.range(begin..) {
                let values = Signal::ALL.map(|signal| signal.value(sample));
                for (index, value) in values
                    .iter()
                    .copied()
                    .enumerate()
                    .filter(|(_, v)| v.is_finite())
                {
                    self.sums[index] += value;
                    self.counts[index] += 1;
                }
                self.rows.push_back((sample.time, values));
            }
            self.end = Some(last.time);
        }

        pub fn value(&self, signal: &Signal) -> f64 {
            Signal::ALL
                .iter()
                .position(|s| s == signal)
                .filter(|index| self.counts[*index] != 0)
                .map_or(f64::NAN, |index| {
                    self.sums[index] / self.counts[index] as f64
                })
        }

        pub fn snapshot(&self) -> ReadoutSnapshot {
            ReadoutSnapshot {
                values: Signal::ALL.map(|signal| self.value(&signal)),
            }
        }
    }


}
pub(super) mod styles {
    use crate::scope::{LinePattern, Signal};
    use serde::{Deserialize, Serialize};
    use std::collections::BTreeMap;

    #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
    #[serde(default)]
    pub struct CurveStyle {
        pub color: Option<[u8; 3]>,
        pub width: f32,
        pub pattern: LinePattern,
        pub show_points: bool,
        pub point_size: f32,
    }

    impl Default for CurveStyle {
        fn default() -> Self {
            Self {
                color: None,
                width: 1.5,
                pattern: LinePattern::Solid,
                show_points: false,
                point_size: 5.0,
            }
        }
    }

    #[derive(Clone, Debug, Default, Serialize, Deserialize)]
    #[serde(transparent)]
    pub struct Styles(BTreeMap<String, CurveStyle>);

    impl Styles {
        pub fn get(&self, signal: &Signal) -> CurveStyle {
            self.0.get(&signal.style_key()).copied().unwrap_or_default()
        }

        pub fn set(&mut self, signal: &Signal, style: CurveStyle) {
            let key = signal.style_key();
            if style == CurveStyle::default() {
                self.0.remove(&key);
            } else {
                self.0.insert(key, style);
            }
        }

        pub fn sanitize(&mut self) {
            self.0.retain(|key, style| {
                key.len() <= 512
                    && style.width.is_finite()
                    && (0.5..=4.0).contains(&style.width)
                    && style.point_size.is_finite()
                    && (3.0..=10.0).contains(&style.point_size)
            });
            while self.0.len() > 512 {
                self.0.pop_last();
            }
        }
    }
}
