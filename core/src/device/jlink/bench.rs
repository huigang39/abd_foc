use super::{JlinkDevice, MAILBOX_SIZE, OFF_PUBLICATION, ffi::HssBlock, hss::Stream};
use crate::{ControlMode, DevicePort, MemoryVariable, Sample};
use std::time::Instant;

pub(super) struct FastTorqueConnection {
    address: u32,
    selected: u32,
}

#[derive(serde::Serialize)]
pub struct FastTorqueStats {
    address: u32,
    accepted_count: u32,
    first_accepted_us: u32,
    last_accepted_us: u32,
    maximum_interval_us: u32,
    accepted_hz: f64,
}

pub struct ControlStream {
    pub stream: Stream,
    pub invalid_frames: u64,
    pub duplicate_frames: u64,
    diagnostics: Option<super::sampling::Plan>,
}

pub struct ControlFrame {
    pub at: Instant,
    pub sample: Sample,
    pub statusword: u16,
    pub faults: u32,
    pub valid: u8,
    pub status: u32,
    pub accepted_commit: u32,
}

fn coherent(buffer: &[u8; MAILBOX_SIZE]) -> bool {
    u32::from_le_bytes(buffer[100..104].try_into().unwrap()) & 1 == 0
        && u32::from_le_bytes(buffer[120..124].try_into().unwrap())
            == super::integrity::checksum(&[&buffer[104..120], &buffer[124..]])
}

fn split_payload<'a>(
    header: &[u8; 16],
    payload: &'a [u8],
    diagnostic_size: usize,
) -> Result<([u8; MAILBOX_SIZE], &'a [u8]), String> {
    let feedback_size = MAILBOX_SIZE - OFF_PUBLICATION;
    if payload.len() != feedback_size + diagnostic_size {
        return Err("Unexpected bench HSS payload size".into());
    }
    let mut buffer = [0; MAILBOX_SIZE];
    buffer[..16].copy_from_slice(header);
    buffer[OFF_PUBLICATION..].copy_from_slice(&payload[..feedback_size]);
    Ok((buffer, &payload[feedback_size..]))
}

impl JlinkDevice {
    pub fn bench_fast_configure(
        &mut self,
        variables: &[std::sync::Arc<MemoryVariable>],
    ) -> Result<u32, String> {
        if self.enabled || self.feedback.statusword & 4 != 0 || self.feedback.valid & 16 != 0 {
            return Err("Fast torque configuration requires disabled output".into());
        }
        let build = self
            .firmware_build()
            .ok_or("Firmware build identity unavailable")?;
        let link = self.jlink.as_ref().ok_or("J-Link disconnected")?;
        let mut found = Vec::new();
        for variable in variables
            .iter()
            .filter(|variable| variable.name.ends_with(".fast_torque.magic"))
        {
            if !crate::device::symbols::image_for(variable)
                .as_ref()
                .is_some_and(|image| {
                image.core == 0
                    && image
                        .build
                        .iter()
                        .map(|byte| format!("{byte:02x}"))
                        .collect::<String>()
                        == build
            }) || !(0x2000_0000..=0x3fff_ffb0).contains(&variable.address)
                || variable.address % 4 != 0
            {
                continue;
            }
            let mut header = [0u8; 48];
            link.read(variable.address, &mut header)?;
            let word = |offset| u32::from_le_bytes(header[offset..offset + 4].try_into().unwrap());
            if word(0) == 0x3151_5446 && word(4) == 80 && word(8) == self.session && word(12) <= 1 {
                found.push((variable.address, word(12)));
            }
        }
        found.sort_unstable();
        found.dedup();
        if found.len() != 1 {
            return Err(format!(
                "Expected one matching fast torque mailbox, found {}",
                found.len()
            ));
        }
        self.fast_torque = Some(FastTorqueConnection {
            address: found[0].0,
            selected: found[0].1,
        });
        Ok(found[0].0)
    }

    pub fn bench_fast_stats(&self) -> Result<Option<FastTorqueStats>, String> {
        let Some(fast) = &self.fast_torque else {
            return Ok(None);
        };
        let mut header = [0u8; 48];
        self.jlink
            .as_ref()
            .ok_or("J-Link disconnected")?
            .read(fast.address, &mut header)?;
        let word = |offset| u32::from_le_bytes(header[offset..offset + 4].try_into().unwrap());
        if word(0) != 0x3151_5446 || word(4) != 80 || word(8) != self.session {
            return Err("Fast torque mailbox identity changed".into());
        }
        let count = word(16);
        let first = word(32);
        let last = word(20);
        let elapsed_us = last.wrapping_sub(first);
        Ok(Some(FastTorqueStats {
            address: fast.address,
            accepted_count: count,
            first_accepted_us: first,
            last_accepted_us: last,
            maximum_interval_us: word(24),
            accepted_hz: if elapsed_us > 0 {
                f64::from(count.saturating_sub(1)) * 1e6 / f64::from(elapsed_us)
            } else {
                0.0
            },
        }))
    }

