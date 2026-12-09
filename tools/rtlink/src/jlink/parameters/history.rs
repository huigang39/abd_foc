use super::*;
use crate::{BackupRecord, BackupSlot};
use std::sync::Arc;

impl Client {
    pub(super) fn update_backup_usage(&mut self, response: &[u8; 256]) -> Result<(), String> {
        self.snapshot.flash_usage = flash_usage(response)?;
        self.snapshot.backup_flash = backup_flash_usage(response, self.snapshot.flash_usage)?;
        if word(response, 236) == 0x314a_4b42 {
            self.history_regions = (word(response, 240) >> 8) & 7;
            self.snapshot.calibrated_mask = word(response, 240) >> 16;
            self.snapshot.backup_error = match word(response, 240) & 255 {
                1 => Some("校准数据未保存到设备。".into()),
                2 => Some("日志未保存到设备。".into()),
                3 => Some("旧版零位参数迁移未完成。".into()),
                _ => None,
            };
        } else {
            self.history_regions = 0;
            self.snapshot.calibrated_mask = 0;
            self.snapshot.backup_history = None;
            self.snapshot.backup_record = None;
            self.snapshot.backup_error = None;
        }
        Ok(())
    }

    pub(super) fn read_history_page(&mut self, r: &[u8; 256], p: &[u8; 64], session: u32) -> Result<(), String> {
        let (region, total, cursor, count) = (word(r, 32), word(r, 36), word(r, 40), word(r, 44));
        if word(r, 28) != 0x3154_5348 || region > 2 || region != word(p, 12) ||
            total == 0 || total > 32 || count == 0 || count > 4 || cursor != word(p, 16) ||
            cursor + count > total || self.history.regions[region as usize].len() != cursor as usize ||
            self.history_epoch != (word(r, 12), word(r, 244), word(r, 248)) {
            return Err("备份目录已改变或响应无效，请刷新。".into());
        }
        for i in 0..count as usize {
            let offset = 48 + i * 32;
            let sequence = u64::from(word(r, offset + 8)) | u64::from(word(r, offset + 12)) << 32;
            let state = word(r, offset + 4);
            let length = word(r, offset + 16);
            let written = word(r, offset + 24);
            if word(r, offset) != cursor + i as u32 || state > 2 || length > 4096 ||
                (state == 1 && sequence == 0) || (state == 0 && (sequence != 0 || written != 0)) {
                return Err("备份目录包含无效记录。".into());
            }
            self.history.regions[region as usize].push(BackupSlot {
                slot: cursor + i as u32, sequence, state, length,
                checksum: word(r, offset + 20),
                written_bytes: (written != u32::MAX).then_some(written),
                problem: word(r, offset + 28),
            });
        }
        if cursor + count < total {
            self.request(9, region, cursor + count, (0, 0), 0, session);
        } else if let Some(next) = (region + 1..3).find(|index| self.history_regions & (1 << index) != 0) {
            self.request(9, next, 0, (0, 0), 0, session);
        } else {
            self.snapshot.backup_history = Some(Arc::new(std::mem::take(&mut self.history)));
            self.snapshot.busy = false;
            self.action = None;
            self.packet = None;
        }
        Ok(())
    }

    pub(super) fn read_archive_page(&mut self, r: &[u8; 256], p: &[u8; 64], session: u32) -> Result<(), String> {
        let Some(ParameterAction::BackupRead { region, slot, sequence }) = self.action.clone() else {
            return Err("备份读取状态无效。".into());
        };
        let (length, offset, count) = (word(r, 48) as usize, word(r, 52) as usize, word(r, 56) as usize);
        if word(r, 28) != 0x3144_5348 || word(r, 32) != region || word(r, 36) != slot ||
            (u64::from(word(r, 40)) | u64::from(word(r, 44)) << 32) != sequence ||
            length > 4096 || offset != self.archive.len() || offset != word(p, 20) as usize ||
            count > 112 || offset + count > length || (count == 0 && offset < length) {
            return Err("备份内容已改变或响应无效，请刷新。".into());
        }
        self.archive.extend_from_slice(&r[64..64 + count]);
        if self.archive.len() < length {
            self.request(10, region, slot, (self.archive.len() as u32, sequence as u32), (sequence >> 32) as u32, session);
        } else {
            if checksum(&[&self.archive]) != word(r, 60) {
                return Err("备份内容校验失败。".into());
            }
            self.snapshot.backup_record = Some(Arc::new(BackupRecord::decode(region, slot, sequence, &self.archive)?));
            self.snapshot.busy = false;
            self.action = None;
            self.packet = None;
        }
        Ok(())
    }
}


