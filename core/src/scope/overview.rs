use crate::scope::Signal;
use crate::Sample;
use std::collections::HashMap;

const CHANNELS: usize = Signal::ALL.len();
const BLOCKS: usize = 512;

#[derive(Clone, Copy, Default)]
struct Extrema {
    points: [Option<[f64; 2]>; 4],
}

impl Extrema {
    fn push(&mut self, point: [f64; 2]) {
        if !point[1].is_finite() {
            return;
        }
        self.points[0].get_or_insert(point);
        if self.points[1].is_none_or(|p| point[1] < p[1]) {
            self.points[1] = Some(point);
        }
        if self.points[2].is_none_or(|p| point[1] > p[1]) {
            self.points[2] = Some(point);
        }
        self.points[3] = Some(point);
    }

    fn merge(&mut self, other: Self) {
        for point in other.ordered().into_iter().flatten() {
            self.push(point);
        }
    }

    fn ordered(self) -> [Option<[f64; 2]>; 4] {
        let mut points = self.points;
        points.sort_by(|a, b| match (a, b) {
            (Some(a), Some(b)) => a[0].total_cmp(&b[0]),
            (None, None) => std::cmp::Ordering::Equal,
            (None, _) => std::cmp::Ordering::Greater,
            (_, None) => std::cmp::Ordering::Less,
        });
        points
    }
}

#[derive(Clone, Default)]
pub struct Overview {
    blocks: Vec<[Extrema; CHANNELS]>,
    memory: HashMap<u64, Vec<Extrema>>,
    channels: Vec<Vec<Extrema>>,
    origin: Option<f64>,
    width: f64,
}

impl Overview {
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    pub fn push(&mut self, sample: &Sample) {
        if !sample.time.is_finite() || self.origin.is_some_and(|origin| sample.time < origin) {
            return;
        }
        let origin = *self.origin.get_or_insert(sample.time);
        self.width = self.width.max(0.032);
        while (sample.time - origin) / self.width >= BLOCKS as f64 {
            let mut merged = Vec::with_capacity(self.blocks.len().div_ceil(2));
            for pair in self.blocks.chunks(2) {
                let mut first = pair[0];
                if let Some(second) = pair.get(1) {
                    for (target, source) in first.iter_mut().zip(second) {
                        target.merge(*source);
                    }
                }
                merged.push(first);
            }
            self.blocks = merged;
            for values in self.memory.values_mut().chain(self.channels.iter_mut()) {
                let mut merged = Vec::with_capacity(values.len().div_ceil(2));
                for pair in values.chunks(2) {
                    let mut first = pair[0];
                    if let Some(second) = pair.get(1) {
                        first.merge(*second);
                    }
                    merged.push(first);
                }
                *values = merged;
            }
            self.width *= 2.0;
        }
        let bucket = ((sample.time - origin) / self.width) as usize;
        self.blocks.resize(self.blocks.len().max(bucket + 1), [Extrema::default(); CHANNELS]);
        for (index, signal) in Signal::ALL.iter().enumerate() {
            self.blocks[bucket][index].push([sample.time, signal.value(sample)]);
        }
        for reading in sample.variables.iter() {
            let values = self.memory.entry(reading.variable.id).or_default();
            values.resize(values.len().max(bucket + 1), Extrema::default());
            values[bucket].push([sample.time, reading.value]);
        }
        self.channels.resize_with(self.channels.len().max(sample.channels.len()), Vec::new);
        for (values, value) in self.channels.iter_mut().zip(sample.channels.iter()) {
            values.resize(values.len().max(bucket + 1), Extrema::default());
            values[bucket].push([sample.time, *value]);
        }
    }

    pub fn points(&self, signal: &Signal, budget: usize) -> Vec<[f64; 2]> {
        match signal {
            Signal::Memory(variable) => self.memory.get(&variable.id).map_or_else(Vec::new, |values| {
                Self::merge_points(values.iter().copied(), values.len(), budget)
            }),
            Signal::Channel { index, .. } => self.channels.get(*index).map_or_else(Vec::new, |values| {
                Self::merge_points(values.iter().copied(), values.len(), budget)
            }),
            _ => Signal::ALL.iter().position(|item| item == signal).map_or_else(Vec::new, |index| {
                Self::merge_points(self.blocks.iter().map(|block| block[index]), self.blocks.len(), budget)
            }),
        }
    }

    fn merge_points(values: impl Iterator<Item = Extrema>, length: usize, budget: usize) -> Vec<[f64; 2]> {
        if length == 0 || budget < 4 {
            return Vec::new();
        }
        let width = length.div_ceil((budget / 4).max(1));
        let mut points = Vec::with_capacity(budget.max(4));
        let mut merged = Extrema::default();
        let mut count = 0;
        for value in values {
            merged.merge(value);
            count += 1;
            if count == width {
                points.extend(merged.ordered().into_iter().flatten());
                merged = Extrema::default();
                count = 0;
            }
        }
        points.extend(merged.ordered().into_iter().flatten());
        points.dedup_by(|a, b| a[0] == b[0]);
        points
    }
}


