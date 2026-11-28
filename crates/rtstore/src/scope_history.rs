use rtcore::Sample;
use rtscope::Signal;
use std::{
    fs::{self, File, OpenOptions},
    io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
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
    fn push(&mut self, sample: Sample) {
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
    variables: crate::scope_variables::Writer,
    raw: BufWriter<File>,
    levels: Vec<Level>,
    meta: ScopeMeta,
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

fn read_row(reader: &mut impl Read) -> Result<Sample, String> {
    let mut bytes = [0; ROW];
    reader.read_exact(&mut bytes).map_err(fail)?;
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
    for (i, signal) in Signal::ALL.iter().enumerate() {
        signal.assign(
            &mut sample,
            f64::from_le_bytes(bytes[32 + i * 8..40 + i * 8].try_into().unwrap()),
        );
    }
    Ok(sample)
}

fn open_file(path: &Path, level: u32) -> Result<(BufReader<File>, u64), String> {
    let mut reader = BufReader::new(File::open(path).map_err(fail)?);
    let mut header = [0; HEADER as usize];
    reader.read_exact(&mut header).map_err(fail)?;
    if (&header[..8] != MAGIC && &header[..8] != LEGACY_MAGIC)
        || u32::from_le_bytes(header[8..12].try_into().unwrap()) != CHANNELS as u32
        || u32::from_le_bytes(header[12..16].try_into().unwrap()) != level
    {
        return Err("波形文件格式不兼容。".into());
    }
    let rows = (reader.get_ref().metadata().map_err(fail)?.len() - HEADER) / ROW as u64;
    Ok((reader, rows))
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
            meta: ScopeMeta {
                path: path.to_owned(),
                count: 0,
                start: 0.0,
                end: 0.0,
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
        }
        self.meta.count += 1;
        self.meta.end = sample.time;
        let mut rows = vec![sample];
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
            for sample in rows {
                state.pending.push(sample);
            }
            state.children += 1;
            if state.children < BLOCK {
                break;
            }
            rows = state.pending.rows();
            for sample in &rows {
                state.writer.write_all(&encode(sample)).map_err(fail)?;
            }
            state.pending = Envelope::default();
            state.children = 0;
            level += 1;
        }
        Ok(())
    }
    pub fn flush(&mut self) -> Result<ScopeMeta, String> {
        self.variables.flush(false)?;
        self.raw.flush().map_err(fail)?;
        for level in &mut self.levels {
            level.writer.flush().map_err(fail)?;
        }
        Ok(self.meta.clone())
    }
    pub fn sync(&mut self) -> Result<(), String> {
        self.flush()?;
        self.variables.flush(true)?;
        self.raw.get_ref().sync_all().map_err(fail)?;
        for level in &self.levels {
            level.writer.get_ref().sync_all().map_err(fail)?;
        }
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
    reader
        .seek(SeekFrom::Start(HEADER + (count - 1) * ROW as u64))
        .map_err(fail)?;
    let last = read_row(&mut reader)?;
    Ok(ScopeMeta {
        path: path.to_owned(),
        count,
        start: first.time,
        end: last.time,
    })
}

fn search(
    reader: &mut BufReader<File>,
    count: u64,
    time: f64,
    inclusive: bool,
) -> Result<u64, String> {
    let (mut low, mut high) = (0, count);
    while low < high {
        let mid = low + (high - low) / 2;
        reader
            .seek(SeekFrom::Start(HEADER + mid * ROW as u64))
            .map_err(fail)?;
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

pub fn read_tail(path: &Path, range: (f64, f64), limit: usize) -> Result<Vec<Sample>, String> {
    if !range.0.is_finite() || !range.1.is_finite() || range.0 > range.1 {
        return Err("波形时间范围无效。".into());
    }
    if limit == 0 || limit > rtscope::SPECTRUM_MAX_SAMPLES {
        return Err("FFT 点数无效。".into());
    }
    let (mut reader, count) = open_file(path, 0)?;
    let first = search(&mut reader, count, range.0, false)?;
    let end = search(&mut reader, count, range.1, true)?;
    let start = first.max(end.saturating_sub(limit as u64));
    reader
        .seek(SeekFrom::Start(HEADER + start * ROW as u64))
        .map_err(fail)?;
    let mut samples = (start..end)
        .map(|_| read_row(&mut reader))
        .collect::<Result<Vec<_>, _>>()?;
    let mut variables =
        crate::scope_variables::Cursor::open(path, samples.first().map_or(range.0, |s| s.time))?;
    for sample in &mut samples {
        variables.attach(sample)?;
    }
    Ok(samples)
}

pub fn read_window(path: &Path, range: (f64, f64), budget: usize) -> Result<Vec<Sample>, String> {
    let mut samples = read_window_base(path, range, budget)?;
    crate::scope_variables::attach_window(path, &mut samples, range, budget.min(2400))?;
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
            levels.push((file, rows / SUMMARY as u64, stride));
            let Some(next) = stride.checked_mul(BLOCK) else {
                break;
            };
            stride = next;
        }
    }
    let mut buckets = vec![Envelope::default(); budget / SUMMARY];
    let mut index = start;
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
            file.seek(SeekFrom::Start(
                HEADER + index / *stride * SUMMARY as u64 * ROW as u64,
            ))
            .map_err(fail)?;
            index += *stride;
            (0..SUMMARY)
                .map(|_| read_row(file))
                .collect::<Result<Vec<_>, _>>()?
        } else {
            reader
                .seek(SeekFrom::Start(HEADER + index * ROW as u64))
                .map_err(fail)?;
            index += 1;
            vec![read_row(&mut reader)?]
        };
        for sample in rows {
            if end - start <= budget as u64 {
                exact.push(sample);
                continue;
            }
            let fraction = (sample.time - range.0) / (range.1 - range.0).max(f64::EPSILON);
            let bucket = ((fraction * buckets.len() as f64) as usize).min(buckets.len() - 1);
            buckets[bucket].push(sample);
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
    if output
        .canonicalize()
        .ok()
        .is_some_and(|target| path.canonicalize().ok().as_ref() == Some(&target))
    {
        return Err("请选择 CSV 文件，不能覆盖原始波形。".into());
    }
    let (mut reader, count) = open_file(path, 0)?;
    let first = search(&mut reader, count, range.0, false)?;
    let last = search(&mut reader, count, range.1, true)?;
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
        .write_all(rtscope::csv_selected(&[], signals).as_bytes())
        .map_err(fail)?;
    reader
        .seek(SeekFrom::Start(HEADER + first * ROW as u64))
        .map_err(fail)?;
    let mut variables = crate::scope_variables::Cursor::open(path, range.0)?;
    for _ in first..last {
        let mut sample = read_row(&mut reader)?;
        variables.attach(&mut sample)?;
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

#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            Self(std::env::temp_dir().join(format!("abd-scope-{}-{stamp}", std::process::id())))
        }
        fn path(&self) -> PathBuf {
            self.0.join("record.scope")
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn renamed_scope_format_reads_existing_recordings_and_indexes() {
        let fixture = Fixture::new();
        let path = fixture.path();
        let mut writer = ScopeWriter::create(&path).unwrap();
        writer
            .append(Sample {
                time: 1.0,
                iq_a: 2.5,
                ..Default::default()
            })
            .unwrap();
        writer.sync().unwrap();
        drop(writer);
        for path in [&path, &level_path(&path, 1)] {
            assert_eq!(&fs::read(path).unwrap()[..8], MAGIC);
            OpenOptions::new()
                .write(true)
                .open(path)
                .unwrap()
                .write_all(LEGACY_MAGIC)
                .unwrap();
        }
        assert_eq!(inspect(&path).unwrap().count, 1);
        let rows = read_window(&path, (0.0, 2.0), 100).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].iq_a, 2.5);
    }
    #[test]
    fn variable_history_preserves_types_peaks_gaps_and_export() {
        let fixture = Fixture::new();
        let path = fixture.path();
        let variable = std::sync::Arc::new(rtcore::MemoryVariable {
            id: 42,
            name: "motor.speed".into(),
            address: 0x2400_0000,
            scalar: rtcore::ScalarType::F32,
            little_endian: true,
        });
        let mut writer = ScopeWriter::create(&path).unwrap();
        for i in 0..100 {
            let variables = if (40..50).contains(&i) {
                Vec::new()
            } else {
                vec![rtcore::VariableReading {
                    variable: variable.clone(),
                    value: if i == 33 { 999.0 } else { i as f64 },
                }]
            };
            writer
                .append(Sample {
                    session: 1,
                    time: i as f64,
                    variables: variables.into(),
                    ..Default::default()
                })
                .unwrap();
        }
        writer.sync().unwrap();
        let signal = Signal::Memory(variable);
        let samples = read_window(&path, (0.0, 99.0), 32).unwrap();
        assert!(samples.iter().any(|s| signal.value(s) == 999.0));
        let tail = read_tail(&path, (30.0, 60.0), 64).unwrap();
        assert_eq!(tail.len(), 31);
        assert_eq!(signal.value(&tail[3]), 999.0);
        assert!(signal.value(&tail[15]).is_nan());
        assert_eq!(signal.value(&tail[25]), 55.0);
        let output = fixture.0.join("variables.csv");
        export_csv(&path, &output, (32.0, 34.0), &[signal]).unwrap();
        assert_eq!(
            std::fs::read_to_string(output).unwrap(),
            "seconds,motor.speed\n32.000000,32.000000\n33.000000,999.000000\n34.000000,34.000000\n"
        );
    }

    #[test]
    fn million_sample_history_reopens_preserves_extrema_and_exports_raw_rows() {
        let fixture = Fixture::new();
        let path = fixture.path();
        let count = BLOCK * BLOCK + 123;
        {
            let mut writer = ScopeWriter::create(&path).unwrap();
            for i in 0..count {
                writer
                    .append(Sample {
                        session: 7,
                        time: i as f64 * 0.01,
                        iq_a: if i == 12345 {
                            19.0
                        } else if i == 765432 {
                            -8.0
                        } else {
                            0.5
                        },
                        command_iq_a: Some(0.8),
                        command_mode: Some(-10),
                        command_controlword: Some(15),
                        command_sequence: Some(u32::MAX),
                        command_live: Some(true),
                        ..Default::default()
                    })
                    .unwrap();
            }
            writer.sync().unwrap();
        }
        let meta = inspect(&path).unwrap();
        assert_eq!(meta.count, count);
        assert!(meta.end > 1800.0);
        assert!(level_path(&path, 2).exists());
        for budget in [30, 300, 6000] {
            let rows = read_window(&path, (meta.start, meta.end), budget).unwrap();
            assert!(rows.len() <= budget);
            assert_eq!(rows.first().unwrap().time, meta.start);
            assert_eq!(rows.last().unwrap().time, meta.end);
            assert!(rows.iter().any(|s| s.iq_a == 19.0));
            assert!(rows.iter().any(|s| s.iq_a == -8.0));
            assert!(rows.windows(2).all(|s| s[0].time < s[1].time));
        }
        let range = (0.0, 10.0);
        let rows = read_window(&path, range, 6000).unwrap();
        assert_eq!(rows.len(), 1001);
        let tail = read_tail(&path, range, 256).unwrap();
        assert_eq!(tail.len(), 256);
        assert_eq!(tail.first().unwrap().time, 7.45);
        assert_eq!(tail.last().unwrap().time, 10.0);
        assert!(
            tail.windows(2)
                .all(|pair| (pair[1].time - pair[0].time - 0.01).abs() < 1e-9)
        );
        let tail = read_tail(&path, (meta.start, meta.end), 65536).unwrap();
        assert_eq!(tail.len(), 65536);
        assert_eq!(tail.last().unwrap().time, meta.end);
        assert!(
            tail.windows(2)
                .all(|pair| (pair[1].time - pair[0].time - 0.01).abs() < 1e-9)
        );
        assert_eq!(rows[0].command_sequence, Some(u32::MAX));
        assert_eq!(rows[0].command_mode, Some(-10));
        assert_eq!(rows[0].load_torque_nm, None);
        let csv = fixture.0.join("export.csv");
        export_csv(
            &path,
            &csv,
            range,
            &[Signal::CurrentTarget, Signal::LoadTorque],
        )
        .unwrap();
        let contents = fs::read_to_string(&csv).unwrap();
        assert_eq!(contents.lines().count(), 1002);
        assert_eq!(contents.lines().nth(1).unwrap(), "0.000000,0.800000,");
        assert_eq!(window_count(&path, range).unwrap(), 1001);
        export_csv(&path, &csv, (0.0, 0.01), &[Signal::QCurrent]).unwrap();
        assert_eq!(fs::read_to_string(csv).unwrap().lines().count(), 3);
    }
    #[test]
    fn invalid_timestamps_and_headers_fail_without_overwriting_recordings() {
        let fixture = Fixture::new();
        let path = fixture.path();
        let mut writer = ScopeWriter::create(&path).unwrap();
        writer
            .append(Sample {
                time: 1.0,
                ..Default::default()
            })
            .unwrap();
        assert!(
            writer
                .append(Sample {
                    time: 1.0,
                    ..Default::default()
                })
                .is_err()
        );
        assert!(
            writer
                .append(Sample {
                    time: f64::NAN,
                    ..Default::default()
                })
                .is_err()
        );
        writer.sync().unwrap();
        assert!(ScopeWriter::create(&path).is_err());
        drop(writer);
        OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(&[1, 2, 3])
            .unwrap();
        assert_eq!(inspect(&path).unwrap().count, 1);
        assert!(read_window(&path, (3.0, 2.0), 100).is_err());
        assert!(export_csv(&path, &fixture.0.join("bad.csv"), (f64::NAN, 2.0), &[]).is_err());
        fs::write(&path, b"bad").unwrap();
        assert!(inspect(&path).is_err());
    }
}
