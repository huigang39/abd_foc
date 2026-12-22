use super::codec::decode;
#[cfg(test)]
use super::mailbox::decode_profile_module;
use super::mailbox::merge_events;
#[cfg(test)]
use rt_shared::model::status::runtime_event_from_raw;
use rt_shared::model::status::{
    CpuLoadDiagnostics, DiagnosticFrame, EventLogDiagnostics, GwCalibrationAxisResult,
    GwCalibrationReport, ModuleProfileEntry, ProfilingDiagnostics, RuntimeEventEntry,
};
use std::collections::BTreeMap;
#[cfg(test)]
use std::collections::VecDeque;

const BYTES_PER_SLICE: usize = 40;
const BASE_SLICE_COUNT: usize = 4;
use super::{CPU_MAGIC, EXT_MAGIC, GW_CAL_MAGIC};
#[cfg(test)]
use super::{EVENT_LOG_MAGIC, PROFILER_MAGIC, TELEMETRY_MAGIC};

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::daemon) struct CanFdTelemetryRequest {
    pub sub: u8,
    pub arg0: u8,
    pub arg1: u8,
}

pub(super) struct DiagnosticsSlices {
    bytes: [u8; BYTES_PER_SLICE * BASE_SLICE_COUNT],
    next: usize,
    pending_frame: Option<DiagnosticFrame>,
    telemetry_enabled: bool,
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
    cached_isr_seq: u32,
    cached_fg_seq: u32,
    modules: BTreeMap<u8, ModuleProfileEntry>,
    isr_events: BTreeMap<u32, RuntimeEventEntry>,
    fg_events: BTreeMap<u32, RuntimeEventEntry>,
    staged_gw_cal: Option<GwCalibrationReport>,
    cached_gw_cal: Option<GwCalibrationReport>,
    #[cfg(test)]
    queue: VecDeque<CanFdTelemetryRequest>,
}

impl Default for DiagnosticsSlices {
    fn default() -> Self {
        Self {
            bytes: [0; BYTES_PER_SLICE * BASE_SLICE_COUNT],
            next: 0,
            pending_frame: None,
            telemetry_enabled: false,
            profiling_enabled: false,
            event_log_enabled: false,
            counter_hz: 0,
            generation: 0,
            isr_count: 0,
            fg_count: 0,
            isr_dropped: 0,
            fg_dropped: 0,
            isr_latest_seq: 0,
            fg_latest_seq: 0,
            cached_isr_seq: 0,
            cached_fg_seq: 0,
            modules: BTreeMap::new(),
            isr_events: BTreeMap::new(),
            fg_events: BTreeMap::new(),
            staged_gw_cal: None,
            cached_gw_cal: None,
            #[cfg(test)]
            queue: VecDeque::new(),
        }
    }
}

fn le_u32(bytes: &[u8], off: usize) -> u32 {
    u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap())
}

fn decode_cpu(bytes: &[u8]) -> Option<CpuLoadDiagnostics> {
    if bytes.len() < 24 || le_u32(bytes, 0) != CPU_MAGIC {
        return None;
    }
    Some(CpuLoadDiagnostics {
        background_busy_bp: le_u32(bytes, 4).min(10_000),
        background_peak_us: le_u32(bytes, 8),
        background_skipped: le_u32(bytes, 12),
        communication_skipped: le_u32(bytes, 16),
        communication_hz: le_u32(bytes, 20),
    })
}

impl DiagnosticsSlices {
    pub(super) fn queue_reset(&mut self, mask: u32) {
        if (mask & 1) != 0 {
            self.modules.clear();
        }
        if (mask & 2) != 0 {
            self.isr_events.clear();
            self.fg_events.clear();
            self.cached_isr_seq = 0;
            self.cached_fg_seq = 0;
        }
        #[cfg(test)]
        self.queue.push_front(CanFdTelemetryRequest {
            sub: 3,
            arg0: (mask & 3) as u8,
            arg1: 0,
        });
    }

    #[cfg(test)]
    pub(super) fn next_telemetry_request(&mut self) -> Option<CanFdTelemetryRequest> {
        self.queue.pop_front()
    }

