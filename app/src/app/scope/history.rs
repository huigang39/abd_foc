mod overview {
    use crate::store::scope_history::{self, ScopeMeta};
    use std::{path::PathBuf, sync::mpsc, time::{Duration, Instant}};

    #[derive(Clone, PartialEq, Eq)]
    struct Key {
        path: PathBuf,
        start: u64,
        end: u64,
        count: u64,
    }

    type ResultRow = (Key, Result<abd_core::scope::Overview, String>);

    #[derive(Default)]
    pub(in crate::app) struct Overview {
        pub summary: abd_core::scope::Overview,
        pub error: Option<String>,
        source: Option<PathBuf>,
        cached: Option<Key>,
        pending: Option<mpsc::Receiver<ResultRow>>,
        queried: Option<Instant>,
    }

    impl Overview {
        pub fn update(&mut self, meta: &ScopeMeta, end: f64, frozen: bool) -> bool {
            let mut changed = false;
            if self.source.as_ref() != Some(&meta.path) {
                *self = Self { source: Some(meta.path.clone()), ..Self::default() };
                changed = true;
            }
            let key = Key {
                path: meta.path.clone(),
                start: meta.start.to_bits(),
                end: end.min(meta.end).to_bits(),
                count: if frozen { 0 } else { meta.count },
            };
            if let Some(result) = self.pending.as_ref().map(mpsc::Receiver::try_recv) {
                match result {
                    Ok((ready, Ok(summary))) => {
                        self.pending = None;
                        if ready.path == key.path && (!frozen || ready.end == key.end) {
                            self.summary = summary;
                            self.cached = Some(ready);
                            self.error = None;
                            changed = true;
                        }
                    }
                    Ok((_, Err(error))) => {
                        self.pending = None;
                        self.error = Some(error);
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.pending = None;
                        self.error = Some("全览图读取任务已退出".into());
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                }
            }
            if self.cached.as_ref() == Some(&key) || self.pending.is_some()
                || self.queried.is_some_and(|at| at.elapsed() < Duration::from_secs(1)) {
                return changed;
            }
            let (tx, rx) = mpsc::sync_channel(1);
            let previous = self.cached.as_ref().filter(|previous| {
                previous.path == key.path && previous.start == key.start
                    && f64::from_bits(previous.end) <= f64::from_bits(key.end)
            });
            let from = previous.map(|key| f64::from_bits(key.end));
            let mut summary = if previous.is_some() { self.summary.clone() } else { abd_core::scope::Overview::default() };
            let sample_count = meta.count;
            std::thread::spawn(move || {
                let range = (from.unwrap_or(f64::from_bits(key.start)), f64::from_bits(key.end));
                let result = (|| {
                    if from.is_none() && sample_count > 12_000 {
                        for sample in scope_history::read_window(&key.path, range, 4_896)? {
                            summary.push(&sample);
                        }
                    } else {
                        for sample in scope_history::ScopeReader::open(&key.path, range)? {
                            let sample = sample?;
                            if from.is_none_or(|from| sample.time > from) {
                                summary.push(&sample);
                            }
                        }
                    }
                    Ok(summary)
                })();
                let _ = tx.send((key, result));
            });
            self.pending = Some(rx);
            self.queried = Some(Instant::now());
            changed
        }
    }
}

use crate::app::scope::{ScopeDomain, ScopeMode, ScopeView};
use abd_core::{AppCommand, CoreHandle, Sample, SampleSink};
use crate::store::scope_history::{self, ScopeMeta, ScopeWriter};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};



#[derive(Default)]
struct Status {
    meta: Option<ScopeMeta>,
    session: Option<u64>,
    error: Option<String>,
    timeline: Option<Timeline>,
}

struct Timeline {
    started: Instant,
    session: Option<u64>,
    offsets: std::collections::HashMap<u64, f64>,
    end: f64,
    time_origin_unix_s: Option<f64>,
    first_time: f64,
}

impl Default for Timeline {
    fn default() -> Self {
        Self { started: Instant::now(), session: None, offsets: Default::default(), end: 0.0, time_origin_unix_s: None, first_time: 0.0 }
    }
}

