use super::*;
mod envelope;
mod trigger;
use envelope::PeakBlock;

const MAX_CLIENT_SCOPE_ROWS: usize = 300_000;
const BLOCK: usize = 128;

#[derive(Clone, Copy)]
pub(crate) struct DisplayColumn {
    pub index: usize,
    single: bool,
}

impl DisplayColumn {
    pub fn new(index: usize, id: &str, view: &PositionView) -> Self {
        Self {
            index,
            single: view.single(id),
        }
    }

    pub fn value(self, raw: f64) -> f64 {
        if self.single {
            position::single_turn(raw)
        } else {
            raw
        }
    }

    pub fn read(self, row: &[f64]) -> Option<f64> {
        row.get(self.index).map(|&v| self.value(v))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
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
    pub rows: VecDeque<Rc<[f64]>>,
    peaks: VecDeque<Rc<PeakBlock>>,
    skipped: usize,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SampleDelta {
    seq: Option<u64>,
    clear_seq: Option<u64>,
    ui_revision: Option<u64>,
    #[serde(default)]
    reset: bool,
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

impl ScopeSampleBuffer {
    pub fn reset(&mut self) {
        *self = Self {
            epoch: self.epoch.wrapping_add(1),
            ..Default::default()
        };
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
        let mut buf = Self {
            channels,
            channel_defs,
            axis_groups,
            epoch: 1,
            rows: VecDeque::with_capacity(row_count.min(MAX_CLIENT_SCOPE_ROWS)),
            peaks: VecDeque::with_capacity(row_count.min(MAX_CLIENT_SCOPE_ROWS) / BLOCK),
            ..Default::default()
        };
        if width < 2 {
            return buf;
        }
        for chunk in flat_rows.chunks_exact(width) {
            if !chunk[0].is_finite() {
                continue;
            }
            if let Some(prev) = buf.rows.back()
                && chunk[0] < prev[0]
            {
                continue;
            }
            if buf.rows.len() >= MAX_CLIENT_SCOPE_ROWS {
                buf.rows.pop_front();
                buf.skipped += 1;
                if buf.skipped == BLOCK {
                    buf.peaks.pop_front();
                    buf.skipped = 0;
                }
            }
            buf.rows.push_back(Rc::from(chunk));
            if (buf.rows.len() + buf.skipped).is_multiple_of(BLOCK) {
                buf.peaks.push_back(Rc::new(PeakBlock::build(&buf)));
            }
        }
        buf.seq = buf.rows.len() as u64;
        buf
    }

    pub fn ingest_delta(&mut self, delta: &Value) -> bool {
        let Ok(delta) = <SampleDelta as serde::Deserialize>::deserialize(delta) else {
            return false;
        };
        let changes = self.apply_delta(delta);
        changes.rows || changes.metadata
    }

    pub(crate) fn apply_delta(&mut self, delta: SampleDelta) -> SampleChanges {
        let mut changes = SampleChanges::default();
        let clear = delta.clear_seq.unwrap_or(self.clear_seq);
        let mut reset =
            delta.reset || clear != self.clear_seq || delta.seq.is_some_and(|n| n < self.seq);
        if let Some(names) = delta.channels
            && names != self.channels
        {
            reset |= !names.starts_with(&self.channels);
            self.channels = names;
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
        let mut push_slice = |slice: &[f64]| {
            if !slice.first().is_some_and(|time| time.is_finite()) {
                return;
            }
            if let Some(prev) = self.rows.back()
                && prev[0] > slice[0]
            {
                if prev[0] - slice[0] < 0.5 {
                    return;
                }
                self.clear_samples();
                self.epoch = self.epoch.wrapping_add(1);
                changes.metadata = true;
            }
            let row: Rc<[f64]> = if slice.len() == width {
                Rc::from(slice)
            } else {
                let mut padded = vec![f64::NAN; width];
                let copy_len = slice.len().min(width);
                padded[..copy_len].copy_from_slice(&slice[..copy_len]);
                padded.into()
            };
            if self.rows.len() >= MAX_CLIENT_SCOPE_ROWS {
                self.rows.pop_front();
                self.skipped += 1;
                if self.skipped == BLOCK {
                    self.peaks.pop_front();
                    self.skipped = 0;
                }
            }
            self.rows.push_back(row);
            let end = self.rows.len();
            if (end + self.skipped).is_multiple_of(BLOCK) {
                self.peaks.push_back(Rc::new(PeakBlock::build(self)));
            }
            changes.rows = true;
        };
        if !delta.rows.is_empty() {
            for row in &delta.rows {
                push_slice(row);
            }
        } else if let Some(b64) = delta.rows_b64.as_deref()
            && !b64.is_empty()
            && let Ok(flat) = rt_shared::f64_b64::decode_f64s(b64)
        {
            let stride = delta.row_stride.unwrap_or(width);
            if stride >= 2 && flat.len().is_multiple_of(stride) {
                for chunk in flat.chunks_exact(stride) {
                    push_slice(chunk);
                }
            }
        }
        self.seq = delta.seq.unwrap_or(self.seq);
        changes
    }

    pub fn latest_value(&self, id: &str) -> Option<f64> {
        let col = self.channels.iter().position(|name| name == id)? + 1;
        self.rows
            .back()?
            .get(col)
            .copied()
            .filter(|value| value.is_finite())
    }

    fn clear_samples(&mut self) {
        self.rows.clear();
        self.peaks.clear();
        self.skipped = 0;
    }

    pub(crate) fn sparkline(&self, id: &str, width: usize, view: PositionView) -> Vec<[f64; 2]> {
        let Some(col) = self.channels.iter().position(|k| k == id) else {
            return Vec::new();
        };
        self.overview(
            DisplayColumn::new(col + 1, id, &view),
            0,
            self.rows.len(),
            width,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adding_a_channel_keeps_existing_history_without_inventing_values() {
        let mut buf = ScopeSampleBuffer::default();
        assert!(buf.ingest_delta(&json!({"channels":["a"],"seq":1,"rows":[[1,2]]})));
        assert!(buf.ingest_delta(&json!({"channels":["a","b"],"seq":2,"rows":[[2,3,4]]})));
        assert_eq!(buf.rows.len(), 2);
        assert_eq!(buf.latest_value("b"), Some(4.0));
        let samples = buf.sparkline("b", 20, PositionView::default());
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
        let rows: Vec<_> = (0..BLOCK).map(|i| [i as f64, i as f64 - 63.5]).collect();
        buf.ingest_delta(&json!({"seq":1,"channels":["motor_position_rad"],"rows":rows}));
        let pts = buf.sparkline("motor_position_rad", 1, view);
        let wrapped = rows.iter().map(|row| row[1].rem_euclid(TAU));
        assert!(
            pts.iter()
                .any(|p| p[1] == wrapped.clone().fold(f64::INFINITY, f64::min))
        );
        assert!(
            pts.iter()
                .any(|p| p[1] == wrapped.clone().fold(f64::NEG_INFINITY, f64::max))
        );
        assert_eq!(buf.rows[0][1], -63.5);
    }

    #[test]
    fn overview_keeps_history_peaks_and_both_endpoints_after_rollover() {
        let mut buf = ScopeSampleBuffer::default();
        buf.channels.push("x".into());
        let n = MAX_CLIENT_SCOPE_ROWS + BLOCK + 9;
        let mut delta: SampleDelta = serde_json::from_value(json!({})).unwrap();
        delta.rows = (0..n)
            .map(|i| {
                vec![
                    i as f64,
                    match i {
                        135 => 900.,
                        703 => 14.,
                        910 => -8.,
                        _ => 1.,
                    },
                ]
            })
            .collect();
        buf.apply_delta(delta);
        let points = buf.sparkline("x", 100, PositionView::default());
        assert_eq!(points.first(), Some(&[137., 1.]));
        assert_eq!(points.last(), Some(&[(n - 1) as f64, 1.]));
        assert!(points.contains(&[703., 14.]) && points.contains(&[910., -8.]));
        assert!(points.iter().all(|point| point[1] != 900.));
        assert!(points.len() <= 400);
        assert!(points.windows(2).all(|pair| pair[0][0] <= pair[1][0]));
        buf.ingest_delta(&json!({"reset":true,"rows":[[0,3]]}));
        assert_eq!(buf.sparkline("x", 100, PositionView::default()), [[0., 3.]]);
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
        assert!(Rc::ptr_eq(&frozen.rows[0], &buf.rows[0]));
        assert!(buf.ingest_delta(&json!({"seq":1,"reset":true,"uiRevision":1,"rows":[[0,1,2]]})));
        assert_eq!(buf.rows.len(), 1);
        assert_eq!(frozen.latest_value("a"), Some(9.));
        assert!(buf.ingest_delta(&json!({"seq":1,"clearSeq":1,"uiRevision":1,"rows":[]})));
        assert!(buf.rows.is_empty());
        assert!(buf.ingest_delta(
            &json!({"seq":1,"clearSeq":1,"uiRevision":2,"channelDefs":[{"id":"a"}],"rows":[]})
        ));
        assert_eq!(buf.channel_defs[0]["id"], "a");
    }
}
