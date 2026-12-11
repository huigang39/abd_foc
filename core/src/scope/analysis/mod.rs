use crate::scope::Signal;
use crate::Sample;
use std::{collections::VecDeque, ops::Range};
mod block_store;
mod cache;
pub use cache::EnvelopeCache;
mod spectrum_cache;
pub use spectrum_cache::{SpectrumCache, spectral_extent, spectral_points};
pub const SPECTRUM_MAX_SAMPLES: usize = 65536;

pub fn envelope(samples: &VecDeque<Sample>, signal: Signal, max_points: usize) -> Vec<[f64; 2]> {
    envelope_in(samples, signal, 0..samples.len(), max_points)
}

pub fn envelope_in(
    samples: &VecDeque<Sample>,
    signal: Signal,
    range: Range<usize>,
    max_points: usize,
) -> Vec<[f64; 2]> {
    if range.start > range.end || range.end > samples.len() {
        return Vec::new();
    }
    if max_points < 2 {
        return Vec::new();
    }
    let count = range.len();
    if count <= max_points {
        return samples
            .range(range)
            .filter(|s| signal.value(s).is_finite())
            .map(|s| [s.time, signal.value(s)])
            .collect();
    }
    let per_bucket = count.div_ceil(max_points / 2);
    let mut points = Vec::with_capacity(max_points + 2);
    let mut low: Option<[f64; 2]> = None;
    let mut high: Option<[f64; 2]> = None;
    for (index, sample) in samples.range(range).enumerate() {
        let point = [sample.time, signal.value(sample)];
        if point[1].is_finite() {
            if low.is_none_or(|p| point[1] < p[1]) {
                low = Some(point);
            }
            if high.is_none_or(|p| point[1] > p[1]) {
                high = Some(point);
            }
        }
        if ((index + 1) % per_bucket == 0 || index + 1 == count)
            && let (Some(a), Some(b)) = (low.take(), high.take())
        {
            if a[0] <= b[0] {
                points.push(a);
                points.push(b);
            } else {
                points.push(b);
                points.push(a);
            }
        }
    }
    points
}

pub fn window_indices(samples: &VecDeque<Sample>, (start, end): (f64, f64)) -> Range<usize> {
    if !start.is_finite() || !end.is_finite() || start > end {
        return 0..0;
    }
    let first = first_index(samples, |time| time < start);
    let last = first_index(samples, |time| time <= end);
    first..last.max(first)
}

pub fn spectrum_indices(
    samples: &VecDeque<Sample>,
    range: (f64, f64),
    points: usize,
) -> Range<usize> {
    let window = window_indices(samples, range);
    window
        .end
        .saturating_sub(points.min(SPECTRUM_MAX_SAMPLES))
        .max(window.start)..window.end
}

pub(crate) fn first_index(samples: &VecDeque<Sample>, before: impl Fn(f64) -> bool) -> usize {
    let (mut low, mut high) = (0, samples.len());
    while low < high {
        let mid = low + (high - low) / 2;
        if before(samples[mid].time) {
            low = mid + 1;
        } else {
            high = mid;
        }
    }
    low
}


