use super::block_store::BlockStore;
use super::{Sample, Signal, first_index};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

const BLOCK: usize = 32;
const OVERVIEW_BLOCK: usize = BLOCK * 16;

fn value_reader<'a>(signal: &'a Signal, first: Option<&Sample>) -> impl Fn(&Sample) -> f64 + 'a {
    let index = match signal {
        Signal::Memory(variable) => first.and_then(|sample| {
            sample
                .variables
                .iter()
                .position(|reading| reading.variable.id == variable.id)
        }),
        _ => None,
    };
    move |sample| match (signal, index) {
        (Signal::Memory(variable), Some(index)) => sample
            .variables
            .get(index)
            .filter(|reading| reading.variable.id == variable.id)
            .map_or_else(|| signal.value(sample), |reading| reading.value),
        _ => signal.value(sample),
    }
}

#[derive(Clone, Default)]
struct Extrema {
    first: Option<[f64; 2]>,
    last: Option<[f64; 2]>,
    low: Option<[f64; 2]>,
    high: Option<[f64; 2]>,
}

impl Extrema {
    fn merge(&mut self, other: &Self) {
        if let Some(point) = other.first
            && self.first.is_none_or(|value| point[0] < value[0])
        {
            self.first = Some(point);
        }
        if let Some(point) = other.last
            && self.last.is_none_or(|value| point[0] > value[0])
        {
            self.last = Some(point);
        }
        if let Some(point) = other.low
            && self.low.is_none_or(|value| point[1] < value[1])
        {
            self.low = Some(point);
        }
        if let Some(point) = other.high
            && self.high.is_none_or(|value| point[1] > value[1])
        {
            self.high = Some(point);
        }
    }

    fn push(&mut self, point: [f64; 2]) {
        if !point[1].is_finite() {
            return;
        }
        if self.first.is_none_or(|p| point[0] < p[0]) {
            self.first = Some(point);
        }
        if self.last.is_none_or(|p| point[0] > p[0]) {
            self.last = Some(point);
        }
        if self.low.is_none_or(|p| point[1] < p[1]) {
            self.low = Some(point);
        }
        if self.high.is_none_or(|p| point[1] > p[1]) {
            self.high = Some(point);
        }
    }

    fn points(&self) -> impl Iterator<Item = [f64; 2]> {
        let (earlier, later) = match (self.low, self.high) {
            (Some(low), Some(high)) if low[0] > high[0] => (self.high, self.low),
            _ => (self.low, self.high),
        };
        [self.first, earlier, later, self.last]
            .into_iter()
            .flatten()
    }
}

#[derive(Clone, Default)]
struct Block {
    start: f64,
    end: f64,
    count: usize,
    extrema: Extrema,
    finite: usize,
    sum: f64,
    squares: f64,
}

impl Block {
    fn append(&mut self, other: &Self) {
        if self.count == 0 {
            self.start = other.start;
        }
        self.end = other.end;
        self.count += other.count;
        self.extrema.merge(&other.extrema);
        self.finite += other.finite;
        self.sum += other.sum;
        self.squares += other.squares;
    }
}

#[derive(Clone, Default)]
struct Channel {
    session: u64,
    start: Option<f64>,
    end: Option<f64>,
    blocks: BlockStore<Block>,
    pending: Block,
    overview: BlockStore<Block>,
    overview_pending: Block,
}

struct WindowBuckets {
    session: u64,
    start: f64,
    end: f64,
    anchor: f64,
    scale: f64,
    buckets: Vec<Extrema>,
}

#[derive(Clone, Default)]
pub struct EnvelopeCache {
    channels: HashMap<Signal, Channel>,
    prepared: HashMap<Signal, Vec<([u64; 9], Arc<Vec<[f64; 2]>>)>>,
    windows: HashMap<Signal, [Option<Arc<WindowBuckets>>; 2]>,
}

impl EnvelopeCache {
    pub fn clear(&mut self) {
        self.channels.clear();
        self.prepared.clear();
        self.windows.clear();
    }

