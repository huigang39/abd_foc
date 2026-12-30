use std::collections::VecDeque;
use std::io::{Read, Seek, SeekFrom, Write};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub const L0_ROWS: usize = 8;
pub const L1_ROWS: usize = 64;
pub const L2_ROWS: usize = 256;
pub const CHUNK_ROWS: usize = 2048;
const SUPER_CHUNKS: usize = 32;
const SUPER_ROWS: usize = CHUNK_ROWS * SUPER_CHUNKS;
const MEGA_CHUNKS: usize = 1024;
const MEGA_ROWS: usize = CHUNK_ROWS * MEGA_CHUNKS;
const COLD_SEG_CHUNKS: usize = 1024;
const DEFAULT_HOT_RAM_CHUNKS: usize = 256;
const LRU_DECODED_CHUNKS: usize = 256;
const L0_PER_CHUNK: usize = CHUNK_ROWS / L0_ROWS;
const L1_PER_CHUNK: usize = CHUNK_ROWS / L1_ROWS;
const L2_PER_CHUNK: usize = CHUNK_ROWS / L2_ROWS;
const L1_PER_L2: usize = L2_ROWS / L1_ROWS;
const ARCHIVE_CAP_NODES: usize = 8192;

static NEXT_COLD_STORE_ID: AtomicU64 = AtomicU64::new(1);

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompactPeaks {
    pub first: u16,
    pub low: u16,
    pub high: u16,
    pub last: u16,
    pub high_first: bool,
}

impl CompactPeaks {
    pub const NONE: Self = Self {
        first: u16::MAX,
        low: u16::MAX,
        high: u16::MAX,
        last: u16::MAX,
        high_first: false,
    };

    #[inline]
    pub fn is_some(self) -> bool {
        self.first != u16::MAX
    }
}

#[inline]
fn compact_peaks_from_slice(
    times: &[f64],
    values: &[f64],
    base_row: usize,
    wrap_tau: bool,
) -> CompactPeaks {
    let mut out = CompactPeaks::NONE;
    let mut low_v = f64::INFINITY;
    let mut high_v = f64::NEG_INFINITY;
    if wrap_tau {
        for (off, (&t, &raw)) in times.iter().zip(values.iter()).enumerate() {
            let y = wrap_single_turn_rad(raw);
            if t.is_finite() && y.is_finite() {
                let idx = (base_row + off) as u16;
                if !out.is_some() {
                    out = CompactPeaks {
                        first: idx,
                        low: idx,
                        high: idx,
                        last: idx,
                        high_first: false,
                    };
                    low_v = y;
                    high_v = y;
                } else {
                    if y < low_v {
                        low_v = y;
                        out.low = idx;
                        out.high_first = true;
                    }
                    if y > high_v {
                        high_v = y;
                        out.high = idx;
                        out.high_first = false;
                    }
                    out.last = idx;
                }
            }
        }
    } else {
        for (off, (&t, &y)) in times.iter().zip(values.iter()).enumerate() {
            if t.is_finite() && y.is_finite() {
                let idx = (base_row + off) as u16;
                if !out.is_some() {
                    out = CompactPeaks {
                        first: idx,
                        low: idx,
                        high: idx,
                        last: idx,
                        high_first: false,
                    };
                    low_v = y;
                    high_v = y;
                } else {
                    if y < low_v {
                        low_v = y;
                        out.low = idx;
                        out.high_first = true;
                    }
                    if y > high_v {
                        high_v = y;
                        out.high = idx;
                        out.high_first = false;
                    }
                    out.last = idx;
                }
            }
        }
    }
    out
}

