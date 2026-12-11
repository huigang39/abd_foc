use super::{DEFAULT_SAMPLE_RATE_HZ, MAX_SAMPLE_RATE_HZ};
use std::time::{Duration, Instant};

pub(super) struct SamplingClock {
    period: Duration,
    poll_at: Instant,
    record_at: Instant,
    control_period: Option<Duration>,
    control_at: Instant,
    batch_interval: Option<Duration>,
    guest_period: Option<Duration>,
}

impl SamplingClock {
    pub fn new(now: Instant) -> Self {
        Self {
            period: Duration::from_secs_f64(1.0 / DEFAULT_SAMPLE_RATE_HZ as f64),
            poll_at: now,
            record_at: now,
            control_period: None,
            control_at: now,
            batch_interval: None,
            guest_period: None,
        }
    }

    pub fn set_rate(&mut self, hz: u32, now: Instant) -> bool {
        if !(1..=MAX_SAMPLE_RATE_HZ).contains(&hz) {
            return false;
        }
        self.period = Duration::from_secs_f64(1.0 / hz as f64);
        self.poll_at = now;
        self.record_at = now;
        true
    }

    pub fn poll_due(&mut self, now: Instant) -> bool {
        advance(
            &mut self.poll_at,
            self.batch_interval
                .unwrap_or(self.period)
                .min(self.control_period.unwrap_or(Duration::from_millis(10)))
                .min(self.guest_period.unwrap_or(Duration::from_millis(10))),
            now,
        )
    }

    pub fn record_due(&mut self, now: Instant) -> bool {
        if self.control_period.is_none() && self.period <= Duration::from_millis(10) {
            return true;
        }
        advance(&mut self.record_at, self.period, now)
    }

    pub fn set_batch_interval(&mut self, interval: Option<Duration>) {
        self.batch_interval = interval;
    }

    pub fn set_control_rate(&mut self, hz: Option<u32>, now: Instant) {
        let period = hz.map(|hz| Duration::from_secs_f64(1.0 / hz as f64));
        if period != self.control_period {
            self.control_period = period;
            self.poll_at = now;
            self.record_at = now;
            self.control_at = now;
        }
    }

    pub fn set_guest_rate(&mut self, hz: Option<u32>, now: Instant) {
        let period = hz
            .filter(|&hz| (1..=1000).contains(&hz))
            .map(|hz| Duration::from_secs_f64(1.0 / hz as f64));
        if period != self.guest_period {
            self.guest_period = period;
            if period.is_some() {
                self.poll_at = now;
            }
        }
    }

    pub fn control_due(&mut self, now: Instant) -> bool {
        self.control_period
            .is_some_and(|period| advance(&mut self.control_at, period, now))
    }

    pub fn wait(&self, now: Instant) -> Duration {
        self.poll_at
            .saturating_duration_since(now)
            .min(Duration::from_millis(10))
    }
}

fn advance(deadline: &mut Instant, period: Duration, now: Instant) -> bool {
    if now < *deadline {
        return false;
    }
    *deadline += period;
    if *deadline <= now {
        *deadline = now + period;
    }
    true
}


