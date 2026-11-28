//! Versioned raw captures keep configuration and all uniformly sampled channels.
use crate::{CHANNELS, Config, Frame};
use std::{
    fs::{self, File, OpenOptions},
    io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
const MAGIC: &[u8; 8] = b"ABDSIM02";
const ROW: usize = (CHANNELS.len() + 1) * 8;
const MAX_HEADER: usize = 1_048_576;
mod history;
pub use history::{Metadata, Window, inspect, read_window};
pub struct Recorder {
    writer: BufWriter<File>,
    pub path: PathBuf,
    index: history::IndexWriter,
    last_time: Option<f64>,
}
fn fail(e: impl std::fmt::Display) -> String {
    format!("仿真记录读写失败：{e}")
}
impl Recorder {
    pub fn create(directory: &Path, config: &Config) -> Result<Self, String> {
        let json = serde_json::to_vec(config).map_err(fail)?;
        if json.len() > MAX_HEADER {
            return Err("仿真配置快照过大，无法创建记录。".into());
        }
        fs::create_dir_all(directory).map_err(fail)?;
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(fail)?
            .as_nanos();
        let path = directory.join(format!(
            "simulation-{stamp}-{}.simtrace",
            std::process::id()
        ));
        let mut writer = BufWriter::new(
            OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&path)
                .map_err(fail)?,
        );
        writer.write_all(MAGIC).map_err(fail)?;
        writer
            .write_all(&(json.len() as u64).to_le_bytes())
            .map_err(fail)?;
        writer.write_all(&json).map_err(fail)?;
        writer.flush().map_err(fail)?;
        Ok(Self {
            writer,
            index: history::IndexWriter::new(path.clone()),
            path,
            last_time: None,
        })
    }
    pub fn append(&mut self, frames: &[Frame]) -> Result<(), String> {
        for frame in frames {
            if !frame.time.is_finite()
                || frame.time < 0.0
                || self.last_time.is_some_and(|time| frame.time <= time)
            {
                return Err("仿真记录时间戳没有递增。".into());
            }
            self.writer.write_all(&encode(frame)).map_err(fail)?;
            self.index.append(frame)?;
            self.last_time = Some(frame.time);
        }
        Ok(())
    }
    pub fn flush(&mut self) -> Result<(), String> {
        self.writer.flush().map_err(fail)?;
        self.index.flush()
    }
}
pub struct Capture {
    reader: BufReader<File>,
    pub config: Config,
    pub count: u64,
    rows: u64,
    data_offset: u64,
}
impl Capture {
    pub fn open(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(fail)?;
        let length = file.metadata().map_err(fail)?.len();
        let mut reader = BufReader::new(file);
        let mut header = [0; 16];
        reader.read_exact(&mut header).map_err(fail)?;
        if &header[..8] != MAGIC {
            return Err("不是受支持的仿真记录。".into());
        }
        let size = u64::from_le_bytes(header[8..].try_into().unwrap());
        if size > MAX_HEADER as u64 || size + 16 > length {
            return Err("仿真记录头损坏。".into());
        }
        let mut json = vec![0; size as usize];
        reader.read_exact(&mut json).map_err(fail)?;
        let config: Config = serde_json::from_slice(&json).map_err(fail)?;
        config.validate()?;
        Ok(Self {
            reader,
            config,
            count: (length - 16 - size) / ROW as u64,
            rows: (length - 16 - size) / ROW as u64,
            data_offset: 16 + size,
        })
    }
    pub fn read_frame(&mut self) -> Result<Option<Frame>, String> {
        if self.count == 0 {
            return Ok(None);
        }
        let frame = decode(&mut self.reader)?;
        self.count -= 1;
        Ok(Some(frame))
    }
    fn seek(&mut self, index: u64) -> Result<(), String> {
        if index > self.rows {
            return Err("仿真记录索引越界。".into());
        }
        self.reader
            .seek(SeekFrom::Start(self.data_offset + index * ROW as u64))
            .map_err(fail)?;
        self.count = self.rows - index;
        Ok(())
    }
}
fn encode(frame: &Frame) -> [u8; ROW] {
    let mut bytes = [0; ROW];
    for (n, value) in std::iter::once(&frame.time)
        .chain(frame.values.iter())
        .enumerate()
    {
        bytes[n * 8..n * 8 + 8].copy_from_slice(&value.to_le_bytes());
    }
    bytes
}
fn decode(reader: &mut impl Read) -> Result<Frame, String> {
    let mut bytes = [0; ROW];
    reader.read_exact(&mut bytes).map_err(fail)?;
    let value = |n: usize| f64::from_le_bytes(bytes[n * 8..n * 8 + 8].try_into().unwrap());
    let time = value(0);
    if !time.is_finite() || time < 0.0 {
        return Err("记录包含无效时间戳。".into());
    }
    Ok(Frame {
        time,
        values: std::array::from_fn(|n| value(n + 1)),
    })
}
/// Stream raw samples; never export display envelopes or round microsecond timestamps to six digits.
pub fn export_csv(
    source: &Path,
    destination: &Path,
    channels: &[usize],
    range: Option<(f64, f64)>,
) -> Result<u64, String> {
    if source == destination {
        return Err("导出路径不能覆盖原始记录。".into());
    }
    if channels.is_empty() || channels.iter().any(|n| *n >= CHANNELS.len()) {
        return Err("请选择有效通道。".into());
    }
    let mut capture = Capture::open(source)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(fail)?
        .as_nanos();
    let temporary = destination.with_extension(format!("{stamp}.csv.tmp"));
    let result = (|| {
        let mut writer = BufWriter::new(
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporary)
                .map_err(fail)?,
        );
        write!(writer, "seconds").map_err(fail)?;
        for &n in channels {
            write!(writer, ",{}", CHANNELS[n].key).map_err(fail)?;
        }
        writeln!(writer).map_err(fail)?;
        let mut count = 0;
        while let Some(frame) = capture.read_frame()? {
            if range.is_some_and(|(start, end)| frame.time < start || frame.time > end) {
                continue;
            }
            write!(writer, "{:.12}", frame.time).map_err(fail)?;
            for &n in channels {
                write!(writer, ",").map_err(fail)?;
                let value = frame.values[n];
                if value.is_finite() {
                    write!(writer, "{value:.12}").map_err(fail)?;
                }
            }
            writeln!(writer).map_err(fail)?;
            count += 1;
        }
        writer.flush().map_err(fail)?;
        drop(writer);
        fs::rename(&temporary, destination).map_err(fail)?;
        Ok(count)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}
