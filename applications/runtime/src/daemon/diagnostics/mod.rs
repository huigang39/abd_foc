mod canfd;
mod codec;
mod mailbox;
mod status;
mod storage;

use crate::profile::{DeviceProfile, ObjectIo};
use actuator_model::status::DiagnosticFrame;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct DeviceDiagnostics {
    latest: Option<(DiagnosticFrame, Instant)>,
    mailbox: mailbox::DiagnosticsMailbox,
    canfd: canfd::DiagnosticsSlices,
}

impl DeviceDiagnostics {
    pub(super) fn reset(&mut self) {
        self.latest = None;
        self.mailbox.reset();
        self.canfd = Default::default();
    }

    pub(super) fn request_refresh(&mut self) {
        self.mailbox.request_refresh();
        self.canfd = Default::default();
    }

    pub(super) fn accept(&mut self, frame: DiagnosticFrame) {
        self.latest = Some((frame, Instant::now()));
    }

    fn stale(&self) -> bool {
        self.latest
            .as_ref()
            .is_none_or(|(_, at)| at.elapsed() > Duration::from_millis(2200))
    }

    pub(super) fn active_masks(&self) -> (u32, u32) {
        match &self.latest {
            Some((frame, _)) if !self.stale() => (frame.faults, frame.warnings),
            _ => (0, 0),
        }
    }

    pub(super) fn snapshot(&self) -> Value {
        json!({
            "sample": self.latest.as_ref().map(|(frame, _)| frame),
            "stale": self.stale()
        })
    }

    pub(super) fn poll_via_jlink(&mut self, profile: &DeviceProfile, io: &ObjectIo) {
        self.poll_via_raw(
            profile,
            |addr, buf| io.read_raw_memory(addr, buf),
            |addr, bytes| io.write_raw_memory(addr, bytes, "rtlink-diag"),
        );
    }

    pub(super) fn poll_via_raw(
        &mut self,
        profile: &DeviceProfile,
        read: impl Fn(u32, &mut [u8]) -> Result<(), String>,
        write: impl Fn(u32, &[u8]) -> Result<(), String>,
    ) {
        if let Some(frame) = self.mailbox.poll(profile, read, write) {
            self.accept(frame);
        }
    }

    pub(super) fn receive_canfd(&mut self, payload: &[u8]) {
        if let Some(frame) = self.canfd.receive(payload) {
            self.accept(frame);
        }
    }

    pub(super) fn receive_ethercat(&mut self, payload: &[u8]) {
        if let Ok(frame) = codec::decode(0, payload) {
            self.accept(frame);
        }
    }
}

#[cfg(test)]
mod tests;
