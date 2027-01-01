use super::*;
use rt_shared::contracts::SAMPLE_BATCH_SCHEMA_VERSION;

const TIMESTAMP_RESET_THRESHOLD_S: f64 = 0.5;

impl RtscopeDaemonState {
    pub(super) fn reset_capture(&mut self) {
        self.samples.clear();
        self.sample_seq = 0;
        self.clear_seq = self.clear_seq.wrapping_add(1);
        self.cursor_a = None;
        self.cursor_b = None;
        self.next_cursor_is_b = false;
        self.single_triggered_at = None;
        if let Some(w) = &self.shm_writer {
            w.reset(self.clear_seq, self.ui_revision);
        }
    }

    pub(super) fn sync_shm_channels(&mut self) {
        if self.shm_writer.is_none() || self.channels.is_empty() {
            return;
        }
        let meta: Vec<rt_shared::contracts::SampleChannelMeta> = self
            .channels
            .iter()
            .map(|name| {
                if let Some(existing) = self.stream_channel_meta.get(name) {
                    existing.clone()
                } else {
                    rt_shared::contracts::SampleChannelMeta::named(
                        name.clone(),
                        self.channel_units.get(name).cloned().unwrap_or_default(),
                    )
                }
            })
            .collect();
        let ch_ver = self.channel_version.max(1);
        let ui_rev = self.ui_revision;
        if let Some(w) = &mut self.shm_writer {
            w.update_channels(ch_ver, ui_rev, &meta);
        }
    }

    pub fn ingest(&mut self, t_s: f64, ch_names: &[String], values: &[f64]) {
        if self.paused || ch_names.is_empty() || !t_s.is_finite() {
            return;
        }
        let columns = self.prepare_channels(ch_names);
        self.ingest_row(t_s, &columns, values.iter().copied());
    }

    pub(super) fn apply_batch_channels(
        &mut self,
        schema_version: Option<u32>,
        channel_version: Option<u64>,
        seq: Option<u64>,
        channels: Option<Vec<rt_shared::contracts::SampleChannelMeta>>,
    ) -> Result<Vec<String>, String> {
        if let Some(version) = schema_version
            && version != SAMPLE_BATCH_SCHEMA_VERSION
        {
            return Err(format!("不支持的采样批次版本: schemaVersion={version}"));
        }
        if let Some(seq_val) = seq {
            self.ingest_seq = seq_val;
        }
        if let Some(entries) = channels {
            if entries.is_empty() {
                return Err("示波器采样缺少通道".into());
            }
            let mut names = Vec::with_capacity(entries.len());
            let mut meta_changed = false;
            for item in entries {
                if item.name.trim().is_empty() {
                    return Err("示波器采样包含无效通道".into());
                }
                if !item.unit.is_empty()
                    && self.channel_units.get(&item.name).map(String::as_str)
                        != Some(item.unit.as_str())
                {
                    self.channel_units
                        .insert(item.name.clone(), item.unit.clone());
                    meta_changed = true;
                }
                let has_rich = item.label.is_some()
                    || item.group.is_some()
                    || item.color.is_some()
                    || item.axis_group.is_some()
                    || item.dashed.is_some();
                if has_rich && self.stream_channel_meta.get(&item.name) != Some(&item) {
                    self.stream_channel_meta
                        .insert(item.name.clone(), item.clone());
                    meta_changed = true;
                }
                names.push(item.name);
            }
            if let Some(ver) = channel_version {
                self.channel_version = ver;
            }
            self.ingest_channels = names.clone();
            if meta_changed {
                self.ui_revision += 1;
                self.sync_shm_channels();
            }
            return Ok(names);
        }
        if let Some(ver) = channel_version
            && ver == self.channel_version
            && !self.ingest_channels.is_empty()
        {
            return Ok(self.ingest_channels.clone());
        }
        Err("示波器采样缺少通道定义或版本不匹配".into())
    }

