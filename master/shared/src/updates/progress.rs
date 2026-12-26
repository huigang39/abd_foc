use super::*;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    Manifest,
    Download { received: u64, total: u64 },
    VerifyArchive,
    VerifyLocal,
    Extract { done: usize, total: usize },
    Schedule,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    pub version: Option<Version>,
    pub phase: Phase,
    pub elapsed_secs: u64,
}

#[derive(Clone)]
struct Task {
    started: Instant,
    version: Option<Version>,
    phase: Phase,
    archive: Option<PathBuf>,
}

#[derive(Clone, Default)]
pub(super) struct Tracker(Arc<Mutex<Option<Task>>>);

impl Tracker {
    pub(super) fn installed() -> Self {
        static TRACKER: OnceLock<Tracker> = OnceLock::new();
        TRACKER.get_or_init(Self::default).clone()
    }

    pub(super) fn start(&self, version: Option<Version>) -> Tracking<'_> {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(Task {
            started: Instant::now(),
            version,
            phase: Phase::Manifest,
            archive: None,
        });
        Tracking { tracker: self }
    }

    pub(super) fn target(&self, version: &Version) {
        if let Some(task) = self.0.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            task.version = Some(version.clone());
        }
    }

    pub(super) fn download(&self, archive: &Path, total: u64) {
        if let Some(task) = self.0.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            task.phase = Phase::Download { received: 0, total };
            task.archive = Some(archive.to_owned());
        }
    }

    pub(super) fn phase(&self, phase: Phase) {
        if let Some(task) = self.0.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            task.phase = phase;
            task.archive = None;
        }
    }
}

pub(super) struct Tracking<'a> {
    tracker: &'a Tracker,
}
impl Drop for Tracking<'_> {
    fn drop(&mut self) {
        *self.tracker.0.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

impl Store {
    pub fn progress(&self) -> Option<Progress> {
        let mut task = self
            .tracker
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()?;
        if let (Phase::Download { received, total }, Some(path)) = (&mut task.phase, task.archive) {
            *received = fs::metadata(path).map_or(0, |m| m.len().min(*total));
        }
        Some(Progress {
            version: task.version,
            phase: task.phase,
            elapsed_secs: task.started.elapsed().as_secs(),
        })
    }
}
