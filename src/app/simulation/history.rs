use crate::app::scope::{ScopeDomain, ScopeView};
use abd_core::Sample;
use crate::simulator::recording::{self, Metadata, Window};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant},
};

type QueryKey = (PathBuf, u64, u64, u64, usize);
type QueryResult = (QueryKey, Result<Window, String>);
#[derive(Default)]
pub struct History {
    pub samples: VecDeque<Sample>,
    pub spectrum: VecDeque<Sample>,
    pub use_disk: bool,
    pub opened: Option<Metadata>,
    pub read_error: Option<String>,
    selected: Option<PathBuf>,
    pending: Option<mpsc::Receiver<QueryResult>>,
    cached: Option<QueryKey>,
    queried: Option<Instant>,
    decimated: bool,
}
impl History {
    pub fn loading(&self) -> bool {
        self.use_disk && self.pending.is_some()
    }
    pub fn path<'a>(&'a self, live: Option<&'a Path>) -> Option<&'a Path> {
        self.opened.as_ref().map(|m| m.path.as_path()).or(live)
    }
    pub fn open(&mut self, path: PathBuf) -> Result<(), String> {
        let meta = recording::inspect(&path)?;
        self.live();
        self.opened = Some(meta);
        Ok(())
    }
    pub fn live(&mut self) {
        self.opened = None;
        self.selected = None;
        self.cached = None;
        self.samples.clear();
        self.spectrum.clear();
        self.read_error = None;
        self.queried = None;
        self.use_disk = false;
        self.decimated = false;
    }
    pub fn update(
        &mut self,
        path: Option<&Path>,
        count: u64,
        session: u64,
        live: &VecDeque<Sample>,
        view: &mut ScopeView,
    ) {
        let Some(path) = self.path(path).map(Path::to_owned) else {
            self.use_disk = false;
            view.history_bounds = None;
            view.decimated = false;
            return;
        };
        if self.selected.as_ref() != Some(&path) {
            self.selected = Some(path.clone());
            self.cached = None;
            self.samples.clear();
            self.spectrum.clear();
            self.read_error = None;
            self.queried = None;
            view.reset_data();
        }
        let (start, end) = self
            .opened
            .as_ref()
            .map_or((0.0, live.back().map_or(0.0, |s| s.time)), |m| {
                (m.start, m.end)
            });
        view.history_bounds = Some((start, end));
        let range = view.time_range(live).unwrap_or((start, end));
        self.use_disk = self.opened.is_some()
            || live
                .front()
                .is_none_or(|s| range.0 < s.time && start < s.time);
        if let Some(rx) = &self.pending {
            let result = match rx.try_recv() {
                Ok(result) => Some(result),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some((
                    (path.clone(), 0, 0, 0, 0),
                    Err("历史读取线程已退出。".into()),
                )),
            };
            if let Some((key, result)) = result {
                self.pending = None;
                if key.0 == path {
                    match result {
                        Ok(data) => {
                            view.history_envelopes.clear();
                            let query_range = (f64::from_bits(key.1), f64::from_bits(key.2));
                            self.decimated = data.raw_count > data.frames.len() as u64;
                            self.samples = data
                                .frames
                                .into_iter()
                                .map(|f| super::sample(session, f))
                                .collect();
                            self.spectrum = data
                                .spectrum
                                .into_iter()
                                .map(|f| super::sample(session, f))
                                .collect();

                            if self.opened.is_none() {
                                for sample in live.iter().filter(|s| {
                                    s.time > data.meta.end
                                        && s.time >= query_range.0
                                        && s.time <= query_range.1
                                }) {
                                    self.samples.push_back(sample.clone());
                                    if key.4 > 0 {
                                        self.spectrum.push_back(sample.clone());
                                    }
                                }
                                while self.spectrum.len() > key.4 {
                                    self.spectrum.pop_front();
                                }
                            }
                            self.cached = Some(key);
                            self.read_error = None;
                        }
                        Err(error) => self.read_error = Some(error),
                    }
                }
            }
        }
        view.decimated = self.use_disk && self.decimated;
        if !self.use_disk {
            return;
        }
        let key = (
            path.clone(),
            range.0.to_bits(),
            range.1.to_bits(),
            if self.opened.is_none() && range.1 >= end {
                count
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
            || self
                .queried
                .is_some_and(|t| t.elapsed() < Duration::from_millis(200))
        {
            return;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        match std::thread::Builder::new()
            .name("simulation-history".into())
            .spawn(move || {
                let result = recording::read_window(&path, range, 6000, key.4);
                let _ = tx.send((key, result));
            }) {
            Ok(_) => self.pending = Some(rx),
            Err(error) => self.read_error = Some(format!("无法读取历史：{error}")),
        }
        self.queried = Some(Instant::now());
    }
}


