use super::time::is_time_column;
use serde_json::Value;
use std::{collections::VecDeque, time::Instant};

const DEFAULT_STREAM_CAP: usize = 262_144;
const MAX_DYNAMIC_CHANNELS: usize = 128;

pub(crate) struct HubState {
    pub(crate) channels: Vec<String>,
    pub(crate) buffer: VecDeque<Vec<f64>>,
    pub(crate) total_ingested: u64,
    pub(crate) revision: u64,
    pub(crate) clear_seq: u64,
    max_points: Option<usize>,
    started_at: Instant,
    sample_index: u64,
    rate_hz: Option<f64>,
    csv_columns: Vec<Option<usize>>,
    csv_time_col: Option<usize>,
}

impl HubState {
    pub(crate) fn history(max_points: usize, rate_hz: Option<f64>) -> Self {
        Self {
            max_points: Some(max_points.max(100)),
            ..Self::stream(max_points, rate_hz)
        }
    }

    pub(crate) fn stream(capacity: usize, rate_hz: Option<f64>) -> Self {
        Self {
            channels: Vec::new(),
            buffer: VecDeque::with_capacity(capacity.min(4096)),
            max_points: Some(capacity.max(DEFAULT_STREAM_CAP)),
            started_at: Instant::now(),
            sample_index: 0,
            total_ingested: 0,
            revision: 0,
            clear_seq: 0,
            rate_hz,
            csv_columns: Vec::new(),
            csv_time_col: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn take_rows(&mut self) -> Vec<Vec<f64>> {
        let width = self.channels.len() + 1;
        self.buffer
            .drain(..)
            .map(|mut row| {
                row.resize(width, f64::NAN);
                row
            })
            .collect()
    }

    pub(crate) fn take_flat_rows(&mut self, out: &mut Vec<f64>) -> usize {
        out.clear();
        let stride = self.channels.len() + 1;
        if self.buffer.is_empty() || stride < 2 {
            self.buffer.clear();
            return stride;
        }
        out.reserve(self.buffer.len() * stride);
        while let Some(row) = self.buffer.pop_front() {
            let copy_n = row.len().min(stride);
            out.extend_from_slice(&row[..copy_n]);
            for _ in copy_n..stride {
                out.push(f64::NAN);
            }
        }
        stride
    }

    fn ensure_channel(&mut self, name: &str) -> Option<usize> {
        if let Some(idx) = self.channels.iter().position(|c| c == name) {
            return Some(idx);
        }
        if self.channels.len() >= MAX_DYNAMIC_CHANNELS {
            return None;
        }
        self.channels.push(name.to_owned());
        Some(self.channels.len() - 1)
    }

    fn next_time(&mut self) -> f64 {
        let idx = self.sample_index;
        self.sample_index += 1;
        if let Some(rate) = self.rate_hz
            && rate.is_finite()
            && rate > 0.0
        {
            idx as f64 / rate
        } else {
            self.started_at.elapsed().as_secs_f64()
        }
    }

    pub(crate) fn push_sample(&mut self, time_s: f64, pairs: &[(String, f64)]) {
        if !time_s.is_finite() || !pairs.iter().any(|(_, value)| value.is_finite()) {
            return;
        }
        let mut resolved = Vec::with_capacity(pairs.len());
        for (name, value) in pairs {
            if value.is_finite()
                && let Some(ch_idx) = self.ensure_channel(name)
            {
                resolved.push((ch_idx + 1, *value));
            }
        }
        if resolved.is_empty() {
            return;
        }
        let mut row = self.begin_row(time_s);
        for (col, value) in resolved {
            if col >= row.len() {
                row.resize(col + 1, f64::NAN);
            }
            row[col] = value;
        }
        self.finish_row(row);
    }

    fn begin_row(&mut self, time_s: f64) -> Vec<f64> {
        let mut row = if self
            .max_points
            .is_some_and(|limit| self.buffer.len() >= limit)
        {
            self.buffer.pop_front().unwrap_or_default()
        } else {
            Vec::with_capacity(self.channels.len() + 1)
        };
        row.clear();
        row.resize(self.channels.len() + 1, f64::NAN);
        row[0] = time_s;
        row
    }

    fn finish_row(&mut self, row: Vec<f64>) {
        self.revision = self.revision.wrapping_add(1);
        self.total_ingested = self.total_ingested.wrapping_add(1);
        self.buffer.push_back(row);
    }

    pub(crate) fn load_file(&mut self, path: &std::path::Path) -> Result<(), String> {
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        {
            let data = super::table::load_table(path, self.rate_hz)?;
            let names: Vec<_> = super::table::signal_headers(&data.headers).collect();
            let mut pairs: Vec<_> = names
                .iter()
                .map(|name| ((*name).clone(), f64::NAN))
                .collect();
            for (i, time) in data.time_s.into_iter().enumerate() {
                for (name, value) in &mut pairs {
                    *value = data.columns[name][i];
                }
                self.push_sample(time, &pairs);
            }
        } else {
            use std::io::BufRead;
            let input = std::fs::File::open(path).map_err(|e| {
                crate::tr_format!(
                    "Failed to read waveform file \"{}\": {e}",
                    "无法读取波形文件 \"{}\": {e}",
                    path.display()
                )
            })?;
            for line in std::io::BufReader::new(input).lines() {
                self.ingest_line(&line.map_err(|e| e.to_string())?);
            }
        }
        Ok(())
    }

    pub(crate) fn ingest_line(&mut self, raw: &str) {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            return;
        }
        if line.starts_with('{') && line.ends_with('}') {
            if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(line) {
                let mut time_opt = None;
                let mut pairs = Vec::new();
                for (key, value) in &map {
                    let Some(num) = value.as_f64() else {
                        continue;
                    };
                    if !num.is_finite() {
                        continue;
                    }
                    if is_time_column(key) && time_opt.is_none() {
                        time_opt = Some(num);
                    } else {
                        pairs.push((key.clone(), num));
                    }
                }
                if !pairs.is_empty() {
                    let t = time_opt.unwrap_or_else(|| self.next_time());
                    self.push_sample(t, &pairs);
                }
            }
            return;
        }

        if line.contains('=') || (line.contains(':') && !line.starts_with('[')) {
            let mut time_opt = None;
            let mut pairs = Vec::new();
            for token in line.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
                let token = token.trim();
                if token.is_empty() {
                    continue;
                }
                let split = token.split_once('=').or_else(|| token.split_once(':'));
                let Some((k, v)) = split else {
                    continue;
                };
                let key = k.trim().trim_matches('"');
                let Ok(num) = v.trim().parse::<f64>() else {
                    continue;
                };
                if key.is_empty() || !num.is_finite() {
                    continue;
                }
                if is_time_column(key) && time_opt.is_none() {
                    time_opt = Some(num);
                } else {
                    pairs.push((key.to_owned(), num));
                }
            }
            if !pairs.is_empty() {
                let t = time_opt.unwrap_or_else(|| self.next_time());
                self.push_sample(t, &pairs);
                return;
            }
        }

        let delimiter = if line.contains(',') {
            ','
        } else if line.contains('\t') {
            '\t'
        } else {
            ' '
        };
        let quoted;
        let fields: Vec<&str> = if delimiter == ' ' {
            line.split_whitespace().collect()
        } else if delimiter == ',' && line.contains('"') {
            quoted = super::csv::parse_csv_line(line);
            quoted.iter().map(String::as_str).collect()
        } else {
            line.split(delimiter).map(str::trim).collect()
        };
        let parsed: Vec<_> = fields
            .iter()
            .map(|f| f.parse::<f64>().ok().filter(|v| v.is_finite()))
            .collect();
        if parsed.iter().all(Option::is_none) {
            if fields
                .iter()
                .all(|f| f.is_empty() || f.parse::<f64>().is_ok())
            {
                return;
            }
            self.csv_time_col = fields.iter().position(|s| is_time_column(s));
            self.csv_columns.clear();
            for (idx, name) in fields.into_iter().enumerate() {
                let column = if self.csv_time_col == Some(idx) || name.is_empty() {
                    None
                } else {
                    self.ensure_channel(name).map(|c| c + 1)
                };
                self.csv_columns.push(column);
            }
            return;
        }
        let time_s = self
            .csv_time_col
            .and_then(|idx| parsed.get(idx).copied().flatten())
            .unwrap_or_else(|| self.next_time());
        if !parsed
            .iter()
            .enumerate()
            .any(|(idx, v)| Some(idx) != self.csv_time_col && v.is_some())
        {
            return;
        }
        if self.csv_columns.len() < parsed.len() {
            self.csv_columns.resize(parsed.len(), None);
        }
        let mut resolved = Vec::with_capacity(parsed.len());
        for (idx, value) in parsed.into_iter().enumerate() {
            let Some(num) = value else {
                continue;
            };
            if Some(idx) == self.csv_time_col {
                continue;
            }
            let column = if let Some(column) = self.csv_columns[idx] {
                Some(column)
            } else {
                let col = self
                    .ensure_channel(&format!("ch{}", idx + 1))
                    .map(|c| c + 1);
                self.csv_columns[idx] = col;
                col
            };
            if let Some(col) = column {
                resolved.push((col, num));
            }
        }
        if resolved.is_empty() {
            return;
        }
        let mut row = self.begin_row(time_s);
        for (col, num) in resolved {
            if col >= row.len() {
                row.resize(col + 1, f64::NAN);
            }
            row[col] = num;
        }
        self.finish_row(row);
    }

