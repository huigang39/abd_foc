use abd_core::Sample;
use abd_core::scope::Signal;
use std::{
    fs::{self, File, OpenOptions},
    io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    thread::{self, JoinHandle},
};

const MAGIC: &[u8; 8] = b"ABDSCP01";
const LEGACY_MAGIC: &[u8; 8] = b"ADBSCP01";
const HEADER: u64 = 16;
const CHANNELS: usize = Signal::ALL.len();
const ROW: usize = (CHANNELS + 4) * 8;
const SUMMARY: usize = CHANNELS * 2 + 2;
const BLOCK: u64 = 1024;

#[derive(Clone, Debug)]
pub struct ScopeMeta {
    pub path: PathBuf,
    pub count: u64,
    pub start: f64,
    pub end: f64,
    pub time_origin_unix_s: Option<f64>,
}

pub fn sample_time_origin(sample: &Sample) -> Option<f64> {
    let now = std::time::Instant::now();
    let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs_f64();
    let age = sample.captured_at.map_or(0.0, |at| now.saturating_duration_since(at).as_secs_f64());
    let origin = unix - age - sample.time;
    origin.is_finite().then_some(origin)
}

#[derive(serde::Serialize, serde::Deserialize)]
struct ScopeClock {
    version: u32,
    time_origin_unix_s: f64,
}

fn read_clock(path: &Path) -> Result<Option<f64>, String> {
    let file = match File::open(path.with_extension("scope.time.json")) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(fail(error)),
    };
    let clock: ScopeClock = serde_json::from_reader(file).map_err(fail)?;
    if clock.version != 1 || !clock.time_origin_unix_s.is_finite() {
        return Err("波形时间信息无效。".into());
    }
    Ok(Some(clock.time_origin_unix_s))
}

#[derive(Clone)]
struct Envelope {
    first: Option<Sample>,
    last: Option<Sample>,
    low: [Option<Sample>; CHANNELS],
    high: [Option<Sample>; CHANNELS],
}

impl Default for Envelope {
    fn default() -> Self {
        Self {
            first: None,
            last: None,
            low: [const { None }; CHANNELS],
            high: [const { None }; CHANNELS],
        }
    }
}

