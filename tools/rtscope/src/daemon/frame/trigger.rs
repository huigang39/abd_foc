use super::RtscopeDaemonState;

impl RtscopeDaemonState {
    /// Prefer the most recent crossing with 25% of the window following it.
    /// If all crossings are newer, keep the first one, as in the forward scan.
    pub(in crate::daemon) fn find_recent_trigger_crossing(
        &self,
        ch_name: &str,
        latest_t: f64,
    ) -> Option<f64> {
        let col = 1 + self.channels.iter().position(|c| c == ch_name)?;
        let floor = (latest_t - self.window_s * 2.5).max(0.);
        let cutoff = latest_t - self.window_s * 0.25;
        let start = self.samples.partition_point(|r| r[0] < floor);
        let split = self.samples.partition_point(|r| r[0] <= cutoff).max(start);
        let level = self.trigger_level;
        let rising = self.trigger_edge != "falling";
        let sample = |row: &Vec<f64>| {
            let &y = row.get(col)?;
            y.is_finite().then_some((row[0], y))
        };
        let crossing = |(t0, y0): (f64, f64), (t1, y1): (f64, f64)| {
            let crossed = if rising {
                y0 < level && y1 >= level
            } else {
                y0 > level && y1 <= level
            };
            crossed.then(|| t0 + ((level - y0) / (y1 - y0)).clamp(0., 1.) * (t1 - t0))
        };

        // Check across the split too. The first valid sample after the cutoff
        // can interpolate to a crossing before it, even across missing rows.
        let mut newer = self.samples.range(split..).filter_map(sample);
        let first_newer = newer.next();
        let mut right = first_newer;
        let mut fallback = None;
        for left in self.samples.range(start..split).rev().filter_map(sample) {
            if let Some(t) = right.and_then(|r| crossing(left, r)) {
                if t <= cutoff {
                    return Some(t);
                }
                fallback = Some(t);
            }
            right = Some(left);
        }
        fallback.or_else(|| {
            let mut previous = first_newer?;
            for current in newer {
                if let Some(t) = crossing(previous, current) {
                    return Some(t);
                }
                previous = current;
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
            state.samples.push_back(vec![now, levels[i % levels.len()]]);
            for edge in ["rising", "falling"] {
                state.trigger_edge = edge.into();
                for window in [0.05, 0.5, 1., 2.5, 8., 100.] {
                    state.window_s = window;
                    let mut previous = None;
                    let mut expected = None;
                    for row in &state.samples {
                        let (t, y) = (row[0], row[1]);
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
}
