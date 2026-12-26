use super::RtscopeDaemonState;
use rt_shared::sample_pyramid::{CHUNK_ROWS, L1_ROWS};
use std::ops::Range;

enum BlockOutcome {
    Found(f64),
    Skipped,
    NeedsRefine,
}

impl RtscopeDaemonState {
    #[inline]
    fn first_finite_in(&self, col: usize, range: Range<usize>) -> Option<(f64, f64)> {
        for i in range {
            if let Some(y) = self.samples.value_at(i, col)
                && y.is_finite()
            {
                return Some((self.samples.time_at(i), y));
            }
        }
        None
    }

    #[inline]
    fn last_finite_in(&self, col: usize, range: Range<usize>) -> Option<(f64, f64)> {
        for i in range.rev() {
            if let Some(y) = self.samples.value_at(i, col)
                && y.is_finite()
            {
                return Some((self.samples.time_at(i), y));
            }
        }
        None
    }

    fn try_skip_reverse_block(
        &self,
        col: usize,
        range: Range<usize>,
        rising: bool,
        level: f64,
        cutoff: f64,
        right: &mut Option<(f64, f64)>,
        fallback: &mut Option<f64>,
    ) -> BlockOutcome {
        let Some((lo, hi)) = self.samples.column_bounds(col, range.clone()) else {
            return BlockOutcome::Skipped;
        };
        if rising {
            if lo >= level {
                if let Some(first) = self.first_finite_in(col, range) {
                    *right = Some(first);
                }
                return BlockOutcome::Skipped;
            }
            if hi < level {
                if let Some((t1, y1)) = *right
                    && y1 >= level
                    && let Some((t0, y0)) = self.last_finite_in(col, range.clone())
                {
                    let hit = t0 + ((level - y0) / (y1 - y0)).clamp(0.0, 1.0) * (t1 - t0);
                    if hit <= cutoff {
                        return BlockOutcome::Found(hit);
                    }
                    *fallback = Some(hit);
                }
                if let Some(first) = self.first_finite_in(col, range) {
                    *right = Some(first);
                }
                return BlockOutcome::Skipped;
            }
        } else {
            if hi <= level {
                if let Some(first) = self.first_finite_in(col, range) {
                    *right = Some(first);
                }
                return BlockOutcome::Skipped;
            }
            if lo > level {
                if let Some((t1, y1)) = *right
                    && y1 <= level
                    && let Some((t0, y0)) = self.last_finite_in(col, range.clone())
                {
                    let hit = t0 + ((level - y0) / (y1 - y0)).clamp(0.0, 1.0) * (t1 - t0);
                    if hit <= cutoff {
                        return BlockOutcome::Found(hit);
                    }
                    *fallback = Some(hit);
                }
                if let Some(first) = self.first_finite_in(col, range) {
                    *right = Some(first);
                }
                return BlockOutcome::Skipped;
            }
        }
        BlockOutcome::NeedsRefine
    }

