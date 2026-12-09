use super::Workbench;
use crate::navigation::Mode;
use abd_core::{EventLevel, SessionEvent, SessionSink};

impl Workbench {
    pub fn message(&mut self, message: impl Into<String>, error: bool) {
        self.message_in(Mode::Configure, message, error);
    }

    pub fn runtime_message(&mut self, message: impl Into<String>, error: bool) {
        self.message_in(Mode::Operate, message, error);
    }

    pub(super) fn message_in(&mut self, mode: Mode, message: impl Into<String>, error: bool) {
        let message = message.into();
        let level = if error {
            EventLevel::Error
        } else {
            EventLevel::Success
        };
        self.recording.handle("app").event(SessionEvent::new(
            "notification",
            level,
            message.clone(),
            serde_json::json!({"workspace":format!("{mode:?}")}),
        ));
        let notifications = match mode {
            Mode::Configure => &mut self.notifications,
            Mode::Simulate => &mut self.simulation_notifications,
            Mode::Operate => &mut self.runtime_notifications,
        };
        notifications.push(level, message, self.started.elapsed().as_secs_f64());
    }
}
