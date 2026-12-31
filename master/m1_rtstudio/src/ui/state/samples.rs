use super::*;
use rt_shared::sample_pyramid::PyramidRing;
use std::ops::Range;

pub(crate) const MAX_CLIENT_SCOPE_ROWS: usize = 524_288;
pub(crate) const LIVE_SCOPE_MAX_ROWS: usize = 1_073_741_824;

#[derive(Clone, Copy)]
pub(crate) struct DisplayColumn {
    pub index: usize,
    pub(crate) single: bool,
    pub(crate) scale: f64,
}

impl DisplayColumn {
    #[cfg(test)]
    pub fn new(index: usize, id: &str, view: &PositionView) -> Self {
        Self {
            index,
            single: view.single(id),
            scale: 1.0,
        }
    }

    pub fn with_units(
        index: usize,
        id: &str,
        native_unit: &str,
        view: &PositionView,
        units: DisplayUnits,
    ) -> Self {
        Self {
            index,
            single: view.single(id),
            scale: units.scale_for(native_unit),
        }
    }

    #[inline]
    pub fn value(self, raw: f64) -> f64 {
        let base = if self.single {
            position::single_turn(raw)
        } else {
            raw
        };
        if self.scale == 1.0 {
            base
        } else {
            base * self.scale
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScopeSampleBuffer {
    pub channels: Vec<String>,
    pub channel_defs: Vec<Value>,
    pub default_visible: Vec<String>,
    pub axis_groups: Value,
    pub(crate) preset_tabs: Option<Vec<Value>>,
    pub(crate) default_window_s: Option<f64>,
    pub(crate) default_scale_mode: Option<String>,
    pub seq: u64,
    pub revision: Option<u64>,
    pub epoch: u64,
    pub clear_seq: u64,
    pub truncated: bool,
    pub ring: PyramidRing,
    channel_index: std::collections::HashMap<String, usize>,
}

impl Default for ScopeSampleBuffer {
    fn default() -> Self {
        Self::with_max_rows(MAX_CLIENT_SCOPE_ROWS)
    }
}

impl ScopeSampleBuffer {
    pub fn with_max_rows(max_rows: usize) -> Self {
        Self {
            channels: Vec::new(),
            channel_defs: Vec::new(),
            default_visible: Vec::new(),
            axis_groups: Value::Null,
            preset_tabs: None,
            default_window_s: None,
            default_scale_mode: None,
            seq: 0,
            revision: None,
            epoch: 0,
            clear_seq: 0,
            truncated: false,
            ring: PyramidRing::new(max_rows.max(1), true),
            channel_index: std::collections::HashMap::new(),
        }
    }

    #[inline]
    pub(crate) fn channel_col(&self, id: &str) -> Option<usize> {
        if self.channel_index.len() == self.channels.len()
            && let Some(&col) = self.channel_index.get(id)
            && self.channels.get(col).map(String::as_str) == Some(id)
        {
            return Some(col);
        }
        self.channels.iter().position(|name| name == id)
    }

    fn rebuild_channel_index(&mut self) {
        self.channel_index.clear();
        self.channel_index.reserve(self.channels.len());
        for (idx, name) in self.channels.iter().enumerate() {
            self.channel_index.entry(name.clone()).or_insert(idx);
        }
    }

    pub fn new_live() -> Self {
        Self::with_max_rows(LIVE_SCOPE_MAX_ROWS)
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SampleDelta {
    seq: Option<u64>,
    clear_seq: Option<u64>,
    ui_revision: Option<u64>,
    #[serde(default)]
    reset: bool,
    #[serde(default)]
    truncated: bool,
    #[serde(default)]
    pub(crate) has_more: bool,
    channels: Option<Vec<String>>,
    channel_defs: Option<Vec<Value>>,
    default_visible: Option<Vec<String>>,
    axis_groups: Option<Value>,
    preset_tabs: Option<Vec<Value>>,
    default_window_s: Option<f64>,
    default_scale_mode: Option<String>,
    #[serde(default, deserialize_with = "decode_rows")]
    rows: Vec<Vec<f64>>,
    #[serde(default)]
    row_stride: Option<usize>,
    #[serde(default)]
    rows_b64: Option<String>,
    #[serde(skip)]
    pub(crate) flat_rows: Vec<f64>,
}

impl SampleDelta {
    pub(crate) fn from_engine(mut delta: rtscope::daemon::ScopeSampleDelta) -> Self {
        let mut channels = None;
        let mut channel_defs = None;
        let mut default_visible = None;
        let mut axis_groups = None;
        let mut preset_tabs = None;
        let mut default_window_s = None;
        let mut default_scale_mode = None;
        if let Some(mut meta) = delta.meta.take() {
            channels = serde_json::from_value(meta["channels"].take()).ok();
            channel_defs = serde_json::from_value(meta["channelDefs"].take()).ok();
            default_visible = serde_json::from_value(meta["defaultVisible"].take()).ok();
            if !meta["axisGroups"].is_null() {
                axis_groups = Some(meta["axisGroups"].take());
            }
            preset_tabs = serde_json::from_value(meta["presetTabs"].take()).ok();
            default_window_s = meta["defaultWindowS"].as_f64();
            default_scale_mode = meta["defaultScaleMode"].as_str().map(str::to_owned);
        }
        Self {
            seq: Some(delta.seq),
            clear_seq: Some(delta.clear_seq),
            ui_revision: Some(delta.ui_revision),
            reset: delta.reset,
            truncated: delta.truncated,
            has_more: delta.has_more,
            channels,
            channel_defs,
            default_visible,
            axis_groups,
            preset_tabs,
            default_window_s,
            default_scale_mode,
            rows: Vec::new(),
            row_stride: (delta.row_stride >= 2).then_some(delta.row_stride),
            rows_b64: None,
            flat_rows: delta.flat_rows,
        }
    }
}

fn decode_rows<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<Vec<f64>>, D::Error> {
    use serde::Deserialize;
    let rows = Vec::<Vec<Option<f64>>>::deserialize(deserializer)?;
    Ok(rows
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|sample| sample.unwrap_or(f64::NAN))
                .collect()
        })
        .collect())
}

#[derive(Default)]
pub(crate) struct SampleChanges {
    pub rows: bool,
    pub metadata: bool,
}

fn build_wrapped_mask(channels: &[String]) -> Vec<bool> {
    channels
        .iter()
        .map(|id| PositionView::axis(id).is_some())
        .collect()
}

impl ScopeSampleBuffer {
    #[inline]
    pub fn len(&self) -> usize {
        self.ring.len()
    }

    #[cfg(test)]
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.ring.is_empty()
    }

    #[inline]
    pub fn front_time(&self) -> Option<f64> {
        self.ring.front_time()
    }

    #[inline]
    pub fn back_time(&self) -> Option<f64> {
        self.ring.back_time()
    }

    #[inline]
    pub fn session_start_time(&self) -> Option<f64> {
        self.ring.session_start_time()
    }

    #[inline]
    pub fn has_archive(&self) -> bool {
        self.ring.has_archive()
    }

    #[inline]
    pub fn time_at(&self, idx: usize) -> f64 {
        self.ring.time_at(idx)
    }

    #[inline]
    pub fn raw_value_at(&self, idx: usize, col_1based: usize) -> Option<f64> {
        self.ring.value_at(idx, col_1based.checked_sub(1)?)
    }

    #[inline]
    pub(crate) fn display_at(&self, idx: usize, col: DisplayColumn) -> Option<f64> {
        self.ring
            .display_value_at(idx, col.index.checked_sub(1)?, col.single, col.scale)
    }

    #[inline]
    pub fn partition_point_time(&self, pred: impl FnMut(f64) -> bool) -> usize {
        self.ring.partition_point_time(pred)
    }

    pub fn sync_channel_layout(&mut self) {
        if !self.channels.is_empty() {
            let mask = build_wrapped_mask(&self.channels);
            self.ring.configure_channels(self.channels.len(), &mask);
        }
        if self.channel_index.len() != self.channels.len() {
            self.rebuild_channel_index();
        }
    }

    #[cfg(test)]
    pub fn push_row(&mut self, row: &[f64]) {
        self.sync_channel_layout();
        self.ring.push_dense_row(row);
    }

    pub fn reset(&mut self) {
        let max_rows = self.ring.max_raw_rows();
        *self = Self {
            epoch: self.epoch.wrapping_add(1),
            ..Self::with_max_rows(max_rows)
        };
    }

    pub fn from_history_ring(
        channels: Vec<String>,
        channel_defs: Vec<Value>,
        axis_groups: Value,
        ring: PyramidRing,
    ) -> Self {
        let seq = ring.len() as u64;
        let mut buf = Self {
            channels,
            channel_defs,
            axis_groups,
            epoch: 1,
            seq,
            ring,
            ..Self::with_max_rows(seq.max(1) as usize)
        };
        buf.rebuild_channel_index();
        buf
    }

    pub fn from_history_flat(
        channels: Vec<String>,
        channel_defs: Vec<Value>,
        axis_groups: Value,
        flat_rows: &[f64],
    ) -> Self {
        let width = channels.len() + 1;
        let row_count = if width >= 2 {
            flat_rows.len() / width
        } else {
            0
        };
        let cap = row_count.max(1);
        let mut ring = PyramidRing::new(cap, false);
        let mask = build_wrapped_mask(&channels);
        if !channels.is_empty() {
            ring.configure_channels(channels.len(), &mask);
        }
        if width >= 2 {
            let cols_1based: Vec<usize> = (1..=channels.len()).collect();
            ring.push_flat_mapped(flat_rows, width, channels.len(), &cols_1based, true);
        }
        let seq = ring.len() as u64;
        let mut buf = Self {
            channels,
            channel_defs,
            axis_groups,
            epoch: 1,
            seq,
            ring,
            ..Default::default()
        };
        buf.rebuild_channel_index();
        buf
    }

    pub fn ingest_delta(&mut self, delta: &Value) -> bool {
        let Ok(delta) = <SampleDelta as serde::Deserialize>::deserialize(delta) else {
            return false;
        };
        let changes = self.apply_delta(delta);
        changes.rows || changes.metadata
    }

    fn ingest_flat_batch(&mut self, flat: &[f64], stride: usize, changes: &mut SampleChanges) {
        if stride < 2 || !flat.len().is_multiple_of(stride) {
            return;
        }
        self.sync_channel_layout();
        let ch_count = self.channels.len().max(stride - 1);
        let cols_1based: Vec<usize> = (1..=(stride - 1).min(ch_count)).collect();
        let total = flat.len() / stride;
        let mut seg_start = 0usize;

        while seg_start < total {
            let mut cur = seg_start;
            let mut last_t = self.ring.back_time();
            let mut split_at = None;
            while cur < total {
                let t = flat[cur * stride];
                if t.is_finite()
                    && let Some(prev) = last_t
                    && prev > t
                {
                    if prev - t >= 0.5 {
                        split_at = Some(cur);
                        break;
                    }
                    cur += 1;
                    continue;
                }
                if t.is_finite() {
                    last_t = Some(t);
                }
                cur += 1;
            }
            let seg_end = split_at.unwrap_or(total);
            if seg_start < seg_end {
                let pushed = self.ring.push_flat_mapped(
                    &flat[seg_start * stride..seg_end * stride],
                    stride,
                    ch_count,
                    &cols_1based,
                    true,
                );
                if pushed > 0 {
                    changes.rows = true;
                }
            }
            if let Some(restart_idx) = split_at {
                self.clear_samples();
                self.epoch = self.epoch.wrapping_add(1);
                changes.metadata = true;
                seg_start = restart_idx;
            } else {
                break;
            }
        }
    }

    pub(crate) fn apply_delta(&mut self, delta: SampleDelta) -> SampleChanges {
        let mut changes = SampleChanges::default();
        if delta.truncated {
            self.truncated = true;
        }
        let clear = delta.clear_seq.unwrap_or(self.clear_seq);
        let mut reset =
            delta.reset || clear != self.clear_seq || delta.seq.is_some_and(|n| n < self.seq);
        if let Some(names) = delta.channels
            && names != self.channels
        {
            reset |= !names.starts_with(&self.channels);
            self.channels = names;
            self.rebuild_channel_index();
            self.sync_channel_layout();
            changes.metadata = true;
        }
        if let Some(defs) = delta.channel_defs
            && defs != self.channel_defs
        {
            self.channel_defs = defs;
            changes.metadata = true;
        }
        if let Some(visible) = delta.default_visible
            && visible != self.default_visible
        {
            self.default_visible = visible;
            changes.metadata = true;
        }
        if let Some(axes) = delta.axis_groups
            && axes != self.axis_groups
        {
            self.axis_groups = axes;
            changes.metadata = true;
        }
        if let Some(tabs) = delta.preset_tabs
            && self.preset_tabs.as_ref() != Some(&tabs)
        {
            self.preset_tabs = Some(tabs);
            changes.metadata = true;
        }
        if let Some(seconds) = delta.default_window_s
            && seconds.is_finite()
            && seconds > 0.0
            && self.default_window_s != Some(seconds)
        {
            self.default_window_s = Some(seconds);
            changes.metadata = true;
        }
        if let Some(mode) = delta.default_scale_mode
            && self.default_scale_mode.as_ref() != Some(&mode)
        {
            self.default_scale_mode = Some(mode);
            changes.metadata = true;
        }
        if reset {
            self.clear_samples();
            self.clear_seq = clear;
            self.epoch = self.epoch.wrapping_add(1);
            changes.metadata = true;
            changes.rows = true;
        }
        if delta.ui_revision != self.revision {
            self.revision = delta.ui_revision;
            changes.metadata = true;
        }

        let width = self.channels.len() + 1;
        if !delta.flat_rows.is_empty() {
            let stride = delta.row_stride.unwrap_or(width);
            self.ingest_flat_batch(&delta.flat_rows, stride, &mut changes);
        } else if !delta.rows.is_empty() {
            self.sync_channel_layout();
            for row in &delta.rows {
                let Some(&t) = row.first() else {
                    continue;
                };
                if !t.is_finite() {
                    continue;
                }
                if let Some(prev) = self.ring.back_time()
                    && prev > t
                {
                    if prev - t < 0.5 {
                        continue;
                    }
                    self.clear_samples();
                    self.epoch = self.epoch.wrapping_add(1);
                    changes.metadata = true;
                }
                if self.channels.is_empty() && row.len() >= 2 {
                    self.ring.ensure_channels(row.len() - 1);
                }
                self.ring.push_dense_row(row);
                changes.rows = true;
            }
        } else if let Some(b64) = delta.rows_b64.as_deref()
            && !b64.is_empty()
            && let Ok(flat) = rt_shared::f64_b64::decode_f64s(b64)
        {
            let stride = delta.row_stride.unwrap_or(width);
            self.ingest_flat_batch(&flat, stride, &mut changes);
        }
        self.seq = delta.seq.unwrap_or(self.seq);
        changes
    }

    #[cfg(test)]
    pub fn latest_value(&self, id: &str) -> Option<f64> {
        self.latest_value_with_time(id).map(|(v, _)| v)
    }

    pub(crate) fn latest_value_with_time(&self, id: &str) -> Option<(f64, Option<f64>)> {
        let col = self.channel_col(id)?;
        if self.ring.is_empty() {
            return None;
        }
        let idx = self.ring.len() - 1;
        let val = self
            .ring
            .value_at(idx, col)
            .filter(|value| value.is_finite())?;
        let t = self.ring.time_at(idx);
        Some((val, t.is_finite().then_some(t)))
    }

    pub(crate) fn readout_value(
        &self,
        id: &str,
        col: DisplayColumn,
        display_lsb: f64,
    ) -> Option<(f64, Option<f64>)> {
        const WINDOW_S: f64 = 0.160;
        const NOISE_LOOKBACK_S: f64 = 0.250;
        const MAX_SAMPLES: usize = 256;

        let ch = self.channel_col(id)?;
        let len = self.ring.len();
        if len == 0 {
            return None;
        }
        let latest_idx = len - 1;
        let x_latest = self
            .ring
            .value_at(latest_idx, ch)
            .filter(|value| value.is_finite())?;
        let t_latest = self.ring.time_at(latest_idx);
        if !t_latest.is_finite() {
            return Some((col.value(x_latest), None));
        }
        if !display_lsb.is_finite() || display_lsb <= 0.0 {
            return Some((col.value(x_latest), Some(t_latest)));
        }

        let mut recent = [0.0_f64; 18];
        let mut r_len = 0usize;
        let mut prev_t = t_latest;
        for idx in (len.saturating_sub(18)..len).rev() {
            let t = self.ring.time_at(idx);
            if !t.is_finite() || t > prev_t || t_latest - t > NOISE_LOOKBACK_S {
                break;
            }
            let Some(v) = self
                .ring
                .value_at(idx, ch)
                .filter(|value| value.is_finite())
            else {
                break;
            };
            recent[r_len] = v;
            r_len += 1;
            prev_t = t;
        }
        if r_len < 4 {
            return Some((col.value(x_latest), Some(t_latest)));
        }

        let m = r_len - 2;
        let mut d2 = [0.0_f64; 16];
        for k in 0..m {
            d2[k] = (recent[k] - 2.0 * recent[k + 1] + recent[k + 2]).abs();
        }
        d2[..m].sort_unstable_by(f64::total_cmp);
        let pick = if m <= 3 { 0 } else { (m - 1) / 2 };
        let sigma_raw = d2[pick] / 1.652;

        let scale = col.scale.abs().max(1e-12);
        let lsb_raw = (display_lsb / scale).max(1e-12);
        let band_raw = (6.0 * sigma_raw)
            .max(4.0 * lsb_raw)
            .max(0.005 * x_latest.abs());

        let mut sum = 0.0_f64;
        let mut count = 0usize;
        let mut scan_prev_t = t_latest;
        for idx in (len.saturating_sub(MAX_SAMPLES)..len).rev() {
            let t = self.ring.time_at(idx);
            if !t.is_finite() || t > scan_prev_t || t_latest - t > WINDOW_S {
                break;
            }
            let Some(v) = self
                .ring
                .value_at(idx, ch)
                .filter(|value| value.is_finite())
            else {
                break;
            };
            if (v - x_latest).abs() > band_raw {
                break;
            }
            sum += v;
            count += 1;
            scan_prev_t = t;
        }

        let mean_raw = if count > 0 {
            sum / (count as f64)
        } else {
            x_latest
        };
        Some((col.value(mean_raw), Some(t_latest)))
    }

    fn clear_samples(&mut self) {
        self.ring.clear();
        self.truncated = false;
        self.sync_channel_layout();
    }

    pub(crate) fn channel_unit(&self, index: usize) -> &str {
        self.channel_defs
            .get(index)
            .and_then(|d| d["unit"].as_str())
            .unwrap_or("")
    }

    pub(crate) fn envelope(
        &self,
        col: DisplayColumn,
        range: Range<usize>,
        start: f64,
        span: f64,
        width: usize,
    ) -> Vec<[f64; 2]> {
        let Some(c) = col.index.checked_sub(1) else {
            return Vec::new();
        };
        self.ring
            .envelope(c, col.single, col.scale, range, start, span, width)
    }

    pub(crate) fn session_envelope(
        &self,
        col: DisplayColumn,
        start: f64,
        span: f64,
        width: usize,
    ) -> Vec<[f64; 2]> {
        let Some(c) = col.index.checked_sub(1) else {
            return Vec::new();
        };
        self.ring
            .session_envelope(c, col.single, col.scale, start, span, width)
    }

    pub(crate) fn extract_raw_points(
        &self,
        col: DisplayColumn,
        range: Range<usize>,
    ) -> Vec<[f64; 2]> {
        let Some(c) = col.index.checked_sub(1) else {
            return Vec::new();
        };
        self.ring
            .extract_raw_points(c, col.single, col.scale, range)
    }

    pub(crate) fn overview(
        &self,
        col: DisplayColumn,
        start: usize,
        end: usize,
        width: usize,
    ) -> Vec<[f64; 2]> {
        if start >= end || end > self.ring.len() {
            return Vec::new();
        }
        let t0 = self.ring.time_at(start);
        let t1 = self.ring.time_at(end - 1);
        self.envelope(col, start..end, t0, t1 - t0, width.clamp(1, 512))
    }

    pub(crate) fn session_overview(
        &self,
        col: DisplayColumn,
        t0: f64,
        t1: f64,
        width: usize,
    ) -> Vec<[f64; 2]> {
        if t1 <= t0 {
            return Vec::new();
        }
        self.session_envelope(col, t0, t1 - t0, width.clamp(1, 512))
    }

    pub(crate) fn latest_crossing(
        &self,
        col: DisplayColumn,
        rows: Range<usize>,
        rising: bool,
        level: f64,
        latest: f64,
    ) -> Option<f64> {
        let c = col.index.checked_sub(1)?;
        self.ring
            .latest_crossing(c, col.single, col.scale, rows, rising, level, latest)
    }

    pub(crate) fn sparkline(
        &self,
        id: &str,
        width: usize,
        view: PositionView,
        units: DisplayUnits,
    ) -> Vec<[f64; 2]> {
        let Some(col) = self.channel_col(id) else {
            return Vec::new();
        };
        let unit = self.channel_unit(col);
        self.overview(
            DisplayColumn::with_units(col + 1, id, unit, &view, units),
            0,
            self.ring.len(),
            width,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rt_shared::sample_pyramid::{CHUNK_ROWS, L1_ROWS};

    #[test]
    fn adding_a_channel_keeps_existing_history_without_inventing_values() {
        let mut buf = ScopeSampleBuffer::default();
        assert!(buf.ingest_delta(&json!({"channels":["a"],"seq":1,"rows":[[1,2]]})));
        assert!(buf.ingest_delta(&json!({"channels":["a","b"],"seq":2,"rows":[[2,3,4]]})));
        assert_eq!(buf.len(), 2);
        assert_eq!(buf.latest_value("b"), Some(4.0));
        let samples = buf.sparkline("b", 20, PositionView::default(), DisplayUnits::default());
        assert_eq!(samples, [[2.0, 4.0]]);
    }

    #[test]
    fn single_turn_keeps_per_axis_wrap_peaks_and_raw_rows() {
        use std::f64::consts::TAU;
        let view = PositionView::from_settings(&json!({"motor":true}));
        for id in [
            "motor_position_rad",
            "cmd_motor_position_rad",
            "rx_motor_position_rad",
        ] {
            let col = DisplayColumn::new(1, id, &view);
            assert_eq!(col.value(TAU * 2.), 0.);
            assert_eq!(col.value(-0.25), TAU - 0.25);
            assert!(col.value(f64::NAN).is_nan());
        }
        for id in [
            "output_position_rad",
            "cmd_output_position_rad",
            "electrical_angle_rad",
            "load_torque_nm",
        ] {
            assert_eq!(DisplayColumn::new(1, id, &view).value(-1.), -1.);
        }
        let mut buf = ScopeSampleBuffer::default();
        let rows: Vec<_> = (0..128).map(|i| [i as f64, i as f64 - 63.5]).collect();
        buf.ingest_delta(&json!({"seq":1,"channels":["motor_position_rad"],"channelDefs":[{"id":"motor_position_rad","unit":"rad"}],"rows":rows}));
        let pts = buf.sparkline(
            "motor_position_rad",
            1,
            view.clone(),
            DisplayUnits::default(),
        );
        let wrapped = rows.iter().map(|row| row[1].rem_euclid(TAU));
        assert!(
            pts.iter()
                .any(|p| p[1] == wrapped.clone().fold(f64::INFINITY, f64::min))
        );
        assert!(
            pts.iter()
                .any(|p| p[1] == wrapped.clone().fold(f64::NEG_INFINITY, f64::max))
        );
        let round_pts = buf.sparkline("motor_position_rad", 1, view, DisplayUnits::Round);
        assert!(round_pts.iter().all(|p| (0.0..1.0).contains(&p[1])));
        assert_eq!(buf.raw_value_at(0, 1), Some(-63.5));
    }

    #[test]
    fn overview_keeps_history_peaks_and_both_endpoints_after_rollover() {
        let mut buf = ScopeSampleBuffer::default();
        buf.channels.push("x".into());
        buf.sync_channel_layout();
        let drop_rows = CHUNK_ROWS + 9;
        let n = MAX_CLIENT_SCOPE_ROWS + drop_rows;
        let mut flat = Vec::with_capacity(n * 2);
        for i in 0..n {
            flat.push(i as f64);
            flat.push(match i {
                135 => 900.,
                3703 => 14.,
                4910 => -8.,
                _ => 1.,
            });
        }
        let mut delta: SampleDelta = serde_json::from_value(json!({})).unwrap();
        delta.row_stride = Some(2);
        delta.flat_rows = flat;
        buf.apply_delta(delta);

        let points = buf.sparkline("x", 100, PositionView::default(), DisplayUnits::default());
        assert_eq!(points.first(), Some(&[drop_rows as f64, 1.]));
        assert_eq!(points.last(), Some(&[(n - 1) as f64, 1.]));
        assert!(points.contains(&[3703., 14.]) && points.contains(&[4910., -8.]));
        assert!(points.iter().all(|point| point[1] != 900.));
        assert!(points.len() <= 400);
        assert!(points.windows(2).all(|pair| pair[0][0] <= pair[1][0]));

        let col = DisplayColumn::new(1, "x", &PositionView::default());
        let full_session = buf.session_overview(col, 0.0, (n - 1) as f64, 100);
        assert!(full_session.contains(&[135., 900.]));

        buf.ingest_delta(&json!({"reset":true,"rows":[[0,3]]}));
        assert_eq!(
            buf.sparkline("x", 100, PositionView::default(), DisplayUnits::default()),
            [[0., 3.]]
        );
    }

    #[test]
    fn idle_poll_skips_redraw_and_new_epoch_discards_old_samples() {
        let mut buf = ScopeSampleBuffer::default();
        assert!(buf.ingest_delta(
            &json!({"seq":2,"uiRevision":1,"channels":["a","b"],"rows":[[0,8,1],[1,9,null]]})
        ));
        assert!(!buf.ingest_delta(&json!({"seq":2,"uiRevision":1,"rows":[]})));
        assert_eq!(buf.latest_value("a"), Some(9.));
        assert_eq!(buf.latest_value("b"), None);
        let frozen = buf.clone();
        assert!(buf.ingest_delta(&json!({"seq":1,"reset":true,"uiRevision":1,"rows":[[0,1,2]]})));
        assert_eq!(buf.len(), 1);
        assert_eq!(frozen.latest_value("a"), Some(9.));
        assert!(buf.ingest_delta(&json!({"seq":1,"clearSeq":1,"uiRevision":1,"rows":[]})));
        assert!(buf.is_empty());
        assert!(buf.ingest_delta(
            &json!({"seq":1,"clearSeq":1,"uiRevision":2,"channelDefs":[{"id":"a"}],"rows":[]})
        ));
        assert_eq!(buf.channel_defs[0]["id"], "a");
    }

    #[test]
    fn readout_value_suppresses_steady_noise_and_truncates_immediately_on_zero_step() {
        let mut buf = ScopeSampleBuffer {
            channels: vec!["iq_a".into()],
            ..Default::default()
        };
        buf.sync_channel_layout();
        let col = DisplayColumn::new(0, "iq_a", &PositionView::default());

        for i in 0..160 {
            let t = i as f64 * 0.001;
            let ripple = if i % 2 == 0 { 0.024 } else { -0.024 };
            buf.push_row(&[t, 5.0 + ripple]);
        }
        let (steady, t_steady) = buf.readout_value("iq_a", col, 0.001).unwrap();
        assert!((steady - 5.0).abs() < 0.002, "steady={steady}");
        assert_eq!(t_steady, Some(0.159));

        buf.push_row(&[0.160, 0.001]);
        let (after_one_zero, _) = buf.readout_value("iq_a", col, 0.001).unwrap();
        assert!(
            after_one_zero.abs() < 0.005,
            "expected immediate drop to ~0 without decay tail, got {after_one_zero}"
        );

        buf.push_row(&[0.161, -0.001]);
        let (after_two_zero, _) = buf.readout_value("iq_a", col, 0.001).unwrap();
        assert!(
            after_two_zero.abs() < 1e-6,
            "expected exact zero cancellation, got {after_two_zero}"
        );
    }

    #[test]
    fn readout_value_tracks_deceleration_ramp_to_zero_and_avoids_single_turn_wrap_ghost() {
        use std::f64::consts::TAU;

        let mut ramp_buf = ScopeSampleBuffer {
            channels: vec!["vel".into()],
            ..Default::default()
        };
        ramp_buf.sync_channel_layout();
        let vel_col = DisplayColumn::new(0, "vel", &PositionView::default());
        for (i, v) in [3.0, 2.5, 2.0, 1.5, 1.0, 0.5, 0.0].into_iter().enumerate() {
            ramp_buf.push_row(&[i as f64 * 0.020, v]);
        }
        let (at_zero, _) = ramp_buf.readout_value("vel", vel_col, 0.001).unwrap();
        assert_eq!(at_zero, 0.0);

        let mut wrap_buf = ScopeSampleBuffer {
            channels: vec!["motor_position_rad".into()],
            ..Default::default()
        };
        wrap_buf.sync_channel_layout();
        let single_view = PositionView::from_settings(&json!({"motor": true}));
        let pos_col = DisplayColumn::new(0, "motor_position_rad", &single_view);
        for (i, v) in [TAU - 0.015, TAU - 0.010, TAU - 0.003, 0.002, 0.004]
            .into_iter()
            .enumerate()
        {
            wrap_buf.push_row(&[i as f64 * 0.005, v]);
        }
        let (wrapped, _) = wrap_buf
            .readout_value("motor_position_rad", pos_col, 0.001)
            .unwrap();
        assert!(
            (wrapped - 0.003).abs() < 0.002,
            "expected post-wrap value near 0.003, got {wrapped}"
        );
    }

    #[test]
    fn trigger_crossing_matches_raw_scan_across_chunks_and_scales() {
        let mut buf = ScopeSampleBuffer::default();
        buf.channels.push("motor_position_rad".into());
        buf.sync_channel_layout();
        let cap = CHUNK_ROWS * 3;
        buf.ring.set_capacity(cap);
        let n = cap + L1_ROWS * 3 + 17;
        let mut flat = Vec::with_capacity(n * 2);
        for i in 0..n {
            flat.push(i as f64);
            let y = if i % 127 == 0 || (i / L1_ROWS).is_multiple_of(11) {
                f64::NAN
            } else {
                10. * ((i as f64) * 0.017).cos()
            };
            flat.push(y);
        }
        let mut delta: SampleDelta = serde_json::from_value(json!({})).unwrap();
        delta.row_stride = Some(2);
        delta.flat_rows = flat;
        buf.apply_delta(delta);

        let scan =
            |col: DisplayColumn, rows: Range<usize>, rising: bool, level: f64, latest: f64| {
                for i in (rows.start + 1..rows.end).rev() {
                    let Some(v0) = buf.display_at(i - 1, col) else {
                        continue;
                    };
                    let Some(v1) = buf.display_at(i, col) else {
                        continue;
                    };
                    let crossed = if rising {
                        v0 < level && v1 >= level
                    } else {
                        v0 > level && v1 <= level
                    };
                    if crossed {
                        let frac = ((level - v0).abs() / (v1 - v0).abs().max(1e-12)).clamp(0., 1.);
                        let t0 = buf.time_at(i - 1);
                        let t1 = buf.time_at(i);
                        let t = t0 + frac * (t1 - t0);
                        if t <= latest {
                            return Some(t);
                        }
                    }
                }
                None
            };

        for single in [true, false] {
            for scale in [1.0, 180.0 / std::f64::consts::PI] {
                let col = DisplayColumn {
                    index: 1,
                    single,
                    scale,
                };
                for rising in [true, false] {
                    for range in [0usize..0, 0..1, 5..529, 64..2500, cap - 2500..cap] {
                        for level in [-13., -1., 0., 3., 6., 11.] {
                            let scaled_level = level * scale;
                            let latest = if range.end == 0 {
                                0.0
                            } else {
                                buf.time_at(range.end - 1) - 0.6
                            };
                            let expected = scan(col, range.clone(), rising, scaled_level, latest);
                            assert_eq!(
                                buf.latest_crossing(
                                    col,
                                    range.clone(),
                                    rising,
                                    scaled_level,
                                    latest
                                ),
                                expected
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    #[ignore = "run manually with --ignored --nocapture"]
    fn benchmark_pyramid_ingest_envelope_and_24h_endurance() {
        use std::{hint::black_box, time::Instant};
        let mut buf = ScopeSampleBuffer::default();
        buf.channels = (0..8).map(|i| format!("ch_{i}")).collect();
        buf.channels[0] = "motor_position_rad".into();
        buf.sync_channel_layout();

        let stride = 9;
        let batch_rows = 4096usize;
        let total_batches = 512usize;
        let mut batch = vec![0.0_f64; batch_rows * stride];

        let t_ingest = Instant::now();
        for b in 0..total_batches {
            for r in 0..batch_rows {
                let idx = b * batch_rows + r;
                let t = idx as f64 * 0.0001;
                let base = r * stride;
                batch[base] = t;
                for c in 0..8 {
                    batch[base + 1 + c] = (t * (15.0 + c as f64 * 7.0)).sin() * 12.0;
                }
            }
            let mut delta: SampleDelta = serde_json::from_value(json!({})).unwrap();
            delta.seq = Some(((b + 1) * batch_rows) as u64);
            delta.row_stride = Some(stride);
            delta.flat_rows.clone_from(&batch);
            buf.apply_delta(delta);
        }
        let ingest_ms = t_ingest.elapsed().as_secs_f64() * 1e3;

        let col = DisplayColumn {
            index: 1,
            single: true,
            scale: 1.0,
        };
        let t_env = Instant::now();
        let iters = 500;
        for _ in 0..iters {
            black_box(buf.overview(col, 0, buf.len(), 600));
            black_box(buf.session_overview(col, 0.0, buf.back_time().unwrap(), 600));
        }
        let env_us = t_env.elapsed().as_secs_f64() * 1e6 / (iters as f64 * 2.0);
        println!(
            "ingested {} rows x 8ch (with 24h archive) in {ingest_ms:.2}ms; envelope+session_overview avg={env_us:.2}us",
            total_batches * batch_rows
        );
    }
}
