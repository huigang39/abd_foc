#[cfg(test)]
use super::MAILBOX_ADDRESS;
use super::{MAILBOX_SIZE, OFF_PUBLICATION};

#[derive(Debug)]
pub(super) enum SnapshotError {
    Updating,
    Transport(String),
}

impl SnapshotError {
    pub fn message(self) -> String {
        match self {
            Self::Updating => "暂时无法读取完整反馈，数据仍在更新。".into(),
            Self::Transport(error) => error,
        }
    }
}

pub(super) fn read_snapshot(
    base: u32,
    header: &[u8; 16],
    size: usize,
    mut read: impl FnMut(u32, &mut [u8]) -> Result<(), String>,
) -> Result<[u8; MAILBOX_SIZE], SnapshotError> {
    let mut invalid = None;
    for _ in 0..8 {
        let mut buffer = [0u8; MAILBOX_SIZE];
        buffer[..header.len()].copy_from_slice(header);
        read(
            base + OFF_PUBLICATION as u32,
            &mut buffer[OFF_PUBLICATION..OFF_PUBLICATION + 4],
        )
        .map_err(SnapshotError::Transport)?;
        let before = u32::from_le_bytes(
            buffer[OFF_PUBLICATION..OFF_PUBLICATION + 4]
                .try_into()
                .unwrap(),
        );
        if before & 1 != 0 {
            continue;
        }
        read(
            base + OFF_PUBLICATION as u32 + 4,
            &mut buffer[OFF_PUBLICATION + 4..size],
        )
        .map_err(SnapshotError::Transport)?;
        let mut publication = [0u8; 4];
        read(base + OFF_PUBLICATION as u32, &mut publication).map_err(SnapshotError::Transport)?;
        if before == u32::from_le_bytes(publication) {
            if u32::from_le_bytes(header[4..8].try_into().unwrap()) >= 4 {
                let expected = u32::from_le_bytes(buffer[120..124].try_into().unwrap());
                let actual = super::integrity::checksum(&[&buffer[104..120], &buffer[124..size]]);
                if expected != actual {
                    invalid = Some("J-Link 反馈校验失败。请检查调试连接或降低通信速度。".into());
                    continue;
                }
            }
            let calibration = u32::from_le_bytes(buffer[180..184].try_into().unwrap());
            if calibration >> 24 > 5
                || (calibration >> 16) & 0xff > 6
                || calibration & 0xffff > 1000
            {
                invalid = Some(format!(
                    "J-Link 反馈数据无效：校准状态 0x{calibration:08X}。"
                ));
                continue;
            }
            return Ok(buffer);
        }
    }
    Err(invalid.map_or(SnapshotError::Updating, SnapshotError::Transport))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_retries_updates_and_reads_only_published_feedback() {
        for size in [224, 256] {
            let mut header = [0u8; 16];
            header[4..8].copy_from_slice(&3u32.to_le_bytes());
            let mut attempts = 0;
            let mut phase = 0;
            let buffer = read_snapshot(MAILBOX_ADDRESS, &header, size, |address, bytes| {
                if phase == 0 {
                    assert_eq!(address, MAILBOX_ADDRESS + OFF_PUBLICATION as u32);
                    assert_eq!(bytes.len(), 4);
                    attempts += 1;
                    bytes.copy_from_slice(&(u32::from(attempts) * 2).to_le_bytes());
                } else if phase == 1 {
                    assert_eq!(address, MAILBOX_ADDRESS + OFF_PUBLICATION as u32 + 4);
                    assert_eq!(bytes.len(), size - OFF_PUBLICATION - 4);
                    bytes.fill(attempts);
                    bytes[76..80].fill(0);
                } else {
                    assert_eq!(address, MAILBOX_ADDRESS + OFF_PUBLICATION as u32);
                    assert_eq!(bytes.len(), 4);
                    let value = if attempts < 6 {
                        u32::from(attempts) * 2 + 2
                    } else {
                        12
                    };
                    bytes.copy_from_slice(&value.to_le_bytes());
                }
                phase = (phase + 1) % 3;
                Ok(())
            })
            .unwrap();
            assert_eq!(attempts, 6);
            assert_eq!(buffer[..16], header);
            assert!(buffer[104..180].iter().all(|b| *b == 6));
            assert!(buffer[184..size].iter().all(|b| *b == 6));
            assert!(buffer[size..].iter().all(|b| *b == 0));
        }
    }

    #[test]
    fn corrupted_feedback_never_becomes_a_device_fault() {
        let mut memory = [0u8; MAILBOX_SIZE];
        memory[4..8].copy_from_slice(&4u32.to_le_bytes());
        memory[8..12].copy_from_slice(&256u32.to_le_bytes());
        memory[100..104].copy_from_slice(&2u32.to_le_bytes());
        memory[132..136].copy_from_slice(&38055u32.to_le_bytes());
        let checksum = super::super::integrity::checksum(&[&memory[104..120], &memory[124..]]);
        memory[120..124].copy_from_slice(&checksum.to_le_bytes());
        for persistent in [false, true] {
            let mut attempts = 0;
            let result = read_snapshot(
                MAILBOX_ADDRESS,
                memory[..16].try_into().unwrap(),
                256,
                |address, bytes| {
                    let offset = (address - MAILBOX_ADDRESS) as usize;
                    bytes.copy_from_slice(&memory[offset..offset + bytes.len()]);
                    if offset == 104 {
                        attempts += 1;
                        if persistent || attempts == 1 {
                            bytes[24..28].copy_from_slice(&38055u32.to_le_bytes());
                        }
                    }
                    Ok(())
                },
            );
            if persistent {
                assert_eq!(attempts, 8);
                assert!(
                    matches!(result, Err(SnapshotError::Transport(error)) if error.contains("校验失败"))
                );
            } else {
                assert_eq!(attempts, 2);
                assert_eq!(result.unwrap()[128..132], [0; 4]);
            }
        }
    }

    #[test]
    fn malformed_calibration_is_retried_and_never_reported_as_a_device_fault() {
        for persistent in [false, true] {
            let mut attempts = 0;
            let result = read_snapshot(MAILBOX_ADDRESS, &[0; 16], 256, |_, bytes| {
                bytes.fill(0);
                if bytes.len() == 4 {
                    bytes.copy_from_slice(&2u32.to_le_bytes());
                } else {
                    attempts += 1;
                    if persistent || attempts == 1 {
                        bytes[76..80].copy_from_slice(&0x80020080u32.to_le_bytes());
                    }
                }
                Ok(())
            });
            if persistent {
                assert_eq!(attempts, 8);
                assert!(
                    matches!(result, Err(SnapshotError::Transport(error)) if error.contains("0x80020080"))
                );
            } else {
                assert_eq!(attempts, 2);
                assert!(result.is_ok());
            }
        }
    }

    #[test]
    fn updating_is_distinct_from_an_actual_transfer_failure() {
        let mut calls = 0;
        let busy = read_snapshot(MAILBOX_ADDRESS, &[0; 16], 256, |_, bytes| {
            calls += 1;
            bytes[..4].copy_from_slice(&1u32.to_le_bytes());
            Ok(())
        });
        assert!(matches!(busy, Err(SnapshotError::Updating)));
        assert_eq!(calls, 8);
        let failure = read_snapshot(MAILBOX_ADDRESS, &[0; 16], 256, |_, _| {
            Err("USB disconnected".into())
        });
        assert!(
            matches!(failure, Err(SnapshotError::Transport(error)) if error == "USB disconnected")
        );
    }
}