    pub fn update(&mut self, samples: &VecDeque<Sample>, signals: &[Signal]) {
        self.retain(signals);
        self.update_selected(samples, signals);
    }

    pub fn retain(&mut self, signals: &[Signal]) {
        self.channels.retain(|signal, _| signals.contains(signal));
        self.prepared.retain(|signal, _| signals.contains(signal));
        self.windows.retain(|signal, _| signals.contains(signal));
    }

    pub fn update_selected(&mut self, samples: &VecDeque<Sample>, signals: &[Signal]) {
        let (Some(first), Some(last)) = (samples.front(), samples.back()) else {
            self.clear();
            return;
        };
        for signal in signals {
            let channel = self.channels.entry(signal.clone()).or_default();
            if channel.session != first.session
                || channel
                    .end
                    .is_some_and(|end| end > last.time || end < first.time)
                || channel.start.is_some_and(|start| start > first.time)
            {
                *channel = Channel::default();
                self.prepared.remove(signal);
                self.windows.remove(signal);
            }
            channel.session = first.session;
            channel.start = Some(first.time);
            while channel.blocks.front().is_some_and(|b| b.end < first.time) {
                channel.blocks.pop_front();
            }
            while channel.overview.front().is_some_and(|b| b.end < first.time) {
                channel.overview.pop_front();
            }
            let next = channel
                .end
                .map_or(0, |end| first_index(samples, |time| time <= end));
            let read = value_reader(signal, samples.get(next));
            for sample in samples.range(next..) {
                let pending = &mut channel.pending;
                if pending.count == 0 {
                    pending.start = sample.time;
                }
                pending.end = sample.time;
                pending.count += 1;
                let value = read(sample);
                pending.extrema.push([sample.time, value]);
                if value.is_finite() {
                    pending.finite += 1;
                    pending.sum += value;
                    pending.squares += value * value;
                }
                if pending.count == BLOCK {
                    let block = std::mem::take(pending);
                    channel.overview_pending.append(&block);
                    if channel.overview_pending.count == OVERVIEW_BLOCK {
                        channel
                            .overview
                            .push_back(std::mem::take(&mut channel.overview_pending));
                    }
                    channel.blocks.push_back(block);
                }
            }
            channel.end = Some(last.time);
        }
    }

    pub fn envelope(
        &self,
        samples: &VecDeque<Sample>,
        signal: &Signal,
        range: std::ops::Range<usize>,
        max_points: usize,
    ) -> Vec<[f64; 2]> {
        self.build_envelope(samples, signal, range, max_points, None, None)
            .0
    }

    pub fn cached_envelope(
        &mut self,
        samples: &VecDeque<Sample>,
        signal: &Signal,
        range: std::ops::Range<usize>,
        max_points: usize,
    ) -> Arc<Vec<[f64; 2]>> {
        let window = samples
            .get(range.start)
            .zip(samples.get(range.end.saturating_sub(1)))
            .map(|(first, last)| (first.time, last.time));
        self.prepare_envelope(samples, signal, range, max_points, window, true)
    }

    pub fn window_envelope(
        &mut self,
        samples: &VecDeque<Sample>,
        signal: &Signal,
        range: std::ops::Range<usize>,
        window: (f64, f64),
        max_points: usize,
    ) -> Arc<Vec<[f64; 2]>> {
        self.prepare_envelope(samples, signal, range, max_points, Some(window), false)
    }

