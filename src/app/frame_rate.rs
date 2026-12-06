use std::time::Duration;

#[derive(Default)]
pub(super) struct FrameRate {
    last_frame: Option<u64>,
    window_start: Option<Duration>,
    intervals: u32,
    fps: Option<f64>,
}

impl FrameRate {
    pub fn observe(&mut self, frame: u64, now: Duration) {
        if self.last_frame == Some(frame) {
            return;
        }
        self.last_frame = Some(frame);
        let Some(start) = self.window_start else {
            self.window_start = Some(now);
            return;
        };
        self.intervals += 1;
        let elapsed = now.saturating_sub(start);
        if elapsed >= Duration::from_secs(1) {
            self.fps = Some(f64::from(self.intervals) / elapsed.as_secs_f64());
            self.window_start = Some(now);
            self.intervals = 0;
        }
    }

    pub fn fps(&self) -> Option<f64> {
        self.fps
    }
}


