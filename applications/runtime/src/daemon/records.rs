pub(super) mod log;
use super::*;
use crate::device_sn;
use std::{
    io,
    sync::{OnceLock, mpsc},
};

mod codec;
mod database;
mod export;
#[cfg(test)]
mod tests;
pub use export::recordings;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

enum Message {
    Connected(String),
    Event(LogEntry),
    Snapshot {
        action: String,
        source: String,
        entries: Vec<Value>,
    },
    Block {
        channels: Vec<String>,
        first: i64,
        values: Vec<f64>,
    },
    Curve {
        workflow: String,
        variant: Option<String>,
        first: i64,
        end: i64,
        friction: Option<Value>,
        spec: archive::Descriptor,
    },
}

pub(super) struct DeviceSession {
    pub sn: Option<String>,
    pub dir: PathBuf,
    pub id: i64,
    pub count: i64,
    channels: Vec<String>,
    buffer: Vec<f64>,
    tx: Option<mpsc::SyncSender<Message>>,
    error: Arc<OnceLock<String>>,
    worker: Option<thread::JoinHandle<()>>,
}

fn linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        std::os::windows::fs::MetadataExt::file_attributes(meta) & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.is_symlink()
    }
}

fn checked_directory(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)?;
    let meta = fs::symlink_metadata(path)?;
    if linked(&meta) || !meta.is_dir() {
        return Err(io::Error::other("设备记录目录不能使用链接"));
    }
    Ok(())
}

impl DeviceSession {
    fn open(root: &Path, sn: Option<&str>, project: &str, transport: &str) -> Result<Self> {
        checked_directory(root)?;
        let dir = root.join(sn.unwrap_or(device_sn::UNASSIGNED));
        checked_directory(&dir)?;
        let store = database::Store::open(&dir, sn, project, transport)?;
        let id = store.id;
        let (tx, rx) = mpsc::sync_channel(128);
        let error = Arc::new(OnceLock::new());
        let writer_error = error.clone();
        let worker = thread::Builder::new()
            .name("device-sqlite".into())
            .spawn(move || store.run(rx, writer_error))?;
        Ok(Self {
            sn: sn.map(str::to_owned),
            dir,
            id,
            count: 0,
            channels: Vec::new(),
            buffer: Vec::new(),
            tx: Some(tx),
            error,
            worker: Some(worker),
        })
    }

    pub fn error(&self) -> Option<&str> {
        self.error.get().map(String::as_str)
    }

    fn send(&self, msg: Message) {
        if let Some(tx) = &self.tx
            && let Err(e) = tx.try_send(msg)
        {
            let _ = self.error.set(match e {
                mpsc::TrySendError::Full(_) => "设备记录队列已满，记录不完整".into(),
                mpsc::TrySendError::Disconnected(_) => "设备记录线程已退出".into(),
            });
        }
    }
    pub fn record(&self, entry: &LogEntry) {
        self.send(Message::Event(entry.clone()));
    }

    fn take_block(&mut self) -> Option<Message> {
        if self.buffer.is_empty() {
            return None;
        }
        let values = std::mem::take(&mut self.buffer);
        let first = self.count - (values.len() / (self.channels.len() + 1)) as i64;
        Some(Message::Block {
            channels: self.channels.clone(),
            first,
            values,
        })
    }

    fn flush(&mut self) {
        if let Some(block) = self.take_block() {
            self.send(block);
        }
    }

    // No disk I/O or compression on the hardware loop. A new channel layout starts a new block.
    pub fn sample(&mut self, channels: &[String], row: &[f64]) {
        if self.error.get().is_some() {
            return;
        }
        if self.channels != channels {
            self.flush();
            self.channels = channels.to_owned();
        }
        debug_assert_eq!(row.len(), channels.len() + 1);
        if self.buffer.is_empty() {
            self.buffer.reserve(codec::ROWS * row.len());
        }
        self.buffer.extend_from_slice(row);
        self.count += 1;
        if self.buffer.len() >= codec::ROWS * row.len() || row[0] - self.buffer[0] >= 1. {
            self.flush();
        }
    }

