use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

const RECORD_BYTES: u64 = 16;

#[derive(Clone, Debug)]
pub struct RecordingMeta {
    pub id: u64,
    pub name: String,
    pub rate_hz: f64,
    pub started_epoch_s: i64,
}

#[derive(Clone, Debug)]
pub struct ChannelMeta {
    pub id: u64,
    pub recording: u64,
    pub signal: String,
    pub unit: String,
}

#[derive(Clone, Default)]
struct Catalog {
    recordings: Vec<RecordingMeta>,
    channels: Vec<ChannelMeta>,
    next_id: u64,
}

pub struct RecordingDb {
    dir: PathBuf,
    catalog: Mutex<Catalog>,
    handles: Mutex<HashMap<u64, File>>,
}

impl RecordingDb {
    pub fn open(dir: &Path) -> Result<Self, String> {
        fs::create_dir_all(dir).map_err(|e| format!("创建数据库目录失败: {e}"))?;
        fs::create_dir_all(dir.join("data")).map_err(|e| format!("创建数据子目录失败: {e}"))?;
        let catalog = load_catalog(dir)?;
        let db = Self {
            dir: dir.to_path_buf(),
            catalog: Mutex::new(catalog.clone()),
            handles: Mutex::new(HashMap::new()),
        };
        if !dir.join("catalog.json").exists() {
            db.persist(&catalog)?;
        }
        Ok(db)
    }

    pub fn create_recording(&self, name: &str, rate_hz: f64) -> Result<u64, String> {
        if !rate_hz.is_finite() || rate_hz <= 0.0 {
            return Err("采样率必须为正的有限数值".to_owned());
        }
        let mut cat = lock(&self.catalog);
        let id = alloc_id(&mut cat);
        cat.recordings.push(RecordingMeta {
            id,
            name: name.to_owned(),
            rate_hz,
            started_epoch_s: now_epoch_s(),
        });
        self.persist(&cat)?;
        Ok(id)
    }

    pub fn add_channel(&self, recording: u64, signal: &str, unit: &str) -> Result<u64, String> {
        let mut cat = lock(&self.catalog);
        if !cat.recordings.iter().any(|r| r.id == recording) {
            return Err(format!("录制 {recording} 不存在"));
        }
        let id = alloc_id(&mut cat);
        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .append(true)
            .open(segment_path(&self.dir, recording, id))
            .map_err(|e| format!("创建数据段文件失败: {e}"))?;
        cat.channels.push(ChannelMeta {
            id,
            recording,
            signal: signal.to_owned(),
            unit: unit.to_owned(),
        });
        self.persist(&cat)?;
        lock(&self.handles).insert(id, file);
        Ok(id)
    }