    pub(super) fn reset_file(&mut self) {
        self.csv_columns.clear();
        self.csv_time_col = None;
        self.clear();
    }

    pub(crate) fn clear(&mut self) {
        self.buffer.clear();
        self.started_at = Instant::now();
        self.sample_index = 0;
        self.total_ingested = 0;
        self.clear_seq = self.clear_seq.wrapping_add(1);
        self.revision = self.revision.wrapping_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tui_history_recycles_only_the_configured_window() {
        let mut hub = HubState::history(100, Some(100.0));
        hub.ingest_line("x=3,y=4");
        let first = hub.buffer[0].as_ptr();
        for _ in 0..100 {
            hub.ingest_line("x=1");
        }
        assert_eq!(hub.buffer.len(), 100);
        assert_eq!(hub.buffer.back().unwrap().as_ptr(), first);
        assert!(hub.buffer.back().unwrap()[2].is_nan());
        for _ in 0..10_000 {
            hub.ingest_line("x=2");
        }
        assert_eq!(hub.total_ingested, 10_101);
        assert_eq!(hub.buffer.len(), 100);
    }

    #[test]
    fn stream_drains_every_row_once_and_pads_new_columns() {
        let mut hub = HubState::stream(1024, None);
        assert_eq!(hub.max_points, Some(DEFAULT_STREAM_CAP));
        for _ in 0..2048 {
            hub.ingest_line("x=1");
        }
        hub.ingest_line("y=2");
        let rows = hub.take_rows();
        assert_eq!(rows.len(), 2049);
        assert_eq!(rows[0].len(), 3);
        assert!(rows[0][2].is_nan());
        assert_eq!(rows[2048][2], 2.);
        assert!(hub.take_rows().is_empty());
        assert_eq!(hub.channels, ["x", "y"]);
    }

    #[test]
    fn stream_bounds_dynamic_channels_against_malformed_keys() {
        let mut hub = HubState::stream(256, Some(100.0));
        for i in 0..200 {
            hub.ingest_line(&format!("ch_{i}={i}"));
        }
        assert_eq!(hub.channels.len(), MAX_DYNAMIC_CHANNELS);
        assert_eq!(hub.buffer.len(), MAX_DYNAMIC_CHANNELS);
    }

    #[test]
    fn ingests_json_kv_and_csv_lines() {
        let mut hub = HubState::history(100, Some(100.0));
        hub.ingest_line("{\"time_s\": 0.5, \"level_mm\": 1.25, \"rate_hz\": 300}");
        hub.ingest_line("level_mm=1.50 rate_hz=320");
        assert_eq!(hub.channels, vec!["level_mm", "rate_hz"]);
        assert_eq!(hub.buffer.len(), 2);
        assert!((hub.buffer[0][0] - 0.5).abs() < 1e-9);
        assert!((hub.buffer[0][1] - 1.25).abs() < 1e-9);
        assert!((hub.buffer[1][2] - 320.0).abs() < 1e-9);

        let mut csv_hub = HubState::history(100, None);
        csv_hub.ingest_line("time_s,phase_rad,level_mm");
        csv_hub.ingest_line("0.01,0.42,1.10");
        csv_hub.ingest_line("0.02,0.48,1.20");
        assert_eq!(csv_hub.channels, vec!["phase_rad", "level_mm"]);
        assert_eq!(csv_hub.buffer.len(), 2);
        assert!((csv_hub.buffer[1][0] - 0.02).abs() < 1e-9);
        assert!((csv_hub.buffer[1][1] - 0.48).abs() < 1e-9);
    }

    #[test]
    fn live_csv_uses_column_names_after_header_reordering() {
        let mut hub = HubState::history(100, None);
        hub.ingest_line("time_s,\"a, b\",z");
        hub.ingest_line("0,1,2");
        hub.ingest_line("z,time_s,\"a, b\"");
        hub.ingest_line("3,1,4");
        assert_eq!(hub.channels, ["a, b", "z"]);
        assert_eq!(hub.buffer[1], [1., 4., 3.]);
        let rev = hub.revision;
        hub.reset_file();
        hub.ingest_line("time_s,z");
        hub.ingest_line("2,5");
        assert_ne!(hub.revision, rev);
        assert!(hub.buffer[0][1].is_nan());
        assert_eq!(hub.buffer[0][2], 5.);
    }
}