    pub fn bench_read_watches(&self) -> std::sync::Arc<[crate::VariableReading]> {
        self.watches.read(|address, bytes| {
            self.jlink
                .as_ref()
                .ok_or("J-Link disconnected")?
                .read(address, bytes)
        })
    }

    pub fn bench_stream_start(&mut self, hz: u32) -> Result<ControlStream, String> {
        self.bench_stream_start_inner(hz, false)
    }

    pub fn bench_stream_start_diagnostics(&mut self, hz: u32) -> Result<ControlStream, String> {
        self.bench_stream_start_inner(hz, true)
    }

    fn bench_stream_start_inner(
        &mut self,
        hz: u32,
        with_diagnostics: bool,
    ) -> Result<ControlStream, String> {
        if self.mailbox_size != MAILBOX_SIZE
            || u32::from_le_bytes(self.mailbox_header[4..8].try_into().unwrap()) != 4
            || self.commissioning_pulse.is_some()
            || self.feedback.valid & 16 != 0
            || self.mode != ControlMode::Current
            || !(100..=10000).contains(&hz)
        {
            return Err("Bench stream requires an idle v4 torque mailbox and 100..10000 Hz".into());
        }
        let diagnostics = if with_diagnostics {
            let build = self
                .firmware_build()
                .ok_or("Firmware identity unavailable")?;
            if self.sampling.variables.is_empty()
                || self.sampling.variables.len() > 16
                || self.sampling.variables.iter().any(|variable| {
                    !crate::device::symbols::image_for(variable)
                        .as_ref()
                        .is_some_and(|image| {
                        image.core == 0
                            && image
                                .build
                                .iter()
                                .map(|byte| format!("{byte:02x}"))
                                .collect::<String>()
                                == build
                    })
                })
            {
                return Err(
                    "HSS diagnostics require 1..16 RAM watches from the running CM7 ELF".into(),
                );
            }
            Some(super::sampling::Plan::new(
                self.mailbox_address,
                self.mailbox_size,
                &[],
                &self.sampling.variables,
            )?)
        } else {
            None
        };
        let link = self.jlink.as_mut().ok_or("J-Link disconnected")?;
        self.sampling.stop(link);
        let size = MAILBOX_SIZE - OFF_PUBLICATION;
        let mut blocks = vec![HssBlock::new(
            self.mailbox_address + OFF_PUBLICATION as u32,
            size as u32,
        )?];
        if let Some(plan) = &diagnostics {
            blocks.extend_from_slice(&plan.blocks);
        }
        let period_us = link.hss_start(&blocks, hz)?;
        Ok(ControlStream {
            stream: Stream::new(
                size + diagnostics.as_ref().map_or(0, |plan| plan.size),
                period_us,
                Instant::now(),
            )?,
            invalid_frames: 0,
            duplicate_frames: 0,
            diagnostics,
        })
    }

    pub fn bench_stream_stop(&mut self) -> Result<(), String> {
        self.jlink.as_mut().ok_or("J-Link disconnected")?.hss_stop()
    }

    pub fn bench_write_target(&mut self, target_nm: f64) -> Result<u32, String> {
        if self.mode != ControlMode::Current
            || !target_nm.is_finite()
            || target_nm.abs() > 60.0
            || self.commissioning_pulse.is_some()
            || self.feedback.valid & 16 != 0
        {
            return Err("Bench write requires torque mode, no calibration and +/-60 Nm".into());
        }
        self.target = target_nm;
        if let Some(fast) = self.fast_torque.as_mut()
            && self.enabled
            && self.feedback.statusword & 0x6f == 0x27
            && self.feedback.faults == 0
            && !self.stop_pulse
            && !self.reset_pulse
        {
            self.commit = self.commit.wrapping_add(2) & !1;
            if self.commit == 0 {
                self.commit = 2;
            }
            let mut packet = [0u8; 16];
            packet[..4].copy_from_slice(&self.session.to_le_bytes());
            packet[4..8].copy_from_slice(&self.commit.to_le_bytes());
            packet[8..12].copy_from_slice(&(target_nm as f32).to_le_bytes());
            let crc = super::integrity::checksum(&[&packet[..12]]);
            packet[12..16].copy_from_slice(&crc.to_le_bytes());
            let selected = fast.selected ^ 1;
            let link = self.jlink.as_ref().ok_or("J-Link disconnected")?;
            link.write(fast.address + 48 + selected * 16, &packet)?;
            link.write(fast.address + 12, &selected.to_le_bytes())?;
            fast.selected = selected;
            let mut request = [0u8; super::REQUEST_BLOCK];
            request[..4].copy_from_slice(&self.session.to_le_bytes());
            request[32..36].copy_from_slice(&(target_nm as f32).to_le_bytes());
            self.command_history.remember(self.commit, request);
            return Ok(self.commit);
        }
        self.sent_request = None;
        self.send_command(false)?;
        Ok(self.commit)
    }

