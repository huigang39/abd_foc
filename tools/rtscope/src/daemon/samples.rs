use super::*;

impl RtscopeDaemonState {
    pub fn ingest(&mut self, t_s: f64, ch_names: &[String], values: &[f64]) {
        if self.paused || ch_names.is_empty() {
            return;
        }
        let columns = self.prepare_channels(ch_names);
        self.ingest_row(t_s, &columns, values);
    }

    pub(super) fn prepare_channels(&mut self, names: &[String]) -> Vec<usize> {
        let previous_count = self.channels.len();
        let columns = names
            .iter()
            .map(|name| {
                let index = self
                    .channels
                    .iter()
                    .position(|c| c == name)
                    .unwrap_or_else(|| {
                        self.channels.push(name.clone());
                        self.channels.len() - 1
                    });
                index + 1
            })
            .collect();
        if previous_count != self.channels.len() {
            self.refresh_default_visible_channels();
            for row in &mut self.samples {
                row.resize(1 + self.channels.len(), f64::NAN);
            }
            self.ui_revision += 1;
        } else if self.samples.is_empty() {
            self.ui_revision += 1;
        }
        columns
    }

    pub(super) fn ingest_row(&mut self, t_s: f64, columns: &[usize], values: &[f64]) {
        let prev_trig_val = if self.trigger_mode == "single" && self.single_armed {
            self.latest_value_of(&self.trigger_channel)
        } else {
            None
        };
        let mut row = vec![f64::NAN; 1 + self.channels.len()];
        row[0] = t_s;
        for (&col, &value) in columns.iter().zip(values) {
            row[col] = value;
        }
        if self.samples.len() >= self.max_points {
            self.samples.pop_front();
        }
        self.samples.push_back(row);
        self.sample_seq = self.sample_seq.wrapping_add(1);

        if self.trigger_mode == "single" && self.single_armed {
            if let Some(t_hit) = self.single_triggered_at {
                if t_s >= t_hit + self.window_s * 0.65 {
                    self.paused = true;
                    self.single_armed = false;
                    self.ui_revision += 1;
                }
            } else if let (Some(y0), Some(y1)) =
                (prev_trig_val, self.latest_value_of(&self.trigger_channel))
            {
                let crossed = if self.trigger_edge == "falling" {
                    y0 > self.trigger_level && y1 <= self.trigger_level
                } else {
                    y0 < self.trigger_level && y1 >= self.trigger_level
                };
                if crossed {
                    self.single_triggered_at = Some(t_s);
                }
            }
        }
    }

    pub(super) fn latest_value_of(&self, ch_name: &str) -> Option<f64> {
        if ch_name.is_empty() {
            return None;
        }
        let col = self.channels.iter().position(|c| c == ch_name)?;
        self.samples
            .iter()
            .rev()
            .take(8)
            .find_map(|r| r.get(1 + col).copied().filter(|v| v.is_finite()))
    }

    pub(super) fn find_recent_trigger_crossing(&self, ch_name: &str, latest_t: f64) -> Option<f64> {
        let col = self.channels.iter().position(|c| c == ch_name)?;
        let search_floor = (latest_t - self.window_s * 2.5).max(0.0);
        let rising = self.trigger_edge != "falling";
        let lvl = self.trigger_level;
        let start_idx = self.samples.partition_point(|r| r[0] < search_floor);

        let mut prev: Option<(f64, f64)> = None;
        let mut last_crossing: Option<f64> = None;
        for row in self.samples.range(start_idx..) {
            let Some(y) = row.get(1 + col).copied().filter(|v| v.is_finite()) else {
                continue;
            };
            let t = row[0];
            if let Some((t0, y0)) = prev {
                let crossed = if rising {
                    y0 < lvl && y >= lvl
                } else {
                    y0 > lvl && y <= lvl
                };
                if crossed {
                    let frac = ((lvl - y0) / (y - y0).abs().max(1e-12)).clamp(0.0, 1.0);
                    let t_cross = t0 + frac * (t - t0);
                    if t_cross <= latest_t - self.window_s * 0.25 || last_crossing.is_none() {
                        last_crossing = Some(t_cross);
                    }
                }
            }
            prev = Some((t, y));
        }
        last_crossing
    }
}
