use rtcore::{Sample, SampleSink};
use std::{
    collections::VecDeque,
    sync::atomic::{AtomicU64, Ordering},
    time::Instant,
};

pub(super) struct Capture {
    pub samples: VecDeque<Sample>,
    pub sink: Option<Box<dyn SampleSink>>,
    started: Instant,
    session: u64,
}

impl Default for Capture {
    fn default() -> Self {
        Self {
            samples: VecDeque::new(),
            sink: None,
            started: Instant::now(),
            session: 0,
        }
    }
}

impl Capture {
    pub fn begin(&mut self) {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        self.session = (1 << 63) | NEXT.fetch_add(1, Ordering::Relaxed);
        self.started = Instant::now();
        self.samples.clear();
    }

    pub fn record(&mut self, mut sample: Sample) -> (Sample, Option<String>) {
        sample.session = self.session;
        sample.time = self.started.elapsed().as_secs_f64();
        let error = self
            .sink
            .as_mut()
            .and_then(|sink| sink.record(sample.clone()).err());
        if error.is_some() {
            self.sink = None;
        }
        self.samples.push_back(sample.clone());
        while self.samples.len() > 6000 {
            self.samples.pop_front();
        }
        (sample, error)
    }
}