    pub fn bench_stream_read(
        &mut self,
        stream: &mut ControlStream,
    ) -> Result<Vec<ControlFrame>, String> {
        let link = self.jlink.as_mut().ok_or("J-Link disconnected")?;
        let header = self.mailbox_header;
        let mut buffers = Vec::new();
        stream.stream.read(
            |bytes| link.hss_read(bytes),
            |at, payload| {
                let (buffer, diagnostic_bytes) = split_payload(
                    &header,
                    payload,
                    stream.diagnostics.as_ref().map_or(0, |plan| plan.size),
                )?;
                let readings = stream
                    .diagnostics
                    .as_ref()
                    .map(|plan| plan.decode(at, diagnostic_bytes).variables);
                buffers.push((at, buffer, readings));
                Ok(())
            },
        )?;
        let mut frames = Vec::with_capacity(buffers.len());
        for (at, buffer, readings) in buffers {
            let word = |offset| u32::from_le_bytes(buffer[offset..offset + 4].try_into().unwrap());
            if !coherent(&buffer) {
                stream.invalid_frames += 1;
                continue;
            }
            if word(116) != self.session {
                return Err("Bench stream session changed".into());
            }
            let feedback = self.decode_snapshot(&buffer);
            if !super::feedback_advanced(self.feedback.sequence, feedback.sequence) {
                stream.duplicate_frames += 1;
                continue;
            }
            let status = word(104);
            let accepted_commit = word(112);
            self.feedback = feedback;
            self.status = status;
            self.accepted_commit = accepted_commit;
            self.acknowledge_pulse(accepted_commit);
            self.last_feedback_at = Some(Instant::now());
            let mut sample = feedback.sample();
            if let Some(readings) = readings {
                sample.variables = readings;
            }
            frames.push(ControlFrame {
                at,
                sample,
                statusword: feedback.statusword,
                faults: feedback.faults,
                valid: feedback.valid,
                status,
                accepted_commit,
            });
        }
        Ok(frames)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separates_diagnostics_without_weakening_feedback_crc() {
        let mut feedback = [0u8; MAILBOX_SIZE];
        feedback[OFF_PUBLICATION..OFF_PUBLICATION + 4].copy_from_slice(&2u32.to_le_bytes());
        let crc = super::super::integrity::checksum(&[&feedback[104..120], &feedback[124..]]);
        feedback[120..124].copy_from_slice(&crc.to_le_bytes());
        let mut payload = feedback[OFF_PUBLICATION..].to_vec();
        payload.extend_from_slice(&1.25f32.to_le_bytes());
        let (decoded, diagnostic) = split_payload(&[0; 16], &payload, 4).unwrap();
        assert!(coherent(&decoded));
        assert_eq!(diagnostic, 1.25f32.to_le_bytes());
        assert!(split_payload(&[0; 16], &payload, 0).is_err());
        assert!(split_payload(&[0; 16], &payload[..payload.len() - 1], 4).is_err());
        payload[124 - OFF_PUBLICATION] ^= 1;
        assert!(!coherent(&split_payload(&[0; 16], &payload, 4).unwrap().0));
    }

    #[test]
    fn rejects_updates_and_torn_feedback_or_echo() {
        let mut buffer = [0; MAILBOX_SIZE];
        buffer[100..104].copy_from_slice(&2u32.to_le_bytes());
        buffer[164..168].copy_from_slice(&0.25f32.to_le_bytes());
        buffer[228..232].copy_from_slice(&34u32.to_le_bytes());
        let crc = super::super::integrity::checksum(&[&buffer[104..120], &buffer[124..]]);
        buffer[120..124].copy_from_slice(&crc.to_le_bytes());
        assert!(coherent(&buffer));
        for offset in [100, 104, 112, 116, 120, 124, 132, 136, 164, 228, 232, 255] {
            let mut changed = buffer;
            changed[offset] ^= 1;
            assert!(!coherent(&changed));
        }
    }
}
