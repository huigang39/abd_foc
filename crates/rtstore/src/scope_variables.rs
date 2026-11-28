//! Variable streams accompany a .scope capture. The established fixed-channel
//! file remains compatible; variable names and types are saved once per capture.
use rtcore::{MemoryVariable, Sample, VariableReading};
use std::{
    collections::BTreeMap,
    fs::{File, OpenOptions},
    io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

fn fail(e: impl std::fmt::Display) -> String {
    format!("变量历史读写失败：{e}")
}
fn manifest(path: &Path) -> PathBuf {
    path.with_extension("scope.variables.json")
}
fn stream(path: &Path, id: u64) -> PathBuf {
    path.with_extension(format!("scope.variable-{id:016x}"))
}

#[derive(Default)]
pub(super) struct Writer {
    variables: Vec<(Arc<MemoryVariable>, BufWriter<File>)>,
}
impl Writer {
    pub fn append(&mut self, path: &Path, sample: &Sample) -> Result<(), String> {
        let mut changed = false;
        for reading in sample.variables.iter() {
            if self
                .variables
                .iter()
                .any(|(v, _)| v.id == reading.variable.id)
            {
                continue;
            }
            if self.variables.len() >= 1024 {
                return Err("本次记录已达到变量数量上限，请重新连接开始新记录。".into());
            }
            let file = OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(stream(path, reading.variable.id))
                .map_err(fail)?;
            self.variables
                .push((reading.variable.clone(), BufWriter::new(file)));
            changed = true;
        }
        if changed {
            let metadata: Vec<_> = self.variables.iter().map(|(v, _)| v.as_ref()).collect();
            crate::atomic::write_atomic(
                &manifest(path),
                &serde_json::to_vec(&metadata).map_err(fail)?,
            )?;
        }
        for (variable, writer) in &mut self.variables {
            let value = sample
                .variables
                .iter()
                .find(|r| r.variable.id == variable.id)
                .map_or(f64::NAN, |r| r.value);
            writer.write_all(&sample.time.to_le_bytes()).map_err(fail)?;
            writer.write_all(&value.to_le_bytes()).map_err(fail)?;
        }
        Ok(())
    }
    pub fn flush(&mut self, sync: bool) -> Result<(), String> {
        for (_, writer) in &mut self.variables {
            writer.flush().map_err(fail)?;
            if sync {
                writer.get_ref().sync_all().map_err(fail)?;
            }
        }
        Ok(())
    }
}
struct Stream {
    variable: Arc<MemoryVariable>,
    reader: BufReader<File>,
    count: u64,
    next: u64,
}
fn open(path: &Path) -> Result<Vec<Stream>, String> {
    let meta = manifest(path);
    let file = match File::open(&meta) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(fail(e)),
    };
    if file.metadata().map_err(fail)?.len() > 1_048_576 {
        return Err("变量目录过大。".into());
    }
    let variables: Vec<MemoryVariable> = serde_json::from_reader(file).map_err(fail)?;
    if variables.len() > 1024 {
        return Err("变量目录过大。".into());
    }
    variables
        .into_iter()
        .map(|variable| {
            let file = File::open(stream(path, variable.id)).map_err(fail)?;
            let count = file.metadata().map_err(fail)?.len() / 16;
            Ok(Stream {
                variable: Arc::new(variable),
                reader: BufReader::new(file),
                count,
                next: 0,
            })
        })
        .collect()
}
impl Stream {
    fn point(&mut self, index: u64) -> Result<(f64, f64), String> {
        if index != self.next {
            self.reader
                .seek(SeekFrom::Start(index * 16))
                .map_err(fail)?;
        }
        self.next = index + 1;
        let mut bytes = [0; 16];
        self.reader.read_exact(&mut bytes).map_err(fail)?;
        let point = (
            f64::from_le_bytes(bytes[..8].try_into().unwrap()),
            f64::from_le_bytes(bytes[8..].try_into().unwrap()),
        );
        if !point.0.is_finite() || point.0 < 0.0 {
            return Err("变量历史时间戳无效。".into());
        }
        Ok(point)
    }
    fn search(&mut self, time: f64, inclusive: bool) -> Result<u64, String> {
        let (mut lo, mut hi) = (0, self.count);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let t = self.point(mid)?.0;
            if t < time || (inclusive && t == time) {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        Ok(lo)
    }
    fn window(&mut self, range: (f64, f64), budget: usize) -> Result<Vec<(f64, f64)>, String> {
        let start = self.search(range.0, false)?;
        let end = self.search(range.1, true)?;
        if end - start <= budget as u64 {
            return (start..end).map(|i| self.point(i)).collect();
        }
        let buckets = (budget / 4).max(1);
        let stride = (end - start).div_ceil(buckets as u64);
        let mut points = Vec::new();
        let mut index = start;
        while index < end {
            let stop = (index + stride).min(end);
            let first = self.point(index)?;
            let mut last = first;
            let mut low = first;
            let mut high = first;
            for i in index + 1..stop {
                let p = self.point(i)?;
                last = p;
                if p.1.is_finite() {
                    if !low.1.is_finite() || p.1 < low.1 {
                        low = p;
                    }
                    if !high.1.is_finite() || p.1 > high.1 {
                        high = p;
                    }
                }
            }
            points.extend([first, low, high, last]);
            index = stop;
        }
        points.sort_by(|a, b| a.0.total_cmp(&b.0));
        points.dedup_by(|a, b| a.0 == b.0);
        Ok(points)
    }
}

pub(super) fn attach_window(
    path: &Path,
    samples: &mut Vec<Sample>,
    range: (f64, f64),
    budget: usize,
) -> Result<(), String> {
    let mut streams = open(path)?;
    if streams.is_empty() {
        return Ok(());
    }
    let session = samples.first().map_or(0, |s| s.session);
    let mut merged: BTreeMap<u64, Sample> = std::mem::take(samples)
        .into_iter()
        .map(|s| (s.time.to_bits(), s))
        .collect();
    for stream in &mut streams {
        for (time, value) in stream.window(range, budget.clamp(4, 100_000))? {
            let sample = merged.entry(time.to_bits()).or_insert_with(|| Sample {
                session,
                time,
                iq_a: f64::NAN,
                speed_rpm: f64::NAN,
                bus_v: f64::NAN,
                target_rpm: f64::NAN,
                ..Default::default()
            });
            let mut readings = sample.variables.to_vec();
            readings.push(VariableReading {
                variable: stream.variable.clone(),
                value,
            });
            sample.variables = readings.into();
        }
    }
    *samples = merged.into_values().collect();
    Ok(())
}

type StreamCursor = (Stream, u64, Option<(f64, f64)>);
pub(super) struct Cursor {
    streams: Vec<StreamCursor>,
}
impl Cursor {
    pub fn open(path: &Path, start: f64) -> Result<Self, String> {
        let mut streams = Vec::new();
        for mut stream in open(path)? {
            let index = stream.search(start, false)?;
            let next = if index < stream.count {
                Some(stream.point(index)?)
            } else {
                None
            };
            streams.push((stream, index, next));
        }
        Ok(Self { streams })
    }
    pub fn attach(&mut self, sample: &mut Sample) -> Result<(), String> {
        let mut readings = Vec::new();
        for (stream, index, next) in &mut self.streams {
            while next.is_some_and(|p| p.0 < sample.time) {
                *index += 1;
                *next = if *index < stream.count {
                    Some(stream.point(*index)?)
                } else {
                    None
                };
            }
            if let Some((time, value)) = *next
                && time == sample.time
            {
                readings.push(VariableReading {
                    variable: stream.variable.clone(),
                    value,
                });
            }
        }
        sample.variables = readings.into();
        Ok(())
    }
}
