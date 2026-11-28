use crate::Signal;
use rtcore::Sample;
use std::{collections::VecDeque, ops::Range};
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

fn first_index(samples: &VecDeque<Sample>, before: impl Fn(f64) -> bool) -> usize {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn samples(count: usize) -> VecDeque<Sample> {
        (0..count)
            .map(|i| Sample {
                session: 1,
                time: i as f64 * 0.5,
                iq_a: i as f64,
                ..Default::default()
            })
            .collect()
    }

    #[test]
    fn statistics_follow_the_visible_time_range() {
        let data = samples(101);
        assert_eq!(window_indices(&data, (10.0, 20.0)), 20..41);
        assert_eq!(window_indices(&data, (60.0, 70.0)), 101..101);
    }

    #[test]
    fn spectrum_uses_the_newest_samples_of_the_view() {
        let data = samples(SPECTRUM_MAX_SAMPLES + 10);
        let window = spectrum_indices(&data, (0.0, f64::MAX), SPECTRUM_MAX_SAMPLES);
        assert_eq!(window.len(), SPECTRUM_MAX_SAMPLES);
        assert_eq!(window.end, SPECTRUM_MAX_SAMPLES + 10);
        assert_eq!(spectrum_indices(&data, (0.0, 100.0), 128), 73..201);
        assert_eq!(spectrum_indices(&data, (90.0, 100.0), 128), 180..201);
    }

    #[test]
    fn envelope_keeps_the_peaks_of_long_histories() {
        let mut data = samples(10_000);
        data[4_321].iq_a = 99.0;
        let points = envelope(&data, Signal::QCurrent, 400);
        assert!(points.len() <= 402);
        assert!(points.iter().any(|p| p[1] == 99.0));
        assert!(points.windows(2).all(|w| w[0][0] <= w[1][0]));
    }
}
