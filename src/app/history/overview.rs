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
pub(super) struct Overview {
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
                    self.error = Some("全览图读取任务已退出。".into());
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