    pub fn save_curve(
        &mut self,
        workflow: String,
        variant: Option<String>,
        first: i64,
        end: i64,
        friction: Option<Value>,
        spec: archive::Descriptor,
    ) {
        self.flush();
        if self.error.get().is_none() {
            self.send(Message::Curve {
                workflow,
                variant,
                first,
                end,
                friction,
                spec,
            });
        }
    }

    fn close(&mut self) {
        let last = self.take_block();
        if let Some(tx) = self.tx.take()
            && let Some(block) = last
            && tx.send(block).is_err()
        {
            let _ = self.error.set("示波器尾部数据未保存".into());
        }
        if let Some(worker) = self.worker.take()
            && worker.join().is_err()
        {
            let _ = self.error.set("设备记录线程异常退出".into());
        }
    }
}

impl Drop for DeviceSession {
    fn drop(&mut self) {
        self.close();
    }
}

impl RtlinkDaemonState {
    pub(super) fn recording_error(&self) -> Option<&str> {
        self.device_session
            .as_ref()
            .and_then(DeviceSession::error)
            .or(self.last_recording_error.as_deref())
    }

    pub(super) fn mark_connected(&mut self) {
        if let Some(session) = &self.device_session {
            self.scope_session_dir = Some(session.dir.clone());
            session.send(Message::Connected(chrono::Local::now().to_rfc3339()));
        }
    }

    pub(super) fn finish_records(&mut self) {
        if let Some(mut session) = self.device_session.take() {
            session.close();
            if let Some(err) = session.error() {
                self.last_recording_error = Some(err.to_owned());
                self.push_log("error", "record", err);
            }
        }
    }

    pub(super) fn record_parameters(&self, action: &str, state: &Value) {
        let Some(session) = &self.device_session else {
            return;
        };
        let Some(source @ ("firmware" | "profile")) = state["sdoSource"].as_str() else {
            return;
        };
        let Some(all) = state["sdoEntries"].as_array() else {
            return;
        };
        let entries: Vec<_> = all
            .iter()
            .filter(|item| item["preview"] != true)
            .map(|item| {
                json!({
                    "id": item["id"],
                    "index": item["index"],
                    "name": item["name"],
                    "value": item["value"],
                    "unit": item["unit"]
                })
            })
            .collect();
        if !entries.is_empty() {
            session.send(Message::Snapshot {
                action: action.into(),
                source: source.into(),
                entries,
            });
        }
    }
    pub(super) fn device_root(&self) -> PathBuf {
        self.profile
            .base_dir
            .clone()
            .unwrap_or_else(|| std::env::temp_dir().join("rtlink"))
            .join("devices")
    }

    pub(super) fn begin_records(&mut self, value: &Value) -> std::result::Result<(), String> {
        let input = match value {
            Value::Null => "",
            Value::String(sn) => sn,
            _ => return Err("设备 SN 应为文本".into()),
        };
        let sn = device_sn::normalize(input)?;
        let root = self.device_root();
        let session = DeviceSession::open(&root, sn, &self.profile.name, &self.transport)
            .map_err(|e| format!("无法打开设备记录数据库 {}，{e}", root.display()))?;
        let dir = session.dir.display().to_string();
        self.device_session = Some(session);
        self.last_recording_error = None;
        self.last_device_faults = (0, 0, 0);
        self.push_log(
            "info",
            "connect",
            format!(
                "工程 {} · 设备 SN {} · {dir}",
                self.profile.name,
                sn.unwrap_or("未填写")
            ),
        );
        Ok(())
    }

    pub(super) fn track_device_faults(&mut self) {
        if !self.connected || self.device_session.is_none() {
            return;
        }
        let (diag, warnings) = self.diagnostics.active_masks();
        let faults = self
            .txpdo_values
            .get("fault_bits")
            .copied()
            .unwrap_or_default() as u32
            | diag;
        let calibration = self
            .txpdo_values
            .get("calibration_error")
            .copied()
            .unwrap_or_default() as u8;
        let next = (faults, warnings, calibration);
        if self.last_device_faults != next {
            self.last_device_faults = next;
            let level = if faults != 0 || calibration != 0 {
                "error"
            } else if warnings != 0 {
                "warn"
            } else {
                "info"
            };
            self.push_log(
                level,
                "device",
                format!(
                    "故障码 0x{faults:04X}，警告码 0x{warnings:04X}，校准码 0x{calibration:02X}"
                ),
            );
        }
    }
}
