use std::ops::Range;

#[derive(Clone, Debug)]
pub struct SampleRing {
    time: Vec<f64>,
    columns: Vec<Vec<f64>>,
    head: usize,
    len: usize,
    cap: usize,
}

impl SampleRing {
    pub fn new(cap: usize) -> Self {
        Self {
            time: Vec::new(),
            columns: Vec::new(),
            head: 0,
            len: 0,
            cap: cap.max(1),
        }
    }

    pub fn set_capacity(&mut self, cap: usize) {
        let cap = cap.max(1);
        if cap == self.cap {
            return;
        }
        if self.len > cap {
            let drop_n = self.len - cap;
            self.head = (self.head + drop_n) % self.time.len().max(1);
            self.len = cap;
        }
        self.cap = cap;
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn clear(&mut self) {
        self.time.clear();
        for col in &mut self.columns {
            col.clear();
        }
        self.head = 0;
        self.len = 0;
    }

    pub fn ensure_channels(&mut self, count: usize) {
        if count <= self.columns.len() {
            return;
        }
        let backing = self.time.len();
        self.columns.reserve(count - self.columns.len());
        while self.columns.len() < count {
            self.columns.push(vec![f64::NAN; backing]);
        }
    }

    #[inline]
    fn slot(&self, idx: usize) -> usize {
        let backing = self.time.len();
        let pos = self.head + idx;
        if pos >= backing { pos - backing } else { pos }
    }

    #[inline]
    pub fn time_at(&self, idx: usize) -> f64 {
        self.time[self.slot(idx)]
    }

    #[inline]
    pub fn front_time(&self) -> Option<f64> {
        (self.len > 0).then(|| self.time[self.head])
    }

    #[inline]
    pub fn back_time(&self) -> Option<f64> {
        (self.len > 0).then(|| self.time[self.slot(self.len - 1)])
    }

    #[inline]
    pub fn value_at(&self, idx: usize, col: usize) -> Option<f64> {
        self.columns.get(col).map(|c| c[self.slot(idx)])
    }

    pub fn push(
        &mut self,
        t_s: f64,
        channel_count: usize,
        columns_1based: &[usize],
        values: impl IntoIterator<Item = f64>,
    ) {
        self.ensure_channels(channel_count);
        let slot = if self.len < self.cap {
            if self.time.len() < self.cap && self.head == 0 {
                let s = self.time.len();
                self.time.push(t_s);
                for col in &mut self.columns {
                    col.push(f64::NAN);
                }
                self.len += 1;
                s
            } else {
                let s = self.slot(self.len);
                self.time[s] = t_s;
                for col in &mut self.columns {
                    col[s] = f64::NAN;
                }
                self.len += 1;
                s
            }
        } else {
            let s = self.head;
            self.time[s] = t_s;
            for col in &mut self.columns {
                col[s] = f64::NAN;
            }
            self.head += 1;
            if self.head == self.time.len() {
                self.head = 0;
            }
            s
        };
        for (&col_1, val) in columns_1based.iter().zip(values) {
            if let Some(col_idx) = col_1.checked_sub(1)
                && let Some(column) = self.columns.get_mut(col_idx)
            {
                column[slot] = val;
            }
        }
    }

    pub fn partition_point_time(&self, mut pred: impl FnMut(f64) -> bool) -> usize {
        let mut lo = 0usize;
        let mut hi = self.len;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if pred(self.time_at(mid)) {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo
    }

    pub fn col_slices(&self, col: usize, range: Range<usize>) -> [(&[f64], &[f64]); 2] {
        let start = range.start.min(self.len);
        let end = range.end.min(self.len);
        let Some(column) = self.columns.get(col) else {
            return [(&[], &[]), (&[], &[])];
        };
        if start >= end {
            return [(&[], &[]), (&[], &[])];
        }
        let backing = self.time.len();
        let count = end - start;
        let phys_start = self.slot(start);
        let first_len = count.min(backing - phys_start);
        let second_len = count - first_len;
        let first = (
            &self.time[phys_start..phys_start + first_len],
            &column[phys_start..phys_start + first_len],
        );
        let second = if second_len > 0 {
            (&self.time[..second_len], &column[..second_len])
        } else {
            (&[][..], &[][..])
        };
        [first, second]
    }

    pub fn iter_col_finite(
        &self,
        col: usize,
        range: Range<usize>,
    ) -> impl Iterator<Item = [f64; 2]> + '_ {
        let [s0, s1] = self.col_slices(col, range);
        s0.0.iter()
            .copied()
            .zip(s0.1.iter().copied())
            .chain(s1.0.iter().copied().zip(s1.1.iter().copied()))
            .filter_map(|(t, y)| y.is_finite().then_some([t, y]))
    }

    pub fn iter_col_finite_rev(
        &self,
        col: usize,
        range: Range<usize>,
    ) -> impl Iterator<Item = (f64, f64)> + '_ {
        let [s0, s1] = self.col_slices(col, range);
        s1.0.iter()
            .copied()
            .zip(s1.1.iter().copied())
            .rev()
            .chain(s0.0.iter().copied().zip(s0.1.iter().copied()).rev())
            .filter(|(_, y)| y.is_finite())
    }

