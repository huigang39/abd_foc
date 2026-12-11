use crate::scope::{MAX_HISTORY_SAMPLES, Signal, SignalCatalog};
use crate::Sample;
use std::{
    collections::VecDeque,
    sync::{Arc, mpsc},
};

const RESTORE_BATCH: usize = 2048;
type Samples = VecDeque<Sample>;
type RetiredCopy = (Arc<Samples>, mpsc::Receiver<Samples>);

struct SnapshotCopy {
    display: Arc<Samples>,
    result: Option<mpsc::Receiver<Samples>>,
    retired: mpsc::Sender<RetiredCopy>,
}

impl SnapshotCopy {
    fn start(display: Arc<Samples>, work: impl FnOnce() -> Samples + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel();
        let (retired, reclaim) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(work());
            if let Ok(value) = reclaim.recv() {
                drop(value);
            }
        });
        Self {
            display,
            result: Some(rx),
            retired,
        }
    }
}

impl Drop for SnapshotCopy {
    fn drop(&mut self) {
        if let Some(result) = self.result.take() {
            let _ = self
                .retired
                .send((std::mem::take(&mut self.display), result));
        }
    }
}

#[derive(Default)]
pub struct ScopeBuffer {
    samples: Samples,
    session: Option<u64>,
    last_time: Option<f64>,
    retention: f64,
    catalog: SignalCatalog,
    overview: crate::scope::overview::Overview,
    restoring: Option<SnapshotCopy>,
}

fn obsolete(samples: &Samples, incoming: &Samples, retention: f64) -> usize {
    let excess = samples
        .len()
        .saturating_add(incoming.len())
        .saturating_sub(MAX_HISTORY_SAMPLES);
    let expired = if retention > 0.0 {
        incoming
            .back()
            .or_else(|| samples.back())
            .map_or(0, |last| {
                samples.partition_point(|sample| sample.time < last.time - retention)
            })
    } else {
        0
    };
    excess.max(expired).min(samples.len())
}

fn merge(mut samples: Samples, incoming: Samples, retention: f64) -> Samples {
    let remove = obsolete(&samples, &incoming, retention);
    samples.drain(..remove);
    samples.extend(incoming);
    samples
}

impl ScopeBuffer {
    pub fn snapshot(&mut self) -> Arc<Samples> {
        self.restore();
        if let Some(copy) = &self.restoring {
            return copy.display.clone();
        }
        let display = Arc::new(std::mem::take(&mut self.samples));
        let source = display.clone();
        self.restoring = Some(SnapshotCopy::start(display.clone(), move || {
            let mut samples = Samples::with_capacity(MAX_HISTORY_SAMPLES);
            samples.extend(source.iter().cloned());
            samples
        }));
        display
    }

    fn restore(&mut self) {
        let Some(copy) = &self.restoring else {
            return;
        };
        let Ok(samples) = copy.result.as_ref().unwrap().try_recv() else {
            return;
        };
        let incoming = std::mem::take(&mut self.samples);
        let retirement = obsolete(&samples, &incoming, self.retention);
        if incoming.len().saturating_add(retirement) > RESTORE_BATCH {
            let retention = self.retention;
            self.restoring = Some(SnapshotCopy::start(copy.display.clone(), move || {
                merge(samples, incoming, retention)
            }));
        } else {
            self.samples = merge(samples, incoming, self.retention);
            self.restoring = None;
        }
    }

    pub fn set_retention(&mut self, seconds: f64) {
        self.retention = if seconds.is_finite() && seconds > 0.0 {
            seconds
        } else {
            0.0
        };
        self.restore();
        self.trim();
    }

    pub fn push(&mut self, samples: impl IntoIterator<Item = Sample>) {
        self.restore();
        for sample in samples {
            if !sample.time.is_finite() || sample.time < 0.0 {
                continue;
            }
            if self.session != Some(sample.session) {
                self.clear();
                self.session = Some(sample.session);
            }
            if self.last_time.is_some_and(|last| sample.time <= last) {
                continue;
            }
            if self.restoring.is_none() && self.samples.capacity() < MAX_HISTORY_SAMPLES {
                self.samples
                    .reserve_exact(MAX_HISTORY_SAMPLES - self.samples.len());
            }
            if self.samples.len() >= MAX_HISTORY_SAMPLES {
                self.samples.pop_front();
            }
            self.catalog.observe(&sample);
            self.overview.push(&sample);
            self.last_time = Some(sample.time);
            self.samples.push_back(sample);
        }
        self.trim();
    }

    fn trim(&mut self) {
        if self.retention <= 0.0 {
            return;
        }
        let Some(end) = self.samples.back().map(|s| s.time) else {
            return;
        };
        while self
            .samples
            .front()
            .is_some_and(|s| s.time < end - self.retention)
        {
            self.samples.pop_front();
        }
    }

    pub fn clear(&mut self) {
        self.restoring = None;
        let samples = std::mem::take(&mut self.samples);
        if samples.len() > RESTORE_BATCH {
            std::thread::spawn(move || drop(samples));
        }
        self.session = None;
        self.last_time = None;
        self.catalog.clear();
        self.overview = Default::default();
    }

    pub fn overview(&self, signal: &Signal, budget: usize) -> Vec<[f64; 2]> {
        self.overview.points(signal, budget)
    }

    pub fn available_signals(&self) -> Vec<Signal> {
        self.catalog.signals()
    }

    pub fn samples(&self) -> &Samples {
        self.restoring
            .as_ref()
            .map_or(&self.samples, |copy| copy.display.as_ref())
    }

    pub fn len(&self) -> usize {
        self.samples().len()
    }

    pub fn is_empty(&self) -> bool {
        self.samples().is_empty()
    }
}