    pub fn append(
        &self,
        recording: u64,
        channel: u64,
        points: &[(i64, f64)],
    ) -> Result<(), String> {
        if points.is_empty() {
            return Ok(());
        }
        self.ensure_channel(recording, channel)?;
        let mut sorted = points.to_vec();
        sorted.sort_by_key(|p| p.0);
        let mut handles = lock(&self.handles);
        let file = match handles.entry(channel) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let opened = OpenOptions::new()
                    .create(true)
                    .read(true)
                    .append(true)
                    .open(segment_path(&self.dir, recording, channel))
                    .map_err(|e| format!("打开数据段文件失败: {e}"))?;
                entry.insert(opened)
            }
        };
        let len = file
            .metadata()
            .map_err(|e| format!("查询数据段大小失败: {e}"))?
            .len();
        if len >= RECORD_BYTES {
            file.seek(SeekFrom::Start(len - RECORD_BYTES))
                .map_err(|e| format!("数据段定位失败: {e}"))?;
            let (last_t, _) = record_next(file)?;
            if let Some(&(first_t, _)) = sorted.first()
                && first_t < last_t
            {
                return Err(format!(
                    "时间戳 {first_t} 早于该通道最后记录 {last_t}，拒绝乱序写入"
                ));
            }
        }
        let mut buf = Vec::with_capacity(sorted.len() * RECORD_BYTES as usize);
        for (t, v) in sorted {
            buf.extend_from_slice(&t.to_le_bytes());
            buf.extend_from_slice(&v.to_le_bytes());
        }
        file.write_all(&buf)
            .map_err(|e| format!("写入数据段失败: {e}"))?;
        Ok(())
    }

    pub fn flush_all(&self) -> Result<(), String> {
        let mut handles = lock(&self.handles);
        for (id, file) in handles.iter_mut() {
            file.flush()
                .map_err(|e| format!("刷新通道 {id} 数据段失败: {e}"))?;
            file.sync_all()
                .map_err(|e| format!("落盘通道 {id} 数据段失败: {e}"))?;
        }
        Ok(())
    }

    pub fn recordings(&self) -> Vec<RecordingMeta> {
        lock(&self.catalog).recordings.clone()
    }

    pub fn channels(&self, recording: u64) -> Vec<ChannelMeta> {
        lock(&self.catalog)
            .channels
            .iter()
            .filter(|c| c.recording == recording)
            .cloned()
            .collect()
    }

    pub fn read(
        &self,
        recording: u64,
        channel: u64,
        from_us: i64,
        to_us: i64,
        max_points: usize,
    ) -> Result<Vec<(i64, f64)>, String> {
        self.ensure_channel(recording, channel)?;
        let path = segment_path(&self.dir, recording, channel);
        let mut file = match File::open(&path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(format!("打开数据段文件失败: {e}")),
        };
        let count = file
            .metadata()
            .map_err(|e| format!("查询数据段大小失败: {e}"))?
            .len()
            / RECORD_BYTES;
        let mut lo = 0u64;
        let mut hi = count;
        while lo < hi {
            let mid = (lo + hi) / 2;
            let (t, _) = record_at(&mut file, mid)?;
            if t < from_us {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        file.seek(SeekFrom::Start(lo * RECORD_BYTES))
            .map_err(|e| format!("数据段定位失败: {e}"))?;
        let mut rows = Vec::new();
        let mut index = lo;
        while index < count {
            let (t, v) = record_next(&mut file)?;
            if t > to_us {
                break;
            }
            rows.push((t, v));
            index += 1;
        }
        if max_points > 0 && rows.len() > max_points {
            let step = rows.len().div_ceil(max_points).max(1);
            let mut decimated: Vec<(i64, f64)> = rows.iter().step_by(step).cloned().collect();
            let last = *rows.last().ok_or_else(|| "数据段读取结果异常".to_owned())?;
            if decimated.last() != Some(&last) {
                decimated.push(last);
            }
            rows = decimated;
        }
        Ok(rows)
    }

    pub fn delete_recording(&self, recording: u64) -> Result<(), String> {
        let mut cat = lock(&self.catalog);
        if !cat.recordings.iter().any(|r| r.id == recording) {
            return Err(format!("录制 {recording} 不存在"));
        }
        cat.recordings.retain(|r| r.id != recording);
        let removed: Vec<u64> = cat
            .channels
            .iter()
            .filter(|c| c.recording == recording)
            .map(|c| c.id)
            .collect();
        cat.channels.retain(|c| c.recording != recording);
        {
            let mut handles = lock(&self.handles);
            for id in &removed {
                handles.remove(id);
            }
        }
        for id in &removed {
            let path = segment_path(&self.dir, recording, *id);
            if path.exists()
                && let Err(e) = fs::remove_file(&path)
            {
                return Err(format!("删除数据段文件失败: {e}"));
            }
        }
        self.persist(&cat)?;
        Ok(())
    }

    fn ensure_channel(&self, recording: u64, channel: u64) -> Result<(), String> {
        let cat = lock(&self.catalog);
        if cat
            .channels
            .iter()
            .any(|c| c.id == channel && c.recording == recording)
        {
            Ok(())
        } else {
            Err(format!("通道 {channel} 不属于录制 {recording}"))
        }
    }

    fn persist(&self, cat: &Catalog) -> Result<(), String> {
        let value = json!({
            "nextId": cat.next_id,
            "recordings": cat
                .recordings
                .iter()
                .map(|r| json!({
                    "id": r.id,
                    "name": r.name,
                    "rate_hz": r.rate_hz,
                    "started_epoch_s": r.started_epoch_s,
                }))
                .collect::<Vec<Value>>(),
            "channels": cat
                .channels
                .iter()
                .map(|c| json!({
                    "id": c.id,
                    "recording": c.recording,
                    "signal": c.signal,
                    "unit": c.unit,
                }))
                .collect::<Vec<Value>>(),
        });
        let bytes =
            serde_json::to_vec_pretty(&value).map_err(|e| format!("目录序列化失败: {e}"))?;
        crate::write_atomic(&self.dir.join("catalog.json"), &bytes)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn max_id(cat: &Catalog) -> u64 {
    cat.recordings
        .iter()
        .map(|r| r.id)
        .chain(cat.channels.iter().map(|c| c.id))
        .max()
        .unwrap_or(0)
}

fn alloc_id(cat: &mut Catalog) -> u64 {
    cat.next_id = cat.next_id.max(max_id(cat) + 1);
    let id = cat.next_id;
    cat.next_id += 1;
    id
}

fn now_epoch_s() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn segment_path(dir: &Path, recording: u64, channel: u64) -> PathBuf {
    dir.join("data").join(format!("{recording}-{channel}.bin"))
}

fn load_catalog(dir: &Path) -> Result<Catalog, String> {
    let path = dir.join("catalog.json");
    if !path.exists() {
        return Ok(Catalog::default());
    }
    let bytes = fs::read(&path).map_err(|e| format!("读取目录文件失败: {e}"))?;
    let value: Value =
        serde_json::from_slice(&bytes).map_err(|e| format!("目录文件解析失败: {e}"))?;
    let mut cat = Catalog {
        next_id: value.get("nextId").and_then(Value::as_u64).unwrap_or(0),
        ..Default::default()
    };
    if let Some(items) = value.get("recordings").and_then(Value::as_array) {
        for item in items {
            cat.recordings.push(RecordingMeta {
                id: item.get("id").and_then(Value::as_u64).unwrap_or(0),
                name: item
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                rate_hz: item.get("rate_hz").and_then(Value::as_f64).unwrap_or(0.0),
                started_epoch_s: item
                    .get("started_epoch_s")
                    .and_then(Value::as_i64)
                    .unwrap_or(0),
            });
        }
    }
    if let Some(items) = value.get("channels").and_then(Value::as_array) {
        for item in items {
            cat.channels.push(ChannelMeta {
                id: item.get("id").and_then(Value::as_u64).unwrap_or(0),
                recording: item.get("recording").and_then(Value::as_u64).unwrap_or(0),
                signal: item
                    .get("signal")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                unit: item
                    .get("unit")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
            });
        }
    }
    Ok(cat)
}

fn record_at(file: &mut File, index: u64) -> Result<(i64, f64), String> {
    file.seek(SeekFrom::Start(index * RECORD_BYTES))
        .map_err(|e| format!("数据段定位失败: {e}"))?;
    record_next(file)
}

fn record_next(file: &mut File) -> Result<(i64, f64), String> {
    let mut buf = [0u8; RECORD_BYTES as usize];
    file.read_exact(&mut buf)
        .map_err(|e| format!("数据段读取失败: {e}"))?;
    let t = i64::from_le_bytes(
        buf[..8]
            .try_into()
            .map_err(|_| "数据段记录损坏".to_owned())?,
    );
    let v = f64::from_le_bytes(
        buf[8..]
            .try_into()
            .map_err(|_| "数据段记录损坏".to_owned())?,
    );
    Ok((t, v))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("foc-recording-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn open_empty_directory_creates_catalog() {
        let dir = temp_db("empty");
        fs::create_dir_all(&dir).unwrap();
        let db = RecordingDb::open(&dir).unwrap();
        assert!(db.recordings().is_empty());
        assert!(db.channels(1).is_empty());
        assert!(dir.join("catalog.json").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_missing_directory_creates_tree() {
        let dir = temp_db("missing");
        let db = RecordingDb::open(&dir).unwrap();
        assert!(db.recordings().is_empty());
        assert!(dir.join("data").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn roundtrip_sorts_out_of_order_points_and_survives_reopen() {
        let dir = temp_db("roundtrip");
        let db = RecordingDb::open(&dir).unwrap();
        let rid = db.create_recording("电流环", 1000.0).unwrap();
        assert_eq!(rid, 1);
        let cid = db.add_channel(rid, "iq", "A").unwrap();
        assert_eq!(cid, 2);
        db.append(rid, cid, &[(3000, 3.0), (1000, 1.0), (2000, 2.0)])
            .unwrap();
        assert!(db.append(rid, cid, &[(500, 0.5)]).is_err());
        db.append(rid, cid, &[(4000, 4.0)]).unwrap();
        db.flush_all().unwrap();
        let rows = db.read(rid, cid, i64::MIN, i64::MAX, 0).unwrap();
        assert_eq!(
            rows,
            vec![(1000, 1.0), (2000, 2.0), (3000, 3.0), (4000, 4.0)]
        );
        let metas = db.recordings();
        assert_eq!(metas.len(), 1);
        assert_eq!(metas[0].name, "电流环");
        assert_eq!(metas[0].rate_hz, 1000.0);
        assert!(metas[0].started_epoch_s > 0);
        let chans = db.channels(rid);
        assert_eq!(chans.len(), 1);
        assert_eq!(chans[0].signal, "iq");
        assert_eq!(chans[0].unit, "A");
        assert!(db.channels(999).is_empty());
        let reopened = RecordingDb::open(&dir).unwrap();
        assert_eq!(reopened.recordings().len(), 1);
        assert_eq!(reopened.channels(rid).len(), 1);
        assert_eq!(
            reopened.read(rid, cid, i64::MIN, i64::MAX, 0).unwrap(),
            rows
        );
        assert_eq!(reopened.create_recording("第二段", 500.0).unwrap(), 3);
        assert!(reopened.read(rid, 42, i64::MIN, i64::MAX, 0).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_filters_time_range_and_decimates() {
        let dir = temp_db("range");
        let db = RecordingDb::open(&dir).unwrap();
        let rid = db.create_recording("扫频", 1.0).unwrap();
        let cid = db.add_channel(rid, "speed", "rad/s").unwrap();
        let points: Vec<(i64, f64)> = (0..100).map(|i| (i * 1000, i as f64)).collect();
        db.append(rid, cid, &points).unwrap();
        let window = db.read(rid, cid, 10_000, 19_000, 0).unwrap();
        assert_eq!(
            window,
            (10..20).map(|i| (i * 1000, i as f64)).collect::<Vec<_>>()
        );
        assert!(db.read(rid, cid, 500_000, 600_000, 0).unwrap().is_empty());
        let thin = db.read(rid, cid, i64::MIN, i64::MAX, 10).unwrap();
        assert_eq!(thin.first(), Some(&(0, 0.0)));
        assert_eq!(thin.last(), Some(&(99_000, 99.0)));
        assert!(thin.len() <= 11);
        assert!(thin.windows(2).all(|w| w[0].0 < w[1].0));
        let thin_one = db.read(rid, cid, i64::MIN, i64::MAX, 1).unwrap();
        assert_eq!(thin_one.first(), Some(&(0, 0.0)));
        assert_eq!(thin_one.last(), Some(&(99_000, 99.0)));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_recording_removes_catalog_and_segment_files() {
        let dir = temp_db("delete");
        let db = RecordingDb::open(&dir).unwrap();
        let rid = db.create_recording("温升", 10.0).unwrap();
        let c1 = db.add_channel(rid, "temp_u", "°C").unwrap();
        let c2 = db.add_channel(rid, "temp_v", "°C").unwrap();
        db.append(rid, c1, &[(0, 25.0)]).unwrap();
        db.append(rid, c2, &[(0, 26.0)]).unwrap();
        let data_dir = dir.join("data");
        assert_eq!(fs::read_dir(&data_dir).unwrap().count(), 2);
        db.delete_recording(rid).unwrap();
        assert!(db.recordings().is_empty());
        assert!(db.channels(rid).is_empty());
        assert_eq!(fs::read_dir(&data_dir).unwrap().count(), 0);
        assert!(db.delete_recording(rid).is_err());
        let reopened = RecordingDb::open(&dir).unwrap();
        assert!(reopened.recordings().is_empty());
        assert!(reopened.channels(rid).is_empty());
        assert_eq!(reopened.create_recording("复测", 10.0).unwrap(), 4);
        let _ = fs::remove_dir_all(&dir);
    }
}