impl Timeline {
    fn map(&mut self, sample: &mut Sample) {
        let first = self.offsets.is_empty();
        if first {
            self.started = sample.captured_at.unwrap_or_else(Instant::now);
            self.time_origin_unix_s = scope_history::sample_time_origin(sample);
            self.first_time = sample.time;
        }
        let offset = *self.offsets.entry(sample.session).or_insert_with(|| {
            if first { 0.0 } else {
                let captured = sample.captured_at.unwrap_or_else(Instant::now);
                (self.first_time + captured.saturating_duration_since(self.started).as_secs_f64()).max(self.end + 0.001) - sample.time
            }
        });
        sample.time += offset;
        sample.session = *self.session.get_or_insert(sample.session);
        self.end = self.end.max(sample.time);
    }
}

#[derive(Clone)]
struct Sink {
    tx: Sender<Sample>,
    status: Arc<Mutex<Status>>,
    backlog: Arc<Backlog>,
}

#[derive(Default)]
struct Backlog {
    bytes: AtomicUsize,
    peak: AtomicUsize,
}

const RECORDING_BUFFER_BYTES: usize = 64 * 1024 * 1024;
const DISPLAY_SAMPLE_BUDGET: usize = 12_000;

fn sample_bytes(sample: &Sample) -> usize {
    std::mem::size_of::<Sample>()
        + std::mem::size_of_val(sample.variables.as_ref())
        + std::mem::size_of_val(sample.channels.as_ref())
        + 64
}

impl Backlog {
    fn reserve(&self, bytes: usize) -> bool {
        let mut previous = self.bytes.load(Ordering::Relaxed);
        loop {
            let Some(total) = previous
                .checked_add(bytes)
                .filter(|&total| total <= RECORDING_BUFFER_BYTES)
            else {
                return false;
            };
            match self.bytes.compare_exchange_weak(
                previous,
                total,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => {
                    self.peak.fetch_max(total, Ordering::Relaxed);
                    return true;
                }
                Err(current) => previous = current,
            }
        }
    }

    fn release(&self, bytes: usize) {
        self.bytes.fetch_sub(bytes, Ordering::Relaxed);
    }
}

impl SampleSink for Sink {
    fn record(&mut self, mut sample: Sample) -> Result<(), String> {
        let mut state = self.status.lock().unwrap();
        if let Some(error) = &state.error {
            return Err(error.clone());
        }
        if let Some(timeline) = &mut state.timeline { timeline.map(&mut sample); }
        let bytes = sample_bytes(&sample);
        if !self.backlog.reserve(bytes) {
            let message = "历史记录已停止: 写盘缓冲已满(64 MiB), 请检查保存目录".to_owned();
            state.error = Some(message.clone());
            return Err(message);
        }
        if let Err(error) = self.tx.send(sample) {
            self.backlog.release(bytes);
            let message = format!("历史记录已停止: 写盘任务已退出. {error}");
            state.error = Some(message.clone());
            return Err(message);
        }
        Ok(())
    }
}

type QueryKey = (PathBuf, u64, u64, u64, usize);
struct QueryData {
    samples: Vec<Sample>,
    count: u64,
    spectrum: Vec<Sample>,
    available: Vec<abd_core::scope::Signal>,
    statistics: std::collections::HashMap<abd_core::scope::Signal, abd_core::scope::Statistics>,
}
type QueryResult = (QueryKey, Result<QueryData, String>);
type RetiredSamples = (VecDeque<Sample>, Arc<VecDeque<Sample>>);
type RetiredQuery = (RetiredSamples, Receiver<QueryResult>);

struct QueryJob {
    result: Option<Receiver<QueryResult>>,
    retired: Sender<RetiredQuery>,
}

impl QueryJob {
    fn recycle(&mut self, samples: RetiredSamples) {
        if let Some(result) = self.result.take() {
            let _ = self.retired.send((samples, result));
        }
    }
}

impl Drop for QueryJob {
    fn drop(&mut self) {
        self.recycle(Default::default());
    }
}

