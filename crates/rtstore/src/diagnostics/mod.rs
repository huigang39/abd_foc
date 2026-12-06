mod database;

use rtcore::{Sample, SessionEvent, SessionSink};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const CAPACITY: usize = 32_768;
const BATCH: usize = 1024;
const FLUSH_INTERVAL: Duration = Duration::from_millis(200);

pub fn database_path() -> PathBuf {
    rtcore::paths::data_directory().join("history/diagnostics.sqlite3")
}

#[derive(Clone, Debug, Default)]
pub struct Status {
    pub error: Option<String>,
    pub samples: u64,
    pub events: u64,
    pub dropped: u64,
    pub finished: bool,
}

struct Shared {
    started: Instant,
    stop: AtomicBool,
    failed: AtomicBool,
    dropped: AtomicU64,
    attempted: AtomicU64,
    status: Mutex<Status>,
}

#[derive(Clone)]
pub struct Handle {
    tx: SyncSender<Item>,
    shared: Arc<Shared>,
    source: String,
    samples: bool,
}

struct Item {
    source: String,
    wall_us: i64,
    monotonic_us: i64,
    payload: Payload,
}

enum Payload {
    Sample(Sample),
    Event(SessionEvent),
}

impl Handle {
    pub fn events_only(mut self) -> Self {
        self.samples = false;
        self
    }

    fn enqueue(&self, payload: Payload, timestamp: SystemTime) {
        self.shared.attempted.fetch_add(1, Ordering::Relaxed);
        if self.shared.failed.load(Ordering::Relaxed) || self.shared.stop.load(Ordering::Acquire) {
            self.shared.dropped.fetch_add(1, Ordering::Relaxed);
            return;
        }
        let item = Item {
            source: self.source.clone(),
            wall_us: unix_us(timestamp),
            monotonic_us: self
                .shared
                .started
                .elapsed()
                .as_micros()
                .min(i64::MAX as u128) as i64,
            payload,
        };
        if self.tx.try_send(item).is_err() {
            self.shared.dropped.fetch_add(1, Ordering::Relaxed);
            let mut status = self.shared.status.lock().unwrap_or_else(|e| e.into_inner());
            status.error.get_or_insert_with(|| {
                "运行记录不完整：数据库写入队列已满或停止，部分数据未保存。".into()
            });
        }
    }
}

impl SessionSink for Handle {
    fn event(&self, event: SessionEvent) {
        let timestamp = event.timestamp;
        self.enqueue(Payload::Event(event), timestamp);
    }

    fn sample(&self, sample: Sample) {
        if self.samples {
            self.enqueue(Payload::Sample(sample), SystemTime::now());
        }
    }
}

pub struct Recorder {
    handle: Handle,
    worker: Option<JoinHandle<()>>,
    pub path: PathBuf,
    pub run_id: String,
}

impl Recorder {
    pub fn start(path: PathBuf, metadata: serde_json::Value) -> Self {
        Self::with_capacity(path, metadata, CAPACITY)
    }

    fn with_capacity(path: PathBuf, metadata: serde_json::Value, capacity: usize) -> Self {
        let wall = SystemTime::now();
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let run_id = format!(
            "{}-{}-{}",
            wall.duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos(),
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let shared = Arc::new(Shared {
            started: Instant::now(),
            stop: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            dropped: AtomicU64::new(0),
            attempted: AtomicU64::new(0),
            status: Mutex::new(Status::default()),
        });
        let (tx, rx) = mpsc::sync_channel(capacity);
        let handle = Handle {
            tx,
            shared: shared.clone(),
            source: "app".into(),
            samples: true,
        };
        let output = path.clone();
        let id = run_id.clone();
        let worker_state = shared.clone();
        let worker = thread::Builder::new()
            .name("rtstore-diagnostics".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    write(&output, &id, unix_us(wall), metadata, rx, &worker_state)
                }));
                let error = match result {
                    Ok(Ok(())) => None,
                    Ok(Err(error)) => Some(error),
                    Err(_) => Some("数据库记录线程异常退出。".into()),
                };
                if let Some(error) = error {
                    fail(&worker_state, format!("运行记录已停止：{error}"));
                }
                worker_state
                    .status
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .finished = true;
            });
        let worker = match worker {
            Ok(worker) => Some(worker),
            Err(error) => {
                fail(&shared, format!("无法启动运行记录：{error}"));
                None
            }
        };
        Self {
            handle,
            worker,
            path,
            run_id,
        }
    }

    pub fn handle(&self, source: &str) -> Handle {
        Handle {
            source: source.into(),
            ..self.handle.clone()
        }
    }

    pub fn status(&self) -> Status {
        let mut status = self
            .handle
            .shared
            .status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        status.dropped = self.handle.shared.dropped.load(Ordering::Relaxed);
        if self.handle.shared.failed.load(Ordering::Acquire) {
            status.dropped = status.dropped.max(
                self.handle
                    .shared
                    .attempted
                    .load(Ordering::Relaxed)
                    .saturating_sub(status.samples + status.events),
            );
        }
        status
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.handle.shared.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn fail(shared: &Shared, error: String) {
    shared.failed.store(true, Ordering::Release);
    shared
        .status
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .error = Some(error);
}

fn unix_us(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(duration) => duration.as_micros().min(i64::MAX as u128) as i64,
        Err(error) => -(error.duration().as_micros().min(i64::MAX as u128) as i64),
    }
}

fn write(
    path: &Path,
    run_id: &str,
    started_us: i64,
    metadata: serde_json::Value,
    rx: Receiver<Item>,
    shared: &Shared,
) -> Result<(), String> {
    let mut database = database::Database::open(path, run_id, started_us, metadata)?;
    let mut batch = Vec::with_capacity(BATCH);
    let mut flushed = Instant::now();
    loop {
        let stopping = shared.stop.load(Ordering::Acquire);
        let received = if stopping {
            rx.try_recv().ok()
        } else {
            match rx.recv_timeout(FLUSH_INTERVAL.saturating_sub(flushed.elapsed())) {
                Ok(item) => Some(item),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        };
        let empty = received.is_none();
        let urgent = received.as_ref().is_some_and(|item| {
            matches!(&item.payload, Payload::Event(event) if event.level == rtcore::EventLevel::Error)
        });
        if let Some(item) = received {
            batch.push(item);
        }
        if batch.len() >= BATCH
            || flushed.elapsed() >= FLUSH_INTERVAL
            || urgent
            || (stopping && empty)
        {
            if !batch.is_empty() {
                database.append(&batch, shared.dropped.load(Ordering::Relaxed))?;
                let mut status = shared.status.lock().unwrap_or_else(|e| e.into_inner());
                for item in batch.drain(..) {
                    match item.payload {
                        Payload::Sample(_) => status.samples += 1,
                        Payload::Event(_) => status.events += 1,
                    }
                }
            }
            flushed = Instant::now();
        }
        if stopping && empty {
            break;
        }
    }
    if !batch.is_empty() {
        database.append(&batch, shared.dropped.load(Ordering::Relaxed))?;
    }
    database.finish(shared.dropped.load(Ordering::Relaxed))
}


