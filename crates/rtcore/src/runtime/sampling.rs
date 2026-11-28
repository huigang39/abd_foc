use super::{DEFAULT_SAMPLE_RATE_HZ, MAX_SAMPLE_RATE_HZ};
use std::time::{Duration, Instant};

pub(super) struct SamplingClock {
    period: Duration,
    poll_at: Instant,
    record_at: Instant,
}

impl SamplingClock {
    pub fn new(now: Instant) -> Self {
        Self {
            period: Duration::from_secs_f64(1.0 / DEFAULT_SAMPLE_RATE_HZ as f64),
            poll_at: now,
            record_at: now,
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
        // Service commands and firmware keepalive at least every 10 ms even
        // when the requested waveform recording frequency is lower.
        advance(
            &mut self.poll_at,
            self.period.min(Duration::from_millis(10)),
            now,
        )
    }

    pub fn record_due(&mut self, now: Instant) -> bool {
        if self.period <= Duration::from_millis(10) {
            return true;
        }
        advance(&mut self.record_at, self.period, now)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lower_recording_rate_keeps_communication_responsive() {
        let now = Instant::now();
        let mut clock = SamplingClock::new(now);
        assert!(clock.set_rate(1, now));
        assert!(clock.record_due(now));
        for tick in 0..100 {
            let time = now + Duration::from_millis(tick * 10);
            assert!(clock.poll_due(time));
            assert!(!clock.record_due(time));
        }
        assert!(clock.record_due(now + Duration::from_secs(1)));
    }

    #[test]
    fn higher_rates_use_deadlines_and_do_not_burst_after_a_stall() {
        let now = Instant::now();
        let mut clock = SamplingClock::new(now);
        assert!(clock.set_rate(1000, now));
        assert!(clock.poll_due(now));
        assert!(!clock.poll_due(now + Duration::from_micros(999)));
        assert!(clock.poll_due(now + Duration::from_millis(1)));
        let delayed = now + Duration::from_millis(100);
        assert!(clock.poll_due(delayed));
        assert!(!clock.poll_due(delayed));
        assert_eq!(clock.wait(delayed), Duration::from_millis(1));
        assert!(!clock.set_rate(0, now));
        assert!(!clock.set_rate(1001, now));
    }
}