pub struct History {
    overview: overview::Overview,
    sink: Sink,
    observed_session: Option<u64>,
    pub directory: PathBuf,
    pub samples: VecDeque<Sample>,
    pub spectrum_samples: Arc<VecDeque<Sample>>,
    pub available: Vec<abd_core::scope::Signal>,
    pub use_disk: bool,
    pub opened: Option<ScopeMeta>,
    pub paused_end: Option<f64>,
    status: Arc<Mutex<Status>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    selected: Option<PathBuf>,
    pending: Option<QueryJob>,
    cached: Option<QueryKey>,
    queried: Instant,
    pub read_error: Option<String>,
    decimated: bool,
    display_start: Option<f64>,
}

impl History {
    pub fn new(core: &CoreHandle) -> Self {
        let history = Self::detached();
        history.status.lock().unwrap().timeline = Some(Timeline::default());
        let _ = core.send(AppCommand::SetSampleSink(history.sink()));
        history
    }

    pub fn detached() -> Self {
        let directory = abd_core::paths::data_directory().join("history");
        Self::create(directory)
    }



    pub fn sink(&self) -> Box<dyn SampleSink> {
        Box::new(self.sink.clone())
    }

    pub fn observe_session(&mut self, session: u64) {
        self.observed_session = Some(session);
    }

    pub fn map_live_samples(&self, samples: &mut [Sample]) {
        if let Some(timeline) = &mut self.status.lock().unwrap().timeline {
            for sample in samples { timeline.map(sample); }
        }
    }

