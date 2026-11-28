use super::scope::{ScopeDomain, ScopeMode, ScopeView};
use rtcore::{AppCommand, CoreHandle, Sample, SampleSink};
use rtstore::scope_history::{self, ScopeMeta, ScopeWriter};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Default)]
struct Status {
    meta: Option<ScopeMeta>,
    session: Option<u64>,
    error: Option<String>,
}

#[derive(Clone)]
struct Sink {
    tx: SyncSender<Sample>,
    status: Arc<Mutex<Status>>,
}

impl SampleSink for Sink {
    fn record(&mut self, sample: Sample) -> Result<(), String> {
        let mut state = self.status.lock().unwrap();
        if let Some(error) = &state.error {
            return Err(error.clone());
        }
        if let Err(error) = self.tx.try_send(sample) {
            let message = format!("历史记录已停止：磁盘写入未能跟上采集，请检查保存目录。{error}");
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
}
type QueryResult = (QueryKey, Result<QueryData, String>);

pub struct History {
    sink: Sink,
    observed_session: Option<u64>,
    pub directory: PathBuf,
    pub samples: VecDeque<Sample>,
    pub spectrum_samples: VecDeque<Sample>,
    pub use_disk: bool,
    pub opened: Option<ScopeMeta>,
    pub paused_end: Option<f64>,
    status: Arc<Mutex<Status>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    selected: Option<PathBuf>,
    pending: Option<Receiver<QueryResult>>,
    cached: Option<QueryKey>,
    queried: Instant,
    pub read_error: Option<String>,
    decimated: bool,
}

impl History {
    pub fn new(core: &CoreHandle) -> Self {
        let history = Self::detached();
        let _ = core.send(AppCommand::SetSampleSink(history.sink()));
        history
    }

    pub fn detached() -> Self {
        let directory = rtcore::paths::data_directory().join("history");
        Self::create(directory)
    }

    #[cfg(test)]
    fn start(core: &CoreHandle, directory: PathBuf) -> Self {
        let history = Self::create(directory);
        let _ = core.send(AppCommand::SetSampleSink(history.sink()));
        history
    }

    pub fn sink(&self) -> Box<dyn SampleSink> {
        Box::new(self.sink.clone())
    }

    pub fn observe_session(&mut self, session: u64) {
        self.observed_session = Some(session);
    }

    fn create(directory: PathBuf) -> Self {
        let (tx, rx) = mpsc::sync_channel::<Sample>(8192);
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
                                    writer.sync()?;
                                    synced = Instant::now();
                                }
                            }
                            flushed = Instant::now();
                        }
                    }
                    if let Some(writer) = &mut writer {
                        let meta = writer.flush()?;
                        let mut status = shared.lock().unwrap();
                        status.meta = Some(meta);
                        status.session = session;
                        writer.sync()?;
                    }
                    Ok(())
                })();
                if let Err(error) = result {
                    shared.lock().unwrap().error = Some(format!("历史记录已停止：{error}"));
                }
            })
            .expect("start scope recorder");
        let sink = Sink {
            tx,
            status: status.clone(),
        };
        Self {
            sink,
            observed_session: None,
            directory,
            samples: VecDeque::new(),
            spectrum_samples: VecDeque::new(),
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
        }
    }

    pub fn recording_error(&self) -> Option<String> {
        self.status.lock().unwrap().error.clone()
    }
    pub fn meta(&self) -> Option<ScopeMeta> {
        self.opened.clone().or_else(|| {
            let status = self.status.lock().unwrap();
            if self.observed_session.is_some() && self.observed_session != status.session {
                None
            } else {
                status.meta.clone()
            }
        })
    }
    pub fn loading(&self) -> bool {
        self.pending.is_some()
    }

    pub fn open(&mut self, path: PathBuf) -> Result<(), String> {
        self.opened = Some(scope_history::inspect(&path)?);
        self.selected = None;
        self.paused_end = None;
        self.read_error = None;
        Ok(())
    }

    pub fn live(&mut self) {
        self.opened = None;
        self.selected = None;
        self.paused_end = None;
        self.cached = None;
        self.read_error = None;
    }

    pub fn update(&mut self, live: &VecDeque<Sample>, view: &mut ScopeView) {
        let Some(meta) = self.meta() else {
            self.use_disk = false;
            view.decimated = false;
            view.history_bounds = None;
            return;
        };
        if self.selected.as_ref() != Some(&meta.path) {
            self.selected = Some(meta.path.clone());
            self.cached = None;
            self.samples.clear();
            self.spectrum_samples.clear();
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
        let range = view.time_range(live).unwrap_or((meta.start, end));
        self.use_disk = self.opened.is_some()
            || live
                .front()
                .is_none_or(|s| range.0 < s.time && meta.start < s.time);
        if let Some(rx) = &self.pending
            && let Ok((key, result)) = rx.try_recv()
        {
            if key.0 == meta.path {
                match result {
                    Ok(data) => {
                        self.decimated = data.count > data.samples.len() as u64;
                        self.samples = data.samples.into();
                        self.spectrum_samples = data.spectrum.into();
                        self.cached = Some(key);
                        self.read_error = None;
                    }
                    Err(error) => {
                        self.read_error = Some(error);
                    }
                }
            }
            self.pending = None;
        }
        view.decimated = self.use_disk && self.decimated;
        if !self.use_disk {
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
        thread::spawn(move || {
            let result = (|| {
                Ok(QueryData {
                    samples: scope_history::read_window(&meta.path, range, 6000)?,
                    count: scope_history::window_count(&meta.path, range)?,
                    spectrum: if key.4 == 0 {
                        Vec::new()
                    } else {
                        scope_history::read_tail(&meta.path, range, key.4)?
                    },
                })
            })();
            let _ = tx.send((key, result));
        });
        self.pending = Some(rx);
        self.queried = Instant::now();
    }
}

impl Drop for History {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rtcore::{DevicePort, DeviceState, RuntimeSettings};
    use std::sync::atomic::AtomicU32;
    struct Device(Arc<AtomicU32>);
    impl DevicePort for Device {
        fn connect(&mut self, _: &RuntimeSettings) -> Result<(), String> {
            Ok(())
        }
        fn disconnect(&mut self) {}
        fn set_output(&mut self, _: bool, _: rtcore::ControlMode, _: f64) {}
        fn poll(&mut self, _: f64) -> Option<Sample> {
            Some(Sample {
                device_sequence: self.0.fetch_add(1, Ordering::Relaxed) + 1,
                command_iq_a: Some(0.8),
                ..Default::default()
            })
        }
    }
    fn wait(condition: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while !condition() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(10));
        }
    }
    #[test]
    fn frequency_analysis_loads_raw_points_even_when_history_plot_is_decimated() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!("abd-fft-history-{stamp}"));
        let path = directory.join("test.scope");
        {
            let mut writer = ScopeWriter::create(&path).unwrap();
            for i in 0..10_000 {
                writer
                    .append(Sample {
                        session: 1,
                        time: i as f64 / 1024.0,
                        iq_a: (std::f64::consts::TAU * 64.0 * i as f64 / 1024.0).sin(),
                        ..Default::default()
                    })
                    .unwrap();
            }
            writer.sync().unwrap();
        }
        let mut history = History::create(directory.clone());
        history.open(path).unwrap();
        let mut view = ScopeView::default();
        view.domain = ScopeDomain::Frequency;
        view.fft_points = 8192;
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            history.update(&VecDeque::new(), &mut view);
            if history.spectrum_samples.len() == 8192 {
                break;
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(10));
        }
        assert!(view.decimated);
        assert!(history.samples.len() <= 6000);
        let range = view.time_range(&history.samples).unwrap();
        view.analyze(
            &history.spectrum_samples,
            range,
            &[rtscope::Signal::QCurrent],
        );
        let spectrum = &view.spectra[0].1;
        let peak = spectrum
            .mags
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap()
            .0;
        assert_eq!(spectrum.freqs[peak], 64.0);
        assert!((spectrum.mags[peak] - 1.0).abs() < 0.01);
        drop(history);
        std::fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn detached_transport_records_feedback_and_hides_previous_session_metadata() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!("abd-ethercat-history-{stamp}"));
        let mut history = History::create(directory.clone());
        let mut sink = history.sink();
        let session = (1 << 63) | 1;
        history.observe_session(session);
        for i in 1..=100 {
            sink.record(Sample {
                session,
                time: i as f64 * 0.001,
                speed_rpm: 0.95,
                iq_a: 0.8,
                bus_v: 48.0,
                ..rtlink::ethercat::telemetry::empty()
            })
            .unwrap();
        }
        wait(|| history.meta().is_some_and(|m| m.count == 100));
        let first = history.meta().unwrap();
        history.observe_session(session + 1);
        assert!(history.meta().is_none());
        sink.record(Sample {
            session: session + 1,
            time: 0.001,
            iq_a: 0.2,
            ..rtlink::ethercat::telemetry::empty()
        })
        .unwrap();
        wait(|| history.meta().is_some_and(|m| m.count == 1));
        let second = history.meta().unwrap();
        assert_ne!(first.path, second.path);
        drop(sink);
        drop(history);
        let rows = scope_history::read_window(&first.path, (0.0, 1.0), 1000).unwrap();
        assert_eq!(rows.len(), 100);
        assert!(
            rows.iter()
                .all(|s| s.iq_a == 0.8 && s.command_iq_a.is_none())
        );
        assert_eq!(
            scope_history::read_window(&second.path, (0.0, 1.0), 1000).unwrap()[0].iq_a,
            0.2
        );
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn recorder_survives_undrained_ui_and_saves_separate_reconnect_sessions() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!("abd-history-worker-{stamp}"));
        let total = Arc::new(AtomicU32::new(0));
        let core = CoreHandle::start(Box::new(Device(total.clone())));
        let history = History::start(&core, directory.clone());
        for target in [15, 30] {
            core.send(AppCommand::Connect(RuntimeSettings::default()))
                .unwrap();
            wait(|| total.load(Ordering::Relaxed) >= target);
            core.send(AppCommand::Disconnect).unwrap();
            wait(|| core.snapshot().state == DeviceState::Disconnected);
        }
        drop(core);
        drop(history);
        let files: Vec<_> = std::fs::read_dir(&directory)
            .unwrap()
            .map(|f| f.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "scope"))
            .collect();
        assert_eq!(files.len(), 2);
        let count: u64 = files
            .iter()
            .map(|path| scope_history::inspect(path).unwrap().count)
            .sum();
        assert_eq!(count, total.load(Ordering::Relaxed) as u64);
        for path in files {
            let meta = scope_history::inspect(&path).unwrap();
            let rows = scope_history::read_window(&path, (meta.start, meta.end), 6000).unwrap();
            assert!(rows.iter().all(|s| s.command_iq_a == Some(0.8)));
            assert!(rows.iter().all(|s| s.session == rows[0].session));
        }
        std::fs::remove_dir_all(directory).unwrap();
    }
}
