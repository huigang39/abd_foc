use super::codec::decode;
use crate::daemon::parameters::{self, word};
use crate::profile::DeviceProfile;
use actuator_model::status::DiagnosticFrame;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct DiagnosticsMailbox {
    sequence: u32,
    pending_packet: Option<([u8; 64], u32, Instant)>,
    next_due: Option<Instant>,
    unsupported: bool,
}

impl DiagnosticsMailbox {
    pub(super) fn reset(&mut self) {
        self.pending_packet = None;
        self.next_due = None;
        self.unsupported = false;
    }

    pub(super) fn request_refresh(&mut self) {
        self.pending_packet = None;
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
        if self.pending_packet.is_none() && self.next_due.is_some_and(|due| Instant::now() < due) {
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
            self.sequence = self.sequence.wrapping_add(1).max(1);
            let mut pkt = [0u8; 64];
            for (idx, val) in [self.sequence, session_id, 8u32, 0, 0, 0, 0, 0, boot]
                .into_iter()
                .enumerate()
            {
                pkt[idx * 4..idx * 4 + 4].copy_from_slice(&val.to_le_bytes());
            }
            let crc = crc32fast::hash(&pkt[..60]);
            pkt[60..64].copy_from_slice(&crc.to_le_bytes());
            if write_raw(base + 20, &pkt[4..]).is_ok() && write_raw(base + 16, &pkt[..4]).is_ok() {
                self.pending_packet = Some((pkt, boot, Instant::now()));
            } else {
                self.next_due = Some(Instant::now() + Duration::from_secs(1));
                return None;
            }
        }

        let (pkt, expected_boot, sent_at) = self.pending_packet?;
        if boot != expected_boot {
            self.request_refresh();
            return None;
        }
        let mut resp = [0u8; 256];
        if read_raw(base + 80, &mut resp).is_err() {
            if sent_at.elapsed() > Duration::from_secs(2) {
                self.pending_packet = None;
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
                self.next_due = Some(Instant::now() + Duration::from_millis(700));
            }
            return None;
        }
        self.pending_packet = None;
        if word(&resp, 2) != expected_boot {
            self.next_due = Some(Instant::now() + Duration::from_millis(300));
            return None;
        }
        let status_code = word(&resp, 1);
        if status_code != 1 {
            if matches!(status_code, 2 | 3 | 7) {
                self.unsupported = true;
            }
            self.next_due = Some(Instant::now() + Duration::from_secs(1));
            return None;
        }
        let end_off = if word(&resp, 27) == 0x324d_4954 {
            176
        } else {
            172
        };
        self.next_due = Some(Instant::now() + Duration::from_millis(500));
        let mut frame = decode(boot, &resp[28..end_off]).ok()?;
        frame.storage = super::storage::from_mailbox(&resp);
        Some(frame)
    }
}
