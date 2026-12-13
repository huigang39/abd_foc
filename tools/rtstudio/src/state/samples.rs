use super::*;

const MAX_CLIENT_SCOPE_ROWS: usize = 200_000;
const BLOCK: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Peaks {
    first: [f64; 2],
    low: [f64; 2],
    high: [f64; 2],
    last: [f64; 2],
}

impl Peaks {
    fn add(slot: &mut Option<Self>, point: [f64; 2]) {
        let peaks = slot.get_or_insert(Self {
            first: point,
            low: point,
            high: point,
            last: point,
        });
        if point[1] < peaks.low[1] {
            peaks.low = point;
        }
        if point[1] > peaks.high[1] {
            peaks.high = point;
        }
        peaks.last = point;
    }

    fn points(self) -> [[f64; 2]; 4] {
        if self.low[0] <= self.high[0] {
            [self.first, self.low, self.high, self.last]
        } else {
            [self.first, self.high, self.low, self.last]
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScopeSampleBuffer {
    pub channels: Vec<String>,
    pub channel_defs: Vec<Value>,
    pub default_visible: Vec<String>,
    pub axis_groups: Value,
    pub seq: u64,
    pub revision: Option<u64>,
    pub epoch: u64,
    pub clear_seq: u64,
    pub rows: VecDeque<Rc<[f64]>>,
    peaks: VecDeque<Rc<[Option<Peaks>]>>,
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
    #[serde(default, deserialize_with = "decode_rows")]
    rows: Vec<Vec<f64>>,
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

    pub fn ingest_delta(&mut self, delta: &Value) -> bool {
        let Ok(delta) = serde_json::from_value(delta.clone()) else {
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
        for mut row in delta.rows {
            if !row.first().is_some_and(|time| time.is_finite()) {
                continue;
            }
            if let Some(prev) = self.rows.back()
                && prev[0] > row[0]
            {
                if prev[0] - row[0] < 0.5 {
                    continue;
                }
                self.clear_samples();
                self.epoch = self.epoch.wrapping_add(1);
                changes.metadata = true;
            }
            row.resize(self.channels.len() + 1, f64::NAN);
            if self.rows.len() >= MAX_CLIENT_SCOPE_ROWS {
                self.rows.pop_front();
                self.skipped += 1;
                if self.skipped == BLOCK {
                    self.peaks.pop_front();
                    self.skipped = 0;
                }
            }
            self.rows.push_back(row.into());
            let end = self.rows.len();
            if (end + self.skipped).is_multiple_of(BLOCK) {
                let mut block = vec![None; self.channels.len()];
                for row in self.rows.range(end - BLOCK..end) {
                    for (slot, &y) in block.iter_mut().zip(&row[1..]) {
                        if y.is_finite() {
                            Peaks::add(slot, [row[0], y]);
                        }
                    }
                }
                self.peaks.push_back(block.into());
            }
            changes.rows = true;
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

    pub fn sparkline(&self, id: &str, width: usize) -> Vec<[f64; 2]> {
        let Some(col) = self.channels.iter().position(|k| k == id) else {
            return Vec::new();
        };
        self.overview(col + 1, 0, self.rows.len(), width)
    }

    pub fn overview(&self, col: usize, start: usize, end: usize, width: usize) -> Vec<[f64; 2]> {
        if start >= end || col == 0 || end > self.rows.len() {
            return Vec::new();
        }
        let width = width.clamp(1, 512);
        let t0 = self.rows[start][0];
        let dt = (self.rows[end - 1][0] - t0).max(1e-9);
        let mut bins = vec![None; width];
        let mut add = |point: [f64; 2]| {
            let x = ((point[0] - t0) / dt * width as f64) as usize;
            Peaks::add(&mut bins[x.min(width - 1)], point);
        };
        let mut idx = start;
        while idx < end {
            let offset = self.skipped + idx;
            if offset.is_multiple_of(BLOCK)
                && idx + BLOCK <= end
                && let Some(block) = self.peaks.get(offset / BLOCK)
            {
                if let Some(Some(peaks)) = block.get(col - 1) {
                    for point in peaks.points() {
                        add(point);
                    }
                }
                idx += BLOCK;
            } else {
                let row = &self.rows[idx];
                if let Some(&y) = row.get(col)
                    && y.is_finite()
                {
                    add([row[0], y]);
                }
                idx += 1;
            }
        }
        let mut out = Vec::with_capacity(width * 2 + 2);
        for peaks in bins.into_iter().flatten() {
            for point in peaks.points() {
                if out.last() != Some(&point) {
                    out.push(point);
                }
            }
        }
        out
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
        let samples = buf.sparkline("b", 20);
        assert_eq!(samples, [[2.0, 4.0]]);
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
        let points = buf.sparkline("x", 100);
        assert_eq!(points.first(), Some(&[137., 1.]));
        assert_eq!(points.last(), Some(&[(n - 1) as f64, 1.]));
        assert!(points.contains(&[703., 14.]) && points.contains(&[910., -8.]));
        assert!(points.iter().all(|point| point[1] != 900.));
        assert!(points.len() <= 400);
        assert!(points.windows(2).all(|pair| pair[0][0] <= pair[1][0]));
        buf.ingest_delta(&json!({"reset":true,"rows":[[0,3]]}));
        assert_eq!(buf.sparkline("x", 100), [[0., 3.]]);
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
