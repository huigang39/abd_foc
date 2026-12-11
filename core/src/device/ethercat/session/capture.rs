use crate::{EventLevel, Sample, SampleSink, SessionEvent, SessionSink};
use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Instant,
};

pub(super) struct Capture {
    pub samples: VecDeque<Sample>,
    pub sink: Option<Box<dyn SampleSink>>,
    pub diagnostics: Option<Arc<dyn SessionSink>>,
    report: Option<crate::DeviceReport>,
    report_time: Instant,
    statistics_time: Instant,
    started: Instant,
    session: u64,
}

impl Default for Capture {
    fn default() -> Self {
        Self {
            samples: VecDeque::new(),
            sink: None,
            diagnostics: None,
            report: None,
            report_time: Instant::now(),
            statistics_time: Instant::now(),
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
        self.report = None;
        self.event(SessionEvent::new(
            "capture_start",
            EventLevel::Info,
            "EtherCAT 波形采集开始",
            serde_json::json!({"source_session":self.session.to_string()}),
        ));
    }

    pub fn event(&self, event: SessionEvent) {
        if let Some(sink) = &self.diagnostics {
            sink.event(event);
        }
    }

    pub fn observe(&mut self, state: &super::Snapshot) {
        if self.diagnostics.is_none() {
            return;
        }
        if state.profile == crate::ethercat::profile::Kind::AbdFoc {
            let report = crate::ethercat::device::report(state);
            let mut previous = self.report;
            if let Some(previous) = &mut previous {
                previous.calibration_progress = report.calibration_progress;
            }
            if previous != Some(report)
                || (self.report != Some(report) && self.report_time.elapsed().as_millis() >= 100)
            {
                self.event(SessionEvent::new("pdo_status", EventLevel::Info, "EtherCAT 设备状态", serde_json::json!({
                    "faults":report.faults,"statusword":report.statusword,"valid":report.valid,"mode":report.mode,
                    "calibrating":report.calibrating,"calibrated":report.calibrated,
                    "calibration_error":report.calibration_error,"calibration_progress":report.calibration_progress,
                    "source_session":self.session.to_string(),"time_s":state.telemetry.time,
                })));
                self.report = Some(report);
                self.report_time = Instant::now();
            }
        }
        if !state.running || self.statistics_time.elapsed().as_secs_f64() >= 1.0 {
            self.event(SessionEvent::new(
                "bus_stats",
                EventLevel::Info,
                "EtherCAT 收发统计",
                super::recording::statistics(state),
            ));
            self.statistics_time = Instant::now();
        }
    }

    pub fn record(&mut self, mut sample: Sample) -> (Sample, Option<String>) {
        sample.session = self.session;
        sample.time = self.started.elapsed().as_secs_f64();
        if let Some(sink) = &self.diagnostics {
            sink.sample(sample.clone());
        }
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