    fn prepare_envelope(
        &mut self,
        samples: &VecDeque<Sample>,
        signal: &Signal,
        range: std::ops::Range<usize>,
        max_points: usize,
        window: Option<(f64, f64)>,
        overview: bool,
    ) -> Arc<Vec<[f64; 2]>> {
        let key = [
            samples.front().map_or(0, |s| s.session),
            samples.front().map_or(0, |s| s.time.to_bits()),
            samples.back().map_or(0, |s| s.time.to_bits()),
            range.start as u64,
            range.end as u64,
            window.map_or(0, |w| w.0.to_bits()),
            window.map_or(0, |w| w.1.to_bits()),
            max_points as u64,
            window.is_some() as u64 | ((overview as u64) << 1),
        ];
        if let Some(entries) = self.prepared.get(signal)
            && let Some((_, points)) = entries.iter().find(|(previous, _)| *previous == key)
        {
            return points.clone();
        }
        let (points, buckets) = self.build_envelope(
            samples,
            signal,
            range,
            max_points,
            window,
            self.windows
                .get(signal)
                .and_then(|windows| windows[overview as usize].as_deref()),
        );
        if let Some(buckets) = buckets {
            self.windows.entry(signal.clone()).or_default()[overview as usize] =
                Some(Arc::new(buckets));
        }
        let points = Arc::new(points);
        let entries = self.prepared.entry(signal.clone()).or_default();
        if entries.len() == 2 {
            entries.remove(0);
        }
        entries.push((key, points.clone()));
        points
    }

    fn build_envelope(
        &self,
        samples: &VecDeque<Sample>,
        signal: &Signal,
        range: std::ops::Range<usize>,
        max_points: usize,
        window: Option<(f64, f64)>,
        previous: Option<&WindowBuckets>,
    ) -> (Vec<[f64; 2]>, Option<WindowBuckets>) {
        if range.is_empty() || range.end > samples.len() || max_points < 4 {
            return (Vec::new(), None);
        }
        let Some(channel) = self.channels.get(signal) else {
            return (
                super::envelope_in(samples, signal.clone(), range, max_points),
                None,
            );
        };
        if range.len() <= max_points {
            return (
                super::envelope_in(samples, signal.clone(), range, max_points),
                None,
            );
        }
        let start = samples[range.start].time;
        let end = samples[range.end - 1].time;
        let count = max_points / 4;
        let window =
            window.filter(|(left, right)| left.is_finite() && right.is_finite() && right > left);
        let (anchor, scale) = if let Some((left, right)) = window {
            let width = 2.0_f64.powf(
                ((right - left) / count.saturating_sub(1).max(1) as f64)
                    .log2()
                    .ceil(),
            );
            ((left / width).floor() * width, 1.0 / width)
        } else {
            (start, count as f64 / (end - start).max(f64::EPSILON))
        };
        let bucket = |time: f64| (((time - anchor) * scale) as usize).min(count - 1);
        let mut buckets = vec![Extrema::default(); count];
        let mut reused = vec![false; count];
        if window.is_some()
            && let Some(previous) = previous
                .filter(|previous| previous.session == channel.session && previous.scale == scale)
        {
            let offset = (anchor - previous.anchor) * scale;
            if offset.is_finite() && offset == offset.round() {
                for index in 1..count.saturating_sub(1) {
                    let old = offset + index as f64;
                    let left = anchor + index as f64 / scale;
                    let right = anchor + (index + 1) as f64 / scale;
                    if old >= 1.0
                        && old < previous.buckets.len().saturating_sub(1) as f64
                        && start <= left
                        && previous.start <= left
                        && end >= right
                        && previous.end >= right
                    {
                        buckets[index] = previous.buckets[old as usize].clone();
                        reused[index] = true;
                    }
                }
            }
        }
        let read = value_reader(signal, samples.get(range.start));
        let blocks = if range.len() / count >= OVERVIEW_BLOCK * 2 && !channel.overview.is_empty() {
            &channel.overview
        } else {
            &channel.blocks
        };
        let first_block = blocks.partition_point(|block| block.start < start);
        let last_block = blocks
            .partition_point(|block| block.end <= end)
            .max(first_block);
        let prefix = if first_block < last_block {
            first_index(samples, |time| time < blocks[first_block].start)
        } else {
            range.end
        };
        let mut suffix = prefix;
        let mut block_index = first_block;
        let mut remaining = blocks.range(first_block..last_block);
        while let Some(block) = remaining.next() {
            let first_bucket = bucket(block.start);
            if reused[first_bucket] {
                let next_bucket = reused[first_bucket..]
                    .iter()
                    .position(|reused| !reused)
                    .map_or(count, |offset| first_bucket + offset);
                let next_block = blocks
                    .partition_point(|block| bucket(block.end) < next_bucket)
                    .min(last_block);
                if next_block > block_index {
                    suffix += (next_block - block_index) * block.count;
                    block_index = next_block;
                    remaining = blocks.range(next_block..last_block);
                    continue;
                }
            }
            if first_bucket == bucket(block.end) {
                if !reused[first_bucket] {
                    buckets[first_bucket].merge(&block.extrema);
                }
            } else {
                let mut append = |block: &Block, offset: usize| {
                    let first = bucket(block.start);
                    if first == bucket(block.end) {
                        if !reused[first] {
                            buckets[first].merge(&block.extrema);
                        }
                    } else {
                        for sample in samples.range(offset..offset + block.count) {
                            let index = bucket(sample.time);
                            if !reused[index] {
                                buckets[index].push([sample.time, read(sample)]);
                            }
                        }
                    }
                };
                if block.count > BLOCK {
                    let first = channel
                        .blocks
                        .partition_point(|fine| fine.start < block.start);
                    let last = first + block.count / BLOCK;
                    for (index, fine) in channel.blocks.range(first..last).enumerate() {
                        append(fine, suffix + index * BLOCK);
                    }
                } else {
                    append(block, suffix);
                }
            }
            suffix += block.count;
            block_index += 1;
        }
        for sample in samples
            .range(range.start..prefix)
            .chain(samples.range(suffix..range.end))
        {
            let index = bucket(sample.time);
            if !reused[index] {
                buckets[index].push([sample.time, read(sample)]);
            }
        }
        let mut points: Vec<_> = buckets.iter().flat_map(Extrema::points).collect();
        points.dedup_by(|a, b| a[0] == b[0]);
        let cached = window.map(|_| WindowBuckets {
            session: channel.session,
            start,
            end,
            anchor,
            scale,
            buckets,
        });
        (points, cached)
    }