    pub fn latest_in_column(&self, col: usize) -> Option<f64> {
        let column = self.columns.get(col)?;
        let n = self.len.min(8);
        for offset in 0..n {
            let v = column[self.slot(self.len - 1 - offset)];
            if v.is_finite() {
                return Some(v);
            }
        }
        None
    }

    pub fn interpolate_at_x(&self, col: usize, range: Range<usize>, x: f64) -> Option<f64> {
        if !x.is_finite() || col >= self.columns.len() {
            return None;
        }
        let start = range.start.min(self.len);
        let end = range.end.min(self.len);
        if start >= end {
            return None;
        }
        let column = &self.columns[col];
        let mut idx = start + self.partition_point_in(start..end, |t| t < x);
        if idx >= end {
            idx = end - 1;
        }
        let mut left = None;
        for i in (start..=idx).rev() {
            let s = self.slot(i);
            let y = column[s];
            if y.is_finite() {
                let t = self.time[s];
                if t <= x || left.is_none() {
                    left = Some((t, y));
                    if t <= x {
                        break;
                    }
                }
            }
        }
        let mut right = None;
        for i in idx..end {
            let s = self.slot(i);
            let y = column[s];
            if y.is_finite() {
                let t = self.time[s];
                if t >= x {
                    right = Some((t, y));
                    break;
                }
            }
        }
        match (left, right) {
            (Some((t0, y0)), Some((t1, y1))) => {
                if x <= t0 {
                    Some(y0)
                } else if x >= t1 || (t1 - t0).abs() < 1e-12 {
                    Some(y1)
                } else {
                    let frac = ((x - t0) / (t1 - t0)).clamp(0.0, 1.0);
                    Some(y0 + frac * (y1 - y0))
                }
            }
            (Some((_, y)), None) | (None, Some((_, y))) => Some(y),
            (None, None) => None,
        }
    }

    fn partition_point_in(&self, range: Range<usize>, mut pred: impl FnMut(f64) -> bool) -> usize {
        let mut lo = 0usize;
        let mut hi = range.end - range.start;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if pred(self.time_at(range.start + mid)) {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo
    }

    pub fn extend_row_major(&self, range: Range<usize>, channel_count: usize, out: &mut Vec<f64>) {
        let start = range.start.min(self.len);
        let end = range.end.min(self.len);
        if start >= end {
            return;
        }
        let stride = 1 + channel_count;
        out.reserve((end - start) * stride);
        let avail_cols = self.columns.len().min(channel_count);
        for i in start..end {
            let s = self.slot(i);
            out.push(self.time[s]);
            for col in &self.columns[..avail_cols] {
                out.push(col[s]);
            }
            for _ in avail_cols..channel_count {
                out.push(f64::NAN);
            }
        }
    }

    pub fn row_vec(&self, idx: usize, channel_count: usize) -> Vec<f64> {
        let mut row = Vec::with_capacity(1 + channel_count);
        let s = self.slot(idx);
        row.push(self.time[s]);
        let avail_cols = self.columns.len().min(channel_count);
        for col in &self.columns[..avail_cols] {
            row.push(col[s]);
        }
        row.resize(1 + channel_count, f64::NAN);
        row
    }

    #[cfg(test)]
    pub fn push_raw_row(&mut self, row: &[f64]) {
        if row.is_empty() {
            return;
        }
        let n_cols = row.len() - 1;
        let cols: Vec<usize> = (1..=n_cols).collect();
        self.push(row[0], n_cols, &cols, row[1..].iter().copied());
    }

    #[cfg(test)]
    pub fn time_ptr(&self) -> *const f64 {
        self.time.as_ptr()
    }
}
