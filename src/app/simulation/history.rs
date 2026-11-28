use crate::app::scope::{ScopeDomain, ScopeView};
use rtcore::Sample;
use rtsim::recording::{self, Metadata, Window};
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
        // Retain an in-flight reader until it finishes, so rapid source changes cannot
        // create an unbounded number of disk workers. Its source key is checked below.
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
                            // A running recorder flushes periodically; include the already received
                            // tail so freezing the scope never loses the last unflushed samples.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{
        scope::ScopeMode,
        simulation::{Simulation, signal},
    };
    #[test]
    fn all_mode_reads_beyond_memory_cache_and_fft_and_zoom_use_original_rows() {
        let directory = std::env::temp_dir().join(format!(
            "abd-sim-ui-history-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut sim = Simulation::default();
        let mut recorder = recording::Recorder::create(&directory, &sim.config).unwrap();
        let dt = 1.0 / sim.config.sample_hz();
        let count = 250_123;
        for base in (0..count).step_by(512) {
            let frames: Vec<_> = (base..(base + 512).min(count))
                .map(|i| {
                    let mut values = [0.0; rtsim::CHANNELS.len()];
                    values[6] = if i == 1234 { 999.0 } else { 0.0 };
                    values[12] = (std::f64::consts::TAU * i as f64 / 16.0).sin();
                    rtsim::Frame {
                        time: i as f64 * dt,
                        values,
                    }
                })
                .collect();
            recorder.append(&frames).unwrap();
            sim.scope.push(
                frames
                    .into_iter()
                    .map(|f| crate::app::simulation::sample(0, f)),
            );
        }
        recorder.flush().unwrap();
        sim.path = Some(recorder.path.clone());
        sim.count = count;
        drop(recorder);
        assert_eq!(sim.scope.samples().len(), 200_000);
        assert_eq!(sim.view.mode, ScopeMode::All);
        sim.view.domain = ScopeDomain::Split;
        sim.view.fft_points = 8192;
        let wait = |sim: &mut Simulation, expected: &dyn Fn(&Simulation) -> bool| {
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                sim.update_history();
                assert!(
                    sim.history.read_error.is_none(),
                    "{:?}",
                    sim.history.read_error
                );
                if expected(sim) {
                    break;
                }
                assert!(Instant::now() < deadline, "history query timeout");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        wait(&mut sim, &|s| {
            !s.history.samples.is_empty() && !s.history.loading()
        });
        assert!(sim.history.use_disk);
        assert_eq!(
            sim.view.history_bounds,
            Some((0.0, (count - 1) as f64 * dt))
        );
        assert_eq!(sim.history.samples.front().unwrap().time, 0.0);
        assert!(sim.history.samples.iter().any(|s| s.channels[6] == 999.0));
        assert!(sim.view.decimated);
        assert_eq!(sim.history.spectrum.len(), 8192);
        let range = sim.view.time_range(&sim.history.samples).unwrap();
        sim.view
            .analyze(&sim.history.spectrum, range, &[signal(12)]);
        let spectrum = &sim.view.spectra[0].1;
        let peak = spectrum
            .mags
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap()
            .0;
        assert!((spectrum.freqs[peak] - sim.config.sample_hz() / 16.0).abs() < 1e-7);
        assert!((spectrum.mags[peak] - 1.0).abs() < 0.01);
        sim.freeze();
        let cached = sim.history.cached.clone();
        sim.count += 1000;
        sim.update_history();
        assert_eq!(sim.history.cached, cached);
        assert!(!sim.history.loading());
        sim.view.mode = ScopeMode::Manual;
        sim.view.range = Some((1233.0 * dt, 1235.0 * dt));
        wait(&mut sim, &|s| {
            s.history.samples.len() == 3 && !s.history.loading()
        });
        assert!(!sim.view.decimated);
        assert_eq!(sim.history.samples[1].channels[6], 999.0);
        let recorded = sim.path.clone().unwrap();
        sim.history.open(recorded.clone()).unwrap();
        sim.view.mode = ScopeMode::All;
        sim.path = None;
        sim.scope.clear();
        sim.frozen = None;
        wait(&mut sim, &|s| {
            s.history.samples.front().is_some_and(|p| p.time == 0.0) && !s.history.loading()
        });
        assert_eq!(sim.history.path(None), Some(recorded.as_path()));
        drop(sim);
        std::fs::remove_dir_all(directory).unwrap();
    }
}