impl BlockSummary {
    fn from_slice(times: &[f64], values: &[f64], wrap_tau: bool) -> Self {
        let mut peaks = None;
        let mut count = 0u32;
        let mut sum = 0.0_f64;
        let mut sum_sq = 0.0_f64;
        if wrap_tau {
            for (&t, &raw) in times.iter().zip(values.iter()) {
                let y = wrap_single_turn_rad(raw);
                if t.is_finite() && y.is_finite() {
                    PeakNode::add_point(&mut peaks, [t, y]);
                    count += 1;
                    sum += y;
                    sum_sq += y * y;
                }
            }
        } else {
            for (&t, &y) in times.iter().zip(values.iter()) {
                if t.is_finite() && y.is_finite() {
                    PeakNode::add_point(&mut peaks, [t, y]);
                    count += 1;
                    sum += y;
                    sum_sq += y * y;
                }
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
    pub l2: Vec<Option<PeakNode>>,
    pub l1: Vec<BlockSummary>,
    pub l0: Vec<CompactPeaks>,
}

impl ColumnPyramid {
    fn with_l1_cap() -> Self {
        Self {
            whole: BlockSummary::default(),
            l2: Vec::with_capacity(L2_PER_CHUNK),
            l1: Vec::with_capacity(L1_PER_CHUNK),
            l0: Vec::with_capacity(L0_PER_CHUNK),
        }
    }

    fn with_empty_sealed(rows: usize) -> Self {
        let mut pyr = Self::with_l1_cap();
        pyr.l0.resize(rows / L0_ROWS, CompactPeaks::NONE);
        pyr.l1.resize(rows / L1_ROWS, BlockSummary::default());
        pyr.l2.resize(rows / L2_ROWS, None);
        pyr
    }

    fn seal_range(&mut self, times: &[f64], values: &[f64], prev_len: usize, wrap_tau: bool) {
        let cur_len = times.len();
        let prev_l0 = prev_len / L0_ROWS;
        let cur_l0 = cur_len / L0_ROWS;
        if cur_l0 <= prev_l0 {
            return;
        }
        for b0 in prev_l0..cur_l0 {
            let s = b0 * L0_ROWS;
            let e = s + L0_ROWS;
            self.l0.push(compact_peaks_from_slice(
                &times[s..e],
                &values[s..e],
                s,
                wrap_tau,
            ));
        }
        let prev_l1 = prev_len / L1_ROWS;
        let cur_l1 = cur_len / L1_ROWS;
        for b1 in prev_l1..cur_l1 {
            let s = b1 * L1_ROWS;
            let e = s + L1_ROWS;
            let block = BlockSummary::from_slice(&times[s..e], &values[s..e], wrap_tau);
            self.whole.merge(&block);
            self.l1.push(block);
        }
        let prev_l2 = prev_len / L2_ROWS;
        let cur_l2 = cur_len / L2_ROWS;
        for b2 in prev_l2..cur_l2 {
            let l1_s = b2 * L1_PER_L2;
            let l1_e = l1_s + L1_PER_L2;
            let mut merged = None;
            for b in &self.l1[l1_s..l1_e] {
                if let Some(node) = b.peaks {
                    PeakNode::merge_node(&mut merged, node);
                }
            }
            self.l2.push(merged);
        }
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
        while self.cols.len() < channel_count {
            let c = self.cols.len();
            self.cols.push(vec![f64::NAN; rows]);
            self.raw_pyramids
                .push(ColumnPyramid::with_empty_sealed(rows));
            let wrap = wrapped_mask.get(c).copied().unwrap_or(false);
            self.wrapped_mask.push(wrap);
            let wpyr = wrap.then(|| ColumnPyramid::with_empty_sealed(rows));
            self.wrapped_pyramids.push(wpyr);
        }
        for (c, &wrap) in wrapped_mask.iter().enumerate().take(self.cols.len()) {
            if wrap && self.wrapped_pyramids[c].is_none() {
                self.wrapped_mask[c] = true;
                let mut wp = ColumnPyramid::with_l1_cap();
                wp.seal_range(&self.times[..rows], &self.cols[c][..rows], 0, true);
                self.wrapped_pyramids[c] = Some(wp);
            }
        }
    }

    fn seal_completed_l1_blocks(&mut self, prev_len: usize) {
        if self.times.len() / L0_ROWS <= prev_len / L0_ROWS {
            return;
        }
        for c in 0..self.cols.len() {
            self.raw_pyramids[c].seal_range(&self.times, &self.cols[c], prev_len, false);
            if let Some(wp) = &mut self.wrapped_pyramids[c] {
                wp.seal_range(&self.times, &self.cols[c], prev_len, true);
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

    #[inline]
    fn expand_compact(&self, col: usize, wrap_tau: bool, scale: f64, cp: CompactPeaks) -> PeakNode {
        let col_vals = &self.cols[col];
        let pt = |idx: u16| -> [f64; 2] {
            let r = idx as usize;
            let raw = col_vals[r];
            let v = if wrap_tau {
                wrap_single_turn_rad(raw)
            } else {
                raw
            };
            [self.times[r], if scale == 1.0 { v } else { v * scale }]
        };
        let mut node = PeakNode {
            first: pt(cp.first),
            low: pt(cp.low),
            high: pt(cp.high),
            last: pt(cp.last),
            high_first: cp.high_first,
        };
        if scale < 0.0 {
            std::mem::swap(&mut node.low, &mut node.high);
            node.high_first = !node.high_first;
        }
        node
    }
}

#[derive(Clone, Debug, PartialEq)]
struct SuperChunkSummary {
    raw: Vec<BlockSummary>,
    wrapped: Vec<Option<BlockSummary>>,
}

impl SuperChunkSummary {
    fn from_chunks(
        chunks: &VecDeque<Arc<PyramidChunk>>,
        start_idx: usize,
        channel_count: usize,
        wrapped_mask: &[bool],
    ) -> Self {
        let mut raw = vec![BlockSummary::default(); channel_count];
        let mut wrapped: Vec<Option<BlockSummary>> = wrapped_mask
            .iter()
            .take(channel_count)
            .map(|&w| w.then(BlockSummary::default))
            .collect();
        if wrapped.len() < channel_count {
            wrapped.resize(channel_count, None);
        }
        for offset in 0..SUPER_CHUNKS {
            let chunk = &chunks[start_idx + offset];
            for (c, dst) in raw.iter_mut().enumerate() {
                if let Some(pyr) = chunk.raw_pyramids.get(c) {
                    dst.merge(&pyr.whole);
                }
            }
            for (c, dst_opt) in wrapped.iter_mut().enumerate() {
                if let Some(dst) = dst_opt
                    && let Some(Some(wpyr)) = chunk.wrapped_pyramids.get(c)
                {
                    dst.merge(&wpyr.whole);
                }
            }
        }
        Self { raw, wrapped }
    }

    #[inline]
    fn summary(&self, col: usize, wrap_tau: bool) -> Option<&BlockSummary> {
        if wrap_tau {
            self.wrapped.get(col)?.as_ref()
        } else {
            self.raw.get(col)
        }
    }

    fn from_super_blocks(
        blocks: &VecDeque<Arc<Self>>,
        start_idx: usize,
        span: usize,
        channel_count: usize,
        wrapped_mask: &[bool],
    ) -> Self {
        let mut raw = vec![BlockSummary::default(); channel_count];
        let mut wrapped: Vec<Option<BlockSummary>> = wrapped_mask
            .iter()
            .take(channel_count)
            .map(|&w| w.then(BlockSummary::default))
            .collect();
        if wrapped.len() < channel_count {
            wrapped.resize(channel_count, None);
        }
        for offset in 0..span {
            let sb = &blocks[start_idx + offset];
            for (c, dst) in raw.iter_mut().enumerate() {
                if let Some(s) = sb.raw.get(c) {
                    dst.merge(s);
                }
            }
            for (c, dst_opt) in wrapped.iter_mut().enumerate() {
                if let Some(dst) = dst_opt
                    && let Some(Some(ws)) = sb.wrapped.get(c)
                {
                    dst.merge(ws);
                }
            }
        }
        Self { raw, wrapped }
    }
}

fn encode_f64_column(values: &[f64], delta_order_2: bool, out: &mut Vec<u8>) {
    if values.is_empty() {
        return;
    }
    let first_bits = values[0].to_bits();
    if values.iter().all(|v| v.to_bits() == first_bits) {
        out.push(0u8);
        out.extend_from_slice(&first_bits.to_le_bytes());
        return;
    }
    out.push(if delta_order_2 { 2u8 } else { 1u8 });
    let mut prev_bits = 0u64;
    let mut prev_delta = 0u64;
    let mut i = 0usize;
    while i < values.len() {
        let cur_bits = values[i].to_bits();
        let residual = if delta_order_2 {
            let d1 = cur_bits.wrapping_sub(prev_bits);
            d1.wrapping_sub(prev_delta)
        } else {
            cur_bits ^ prev_bits
        };
        if residual == 0 {
            let run_start = i;
            while i < values.len() && (i - run_start) < 256 {
                let b = values[i].to_bits();
                let r = if delta_order_2 {
                    b.wrapping_sub(prev_bits).wrapping_sub(prev_delta)
                } else {
                    b ^ prev_bits
                };
                if r != 0 {
                    break;
                }
                if delta_order_2 {
                    let d1 = b.wrapping_sub(prev_bits);
                    prev_bits = b;
                    prev_delta = d1;
                } else {
                    prev_bits = b;
                }
                i += 1;
            }
            out.push(0u8);
            out.push((i - run_start - 1) as u8);
        } else {
            if delta_order_2 {
                let d1 = cur_bits.wrapping_sub(prev_bits);
                prev_bits = cur_bits;
                prev_delta = d1;
            } else {
                prev_bits = cur_bits;
            }
            i += 1;
            let bytes = residual.to_le_bytes();
            let mask_pos = out.len();
            out.push(0u8);
            let mut mask = 0u8;
            for (bit, &byte) in bytes.iter().enumerate() {
                if byte != 0 {
                    mask |= 1u8 << bit;
                    out.push(byte);
                }
            }
            out[mask_pos] = mask;
        }
    }
}

fn decode_f64_column(src: &[u8], cursor: &mut usize, rows: usize) -> Option<Vec<f64>> {
    if rows == 0 {
        return Some(Vec::new());
    }
    let mode = *src.get(*cursor)?;
    *cursor += 1;
    if mode == 0 {
        let end = cursor.checked_add(8)?;
        let raw: [u8; 8] = src.get(*cursor..end)?.try_into().ok()?;
        *cursor = end;
        return Some(vec![f64::from_bits(u64::from_le_bytes(raw)); rows]);
    }
    let delta_order_2 = mode == 2;
    let mut out = Vec::with_capacity(rows);
    let mut prev_bits = 0u64;
    let mut prev_delta = 0u64;
    while out.len() < rows {
        let mask = *src.get(*cursor)?;
        *cursor += 1;
        if mask == 0 {
            let run = (*src.get(*cursor)? as usize) + 1;
            *cursor += 1;
            let limit = (out.len() + run).min(rows);
            while out.len() < limit {
                if delta_order_2 {
                    prev_bits = prev_bits.wrapping_add(prev_delta);
                }
                out.push(f64::from_bits(prev_bits));
            }
        } else {
            let mut bytes = [0u8; 8];
            for (bit, slot) in bytes.iter_mut().enumerate() {
                if (mask & (1u8 << bit)) != 0 {
                    *slot = *src.get(*cursor)?;
                    *cursor += 1;
                }
            }
            let residual = u64::from_le_bytes(bytes);
            if delta_order_2 {
                prev_delta = prev_delta.wrapping_add(residual);
                prev_bits = prev_bits.wrapping_add(prev_delta);
            } else {
                prev_bits ^= residual;
            }
            out.push(f64::from_bits(prev_bits));
        }
    }
    Some(out)
}

fn encode_pyramid_chunk(chunk: &PyramidChunk, buf: &mut Vec<u8>) {
    buf.clear();
    let rows = chunk.times.len() as u16;
    let cols = chunk.cols.len() as u16;
    buf.extend_from_slice(&rows.to_le_bytes());
    buf.extend_from_slice(&cols.to_le_bytes());
    let mask_bytes = chunk.cols.len().div_ceil(8);
    let mask_start = buf.len();
    buf.resize(mask_start + mask_bytes, 0u8);
    for (c, &w) in chunk.wrapped_mask.iter().enumerate().take(chunk.cols.len()) {
        if w {
            buf[mask_start + c / 8] |= 1u8 << (c % 8);
        }
    }
    encode_f64_column(&chunk.times, true, buf);
    for col in &chunk.cols {
        encode_f64_column(col, false, buf);
    }
}

fn decode_pyramid_chunk(
    src: &[u8],
    target_channels: usize,
    target_wrapped: &[bool],
) -> Option<PyramidChunk> {
    if src.len() < 4 {
        return None;
    }
    let rows = u16::from_le_bytes([src[0], src[1]]) as usize;
    let cols = u16::from_le_bytes([src[2], src[3]]) as usize;
    let mask_bytes = cols.div_ceil(8);
    let mut cursor = 4 + mask_bytes;
    if src.len() < cursor {
        return None;
    }
    let mut wrapped_mask = vec![false; cols.max(target_channels)];
    for (c, slot) in wrapped_mask.iter_mut().enumerate().take(cols) {
        *slot = (src[4 + c / 8] & (1u8 << (c % 8))) != 0;
    }
    for (c, &w) in target_wrapped.iter().enumerate().take(wrapped_mask.len()) {
        if w {
            wrapped_mask[c] = true;
        }
    }
    let times = decode_f64_column(src, &mut cursor, rows)?;
    let mut col_vecs = Vec::with_capacity(cols.max(target_channels));
    let mut raw_pyramids = Vec::with_capacity(cols.max(target_channels));
    let mut wrapped_pyramids = Vec::with_capacity(cols.max(target_channels));
    for c in 0..cols {
        let values = decode_f64_column(src, &mut cursor, rows)?;
        let mut rp = ColumnPyramid::with_l1_cap();
        rp.seal_range(&times, &values, 0, false);
        let wp = wrapped_mask[c].then(|| {
            let mut p = ColumnPyramid::with_l1_cap();
            p.seal_range(&times, &values, 0, true);
            p
        });
        col_vecs.push(values);
        raw_pyramids.push(rp);
        wrapped_pyramids.push(wp);
    }
    let mut chunk = PyramidChunk {
        times,
        cols: col_vecs,
        raw_pyramids,
        wrapped_mask: wrapped_mask[..cols].to_vec(),
        wrapped_pyramids,
    };
    if target_channels > cols || target_wrapped.len() > cols {
        chunk.ensure_channels(target_channels.max(cols), &wrapped_mask);
    }
    Some(chunk)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct ColdColSummary {
    first_y: f64,
    low_y: f64,
    high_y: f64,
    last_y: f64,
    sum: f64,
    sum_sq: f64,
    first_dt: f32,
    low_dt: f32,
    high_dt: f32,
    last_dt: f32,
    count: u16,
    flags: u8,
}

impl ColdColSummary {
    fn from_block(t_base: f64, b: &BlockSummary) -> Self {
        let Some(peaks) = b.peaks else {
            return Self::default();
        };
        let mut flags = 1u8;
        if peaks.high_first {
            flags |= 2u8;
        }
        Self {
            first_y: peaks.first[1],
            low_y: peaks.low[1],
            high_y: peaks.high[1],
            last_y: peaks.last[1],
            sum: b.sum,
            sum_sq: b.sum_sq,
            first_dt: (peaks.first[0] - t_base) as f32,
            low_dt: (peaks.low[0] - t_base) as f32,
            high_dt: (peaks.high[0] - t_base) as f32,
            last_dt: (peaks.last[0] - t_base) as f32,
            count: b.count.min(u32::from(u16::MAX)) as u16,
            flags,
        }
    }

    #[inline]
    fn is_valid(&self) -> bool {
        (self.flags & 1) != 0
    }

    #[inline]
    fn to_peaks(self, t_base: f64) -> Option<PeakNode> {
        if !self.is_valid() {
            return None;
        }
        Some(PeakNode {
            first: [t_base + f64::from(self.first_dt), self.first_y],
            low: [t_base + f64::from(self.low_dt), self.low_y],
            high: [t_base + f64::from(self.high_dt), self.high_y],
            last: [t_base + f64::from(self.last_dt), self.last_y],
            high_first: (self.flags & 2) != 0,
        })
    }

    #[inline]
    fn to_block_summary(self, t_base: f64) -> BlockSummary {
        let Some(peaks) = self.to_peaks(t_base) else {
            return BlockSummary::default();
        };
        BlockSummary {
            peaks: Some(peaks),
            count: u32::from(self.count),
            sum: self.sum,
            sum_sq: self.sum_sq,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct ColdChunkMeta {
    t_first: f64,
    t_last: f64,
    file_offset: u64,
    byte_len: u32,
    row_len: u16,
    raw: Box<[ColdColSummary]>,
    wrapped: Box<[Option<ColdColSummary>]>,
}

impl ColdChunkMeta {
    fn from_chunk(chunk: &PyramidChunk, file_offset: u64, byte_len: u32) -> Self {
        let t_first = chunk.times.first().copied().unwrap_or(0.0);
        let t_last = chunk.times.last().copied().unwrap_or(t_first);
        let raw: Vec<ColdColSummary> = chunk
            .raw_pyramids
            .iter()
            .map(|p| ColdColSummary::from_block(t_first, &p.whole))
            .collect();
        let wrapped: Vec<Option<ColdColSummary>> = chunk
            .wrapped_pyramids
            .iter()
            .map(|wp| {
                wp.as_ref()
                    .map(|p| ColdColSummary::from_block(t_first, &p.whole))
            })
            .collect();
        Self {
            t_first,
            t_last,
            file_offset,
            byte_len,
            row_len: chunk.len() as u16,
            raw: raw.into_boxed_slice(),
            wrapped: wrapped.into_boxed_slice(),
        }
    }

    #[inline]
    fn summary(&self, col: usize, wrap_tau: bool) -> Option<ColdColSummary> {
        if wrap_tau {
            self.wrapped.get(col).copied().flatten()
        } else {
            self.raw.get(col).copied()
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct ColdSegment {
    first_abs: usize,
    metas: Vec<ColdChunkMeta>,
}

struct BackingFileState {
    file: std::fs::File,
    write_offset: u64,
    scratch: Vec<u8>,
}

struct LruDecodedCache {
    entries: VecDeque<(u64, usize, Vec<bool>, Arc<PyramidChunk>)>,
}

impl LruDecodedCache {
    fn new() -> Self {
        Self {
            entries: VecDeque::with_capacity(LRU_DECODED_CHUNKS),
        }
    }

    fn get(
        &mut self,
        file_offset: u64,
        channel_count: usize,
        wrapped_mask: &[bool],
    ) -> Option<Arc<PyramidChunk>> {
        let pos = self.entries.iter().position(|(off, chs, wm, _)| {
            *off == file_offset && *chs >= channel_count && wm.as_slice() == wrapped_mask
        })?;
        if pos + 1 < self.entries.len() {
            let entry = self.entries.remove(pos)?;
            let chunk = Arc::clone(&entry.3);
            self.entries.push_back(entry);
            Some(chunk)
        } else {
            Some(Arc::clone(&self.entries[pos].3))
        }
    }

    fn insert(
        &mut self,
        file_offset: u64,
        channel_count: usize,
        wrapped_mask: &[bool],
        chunk: Arc<PyramidChunk>,
    ) {
        if let Some(pos) = self
            .entries
            .iter()
            .position(|(off, _, _, _)| *off == file_offset)
        {
            self.entries.remove(pos);
        } else if self.entries.len() >= LRU_DECODED_CHUNKS {
            self.entries.pop_front();
        }
        self.entries
            .push_back((file_offset, channel_count, wrapped_mask.to_vec(), chunk));
    }
}

struct ColdBackingStore {
    io: Mutex<Option<BackingFileState>>,
    cleanup_path: Mutex<Option<PathBuf>>,
    cache: Mutex<LruDecodedCache>,
}

impl std::fmt::Debug for ColdBackingStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ColdBackingStore").finish_non_exhaustive()
    }
}

impl Drop for ColdBackingStore {
    fn drop(&mut self) {
        if let Ok(mut io_guard) = self.io.lock() {
            *io_guard = None;
        }
        if let Ok(mut path_guard) = self.cleanup_path.lock()
            && let Some(path) = path_guard.take()
        {
            let _ = std::fs::remove_file(path);
        }
    }
}

impl ColdBackingStore {
    fn new() -> Self {
        Self {
            io: Mutex::new(None),
            cleanup_path: Mutex::new(None),
            cache: Mutex::new(LruDecodedCache::new()),
        }
    }

    fn open_temp_file() -> std::io::Result<(std::fs::File, Option<PathBuf>)> {
        let dir = std::env::temp_dir().join("rtscope");
        std::fs::create_dir_all(&dir)?;
        let id = NEXT_COLD_STORE_ID.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!("pyramid-{}-{id}.tmp", std::process::id()));
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let file = std::fs::OpenOptions::new()
                .create(true)
                .read(true)
                .write(true)
                .truncate(true)
                .share_mode(0x0000_0007)
                .custom_flags(0x0000_0100 | 0x0400_0000)
                .open(&path)?;
            Ok((file, None))
        }
        #[cfg(unix)]
        {
            let file = std::fs::OpenOptions::new()
                .create(true)
                .read(true)
                .write(true)
                .truncate(true)
                .open(&path)?;
            let _ = std::fs::remove_file(&path);
            Ok((file, None))
        }
        #[cfg(not(any(windows, unix)))]
        {
            let file = std::fs::OpenOptions::new()
                .create(true)
                .read(true)
                .write(true)
                .truncate(true)
                .open(&path)?;
            Ok((file, Some(path)))
        }
    }

    fn spill_chunk(&self, chunk: &PyramidChunk) -> std::io::Result<(u64, u32)> {
        let mut guard = self
            .io
            .lock()
            .map_err(|_| std::io::Error::other("cold store poisoned"))?;
        if guard.is_none() {
            let (file, cleanup) = Self::open_temp_file()?;
            if let Some(p) = cleanup
                && let Ok(mut cg) = self.cleanup_path.lock()
            {
                *cg = Some(p);
            }
            *guard = Some(BackingFileState {
                file,
                write_offset: 0,
                scratch: Vec::with_capacity(128 * 1024),
            });
        }
        let state = guard.as_mut().unwrap();
        encode_pyramid_chunk(chunk, &mut state.scratch);
        let byte_len = u32::try_from(state.scratch.len())
            .map_err(|_| std::io::Error::other("encoded chunk too large"))?;
        let offset = state.write_offset;
        state.file.seek(SeekFrom::Start(offset))?;
        state.file.write_all(&state.scratch)?;
        state.write_offset = offset + u64::from(byte_len);
        Ok((offset, byte_len))
    }

    fn load_chunk(
        &self,
        meta: &ColdChunkMeta,
        channel_count: usize,
        wrapped_mask: &[bool],
    ) -> Option<Arc<PyramidChunk>> {
        if let Ok(mut cg) = self.cache.lock()
            && let Some(hit) = cg.get(meta.file_offset, channel_count, wrapped_mask)
        {
            return Some(hit);
        }
        let raw_bytes = {
            let mut guard = self.io.lock().ok()?;
            let state = guard.as_mut()?;
            let len = meta.byte_len as usize;
            let mut buf = vec![0u8; len];
            state.file.seek(SeekFrom::Start(meta.file_offset)).ok()?;
            state.file.read_exact(&mut buf).ok()?;
            buf
        };
        let decoded = Arc::new(decode_pyramid_chunk(
            &raw_bytes,
            channel_count,
            wrapped_mask,
        )?);
        if let Ok(mut cg) = self.cache.lock() {
            cg.insert(
                meta.file_offset,
                channel_count,
                wrapped_mask,
                Arc::clone(&decoded),
            );
        }
        Some(decoded)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ArchivePyramid {
    raw_nodes: Vec<Vec<Option<PeakNode>>>,
    wrapped_nodes: Vec<Option<Vec<Option<PeakNode>>>>,
    node_max_end: Vec<f64>,
    node_min_start: Vec<f64>,
    monotonic_starts: bool,
    node_count: usize,
    merge_stride: usize,
    pending_count: usize,
    pending_max_end: f64,
    pending_min_start: f64,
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
            node_max_end: Vec::new(),
            node_min_start: Vec::new(),
            monotonic_starts: true,
            node_count: 0,
            merge_stride: 1,
            pending_count: 0,
            pending_max_end: f64::NEG_INFINITY,
            pending_min_start: f64::INFINITY,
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
            let s = b * L1_ROWS;
            let e = s + L1_ROWS;
            let t0 = chunk.times[s];
            let t1 = chunk.times[e - 1];
            if t0.is_finite() {
                self.pending_min_start = self.pending_min_start.min(t0);
                self.pending_max_end = self.pending_max_end.max(t0);
            }
            if t1.is_finite() {
                self.pending_min_start = self.pending_min_start.min(t1);
                self.pending_max_end = self.pending_max_end.max(t1);
            }
            for c in 0..chunk.cols.len() {
                if let Some(node) = chunk.raw_pyramids[c].l1[b].peaks {
                    self.pending_min_start = self.pending_min_start.min(node.first[0]);
                    self.pending_max_end = self.pending_max_end.max(node.last[0]);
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

    fn ingest_cold_meta(&mut self, meta: &ColdChunkMeta) {
        let cols = meta.raw.len();
        if cols == 0 {
            return;
        }
        let wmask: Vec<bool> = meta.wrapped.iter().map(Option::is_some).collect();
        self.ensure_channels(cols, &wmask);
        if self.first_time.is_none() {
            self.first_time = Some(meta.t_first);
        }
        self.last_time = Some(meta.t_last);
        if meta.t_first.is_finite() {
            self.pending_min_start = self.pending_min_start.min(meta.t_first);
            self.pending_max_end = self.pending_max_end.max(meta.t_first);
        }
        if meta.t_last.is_finite() {
            self.pending_min_start = self.pending_min_start.min(meta.t_last);
            self.pending_max_end = self.pending_max_end.max(meta.t_last);
        }
        for c in 0..cols {
            if let Some(node) = meta.raw[c].to_peaks(meta.t_first) {
                self.pending_min_start = self.pending_min_start.min(node.first[0]);
                self.pending_max_end = self.pending_max_end.max(node.last[0]);
                PeakNode::merge_node(&mut self.pending_raw[c], node);
            }
            if let Some(Some(ws)) = meta.wrapped.get(c)
                && let Some(node) = ws.to_peaks(meta.t_first)
            {
                PeakNode::merge_node(&mut self.pending_wrapped[c], node);
            }
        }
        self.pending_count += L1_PER_CHUNK;
        if self.pending_count >= self.merge_stride {
            self.flush_pending();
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
        let prev_max = self
            .node_max_end
            .last()
            .copied()
            .unwrap_or(f64::NEG_INFINITY);
        if let Some(&prev_min) = self.node_min_start.last()
            && self.pending_min_start < prev_min
        {
            self.monotonic_starts = false;
        }
        self.node_max_end.push(prev_max.max(self.pending_max_end));
        self.node_min_start.push(self.pending_min_start);
        self.pending_max_end = f64::NEG_INFINITY;
        self.pending_min_start = f64::INFINITY;
        self.node_count += 1;
        self.pending_count = 0;
    }

    fn compact_half(&mut self) {
        let pairs = self.node_count / 2;
        for p in 0..pairs {
            self.node_max_end[p] = self.node_max_end[2 * p + 1];
            self.node_min_start[p] = self.node_min_start[2 * p].min(self.node_min_start[2 * p + 1]);
        }
        if self.node_count % 2 == 1 {
            self.node_max_end[pairs] = self.node_max_end[self.node_count - 1];
            self.node_min_start[pairs] = self.node_min_start[self.node_count - 1];
            self.node_max_end.truncate(pairs + 1);
            self.node_min_start.truncate(pairs + 1);
        } else {
            self.node_max_end.truncate(pairs);
            self.node_min_start.truncate(pairs);
        }
        self.monotonic_starts = self
            .node_min_start
            .windows(2)
            .all(|pair| pair[0] <= pair[1]);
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
            let start = self
                .node_max_end
                .partition_point(|&te| te < t_min)
                .min(list.len());
            for (offset, slot) in list[start..].iter().enumerate() {
                let idx = start + offset;
                if self.monotonic_starts
                    && self.node_min_start.get(idx).is_some_and(|&ts| ts > t_max)
                {
                    break;
                }
                if let Some(node) = slot
                    && node.last[0] >= t_min
                    && node.first[0] <= t_max
                {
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
    cold_segments: VecDeque<Arc<ColdSegment>>,
    cold_seg_base: usize,
    cold_chunk_count: usize,
    backing: Arc<ColdBackingStore>,
    hot_ram_chunks: usize,
    chunks: VecDeque<Arc<PyramidChunk>>,
    super_blocks: VecDeque<Arc<SuperChunkSummary>>,
    super_base: usize,
    mega_blocks: VecDeque<Arc<SuperChunkSummary>>,
    mega_base: usize,
    evicted_chunks: usize,
    tail: PyramidChunk,
    head_offset: usize,
    raw_len: usize,
    max_raw_rows: usize,
    channel_count: usize,
    wrapped_mask: Vec<bool>,
    archive: Arc<ArchivePyramid>,
    retain_archive: bool,
    total_ingested: u64,
}

impl PartialEq for PyramidRing {
    fn eq(&self, other: &Self) -> bool {
        self.raw_len == other.raw_len
            && self.channel_count == other.channel_count
            && self.head_offset == other.head_offset
            && self.total_ingested == other.total_ingested
            && self.cold_chunk_count == other.cold_chunk_count
            && self.cold_segments == other.cold_segments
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
        Self::with_hot_limit(max_raw_rows, DEFAULT_HOT_RAM_CHUNKS, retain_archive)
    }

    pub fn with_hot_limit(
        max_raw_rows: usize,
        hot_ram_chunks: usize,
        retain_archive: bool,
    ) -> Self {
        Self {
            cold_segments: VecDeque::new(),
            cold_seg_base: 0,
            cold_chunk_count: 0,
            backing: Arc::new(ColdBackingStore::new()),
            hot_ram_chunks: hot_ram_chunks.max(2),
            chunks: VecDeque::new(),
            super_blocks: VecDeque::new(),
            super_base: 0,
            mega_blocks: VecDeque::new(),
            mega_base: 0,
            evicted_chunks: 0,
            tail: PyramidChunk::new(0, &[]),
            head_offset: 0,
            raw_len: 0,
            max_raw_rows: max_raw_rows.max(1),
            channel_count: 0,
            wrapped_mask: Vec::new(),
            archive: Arc::new(ArchivePyramid::new()),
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

    #[inline]
    pub fn cold_chunk_count(&self) -> usize {
        self.cold_chunk_count
    }

    #[inline]
    fn total_sealed_chunks(&self) -> usize {
        self.cold_chunk_count + self.chunks.len()
    }

    pub fn has_archive(&self) -> bool {
        !self.archive.is_empty()
            || (self.retain_archive && self.head_offset > 0 && self.total_sealed_chunks() > 0)
    }

    pub fn clear(&mut self) {
        self.cold_segments.clear();
        self.cold_seg_base = 0;
        self.cold_chunk_count = 0;
        self.backing = Arc::new(ColdBackingStore::new());
        self.chunks.clear();
        self.super_blocks.clear();
        self.super_base = 0;
        self.mega_blocks.clear();
        self.mega_base = 0;
        self.evicted_chunks = 0;
        self.tail = PyramidChunk::new(self.channel_count, &self.wrapped_mask);
        self.head_offset = 0;
        self.raw_len = 0;
        self.archive = Arc::new(ArchivePyramid::new());
        self.total_ingested = 0;
    }

    #[inline]
    fn cold_meta_at(&self, c_idx: usize) -> &ColdChunkMeta {
        let abs_c = self.evicted_chunks + c_idx;
        let seg_idx = (abs_c / COLD_SEG_CHUNKS) - self.cold_seg_base;
        let seg = &self.cold_segments[seg_idx];
        &seg.metas[abs_c - seg.first_abs]
    }

    fn push_cold_meta(&mut self, abs_c: usize, meta: ColdChunkMeta) {
        let seg_global = abs_c / COLD_SEG_CHUNKS;
        if self.cold_segments.is_empty() {
            self.cold_seg_base = seg_global;
            self.cold_segments.push_back(Arc::new(ColdSegment {
                first_abs: abs_c,
                metas: vec![meta],
            }));
            return;
        }
        let cur_back_global = self.cold_seg_base + self.cold_segments.len() - 1;
        if seg_global == cur_back_global {
            let back = Arc::make_mut(self.cold_segments.back_mut().unwrap());
            back.metas.push(meta);
        } else {
            self.cold_segments.push_back(Arc::new(ColdSegment {
                first_abs: abs_c,
                metas: vec![meta],
            }));
        }
    }

    fn pop_front_cold_meta(&mut self) -> Option<ColdChunkMeta> {
        let front_arc = self.cold_segments.front_mut()?;
        let front = Arc::make_mut(front_arc);
        if front.metas.is_empty() {
            return None;
        }
        let removed = front.metas.remove(0);
        front.first_abs += 1;
        if front.metas.is_empty() {
            self.cold_segments.pop_front();
            self.cold_seg_base += 1;
        }
        Some(removed)
    }

    fn load_cold_chunk(&self, c_idx: usize) -> Arc<PyramidChunk> {
        let meta = self.cold_meta_at(c_idx);
        self.backing
            .load_chunk(meta, self.channel_count, &self.wrapped_mask)
            .unwrap_or_else(|| {
                let mut fallback = PyramidChunk::new(self.channel_count, &self.wrapped_mask);
                fallback.times.resize(meta.row_len as usize, meta.t_first);
                for col in &mut fallback.cols {
                    col.resize(meta.row_len as usize, f64::NAN);
                }
                Arc::new(fallback)
            })
    }

    #[inline]
    fn with_chunk<R>(&self, c_idx: usize, f: impl FnOnce(&PyramidChunk) -> R) -> R {
        if c_idx < self.cold_chunk_count {
            let loaded = self.load_cold_chunk(c_idx);
            f(&loaded)
        } else if c_idx - self.cold_chunk_count < self.chunks.len() {
            f(&self.chunks[c_idx - self.cold_chunk_count])
        } else {
            f(&self.tail)
        }
    }

    #[inline]
    fn chunk_len_at(&self, c_idx: usize) -> usize {
        if c_idx < self.cold_chunk_count {
            self.cold_meta_at(c_idx).row_len as usize
        } else if c_idx - self.cold_chunk_count < self.chunks.len() {
            self.chunks[c_idx - self.cold_chunk_count].len()
        } else {
            self.tail.len()
        }
    }

    fn chunk_whole_summary(&self, c_idx: usize, col: usize, wrap_tau: bool) -> BlockSummary {
        if c_idx < self.cold_chunk_count {
            let meta = self.cold_meta_at(c_idx);
            meta.summary(col, wrap_tau)
                .map(|cs| cs.to_block_summary(meta.t_first))
                .unwrap_or_default()
        } else {
            let hot = &self.chunks[c_idx - self.cold_chunk_count];
            hot.pyramid(col, wrap_tau)
                .map(|p| p.whole)
                .unwrap_or_default()
        }
    }

    fn rebuild_super_blocks(&mut self) {
        self.super_blocks.clear();
        self.mega_blocks.clear();
        let total_sealed = self.total_sealed_chunks();
        let first_s =
            (self.evicted_chunks + usize::from(self.head_offset > 0)).div_ceil(SUPER_CHUNKS);
        let total_s = (self.evicted_chunks + total_sealed) / SUPER_CHUNKS;
        self.super_base = first_s;
        for s in first_s..total_s {
            let local_start = s * SUPER_CHUNKS - self.evicted_chunks;
            let mut raw = vec![BlockSummary::default(); self.channel_count];
            let mut wrapped: Vec<Option<BlockSummary>> = self
                .wrapped_mask
                .iter()
                .take(self.channel_count)
                .map(|&w| w.then(BlockSummary::default))
                .collect();
            for off in 0..SUPER_CHUNKS {
                let ci = local_start + off;
                for (c, dst) in raw.iter_mut().enumerate() {
                    dst.merge(&self.chunk_whole_summary(ci, c, false));
                }
                for (c, dst_opt) in wrapped.iter_mut().enumerate() {
                    if let Some(dst) = dst_opt {
                        dst.merge(&self.chunk_whole_summary(ci, c, true));
                    }
                }
            }
            self.super_blocks
                .push_back(Arc::new(SuperChunkSummary { raw, wrapped }));
        }
        let supers_per_mega = MEGA_CHUNKS / SUPER_CHUNKS;
        let first_m =
            (self.evicted_chunks + usize::from(self.head_offset > 0)).div_ceil(MEGA_CHUNKS);
        let total_m = (self.evicted_chunks + total_sealed) / MEGA_CHUNKS;
        self.mega_base = first_m;
        for m in first_m..total_m {
            let sb_start = (m * supers_per_mega) - self.super_base;
            self.mega_blocks
                .push_back(Arc::new(SuperChunkSummary::from_super_blocks(
                    &self.super_blocks,
                    sb_start,
                    supers_per_mega,
                    self.channel_count,
                    &self.wrapped_mask,
                )));
        }
    }

    fn drop_invalidated_super_blocks(&mut self) {
        let min_valid_abs_chunk = self.evicted_chunks + usize::from(self.head_offset > 0);
        while !self.super_blocks.is_empty() && self.super_base * SUPER_CHUNKS < min_valid_abs_chunk
        {
            self.super_blocks.pop_front();
            self.super_base += 1;
        }
        while !self.mega_blocks.is_empty() && self.mega_base * MEGA_CHUNKS < min_valid_abs_chunk {
            self.mega_blocks.pop_front();
            self.mega_base += 1;
        }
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
        if self.cold_chunk_count > 0 {
            let backing = Arc::clone(&self.backing);
            for seg_arc in &mut self.cold_segments {
                let seg = Arc::make_mut(seg_arc);
                for meta in &mut seg.metas {
                    let old_cols = meta.raw.len();
                    let need_decode = (0..old_cols)
                        .any(|c| next_mask[c] && meta.wrapped.get(c).is_none_or(Option::is_none));
                    if need_decode
                        && let Some(decoded) = backing.load_chunk(meta, target_count, &next_mask)
                    {
                        *meta =
                            ColdChunkMeta::from_chunk(&decoded, meta.file_offset, meta.byte_len);
                    } else if old_cols < target_count {
                        let mut raw_v = meta.raw.to_vec();
                        raw_v.resize(target_count, ColdColSummary::default());
                        let mut wrap_v = meta.wrapped.to_vec();
                        while wrap_v.len() < target_count {
                            let c = wrap_v.len();
                            wrap_v.push(next_mask[c].then(ColdColSummary::default));
                        }
                        meta.raw = raw_v.into_boxed_slice();
                        meta.wrapped = wrap_v.into_boxed_slice();
                    }
                }
            }
        }
        for chunk_arc in &mut self.chunks {
            Arc::make_mut(chunk_arc).ensure_channels(target_count, &next_mask);
        }
        self.tail.ensure_channels(target_count, &next_mask);
        if self.retain_archive && !self.archive.is_empty() {
            Arc::make_mut(&mut self.archive).ensure_channels(target_count, &next_mask);
        }
        self.channel_count = target_count;
        self.wrapped_mask = next_mask;
        self.rebuild_super_blocks();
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
        while drop_rows > 0 && self.cold_chunk_count > 0 {
            let front_len = self.cold_meta_at(0).row_len as usize;
            let front_avail = front_len.saturating_sub(self.head_offset);
            if drop_rows >= front_avail {
                if let Some(evicted_meta) = self.pop_front_cold_meta() {
                    self.evicted_chunks += 1;
                    self.cold_chunk_count -= 1;
                    if self.retain_archive {
                        Arc::make_mut(&mut self.archive).ingest_cold_meta(&evicted_meta);
                    }
                }
                self.raw_len -= front_avail;
                drop_rows -= front_avail;
                self.head_offset = 0;
                self.drop_invalidated_super_blocks();
            } else {
                self.head_offset += drop_rows;
                self.raw_len -= drop_rows;
                self.drop_invalidated_super_blocks();
                return;
            }
        }
        while drop_rows > 0 && !self.chunks.is_empty() {
            let front_avail = self.chunks[0].len() - self.head_offset;
            if drop_rows >= front_avail {
                let evicted = self.chunks.pop_front().unwrap();
                self.evicted_chunks += 1;
                if self.retain_archive {
                    Arc::make_mut(&mut self.archive).ingest_evicted_chunk(&evicted);
                }
                self.raw_len -= front_avail;
                drop_rows -= front_avail;
                self.head_offset = 0;
                self.drop_invalidated_super_blocks();
            } else {
                self.head_offset += drop_rows;
                self.raw_len -= drop_rows;
                self.drop_invalidated_super_blocks();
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
            let total_sealed = self.evicted_chunks + self.total_sealed_chunks();
            if total_sealed.is_multiple_of(SUPER_CHUNKS) {
                let s_idx = (total_sealed / SUPER_CHUNKS) - 1;
                let min_valid_abs = self.evicted_chunks + usize::from(self.head_offset > 0);
                let start_abs = s_idx * SUPER_CHUNKS;
                if start_abs >= min_valid_abs {
                    if self.super_blocks.is_empty() {
                        self.super_base = s_idx;
                    }
                    if self.super_base + self.super_blocks.len() == s_idx {
                        let local_start = start_abs - self.evicted_chunks;
                        if local_start >= self.cold_chunk_count {
                            let hot_start = local_start - self.cold_chunk_count;
                            self.super_blocks
                                .push_back(Arc::new(SuperChunkSummary::from_chunks(
                                    &self.chunks,
                                    hot_start,
                                    self.channel_count,
                                    &self.wrapped_mask,
                                )));
                        } else {
                            let mut raw = vec![BlockSummary::default(); self.channel_count];
                            let mut wrapped: Vec<Option<BlockSummary>> = self
                                .wrapped_mask
                                .iter()
                                .take(self.channel_count)
                                .map(|&w| w.then(BlockSummary::default))
                                .collect();
                            for off in 0..SUPER_CHUNKS {
                                let ci = local_start + off;
                                for (c, dst) in raw.iter_mut().enumerate() {
                                    dst.merge(&self.chunk_whole_summary(ci, c, false));
                                }
                                for (c, dst_opt) in wrapped.iter_mut().enumerate() {
                                    if let Some(dst) = dst_opt {
                                        dst.merge(&self.chunk_whole_summary(ci, c, true));
                                    }
                                }
                            }
                            self.super_blocks
                                .push_back(Arc::new(SuperChunkSummary { raw, wrapped }));
                        }
                    }
                }
            }
            if total_sealed.is_multiple_of(MEGA_CHUNKS) {
                let supers_per_mega = MEGA_CHUNKS / SUPER_CHUNKS;
                let m_idx = (total_sealed / MEGA_CHUNKS) - 1;
                let start_sb_idx = m_idx * supers_per_mega;
                if !self.super_blocks.is_empty()
                    && start_sb_idx >= self.super_base
                    && (start_sb_idx - self.super_base) + supers_per_mega <= self.super_blocks.len()
                {
                    if self.mega_blocks.is_empty() {
                        self.mega_base = m_idx;
                    }
                    if self.mega_base + self.mega_blocks.len() == m_idx {
                        let local_sb = start_sb_idx - self.super_base;
                        self.mega_blocks
                            .push_back(Arc::new(SuperChunkSummary::from_super_blocks(
                                &self.super_blocks,
                                local_sb,
                                supers_per_mega,
                                self.channel_count,
                                &self.wrapped_mask,
                            )));
                    }
                }
            }

            let allow_cold_spill =
                self.max_raw_rows > self.hot_ram_chunks.saturating_mul(CHUNK_ROWS);
            while allow_cold_spill
                && self.chunks.len() > self.hot_ram_chunks
                && (self.cold_chunk_count > 0 || self.head_offset == 0)
            {
                let Some(candidate) = self.chunks.front().cloned() else {
                    break;
                };
                match self.backing.spill_chunk(&candidate) {
                    Ok((offset, byte_len)) => {
                        self.chunks.pop_front();
                        let abs_c = self.evicted_chunks + self.cold_chunk_count;
                        let meta = ColdChunkMeta::from_chunk(&candidate, offset, byte_len);
                        self.push_cold_meta(abs_c, meta);
                        self.cold_chunk_count += 1;
                    }
                    Err(_) => break,
                }
            }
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
        if identity {
            let total_rows = flat_rows.len() / stride;
            let mut row_idx = 0usize;
            while row_idx < total_rows {
                self.flush_tail_if_full();
                let room = CHUNK_ROWS - self.tail.len();
                let limit = (row_idx + room).min(total_rows);
                let mut clean_end = row_idx;
                let mut scan_t = last_t;
                while clean_end < limit {
                    let t = flat_rows[clean_end * stride];
                    if !t.is_finite() || (monotonic_only && scan_t.is_some_and(|prev| prev > t)) {
                        break;
                    }
                    scan_t = Some(t);
                    clean_end += 1;
                }
                let batch_n = clean_end - row_idx;
                if batch_n > 0 {
                    let prev_len = self.tail.len();
                    let slice = &flat_rows[row_idx * stride..clean_end * stride];
                    self.tail.times.reserve(batch_n);
                    for col in &mut self.tail.cols {
                        col.reserve(batch_n);
                    }
                    for row in slice.chunks_exact(stride) {
                        self.tail.times.push(row[0]);
                        for (col, &v) in self.tail.cols.iter_mut().zip(row[1..].iter()) {
                            col.push(v);
                        }
                    }
                    self.tail.seal_completed_l1_blocks(prev_len);
                    self.raw_len += batch_n;
                    self.total_ingested += batch_n as u64;
                    pushed += batch_n;
                    last_t = scan_t;
                    self.flush_tail_if_full();
                    row_idx = clean_end;
                } else {
                    row_idx += 1;
                }
            }
            self.evict_excess();
            return pushed;
        }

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
    pub fn time_at(&self, idx: usize) -> f64 {
        let abs = self.head_offset + idx;
        let c_idx = abs / CHUNK_ROWS;
        let r_idx = abs % CHUNK_ROWS;
        if c_idx < self.cold_chunk_count {
            let meta = self.cold_meta_at(c_idx);
            if r_idx == 0 {
                return meta.t_first;
            }
            if r_idx + 1 == meta.row_len as usize {
                return meta.t_last;
            }
            return self.load_cold_chunk(c_idx).times[r_idx];
        }
        let hot_idx = c_idx - self.cold_chunk_count;
        if hot_idx < self.chunks.len() {
            self.chunks[hot_idx].times[r_idx]
        } else {
            self.tail.times[r_idx]
        }
    }

    #[inline]
    pub fn front_time(&self) -> Option<f64> {
        (self.raw_len > 0).then(|| self.time_at(0))
    }

    #[inline]
    pub fn session_start_time(&self) -> Option<f64> {
        self.archive
            .first_time()
            .or_else(|| {
                (self.retain_archive && self.head_offset > 0 && self.total_sealed_chunks() > 0)
                    .then(|| {
                        if self.cold_chunk_count > 0 {
                            Some(self.cold_meta_at(0).t_first)
                        } else {
                            self.chunks.front().and_then(|c| c.times.first().copied())
                        }
                    })
                    .flatten()
            })
            .or_else(|| self.front_time())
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
        let abs = self.head_offset + idx;
        let c_idx = abs / CHUNK_ROWS;
        let r_idx = abs % CHUNK_ROWS;
        self.with_chunk(c_idx, |chunk| chunk.cols.get(col).map(|c| c[r_idx]))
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
        let abs = self.head_offset + idx;
        let c_idx = abs / CHUNK_ROWS;
        let r_idx = abs % CHUNK_ROWS;
        self.with_chunk(c_idx, |chunk| chunk.read_val(col, r_idx, wrap_tau, scale))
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
        let abs_start = self.head_offset + start;
        let abs_end = self.head_offset + end;
        if abs_start / CHUNK_ROWS >= self.cold_chunk_count {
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
            return lo;
        }

        let c_first = abs_start / CHUNK_ROWS;
        let c_last = (abs_end - 1) / CHUNK_ROWS;
        let mut c_lo = c_first;
        let mut c_hi = c_last + 1;
        while c_lo < c_hi {
            let c_mid = c_lo + (c_hi - c_lo) / 2;
            let chunk_abs_0 = c_mid * CHUNK_ROWS;
            let sub_e = (abs_end - chunk_abs_0).min(self.chunk_len_at(c_mid));
            let t_hi = if c_mid < self.cold_chunk_count
                && sub_e == self.cold_meta_at(c_mid).row_len as usize
            {
                self.cold_meta_at(c_mid).t_last
            } else {
                self.with_chunk(c_mid, |ch| ch.times[sub_e - 1])
            };
            if pred(t_hi) {
                c_lo = c_mid + 1;
            } else {
                c_hi = c_mid;
            }
        }
        if c_lo > c_last {
            return end;
        }
        let target_c = c_lo;
        let chunk_abs_0 = target_c * CHUNK_ROWS;
        let sub_s = abs_start.saturating_sub(chunk_abs_0);
        let sub_e = (abs_end - chunk_abs_0).min(self.chunk_len_at(target_c));
        let in_sub = self.with_chunk(target_c, |ch| {
            ch.times[sub_s..sub_e].partition_point(|&t| pred(t))
        });
        (chunk_abs_0 + sub_s + in_sub) - self.head_offset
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
            let step = self.with_chunk(c_idx, |chunk| {
                let take_end = chunk.len().min(c_off + (abs_end - abs));
                if c_off < take_end {
                    f(chunk, c_off..take_end);
                }
                take_end.saturating_sub(c_off).max(1)
            });
            abs += step;
        }
    }

    #[inline]
    fn super_block_at(&self, c_idx: usize) -> Option<&SuperChunkSummary> {
        let abs_c = self.evicted_chunks + c_idx;
        if !abs_c.is_multiple_of(SUPER_CHUNKS) {
            return None;
        }
        let s_idx = abs_c / SUPER_CHUNKS;
        if s_idx < self.super_base {
            return None;
        }
        self.super_blocks
            .get(s_idx - self.super_base)
            .map(Arc::as_ref)
    }

    #[inline]
    fn mega_block_at(&self, c_idx: usize) -> Option<&SuperChunkSummary> {
        let abs_c = self.evicted_chunks + c_idx;
        if !abs_c.is_multiple_of(MEGA_CHUNKS) {
            return None;
        }
        let m_idx = abs_c / MEGA_CHUNKS;
        if m_idx < self.mega_base {
            return None;
        }
        self.mega_blocks
            .get(m_idx - self.mega_base)
            .map(Arc::as_ref)
    }

    pub fn column_stats(&self, col: usize, range: Range<usize>, wrap_tau: bool) -> ColumnStats {
        let mut stats = ColumnStats::empty();
        if col >= self.channel_count {
            return stats;
        }
        let start = range.start.min(self.raw_len);
        let end = range.end.min(self.raw_len);
        if start >= end {
            return stats;
        }
        let total_sealed = self.total_sealed_chunks();
        let mut abs = self.head_offset + start;
        let abs_end = self.head_offset + end;
        while abs < abs_end {
            let c_idx = abs / CHUNK_ROWS;
            let c_off = abs % CHUNK_ROWS;
            if c_off == 0
                && abs_end - abs >= MEGA_ROWS
                && c_idx + MEGA_CHUNKS <= total_sealed
                && let Some(mb) = self.mega_block_at(c_idx)
                && let Some(summary) = mb.summary(col, wrap_tau)
            {
                stats.merge_summary(summary);
                abs += MEGA_ROWS;
                continue;
            }
            if c_off == 0
                && abs_end - abs >= SUPER_ROWS
                && c_idx + SUPER_CHUNKS <= total_sealed
                && let Some(sb) = self.super_block_at(c_idx)
                && let Some(summary) = sb.summary(col, wrap_tau)
            {
                stats.merge_summary(summary);
                abs += SUPER_ROWS;
                continue;
            }
            if c_idx < self.cold_chunk_count {
                let meta = self.cold_meta_at(c_idx);
                let chunk_len = meta.row_len as usize;
                let take_end = chunk_len.min(c_off + (abs_end - abs));
                if c_off == 0 && take_end == chunk_len {
                    if let Some(cs) = meta.summary(col, wrap_tau) {
                        stats.merge_summary(&cs.to_block_summary(meta.t_first));
                    }
                    abs += chunk_len.max(1);
                    continue;
                }
            }
            let step = self.with_chunk(c_idx, |chunk| {
                let take_end = chunk.len().min(c_off + (abs_end - abs));
                if c_off < take_end
                    && let Some(values) = chunk.cols.get(col)
                {
                    let sub = c_off..take_end;
                    if sub.start == 0
                        && sub.end == CHUNK_ROWS
                        && let Some(pyr) = chunk.pyramid(col, wrap_tau)
                    {
                        stats.merge_summary(&pyr.whole);
                    } else {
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
                    }
                }
                take_end.saturating_sub(c_off).max(1)
            });
            abs += step;
        }
        stats
    }

    fn emit_chunk_subrange(
        chunk: &PyramidChunk,
        sub: Range<usize>,
        col: usize,
        wrap_tau: bool,
        scale: f64,
        grid: BinGrid,
        acc: &mut BinAccumulator,
    ) {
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
            if let Some(p) = pyr {
                if pos.is_multiple_of(L2_ROWS)
                    && pos + L2_ROWS <= sub.end
                    && let Some(l2_slot) = p.l2.get(pos / L2_ROWS)
                {
                    let Some(peaks) = *l2_slot else {
                        pos += L2_ROWS;
                        continue;
                    };
                    let b0 = grid.bin(peaks.first[0]);
                    if b0 == grid.bin(peaks.last[0]) {
                        acc.emit_node(b0, peaks.scaled(scale));
                        pos += L2_ROWS;
                        continue;
                    }
                }
                if pos.is_multiple_of(L1_ROWS)
                    && pos + L1_ROWS <= sub.end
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
                if pos.is_multiple_of(L0_ROWS)
                    && pos + L0_ROWS <= sub.end
                    && let Some(&cp) = p.l0.get(pos / L0_ROWS)
                {
                    if !cp.is_some() {
                        pos += L0_ROWS;
                        continue;
                    }
                    let b0 = grid.bin(chunk.times[cp.first as usize]);
                    if b0 == grid.bin(chunk.times[cp.last as usize]) {
                        acc.emit_node(b0, chunk.expand_compact(col, wrap_tau, scale, cp));
                        pos += L0_ROWS;
                        continue;
                    }
                }
            }
            let next = (pos + L0_ROWS - (pos % L0_ROWS)).min(sub.end);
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
        let t_end = t_start + t_span.max(1e-9);
        let allow_cold_decode = (end - start) <= LRU_DECODED_CHUNKS * CHUNK_ROWS;
        let total_sealed = self.total_sealed_chunks();
        let mut acc = BinAccumulator::with_capacity((width * 4).min(end - start));

        let mut abs = self.head_offset + start;
        let abs_end = self.head_offset + end;
        while abs < abs_end {
            let c_idx = abs / CHUNK_ROWS;
            let c_off = abs % CHUNK_ROWS;
            if c_off == 0
                && abs_end - abs >= MEGA_ROWS
                && c_idx + MEGA_CHUNKS <= total_sealed
                && let Some(mb) = self.mega_block_at(c_idx)
                && let Some(summary) = mb.summary(col, wrap_tau)
            {
                match summary.peaks {
                    None => {
                        abs += MEGA_ROWS;
                        continue;
                    }
                    Some(peaks) => {
                        let b0 = grid.bin(peaks.first[0]);
                        if b0 == grid.bin(peaks.last[0]) {
                            acc.emit_node(b0, peaks.scaled(scale));
                            abs += MEGA_ROWS;
                            continue;
                        }
                    }
                }
            }
            if c_off == 0
                && abs_end - abs >= SUPER_ROWS
                && c_idx + SUPER_CHUNKS <= total_sealed
                && let Some(sb) = self.super_block_at(c_idx)
                && let Some(summary) = sb.summary(col, wrap_tau)
            {
                match summary.peaks {
                    None => {
                        abs += SUPER_ROWS;
                        continue;
                    }
                    Some(peaks) => {
                        let b0 = grid.bin(peaks.first[0]);
                        if b0 == grid.bin(peaks.last[0]) {
                            acc.emit_node(b0, peaks.scaled(scale));
                            abs += SUPER_ROWS;
                            continue;
                        }
                    }
                }
            }
            if c_idx < self.cold_chunk_count {
                let meta = self.cold_meta_at(c_idx);
                let chunk_len = meta.row_len as usize;
                let take_end = chunk_len.min(c_off + (abs_end - abs));
                if c_off == 0 && take_end == chunk_len {
                    let Some(cs) = meta.summary(col, wrap_tau) else {
                        abs += chunk_len.max(1);
                        continue;
                    };
                    let Some(peaks) = cs.to_peaks(meta.t_first) else {
                        abs += chunk_len.max(1);
                        continue;
                    };
                    let scaled = peaks.scaled(scale);
                    let b0 = grid.bin(scaled.first[0]);
                    if b0 == grid.bin(scaled.last[0]) {
                        acc.emit_node(b0, scaled);
                        abs += chunk_len.max(1);
                        continue;
                    }
                    if !allow_cold_decode {
                        for pt in scaled.ordered_points() {
                            if pt[0] >= t_start && pt[0] <= t_end {
                                acc.emit_point(grid.bin(pt[0]), pt);
                            }
                        }
                        abs += chunk_len.max(1);
                        continue;
                    }
                }
            }
            let step = self.with_chunk(c_idx, |chunk| {
                let take_end = chunk.len().min(c_off + (abs_end - abs));
                if c_off < take_end {
                    Self::emit_chunk_subrange(
                        chunk,
                        c_off..take_end,
                        col,
                        wrap_tau,
                        scale,
                        grid,
                        &mut acc,
                    );
                }
                take_end.saturating_sub(c_off).max(1)
            });
            abs += step;
        }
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
        if !self.has_archive() || self.front_time().is_some_and(|ft| t_start >= ft) {
            let i0 = self.partition_point_time(|t| t < t_start);
            let i1 = self.partition_point_time(|t| t <= t_end).max(i0);
            return self.envelope(col, wrap_tau, scale, i0..i1, t_start, t_span, width);
        }

        let grid = BinGrid::new(t_start, t_span, width);
        let mut acc = BinAccumulator::with_capacity(width * 4);

        self.archive
            .visit_nodes(col, wrap_tau, scale, t_start, t_end, |node| {
                let b0 = grid.bin(node.first[0]);
                let b1 = grid.bin(node.last[0]);
                if b0 == b1 {
                    acc.emit_node(b0, node);
                } else {
                    for pt in node.ordered_points() {
                        if pt[0] >= t_start && pt[0] <= t_end {
                            acc.emit_point(grid.bin(pt[0]), pt);
                        }
                    }
                }
            });

        if self.retain_archive && self.head_offset > 0 && self.total_sealed_chunks() > 0 {
            self.with_chunk(0, |front_chunk| {
                let head_end = self.head_offset.min(front_chunk.len());
                let s0 = front_chunk.times[..head_end].partition_point(|&t| t < t_start);
                let s1 = front_chunk.times[..head_end]
                    .partition_point(|&t| t <= t_end)
                    .max(s0);
                if s0 < s1 {
                    Self::emit_chunk_subrange(
                        front_chunk,
                        s0..s1,
                        col,
                        wrap_tau,
                        scale,
                        grid,
                        &mut acc,
                    );
                }
            });
        }

        let mut out = acc.finish();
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

    pub fn write_csv(&self, channels: &[String], out_path: &std::path::Path) -> Result<(), String> {
        use std::io::BufWriter;

        let save = || -> std::io::Result<()> {
            if let Some(parent) = out_path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
                std::fs::create_dir_all(parent)?;
            }
            if channels.iter().any(|name| name.contains(['\r', '\n'])) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "通道名不能含换行符",
                ));
            }
            let mut csv = BufWriter::with_capacity(64 * 1024, std::fs::File::create(out_path)?);
            csv.write_all(b"time_s")?;
            for name in channels {
                if name.contains([',', '"']) {
                    write!(csv, ",\"{}\"", name.replace('"', "\"\""))?;
                } else {
                    write!(csv, ",{name}")?;
                }
            }
            csv.write_all(b"\n")?;
            let ncols = channels.len();
            let mut io_err: Option<std::io::Error> = None;
            self.visit_chunks_in_range(0..self.raw_len, |chunk, sub| {
                if io_err.is_some() {
                    return;
                }
                let avail = chunk.cols.len().min(ncols);
                for r in sub {
                    if let Err(e) = write!(csv, "{:.6}", chunk.times[r]) {
                        io_err = Some(e);
                        return;
                    }
                    for col in &chunk.cols[..avail] {
                        let value = col[r];
                        let res = if value.is_finite() {
                            write!(csv, ",{value:.6}")
                        } else {
                            csv.write_all(b",")
                        };
                        if let Err(e) = res {
                            io_err = Some(e);
                            return;
                        }
                    }
                    for _ in avail..ncols {
                        if let Err(e) = csv.write_all(b",") {
                            io_err = Some(e);
                            return;
                        }
                    }
                    if let Err(e) = csv.write_all(b"\n") {
                        io_err = Some(e);
                        return;
                    }
                }
            });
            if let Some(e) = io_err {
                return Err(e);
            }
            csv.flush()
        };
        save().map_err(|e| format!("导出 CSV 失败: {e}"))
    }

    pub fn fill_display_slice(
        &self,
        col: usize,
        wrap_tau: bool,
        scale: f64,
        start: usize,
        fallback: f64,
        out: &mut [f64],
    ) {
        if out.is_empty() {
            return;
        }
        let end = (start + out.len()).min(self.raw_len);
        if start >= end || col >= self.channel_count {
            out.fill(fallback);
            return;
        }
        let mut written = 0usize;
        self.visit_chunks_in_range(start..end, |chunk, sub| {
            let len = sub.len();
            let dst = &mut out[written..written + len];
            if let Some(src_col) = chunk.cols.get(col) {
                let src = &src_col[sub];
                if !wrap_tau && scale == 1.0 {
                    for (d, &raw) in dst.iter_mut().zip(src.iter()) {
                        *d = if raw.is_finite() { raw } else { fallback };
                    }
                } else if !wrap_tau {
                    for (d, &raw) in dst.iter_mut().zip(src.iter()) {
                        *d = if raw.is_finite() {
                            raw * scale
                        } else {
                            fallback
                        };
                    }
                } else if scale == 1.0 {
                    for (d, &raw) in dst.iter_mut().zip(src.iter()) {
                        *d = if raw.is_finite() {
                            wrap_single_turn_rad(raw)
                        } else {
                            fallback
                        };
                    }
                } else {
                    for (d, &raw) in dst.iter_mut().zip(src.iter()) {
                        *d = if raw.is_finite() {
                            wrap_single_turn_rad(raw) * scale
                        } else {
                            fallback
                        };
                    }
                }
            } else {
                dst.fill(fallback);
            }
            written += len;
        });
        if written < out.len() {
            out[written..].fill(fallback);
        }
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
        let abs = self.head_offset + idx;
        let c_idx = abs / CHUNK_ROWS;
        let r_idx = abs % CHUNK_ROWS;
        self.with_chunk(c_idx, |chunk| {
            row.push(chunk.times[r_idx]);
            let avail = chunk.cols.len().min(channel_count);
            for col in &chunk.cols[..avail] {
                row.push(col[r_idx]);
            }
            row.resize(1 + channel_count, f64::NAN);
        });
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

            if r_in_chunk == CHUNK_ROWS - 1 && right >= rows.start + CHUNK_ROWS {
                let chunk_first_logical = right - (CHUNK_ROWS - 1);
                let whole_opt = if c_idx < self.cold_chunk_count {
                    let meta = self.cold_meta_at(c_idx);
                    meta.summary(col, wrap_tau)
                        .and_then(|cs| cs.to_peaks(meta.t_first))
                } else {
                    self.with_chunk(c_idx, |chunk| {
                        chunk.pyramid(col, wrap_tau).and_then(|p| p.whole.peaks)
                    })
                };
                let Some(whole) = whole_opt else {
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

            if l1_off == L1_ROWS - 1 && left + L1_ROWS - 1 == last {
                let block_peaks = self.with_chunk(c_idx, |chunk| {
                    chunk
                        .pyramid(col, wrap_tau)
                        .and_then(|p| p.l1.get(r_in_chunk / L1_ROWS))
                        .map(|b| b.peaks)
                });
                if let Some(peaks_opt) = block_peaks {
                    let Some(peaks) = peaks_opt else {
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

        let frozen = ring.clone();
        ring.push_dense_row(&[total as f64 * 0.0005 + 1.0, 999.0, -999.0]);
        let frozen_env = frozen.session_envelope(
            1,
            false,
            1.0,
            raw_history[0][0],
            raw_history[total - 1][0] - raw_history[0][0],
            128,
        );
        assert_eq!(frozen_env, full_env);

        let zoomed_archive = frozen.session_envelope(
            0,
            false,
            1.0,
            raw_history[200][0],
            raw_history[1800][0] - raw_history[200][0],
            64,
        );
        assert!(!zoomed_archive.is_empty());

        let mut slice_buf = vec![0.0; 500];
        frozen.fill_display_slice(0, true, 2.0, CHUNK_ROWS - 120, -77.0, &mut slice_buf);
        for (k, &got_v) in slice_buf.iter().enumerate() {
            let expected_v = frozen
                .display_value_at(CHUNK_ROWS - 120 + k, 0, true, 2.0)
                .unwrap_or(-77.0);
            assert!((got_v - expected_v).abs() < 1e-12);
        }
    }

    #[test]
    fn intermediate_bin_density_matches_brute_force_with_batch_push() {
        let n = 60_000usize;
        let mut ring = PyramidRing::new(100_000, true);
        ring.configure_channels(2, &[false, true]);
        let mut flat = Vec::with_capacity(n * 3);
        for i in 0..n {
            let t = i as f64 * 0.0002;
            let y0 = if i % 401 == 0 {
                f64::NAN
            } else {
                (t * 95.0 * std::f64::consts::TAU).sin() * 3.0
            };
            let y1 = t * 19.0 - 12.0;
            flat.push(t);
            flat.push(y0);
            flat.push(y1);
        }
        assert_eq!(ring.push_flat_mapped(&flat, 3, 2, &[1, 2], true), n);

        let width = 1200usize;
        let t0 = ring.time_at(0);
        let span = ring.time_at(n - 1) - t0;
        for (col, wrap) in [(0usize, false), (1usize, true)] {
            let got = ring.envelope(col, wrap, 1.0, 0..n, t0, span, width);
            let grid = BinGrid::new(t0, span, width);
            let mut acc = BinAccumulator::with_capacity(width * 4);
            for i in 0..n {
                let raw_y = flat[i * 3 + 1 + col];
                if raw_y.is_finite() {
                    let y = if wrap {
                        wrap_single_turn_rad(raw_y)
                    } else {
                        raw_y
                    };
                    acc.emit_point(grid.bin(flat[i * 3]), [flat[i * 3], y]);
                }
            }
            assert_eq!(got, acc.finish());
        }
    }

    #[test]
    fn super_chunk_pyramid_retains_full_raw_history_and_partial_head_without_gaps() {
        let n = SUPER_ROWS * 3 + 5_000;
        let mut ring = PyramidRing::new(16_777_216, true);
        ring.configure_channels(2, &[false, true]);
        let mut flat = Vec::with_capacity(n * 3);
        for i in 0..n {
            let t = i as f64 * 0.0002;
            let y0 = if i == 17 {
                1234.5
            } else {
                (t * 17.0).sin() * 10.0
            };
            let y1 = t * 11.0 - 4.0;
            flat.extend_from_slice(&[t, y0, y1]);
        }
        assert_eq!(ring.push_flat_mapped(&flat, 3, 2, &[1, 2], true), n);
        assert_eq!(ring.len(), n);
        assert!(!ring.has_archive());
        assert_eq!(ring.value_at(17, 0), Some(1234.5));

        let t0 = ring.time_at(0);
        let span = ring.time_at(n - 1) - t0;
        for (col, wrap, width) in [(0usize, false, 64usize), (1usize, true, 96usize)] {
            let got = ring.envelope(col, wrap, 1.0, 0..n, t0, span, width);
            let grid = BinGrid::new(t0, span, width);
            let mut acc = BinAccumulator::with_capacity(width * 4);
            let mut brute_stats = ColumnStats::empty();
            for i in 0..n {
                let raw_y = flat[i * 3 + 1 + col];
                let y = if wrap {
                    wrap_single_turn_rad(raw_y)
                } else {
                    raw_y
                };
                brute_stats.push_value(y);
                acc.emit_point(grid.bin(flat[i * 3]), [flat[i * 3], y]);
            }
            assert_eq!(got, acc.finish());
            let got_stats = ring.column_stats(col, 0..n, wrap);
            assert_eq!(got_stats.count, brute_stats.count);
            assert_eq!(got_stats.min, brute_stats.min);
            assert_eq!(got_stats.max, brute_stats.max);
            assert!((got_stats.sum - brute_stats.sum).abs() < 1e-6);
        }

        let mut capped = PyramidRing::new(4096, true);
        capped.configure_channels(1, &[false]);
        for i in 0..(4096 + 300) {
            capped.push_dense_row(&[i as f64, if i == 5 { 888.0 } else { 1.0 }]);
        }
        assert!(capped.has_archive());
        assert_eq!(capped.session_start_time(), Some(0.0));
        let partial_env = capped.session_envelope(0, false, 1.0, 0.0, 4395.0, 64);
        assert_eq!(partial_env.first().unwrap()[0], 0.0);
        assert!(partial_env.iter().any(|pt| pt[1] == 888.0));
    }

    #[test]
    fn cold_spill_codec_lru_and_mega_pyramid_preserve_lossless_samples() {
        let total = MEGA_ROWS + 12_345;
        let mut ring = PyramidRing::with_hot_limit(10_000_000, 4, true);
        ring.configure_channels(3, &[false, true, false]);

        let batch = 8_192usize;
        let mut pushed_total = 0usize;
        while pushed_total < total {
            let take = batch.min(total - pushed_total);
            let mut flat = Vec::with_capacity(take * 4);
            for k in 0..take {
                let i = pushed_total + k;
                let t = i as f64 * 0.0002;
                let y0 = match i {
                    13 => -9876.54321,
                    1_234_567 => 54321.125,
                    _ => ((i as f32 * 0.01) as f64).sin(),
                };
                let y1 = t * 13.0 - 7.5;
                let y2 = if (i / 2048).is_multiple_of(5) {
                    f64::NAN
                } else {
                    48.0
                };
                flat.extend_from_slice(&[t, y0, y1, y2]);
            }
            assert_eq!(ring.push_flat_mapped(&flat, 4, 3, &[1, 2, 3], true), take);
            pushed_total += take;
        }

        assert_eq!(ring.len(), total);
        assert!(ring.cold_chunk_count() > MEGA_CHUNKS);
        assert!(!ring.has_archive());

        assert_eq!(ring.value_at(13, 0), Some(-9876.54321));
        assert_eq!(ring.value_at(1_234_567, 0), Some(54321.125));
        assert!(ring.value_at(0, 2).unwrap().is_nan());
        assert_eq!(ring.value_at(2048, 2), Some(48.0));

        let target_idx = 777_777usize;
        let target_t = target_idx as f64 * 0.0002;
        let found = ring.partition_point_time(|t| t < target_t - 1e-12);
        assert_eq!(found, target_idx);

        let frozen = ring.clone();
        ring.push_dense_row(&[(total as f64) * 0.0002 + 1.0, 999999.0, 0.0, 0.0]);
        assert_eq!(frozen.len(), total);
        assert_eq!(frozen.value_at(13, 0), Some(-9876.54321));

        let stats_0 = frozen.column_stats(0, 0..total, false);
        assert_eq!(stats_0.count, total);
        assert_eq!(stats_0.min, -9876.54321);
        assert_eq!(stats_0.max, 54321.125);

        let t0 = frozen.time_at(0);
        let t_span = frozen.time_at(total - 1) - t0;
        let all_env = frozen.envelope(0, false, 1.0, 0..total, t0, t_span, 240);
        assert!(all_env.iter().any(|pt| (pt[1] - -9876.54321).abs() < 1e-9));
        assert!(all_env.iter().any(|pt| (pt[1] - 54321.125).abs() < 1e-9));

        let zoom_env = frozen.envelope(0, false, 1.0, 0..100, 0.0, 100.0 * 0.0002, 120);
        assert!(zoom_env.contains(&[13.0 * 0.0002, -9876.54321]));
    }

    #[test]
    #[ignore = "100M-row (500M scalar samples) lossless benchmark, run with --ignored --nocapture"]
    fn benchmark_100m_rows_lossless_tiered_pyramid() {
        use std::hint::black_box;
        use std::time::Instant;

        let total_rows = 100_000_000usize;
        let cols = 4usize;
        let stride = 1 + cols;
        let batch_rows = 32_768usize;
        let mut ring = PyramidRing::new(1_073_741_824, true);
        ring.configure_channels(cols, &[false, false, true, false]);

        let t_ingest = Instant::now();
        let mut pushed = 0usize;
        let mut batch_buf = Vec::with_capacity(batch_rows * stride);
        while pushed < total_rows {
            let take = batch_rows.min(total_rows - pushed);
            batch_buf.clear();
            for k in 0..take {
                let i = pushed + k;
                let t = i as f64 * 0.0002;
                let v0 = if i == 42 {
                    -777.5
                } else if i == 55_555_555 {
                    888.25
                } else {
                    (((i % 1024) as f32 - 512.0) * 0.0625) as f64
                };
                let v1 = (((i % 512) as f32) * 0.125) as f64;
                let v2 = ((i % 4096) as f32 * 0.0015) as f64;
                let v3 = 48.0;
                batch_buf.extend_from_slice(&[t, v0, v1, v2, v3]);
            }
            ring.push_flat_mapped(&batch_buf, stride, cols, &[1, 2, 3, 4], true);
            pushed += take;
        }
        let ingest_s = t_ingest.elapsed().as_secs_f64();
        assert_eq!(ring.len(), total_rows);

        let t_clone = Instant::now();
        for _ in 0..100 {
            black_box(ring.clone());
        }
        let clone_us = t_clone.elapsed().as_secs_f64() * 1e6 / 100.0;

        let t0 = ring.time_at(0);
        let t_end = ring.time_at(total_rows - 1);
        let t_all = Instant::now();
        let mut all_pts = Vec::new();
        for _ in 0..50 {
            all_pts = ring.envelope(0, false, 1.0, 0..total_rows, t0, t_end - t0, 1200);
            black_box(&all_pts);
        }
        let all_env_us = t_all.elapsed().as_secs_f64() * 1e6 / 50.0;
        assert!(all_pts.iter().any(|pt| pt[1] == -777.5));
        assert!(all_pts.iter().any(|pt| pt[1] == 888.25));

        let t_stats = Instant::now();
        let mut st = ColumnStats::empty();
        for _ in 0..50 {
            st = ring.column_stats(0, 0..total_rows, false);
            black_box(st);
        }
        let stats_us = t_stats.elapsed().as_secs_f64() * 1e6 / 50.0;
        assert_eq!(st.count, total_rows);
        assert_eq!(st.min, -777.5);
        assert_eq!(st.max, 888.25);

        let _ = ring.envelope(0, false, 1.0, 0..500, 0.0, 0.1, 1200);
        let t_zoom = Instant::now();
        for _ in 0..50 {
            let i0 = ring.partition_point_time(|t| t < 0.0);
            let i1 = ring.partition_point_time(|t| t <= 0.1);
            let z = ring.envelope(0, false, 1.0, i0..i1, 0.0, 0.1, 1200);
            assert!(z.contains(&[42.0 * 0.0002, -777.5]));
            black_box(z);
        }
        let zoom_cached_us = t_zoom.elapsed().as_secs_f64() * 1e6 / 50.0;

        println!(
            "100M rows (500M f64s, cold_chunks={}): ingest={ingest_s:.2}s, pause_clone={clone_us:.2}us, all_100M_envelope={all_env_us:.1}us, 100M_stats={stats_us:.1}us, deep_zoom_t0_cached={zoom_cached_us:.1}us",
            ring.cold_chunk_count()
        );
    }
}
