use super::*;
use rt_shared::contracts::SAMPLE_BATCH_SCHEMA_VERSION;

#[derive(serde::Deserialize)]
#[serde(untagged)]
pub(super) enum ChannelInput {
    Name(String),
    Meta(rt_shared::contracts::SampleChannelMeta),
}

impl ChannelInput {
    fn into_parts(self) -> (String, Option<String>) {
        match self {
            Self::Name(name) => (name, None),
            Self::Meta(meta) => (meta.name, (!meta.unit.is_empty()).then_some(meta.unit)),
        }
    }
}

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

    pub(super) fn apply_batch_channels(
        &mut self,
        schema_version: Option<u32>,
        channel_version: Option<u64>,
        seq: Option<u64>,
        channels: Option<Vec<(String, Option<String>)>>,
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
            let mut units_changed = false;
            for (name, unit) in entries {
                if name.trim().is_empty() {
                    return Err("示波器采样包含无效通道".into());
                }
                if let Some(u) = unit
                    && self.channel_units.get(&name).map(String::as_str) != Some(u.as_str())
                {
                    self.channel_units.insert(name.clone(), u);
                    units_changed = true;
                }
                names.push(name);
            }
            if let Some(ver) = channel_version {
                self.channel_version = ver;
            }
            self.ingest_channels = names.clone();
            if units_changed {
                self.ui_revision += 1;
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

    pub(super) fn ingest_rpc(&mut self, params: &Value) -> Result<Value, String> {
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
                        parsed.push((s.to_owned(), None));
                    } else if let Some(obj) = item.as_object() {
                        let name = obj
                            .get("name")
                            .or_else(|| obj.get("id"))
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned();
                        let unit = obj
                            .get("unit")
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned);
                        parsed.push((name, unit));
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

    pub(super) fn ingest_fast(
        &mut self,
        schema_version: Option<u32>,
        channel_version: Option<u64>,
        seq: Option<u64>,
        channels: Option<Vec<ChannelInput>>,
        stride: usize,
        b64: &str,
    ) -> Result<Value, String> {
        let entries = channels.map(|list| list.into_iter().map(ChannelInput::into_parts).collect());
        let names = self.apply_batch_channels(schema_version, channel_version, seq, entries)?;
        self.ingest_b64(&names, stride, b64)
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
        for row in flat.chunks_exact(stride) {
            if self.paused {
                break;
            }
            self.ingest_row(row[0], &cols, row[1..].iter().copied());
        }
        Ok(json!({
            "ok": true,
            "seq": self.sample_seq,
            "channelVersion": self.channel_version
        }))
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
            self.samples.ensure_channels(self.channels.len());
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
        if self.paused
            || !t_s.is_finite()
            || self.samples.back_time().is_some_and(|last| last > t_s)
        {
            return;
        }
        self.samples.set_capacity(self.max_points);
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
        self.samples.push(t_s, self.channels.len(), columns, values);
        let current = trigger_col
            .and_then(|col| self.samples.value_at(self.samples.len() - 1, col))
            .filter(|v| v.is_finite());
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
        self.samples.latest_in_column(col)
    }
}
