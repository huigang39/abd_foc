mod canfd;
mod codec;
mod mailbox;
mod status;
mod storage;

use crate::profile::{DeviceProfile, ObjectIo};
use actuator_model::status::DiagnosticFrame;
use rt_shared::drive_error::{FAULT_WORD_COUNT, FaultWords, words_any};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct DeviceDiagnostics {
    latest: Option<(DiagnosticFrame, Instant, u64)>,
    aux_words: Option<(FaultWords, FaultWords, Instant, u64)>,
    mask_generation: u64,
    valid_mask_generation: u64,
    mailbox: mailbox::DiagnosticsMailbox,
    canfd: canfd::DiagnosticsSlices,
}

impl DeviceDiagnostics {
    pub(super) fn reset(&mut self) {
        self.latest = None;
        self.aux_words = None;
        self.mask_generation = 0;
        self.valid_mask_generation = 0;
        self.mailbox.reset();
        self.canfd = Default::default();
    }

    pub(super) fn request_refresh(&mut self) {
        self.mailbox.request_refresh();
        self.canfd = Default::default();
    }

    pub(super) fn mask_generation(&self) -> u64 {
        self.mask_generation
    }

    pub(super) fn invalidate_masks_through(&mut self, generation: u64) {
        self.valid_mask_generation = self.valid_mask_generation.max(generation);
    }

    pub(super) fn accept(&mut self, mut frame: DiagnosticFrame) {
        let now = Instant::now();
        self.mask_generation += 1;
        let generation = self.mask_generation;
        if let Some((af, aw, aux_at, aux_gen)) = self.aux_words
            && aux_gen > self.valid_mask_generation
            && ((!words_any(&af) && !words_any(&aw))
                || aux_at.elapsed() <= Duration::from_millis(2200))
        {
            frame.faults = af;
            frame.warnings = aw;
        }
        self.latest = Some((frame, now, generation));
    }

    pub(super) fn accept_aux_faults(&mut self, faults: FaultWords, warnings: FaultWords) {
        let now = Instant::now();
        self.mask_generation += 1;
        let generation = self.mask_generation;
        self.aux_words = Some((faults, warnings, now, generation));
        if let Some((frame, at, frame_gen)) = self.latest.as_mut() {
            frame.faults = faults;
            frame.warnings = warnings;
            *at = now;
            *frame_gen = generation;
        }
    }

    fn stale(&self) -> bool {
        self.latest
            .as_ref()
            .is_none_or(|(_, at, _)| at.elapsed() > Duration::from_millis(2200))
    }

    pub(super) fn active_masks_after(&self, min_generation: u64) -> (FaultWords, FaultWords) {
        let cutoff = self.valid_mask_generation.max(min_generation);
        if let Some((af, aw, at, aux_gen)) = self.aux_words
            && aux_gen > cutoff
        {
            if (words_any(&af) || words_any(&aw)) && at.elapsed() > Duration::from_millis(2200) {
                return ([0; FAULT_WORD_COUNT], [0; FAULT_WORD_COUNT]);
            }
            return (af, aw);
        }
        match &self.latest {
            Some((frame, _, frame_gen)) if !self.stale() && *frame_gen > cutoff => {
                (frame.faults, frame.warnings)
            }
            _ => ([0; FAULT_WORD_COUNT], [0; FAULT_WORD_COUNT]),
        }
    }

    pub(super) fn active_masks(&self) -> (FaultWords, FaultWords) {
        self.active_masks_after(0)
    }

    pub(super) fn active_faults_after(&self, min_generation: u64) -> FaultWords {
        self.active_masks_after(min_generation).0
    }

    pub(super) fn storage_region(&self, key: &str) -> Option<(u32, u32)> {
        let (frame, _, _) = self.latest.as_ref()?;
        if self.stale() {
            return None;
        }
        let usage = frame.storage.get(key)?;
        (usage.capacity_bytes > 0).then_some((usage.address, usage.capacity_bytes))
    }

    pub(super) fn sound_current_limit_a(&self) -> Option<f64> {
        let (frame, _, _) = self.latest.as_ref()?;
        if self.stale() {
            return None;
        }
        let lim = f64::from(frame.sound?.current_limit_a);
        (lim.is_finite() && lim > 0.0).then_some(lim)
    }

    pub(super) fn storage_readonly(&self, key: &str) -> bool {
        self.latest.as_ref().is_some_and(|(frame, _, _)| {
            !self.stale() && frame.storage.get(key).is_some_and(|u| u.readonly)
        })
    }

    pub(super) fn snapshot(&self) -> Value {
        json!({
            "sample": self.latest.as_ref().map(|(frame, _, _)| frame),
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
