use super::*;

const GROUP: usize = 16;
const EMPTY: u8 = u8::MAX;
const _: () = assert!(BLOCK <= EMPTY as usize && BLOCK.is_multiple_of(GROUP));

#[derive(Clone, Copy, Debug, PartialEq)]
struct Peaks {
    first: [f64; 2],
    low: [f64; 2],
    high: [f64; 2],
    last: [f64; 2],
    high_first: bool,
}

impl Peaks {
    fn add(slot: &mut Option<Self>, point: [f64; 2]) {
        let peaks = slot.get_or_insert(Self {
            first: point,
            low: point,
            high: point,
            last: point,
            high_first: false,
        });
        if point[1] < peaks.low[1] {
            peaks.low = point;
            peaks.high_first = true;
        }
        if point[1] > peaks.high[1] {
            peaks.high = point;
            peaks.high_first = false;
        }
        peaks.last = point;
    }

    fn points(self) -> [[f64; 2]; 4] {
        if self.high_first {
            [self.first, self.high, self.low, self.last]
        } else {
            [self.first, self.low, self.high, self.last]
        }
    }
}

#[derive(Debug, PartialEq)]
struct ColumnPeaks {
    whole: Option<Peaks>,
    groups: [[u8; 4]; BLOCK / GROUP],
}

impl ColumnPeaks {
    fn build(rows: &[&[f64]; BLOCK], col: DisplayColumn) -> Self {
        let mut whole = None;
        let mut groups = [[EMPTY; 4]; BLOCK / GROUP];
        for (g, offsets) in groups.iter_mut().enumerate() {
            let mut low = f64::INFINITY;
            let mut high = f64::NEG_INFINITY;
            for (offset, &row) in rows[g * GROUP..(g + 1) * GROUP].iter().enumerate() {
                let i = g * GROUP + offset;
                let Some(y) = col.read(row).filter(|y| y.is_finite()) else {
                    continue;
                };
                Peaks::add(&mut whole, [row[0], y]);
                let index = i as u8;
                if offsets[0] == EMPTY {
                    offsets[0] = index;
                }
                if y < low {
                    low = y;
                    offsets[1] = index;
                }
                if y > high {
                    high = y;
                    offsets[2] = index;
                }
                offsets[3] = index;
            }
            if offsets[1] > offsets[2] {
                offsets.swap(1, 2);
            }
        }
        Self { whole, groups }
    }
}

#[derive(Debug, PartialEq)]
pub(super) struct PeakBlock {
    raw: Box<[ColumnPeaks]>,
    wrapped: Box<[(usize, ColumnPeaks)]>,
}

impl PeakBlock {
    pub(super) fn build(buf: &ScopeSampleBuffer) -> Self {
        let start = buf.rows.len() - BLOCK;
        let rows = std::array::from_fn(|i| buf.rows[start + i].as_ref());
        let mut raw = Vec::with_capacity(buf.channels.len());
        let mut wrapped = Vec::new();
        for (i, id) in buf.channels.iter().enumerate() {
            let index = i + 1;
            raw.push(ColumnPeaks::build(
                &rows,
                DisplayColumn {
                    index,
                    single: false,
                },
            ));
            if PositionView::axis(id).is_some() {
                wrapped.push((
                    index,
                    ColumnPeaks::build(
                        &rows,
                        DisplayColumn {
                            index,
                            single: true,
                        },
                    ),
                ));
            }
        }
        Self {
            raw: raw.into(),
            wrapped: wrapped.into(),
        }
    }

    fn column(&self, col: DisplayColumn) -> Option<&ColumnPeaks> {
        if col.single {
            self.wrapped
                .iter()
                .find(|(index, _)| *index == col.index)
                .map(|(_, values)| values)
        } else {
            self.raw.get(col.index - 1)
        }
    }

    pub(super) fn bounds(&self, col: DisplayColumn) -> Option<(f64, f64)> {
        let peaks = self.column(col)?.whole.as_ref()?;
        Some((peaks.low[1], peaks.high[1]))
    }
}

#[derive(Clone, Copy)]
struct Grid {
    start: f64,
    scale: f64,
    width: usize,
}

impl Grid {
    fn new(start: f64, span: f64, width: usize) -> Self {
        Self {
            start,
            scale: width as f64 / span.max(1e-9),
            width,
        }
    }

    fn bin(self, time: f64) -> usize {
        (((time - self.start) * self.scale) as usize).min(self.width - 1)
    }
}

impl ScopeSampleBuffer {
    fn visit_envelope(
        &self,
        col: DisplayColumn,
        range: std::ops::Range<usize>,
        grid: Grid,
        mut emit: impl FnMut(usize, [f64; 2]),
    ) {
        let read = |i: usize| {
            let row = &self.rows[i];
            col.read(row).filter(|y| y.is_finite()).map(|y| [row[0], y])
        };
        let mut i = range.start;
        while i < range.end {
            let offset = self.skipped + i;
            if !offset.is_multiple_of(BLOCK) || i + BLOCK > range.end || self.peaks.is_empty() {
                let next = (i + BLOCK - offset % BLOCK).min(range.end);
                for point in (i..next).filter_map(read) {
                    emit(grid.bin(point[0]), point);
                }
                i = next;
                continue;
            }
            let start = i;
            i += BLOCK;
            let Some(column) = self.peaks[offset / BLOCK].column(col) else {
                continue;
            };
            let Some(whole) = column.whole else {
                continue;
            };
            let bin = grid.bin(whole.first[0]);
            if bin == grid.bin(whole.last[0]) {
                for point in whole.points() {
                    emit(bin, point);
                }
                continue;
            }
            for &[first, a, b, last] in &column.groups {
                if first == EMPTY {
                    continue;
                }
                let left = start + first as usize;
                let right = start + last as usize;
                let bin = grid.bin(self.rows[left][0]);
                if bin == grid.bin(self.rows[right][0]) {
                    let mut prev = EMPTY;
                    for idx in [first, a, b, last] {
                        if idx != prev
                            && let Some(point) = read(start + idx as usize)
                        {
                            emit(bin, point);
                        }
                        prev = idx;
                    }
                } else {
                    for point in (left..=right).filter_map(read) {
                        emit(grid.bin(point[0]), point);
                    }
                }
            }
        }
    }

