use super::*;
const MAGIC: &[u8; 8] = b"ABDSMI01";
const HEADER: u64 = 16;
const BLOCK: u64 = 1024;
const SUMMARY: usize = CHANNELS.len() * 2 + 2;

#[derive(Clone, Debug)]
pub struct Metadata {
    pub path: PathBuf,
    pub count: u64,
    pub start: f64,
    pub end: f64,
    pub sample_hz: f64,
}
pub struct Window {
    pub meta: Metadata,
    pub frames: Vec<Frame>,
    pub raw_count: u64,
    pub spectrum: Vec<Frame>,
}
#[derive(Clone)]
struct Envelope {
    first: Option<Frame>,
    last: Option<Frame>,
    low: [Option<Frame>; CHANNELS.len()],
    high: [Option<Frame>; CHANNELS.len()],
}
impl Default for Envelope {
    fn default() -> Self {
        Self {
            first: None,
            last: None,
            low: [const { None }; CHANNELS.len()],
            high: [const { None }; CHANNELS.len()],
        }
    }
}
impl Envelope {
    fn push(&mut self, frame: &Frame) {
        if self.first.as_ref().is_none_or(|s| frame.time < s.time) {
            self.first = Some(frame.clone());
        }
        if self.last.as_ref().is_none_or(|s| frame.time > s.time) {
            self.last = Some(frame.clone());
        }
        for (i, &value) in frame.values.iter().enumerate() {
            if !value.is_finite() {
                continue;
            }
            if self.low[i].as_ref().is_none_or(|s| value < s.values[i]) {
                self.low[i] = Some(frame.clone());
            }
            if self.high[i].as_ref().is_none_or(|s| value > s.values[i]) {
                self.high[i] = Some(frame.clone());
            }
        }
    }
    fn rows(&self) -> Vec<Frame> {
        let Some(first) = &self.first else {
            return Vec::new();
        };
        let mut rows = vec![first.clone(), self.last.as_ref().unwrap_or(first).clone()];
        for i in 0..CHANNELS.len() {
            rows.push(self.low[i].as_ref().unwrap_or(first).clone());
            rows.push(self.high[i].as_ref().unwrap_or(first).clone());
        }
        rows
    }
}
struct Level {
    writer: BufWriter<File>,
    pending: Envelope,
    children: u64,
}
pub(super) struct IndexWriter {
    path: PathBuf,
    levels: Vec<Level>,
}
fn level_path(path: &Path, level: usize) -> PathBuf {
    path.with_extension(format!("simtrace.l{level}"))
}
impl IndexWriter {
    pub(super) fn new(path: PathBuf) -> Self {
        Self {
            path,
            levels: Vec::new(),
        }
    }
    pub(super) fn append(&mut self, frame: &Frame) -> Result<(), String> {
        let mut rows = vec![frame.clone()];
        let mut level = 0;
        loop {
            if self.levels.len() == level {
                let mut writer = BufWriter::new(
                    OpenOptions::new()
                        .create_new(true)
                        .write(true)
                        .open(level_path(&self.path, level + 1))
                        .map_err(fail)?,
                );
                writer.write_all(MAGIC).map_err(fail)?;
                writer
                    .write_all(&(CHANNELS.len() as u32).to_le_bytes())
                    .map_err(fail)?;
                writer
                    .write_all(&((level + 1) as u32).to_le_bytes())
                    .map_err(fail)?;
                self.levels.push(Level {
                    writer,
                    pending: Envelope::default(),
                    children: 0,
                });
            }
            let state = &mut self.levels[level];
            for frame in &rows {
                state.pending.push(frame);
            }
            state.children += 1;
            if state.children < BLOCK {
                break;
            }
            rows = state.pending.rows();
            for frame in &rows {
                state.writer.write_all(&encode(frame)).map_err(fail)?;
            }
            state.pending = Envelope::default();
            state.children = 0;
            level += 1;
        }
        Ok(())
    }
    pub(super) fn flush(&mut self) -> Result<(), String> {
        for level in &mut self.levels {
            level.writer.flush().map_err(fail)?;
        }
        Ok(())
    }
}
fn metadata(path: &Path, capture: &mut Capture) -> Result<Metadata, String> {
    if capture.rows == 0 {
        return Err("仿真记录还没有数据。".into());
    }
    capture.seek(0)?;
    let start = capture.read_frame()?.unwrap().time;
    capture.seek(capture.rows - 1)?;
    let end = capture.read_frame()?.unwrap().time;
    Ok(Metadata {
        path: path.to_owned(),
        count: capture.rows,
        start,
        end,
        sample_hz: capture.config.sample_hz(),
    })
}
pub fn inspect(path: &Path) -> Result<Metadata, String> {
    metadata(path, &mut Capture::open(path)?)
}
fn search(capture: &mut Capture, time: f64, inclusive: bool) -> Result<u64, String> {
    let (mut low, mut high) = (0, capture.rows);
    while low < high {
        let mid = low + (high - low) / 2;
        capture.seek(mid)?;
        let frame = capture.read_frame()?.unwrap();
        if frame.time < time || (inclusive && frame.time == time) {
            low = mid + 1;
        } else {
            high = mid;
        }
    }
    Ok(low)
}
fn open_level(path: &Path, level: usize) -> Option<(BufReader<File>, u64)> {
    let mut reader = BufReader::new(File::open(level_path(path, level)).ok()?);
    let length = reader.get_ref().metadata().ok()?.len();
    let mut header = [0; HEADER as usize];
    reader.read_exact(&mut header).ok()?;
    if &header[..8] != MAGIC
        || u32::from_le_bytes(header[8..12].try_into().ok()?) != CHANNELS.len() as u32
        || u32::from_le_bytes(header[12..].try_into().ok()?) != level as u32
    {
        return None;
    }
    Some((reader, (length - HEADER) / (ROW * SUMMARY) as u64))
}

