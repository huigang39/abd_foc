use super::codec::decode;
use crate::daemon::parameters::{self, word};
use crate::profile::DeviceProfile;
use actuator_model::status::{CpuLoadDiagnostics, DiagnosticFrame};
use std::time::{Duration, Instant};

const EXT_MAGIC: u32 = 0x3554_4c46;
const CPU_MAGIC: u32 = 0x3155_5043;

#[derive(Default)]
pub(super) struct DiagnosticsMailbox {
    sequence: u32,
    pending_packet: Option<([u8; 64], u32, u32, Instant)>,
    staged_frame: Option<DiagnosticFrame>,
    next_due: Option<Instant>,
    unsupported: bool,
    ext_unsupported: bool,
}

impl DiagnosticsMailbox {
    pub(super) fn reset(&mut self) {
        self.pending_packet = None;
        self.staged_frame = None;
        self.next_due = None;
        self.unsupported = false;
        self.ext_unsupported = false;
    }

    pub(super) fn request_refresh(&mut self) {
        self.pending_packet = None;
        self.staged_frame = None;
        self.next_due = None;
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
            && self.next_due.is_some_and(|due| Instant::now() < due)
        {
            return None;
        }
        let base = parameters::address(profile)?;
        let Ok(header) = parameters::read_header(base, &read_raw) else {
            self.next_due = Some(Instant::now() + Duration::from_secs(1));
            return None;
        };
        let boot = word(&header, 2);
        let session_id = 0x5254_4C4Bu32;

        if self.pending_packet.is_none() {
            let page = if self.staged_frame.is_some() {
                1u32
            } else {
                0u32
            };
            self.sequence = self.sequence.wrapping_add(1).max(1);
            let mut pkt = [0u8; 64];
            for (idx, val) in [self.sequence, session_id, 8u32, page, 0, 0, 0, 0, boot]
                .into_iter()
                .enumerate()
            {
                pkt[idx * 4..idx * 4 + 4].copy_from_slice(&val.to_le_bytes());
            }
            let crc = crc32fast::hash(&pkt[..60]);
            pkt[60..64].copy_from_slice(&crc.to_le_bytes());
            if write_raw(base + 20, &pkt[4..]).is_ok() && write_raw(base + 16, &pkt[..4]).is_ok() {
                self.pending_packet = Some((pkt, boot, page, Instant::now()));
            } else {
                self.staged_frame = None;
                self.next_due = Some(Instant::now() + Duration::from_secs(1));
                return None;
            }
        }

        let (pkt, expected_boot, page, sent_at) = self.pending_packet?;
        if boot != expected_boot {
            self.request_refresh();
            return None;
        }
        let mut resp = [0u8; 256];
        if read_raw(base + 80, &mut resp).is_err() {
            if sent_at.elapsed() > Duration::from_secs(2) {
                self.pending_packet = None;
                self.staged_frame = None;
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
                self.pending_packet = None;
                self.staged_frame = None;
                self.next_due = Some(Instant::now() + Duration::from_millis(700));
            }
            return None;
        }
        self.pending_packet = None;
        if word(&resp, 2) != expected_boot {
            self.staged_frame = None;
            self.next_due = Some(Instant::now() + Duration::from_millis(300));
            return None;
        }
        let status_code = word(&resp, 1);
        if page == 0 {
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
            self.staged_frame = Some(frame);
            return None;
        }
        let mut frame = self.staged_frame.take()?;
        if status_code == 1 && word(&resp, 7) == EXT_MAGIC {
            for i in 0..4 {
                frame.faults[i + 1] = word(&resp, 8 + i);
                frame.warnings[i + 1] = word(&resp, 12 + i);
            }
            if word(&resp, 16) == CPU_MAGIC {
                frame.cpu = Some(CpuLoadDiagnostics {
                    background_busy_bp: word(&resp, 17).min(10_000),
                    background_peak_us: word(&resp, 18),
                    background_skipped: word(&resp, 19),
                    communication_skipped: word(&resp, 20),
                    communication_hz: word(&resp, 21),
                });
            }
        } else if matches!(status_code, 2 | 3 | 7) {
            self.ext_unsupported = true;
        }
        self.next_due = Some(Instant::now() + Duration::from_millis(500));
        Some(frame)
    }
}
