//! Convert absolute ticks to seconds across all tracks in one MIDI file.

struct Segment {
    tick: u64,
    start_s: f64,
    tempo_us: f64,
}

impl Segment {
    fn seconds_at(&self, tick: u64, ppq: f64) -> f64 {
        self.start_s + ((tick - self.tick) as f64 / ppq) * (self.tempo_us / 1_000_000.)
    }
}

pub(super) struct TempoMap {
    ppq: f64,
    segments: Vec<Segment>,
}

impl TempoMap {
    pub(super) fn new(ppq: f64, mut changes: Vec<(u64, f64)>) -> Self {
        // A stable sort preserves the last tempo in file order at a shared tick.
        changes.sort_by_key(|e| e.0);
        let mut segments = Vec::with_capacity(changes.len() + 1);
        segments.push(Segment {
            tick: 0,
            start_s: 0.,
            tempo_us: 500_000.,
        });
        for (tick, tempo_us) in changes {
            let current = segments.last_mut().unwrap();
            if tick == current.tick {
                current.tempo_us = tempo_us;
            } else {
                let start_s = current.seconds_at(tick, ppq);
                segments.push(Segment {
                    tick,
                    start_s,
                    tempo_us,
                });
            }
        }
        Self { ppq, segments }
    }

    pub(super) fn seconds_at(&self, tick: u64) -> f64 {
        // The initial 120 BPM segment starts at tick zero, even with no events.
        let end = self.segments.partition_point(|s| s.tick <= tick);
        self.segments[end - 1].seconds_at(tick, self.ppq)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_at_boundaries_include_prior_tempos_and_keep_the_last_change() {
        let map = TempoMap::new(
            480.,
            vec![(960, 250_000.), (480, 800_000.), (480, 1_000_000.)],
        );
        assert_eq!(map.seconds_at(0), 0.);
        assert_eq!(map.seconds_at(480), 0.5);
        assert_eq!(map.seconds_at(720), 1.);
        assert_eq!(map.seconds_at(960), 1.5);
        assert_eq!(map.seconds_at(1440), 1.75);
        assert_eq!(TempoMap::new(480., vec![]).seconds_at(480), 0.5);
        assert_eq!(
            TempoMap::new(480., vec![(0, 250_000.)]).seconds_at(480),
            0.25
        );
    }
}