    pub(super) fn attach_telemetry(&self, frame: &mut DiagnosticFrame) {
        if self.profiling_enabled {
            frame.profiling = Some(ProfilingDiagnostics {
                enabled: true,
                counter_hz: self.counter_hz,
                generation: self.generation,
                modules: self.modules.values().cloned().collect(),
            });
        }
        if self.event_log_enabled {
            let isr: Vec<_> = self.isr_events.values().cloned().collect();
            let fg: Vec<_> = self.fg_events.values().cloned().collect();
            frame.event_log = Some(EventLogDiagnostics {
                enabled: true,
                capacity: 64,
                isr_count: self.isr_count,
                fg_count: self.fg_count,
                isr_dropped: self.isr_dropped,
                fg_dropped: self.fg_dropped,
                isr_latest_seq: self.isr_latest_seq,
                fg_latest_seq: self.fg_latest_seq,
                events: merge_events(&isr, &fg),
            });
        }
    }

    #[cfg(test)]
    pub(super) fn receive_telemetry(&mut self, payload: &[u8]) -> bool {
        if payload.len() < 12 || payload[0] != 0x91 {
            return false;
        }
        match payload[1] {
            0 if payload.len() >= 36 => {
                if le_u32(payload, 4) != TELEMETRY_MAGIC {
                    self.telemetry_enabled = false;
                    self.profiling_enabled = false;
                    self.event_log_enabled = false;
                    return false;
                }
                let packed = le_u32(payload, 8);
                let flags = packed & 0xff;
                let prof_count = ((packed >> 8) & 0xff) as u8;
                let isr_count = ((packed >> 16) & 0xff) as u8;
                let fg_count = ((packed >> 24) & 0xff) as u8;
                self.telemetry_enabled = true;
                self.profiling_enabled = (flags & 1) != 0;
                self.event_log_enabled = (flags & 2) != 0;
                self.counter_hz = le_u32(payload, 12);
                self.isr_latest_seq = le_u32(payload, 16);
                self.fg_latest_seq = le_u32(payload, 20);
                self.isr_dropped = le_u32(payload, 24);
                self.fg_dropped = le_u32(payload, 28);
                self.generation = le_u32(payload, 32);
                self.isr_count = isr_count;
                self.fg_count = fg_count;
                if self.profiling_enabled {
                    for idx in 0..prof_count.min(16) {
                        self.queue.push_back(CanFdTelemetryRequest {
                            sub: 1,
                            arg0: idx,
                            arg1: 0,
                        });
                    }
                }
                if self.event_log_enabled {
                    if self.isr_latest_seq != self.cached_isr_seq {
                        self.isr_events.clear();
                        let mut off = 0u8;
                        while off < isr_count {
                            self.queue.push_back(CanFdTelemetryRequest {
                                sub: 2,
                                arg0: 0,
                                arg1: off,
                            });
                            off = off.saturating_add(2);
                        }
                        self.cached_isr_seq = self.isr_latest_seq;
                    }
                    if self.fg_latest_seq != self.cached_fg_seq {
                        self.fg_events.clear();
                        let mut off = 0u8;
                        while off < fg_count {
                            self.queue.push_back(CanFdTelemetryRequest {
                                sub: 2,
                                arg0: 1,
                                arg1: off,
                            });
                            off = off.saturating_add(2);
                        }
                        self.cached_fg_seq = self.fg_latest_seq;
                    }
                }
                true
            }
            1 if payload.len() >= 48 && le_u32(payload, 4) == PROFILER_MAGIC => {
                let hz = le_u32(payload, 12);
                if hz > 0 {
                    self.counter_hz = hz;
                }
                let entry = decode_profile_module(
                    le_u32(payload, 8),
                    le_u32(payload, 16),
                    le_u32(payload, 20),
                    le_u32(payload, 24),
                    le_u32(payload, 28),
                    le_u32(payload, 32),
                    le_u32(payload, 36),
                    le_u32(payload, 40),
                    self.counter_hz,
                );
                self.modules.insert(entry.id, entry);
                true
            }
            2 if payload.len() >= 60 && le_u32(payload, 4) == EVENT_LOG_MAGIC => {
                let meta = le_u32(payload, 8);
                let domain = meta & 0xff;
                let count = ((meta >> 8) & 0xff).min(2) as usize;
                let target = if domain == 0 {
                    &mut self.isr_events
                } else {
                    &mut self.fg_events
                };
                for i in 0..count {
                    let off = 20 + i * 20;
                    let ev = runtime_event_from_raw(
                        le_u32(payload, off),
                        le_u32(payload, off + 4),
                        le_u32(payload, off + 8),
                        le_u32(payload, off + 12),
                        le_u32(payload, off + 16),
                    );
                    target.insert(ev.sequence, ev);
                }
                true
            }
            3 => {
                self.queue.push_back(CanFdTelemetryRequest {
                    sub: 0,
                    arg0: 0,
                    arg1: 0,
                });
                true
            }
            _ => false,
        }
    }

