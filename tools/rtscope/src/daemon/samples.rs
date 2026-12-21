use super::*;

impl RtscopeDaemonState {
    pub(super) fn reset_capture(&mut self) {
        self.samples.clear();
        self.clear_seq = self.clear_seq.wrapping_add(1);
        self.cursor_a = None;
        self.cursor_b = None;
        self.next_cursor_is_b = false;
        self.single_triggered_at = None;
    }

    pub fn ingest(&mut self, t_s: f64, ch_names: &[String], values: &[f64]) {
        if self.paused || ch_names.is_empty() || !t_s.is_finite() {
            return;
        }
        let columns = self.prepare_channels(ch_names);
        self.ingest_row(t_s, &columns, values.iter().copied());
    }

    pub(super) fn ingest_rpc(&mut self, params: &Value, batch: bool) -> Result<Value, String> {
        let names: Vec<_> = params["channels"]
            .as_array()
            .filter(|names| !names.is_empty())
            .ok_or("示波器采样缺少通道")?
            .iter()
            .map(|name| {
                name.as_str()
                    .filter(|s| !s.trim().is_empty())
                    .ok_or("示波器采样包含无效通道")
            })
            .collect::<Result<_, _>>()?;
        let numeric = |v: &Value| v.as_f64().unwrap_or(f64::NAN);
        if !batch {
            let t = params["t"].as_f64().ok_or("示波器采样缺少时间")?;
            let values = params["values"].as_array().ok_or("示波器采样缺少数值")?;
            if !self.paused {
                let cols = self.prepare_channels(&names);
                self.ingest_row(t, &cols, values.iter().map(numeric));
            }
            return Ok(json!({"ok":true}));
        }
        if let Some(b64) = params["rowsB64"].as_str() {
            let stride = params["rowStride"]
                .as_u64()
                .map(|v| v as usize)
                .unwrap_or(names.len() + 1);
            return self.ingest_b64(&names, stride, b64);
        }
        let rows = params["rows"].as_array().ok_or("示波器采样缺少数据行")?;
        let mut columns = None;
        for row in rows {
            if self.paused {
                break;
            }
            if let Some((time, values)) = row.as_array().and_then(|arr| arr.split_first())
                && let Some(t) = time.as_f64()
            {
                let cols = columns.get_or_insert_with(|| self.prepare_channels(&names));
                self.ingest_row(t, cols, values.iter().map(numeric));
            }
        }
        Ok(json!({"ok":true, "seq":self.sample_seq}))
    }

    pub(super) fn ingest_b64(
        &mut self,
        names: &[impl AsRef<str>],
        stride: usize,
        b64: &str,
    ) -> Result<Value, String> {
        if stride < 2 || stride != names.len() + 1 {
            return Err("示波器采样步长与通道数不匹配".into());
        }
        if self.paused || b64.is_empty() {
            return Ok(json!({"ok":true, "seq":self.sample_seq}));
        }
        let flat = rt_shared::f64_b64::decode_f64s(b64)?;
        if !flat.len().is_multiple_of(stride) {
            return Err("示波器采样数据长度未按行对齐".into());
        }
        let cols = self.prepare_channels(names);
        for row in flat.chunks_exact(stride) {
            if self.paused {
                break;
            }
            self.ingest_row(row[0], &cols, row[1..].iter().copied());
        }
        Ok(json!({"ok":true, "seq":self.sample_seq}))
    }

    fn prepare_channels(&mut self, names: &[impl AsRef<str>]) -> Vec<usize> {
        let previous_count = self.channels.len();
        let columns = names
            .iter()
            .map(|name| {
                let name = name.as_ref();
                let index = self
                    .channels
                    .iter()
                    .position(|c| c == name)
                    .unwrap_or_else(|| {
                        self.channels.push(name.to_owned());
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

    pub(super) fn ingest_row(
        &mut self,
        t_s: f64,
        columns: &[usize],
        values: impl IntoIterator<Item = f64>,
    ) {
        if self.paused || !t_s.is_finite() || self.samples.back().is_some_and(|row| row[0] > t_s) {
            return;
        }
        let waiting = self.single_armed
            && self.trigger_mode == "single"
            && self.single_triggered_at.is_none();
        let trigger_col = waiting
            .then(|| {
                self.channels
                    .iter()
                    .position(|name| name == &self.trigger_channel)
            })
            .flatten();
        let previous = trigger_col.and_then(|col| self.latest_in_column(col));
        let mut row = if self.samples.len() >= self.max_points {
            self.samples.pop_front().unwrap_or_default()
        } else {
            Vec::new()
        };
        row.clear();
        row.resize(1 + self.channels.len(), f64::NAN);
        row[0] = t_s;
        for (&col, value) in columns.iter().zip(values) {
            row[col] = value;
        }
        let current = trigger_col
            .and_then(|col| row.get(col + 1).copied())
            .filter(|v| v.is_finite());
        self.samples.push_back(row);
        self.sample_seq = self.sample_seq.wrapping_add(1);

        if self.trigger_mode == "single" && self.single_armed {
            if let Some(t_hit) = self.single_triggered_at {
                if t_s >= (t_hit - self.window_s * 0.30).max(0.0) + self.window_s {
                    self.paused = true;
                    self.single_armed = false;
                    self.ui_revision += 1;
                }
            } else if let (Some(y0), Some(y1)) = (previous, current) {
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

    pub(super) fn latest_in_column(&self, col: usize) -> Option<f64> {
        self.samples
            .iter()
            .rev()
            .take(8)
            .find_map(|r| r.get(1 + col).copied().filter(|v| v.is_finite()))
    }
}
