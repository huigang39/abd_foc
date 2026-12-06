use crate::Signal;
use rtcore::Sample;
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
        let begin = crate::analysis::first_index(samples, |time| {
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


