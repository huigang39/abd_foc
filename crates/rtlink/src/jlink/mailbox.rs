
use super::{MAILBOX_SIZE, OFF_PUBLICATION};

pub(super) fn discover(
    addresses: &[u32],
    mut read: impl FnMut(u32, &mut [u8]) -> Result<(), String>,
    mut wait: impl FnMut(),
) -> Result<(u32, [u8; 16]), String> {
    let mut candidates = Vec::new();
    for &address in addresses {
        let mut header = [0; 16];
        read(address, &mut header)?;
        let magic = u32::from_le_bytes(header[..4].try_into().unwrap());
        let version = u32::from_le_bytes(header[4..8].try_into().unwrap());
        let size = u32::from_le_bytes(header[8..12].try_into().unwrap());
        if magic == super::MAILBOX_MAGIC && matches!((version, size), (2, 224) | (3 | 4, 256)) {
            candidates.push((address, header, size as usize, None));
        }
    }
    if candidates.is_empty() {
        return Err("目标固件没有兼容的 J-Link 通信接口，请更新固件。".into());
    }
    for _ in 0..200 {
        let mut active = None;
        for (address, header, size, previous) in &mut candidates {
            if let Ok(buffer) = read_snapshot(*address, header, *size, &mut read) {
                let sequence = u32::from_le_bytes(buffer[132..136].try_into().unwrap());
                if previous.is_some_and(|before| super::feedback_advanced(before, sequence)) {
                    if active.is_some() {
                        return Err("检测到多个活动通信接口，无法确定控制目标。".into());
                    }
                    active = Some((*address, *header));
                }
                *previous = Some(sequence);
            }
        }
        if let Some(found) = active {
            return Ok(found);
        }
        wait();
    }
    Err("目标通信接口未更新。请确认 CM7 固件正在运行。".into())
}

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
            &mut buffer[OFF_PUBLICATION..size],
        )
        .map_err(SnapshotError::Transport)?;
        let before = u32::from_le_bytes(
            buffer[OFF_PUBLICATION..OFF_PUBLICATION + 4]
                .try_into()
                .unwrap(),
        );
        let checksummed = u32::from_le_bytes(header[4..8].try_into().unwrap()) >= 4;
        let coherent = if checksummed {
            let expected = u32::from_le_bytes(buffer[120..124].try_into().unwrap());
            let actual = super::integrity::checksum(&[&buffer[104..120], &buffer[124..size]]);
            if expected != actual {
                let mut publication = [0u8; 4];
                read(base + OFF_PUBLICATION as u32, &mut publication)
                    .map_err(SnapshotError::Transport)?;
                if before & 1 == 0 && before == u32::from_le_bytes(publication) {
                    invalid = Some("J-Link 反馈校验失败。请检查调试连接或降低通信速度。".into());
                }
                false
            } else {
                true
            }
        } else if before & 1 == 0 {
            let mut publication = [0u8; 4];
            read(base + OFF_PUBLICATION as u32, &mut publication)
                .map_err(SnapshotError::Transport)?;
            before == u32::from_le_bytes(publication)
        } else {
            false
        };
        if coherent {
            let calibration = u32::from_le_bytes(buffer[180..184].try_into().unwrap());
            let error = calibration >> 24;
            let stage = (calibration >> 16) & 0xff;
            if !(error <= 7
                || matches!(error, 0x36 | 0x3f)
                || (0x40..=0x48).contains(&error)
                || (0x50..=0x58).contains(&error)
                || (0x90..=0x95).contains(&error)
                || (0xe1..=0xe7).contains(&error)
                || (0xf0..=0xf6).contains(&error))
                || (error != 0xf3 && !(stage <= 0x11 || matches!(stage, 0x36 | 0x3f | 0x51..=0x55 | 0x5d | 0x5e | 0x5f)))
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