impl Envelope {
    fn push(&mut self, sample: &Sample) {
        if self.first.as_ref().is_none_or(|s| sample.time < s.time) {
            self.first = Some(sample.clone());
        }
        if self.last.as_ref().is_none_or(|s| sample.time > s.time) {
            self.last = Some(sample.clone());
        }
        for (i, signal) in Signal::ALL.iter().enumerate() {
            let value = signal.value(&sample);
            if !value.is_finite() {
                continue;
            }
            if self.low[i].as_ref().is_none_or(|s| value < signal.value(s)) {
                self.low[i] = Some(sample.clone());
            }
            if self.high[i]
                .as_ref()
                .is_none_or(|s| value > signal.value(s))
            {
                self.high[i] = Some(sample.clone());
            }
        }
    }
    fn rows(&self) -> Vec<Sample> {
        let Some(first) = self.first.as_ref() else {
            return Vec::new();
        };
        let mut rows = vec![first.clone(), self.last.as_ref().unwrap_or(first).clone()];
        for i in 0..CHANNELS {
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

pub struct ScopeWriter {
    variables: crate::store::scope_variables::Writer,
    raw: BufWriter<File>,
    levels: Vec<Level>,
    meta: ScopeMeta,
    pending_sync: Option<JoinHandle<Result<(), String>>>,
}

fn fail(error: impl std::fmt::Display) -> String {
    format!("波形文件读写失败：{error}")
}
fn level_path(path: &Path, level: usize) -> PathBuf {
    path.with_extension(format!("scope.l{level}"))
}

fn create_file(path: &Path, level: u32) -> Result<BufWriter<File>, String> {
    let mut writer = BufWriter::new(
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(fail)?,
    );
    writer.write_all(MAGIC).map_err(fail)?;
    writer
        .write_all(&(CHANNELS as u32).to_le_bytes())
        .map_err(fail)?;
    writer.write_all(&level.to_le_bytes()).map_err(fail)?;
    Ok(writer)
}

fn encode(sample: &Sample) -> [u8; ROW] {
    let mut bytes = [0; ROW];
    bytes[0..8].copy_from_slice(&sample.session.to_le_bytes());
    bytes[8..16].copy_from_slice(&sample.time.to_le_bytes());
    bytes[16..24].copy_from_slice(&(sample.device_sequence as u64).to_le_bytes());
    bytes[24..32].copy_from_slice(&(sample.device_time_us as u64).to_le_bytes());
    for (i, signal) in Signal::ALL.iter().enumerate() {
        bytes[32 + i * 8..40 + i * 8].copy_from_slice(&signal.value(sample).to_le_bytes());
    }
    bytes
}

fn read_row(reader: &mut ScopeFile) -> Result<Sample, String> {
    let mut bytes = [0; ROW];
    let row_bytes = reader.row_bytes() as usize;
    reader.reader.read_exact(&mut bytes[..row_bytes]).map_err(fail)?;
    let mut sample = Sample {
        session: u64::from_le_bytes(bytes[0..8].try_into().unwrap()),
        time: f64::from_le_bytes(bytes[8..16].try_into().unwrap()),
        device_sequence: u64::from_le_bytes(bytes[16..24].try_into().unwrap()) as u32,
        device_time_us: u64::from_le_bytes(bytes[24..32].try_into().unwrap()) as u32,
        ..Default::default()
    };
    if !sample.time.is_finite() || sample.time < 0.0 {
        return Err("波形文件时间戳无效。".into());
    }
    for (i, signal) in Signal::ALL.iter().take(reader.channels).enumerate() {
        signal.assign(
            &mut sample,
            f64::from_le_bytes(bytes[32 + i * 8..40 + i * 8].try_into().unwrap()),
        );
    }
    Ok(sample)
}

struct ScopeFile {
    reader: BufReader<File>,
    channels: usize,
}

impl ScopeFile {
    fn row_bytes(&self) -> u64 { (self.channels as u64 + 4) * 8 }
    fn summary(&self) -> usize { self.channels * 2 + 2 }
    fn seek_row(&mut self, row: u64) -> Result<(), String> {
        self.reader.seek(SeekFrom::Start(HEADER + row * self.row_bytes())).map_err(fail)?;
        Ok(())
    }
}

fn open_file(path: &Path, level: u32) -> Result<(ScopeFile, u64), String> {
    let mut reader = BufReader::new(File::open(path).map_err(fail)?);
    let mut header = [0; HEADER as usize];
    reader.read_exact(&mut header).map_err(fail)?;
    let channels = u32::from_le_bytes(header[8..12].try_into().unwrap()) as usize;
    if (&header[..8] != MAGIC && &header[..8] != LEGACY_MAGIC)
        || !(14..=CHANNELS).contains(&channels)
        || u32::from_le_bytes(header[12..16].try_into().unwrap()) != level
    {
        return Err("波形文件格式不兼容。".into());
    }
    let rows = (reader.get_ref().metadata().map_err(fail)?.len() - HEADER) / ((channels as u64 + 4) * 8);
    Ok((ScopeFile { reader, channels }, rows))
}

impl ScopeWriter {
    pub fn create(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(fail)?;
        }
        Ok(Self {
            raw: create_file(path, 0)?,
            variables: Default::default(),
            levels: Vec::new(),
            pending_sync: None,
            meta: ScopeMeta {
                path: path.to_owned(),
                count: 0,
                start: 0.0,
                end: 0.0,
                time_origin_unix_s: None,
            },
        })
    }
    pub fn append(&mut self, sample: Sample) -> Result<(), String> {
        if !sample.time.is_finite()
            || sample.time < 0.0
            || (self.meta.count > 0 && sample.time <= self.meta.end)
        {
            return Err("波形时间戳没有递增，记录已停止。".into());
        }
        self.variables.append(&self.meta.path, &sample)?;
        self.raw.write_all(&encode(&sample)).map_err(fail)?;
        if self.meta.count == 0 {
            self.meta.start = sample.time;
            self.meta.time_origin_unix_s = sample_time_origin(&sample);
            if let Some(time_origin_unix_s) = self.meta.time_origin_unix_s {
                let file = File::create(self.meta.path.with_extension("scope.time.json")).map_err(fail)?;
                serde_json::to_writer(&file, &ScopeClock { version: 1, time_origin_unix_s }).map_err(fail)?;
                file.sync_all().map_err(fail)?;
            }
        }
        self.meta.count += 1;
        self.meta.end = sample.time;
        let mut rows: Option<Vec<Sample>> = None;
        let mut level = 0;
        loop {
            if level == self.levels.len() {
                self.levels.push(Level {
                    writer: create_file(
                        &level_path(&self.meta.path, level + 1),
                        (level + 1) as u32,
                    )?,
                    pending: Envelope::default(),
                    children: 0,
                });
            }
            let state = &mut self.levels[level];
            if let Some(rows) = &rows {
                for sample in rows {
                    state.pending.push(sample);
                }
            } else {
                state.pending.push(&sample);
            }
            state.children += 1;
            if state.children < BLOCK {
                break;
            }
            let summary = state.pending.rows();
            for sample in &summary {
                state.writer.write_all(&encode(sample)).map_err(fail)?;
            }
            rows = Some(summary);
            state.pending = Envelope::default();
            state.children = 0;
            level += 1;
        }
        Ok(())
    }
    pub fn flush(&mut self) -> Result<ScopeMeta, String> {
        self.finish_sync(false)?;
        self.variables.flush(false)?;
        self.raw.flush().map_err(fail)?;
        for level in &mut self.levels {
            level.writer.flush().map_err(fail)?;
        }
        Ok(self.meta.clone())
    }
    pub fn sync(&mut self) -> Result<(), String> {
        self.finish_sync(true)?;
        self.flush()?;
        self.variables.flush(true)?;
        self.raw.get_ref().sync_all().map_err(fail)?;
        for level in &self.levels {
            level.writer.get_ref().sync_all().map_err(fail)?;
        }
        Ok(())
    }

    fn finish_sync(&mut self, wait: bool) -> Result<(), String> {
        if self
            .pending_sync
            .as_ref()
            .is_some_and(|job| wait || job.is_finished())
        {
            self.pending_sync
                .take()
                .unwrap()
                .join()
                .map_err(|_| "波形文件同步任务意外退出。".to_owned())??;
        }
        Ok(())
    }

    pub fn sync_background(&mut self) -> Result<(), String> {
        self.flush()?;
        if self.pending_sync.is_some() {
            return Ok(());
        }
        let mut handles = vec![self.raw.get_ref().try_clone().map_err(fail)?];
        self.variables.sync_handles(&mut handles)?;
        for level in &self.levels {
            handles.push(level.writer.get_ref().try_clone().map_err(fail)?);
        }
        self.pending_sync = Some(
            thread::Builder::new()
                .name("scope-durability".into())
                .spawn(move || {
                    for handle in handles {
                        handle.sync_all().map_err(fail)?;
                    }
                    Ok(())
                })
                .map_err(fail)?,
        );
        Ok(())
    }
}

impl Drop for ScopeWriter {
    fn drop(&mut self) {
        let _ = self.sync();
    }
}

pub fn inspect(path: &Path) -> Result<ScopeMeta, String> {
    let (mut reader, count) = open_file(path, 0)?;
    if count == 0 {
        return Err("波形文件还没有数据。".into());
    }
    let first = read_row(&mut reader)?;
    reader.seek_row(count - 1)?;
    let last = read_row(&mut reader)?;
    Ok(ScopeMeta {
        path: path.to_owned(),
        count,
        start: first.time,
        end: last.time,
        time_origin_unix_s: read_clock(path)?,
    })
}

fn search(
    reader: &mut ScopeFile,
    count: u64,
    time: f64,
    inclusive: bool,
) -> Result<u64, String> {
    let (mut low, mut high) = (0, count);
    while low < high {
        let mid = low + (high - low) / 2;
        reader.seek_row(mid)?;
        let sample = read_row(reader)?;
        if sample.time < time || (inclusive && sample.time == time) {
            low = mid + 1;
        } else {
            high = mid;
        }
    }
    Ok(low)
}

pub fn window_count(path: &Path, range: (f64, f64)) -> Result<u64, String> {
    if !range.0.is_finite() || !range.1.is_finite() || range.0 > range.1 {
        return Err("波形时间范围无效。".into());
    }
    let (mut reader, count) = open_file(path, 0)?;
    Ok(search(&mut reader, count, range.1, true)? - search(&mut reader, count, range.0, false)?)
}

pub fn read_statistics(
    path: &Path,
    range: (f64, f64),
    envelope_samples: &[Sample],
) -> Result<std::collections::HashMap<Signal, abd_core::scope::Statistics>, String> {
    if !range.0.is_finite() || !range.1.is_finite() || range.0 > range.1 {
        return Err("波形时间范围无效。".into());
    }
    let (mut reader, total_count) = open_file(path, 0)?;
    let start = search(&mut reader, total_count, range.0, false)?;
    let end = search(&mut reader, total_count, range.1, true)?;
    let mut out = std::collections::HashMap::new();
    if start >= end {
        return Ok(out);
    }
    let span = end - start;
    let step = (span / 65_536).max(1);
    let channels = reader.channels.min(CHANNELS);
    let row_bytes = reader.row_bytes() as usize;
    let mut sums = [0.0_f64; CHANNELS];
    let mut sq_sums = [0.0_f64; CHANNELS];
    let mut mins = [f64::INFINITY; CHANNELS];
    let mut maxs = [f64::NEG_INFINITY; CHANNELS];
    let mut lasts = [f64::NAN; CHANNELS];
    let mut counts = [0usize; CHANNELS];
    for sample in envelope_samples {
        if sample.time < range.0 || sample.time > range.1 {
            continue;
        }
        for (i, signal) in Signal::ALL.iter().take(channels).enumerate() {
            let v = signal.value(sample);
            if v.is_finite() {
                mins[i] = mins[i].min(v);
                maxs[i] = maxs[i].max(v);
            }
        }
    }
    let mut bytes = [0u8; ROW];
    if step == 1 {
        reader.seek_row(start)?;
    }
    let mut row = start;
    while row < end {
        if step > 1 {
            reader.seek_row(row)?;
        }
        reader.reader.read_exact(&mut bytes[..row_bytes]).map_err(fail)?;
        for i in 0..channels {
            let v = f64::from_le_bytes(bytes[32 + i * 8..40 + i * 8].try_into().unwrap());
            if v.is_finite() {
                counts[i] += 1;
                sums[i] += v;
                sq_sums[i] += v * v;
                mins[i] = mins[i].min(v);
                maxs[i] = maxs[i].max(v);
                lasts[i] = v;
            }
        }
        row += step;
    }
    if step > 1 && end > start {
        reader.seek_row(end - 1)?;
        reader.reader.read_exact(&mut bytes[..row_bytes]).map_err(fail)?;
        for i in 0..channels {
            let v = f64::from_le_bytes(bytes[32 + i * 8..40 + i * 8].try_into().unwrap());
            if v.is_finite() {
                mins[i] = mins[i].min(v);
                maxs[i] = maxs[i].max(v);
                lasts[i] = v;
            }
        }
    }
    for (i, signal) in Signal::ALL.iter().take(channels).enumerate() {
        if counts[i] > 0 {
            let n = counts[i] as f64;
            out.insert(
                signal.clone(),
                abd_core::scope::Statistics {
                    latest: lasts[i],
                    mean: sums[i] / n,
                    max: maxs[i],
                    min: mins[i],
                    rms: (sq_sums[i] / n).sqrt(),
                    peak_to_peak: (maxs[i] - mins[i]).max(0.0),
                    count: counts[i],
                },
            );
        }
    }
    Ok(out)
}

pub struct ScopeReader {
    reader: ScopeFile,
    variables: crate::store::scope_variables::Cursor,
    remaining: u64,
}

impl ScopeReader {
    pub fn open(path: &Path, range: (f64, f64)) -> Result<Self, String> {
        if !range.0.is_finite() || !range.1.is_finite() || range.0 > range.1 {
            return Err("波形时间范围无效。".into());
        }
        let (mut reader, count) = open_file(path, 0)?;
        let first = search(&mut reader, count, range.0, false)?;
        let last = search(&mut reader, count, range.1, true)?;
        reader.seek_row(first)?;
        Ok(Self {
            reader,
            variables: crate::store::scope_variables::Cursor::open(path, range.0)?,
            remaining: last - first,
        })
    }
}

impl Iterator for ScopeReader {
    type Item = Result<Sample, String>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.remaining == 0 {
            return None;
        }
        let result = read_row(&mut self.reader).and_then(|mut sample| {
            self.variables.attach(&mut sample)?;
            Ok(sample)
        });
        self.remaining = if result.is_err() {
            0
        } else {
            self.remaining - 1
        };
        Some(result)
    }
}

pub fn read_tail(path: &Path, range: (f64, f64), limit: usize) -> Result<Vec<Sample>, String> {
    if !range.0.is_finite() || !range.1.is_finite() || range.0 > range.1 {
        return Err("波形时间范围无效。".into());
    }
    if limit == 0 || limit > abd_core::scope::SPECTRUM_MAX_SAMPLES {
        return Err("FFT 点数无效。".into());
    }
    let (mut reader, count) = open_file(path, 0)?;
    let first = search(&mut reader, count, range.0, false)?;
    let end = search(&mut reader, count, range.1, true)?;
    let start = first.max(end.saturating_sub(limit as u64));
    reader.seek_row(start)?;
    let mut samples = (start..end)
        .map(|_| read_row(&mut reader))
        .collect::<Result<Vec<_>, _>>()?;
    let mut variables =
        crate::store::scope_variables::Cursor::open(path, samples.first().map_or(range.0, |s| s.time))?;
    for sample in &mut samples {
        variables.attach(sample)?;
    }
    Ok(samples)
}

pub fn read_window(path: &Path, range: (f64, f64), budget: usize) -> Result<Vec<Sample>, String> {
    let mut samples = read_window_base(path, range, budget)?;
    crate::store::scope_variables::attach_window(path, &mut samples, range, budget.min(2400))?;
    Ok(samples)
}
fn read_window_base(path: &Path, range: (f64, f64), budget: usize) -> Result<Vec<Sample>, String> {
    if !range.0.is_finite() || !range.1.is_finite() || range.0 > range.1 {
        return Err("波形时间范围无效。".into());
    }
    let (mut reader, count) = open_file(path, 0)?;
    let start = search(&mut reader, count, range.0, false)?;
    let end = search(&mut reader, count, range.1, true)?;
    if start == end {
        return Ok(Vec::new());
    }
    let budget = budget.clamp(SUMMARY, 100_000);
    let mut levels = Vec::new();
    if end - start > budget as u64 {
        let mut stride = BLOCK;
        for level in 1..=6 {
            let path = level_path(path, level);
            if !path.exists() {
                break;
            }
            let (file, rows) = open_file(&path, level as u32)?;
            let blocks = rows / file.summary() as u64;
            levels.push((file, blocks, stride));
            let Some(next) = stride.checked_mul(BLOCK) else {
                break;
            };
            stride = next;
        }
    }
    let mut buckets = vec![Envelope::default(); budget / SUMMARY];
    let bucket_width = 2.0_f64.powf(
        ((range.1 - range.0).max(f64::EPSILON) / buckets.len().saturating_sub(1).max(1) as f64)
            .log2()
            .ceil(),
    );
    let bucket_start = (range.0 / bucket_width).floor() * bucket_width;
    let mut index = start;
    let mut next_raw = u64::MAX;
    let mut exact = Vec::new();
    while index < end {
        let selected = levels
            .iter()
            .enumerate()
            .rev()
            .find(|(_, (_, count, stride))| {
                index.is_multiple_of(*stride)
                    && *stride <= (end - start) / buckets.len() as u64
                    && end - index >= *stride
                    && index / stride < *count
            })
            .map(|(i, _)| i);
        let rows = if let Some(level) = selected {
            let (file, _, stride) = &mut levels[level];
            file.seek_row(index / *stride * file.summary() as u64)?;
            index += *stride;
            (0..file.summary())
                .map(|_| read_row(file))
                .collect::<Result<Vec<_>, _>>()?
        } else {
            if next_raw != index {
                reader.seek_row(index)?;
            }
            index += 1;
            next_raw = index;
            vec![read_row(&mut reader)?]
        };
        for sample in rows {
            if end - start <= budget as u64 {
                exact.push(sample);
                continue;
            }
            let bucket =
                (((sample.time - bucket_start) / bucket_width) as usize).min(buckets.len() - 1);
            buckets[bucket].push(&sample);
        }
    }
    if end - start <= budget as u64 {
        return Ok(exact);
    }
    let mut result: Vec<_> = buckets.iter().flat_map(Envelope::rows).collect();
    result.sort_by(|a, b| a.time.total_cmp(&b.time));
    result.dedup_by(|a, b| a.time == b.time);
    Ok(result)
}

pub fn export_csv(
    path: &Path,
    output: &Path,
    range: (f64, f64),
    signals: &[Signal],
) -> Result<(), String> {
    if !range.0.is_finite() || !range.1.is_finite() || range.0 > range.1 {
        return Err("波形时间范围无效。".into());
    }
    if output.is_dir() || output.file_name().is_none() {
        return Err("请选择 CSV 文件。".into());
    }
    let target = output.canonicalize().ok().or_else(|| {
        Some(
            output
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .unwrap_or(Path::new("."))
                .canonicalize()
                .ok()?
                .join(output.file_name()?),
        )
    });
    if let (Some(target), Ok(source)) = (target, path.canonicalize()) {
        let source_name = source
            .file_name()
            .ok_or("波形文件路径无效。")?
            .to_string_lossy()
            .to_ascii_lowercase();
        let target_name = target
            .file_name()
            .ok_or("CSV 文件路径无效。")?
            .to_string_lossy()
            .to_ascii_lowercase();
        let namespace = source
            .with_extension("scope")
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_ascii_lowercase();
        if target.parent() == source.parent()
            && (target_name == source_name || target_name.starts_with(&format!("{namespace}.")))
        {
            return Err("请选择 CSV 文件，不能覆盖原始波形及索引文件。".into());
        }
    }
    let reader = ScopeReader::open(path, range)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(fail)?
        .as_nanos();
    let temporary = output.with_extension(format!("csv.{stamp}.part"));
    let mut writer = BufWriter::new(
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(fail)?,
    );
    writer
        .write_all(abd_core::scope::csv_selected(&[], signals).as_bytes())
        .map_err(fail)?;
    for sample in reader {
        let sample = sample?;
        write!(writer, "{:.6}", sample.time).map_err(fail)?;
        for signal in signals {
            writer.write_all(b",").map_err(fail)?;
            let value = signal.value(&sample);
            if value.is_finite() {
                write!(writer, "{value:.6}").map_err(fail)?;
            }
        }
        writer.write_all(b"\n").map_err(fail)?;
    }
    writer.flush().map_err(fail)?;
    writer.get_ref().sync_all().map_err(fail)?;
    drop(writer);
    fs::rename(&temporary, output).map_err(fail)
}


