use super::codec::decode;
use crate::daemon::sdo::{self, word};
use crate::profile::DeviceProfile;
use rt_shared::model::status::{
    CpuLoadDiagnostics, DiagnosticFrame, EventLogDiagnostics, GwCalibrationReport,
    ModuleProfileEntry, ProfilingDiagnostics, RuntimeEventEntry, profiler_module_meta,
    runtime_event_from_raw,
};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::{
    CPU_MAGIC, EVENT_LOG_MAGIC, EXT_MAGIC, FG_LOG_PAGE_BASE, GW_CAL_MAGIC, GW_CAL_PAGE,
    ISR_LOG_PAGE_BASE, PROF_PAGE_BASE, PROFILER_MAGIC, RESET_PAGE, TELEMETRY_MAGIC,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PendingOp {
    Page(u32),
    Reset(u32),
}

#[derive(Default)]
struct TelemetryMeta {
    profiling_enabled: bool,
    event_log_enabled: bool,
    counter_hz: u32,
    generation: u32,
    isr_count: u8,
    fg_count: u8,
    isr_dropped: u32,
    fg_dropped: u32,
    isr_latest_seq: u32,
    fg_latest_seq: u32,
}

#[derive(Default)]
pub(super) struct DiagnosticsMailbox {
    sequence: u32,
    pending_packet: Option<([u8; 64], u32, PendingOp, Instant)>,
    staged_frame: Option<DiagnosticFrame>,
    staged_meta: TelemetryMeta,
    staged_modules: Vec<ModuleProfileEntry>,
    staged_isr_events: Vec<RuntimeEventEntry>,
    staged_fg_events: Vec<RuntimeEventEntry>,
    queued_pages: VecDeque<u32>,
    cached_isr_events: Vec<RuntimeEventEntry>,
    cached_fg_events: Vec<RuntimeEventEntry>,
    cached_isr_seq: u32,
    cached_fg_seq: u32,
    cached_isr_count: u8,
    cached_fg_count: u8,
    cached_boot: u32,
    cached_gw_cal: Option<GwCalibrationReport>,
    cached_gw_cal_seq: u32,
    pending_reset_mask: u32,
    next_due: Option<Instant>,
    unsupported: bool,
    ext_unsupported: bool,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn decode_profile_module(
    header: u32,
    calls: u32,
    latest_ticks: u32,
    min_ticks: u32,
    max_ticks: u32,
    total_lo: u32,
    total_hi: u32,
    overruns: u32,
    counter_hz: u32,
) -> ModuleProfileEntry {
    let id = (header & 0xff) as u8;
    let domain_id = ((header >> 8) & 0xff) as u8;
    let budget_us = (header >> 16) as u16;
    let (key, label, default_domain) = profiler_module_meta(id);
    let domain = if domain_id == 0 {
        "isr"
    } else if domain_id == 1 {
        "background"
    } else {
        default_domain
    };
    let total_ticks = u64::from(total_lo) | (u64::from(total_hi) << 32);
    let scale = if counter_hz > 0 {
        1_000_000.0 / f64::from(counter_hz)
    } else {
        0.0
    };
    let total_us = (total_ticks as f64) * scale;
    let avg_us = if calls > 0 {
        total_us / f64::from(calls)
    } else {
        0.0
    };
    ModuleProfileEntry {
        id,
        key: key.to_owned(),
        label: label.to_owned(),
        domain: domain.to_owned(),
        calls,
        latest_us: f64::from(latest_ticks) * scale,
        min_us: if calls > 0 {
            f64::from(min_ticks) * scale
        } else {
            0.0
        },
        max_us: f64::from(max_ticks) * scale,
        avg_us,
        total_us,
        budget_us,
        overruns,
    }
}

pub(super) fn merge_events(
    isr: &[RuntimeEventEntry],
    fg: &[RuntimeEventEntry],
) -> Vec<RuntimeEventEntry> {
    let mut merged = Vec::with_capacity(isr.len() + fg.len());
    merged.extend(isr.iter().cloned());
    merged.extend(fg.iter().cloned());
    merged.sort_by(|a, b| {
        b.timestamp_us
            .cmp(&a.timestamp_us)
            .then_with(|| b.sequence.cmp(&a.sequence))
            .then_with(|| a.domain.cmp(&b.domain))
    });
    merged
}

impl DiagnosticsMailbox {
    pub(super) fn reset(&mut self) {
        self.pending_packet = None;
        self.staged_frame = None;
        self.staged_meta = TelemetryMeta::default();
        self.staged_modules.clear();
        self.staged_isr_events.clear();
        self.staged_fg_events.clear();
        self.queued_pages.clear();
        self.cached_isr_events.clear();
        self.cached_fg_events.clear();
        self.cached_isr_seq = 0;
        self.cached_fg_seq = 0;
        self.cached_isr_count = 0;
        self.cached_fg_count = 0;
        self.cached_boot = 0;
        self.cached_gw_cal = None;
        self.cached_gw_cal_seq = 0;
        self.pending_reset_mask = 0;
        self.next_due = None;
        self.unsupported = false;
        self.ext_unsupported = false;
    }

    pub(super) fn request_refresh(&mut self) {
        self.pending_packet = None;
        self.staged_frame = None;
        self.staged_modules.clear();
        self.staged_isr_events.clear();
        self.staged_fg_events.clear();
        self.queued_pages.clear();
        self.next_due = None;
    }

    pub(super) fn queue_reset(&mut self, mask: u32) {
        self.pending_reset_mask |= mask & 3;
        if (mask & 2) != 0 {
            self.cached_isr_events.clear();
            self.cached_fg_events.clear();
            self.cached_isr_seq = 0;
            self.cached_fg_seq = 0;
            self.cached_isr_count = 0;
            self.cached_fg_count = 0;
        }
        self.next_due = None;
    }

    fn finish_staged(&mut self) -> Option<DiagnosticFrame> {
        let mut frame = self.staged_frame.take()?;
        let meta = std::mem::take(&mut self.staged_meta);
        if meta.profiling_enabled {
            let mut modules = std::mem::take(&mut self.staged_modules);
            modules.sort_by_key(|m| m.id);
            frame.profiling = Some(ProfilingDiagnostics {
                enabled: true,
                counter_hz: meta.counter_hz,
                generation: meta.generation,
                modules,
            });
        } else {
            self.staged_modules.clear();
        }
        if meta.event_log_enabled {
            if !self.staged_isr_events.is_empty() || meta.isr_count == 0 {
                self.cached_isr_events = std::mem::take(&mut self.staged_isr_events);
                self.cached_isr_seq = meta.isr_latest_seq;
                self.cached_isr_count = meta.isr_count;
            }
            if !self.staged_fg_events.is_empty() || meta.fg_count == 0 {
                self.cached_fg_events = std::mem::take(&mut self.staged_fg_events);
                self.cached_fg_seq = meta.fg_latest_seq;
                self.cached_fg_count = meta.fg_count;
            }
            self.cached_boot = frame.boot;
            frame.event_log = Some(EventLogDiagnostics {
                enabled: true,
                capacity: 64,
                isr_count: meta.isr_count,
                fg_count: meta.fg_count,
                isr_dropped: meta.isr_dropped,
                fg_dropped: meta.fg_dropped,
                isr_latest_seq: meta.isr_latest_seq,
                fg_latest_seq: meta.fg_latest_seq,
                events: merge_events(&self.cached_isr_events, &self.cached_fg_events),
            });
        } else {
            self.staged_isr_events.clear();
            self.staged_fg_events.clear();
        }
        frame.gw_calibration = self.cached_gw_cal.clone();
        self.next_due = Some(Instant::now() + Duration::from_millis(500));
        Some(frame)
    }

    pub(super) fn poll(
        &mut self,
        profile: &DeviceProfile,
        read_raw: impl Fn(u32, &mut [u8]) -> Result<(), String>,
        write_raw: impl Fn(u32, &[u8]) -> Result<(), String>,
    ) -> Option<DiagnosticFrame> {
        if self.unsupported {
            return None;
        }
        if self.pending_packet.is_none()
            && self.staged_frame.is_none()
            && self.pending_reset_mask == 0
            && self.next_due.is_some_and(|due| Instant::now() < due)
        {
            return None;
        }
        let base = sdo::address(profile)?;
        let Ok(header) = sdo::read_header(base, &read_raw) else {
            self.next_due = Some(Instant::now() + Duration::from_secs(1));
            return None;
        };
        let boot = word(&header, 2);
        let session_id = 0x5254_4C4Bu32;

        if self.pending_packet.is_none() {
            let (op, page_word, arg1) =
                if self.staged_frame.is_none() && self.pending_reset_mask != 0 {
                    let mask = self.pending_reset_mask;
                    (PendingOp::Reset(mask), RESET_PAGE, mask)
                } else if let Some(next_page) = self.queued_pages.pop_front() {
                    (PendingOp::Page(next_page), next_page, 0)
                } else if self.staged_frame.is_some() {
                    (PendingOp::Page(1), 1, 0)
                } else {
                    (PendingOp::Page(0), 0, 0)
                };
            self.sequence = self.sequence.wrapping_add(1).max(1);
            let mut pkt = [0u8; 64];
            for (idx, val) in [
                self.sequence,
                session_id,
                8u32,
                page_word,
                arg1,
                0,
                0,
                0,
                boot,
            ]
            .into_iter()
            .enumerate()
            {
                pkt[idx * 4..idx * 4 + 4].copy_from_slice(&val.to_le_bytes());
            }
            let crc = crc32fast::hash(&pkt[..60]);
            pkt[60..64].copy_from_slice(&crc.to_le_bytes());
            if write_raw(base + 20, &pkt[4..]).is_ok() && write_raw(base + 16, &pkt[..4]).is_ok() {
                self.pending_packet = Some((pkt, boot, op, Instant::now()));
            } else {
                self.request_refresh();
                self.next_due = Some(Instant::now() + Duration::from_secs(1));
                return None;
            }
        }

        let (pkt, expected_boot, op, sent_at) = self.pending_packet?;
        if boot != expected_boot {
            self.request_refresh();
            return None;
        }
        let mut resp = [0u8; 256];
        if read_raw(base + 80, &mut resp).is_err() {
            if sent_at.elapsed() > Duration::from_secs(2) {
                self.request_refresh();
                self.next_due = Some(Instant::now() + Duration::from_secs(1));
            }
            return None;
        }
        if word(&resp, 0) != word(&pkt, 0)
            || word(&resp, 44) != session_id
            || word(&resp, 45) != word(&pkt, 15)
            || crc32fast::hash(&resp[..252]) != word(&resp, 63)
        {
            if sent_at.elapsed() > Duration::from_millis(800) {
                self.request_refresh();
                self.next_due = Some(Instant::now() + Duration::from_millis(700));
            }
            return None;
        }
        self.pending_packet = None;
        if word(&resp, 2) != expected_boot {
            self.request_refresh();
            self.next_due = Some(Instant::now() + Duration::from_millis(300));
            return None;
        }
        let status_code = word(&resp, 1);
        match op {
            PendingOp::Reset(mask) => {
                self.pending_reset_mask &= !mask;
                self.next_due = None;
                None
            }
            PendingOp::Page(0) => {
                if status_code != 1 {
                    if matches!(status_code, 2 | 3 | 7) {
                        self.unsupported = true;
                    }
                    self.next_due = Some(Instant::now() + Duration::from_secs(1));
                    return None;
                }
                let mut frame = decode(boot, &resp[28..176]).ok()?;
                frame.storage = super::storage::from_mailbox(&resp);
                if self.ext_unsupported {
                    self.next_due = Some(Instant::now() + Duration::from_millis(500));
                    return Some(frame);
                }
                self.staged_meta = TelemetryMeta::default();
                self.staged_modules.clear();
                self.staged_isr_events.clear();
                self.staged_fg_events.clear();
                self.queued_pages.clear();
                self.staged_frame = Some(frame);
                None
            }
            PendingOp::Page(1) => {
                if status_code == 1 && word(&resp, 7) == EXT_MAGIC {
                    let (extra, cpu_word, tele_word) = (5usize, 18usize, 24usize);
                    if let Some(frame) = self.staged_frame.as_mut() {
                        for i in 0..extra {
                            frame.faults[i + 1] = word(&resp, 8 + i);
                            frame.warnings[i + 1] = word(&resp, 8 + extra + i);
                        }
                        if word(&resp, cpu_word) == CPU_MAGIC {
                            frame.cpu = Some(CpuLoadDiagnostics {
                                background_busy_bp: word(&resp, cpu_word + 1).min(10_000),
                                background_peak_us: word(&resp, cpu_word + 2),
                                background_skipped: word(&resp, cpu_word + 3),
                                communication_skipped: word(&resp, cpu_word + 4),
                                communication_hz: word(&resp, cpu_word + 5),
                            });
                        }
                    }
                    if word(&resp, tele_word) == TELEMETRY_MAGIC {
                        let packed = word(&resp, tele_word + 1);
                        let flags = packed & 0xff;
                        let prof_count = ((packed >> 8) & 0xff) as usize;
                        let isr_count = ((packed >> 16) & 0xff) as u8;
                        let fg_count = ((packed >> 24) & 0xff) as u8;
                        let counter_hz = word(&resp, tele_word + 2);
                        let isr_latest_seq = word(&resp, tele_word + 3);
                        let fg_latest_seq = word(&resp, tele_word + 4);
                        let isr_dropped = word(&resp, tele_word + 5);
                        let fg_dropped = word(&resp, tele_word + 6);
                        let generation = word(&resp, tele_word + 7);
                        self.staged_meta = TelemetryMeta {
                            profiling_enabled: (flags & 1) != 0,
                            event_log_enabled: (flags & 2) != 0,
                            counter_hz,
                            generation,
                            isr_count,
                            fg_count,
                            isr_dropped,
                            fg_dropped,
                            isr_latest_seq,
                            fg_latest_seq,
                        };
                        if (flags & 1) != 0 && prof_count > 0 {
                            let pages = prof_count.div_ceil(4).min(4) as u32;
                            for p in 0..pages {
                                self.queued_pages.push_back(PROF_PAGE_BASE + p);
                            }
                        }
                        if (flags & 2) != 0 {
                            let boot_changed = self.cached_boot != expected_boot;
                            if isr_count > 0
                                && (boot_changed
                                    || isr_latest_seq != self.cached_isr_seq
                                    || isr_count != self.cached_isr_count)
                            {
                                let pages = usize::from(isr_count).div_ceil(6).min(11) as u32;
                                for p in 0..pages {
                                    self.queued_pages.push_back(ISR_LOG_PAGE_BASE + p);
                                }
                            }
                            if fg_count > 0
                                && (boot_changed
                                    || fg_latest_seq != self.cached_fg_seq
                                    || fg_count != self.cached_fg_count)
                            {
                                let pages = usize::from(fg_count).div_ceil(6).min(11) as u32;
                                for p in 0..pages {
                                    self.queued_pages.push_back(FG_LOG_PAGE_BASE + p);
                                }
                            }
                        }
                    }
                    if word(&resp, 32) == GW_CAL_MAGIC {
                        let seq = word(&resp, 33);
                        let boot_changed = self.cached_boot != expected_boot;
                        if seq != 0 && (boot_changed || seq != self.cached_gw_cal_seq) {
                            self.queued_pages.push_back(GW_CAL_PAGE);
                        }
                    }
                } else if matches!(status_code, 2 | 3 | 7) {
                    self.ext_unsupported = true;
                }
                if self.queued_pages.is_empty() {
                    return self.finish_staged();
                }
                None
            }
            PendingOp::Page(GW_CAL_PAGE) => {
                if status_code == 1 && word(&resp, 7) == GW_CAL_MAGIC {
                    let words: [u32; 16] = std::array::from_fn(|i| word(&resp, 8 + i));
                    if words[0] != 0 {
                        let report = GwCalibrationReport::from_words(&words);
                        self.cached_gw_cal_seq = report.sequence;
                        self.cached_gw_cal = Some(report);
                        self.cached_boot = expected_boot;
                    }
                }
                if self.queued_pages.is_empty() {
                    return self.finish_staged();
                }
                None
            }
            PendingOp::Page(page) if (PROF_PAGE_BASE..PROF_PAGE_BASE + 4).contains(&page) => {
                if status_code == 1 && word(&resp, 7) == PROFILER_MAGIC {
                    let meta = word(&resp, 8);
                    let count = ((meta >> 8) & 0xff).min(4) as usize;
                    let counter_hz = word(&resp, 9);
                    if counter_hz > 0 {
                        self.staged_meta.counter_hz = counter_hz;
                    }
                    for i in 0..count {
                        let base = 10 + i * 8;
                        self.staged_modules.push(decode_profile_module(
                            word(&resp, base),
                            word(&resp, base + 1),
                            word(&resp, base + 2),
                            word(&resp, base + 3),
                            word(&resp, base + 4),
                            word(&resp, base + 5),
                            word(&resp, base + 6),
                            word(&resp, base + 7),
                            self.staged_meta.counter_hz,
                        ));
                    }
                }
                if self.queued_pages.is_empty() {
                    return self.finish_staged();
                }
                None
            }
            PendingOp::Page(page)
                if (ISR_LOG_PAGE_BASE..ISR_LOG_PAGE_BASE + 11).contains(&page)
                    || (FG_LOG_PAGE_BASE..FG_LOG_PAGE_BASE + 11).contains(&page) =>
            {
                if status_code == 1 && word(&resp, 7) == EVENT_LOG_MAGIC {
                    let meta = word(&resp, 8);
                    let domain = meta & 0xff;
                    let count = ((meta >> 8) & 0xff).min(6) as usize;
                    let target = if domain == 0 {
                        &mut self.staged_isr_events
                    } else {
                        &mut self.staged_fg_events
                    };
                    for i in 0..count {
                        let base = 11 + i * 5;
                        target.push(runtime_event_from_raw(
                            word(&resp, base),
                            word(&resp, base + 1),
                            word(&resp, base + 2),
                            word(&resp, base + 3),
                            word(&resp, base + 4),
                        ));
                    }
                }
                if self.queued_pages.is_empty() {
                    return self.finish_staged();
                }
                None
            }
            PendingOp::Page(_) => {
                if self.queued_pages.is_empty() {
                    return self.finish_staged();
                }
                None
            }
        }
    }
}
