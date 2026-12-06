#[derive(Clone)]
pub(super) struct Toast {
    started: f64,
    updated: f64,
    remaining: f64,
    closing: Option<f64>,
    paused: bool,
}

impl Toast {
    pub(super) fn new(now: f64, duration: f64) -> Self {
        Self {
            started: now,
            updated: now,
            remaining: duration,
            closing: None,
            paused: false,
        }
    }

    pub(super) fn refresh(&mut self, now: f64, duration: f64) {
        if self.closing.is_some() {
            *self = Self::new(now, duration);
        } else {
            self.remaining = duration;
            self.updated = now;
        }
    }

    pub(super) fn dismiss(&mut self, now: f64) {
        self.closing.get_or_insert(now);
    }

    pub(super) fn pause(&mut self, paused: bool) {
        self.paused = paused;
    }

    pub(super) fn advance(&mut self, now: f64) -> Option<f32> {
        let elapsed = (now - self.updated).max(0.0);
        self.updated = now;
        if !self.paused && self.closing.is_none() {
            self.remaining -= elapsed;
            if self.remaining <= 0.0 {
                self.dismiss(now + self.remaining);
            }
        }
        self.paused = false;
        let enter = |time: f64| ease((time - self.started) / 0.24);
        if let Some(closing) = self.closing {
            if now - closing >= 0.20 {
                None
            } else {
                Some(enter(closing) * (1.0 - ease((now - closing) / 0.20)))
            }
        } else {
            Some(enter(now))
        }
    }
}

fn ease(progress: f64) -> f32 {
    (1.0 - (1.0 - progress.clamp(0.0, 1.0)).powi(3)) as f32
}
