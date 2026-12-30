use rt_shared::sample_pyramid::{ColumnStats, PyramidRing};
use std::ops::Range;

#[derive(Clone, Debug)]
pub struct SampleRing {
    inner: PyramidRing,
}

impl SampleRing {
    pub fn new(cap: usize) -> Self {
        Self {
            inner: PyramidRing::new(cap.max(1), true),
        }
    }

    pub fn set_capacity(&mut self, cap: usize) {
        self.inner.set_capacity(cap.max(1));
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.inner.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    pub fn clear(&mut self) {
        self.inner.clear();
    }

    pub fn ensure_channels(&mut self, count: usize) {
        self.inner.ensure_channels(count);
    }

    #[inline]
    pub fn time_at(&self, idx: usize) -> f64 {
        self.inner.time_at(idx)
    }

    #[inline]
    pub fn front_time(&self) -> Option<f64> {
        self.inner.front_time()
    }

    #[inline]
    pub fn session_start_time(&self) -> Option<f64> {
        self.inner.session_start_time()
    }

    #[inline]
    pub fn back_time(&self) -> Option<f64> {
        self.inner.back_time()
    }

    #[inline]
    pub fn value_at(&self, idx: usize, col: usize) -> Option<f64> {
        self.inner.value_at(idx, col)
    }

    pub fn push(
        &mut self,
        t_s: f64,
        channel_count: usize,
        columns_1based: &[usize],
        values: impl IntoIterator<Item = f64>,
    ) {
        self.inner
            .push_sparse(t_s, channel_count, columns_1based, values);
    }

    pub fn push_flat_mapped(
        &mut self,
        flat_rows: &[f64],
        stride: usize,
        channel_count: usize,
        columns_1based: &[usize],
        monotonic_only: bool,
    ) -> usize {
        self.inner.push_flat_mapped(
            flat_rows,
            stride,
            channel_count,
            columns_1based,
            monotonic_only,
        )
    }

    pub fn partition_point_time(&self, pred: impl FnMut(f64) -> bool) -> usize {
        self.inner.partition_point_time(pred)
    }

    pub fn latest_in_column(&self, col: usize) -> Option<f64> {
        self.inner.latest_in_column(col).or_else(|| {
            self.inner
                .column_stats(col, 0..self.inner.len(), false)
                .latest
        })
    }

    pub fn interpolate_at_x(&self, col: usize, range: Range<usize>, x: f64) -> Option<f64> {
        self.inner.interpolate_at_x(col, range, x)
    }

    #[inline]
    pub fn column_stats(&self, col: usize, range: Range<usize>) -> ColumnStats {
        self.inner.column_stats(col, range, false)
    }

    #[inline]
    pub fn column_bounds(&self, col: usize, range: Range<usize>) -> Option<(f64, f64)> {
        self.inner.column_bounds(col, range, false, 1.0)
    }

    pub fn envelope(
        &self,
        col: usize,
        range: Range<usize>,
        t_start: f64,
        t_span: f64,
        width: usize,
    ) -> Vec<[f64; 2]> {
        self.inner
            .envelope(col, false, 1.0, range, t_start, t_span, width)
    }

    pub fn session_envelope(
        &self,
        col: usize,
        t_start: f64,
        t_span: f64,
        width: usize,
    ) -> Vec<[f64; 2]> {
        self.inner
            .session_envelope(col, false, 1.0, t_start, t_span, width)
    }

    pub fn fill_display_slice(&self, col: usize, start: usize, fallback: f64, out: &mut [f64]) {
        self.inner
            .fill_display_slice(col, false, 1.0, start, fallback, out);
    }

    pub fn extend_row_major(&self, range: Range<usize>, channel_count: usize, out: &mut Vec<f64>) {
        self.inner.extend_row_major(range, channel_count, out);
    }

    pub fn row_vec(&self, idx: usize, channel_count: usize) -> Vec<f64> {
        self.inner.row_vec(idx, channel_count)
    }

    pub fn write_csv(&self, channels: &[String], out_path: &std::path::Path) -> Result<(), String> {
        self.inner.write_csv(channels, out_path)
    }

    #[cfg(test)]
    pub fn push_raw_row(&mut self, row: &[f64]) {
        self.inner.push_dense_row(row);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_capacity_after_wraparound_preserves_order_on_grow_and_shrink() {
        let mut ring = SampleRing::new(4);
        for i in 1..=6 {
            ring.push_raw_row(&[i as f64, i as f64 * 10.0]);
        }
        assert_eq!(ring.len(), 4);
        assert_eq!(ring.front_time(), Some(3.0));
        assert_eq!(ring.back_time(), Some(6.0));

        ring.set_capacity(6);
        ring.push_raw_row(&[7.0, 70.0]);
        ring.push_raw_row(&[8.0, 80.0]);
        assert_eq!(ring.len(), 6);
        let times_grow: Vec<f64> = (0..ring.len()).map(|i| ring.time_at(i)).collect();
        let vals_grow: Vec<f64> = (0..ring.len())
            .map(|i| ring.value_at(i, 0).unwrap())
            .collect();
        assert_eq!(times_grow, vec![3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
        assert_eq!(vals_grow, vec![30.0, 40.0, 50.0, 60.0, 70.0, 80.0]);

        ring.push_raw_row(&[9.0, 90.0]);
        ring.set_capacity(3);
        assert_eq!(ring.len(), 3);
        ring.push_raw_row(&[10.0, 100.0]);
        let times_shrink: Vec<f64> = (0..ring.len()).map(|i| ring.time_at(i)).collect();
        let vals_shrink: Vec<f64> = (0..ring.len())
            .map(|i| ring.value_at(i, 0).unwrap())
            .collect();
        assert_eq!(times_shrink, vec![8.0, 9.0, 10.0]);
        assert_eq!(vals_shrink, vec![80.0, 90.0, 100.0]);
    }
}
