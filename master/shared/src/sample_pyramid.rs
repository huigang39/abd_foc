use std::collections::VecDeque;
use std::ops::Range;
use std::sync::Arc;

pub const L1_ROWS: usize = 64;
pub const CHUNK_ROWS: usize = 2048;
const L1_PER_CHUNK: usize = CHUNK_ROWS / L1_ROWS;
const ARCHIVE_CAP_NODES: usize = 8192;

#[inline]
pub fn wrap_single_turn_rad(rad: f64) -> f64 {
    if rad.is_finite() {
        rad.rem_euclid(std::f64::consts::TAU)
    } else {
        rad
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PeakNode {
    pub first: [f64; 2],
    pub low: [f64; 2],
    pub high: [f64; 2],
    pub last: [f64; 2],
    pub high_first: bool,
}

impl PeakNode {
    #[inline]
    pub fn add_point(slot: &mut Option<Self>, point: [f64; 2]) {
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

    #[inline]
    pub fn merge_node(slot: &mut Option<Self>, other: Self) {
        for pt in other.ordered_points() {
            Self::add_point(slot, pt);
        }
    }

    #[inline]
    pub fn ordered_points(self) -> [[f64; 2]; 4] {
        if self.high_first {
            [self.first, self.high, self.low, self.last]
        } else {
            [self.first, self.low, self.high, self.last]
        }
    }

    #[inline]
    pub fn scaled(mut self, scale: f64) -> Self {
        if scale != 1.0 {
            self.first[1] *= scale;
            self.low[1] *= scale;
            self.high[1] *= scale;
            self.last[1] *= scale;
            if scale < 0.0 {
                std::mem::swap(&mut self.low, &mut self.high);
                self.high_first = !self.high_first;
            }
        }
        self
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ColumnStats {
    pub count: usize,
    pub min: f64,
    pub max: f64,
    pub sum: f64,
    pub sum_sq: f64,
    pub latest: Option<f64>,
}

impl ColumnStats {
    pub fn empty() -> Self {
        Self {
            count: 0,
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
            sum: 0.0,
            sum_sq: 0.0,
            latest: None,
        }
    }

    #[inline]
    pub fn push_value(&mut self, y: f64) {
        if y.is_finite() {
            self.count += 1;
            if y < self.min {
                self.min = y;
            }
            if y > self.max {
                self.max = y;
            }
            self.sum += y;
            self.sum_sq += y * y;
            self.latest = Some(y);
        }
    }

    #[inline]
    fn merge_summary(&mut self, s: &BlockSummary) {
        if let Some(peaks) = s.peaks {
            self.count += s.count as usize;
            if peaks.low[1] < self.min {
                self.min = peaks.low[1];
            }
            if peaks.high[1] > self.max {
                self.max = peaks.high[1];
            }
            self.sum += s.sum;
            self.sum_sq += s.sum_sq;
            self.latest = Some(peaks.last[1]);
        }
    }

    #[inline]
    pub fn mean(&self) -> Option<f64> {
        (self.count > 0).then(|| self.sum / self.count as f64)
    }

    #[inline]
    pub fn rms(&self) -> Option<f64> {
        (self.count > 0).then(|| (self.sum_sq / self.count as f64).max(0.0).sqrt())
    }

    #[inline]
    pub fn peak_to_peak(&self) -> Option<f64> {
        (self.count > 0).then(|| self.max - self.min)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BlockSummary {
    pub peaks: Option<PeakNode>,
    pub count: u32,
    pub sum: f64,
    pub sum_sq: f64,
}

impl BlockSummary {
    fn from_slice(times: &[f64], values: &[f64], wrap_tau: bool) -> Self {
        let mut peaks = None;
        let mut count = 0u32;
        let mut sum = 0.0_f64;
        let mut sum_sq = 0.0_f64;
        for (&t, &raw) in times.iter().zip(values.iter()) {
            let y = if wrap_tau {
                wrap_single_turn_rad(raw)
            } else {
                raw
            };
            if t.is_finite() && y.is_finite() {
                PeakNode::add_point(&mut peaks, [t, y]);
                count += 1;
                sum += y;
                sum_sq += y * y;
            }
        }
        Self {
            peaks,
            count,
            sum,
            sum_sq,
        }
    }

    fn merge(&mut self, child: &Self) {
        if let Some(node) = child.peaks {
            PeakNode::merge_node(&mut self.peaks, node);
            self.count += child.count;
            self.sum += child.sum;
            self.sum_sq += child.sum_sq;
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ColumnPyramid {
    pub whole: BlockSummary,
    pub l1: Vec<BlockSummary>,
}

impl ColumnPyramid {
    fn with_l1_cap() -> Self {
        Self {
            whole: BlockSummary::default(),
            l1: Vec::with_capacity(L1_PER_CHUNK),
        }
    }

    fn push_l1(&mut self, block: BlockSummary) {
        self.whole.merge(&block);
        self.l1.push(block);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PyramidChunk {
    pub times: Vec<f64>,
    pub cols: Vec<Vec<f64>>,
    pub raw_pyramids: Vec<ColumnPyramid>,
    pub wrapped_mask: Vec<bool>,
    pub wrapped_pyramids: Vec<Option<ColumnPyramid>>,
}

impl PyramidChunk {
    fn new(channel_count: usize, wrapped_mask: &[bool]) -> Self {
        let mut cols = Vec::with_capacity(channel_count);
        let mut raw_pyramids = Vec::with_capacity(channel_count);
        let mut wrapped_pyramids = Vec::with_capacity(channel_count);
        for c in 0..channel_count {
            cols.push(Vec::with_capacity(CHUNK_ROWS));
            raw_pyramids.push(ColumnPyramid::with_l1_cap());
            let wrap = wrapped_mask.get(c).copied().unwrap_or(false);
            wrapped_pyramids.push(wrap.then(ColumnPyramid::with_l1_cap));
        }
        Self {
            times: Vec::with_capacity(CHUNK_ROWS),
            cols,
            raw_pyramids,
            wrapped_mask: wrapped_mask.to_vec(),
            wrapped_pyramids,
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.times.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.times.is_empty()
    }

    fn ensure_channels(&mut self, channel_count: usize, wrapped_mask: &[bool]) {
        let rows = self.times.len();
        let sealed_l1 = rows / L1_ROWS;
        while self.cols.len() < channel_count {
            let c = self.cols.len();
            self.cols.push(vec![f64::NAN; rows]);
            let mut pyr = ColumnPyramid::with_l1_cap();
            for _ in 0..sealed_l1 {
                pyr.push_l1(BlockSummary::default());
            }
            self.raw_pyramids.push(pyr);
            let wrap = wrapped_mask.get(c).copied().unwrap_or(false);
            self.wrapped_mask.push(wrap);
            let wpyr = wrap.then(|| {
                let mut wp = ColumnPyramid::with_l1_cap();
                for _ in 0..sealed_l1 {
                    wp.push_l1(BlockSummary::default());
                }
                wp
            });
            self.wrapped_pyramids.push(wpyr);
        }
        for (c, &wrap) in wrapped_mask.iter().enumerate().take(self.cols.len()) {
            if wrap && self.wrapped_pyramids[c].is_none() {
                self.wrapped_mask[c] = true;
                let mut wp = ColumnPyramid::with_l1_cap();
                for b in 0..sealed_l1 {
                    let s = b * L1_ROWS;
                    let e = s + L1_ROWS;
                    wp.push_l1(BlockSummary::from_slice(
                        &self.times[s..e],
                        &self.cols[c][s..e],
                        true,
                    ));
                }
                self.wrapped_pyramids[c] = Some(wp);
            }
        }
    }

    fn seal_completed_l1_blocks(&mut self, prev_len: usize) {
        let prev_blocks = prev_len / L1_ROWS;
        let cur_blocks = self.times.len() / L1_ROWS;
        if cur_blocks <= prev_blocks {
            return;
        }
        for b in prev_blocks..cur_blocks {
            let s = b * L1_ROWS;
            let e = s + L1_ROWS;
            let t_slice = &self.times[s..e];
            for c in 0..self.cols.len() {
                let v_slice = &self.cols[c][s..e];
                self.raw_pyramids[c].push_l1(BlockSummary::from_slice(t_slice, v_slice, false));
                if let Some(wp) = &mut self.wrapped_pyramids[c] {
                    wp.push_l1(BlockSummary::from_slice(t_slice, v_slice, true));
                }
            }
        }
    }

    #[inline]
    fn pyramid(&self, col: usize, wrap_tau: bool) -> Option<&ColumnPyramid> {
        if wrap_tau {
            self.wrapped_pyramids.get(col)?.as_ref()
        } else {
            self.raw_pyramids.get(col)
        }
    }

    #[inline]
    fn read_val(&self, col: usize, row: usize, wrap_tau: bool, scale: f64) -> Option<f64> {
        let raw = *self.cols.get(col)?.get(row)?;
        if !raw.is_finite() {
            return None;
        }
        let v = if wrap_tau {
            wrap_single_turn_rad(raw)
        } else {
            raw
        };
        Some(if scale == 1.0 { v } else { v * scale })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ArchivePyramid {
    raw_nodes: Vec<Vec<Option<PeakNode>>>,
    wrapped_nodes: Vec<Option<Vec<Option<PeakNode>>>>,
    node_count: usize,
    merge_stride: usize,
    pending_count: usize,
    pending_raw: Vec<Option<PeakNode>>,
    pending_wrapped: Vec<Option<PeakNode>>,
    first_time: Option<f64>,
    last_time: Option<f64>,
}

impl ArchivePyramid {
    fn new() -> Self {
        Self {
            raw_nodes: Vec::new(),
            wrapped_nodes: Vec::new(),
            node_count: 0,
            merge_stride: 1,
            pending_count: 0,
            pending_raw: Vec::new(),
            pending_wrapped: Vec::new(),
            first_time: None,
            last_time: None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.node_count == 0 && self.pending_count == 0
    }

    pub fn first_time(&self) -> Option<f64> {
        self.first_time
    }

    fn ensure_channels(&mut self, count: usize, wrapped_mask: &[bool]) {
        while self.raw_nodes.len() < count {
            let c = self.raw_nodes.len();
            self.raw_nodes.push(vec![None; self.node_count]);
            let wrap = wrapped_mask.get(c).copied().unwrap_or(false);
            self.wrapped_nodes
                .push(wrap.then(|| vec![None; self.node_count]));
            self.pending_raw.push(None);
            self.pending_wrapped.push(None);
        }
        for (c, &wrap) in wrapped_mask.iter().enumerate().take(self.raw_nodes.len()) {
            if wrap && self.wrapped_nodes[c].is_none() {
                self.wrapped_nodes[c] = Some(vec![None; self.node_count]);
            }
        }
    }

    fn ingest_evicted_chunk(&mut self, chunk: &PyramidChunk) {
        if chunk.is_empty() {
            return;
        }
        self.ensure_channels(chunk.cols.len(), &chunk.wrapped_mask);
        if self.first_time.is_none() {
            self.first_time = chunk.times.first().copied();
        }
        self.last_time = chunk.times.last().copied();
        let l1_len = chunk.times.len() / L1_ROWS;
        for b in 0..l1_len {
            for c in 0..chunk.cols.len() {
                if let Some(node) = chunk.raw_pyramids[c].l1[b].peaks {
                    PeakNode::merge_node(&mut self.pending_raw[c], node);
                }
                if let Some(wp) = &chunk.wrapped_pyramids[c]
                    && let Some(node) = wp.l1[b].peaks
                {
                    PeakNode::merge_node(&mut self.pending_wrapped[c], node);
                }
            }
            self.pending_count += 1;
            if self.pending_count >= self.merge_stride {
                self.flush_pending();
            }
        }
    }

    fn flush_pending(&mut self) {
        if self.pending_count == 0 {
            return;
        }
        if self.node_count >= ARCHIVE_CAP_NODES {
            self.compact_half();
        }
        for c in 0..self.raw_nodes.len() {
            self.raw_nodes[c].push(self.pending_raw[c].take());
            if let Some(wn) = &mut self.wrapped_nodes[c] {
                wn.push(self.pending_wrapped[c].take());
            } else {
                self.pending_wrapped[c] = None;
            }
        }
        self.node_count += 1;
        self.pending_count = 0;
    }

    fn compact_half(&mut self) {
        let pairs = self.node_count / 2;
        for c in 0..self.raw_nodes.len() {
            let src = &mut self.raw_nodes[c];
            for p in 0..pairs {
                let mut merged = src[2 * p];
                if let Some(right) = src[2 * p + 1] {
                    PeakNode::merge_node(&mut merged, right);
                }
                src[p] = merged;
            }
            if self.node_count % 2 == 1 {
                src[pairs] = src[self.node_count - 1];
                src.truncate(pairs + 1);
            } else {
                src.truncate(pairs);
            }

            if let Some(wsrc) = &mut self.wrapped_nodes[c] {
                for p in 0..pairs {
                    let mut merged = wsrc[2 * p];
                    if let Some(right) = wsrc[2 * p + 1] {
                        PeakNode::merge_node(&mut merged, right);
                    }
                    wsrc[p] = merged;
                }
                if self.node_count % 2 == 1 {
                    wsrc[pairs] = wsrc[self.node_count - 1];
                    wsrc.truncate(pairs + 1);
                } else {
                    wsrc.truncate(pairs);
                }
            }
        }
        self.node_count = pairs + (self.node_count % 2);
        self.merge_stride = self.merge_stride.saturating_mul(2).max(1);
    }

    fn visit_nodes(
        &self,
        col: usize,
        wrap_tau: bool,
        scale: f64,
        t_min: f64,
        t_max: f64,
        mut emit: impl FnMut(PeakNode),
    ) {
        let list_opt = if wrap_tau {
            self.wrapped_nodes.get(col).and_then(Option::as_ref)
        } else {
            self.raw_nodes.get(col)
        };
        if let Some(list) = list_opt {
            for node in list.iter().flatten() {
                if node.last[0] >= t_min && node.first[0] <= t_max {
                    emit(node.scaled(scale));
                }
            }
        }
        let pend = if wrap_tau {
            self.pending_wrapped.get(col).copied().flatten()
        } else {
            self.pending_raw.get(col).copied().flatten()
        };
        if let Some(node) = pend
            && node.last[0] >= t_min
            && node.first[0] <= t_max
        {
            emit(node.scaled(scale));
        }
    }
}

#[derive(Clone, Copy)]
struct BinGrid {
    start: f64,
    scale: f64,
    width: usize,
}

impl BinGrid {
    #[inline]
    fn new(start: f64, span: f64, width: usize) -> Self {
        Self {
            start,
            scale: width as f64 / span.max(1e-9),
            width: width.max(1),
        }
    }

    #[inline]
    fn bin(self, time: f64) -> usize {
        if time <= self.start {
            0
        } else {
            (((time - self.start) * self.scale) as usize).min(self.width - 1)
        }
    }
}

struct BinAccumulator {
    out: Vec<[f64; 2]>,
    current: Option<PeakNode>,
    cur_bin: usize,
}

impl BinAccumulator {
    fn with_capacity(cap: usize) -> Self {
        Self {
            out: Vec::with_capacity(cap),
            current: None,
            cur_bin: 0,
        }
    }

    #[inline]
    fn flush(&mut self) {
        if let Some(node) = self.current.take() {
            for pt in node.ordered_points() {
                if self.out.last() != Some(&pt) {
                    self.out.push(pt);
                }
            }
        }
    }

    #[inline]
    fn emit_point(&mut self, bin: usize, pt: [f64; 2]) {
        if bin != self.cur_bin {
            self.flush();
            self.cur_bin = bin;
        }
        PeakNode::add_point(&mut self.current, pt);
    }

    #[inline]
    fn emit_node(&mut self, bin: usize, node: PeakNode) {
        if bin != self.cur_bin {
            self.flush();
            self.cur_bin = bin;
        }
        PeakNode::merge_node(&mut self.current, node);
    }

    fn finish(mut self) -> Vec<[f64; 2]> {
        self.flush();
        self.out
    }
}

#[derive(Clone, Debug)]
pub struct PyramidRing {
    chunks: VecDeque<Arc<PyramidChunk>>,
    tail: PyramidChunk,
    head_offset: usize,
    raw_len: usize,
    max_raw_rows: usize,
    channel_count: usize,
    wrapped_mask: Vec<bool>,
    archive: ArchivePyramid,
    retain_archive: bool,
    total_ingested: u64,
}

impl PartialEq for PyramidRing {
    fn eq(&self, other: &Self) -> bool {
        self.raw_len == other.raw_len
            && self.channel_count == other.channel_count
            && self.head_offset == other.head_offset
            && self.total_ingested == other.total_ingested
            && self.chunks == other.chunks
            && self.tail == other.tail
    }
}

impl Default for PyramidRing {
    fn default() -> Self {
        Self::new(524_288, true)
    }
}

impl PyramidRing {
    pub fn new(max_raw_rows: usize, retain_archive: bool) -> Self {
        Self {
            chunks: VecDeque::new(),
            tail: PyramidChunk::new(0, &[]),
            head_offset: 0,
            raw_len: 0,
            max_raw_rows: max_raw_rows.max(1),
            channel_count: 0,
            wrapped_mask: Vec::new(),
            archive: ArchivePyramid::new(),
            retain_archive,
            total_ingested: 0,
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.raw_len
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.raw_len == 0
    }

    #[inline]
    pub fn total_ingested(&self) -> u64 {
        self.total_ingested
    }

    #[inline]
    pub fn channel_count(&self) -> usize {
        self.channel_count
    }

    #[inline]
    pub fn max_raw_rows(&self) -> usize {
        self.max_raw_rows
    }

    pub fn has_archive(&self) -> bool {
        !self.archive.is_empty()
    }

    pub fn clear(&mut self) {
        self.chunks.clear();
        self.tail = PyramidChunk::new(self.channel_count, &self.wrapped_mask);
        self.head_offset = 0;
        self.raw_len = 0;
        self.archive = ArchivePyramid::new();
        self.total_ingested = 0;
    }

    pub fn set_capacity(&mut self, cap: usize) {
        let cap = cap.max(1);
        self.max_raw_rows = cap;
        self.evict_excess();
    }

    pub fn configure_channels(&mut self, channel_count: usize, wrapped_mask: &[bool]) {
        let mut next_mask = self.wrapped_mask.clone();
        if next_mask.len() < channel_count {
            next_mask.resize(channel_count, false);
        }
        for (i, &w) in wrapped_mask.iter().enumerate().take(channel_count) {
            if w {
                next_mask[i] = true;
            }
        }
        if channel_count <= self.channel_count && next_mask == self.wrapped_mask {
            return;
        }
        let target_count = channel_count.max(self.channel_count);
        for chunk_arc in &mut self.chunks {
            Arc::make_mut(chunk_arc).ensure_channels(target_count, &next_mask);
        }
        self.tail.ensure_channels(target_count, &next_mask);
        if self.retain_archive && !self.archive.is_empty() {
            self.archive.ensure_channels(target_count, &next_mask);
        }
        self.channel_count = target_count;
        self.wrapped_mask = next_mask;
    }

    pub fn ensure_channels(&mut self, count: usize) {
        if count > self.channel_count {
            self.configure_channels(count, &[]);
        }
    }

    fn evict_excess(&mut self) {
        if self.raw_len <= self.max_raw_rows {
            return;
        }
        let mut drop_rows = self.raw_len - self.max_raw_rows;
        while drop_rows > 0 && !self.chunks.is_empty() {
            let front_avail = self.chunks[0].len() - self.head_offset;
            if drop_rows >= front_avail {
                let evicted = self.chunks.pop_front().unwrap();
                if self.retain_archive {
                    self.archive.ingest_evicted_chunk(&evicted);
                }
                self.raw_len -= front_avail;
                drop_rows -= front_avail;
                self.head_offset = 0;
            } else {
                self.head_offset += drop_rows;
                self.raw_len -= drop_rows;
                return;
            }
        }
        if drop_rows > 0 && self.chunks.is_empty() {
            let tail_avail = self.tail.len().saturating_sub(self.head_offset);
            let step = drop_rows.min(tail_avail);
            self.head_offset += step;
            self.raw_len -= step;
            if self.raw_len == 0 {
                self.tail = PyramidChunk::new(self.channel_count, &self.wrapped_mask);
                self.head_offset = 0;
            }
        }
    }

    fn flush_tail_if_full(&mut self) {
        if self.tail.len() == CHUNK_ROWS {
            let finished = std::mem::replace(
                &mut self.tail,
                PyramidChunk::new(self.channel_count, &self.wrapped_mask),
            );
            self.chunks.push_back(Arc::new(finished));
        }
    }

    pub fn push_dense_row(&mut self, row: &[f64]) {
        let Some((&t_s, values)) = row.split_first() else {
            return;
        };
        if !t_s.is_finite() {
            return;
        }
        if values.len() > self.channel_count {
            self.ensure_channels(values.len());
        }
        self.flush_tail_if_full();
        let prev_len = self.tail.len();
        self.tail.times.push(t_s);
        let copy_cols = values.len().min(self.channel_count);
        for (col, &v) in self.tail.cols[..copy_cols].iter_mut().zip(values.iter()) {
            col.push(v);
        }
        for col in &mut self.tail.cols[copy_cols..] {
            col.push(f64::NAN);
        }
        self.tail.seal_completed_l1_blocks(prev_len);
        self.raw_len += 1;
        self.total_ingested += 1;
        self.flush_tail_if_full();
        self.evict_excess();
    }

    pub fn push_sparse(
        &mut self,
        t_s: f64,
        channel_count: usize,
        columns_1based: &[usize],
        values: impl IntoIterator<Item = f64>,
    ) {
        if !t_s.is_finite() {
            return;
        }
        if channel_count > self.channel_count {
            self.ensure_channels(channel_count);
        }
        self.flush_tail_if_full();
        let prev_len = self.tail.len();
        self.tail.times.push(t_s);
        for col in &mut self.tail.cols {
            col.push(f64::NAN);
        }
        for (&col_1, val) in columns_1based.iter().zip(values) {
            if let Some(col_idx) = col_1.checked_sub(1)
                && let Some(column) = self.tail.cols.get_mut(col_idx)
            {
                column[prev_len] = val;
            }
        }
        self.tail.seal_completed_l1_blocks(prev_len);
        self.raw_len += 1;
        self.total_ingested += 1;
        self.flush_tail_if_full();
        self.evict_excess();
    }

    pub fn push_flat_mapped(
        &mut self,
        flat_rows: &[f64],
        stride: usize,
        channel_count: usize,
        columns_1based: &[usize],
        monotonic_only: bool,
    ) -> usize {
        if stride < 2 || flat_rows.len() < stride {
            return 0;
        }
        if channel_count > self.channel_count {
            self.ensure_channels(channel_count);
        }
        let identity = columns_1based.len() == self.channel_count
            && stride == 1 + self.channel_count
            && columns_1based.iter().enumerate().all(|(i, &c)| c == i + 1);

        let mut last_t = self.back_time();
        let mut pushed = 0usize;
        for row in flat_rows.chunks_exact(stride) {
            let t = row[0];
            if !t.is_finite() {
                continue;
            }
            if monotonic_only && last_t.is_some_and(|prev| prev > t) {
                continue;
            }
            last_t = Some(t);
            self.flush_tail_if_full();
            let prev_len = self.tail.len();
            self.tail.times.push(t);
            if identity {
                for (col, &v) in self.tail.cols.iter_mut().zip(row[1..].iter()) {
                    col.push(v);
                }
            } else {
                for col in &mut self.tail.cols {
                    col.push(f64::NAN);
                }
                for (&col_1, &v) in columns_1based.iter().zip(row[1..].iter()) {
                    if let Some(c_idx) = col_1.checked_sub(1)
                        && let Some(col) = self.tail.cols.get_mut(c_idx)
                    {
                        col[prev_len] = v;
                    }
                }
            }
            self.tail.seal_completed_l1_blocks(prev_len);
            self.raw_len += 1;
            self.total_ingested += 1;
            pushed += 1;
            self.flush_tail_if_full();
        }
        self.evict_excess();
        pushed
    }

    #[inline]
    fn locate(&self, logical_idx: usize) -> (&PyramidChunk, usize) {
        let abs = self.head_offset + logical_idx;
        let chunk_idx = abs / CHUNK_ROWS;
        let in_chunk = abs % CHUNK_ROWS;
        if chunk_idx < self.chunks.len() {
            (&self.chunks[chunk_idx], in_chunk)
        } else {
            (&self.tail, in_chunk)
        }
    }

    #[inline]
    pub fn time_at(&self, idx: usize) -> f64 {
        let (chunk, row) = self.locate(idx);
        chunk.times[row]
    }

    #[inline]
    pub fn front_time(&self) -> Option<f64> {
        (self.raw_len > 0).then(|| self.time_at(0))
    }

    #[inline]
    pub fn session_start_time(&self) -> Option<f64> {
        self.archive.first_time().or_else(|| self.front_time())
    }

    #[inline]
    pub fn back_time(&self) -> Option<f64> {
        (self.raw_len > 0).then(|| self.time_at(self.raw_len - 1))
    }

    #[inline]
    pub fn value_at(&self, idx: usize, col: usize) -> Option<f64> {
        if idx >= self.raw_len {
            return None;
        }
        let (chunk, row) = self.locate(idx);
        chunk.cols.get(col).map(|c| c[row])
    }

    #[inline]
    pub fn display_value_at(
        &self,
        idx: usize,
        col: usize,
        wrap_tau: bool,
        scale: f64,
    ) -> Option<f64> {
        if idx >= self.raw_len {
            return None;
        }
        let (chunk, row) = self.locate(idx);
        chunk.read_val(col, row, wrap_tau, scale)
    }

    pub fn latest_in_column(&self, col: usize) -> Option<f64> {
        let n = self.raw_len.min(16);
        for off in 0..n {
            if let Some(v) = self.value_at(self.raw_len - 1 - off, col)
                && v.is_finite()
            {
                return Some(v);
            }
        }
        None
    }

    pub fn partition_point_time(&self, mut pred: impl FnMut(f64) -> bool) -> usize {
        self.partition_point_in(0..self.raw_len, &mut pred)
    }

    pub fn partition_point_in(
        &self,
        range: Range<usize>,
        mut pred: impl FnMut(f64) -> bool,
    ) -> usize {
        let start = range.start.min(self.raw_len);
        let end = range.end.min(self.raw_len);
        if start >= end {
            return start;
        }
        let mut lo = start;
        let mut hi = end;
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

    pub fn interpolate_at_x(&self, col: usize, range: Range<usize>, x: f64) -> Option<f64> {
        if !x.is_finite() || col >= self.channel_count {
            return None;
        }
        let start = range.start.min(self.raw_len);
        let end = range.end.min(self.raw_len);
        if start >= end {
            return None;
        }
        let mut idx = self.partition_point_in(start..end, |t| t < x);
        if idx >= end {
            idx = end - 1;
        }
        let mut left = None;
        let left_limit = start.max(idx.saturating_sub(256));
        for i in (left_limit..=idx).rev() {
            if let Some(y) = self.value_at(i, col)
                && y.is_finite()
            {
                let t = self.time_at(i);
                if t <= x || left.is_none() {
                    left = Some((t, y));
                    if t <= x {
                        break;
                    }
                }
            }
        }
        let mut right = None;
        let right_limit = end.min(idx.saturating_add(257));
        for i in idx..right_limit {
            if let Some(y) = self.value_at(i, col)
                && y.is_finite()
            {
                let t = self.time_at(i);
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

    fn visit_chunks_in_range(
        &self,
        range: Range<usize>,
        mut f: impl FnMut(&PyramidChunk, Range<usize>),
    ) {
        let start = range.start.min(self.raw_len);
        let end = range.end.min(self.raw_len);
        if start >= end {
            return;
        }
        let mut abs = self.head_offset + start;
        let abs_end = self.head_offset + end;
        while abs < abs_end {
            let c_idx = abs / CHUNK_ROWS;
            let c_off = abs % CHUNK_ROWS;
            let chunk = if c_idx < self.chunks.len() {
                &*self.chunks[c_idx]
            } else {
                &self.tail
            };
            let take_end = chunk.len().min(c_off + (abs_end - abs));
            if c_off < take_end {
                f(chunk, c_off..take_end);
            }
            abs += take_end.saturating_sub(c_off).max(1);
        }
    }

    pub fn column_stats(&self, col: usize, range: Range<usize>, wrap_tau: bool) -> ColumnStats {
        let mut stats = ColumnStats::empty();
        if col >= self.channel_count {
            return stats;
        }
        self.visit_chunks_in_range(range, |chunk, sub| {
            let Some(values) = chunk.cols.get(col) else {
                return;
            };
            if sub.start == 0
                && sub.end == CHUNK_ROWS
                && let Some(pyr) = chunk.pyramid(col, wrap_tau)
            {
                stats.merge_summary(&pyr.whole);
                return;
            }
            let pyr = chunk.pyramid(col, wrap_tau);
            let mut pos = sub.start;
            while pos < sub.end {
                if pos.is_multiple_of(L1_ROWS)
                    && pos + L1_ROWS <= sub.end
                    && let Some(p) = pyr
                    && let Some(b) = p.l1.get(pos / L1_ROWS)
                {
                    stats.merge_summary(b);
                    pos += L1_ROWS;
                    continue;
                }
                let next = (pos + L1_ROWS - (pos % L1_ROWS)).min(sub.end);
                for &raw in &values[pos..next] {
                    let y = if wrap_tau {
                        wrap_single_turn_rad(raw)
                    } else {
                        raw
                    };
                    stats.push_value(y);
                }
                pos = next;
            }
        });
        stats
    }

    pub fn envelope(
        &self,
        col: usize,
        wrap_tau: bool,
        scale: f64,
        range: Range<usize>,
        t_start: f64,
        t_span: f64,
        width: usize,
    ) -> Vec<[f64; 2]> {
        let start = range.start.min(self.raw_len);
        let end = range.end.min(self.raw_len);
        if start >= end || col >= self.channel_count || width == 0 {
            return Vec::new();
        }
        let grid = BinGrid::new(t_start, t_span, width);
        let mut acc = BinAccumulator::with_capacity((width * 4).min(end - start));

        self.visit_chunks_in_range(start..end, |chunk, sub| {
            let pyr = chunk.pyramid(col, wrap_tau);
            if sub.start == 0
                && sub.end == CHUNK_ROWS
                && let Some(p) = pyr
            {
                let Some(whole) = p.whole.peaks else {
                    return;
                };
                let b0 = grid.bin(whole.first[0]);
                if b0 == grid.bin(whole.last[0]) {
                    acc.emit_node(b0, whole.scaled(scale));
                    return;
                }
            }
            let mut pos = sub.start;
            while pos < sub.end {
                if pos.is_multiple_of(L1_ROWS)
                    && pos + L1_ROWS <= sub.end
                    && let Some(p) = pyr
                    && let Some(block) = p.l1.get(pos / L1_ROWS)
                {
                    let Some(peaks) = block.peaks else {
                        pos += L1_ROWS;
                        continue;
                    };
                    let b0 = grid.bin(peaks.first[0]);
                    if b0 == grid.bin(peaks.last[0]) {
                        acc.emit_node(b0, peaks.scaled(scale));
                        pos += L1_ROWS;
                        continue;
                    }
                }
                let next = (pos + L1_ROWS - (pos % L1_ROWS)).min(sub.end);
                for r in pos..next {
                    let t = chunk.times[r];
                    if t.is_finite()
                        && let Some(y) = chunk.read_val(col, r, wrap_tau, scale)
                    {
                        acc.emit_point(grid.bin(t), [t, y]);
                    }
                }
                pos = next;
            }
        });
        acc.finish()
    }

    pub fn session_envelope(
        &self,
        col: usize,
        wrap_tau: bool,
        scale: f64,
        t_start: f64,
        t_span: f64,
        width: usize,
    ) -> Vec<[f64; 2]> {
        if col >= self.channel_count || width == 0 {
            return Vec::new();
        }
        let t_end = t_start + t_span.max(1e-9);
        if self.archive.is_empty() || self.front_time().is_some_and(|ft| t_start >= ft) {
            let i0 = self.partition_point_time(|t| t < t_start);
            let i1 = self.partition_point_time(|t| t <= t_end).max(i0);
            return self.envelope(col, wrap_tau, scale, i0..i1, t_start, t_span, width);
        }

        let grid = BinGrid::new(t_start, t_span, width);
        let mut out = Vec::with_capacity(width * 4);
        let mut current: Option<PeakNode> = None;
        let mut cur_bin = 0usize;
        let flush = |out: &mut Vec<[f64; 2]>, slot: Option<PeakNode>| {
            if let Some(node) = slot {
                for pt in node.ordered_points() {
                    if out.last() != Some(&pt) {
                        out.push(pt);
                    }
                }
            }
        };

        self.archive
            .visit_nodes(col, wrap_tau, scale, t_start, t_end, |node| {
                let b0 = grid.bin(node.first[0]);
                let b1 = grid.bin(node.last[0]);
                if b0 == b1 {
                    if b0 != cur_bin {
                        flush(&mut out, current.take());
                        cur_bin = b0;
                    }
                    PeakNode::merge_node(&mut current, node);
                } else {
                    for pt in node.ordered_points() {
                        if pt[0] >= t_start && pt[0] <= t_end {
                            let b = grid.bin(pt[0]);
                            if b != cur_bin {
                                flush(&mut out, current.take());
                                cur_bin = b;
                            }
                            PeakNode::add_point(&mut current, pt);
                        }
                    }
                }
            });
        flush(&mut out, current);

        if self.raw_len > 0 {
            let i0 = self.partition_point_time(|t| t < t_start);
            let i1 = self.partition_point_time(|t| t <= t_end).max(i0);
            if i0 < i1 {
                let tail_pts = self.envelope(col, wrap_tau, scale, i0..i1, t_start, t_span, width);
                let cut_t = out.last().map_or(f64::NEG_INFINITY, |pt| pt[0]);
                for pt in tail_pts {
                    if pt[0] >= cut_t && out.last() != Some(&pt) {
                        out.push(pt);
                    }
                }
            }
        }
        out
    }

    pub fn extract_raw_points(
        &self,
        col: usize,
        wrap_tau: bool,
        scale: f64,
        range: Range<usize>,
    ) -> Vec<[f64; 2]> {
        let start = range.start.min(self.raw_len);
        let end = range.end.min(self.raw_len);
        if start >= end || col >= self.channel_count {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(end - start);
        self.visit_chunks_in_range(start..end, |chunk, sub| {
            for r in sub {
                let t = chunk.times[r];
                if t.is_finite()
                    && let Some(y) = chunk.read_val(col, r, wrap_tau, scale)
                {
                    out.push([t, y]);
                }
            }
        });
        out
    }

    pub fn extend_row_major(&self, range: Range<usize>, channel_count: usize, out: &mut Vec<f64>) {
        let start = range.start.min(self.raw_len);
        let end = range.end.min(self.raw_len);
        if start >= end {
            return;
        }
        let stride = 1 + channel_count;
        out.reserve((end - start) * stride);
        self.visit_chunks_in_range(start..end, |chunk, sub| {
            let avail = chunk.cols.len().min(channel_count);
            for r in sub {
                out.push(chunk.times[r]);
                for col in &chunk.cols[..avail] {
                    out.push(col[r]);
                }
                for _ in avail..channel_count {
                    out.push(f64::NAN);
                }
            }
        });
    }

    pub fn row_vec(&self, idx: usize, channel_count: usize) -> Vec<f64> {
        let mut row = Vec::with_capacity(1 + channel_count);
        if idx >= self.raw_len {
            row.resize(1 + channel_count, f64::NAN);
            return row;
        }
        let (chunk, r) = self.locate(idx);
        row.push(chunk.times[r]);
        let avail = chunk.cols.len().min(channel_count);
        for col in &chunk.cols[..avail] {
            row.push(col[r]);
        }
        row.resize(1 + channel_count, f64::NAN);
        row
    }

    pub fn column_bounds(
        &self,
        col: usize,
        range: Range<usize>,
        wrap_tau: bool,
        scale: f64,
    ) -> Option<(f64, f64)> {
        let stats = self.column_stats(col, range, wrap_tau);
        if stats.count == 0 {
            return None;
        }
        let a = stats.min * scale;
        let b = stats.max * scale;
        Some((a.min(b), a.max(b)))
    }

    pub fn latest_crossing(
        &self,
        col: usize,
        wrap_tau: bool,
        scale: f64,
        rows: Range<usize>,
        rising: bool,
        level: f64,
        latest: f64,
    ) -> Option<f64> {
        if rows.len() < 2 || rows.end > self.raw_len || col >= self.channel_count {
            return None;
        }
        let check_pair = |i: usize| -> Option<f64> {
            let v0 = self.display_value_at(i - 1, col, wrap_tau, scale)?;
            let v1 = self.display_value_at(i, col, wrap_tau, scale)?;
            let crossed = if rising {
                v0 < level && v1 >= level
            } else {
                v0 > level && v1 <= level
            };
            if !crossed {
                return None;
            }
            let t0 = self.time_at(i - 1);
            let t1 = self.time_at(i);
            let dv = (v1 - v0).abs().max(1e-12);
            let frac = ((level - v0).abs() / dv).clamp(0.0, 1.0);
            let time = t0 + frac * (t1 - t0);
            (time <= latest).then_some(time)
        };

        let mut right = rows.end - 1;
        while right > rows.start {
            let abs_right = self.head_offset + right;
            let c_idx = abs_right / CHUNK_ROWS;
            let r_in_chunk = abs_right % CHUNK_ROWS;
            let chunk = if c_idx < self.chunks.len() {
                &*self.chunks[c_idx]
            } else {
                &self.tail
            };

            if r_in_chunk == CHUNK_ROWS - 1
                && right >= rows.start + CHUNK_ROWS
                && let Some(pyr) = chunk.pyramid(col, wrap_tau)
            {
                let chunk_first_logical = right - (CHUNK_ROWS - 1);
                let Some(whole) = pyr.whole.peaks else {
                    right = chunk_first_logical - 1;
                    continue;
                };
                let (a, b) = (whole.low[1] * scale, whole.high[1] * scale);
                let (low, high) = (a.min(b), a.max(b));
                if (rising && high < level) || (!rising && low > level) {
                    right = chunk_first_logical - 1;
                    continue;
                }
                if (rising && low >= level) || (!rising && high <= level) {
                    if let Some(hit) = check_pair(chunk_first_logical) {
                        return Some(hit);
                    }
                    right = chunk_first_logical - 1;
                    continue;
                }
            }

            let l1_off = r_in_chunk % L1_ROWS;
            let left = right.saturating_sub(l1_off).max(rows.start + 1);
            let mut last = right;
            right = left - 1;

            if l1_off == L1_ROWS - 1
                && left + L1_ROWS - 1 == last
                && let Some(pyr) = chunk.pyramid(col, wrap_tau)
                && let Some(block) = pyr.l1.get(r_in_chunk / L1_ROWS)
            {
                let Some(peaks) = block.peaks else {
                    continue;
                };
                let (a, b) = (peaks.low[1] * scale, peaks.high[1] * scale);
                let (low, high) = (a.min(b), a.max(b));
                if (rising && high < level) || (!rising && low > level) {
                    continue;
                }
                if (rising && low >= level) || (!rising && high <= level) {
                    last = left;
                }
            }

            for i in (left..=last).rev() {
                if let Some(hit) = check_pair(i) {
                    return Some(hit);
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pyramid_envelope_and_stats_match_brute_force_across_rollover_nan_and_wrap() {
        let cap = CHUNK_ROWS * 3 + 137;
        let total = CHUNK_ROWS * 5 + 319;
        let mut ring = PyramidRing::new(cap, true);
        ring.configure_channels(2, &[true, false]);

        let mut raw_history: Vec<[f64; 3]> = Vec::with_capacity(total);
        for i in 0..total {
            let t = i as f64 * 0.0005 + (i / 17) as f64 * 0.0001;
            let y0 = if i % 89 < 4 || (i / L1_ROWS).is_multiple_of(13) {
                f64::NAN
            } else {
                (i as f64 * 0.173).sin() * 14.2 - 3.1
            };
            let y1 = (i as f64 * 0.031).cos() * 50.0;
            ring.push_dense_row(&[t, y0, y1]);
            raw_history.push([t, y0, y1]);
        }

        assert_eq!(ring.len(), cap);
        assert!(ring.has_archive());
        let kept = &raw_history[total - cap..];
        assert_eq!(ring.front_time(), Some(kept[0][0]));
        assert_eq!(ring.back_time(), Some(kept[cap - 1][0]));
        assert_eq!(ring.session_start_time(), Some(raw_history[0][0]));

        for &(start, end) in &[
            (0, cap),
            (19, cap - 53),
            (CHUNK_ROWS + 7, CHUNK_ROWS * 2 + 99),
        ] {
            for (col, wrap) in [(0usize, false), (0usize, true), (1usize, false)] {
                let stats = ring.column_stats(col, start..end, wrap);
                let mut bf = ColumnStats::empty();
                for row in &kept[start..end] {
                    let y = if wrap {
                        wrap_single_turn_rad(row[1 + col])
                    } else {
                        row[1 + col]
                    };
                    bf.push_value(y);
                }
                assert_eq!(stats.count, bf.count);
                assert_eq!(stats.min, bf.min);
                assert_eq!(stats.max, bf.max);
                assert_eq!(stats.latest, bf.latest);
                assert!((stats.sum - bf.sum).abs() < 1e-7);
                assert!((stats.sum_sq - bf.sum_sq).abs() < 1e-5);

                for scale in [1.0, 180.0 / std::f64::consts::PI] {
                    for width in [1usize, 73, 512] {
                        let t0 = kept[start][0];
                        let span = (kept[end - 1][0] - t0).max(1e-6);
                        let got = ring.envelope(col, wrap, scale, start..end, t0, span, width);

                        let grid = BinGrid::new(t0, span, width);
                        let mut expected = Vec::new();
                        let mut cur: Option<PeakNode> = None;
                        let mut cur_b = 0usize;
                        for row in &kept[start..end] {
                            let raw_y = row[1 + col];
                            if !raw_y.is_finite() {
                                continue;
                            }
                            let mut y = if wrap {
                                wrap_single_turn_rad(raw_y)
                            } else {
                                raw_y
                            };
                            if scale != 1.0 {
                                y *= scale;
                            }
                            let b = grid.bin(row[0]);
                            if b != cur_b {
                                if let Some(node) = cur.take() {
                                    for pt in node.ordered_points() {
                                        if expected.last() != Some(&pt) {
                                            expected.push(pt);
                                        }
                                    }
                                }
                                cur_b = b;
                            }
                            PeakNode::add_point(&mut cur, [row[0], y]);
                        }
                        if let Some(node) = cur {
                            for pt in node.ordered_points() {
                                if expected.last() != Some(&pt) {
                                    expected.push(pt);
                                }
                            }
                        }
                        assert_eq!(got, expected);
                    }
                }
            }
        }

        let full_env = ring.session_envelope(
            1,
            false,
            1.0,
            raw_history[0][0],
            raw_history[total - 1][0] - raw_history[0][0],
            128,
        );
        assert_eq!(full_env.first().unwrap()[0], raw_history[0][0]);
        assert_eq!(full_env.last().unwrap()[0], raw_history[total - 1][0]);
    }
}