pub fn read_window(
    path: &Path,
    range: (f64, f64),
    budget: usize,
    fft_points: usize,
) -> Result<Window, String> {
    if !range.0.is_finite() || !range.1.is_finite() || range.0 > range.1 || fft_points > 65_536 {
        return Err("仿真历史读取范围或 FFT 点数无效。".into());
    }
    let mut capture = Capture::open(path)?;
    let meta = metadata(path, &mut capture)?;
    let start = search(&mut capture, range.0, false)?;
    let end = search(&mut capture, range.1, true)?;
    let raw_count = end - start;
    let budget = budget.clamp(SUMMARY, 100_000);
    let mut frames = Vec::new();
    if raw_count <= budget as u64 {
        capture.seek(start)?;
        for _ in start..end {
            frames.push(capture.read_frame()?.unwrap());
        }
    } else {
        let mut levels = Vec::new();
        let mut stride = BLOCK;
        for level in 1..=6 {
            let Some((reader, count)) = open_level(path, level) else {
                break;
            };
            levels.push((reader, count, stride));
            let Some(next) = stride.checked_mul(BLOCK) else {
                break;
            };
            stride = next;
        }
        let mut buckets = vec![Envelope::default(); budget / SUMMARY];
        let bucket_count = buckets.len() as u64;
        let mut index = start;
        capture.seek(start)?;
        for (number, bucket) in buckets.iter_mut().enumerate() {
            let bucket_end = start + raw_count * (number as u64 + 1) / bucket_count;
            while index < bucket_end {
                let selected = levels
                    .iter()
                    .enumerate()
                    .rev()
                    .find(|(_, (_, count, stride))| {
                        index.is_multiple_of(*stride)
                            && bucket_end - index >= *stride
                            && index / stride < *count
                    })
                    .map(|(i, _)| i);
                if let Some(level) = selected {
                    let (reader, _, stride) = &mut levels[level];
                    reader
                        .seek(SeekFrom::Start(
                            HEADER + index / *stride * (SUMMARY * ROW) as u64,
                        ))
                        .map_err(fail)?;
                    for _ in 0..SUMMARY {
                        bucket.push(&decode(reader)?);
                    }
                    index += *stride;
                    capture.seek(index)?;
                } else {
                    bucket.push(&capture.read_frame()?.unwrap());
                    index += 1;
                }
            }
        }
        frames = buckets.iter().flat_map(Envelope::rows).collect();
        frames.sort_by(|a, b| a.time.total_cmp(&b.time));
        frames.dedup_by(|a, b| a.time == b.time);
    }
    let mut spectrum = Vec::new();
    if fft_points > 0 {
        let first = start.max(end.saturating_sub(fft_points as u64));
        capture.seek(first)?;
        for _ in first..end {
            spectrum.push(capture.read_frame()?.unwrap());
        }
    }
    Ok(Window {
        meta,
        frames,
        raw_count,
        spectrum,
    })
}