    pub fn statistics(
        &self,
        samples: &VecDeque<Sample>,
        signal: &Signal,
        range: std::ops::Range<usize>,
    ) -> crate::Statistics {
        if range.is_empty() || range.end > samples.len() {
            return crate::Statistics::default();
        }
        let Some(channel) = self.channels.get(signal) else {
            return crate::statistics(samples.range(range).map(|sample| signal.value(sample)));
        };
        let start = samples[range.start].time;
        let end = samples[range.end - 1].time;
        let mut total = crate::Statistics::default();
        let read = value_reader(signal, samples.get(range.start));
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        let mut covered = None;
        let first_block = channel.blocks.partition_point(|block| block.start < start);
        let last_block = channel
            .blocks
            .partition_point(|block| block.end <= end)
            .max(first_block);
        for block in channel.blocks.range(first_block..last_block) {
            total.count += block.finite;
            total.mean += block.sum;
            total.rms += block.squares;
            if let Some(point) = block.extrema.low {
                low = low.min(point[1]);
            }
            if let Some(point) = block.extrema.high {
                high = high.max(point[1]);
            }
            covered = Some((covered.map_or(block.start, |(first, _)| first), block.end));
        }
        let (prefix, suffix) = covered.map_or((range.end, range.end), |(first, last)| {
            (
                first_index(samples, |time| time < first),
                first_index(samples, |time| time <= last),
            )
        });
        for sample in samples
            .range(range.start..prefix)
            .chain(samples.range(suffix..range.end))
        {
            let value = read(sample);
            if value.is_finite() {
                total.count += 1;
                total.mean += value;
                total.rms += value * value;
                low = low.min(value);
                high = high.max(value);
            }
        }
        if total.count > 0 {
            total.mean /= total.count as f64;
            total.rms = (total.rms / total.count as f64).sqrt();
            total.peak_to_peak = high - low;
        }
        total
    }
}


