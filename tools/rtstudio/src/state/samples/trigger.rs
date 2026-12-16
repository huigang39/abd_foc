//! Trigger search reuses the envelope index. Only original adjacent samples
//! determine a crossing, including at block boundaries and across missing data.

use super::*;
use std::ops::Range;

impl ScopeSampleBuffer {
    pub(crate) fn latest_crossing(
        &self,
        col: DisplayColumn,
        rows: Range<usize>,
        rising: bool,
        level: f64,
        latest: f64,
    ) -> Option<f64> {
        if rows.len() < 2 || rows.end > self.rows.len() || col.index == 0 {
            return None;
        }

        let mut right = rows.end - 1;
        while right > rows.start {
            // Assign each pair to the block containing its right endpoint.
            let offset = self.skipped + right;
            let left = right.saturating_sub(offset % BLOCK).max(rows.start + 1);
            let mut last = right;
            right = left - 1;

            if let Some(block) = self.peaks.get(offset / BLOCK) {
                let Some((low, high)) = block.bounds(col) else {
                    continue;
                };
                if (rising && high < level) || (!rising && low > level) {
                    continue;
                }
                if (rising && low >= level) || (!rising && high <= level) {
                    // Only the previous block can supply the other endpoint.
                    last = left;
                }
            }

            for i in (left..=last).rev() {
                let a = &self.rows[i - 1];
                let b = &self.rows[i];
                let (Some(v0), Some(v1)) = (col.read(a), col.read(b)) else {
                    continue;
                };
                let crossed = if rising {
                    v0 < level && v1 >= level
                } else {
                    v0 > level && v1 <= level
                };
                if crossed && v0.is_finite() && v1.is_finite() {
                    let dv = (v1 - v0).abs().max(1e-12);
                    let frac = ((level - v0).abs() / dv).clamp(0.0, 1.0);
                    let time = a[0] + frac * (b[0] - a[0]);
                    if time <= latest {
                        return Some(time);
                    }
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn history(n: usize, value: impl Fn(usize) -> f64) -> ScopeSampleBuffer {
        let mut buf = ScopeSampleBuffer::default();
        buf.channels.push("motor_position_rad".into());
        let mut batch: SampleDelta = serde_json::from_value(json!({})).unwrap();
        batch.rows = (0..n).map(|i| vec![i as f64, value(i)]).collect();
        buf.apply_delta(batch);
        buf
    }

    // Independent point-by-point reference for correctness and timing.
    fn scan(
        buf: &ScopeSampleBuffer,
        col: DisplayColumn,
        rows: Range<usize>,
        rising: bool,
        level: f64,
        latest: f64,
    ) -> Option<f64> {
        for i in (rows.start + 1..rows.end).rev() {
            let a = &buf.rows[i - 1];
            let b = &buf.rows[i];
            let v0 = col.read(a).unwrap_or(f64::NAN);
            let v1 = col.read(b).unwrap_or(f64::NAN);
            if !v0.is_finite() || !v1.is_finite() {
                continue;
            }
            let crossed = if rising {
                v0 < level && v1 >= level
            } else {
                v0 > level && v1 <= level
            };
            if crossed {
                let frac = ((level - v0).abs() / (v1 - v0).abs().max(1e-12)).clamp(0., 1.);
                let t = a[0] + frac * (b[0] - a[0]);
                if t <= latest {
                    return Some(t);
                }
            }
        }
        None
    }

    #[test]
    fn isolated_boundary_crossings_respect_edges_and_cutoffs() {
        let buf = history(BLOCK * 4, |i| match i / BLOCK {
            0 | 2 => -1.,
            1 => 1.,
            _ if i == 3 * BLOCK => f64::NAN,
            _ => 2.,
        });
        let col = DisplayColumn {
            index: 1,
            single: false,
        };
        let find = |start, rising, level, latest| {
            buf.latest_crossing(col, start..buf.rows.len(), rising, level, latest)
        };
        assert_eq!(find(0, true, 0., 500.), Some(BLOCK as f64 - 0.5));
        assert_eq!(find(0, true, 1., 500.), Some(BLOCK as f64));
        assert_eq!(find(0, true, 1., BLOCK as f64 - 0.01), None);
        assert_eq!(find(BLOCK, true, 0., 500.), None);
        assert_eq!(find(BLOCK, false, -1., 500.), Some((2 * BLOCK) as f64));
    }

    #[test]
    fn matches_raw_scan_after_rollover_on_both_position_scales() {
        let buf = history(MAX_CLIENT_SCOPE_ROWS + BLOCK + 53, |i| {
            if i % 127 == 0 || (i / BLOCK).is_multiple_of(11) {
                f64::NAN
            } else {
                10. * ((i as f64) * 0.017).cos()
            }
        });
        for single in [true, false] {
            let col = DisplayColumn { index: 1, single };
            for rising in [true, false] {
                for range in [0usize..0, 0..1, 5..529, 64..768, 199_000..200_000] {
                    for level in [-13., -1., 0., 3., 6., 11.] {
                        let latest = buf.rows[range.end.saturating_sub(1)][0] - 0.6;
                        let expected = scan(&buf, col, range.clone(), rising, level, latest);
                        assert_eq!(
                            buf.latest_crossing(col, range.clone(), rising, level, latest),
                            expected
                        );
                    }
                }
            }
        }
    }

    #[test]
    #[ignore = "run manually with --ignored --nocapture"]
    fn benchmark_scope_trigger() {
        use std::{hint::black_box, time::Instant};
        let buf = history(MAX_CLIENT_SCOPE_ROWS, |i| {
            32. + (i as f64 * 0.001).sin() * 0.2
        });
        // A quiet position trace while waiting for a rising edge. The same
        // signal stays below 33 rad in raw mode and 2 rad in single-turn mode.
        for single in [false, true] {
            let col = DisplayColumn { index: 1, single };
            let level = if single { 2. } else { 33. };
            // Ten seconds at 20 kHz. A five-second display window leaves
            // 2.5 s after the trigger. Times are expressed in sample ticks.
            let latest = (buf.rows.len() - 1 - 50_000) as f64;
            let range = 0..latest as usize + 2;
            let raw = || {
                scan(
                    black_box(&buf),
                    col,
                    range.clone(),
                    true,
                    black_box(level),
                    latest,
                )
            };
            let indexed = || {
                black_box(&buf).latest_crossing(col, range.clone(), true, black_box(level), latest)
            };
            assert_eq!(raw(), None);
            assert_eq!(indexed(), raw());
            let measure = |f: &dyn Fn() -> Option<f64>| {
                let start = Instant::now();
                for _ in 0..50 {
                    black_box(f());
                }
                start.elapsed().as_secs_f64() * 1e6 / 50.
            };
            let old = measure(&raw);
            let new = measure(&indexed);
            println!(
                "trigger rows={} single={single}, raw={old:.2}us indexed={new:.2}us speedup={:.1}x",
                range.len(),
                old / new
            );
        }
    }
}
