use std::time::{Duration, Instant};

pub const MIN_CYCLE_US: u32 = 100;
pub const MAX_CYCLE_US: u32 = 100_000;

#[derive(Clone, Copy, Debug, Default)]
pub struct CycleStats {
    pub actual_hz: f64,
    pub missed_deadlines: u64,
    pub max_exchange_us: u64,
    pub max_interval_us: u64,
    pub max_lateness_us: u64,
    pub max_transport_us: u64,
    pub max_recording_us: u64,
    pub max_publish_us: u64,
    pub max_command_us: u64,
    pub feedback_updates: u64,
    pub feedback_hz: Option<f64>,
}

pub(super) fn prioritize_worker() -> bool {
    #[cfg(windows)]
    {
        unsafe extern "system" {
            fn GetCurrentThread() -> *mut std::ffi::c_void;
            fn SetThreadPriority(thread: *mut std::ffi::c_void, priority: i32) -> i32;
        }
        unsafe { SetThreadPriority(GetCurrentThread(), 2) != 0 }
    }
    #[cfg(not(windows))]
    {
        true
    }
}

pub(super) struct CycleClock {
    period: Duration,
    first: Instant,
    last: Option<Instant>,
    completed: u64,
    feedback: Option<(u32, Instant)>,
    pub next: Instant,
    pub stats: CycleStats,
}

impl CycleClock {
    pub fn new(cycle_us: u32, now: Instant) -> Self {
        Self {
            period: Duration::from_micros(u64::from(cycle_us)),
            first: now,
            last: None,
            completed: 0,
            feedback: None,
            next: now,
            stats: CycleStats::default(),
        }
    }

    pub fn observe_feedback(&mut self, sequence: u32, at: Instant) {
        if let Some((last, first)) = self.feedback {
            let delta = sequence.wrapping_sub(last);
            if delta == 0 || delta >= 0x8000_0000 {
                return;
            }
            self.stats.feedback_updates += 1;
            self.feedback = Some((sequence, first));
            let elapsed = at.saturating_duration_since(first).as_secs_f64();
            if elapsed > 0.0 {
                self.stats.feedback_hz =
                    Some(self.stats.feedback_updates.saturating_sub(1) as f64 / elapsed);
            }
        } else if sequence != 0 {
            self.feedback = Some((sequence, at));
            self.stats.feedback_updates = 1;
        }
    }

    pub fn complete(&mut self, started: Instant, finished: Instant) {
        let lateness = started.saturating_duration_since(self.next);
        self.stats.max_lateness_us = self.stats.max_lateness_us.max(lateness.as_micros() as u64);
        self.stats.max_exchange_us = self
            .stats
            .max_exchange_us
            .max(finished.saturating_duration_since(started).as_micros() as u64);
        if let Some(previous) = self.last {
            self.stats.max_interval_us = self
                .stats
                .max_interval_us
                .max(started.saturating_duration_since(previous).as_micros() as u64);
        } else {
            self.first = started;
        }
        self.last = Some(started);
        self.completed += 1;
        let elapsed = started.saturating_duration_since(self.first).as_secs_f64();
        if elapsed > 0.0 {
            self.stats.actual_hz = self.completed.saturating_sub(1) as f64 / elapsed;
        }
        self.next += self.period;
        if self.next <= finished {
            let missed =
                (finished.duration_since(self.next).as_nanos() / self.period.as_nanos() + 1) as u64;
            self.stats.missed_deadlines += missed;
            self.next += self.period.mul_f64(missed as f64);
        }
    }
}

pub(super) fn receive<T>(
    rx: &std::sync::mpsc::Receiver<T>,
    wait: Duration,
    waiter: &rtcore::runtime::wait::DeadlineWaiter,
) -> Result<T, std::sync::mpsc::RecvTimeoutError> {
    if wait >= Duration::from_millis(1) {
        return rx.recv_timeout(wait);
    }
    match rx.try_recv() {
        Ok(command) => return Ok(command),
        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
            return Err(std::sync::mpsc::RecvTimeoutError::Disconnected);
        }
        Err(std::sync::mpsc::TryRecvError::Empty) => {}
    }
    waiter.wait(wait);
    rx.try_recv().map_err(|error| match error {
        std::sync::mpsc::TryRecvError::Empty => std::sync::mpsc::RecvTimeoutError::Timeout,
        std::sync::mpsc::TryRecvError::Disconnected => {
            std::sync::mpsc::RecvTimeoutError::Disconnected
        }
    })
}