    pub(super) fn ingest_json(&mut self, params: &Value) -> Result<Value, String> {
        let schema_version = params["schemaVersion"]
            .as_u64()
            .and_then(|v| u32::try_from(v).ok());
        let channel_version = params["channelVersion"].as_u64();
        let seq = params["seq"].as_u64();
        let channels = match params.get("channels") {
            Some(Value::Array(arr)) => {
                let mut parsed = Vec::with_capacity(arr.len());
                for item in arr {
                    if let Some(s) = item.as_str() {
                        parsed.push(rt_shared::contracts::SampleChannelMeta::named(s, ""));
                    } else if let Some(obj) = item.as_object() {
                        let name = obj
                            .get("name")
                            .or_else(|| obj.get("id"))
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned();
                        let str_opt = |k: &str| {
                            obj.get(k)
                                .and_then(Value::as_str)
                                .filter(|s| !s.is_empty())
                                .map(str::to_owned)
                        };
                        parsed.push(rt_shared::contracts::SampleChannelMeta {
                            name,
                            unit: str_opt("unit").unwrap_or_default(),
                            label: str_opt("label"),
                            group: str_opt("group"),
                            color: str_opt("color"),
                            axis_group: str_opt("axisGroup"),
                            dashed: obj.get("dashed").and_then(Value::as_bool),
                        });
                    } else {
                        return Err("示波器采样包含无效通道".into());
                    }
                }
                Some(parsed)
            }
            Some(Value::Null) | None => None,
            _ => return Err("示波器采样通道格式无效".into()),
        };
        let names = self.apply_batch_channels(schema_version, channel_version, seq, channels)?;
        let numeric = |v: &Value| v.as_f64().unwrap_or(f64::NAN);
        if let Some(b64) = params["rowsB64"].as_str() {
            let stride = params["rowStride"]
                .as_u64()
                .map(|v| v as usize)
                .unwrap_or(names.len() + 1);
            return self.ingest_b64(&names, stride, b64);
        }
        if let Some(rows) = params["rows"].as_array() {
            if !self.paused && !rows.is_empty() {
                let stride = 1 + names.len();
                let mut flat = Vec::with_capacity(rows.len() * stride);
                for row in rows {
                    if let Some((time, values)) = row.as_array().and_then(|arr| arr.split_first())
                        && let Some(t) = time.as_f64()
                    {
                        flat.push(t);
                        let take_n = values.len().min(names.len());
                        for v in &values[..take_n] {
                            flat.push(numeric(v));
                        }
                        for _ in take_n..names.len() {
                            flat.push(f64::NAN);
                        }
                    }
                }
                if !flat.is_empty() {
                    let cols = self.prepare_channels(&names);
                    self.ingest_flat_batch(&cols, stride, &flat);
                }
            }
            return Ok(json!({
                "ok": true,
                "seq": self.sample_seq,
                "channelVersion": self.channel_version
            }));
        }
        let t = params["t"].as_f64().ok_or("示波器采样缺少时间或数据行")?;
        let values = params["values"].as_array().ok_or("示波器采样缺少数值")?;
        if !self.paused {
            let cols = self.prepare_channels(&names);
            self.ingest_row(t, &cols, values.iter().map(numeric));
        }
        Ok(json!({
            "ok": true,
            "seq": self.sample_seq,
            "channelVersion": self.channel_version
        }))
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
            return Ok(json!({
                "ok": true,
                "seq": self.sample_seq,
                "channelVersion": self.channel_version
            }));
        }
        let flat = rt_shared::f64_b64::decode_f64s(b64)?;
        if !flat.len().is_multiple_of(stride) {
            return Err("示波器采样数据长度未按行对齐".into());
        }
        let cols = self.prepare_channels(names);
        self.ingest_flat_batch(&cols, stride, &flat);
        Ok(json!({
            "ok": true,
            "seq": self.sample_seq,
            "channelVersion": self.channel_version
        }))
    }

    pub fn ingest_raw_rows(
        &mut self,
        channel_version: u64,
        seq: u64,
        channels: Option<&[rt_shared::contracts::SampleChannelMeta]>,
        stride: usize,
        flat_rows: &[f64],
    ) -> Result<Value, String> {
        if channels.is_none()
            && channel_version == self.channel_version
            && !self.ingest_channels.is_empty()
            && self.cached_ingest_version == channel_version
            && self.cached_ingest_cols.len() == self.ingest_channels.len()
        {
            if seq != 0 && self.ingest_seq != 0 && seq <= self.ingest_seq {
                return Err("示波器采样序号未递增".into());
            }
            if seq != 0 {
                self.ingest_seq = seq;
            }
            if stride < 2 || stride != self.cached_ingest_cols.len() + 1 {
                return Err("示波器采样步长与通道数不匹配".into());
            }
            if self.paused || flat_rows.is_empty() {
                return Ok(json!({
                    "ok": true,
                    "seq": self.sample_seq,
                    "channelVersion": self.channel_version
                }));
            }
            if !flat_rows.len().is_multiple_of(stride) {
                return Err("示波器采样数据长度未按行对齐".into());
            }
            if self.samples.is_empty() {
                self.ui_revision += 1;
                self.sync_shm_channels();
            }
            let cols = std::mem::take(&mut self.cached_ingest_cols);
            self.ingest_flat_batch(&cols, stride, flat_rows);
            self.cached_ingest_cols = cols;
            return Ok(json!({
                "ok": true,
                "seq": self.sample_seq,
                "channelVersion": self.channel_version
            }));
        }
        let entries = channels.map(|list| list.to_vec());
        let names = self.apply_batch_channels(
            Some(SAMPLE_BATCH_SCHEMA_VERSION),
            Some(channel_version),
            Some(seq),
            entries,
        )?;
        if stride < 2 || stride != names.len() + 1 {
            return Err("示波器采样步长与通道数不匹配".into());
        }
        if self.paused || flat_rows.is_empty() {
            return Ok(json!({
                "ok": true,
                "seq": self.sample_seq,
                "channelVersion": self.channel_version
            }));
        }
        if !flat_rows.len().is_multiple_of(stride) {
            return Err("示波器采样数据长度未按行对齐".into());
        }
        let cols = self.prepare_channels(&names);
        self.ingest_flat_batch(&cols, stride, flat_rows);
        self.cached_ingest_version = self.channel_version;
        self.cached_ingest_cols = cols;
        Ok(json!({
            "ok": true,
            "seq": self.sample_seq,
            "channelVersion": self.channel_version
        }))
    }

    fn prepare_channels(&mut self, names: &[impl AsRef<str>]) -> Vec<usize> {
        if self.channel_index.len() != self.channels.len() {
            self.channel_index.clear();
            self.channel_index.reserve(self.channels.len());
            for (idx, name) in self.channels.iter().enumerate() {
                self.channel_index.entry(name.clone()).or_insert(idx);
            }
        }
        let previous_count = self.channels.len();
        let mut columns = Vec::with_capacity(names.len());
        for name in names {
            let name = name.as_ref();
            let index = if let Some(&idx) = self.channel_index.get(name) {
                idx
            } else {
                let idx = self.channels.len();
                let owned = name.to_owned();
                self.channels.push(owned.clone());
                self.channel_index.insert(owned, idx);
                idx
            };
            columns.push(index + 1);
        }
        if previous_count != self.channels.len() {
            self.refresh_default_visible_channels();
            self.samples.ensure_channels(self.channels.len());
            self.ui_revision += 1;
            self.sync_shm_channels();
        } else if self.samples.is_empty() {
            self.ui_revision += 1;
            self.sync_shm_channels();
        }
        columns
    }

    fn flush_dense_rows(
        &mut self,
        dense_rows: &[f64],
        dense_stride: usize,
        identity_cols: &[usize],
    ) {
        if dense_rows.is_empty() || dense_stride < 2 {
            return;
        }
        let total_channels = self.channels.len();
        let pushed = self.samples.push_flat_mapped(
            dense_rows,
            dense_stride,
            total_channels,
            identity_cols,
            false,
        );
        if pushed == 0 {
            return;
        }
        self.sample_seq = self.sample_seq.wrapping_add(pushed as u64);
        let cur_seq = self.sample_seq;
        let cur_clear = self.clear_seq;
        let cur_rev = self.ui_revision;
        if let Some(w) = &mut self.shm_writer {
            w.push_flat_rows(dense_rows, dense_stride, cur_seq, cur_clear, cur_rev);
        }
    }

    fn ingest_flat_batch(&mut self, cols_1based: &[usize], stride: usize, flat_rows: &[f64]) {
        if self.paused || stride < 2 || flat_rows.len() < stride || self.channels.is_empty() {
            return;
        }
        self.samples.set_capacity(self.max_points);
        let total_channels = self.channels.len();
        let dense_stride = 1 + total_channels;
        let identity = cols_1based.len() == total_channels
            && stride == dense_stride
            && cols_1based.iter().enumerate().all(|(i, &c)| c == i + 1);
        let single_active = self.trigger_mode == "single" && self.single_armed;

        if identity && !single_active {
            let t0 = flat_rows[0];
            if t0.is_finite()
                && self
                    .samples
                    .back_time()
                    .is_some_and(|last| t0 < last - TIMESTAMP_RESET_THRESHOLD_S)
            {
                self.ui_revision += 1;
                self.reset_capture();
            }
            let mut clean = true;
            let mut prev = self.samples.back_time();
            for row in flat_rows.chunks_exact(stride) {
                let t = row[0];
                if !t.is_finite() || prev.is_some_and(|p| t < p) {
                    clean = false;
                    break;
                }
                prev = Some(t);
            }
            if clean {
                let pushed = self.samples.push_flat_mapped(
                    flat_rows,
                    stride,
                    total_channels,
                    cols_1based,
                    false,
                );
                if pushed > 0 {
                    self.sample_seq = self.sample_seq.wrapping_add(pushed as u64);
                    let cur_seq = self.sample_seq;
                    let cur_clear = self.clear_seq;
                    let cur_rev = self.ui_revision;
                    if let Some(w) = &mut self.shm_writer {
                        w.push_flat_rows(flat_rows, stride, cur_seq, cur_clear, cur_rev);
                    }
                }
                return;
            }
        }

        let mut stack_id = [0usize; 64];
        let heap_id: Vec<usize>;
        let identity_cols: &[usize] = if total_channels <= 64 {
            for (i, slot) in stack_id[..total_channels].iter_mut().enumerate() {
                *slot = i + 1;
            }
            &stack_id[..total_channels]
        } else {
            heap_id = (1..=total_channels).collect();
            &heap_id
        };

        let trigger_col = single_active
            .then(|| {
                self.channels
                    .iter()
                    .position(|name| name == &self.trigger_channel)
            })
            .flatten();
        let mut prev_trig = trigger_col.and_then(|col| self.latest_in_column(col));
        let mut last_t = self.samples.back_time();

        let nrows = flat_rows.len() / stride;
        if nrows == 1 && dense_stride <= 65 {
            let t_s = flat_rows[0];
            if !t_s.is_finite() {
                return;
            }
            if let Some(last) = last_t {
                if t_s < last - TIMESTAMP_RESET_THRESHOLD_S {
                    self.ui_revision += 1;
                    self.reset_capture();
                    prev_trig = None;
                } else if t_s < last {
                    return;
                }
            }
            let mut single_dense = [f64::NAN; 65];
            single_dense[0] = t_s;
            if identity {
                single_dense[1..dense_stride].copy_from_slice(&flat_rows[1..dense_stride]);
            } else {
                for (&col_1, &val) in cols_1based.iter().zip(flat_rows[1..].iter()) {
                    if col_1 >= 1 && col_1 <= total_channels {
                        single_dense[col_1] = val;
                    }
                }
            }
            self.flush_dense_rows(&single_dense[..dense_stride], dense_stride, identity_cols);
            if single_active {
                let cur_trig = trigger_col
                    .map(|c| single_dense[1 + c])
                    .filter(|v| v.is_finite());
                self.advance_single_trigger(t_s, prev_trig, cur_trig);
            }
            return;
        }

        let mut dense_buf = Vec::with_capacity(nrows * dense_stride);
        for row in flat_rows.chunks_exact(stride) {
            if self.paused {
                break;
            }
            let t_s = row[0];
            if !t_s.is_finite() {
                continue;
            }
            if let Some(last) = last_t {
                if t_s < last - TIMESTAMP_RESET_THRESHOLD_S {
                    self.flush_dense_rows(&dense_buf, dense_stride, identity_cols);
                    dense_buf.clear();
                    self.ui_revision += 1;
                    self.reset_capture();
                    prev_trig = None;
                } else if t_s < last {
                    continue;
                }
            }
            last_t = Some(t_s);
            let row_start = dense_buf.len();
            dense_buf.push(t_s);
            if identity {
                dense_buf.extend_from_slice(&row[1..]);
            } else {
                dense_buf.resize(row_start + dense_stride, f64::NAN);
                for (&col_1, &val) in cols_1based.iter().zip(row[1..].iter()) {
                    if col_1 >= 1 && col_1 <= total_channels {
                        dense_buf[row_start + col_1] = val;
                    }
                }
            }
            if self.trigger_mode == "single" && self.single_armed {
                let cur_trig = trigger_col
                    .map(|c| dense_buf[row_start + 1 + c])
                    .filter(|v| v.is_finite());
                self.advance_single_trigger(t_s, prev_trig, cur_trig);
                if cur_trig.is_some() {
                    prev_trig = cur_trig;
                }
            }
        }
        self.flush_dense_rows(&dense_buf, dense_stride, identity_cols);
    }

    #[inline]
    fn advance_single_trigger(&mut self, t_s: f64, previous: Option<f64>, current: Option<f64>) {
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
                if t_s >= (t_s - self.window_s * 0.30).max(0.0) + self.window_s {
                    self.paused = true;
                    self.single_armed = false;
                    self.ui_revision += 1;
                }
            }
        }
    }

    pub(super) fn ingest_row(
        &mut self,
        t_s: f64,
        columns: &[usize],
        values: impl IntoIterator<Item = f64>,
    ) {
        if self.paused || !t_s.is_finite() || columns.is_empty() {
            return;
        }
        let stride = 1 + columns.len();
        if stride <= 65 {
            let mut stack = [f64::NAN; 65];
            stack[0] = t_s;
            for (slot, val) in stack[1..stride].iter_mut().zip(values) {
                *slot = val;
            }
            self.ingest_flat_batch(columns, stride, &stack[..stride]);
        } else {
            let mut row = Vec::with_capacity(stride);
            row.push(t_s);
            row.extend(values.into_iter().take(columns.len()));
            row.resize(stride, f64::NAN);
            self.ingest_flat_batch(columns, stride, &row);
        }
    }

    pub(super) fn latest_in_column(&self, col: usize) -> Option<f64> {
        self.samples.latest_in_column(col)
    }
}