    fn create(directory: PathBuf) -> Self {
        let (tx, rx) = mpsc::channel::<Sample>();
        let backlog = Arc::new(Backlog::default());
        let queued = backlog.clone();
        let status = Arc::new(Mutex::new(Status::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let output = directory.clone();
        let shared = status.clone();
        let stopped = stop.clone();
        let worker = thread::Builder::new()
            .name("scope-recording".into())
            .spawn(move || {
                let mut writer: Option<ScopeWriter> = None;
                let mut session = None;
                let mut flushed = Instant::now();
                let mut synced = Instant::now();
                let result = (|| -> Result<(), String> {
                    loop {
                        let received = if stopped.load(Ordering::Relaxed) {
                            match rx.try_recv() {
                                Ok(sample) => Ok(sample),
                                Err(_) => break,
                            }
                        } else {
                            rx.recv_timeout(Duration::from_millis(100))
                        };
                        let sample = match received {
                            Ok(sample) => Some(sample),
                            Err(mpsc::RecvTimeoutError::Timeout) => None,
                            Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        };
                        if let Some(sample) = sample {
                            queued.release(sample_bytes(&sample));
                            if session != Some(sample.session) {
                                if let Some(writer) = &mut writer {
                                    writer.sync()?;
                                }
                                let stamp = SystemTime::now()
                                    .duration_since(UNIX_EPOCH)
                                    .map_err(|e| e.to_string())?
                                    .as_nanos();
                                writer = Some(ScopeWriter::create(
                                    &output.join(format!("{stamp}-{}.scope", std::process::id())),
                                )?);
                                session = Some(sample.session);
                            }
                            writer.as_mut().unwrap().append(sample)?;
                        }
                        if flushed.elapsed() >= Duration::from_millis(100) {
                            if let Some(writer) = &mut writer {
                                let meta = writer.flush()?;
                                {
                                    let mut status = shared.lock().unwrap();
                                    status.meta = Some(meta);
                                    status.session = session;
                                }
                                if synced.elapsed() >= Duration::from_secs(1) {
                                    writer.sync_background()?;
                                    synced = Instant::now();
                                }
                            }
                            flushed = Instant::now();
                        }
                    }
                    if let Some(writer) = &mut writer {
                        let meta = writer.flush()?;
                        {
                            let mut status = shared.lock().unwrap();
                            status.meta = Some(meta);
                            status.session = session;
                        }
                        writer.sync()?;
                    }
                    Ok(())
                })();
                if let Err(error) = result {
                    shared.lock().unwrap().error = Some(format!("历史记录已停止: {error}"));
                }
            })
            .expect("start scope recorder");
        let sink = Sink {
            tx,
            status: status.clone(),
            backlog,
        };
        Self {
            overview: Default::default(),
            sink,
            observed_session: None,
            directory,
            samples: VecDeque::new(),
            spectrum_samples: Arc::default(),
            available: Vec::new(),
            use_disk: false,
            opened: None,
            paused_end: None,
            status,
            stop,
            worker: Some(worker),
            selected: None,
            pending: None,
            cached: None,
            queried: Instant::now() - Duration::from_secs(1),
            read_error: None,
            decimated: false,
            display_start: None,
        }
    }

    pub fn recording_error(&self) -> Option<String> {
        self.status.lock().unwrap().error.clone()
    }

    pub fn overview(&self) -> &abd_core::scope::Overview {
        &self.overview.summary
    }

    pub fn overview_error(&self) -> Option<String> {
        self.overview.error.clone()
    }
    pub fn meta(&self) -> Option<ScopeMeta> {
        self.opened.clone().or_else(|| {
            let status = self.status.lock().unwrap();
            if self.observed_session.is_some() && self.observed_session != status.session {
                None
            } else {
                status.meta.clone().and_then(|mut meta| {
                    if let Some(start) = self.display_start {
                        if meta.end <= start { return None; }
                        meta.start = meta.start.max(start.next_up());
                    }
                    Some(meta)
                })
            }
        })
    }

    pub fn clear_display(&mut self, latest: Option<f64>) -> f64 {
        let recorded_end = {
            let status = self.status.lock().unwrap();
            status.timeline.as_ref().map(|timeline| timeline.end)
                .or_else(|| status.meta.as_ref().map(|meta| meta.end))
        };
        let start = latest.into_iter().chain(recorded_end).chain(self.display_start)
            .filter(|value| value.is_finite()).reduce(f64::max).unwrap_or(0.0);
        self.live();
        self.use_disk = false;
        self.display_start = Some(start);
        start
    }

    pub fn accepts_live_time(&self, time: f64) -> bool {
        self.display_start.is_none_or(|start| time > start)
    }

    pub fn displaying_disk(&self) -> bool {
        self.use_disk && (!self.samples.is_empty() || self.opened.is_some())
    }

    pub fn open(&mut self, path: PathBuf) -> Result<(), String> {
        let meta = scope_history::inspect(&path)?;
        self.release_samples();
        self.opened = Some(meta);
        self.selected = None;
        self.paused_end = None;
        self.read_error = None;
        Ok(())
    }

    pub fn live(&mut self) {
        self.release_samples();
        self.opened = None;
        self.selected = None;
        self.paused_end = None;
        self.cached = None;
        self.read_error = None;
    }

    fn release_samples(&mut self) {
        self.overview = Default::default();
        self.available.clear();
        let samples = (
            std::mem::take(&mut self.samples),
            std::mem::take(&mut self.spectrum_samples),
        );
        if let Some(mut job) = self.pending.take() {
            job.recycle(samples);
        } else if !samples.0.is_empty() || !samples.1.is_empty() {
            thread::spawn(move || drop(samples));
        }
    }

    pub fn update(&mut self, live: &VecDeque<Sample>, view: &mut ScopeView) {
        view.time_origin_unix_s = self.meta().and_then(|meta| meta.time_origin_unix_s).or_else(|| {
            self.opened.is_none().then(|| self.status.lock().unwrap().timeline.as_ref().and_then(|t| t.time_origin_unix_s)).flatten()
        });
        let Some(meta) = self.meta() else {
            self.use_disk = false;
            view.decimated = false;
            view.disk_statistics.clear();
            view.history_bounds = None;
            return;
        };
        if self.selected.as_ref() != Some(&meta.path) {
            self.selected = Some(meta.path.clone());
            self.cached = None;
            self.release_samples();
            self.read_error = None;
            view.reset_data();
            view.mode = if self.opened.is_some() {
                ScopeMode::All
            } else {
                ScopeMode::Follow
            };
        }
        let end = self.paused_end.unwrap_or_else(|| {
            if self.opened.is_some() {
                meta.end
            } else {
                live.back().map_or(meta.end, |s| s.time.max(meta.end))
            }
        });
        view.history_bounds = Some((meta.start, end));
        if (view.minimap || view.mode == ScopeMode::All)
            && self.overview.update(&meta, end, self.paused_end.is_some() || self.opened.is_some()) {
            view.overview_envelopes.clear();
        }
        let range = view.time_range(live).unwrap_or((meta.start, end));
        let range = (range.0.max(meta.start), range.1.min(end));
        if range.0 > range.1 {
            self.use_disk = false;
            view.decimated = false;
            return;
        }
        let full_overview = view.mode == ScopeMode::All && view.domain == ScopeDomain::Time
            && !view.statistics && self.opened.is_none() && !self.overview.summary.is_empty();
        self.use_disk = !full_overview && (self.opened.is_some()
            || live
                .front()
                .is_none_or(|s| range.0 < s.time && meta.start < s.time));
        let completed = self
            .pending
            .as_ref()
            .map(|job| job.result.as_ref().unwrap().try_recv());
        if let Some(Ok((key, result))) = completed {
            let mut retired = RetiredSamples::default();
            if key.0 == meta.path {
                match result {
                    Ok(data) => {
                        view.history_envelopes.clear();
                        view.disk_statistics = data.statistics;
                        self.decimated = data.count > data.samples.len() as u64;
                        retired.0 = std::mem::replace(&mut self.samples, data.samples.into());
                        retired.1 = std::mem::replace(
                            &mut self.spectrum_samples,
                            Arc::new(data.spectrum.into()),
                        );
                        self.cached = Some(key);
                        self.available = data.available;
                        self.read_error = None;
                    }
                    Err(error) => {
                        self.read_error = Some(error);
                    }
                }
            } else if let Ok(data) = result {
                retired = (data.samples.into(), Arc::new(data.spectrum.into()));
            }
            if let Some(mut job) = self.pending.take() {
                job.recycle(retired);
            }
        } else if matches!(completed, Some(Err(mpsc::TryRecvError::Disconnected))) {
            self.pending = None;
            self.read_error = Some("历史读取任务意外退出".into());
        }
        view.decimated = full_overview || (self.use_disk && self.decimated);
        if !self.use_disk {
            view.disk_statistics.clear();
            return;
        }
        let key = (
            meta.path.clone(),
            range.0.to_bits(),
            range.1.to_bits(),
            if self.opened.is_none() && range.1 >= meta.end {
                meta.count
            } else {
                0
            },
            if view.domain == ScopeDomain::Time {
                0
            } else {
                view.fft_points
            },
        );
        if self.cached.as_ref() == Some(&key)
            || self.pending.is_some()
            || self.queried.elapsed() < Duration::from_millis(200)
        {
            return;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        let (retired, recycle) = mpsc::channel::<RetiredQuery>();
        thread::spawn(move || {
            let result = (|| {
                let samples = scope_history::read_window(&meta.path, range, DISPLAY_SAMPLE_BUDGET)?;
                let statistics =
                    scope_history::read_statistics(&meta.path, range, &samples).unwrap_or_default();
                let mut catalog = abd_core::scope::SignalCatalog::default();
                for sample in &samples {
                    catalog.observe(sample);
                }
                Ok(QueryData {
                    samples,
                    available: catalog.signals(),
                    count: scope_history::window_count(&meta.path, range)?,
                    spectrum: if key.4 == 0 {
                        Vec::new()
                    } else {
                        scope_history::read_tail(&meta.path, range, key.4)?
                    },
                    statistics,
                })
            })();
            if tx.send((key, result)).is_ok() {
                let _ = recycle.recv();
            }
        });
        self.pending = Some(QueryJob {
            result: Some(rx),
            retired,
        });
        self.queried = Instant::now();
    }
}

impl Drop for History {
    fn drop(&mut self) {
        self.release_samples();
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
