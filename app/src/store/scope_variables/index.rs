use super::{
    BufReader, BufWriter, File, OpenOptions, Path, PathBuf, Read, Seek, SeekFrom, Write, fail,
};

const BLOCK: u64 = 128;
const MAGIC: &[u8; 8] = b"ABDVSI01";

#[derive(Default)]
pub(super) struct Envelope {
    first: Option<(f64, f64)>,
    last: Option<(f64, f64)>,
    low: Option<(f64, f64)>,
    high: Option<(f64, f64)>,
}

impl Envelope {
    pub fn push(&mut self, point: (f64, f64)) {
        if self.first.is_none_or(|p| point.0 < p.0) {
            self.first = Some(point);
        }
        if self.last.is_none_or(|p| point.0 > p.0) {
            self.last = Some(point);
        }
        if point.1.is_finite() {
            if self.low.is_none_or(|p| point.1 < p.1) {
                self.low = Some(point);
            }
            if self.high.is_none_or(|p| point.1 > p.1) {
                self.high = Some(point);
            }
        }
    }

    pub fn points(&self) -> Vec<(f64, f64)> {
        let Some(first) = self.first else {
            return Vec::new();
        };
        vec![
            first,
            self.low.unwrap_or(first),
            self.high.unwrap_or(first),
            self.last.unwrap_or(first),
        ]
    }
}

fn filename(path: &Path, level: usize) -> PathBuf {
    let mut value = path.as_os_str().to_owned();
    value.push(format!(".l{level}"));
    value.into()
}

struct Level {
    file: BufWriter<File>,
    pending: Envelope,
    children: u64,
}

#[derive(Default)]
pub(super) struct Writer {
    levels: Vec<Level>,
}

impl Writer {
    pub fn append(&mut self, path: &Path, point: (f64, f64)) -> Result<(), String> {
        let mut points = [point; 4];
        let mut point_count = 1;
        let mut level = 0;
        loop {
            if level == self.levels.len() {
                let mut file = BufWriter::new(
                    OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(filename(path, level + 1))
                        .map_err(fail)?,
                );
                file.write_all(MAGIC).map_err(fail)?;
                file.write_all(&(level as u64 + 1).to_le_bytes())
                    .map_err(fail)?;
                self.levels.push(Level {
                    file,
                    pending: Envelope::default(),
                    children: 0,
                });
            }
            let state = &mut self.levels[level];
            for point in points.iter().take(point_count) {
                state.pending.push(*point);
            }
            state.children += 1;
            if state.children < BLOCK {
                break;
            }
            points = state.pending.points().try_into().unwrap();
            point_count = 4;
            for (time, value) in &points {
                state.file.write_all(&time.to_le_bytes()).map_err(fail)?;
                state.file.write_all(&value.to_le_bytes()).map_err(fail)?;
            }
            state.pending = Envelope::default();
            state.children = 0;
            level += 1;
        }
        Ok(())
    }

    pub fn flush(&mut self, sync: bool) -> Result<(), String> {
        for state in &mut self.levels {
            state.file.flush().map_err(fail)?;
            if sync {
                state.file.get_ref().sync_all().map_err(fail)?;
            }
        }
        Ok(())
    }

    pub fn sync_handles(&self, handles: &mut Vec<File>) -> Result<(), String> {
        for state in &self.levels {
            handles.push(state.file.get_ref().try_clone().map_err(fail)?);
        }
        Ok(())
    }
}

pub(super) type SummaryPoints = [(f64, f64); 4];

pub(super) struct Reader {
    levels: Vec<(BufReader<File>, u64, u64)>,
}

impl Reader {
    pub fn open(path: &Path, raw_count: u64) -> Result<Self, String> {
        let mut levels = Vec::new();
        let mut stride = BLOCK;
        for level in 1..=8 {
            let file = match File::open(filename(path, level)) {
                Ok(file) => file,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => break,
                Err(error) => return Err(fail(error)),
            };
            let length = file.metadata().map_err(fail)?.len();
            if length < 16 {
                break;
            }
            let mut file = BufReader::new(file);
            let mut header = [0; 16];
            file.read_exact(&mut header).map_err(fail)?;
            if &header[..8] != MAGIC
                || u64::from_le_bytes(header[8..].try_into().unwrap()) != level as u64
            {
                return Err("变量历史索引格式不兼容".into());
            }
            let count = ((length - 16) / 64).min(raw_count / stride);
            levels.push((file, count, stride));
            let Some(next) = stride.checked_mul(BLOCK) else {
                break;
            };
            stride = next;
        }
        Ok(Self { levels })
    }

    pub fn block(
        &mut self,
        index: u64,
        end: u64,
        maximum_stride: u64,
    ) -> Result<Option<(u64, SummaryPoints)>, String> {
        let Some((file, _, stride)) = self.levels.iter_mut().rev().find(|(_, count, stride)| {
            index.is_multiple_of(*stride)
                && *stride <= maximum_stride
                && end - index >= *stride
                && index / *stride < *count
        }) else {
            return Ok(None);
        };
        file.seek(SeekFrom::Start(16 + index / *stride * 64))
            .map_err(fail)?;
        let mut bytes = [0; 64];
        file.read_exact(&mut bytes).map_err(fail)?;
        let mut points = [(0.0, 0.0); 4];
        for (i, point) in points.iter_mut().enumerate() {
            *point = (
                f64::from_le_bytes(bytes[i * 16..i * 16 + 8].try_into().unwrap()),
                f64::from_le_bytes(bytes[i * 16 + 8..i * 16 + 16].try_into().unwrap()),
            );
            if !point.0.is_finite() || point.0 < 0.0 {
                return Err("变量历史索引时间戳无效".into());
            }
        }
        Ok(Some((*stride, points)))
    }
}