    pub(crate) fn envelope(
        &self,
        col: DisplayColumn,
        range: std::ops::Range<usize>,
        start: f64,
        span: f64,
        width: usize,
    ) -> Vec<[f64; 2]> {
        if range.is_empty() || col.index == 0 || range.end > self.rows.len() || width == 0 {
            return Vec::new();
        }
        let grid = Grid::new(start, span, width);
        let mut out = Vec::with_capacity((width * 4).min(range.len()));
        let mut current = None;
        let mut bin = 0;
        let flush = |out: &mut Vec<_>, current: Option<Peaks>| {
            if let Some(peaks) = current {
                for point in peaks.points() {
                    if out.last() != Some(&point) {
                        out.push(point);
                    }
                }
            }
        };
        self.visit_envelope(col, range, grid, |next, point| {
            if next != bin {
                flush(&mut out, current.take());
                bin = next;
            }
            Peaks::add(&mut current, point);
        });
        flush(&mut out, current);
        out
    }

    pub(crate) fn overview(
        &self,
        col: DisplayColumn,
        start: usize,
        end: usize,
        width: usize,
    ) -> Vec<[f64; 2]> {
        if start >= end || end > self.rows.len() {
            return Vec::new();
        }
        let t0 = self.rows[start][0];
        self.envelope(
            col,
            start..end,
            t0,
            self.rows[end - 1][0] - t0,
            width.clamp(1, 512),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn append(buf: &mut ScopeSampleBuffer, rows: Vec<Vec<f64>>) {
        let mut batch: SampleDelta = serde_json::from_value(json!({})).unwrap();
        batch.rows = rows;
        buf.apply_delta(batch);
    }

    #[test]
    fn bins_preserve_local_peaks_and_order_even_for_equal_timestamps() {
        let mut buf = ScopeSampleBuffer::default();
        buf.channels.push("x".into());
        append(
            &mut buf,
            (0..BLOCK)
                .map(|i| {
                    let y = match i {
                        2 => 8.,
                        3 => -7.,
                        62 => 4.,
                        73 => -3.,
                        114 => -9.,
                        115 => 11.,
                        _ => 0.,
                    };
                    vec![(i / 2) as f64, y]
                })
                .collect(),
        );
        let pts = buf.sparkline("x", 4, PositionView::default());
        assert!(pts.windows(2).any(|w| w == [[1., 8.], [1., -7.]]));
        assert!(pts.contains(&[31., 4.]) && pts.contains(&[36., -3.]));
        assert!(pts.contains(&[57., -9.]) && pts.contains(&[57., 11.]));
        let pts = buf.sparkline("x", 1, PositionView::default());
        assert_eq!(pts, [[0., 0.], [57., -9.], [57., 11.], [63., 0.]]);
    }

    #[test]
    fn indexed_envelopes_match_raw_scans_after_rollover_with_missing_samples_and_wraps() {
        let mut buf = ScopeSampleBuffer::default();
        let id = "motor_position_rad";
        buf.channels.push(id.into());
        let n = MAX_CLIENT_SCOPE_ROWS + BLOCK + 23;
        append(
            &mut buf,
            (0..n)
                .map(|i| {
                    let y = if i % 97 < 5 || (i / BLOCK).is_multiple_of(17) {
                        f64::NAN
                    } else {
                        (i as f64 * 0.371).sin() * 13.5
                    };
                    vec![(i / 3 + i / 17) as f64, y]
                })
                .collect(),
        );
        let mut raw = buf.clone();
        raw.peaks.clear();
        for single in [false, true] {
            let col = DisplayColumn { index: 1, single };
            for width in [1, 121, 1531] {
                let sample = |source: &ScopeSampleBuffer| {
                    source.envelope(col, 9..MAX_CLIENT_SCOPE_ROWS - 44, 10., 85000., width)
                };
                assert_eq!(sample(&buf), sample(&raw));
            }
        }
    }

    #[test]
    fn aligned_time_grid_reduces_128_samples_to_four_candidates_per_column() {
        let mut buf = ScopeSampleBuffer::default();
        buf.channels.push("output_position_rad".into());
        let n = BLOCK * 1024;
        append(
            &mut buf,
            (0..n).map(|i| vec![i as f64, i as f64 - 2.]).collect(),
        );
        let grid = Grid::new(0., n as f64, 1024);
        for single in [false, true] {
            let col = DisplayColumn { index: 1, single };
            let mut count = 0;
            buf.visit_envelope(col, 0..n, grid, |_, _| count += 1);
            assert_eq!(count, 4096);
        }
    }
}