    pub(super) fn receive(&mut self, payload: &[u8]) -> Option<DiagnosticFrame> {
        let index = usize::from(*payload.get(1)?);
        if index == 4 {
            let mut frame = self.pending_frame.clone()?;
            if payload.len() >= 48 && le_u32(payload, 44) == EXT_MAGIC {
                for i in 0..5 {
                    frame.faults[i + 1] = le_u32(payload, 4 + i * 4);
                    frame.warnings[i + 1] = le_u32(payload, 24 + i * 4);
                }
            }
            if self.telemetry_enabled {
                self.attach_telemetry(&mut frame);
            }
            #[cfg(test)]
            if self.queue.is_empty() {
                self.queue.push_back(CanFdTelemetryRequest {
                    sub: 0,
                    arg0: 0,
                    arg1: 0,
                });
            }
            self.pending_frame = Some(frame.clone());
            return Some(frame);
        }
        if index == 5 {
            let mut frame = self.pending_frame.take()?;
            if let Some(cpu) = payload.get(4..28).and_then(decode_cpu) {
                frame.cpu = Some(cpu);
            }
            if self.telemetry_enabled {
                self.attach_telemetry(&mut frame);
            }
            frame.gw_calibration = self.cached_gw_cal.clone();
            return Some(frame);
        }
        if index == 6 {
            if payload.len() >= 52 && le_u32(payload, 4) == GW_CAL_MAGIC {
                let words: [u32; 16] = std::array::from_fn(|i| {
                    if i < 11 {
                        le_u32(payload, 8 + i * 4)
                    } else {
                        0
                    }
                });
                if words[0] != 0 {
                    let mut rep = GwCalibrationReport::from_words(&words);
                    if (rep.flags & 4) == 0 {
                        rep.output = None;
                        self.cached_gw_cal = Some(rep.clone());
                    }
                    self.staged_gw_cal = Some(rep);
                }
            }
            return None;
        }
        if index == 7 {
            if payload.len() >= 32
                && le_u32(payload, 4) == GW_CAL_MAGIC
                && let Some(mut rep) = self.staged_gw_cal.take()
                && le_u32(payload, 8) == rep.sequence
            {
                if (rep.flags & 4) != 0 {
                    let out_words: [u32; 5] = std::array::from_fn(|i| le_u32(payload, 12 + i * 4));
                    rep.output = Some(GwCalibrationAxisResult::from_words(out_words));
                }
                self.cached_gw_cal = Some(rep);
            }
            return None;
        }
        let data = payload.get(4..4 + BYTES_PER_SLICE)?;
        if index == 0 {
            self.next = 0;
            self.pending_frame = None;
        }
        if index != self.next || index >= BASE_SLICE_COUNT {
            self.next = 0;
            return None;
        }
        let start = index * BYTES_PER_SLICE;
        self.bytes[start..start + BYTES_PER_SLICE].copy_from_slice(data);
        self.next += 1;
        if self.next < BASE_SLICE_COUNT {
            return None;
        }
        self.next = 0;
        let mut frame = decode(1, &self.bytes[..148]).ok()?;
        super::storage::apply_canfd(&mut frame, payload);
        if self.telemetry_enabled {
            self.attach_telemetry(&mut frame);
        }
        frame.gw_calibration = self.cached_gw_cal.clone();
        self.pending_frame = Some(frame.clone());
        Some(frame)
    }
}
