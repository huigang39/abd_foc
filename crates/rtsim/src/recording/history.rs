//! Multiresolution extrema index. Raw records remain the source of truth for zooming and FFT.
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
/// Read a bounded display envelope of the entire requested interval, plus raw FFT samples.
/// Missing indexes (including older recordings) fall back to reading the original rows.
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
                // Only use an index block wholly contained in this display bucket;
                // otherwise its extrema could hide a peak on one side of the boundary.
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

#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            Self(std::env::temp_dir().join(format!(
                    "abd-sim-history-{}-{}",
                    std::process::id(),
                    SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap()
                        .as_nanos()
                )))
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn full_history_preserves_old_peaks_and_zoom_and_fft_read_raw_samples() {
        let dir = Fixture::new();
        let mut recorder = Recorder::create(&dir.0, &Config::default()).unwrap();
        let count = BLOCK * BLOCK + 123;
        for base in (0..count).step_by(512) {
            let frames: Vec<_> = (base..(base + 512).min(count))
                .map(|i| {
                    let mut values = [0.0; CHANNELS.len()];
                    values[6] = if i == 12_345 {
                        999.0
                    } else if i == 12_346 {
                        -777.0
                    } else {
                        0.0
                    };
                    values[12] = (std::f64::consts::TAU * 64.0 * i as f64 / 1024.0).sin();
                    values[21] = f64::NAN;
                    Frame {
                        time: i as f64 / 1024.0,
                        values,
                    }
                })
                .collect();
            recorder.append(&frames).unwrap();
        }
        recorder.flush().unwrap();
        let path = recorder.path.clone();
        drop(recorder);
        assert!(level_path(&path, 2).exists());
        let meta = inspect(&path).unwrap();
        assert_eq!(meta.count, count);
        let window = read_window(&path, (meta.start, meta.end), 76, 8192).unwrap();
        assert_eq!(window.raw_count, count);
        assert!(window.frames.len() <= 76);
        assert_eq!(window.frames.first().unwrap().time, 0.0);
        assert_eq!(window.frames.last().unwrap().time, meta.end);
        assert!(window.frames.iter().any(|f| f.values[6] == 999.0));
        assert!(window.frames.iter().any(|f| f.values[6] == -777.0));
        assert!(window.frames.iter().all(|f| f.values[21].is_nan()));
        assert_eq!(window.spectrum.len(), 8192);
        assert!(
            window
                .spectrum
                .windows(2)
                .all(|p| (p[1].time - p[0].time - 1.0 / 1024.0).abs() < 1e-10)
        );
        let zoom = read_window(&path, (12_344.0 / 1024.0, 12_347.0 / 1024.0), 6000, 0).unwrap();
        assert_eq!(zoom.raw_count, 4);
        assert_eq!(zoom.frames.len(), 4);
        assert_eq!(zoom.frames[1].values[6], 999.0);
        assert_eq!(zoom.frames[2].values[6], -777.0);
        let partial = read_window(&path, (12_345.0 / 1024.0, 90_000.0 / 1024.0), 152, 0).unwrap();
        assert_eq!(partial.frames.first().unwrap().time, 12_345.0 / 1024.0);
        assert!(
            partial
                .frames
                .iter()
                .all(|f| f.time >= 12_345.0 / 1024.0 && f.time <= 90_000.0 / 1024.0)
        );
    }
    #[test]
    fn old_recordings_without_indexes_and_growing_records_are_readable() {
        let dir = Fixture::new();
        let mut recorder = Recorder::create(&dir.0, &Config::default()).unwrap();
        let frames: Vec<_> = (0..3000)
            .map(|i| Frame {
                time: i as f64,
                values: [i as f64; CHANNELS.len()],
            })
            .collect();
        recorder.append(&frames[..1500]).unwrap();
        recorder.flush().unwrap();
        assert_eq!(inspect(&recorder.path).unwrap().count, 1500);
        recorder.append(&frames[1500..]).unwrap();
        recorder.flush().unwrap();
        let path = recorder.path.clone();
        drop(recorder);
        let indexed = read_window(&path, (0.0, 2999.0), 152, 0).unwrap();
        fs::remove_file(level_path(&path, 1)).unwrap();
        let raw = read_window(&path, (0.0, 2999.0), 152, 0).unwrap();
        assert_eq!(raw.raw_count, 3000);
        assert_eq!(
            raw.frames.iter().map(|f| f.time).collect::<Vec<_>>(),
            indexed.frames.iter().map(|f| f.time).collect::<Vec<_>>()
        );
        assert_eq!(raw.frames.last().unwrap().time, 2999.0);
    }
}
