mod canfd;
mod codec;
mod mailbox;
mod status;
mod storage;

use crate::profile::{DeviceProfile, ObjectIo};
use rt_shared::drive_error::{FAULT_WORD_COUNT, FaultWords, words_any};
use rt_shared::model::status::{DiagnosticFrame, GwCalibrationReport};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

pub(in crate::daemon) const DIAG_MAGIC: u32 = 0x3147_4444;
pub(in crate::daemon) const EXT_MAGIC: u32 = 0x3154_4c46;
pub(in crate::daemon) const CPU_MAGIC: u32 = 0x3155_5043;
pub(in crate::daemon) const TELEMETRY_MAGIC: u32 = 0x314d_4c54;
pub(in crate::daemon) const PROFILER_MAGIC: u32 = 0x3146_5250;
pub(in crate::daemon) const EVENT_LOG_MAGIC: u32 = 0x314c_5645;
pub(in crate::daemon) const GW_CAL_MAGIC: u32 = 0x3143_5747;
pub(in crate::daemon) const TIMING_MAGIC: u32 = 0x314d_4954;
pub(in crate::daemon) const SOUND_MAGIC: u32 = 0x3144_4e53;
pub(super) const PROF_PAGE_BASE: u32 = 2;
pub(super) const GW_CAL_PAGE: u32 = 6;
pub(super) const ISR_LOG_PAGE_BASE: u32 = 7;
pub(super) const FG_LOG_PAGE_BASE: u32 = 18;
pub(super) const RESET_PAGE: u32 = 29;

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

    pub(super) fn queue_reset(&mut self, mask: u32) {
        self.mailbox.queue_reset(mask);
        self.canfd.queue_reset(mask);
    }

    pub(super) fn profiling_snapshot(&self) -> Value {
        json!({
            "stale": self.stale(),
            "profiling": self.latest.as_ref().and_then(|(frame, _, _)| frame.profiling.as_ref())
        })
    }

    pub(super) fn event_log_snapshot(&self, domain: Option<&str>) -> Value {
        let mut log = self
            .latest
            .as_ref()
            .and_then(|(frame, _, _)| frame.event_log.clone());
        if let (Some(filter), Some(ev_log)) = (domain, log.as_mut())
            && matches!(filter, "isr" | "foreground")
        {
            ev_log.events.retain(|e| e.domain == filter);
        }
        json!({
            "stale": self.stale(),
            "eventLog": log
        })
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

    pub(super) fn gw_calibration_report(&self) -> Option<&GwCalibrationReport> {
        let (frame, _, _) = self.latest.as_ref()?;
        frame.gw_calibration.as_ref()
    }

    pub(super) fn has_frame(&self) -> bool {
        self.latest.is_some()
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

pub(crate) fn poll_complete_once(
    profile: &DeviceProfile,
    reset_mask: u32,
    read: impl Fn(u32, &mut [u8]) -> Result<(), String>,
    write: impl Fn(u32, &[u8]) -> Result<(), String>,
    step: impl Fn(),
) -> Result<DiagnosticFrame, String> {
    let mut mbox = mailbox::DiagnosticsMailbox::default();
    if reset_mask != 0 {
        mbox.queue_reset(reset_mask);
    }
    let deadline = Instant::now() + Duration::from_secs(3);
    for _ in 0..128 {
        step();
        if let Some(frame) = mbox.poll(profile, &read, &write) {
            return Ok(frame);
        }
        if Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Err("读取设备诊断信息超时, 请确认设备在线且已启用诊断支持".into())
}

#[cfg(test)]
mod tests;