    pub(in crate::daemon) fn find_recent_trigger_crossing(
        &self,
        ch_name: &str,
        latest_t: f64,
    ) -> Option<f64> {
        let col = self.channels.iter().position(|c| c == ch_name)?;
        let total = self.samples.len();
        if total < 2 {
            return None;
        }
        let floor = (latest_t - self.window_s * 2.5).max(0.);
        let cutoff = latest_t - self.window_s * 0.25;
        let start = self.samples.partition_point_time(|t| t < floor);
        let split = self
            .samples
            .partition_point_time(|t| t <= cutoff)
            .max(start);
        let level = self.trigger_level;
        let rising = self.trigger_edge != "falling";
        let crossing = |(t0, y0): (f64, f64), (t1, y1): (f64, f64)| {
            let crossed = if rising {
                y0 < level && y1 >= level
            } else {
                y0 > level && y1 <= level
            };
            crossed.then(|| t0 + ((level - y0) / (y1 - y0)).clamp(0., 1.) * (t1 - t0))
        };

        let first_newer = self.first_finite_in(col, split..total);
        let mut right = first_newer;
        let mut fallback = None;

        let mut end = split;
        while end > start {
            if end - start >= CHUNK_ROWS {
                let big_start = end - CHUNK_ROWS;
                match self.try_skip_reverse_block(
                    col,
                    big_start..end,
                    rising,
                    level,
                    cutoff,
                    &mut right,
                    &mut fallback,
                ) {
                    BlockOutcome::Found(hit) => return Some(hit),
                    BlockOutcome::Skipped => {
                        end = big_start;
                        continue;
                    }
                    BlockOutcome::NeedsRefine => {}
                }
            }

            let l1_start = end.saturating_sub(L1_ROWS).max(start);
            if end - l1_start >= 16 {
                match self.try_skip_reverse_block(
                    col,
                    l1_start..end,
                    rising,
                    level,
                    cutoff,
                    &mut right,
                    &mut fallback,
                ) {
                    BlockOutcome::Found(hit) => return Some(hit),
                    BlockOutcome::Skipped => {
                        end = l1_start;
                        continue;
                    }
                    BlockOutcome::NeedsRefine => {}
                }
            }

            for i in (l1_start..end).rev() {
                if let Some(y) = self.samples.value_at(i, col)
                    && y.is_finite()
                {
                    let left = (self.samples.time_at(i), y);
                    if let Some(t) = right.and_then(|r| crossing(left, r)) {
                        if t <= cutoff {
                            return Some(t);
                        }
                        fallback = Some(t);
                    }
                    right = Some(left);
                }
            }
            end = l1_start;
        }

        fallback.or_else(|| {
            let mut previous: Option<(f64, f64)> = None;
            let mut pos = split;
            while pos < total {
                let block_end = (pos + L1_ROWS).min(total);
                if block_end - pos >= 16 {
                    match self.samples.column_bounds(col, pos..block_end) {
                        None => {
                            pos = block_end;
                            continue;
                        }
                        Some((lo, hi)) => {
                            let all_below = rising && hi < level;
                            let all_above_no_entry =
                                rising && lo >= level && previous.is_none_or(|(_, py)| py >= level);
                            let fall_all_above = !rising && lo > level;
                            let fall_all_below_no_entry = !rising
                                && hi <= level
                                && previous.is_none_or(|(_, py)| py <= level);
                            if all_below
                                || all_above_no_entry
                                || fall_all_above
                                || fall_all_below_no_entry
                            {
                                if let Some(last) = self.last_finite_in(col, pos..block_end) {
                                    previous = Some(last);
                                }
                                pos = block_end;
                                continue;
                            }
                        }
                    }
                }
                for i in pos..block_end {
                    if let Some(y) = self.samples.value_at(i, col)
                        && y.is_finite()
                    {
                        let current = (self.samples.time_at(i), y);
                        if let Some(prev) = previous
                            && let Some(t) = crossing(prev, current)
                        {
                            return Some(t);
                        }
                        previous = Some(current);
                    }
                }
                pos = block_end;
            }
            None
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trigger_matches_forward_scan_with_sparse_and_duplicate_samples() {
        let mut state = RtscopeDaemonState::new(1000, 1.);
        state.channels.push("x".into());
        let levels = [-2., 0., f64::NAN, 1., -1., 2., 3., -3.];
        for i in 0..200 {
            let now = (i / 2) as f64 / 9.;
            state.samples.push_raw_row(&[now, levels[i % levels.len()]]);
            for edge in ["rising", "falling"] {
                state.trigger_edge = edge.into();
                for window in [0.05, 0.5, 1., 2.5, 8., 100.] {
                    state.window_s = window;
                    let mut previous = None;
                    let mut expected = None;
                    for row_i in 0..state.samples.len() {
                        let t = state.samples.time_at(row_i);
                        let y = state.samples.value_at(row_i, 0).unwrap_or(f64::NAN);
                        if t < (now - 2.5 * window).max(0.) || !y.is_finite() {
                            continue;
                        }
                        if let Some((t0, y0)) = previous
                            && (if edge == "rising" {
                                y0 < 0. && y >= 0.
                            } else {
                                y0 > 0. && y <= 0.
                            })
                        {
                            let hit = t0 + (0. - y0) / (y - y0) * (t - t0);
                            if hit <= now - window * 0.25 || expected.is_none() {
                                expected = Some(hit);
                            }
                        }
                        previous = Some((t, y));
                    }
                    assert_eq!(state.find_recent_trigger_crossing("x", now), expected);
                }
            }
        }
    }

    #[test]
    fn trigger_matches_forward_scan_across_multiple_pyramid_chunks() {
        let mut state = RtscopeDaemonState::new(10_000, 2.0);
        state.channels.push("x".into());
        for i in 0..5000 {
            let t = i as f64 * 0.001;
            let y = if (i / 64) % 7 == 2 {
                f64::NAN
            } else if i == 1100 {
                -3.0
            } else if i == 1101 {
                5.0
            } else {
                -1.0
            };
            state.samples.push_raw_row(&[t, y]);
        }
        state.window_s = 2.0;
        state.trigger_edge = "rising".into();
        state.trigger_level = 0.0;
        let now = 4.999;
        let mut previous = None;
        let mut expected = None;
        for row_i in 0..state.samples.len() {
            let t = state.samples.time_at(row_i);
            let y = state.samples.value_at(row_i, 0).unwrap_or(f64::NAN);
            if t < (now - 2.5 * state.window_s).max(0.) || !y.is_finite() {
                continue;
            }
            if let Some((t0, y0)) = previous
                && y0 < 0.
                && y >= 0.
            {
                let hit = t0 + (0. - y0) / (y - y0) * (t - t0);
                if hit <= now - state.window_s * 0.25 || expected.is_none() {
                    expected = Some(hit);
                }
            }
            previous = Some((t, y));
        }
        assert_eq!(state.find_recent_trigger_crossing("x", now), expected);
    }
}
