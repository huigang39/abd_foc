mod history;
use super::integrity::checksum;
use rtcore::{
    BackupFlashRegion, BackupFlashUsage, Parameter, ParameterAction, ParameterFlashUsage,
    ParameterKey, ParameterSnapshot, ParameterValue,
};
use std::time::{Duration, Instant};


const MAGIC: u32 = 0x3152_4150;
const MAX_PARAMETERS: usize = 256;

#[derive(Default)]
pub(super) struct Client {
    pub diagnostics: rtcore::driver_diagnostics::DriverDiagnostics,
    diagnostics_due: Option<Instant>,
    diagnostics_unsupported: bool,
    pub snapshot: ParameterSnapshot,
    action: Option<ParameterAction>,
    packet: Option<[u8; 64]>,
    sequence: u32,
    sent: Option<Instant>,
    deadline: Option<Instant>,
    entries: Vec<Parameter>,
    count: usize,
    scan_revision: u32,
    batch: Vec<u8>,
    history_regions: u32,
    history: rtcore::BackupHistory,
    archive: Vec<u8>,
    history_epoch: (u32, u32, u32),
}

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}
fn put(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}
fn string(bytes: &[u8]) -> Result<String, String> {
    let end = bytes
        .iter()
        .position(|b| *b == 0)
        .ok_or("参数描述缺少字符串结束标记。")?;
    let text = std::str::from_utf8(&bytes[..end]).map_err(|_| "参数描述的文字编码无效。")?;
    if text.chars().any(char::is_control) {
        return Err("参数描述包含无效文字。".into());
    }
    Ok(text.to_owned())
}
fn value(kind: u32, bits: u32) -> Result<ParameterValue, String> {
    match kind {
        1 if f32::from_bits(bits).is_finite() => Ok(ParameterValue::Float(f32::from_bits(bits))),
        2 if bits <= 1 => Ok(ParameterValue::Bool(bits != 0)),
        _ => Err("固件参数类型或数值无效。".into()),
    }
}
fn descriptor(r: &[u8; 256]) -> Result<Parameter, String> {
    let kind = word(r, 36);
    let p = Parameter {
        key: ParameterKey {
            id: word(r, 28),
            instance: word(r, 32),
        },
        group: string(&r[64..96])?,
        name: if word(r, 28) == 0x1002 {
            "电压前馈".into()
        } else {
            string(&r[96..160])?
        },
        unit: string(&r[160..176])?,
        value: value(kind, word(r, 44))?,
        saved: value(kind, word(r, 48))?,
        default: value(kind, word(r, 52))?,
        minimum: f64::from(f32::from_bits(word(r, 56))),
        maximum: f64::from(f32::from_bits(word(r, 60))),
        disabled_only: word(r, 40) & 1 != 0,
        read_only: word(r, 40) & 4 != 0,
        calibration_result: word(r, 40) & 2 != 0 || word(r, 28) == 0x6102,
    };
    if word(r, 40) & !7 != 0
        || p.name.is_empty()
        || !p.minimum.is_finite()
        || !p.maximum.is_finite()
        || p.minimum > p.maximum
    {
        return Err("固件参数描述无效。".into());
    }
    Ok(p)
}

fn flash_usage(r: &[u8; 256]) -> Result<Option<ParameterFlashUsage>, String> {
    if word(r, 184) != 0x3150_4b42 {
        return Ok(None);
    }
    let usage = ParameterFlashUsage {
        written_bytes: word(r, 188),
        capacity_bytes: word(r, 192),
        occupied_bytes: word(r, 196),
    };
    if word(r, 24) & 1 == 0
        || usage.capacity_bytes == 0
        || usage.written_bytes > usage.occupied_bytes
        || usage.occupied_bytes > usage.capacity_bytes
    {
        return Err("固件返回的备份 Flash 占用数据无效。".into());
    }
    Ok(Some(usage))
}

fn backup_flash_usage(
    r: &[u8; 256],
    parameters: Option<ParameterFlashUsage>,
) -> Result<Option<BackupFlashUsage>, String> {
    if word(r, 200) != 0x3250_4b42 {
        return Ok(None);
    }
    let count = |offset| (word(r, offset) != u32::MAX).then(|| word(r, offset));
    let usage = BackupFlashUsage {
        regions: [
            BackupFlashRegion {
                address: word(r, 208),
                capacity_bytes: word(r, 192),
                written_bytes: parameters.map(|p| p.written_bytes),
            },
            BackupFlashRegion {
                address: word(r, 212),
                capacity_bytes: word(r, 216),
                written_bytes: count(220),
            },
            BackupFlashRegion {
                address: word(r, 224),
                capacity_bytes: word(r, 228),
                written_bytes: count(232),
            },
        ],
        parameter_valid_bytes: count(204),
    };
    let invalid = || "固件返回的备份 Flash 分区数据无效。".to_owned();
    let mut capacity = 0u32;
    for (i, region) in usage.regions.iter().enumerate() {
        capacity = capacity
            .checked_add(region.capacity_bytes)
            .ok_or_else(invalid)?;
        let end = region
            .address
            .checked_add(region.capacity_bytes)
            .ok_or_else(invalid)?;
        if (region.capacity_bytes == 0) != (region.address == 0)
            || region
                .written_bytes
                .is_some_and(|written| written > region.capacity_bytes)
            || usage.regions[..i].iter().any(|other| {
                region.capacity_bytes > 0
                    && other.capacity_bytes > 0
                    && region.address < other.address + other.capacity_bytes
                    && other.address < end
            })
        {
            return Err(invalid());
        }
    }
    if usage.parameter_valid_bytes.is_some_and(|valid| {
        usage.regions[0]
            .written_bytes
            .is_none_or(|written| valid > written)
    }) {
        return Err(invalid());
    }
    Ok(Some(usage))
}

fn status(code: u32) -> &'static str {
    match code {
        2 => "当前固件未提供此参数操作。",
        3 => "参数超出固件允许的范围。",
        4 => "设备正忙，或此操作需要先失能。",
        5 => "参数已被其他操作修改，请刷新后重试。",
        6 => "Flash 保存未通过校验，请重启设备并重新读取参数。",
        7 => "Flash 参数格式较新，当前固件只能读取，不能覆盖。",
        8 => "设备已重启或连接已失效，请重新连接。",
        _ => "固件返回了未知的参数状态。",
    }
}
impl Client {
    pub fn start(&mut self, action: ParameterAction) -> Result<(), String> {
        if self.snapshot.busy {
            return Err("正在处理参数，请稍候。".into());
        }
        if !matches!(
            action,
            ParameterAction::Refresh | ParameterAction::Diagnostics
        ) && !self.snapshot.available
        {
            return Err("请先读取设备参数。".into());
        }
        if let ParameterAction::Write { key, value, .. } = &action {
            let entry = self
                .snapshot
                .entries
                .iter()
                .find(|p| p.key == *key)
                .ok_or("固件未提供此参数。")?;
            if value.wire().0 != entry.value.wire().0
                || !value.number().is_finite()
                || value.number() < entry.minimum
                || value.number() > entry.maximum
            {
                return Err("参数类型或范围不正确。".into());
            }
        }
        self.archive.clear();
        self.batch.clear();
        if let ParameterAction::Apply { changes, .. } = &action {
            if changes.is_empty() || changes.len() > 11 {
                return Err("一次可应用 1～11 个参数。".into());
            }
            let mut seen = std::collections::HashSet::new();
            for (key, value) in changes {
                let entry = self
                    .snapshot
                    .entries
                    .iter()
                    .find(|p| p.key == *key)
                    .ok_or("固件未提供此参数。")?;
                if !seen.insert(*key)
                    || value.wire().0 != entry.value.wire().0
                    || !value.number().is_finite()
                    || value.number() < entry.minimum
                    || value.number() > entry.maximum
                {
                    return Err("参数重复、类型或范围不正确。".into());
                }
                let (kind, bits) = value.wire();
                for field in [key.id, key.instance, kind, bits] {
                    self.batch.extend_from_slice(&field.to_le_bytes());
                }
            }
        }
        if !matches!(action, ParameterAction::Diagnostics) {
            self.snapshot.operation = self.snapshot.operation.wrapping_add(1);
            self.snapshot.busy = true;
            self.snapshot.writing = !action.is_read_only();
            self.snapshot.error = None;
        }
        self.action = Some(action);
        self.packet = None;
        self.entries.clear();
        self.deadline = None;
        Ok(())
    }
    pub fn fail(&mut self, message: String) {
        if matches!(self.action, Some(ParameterAction::Diagnostics)) {
            self.diagnostics.error = Some(message);
            self.diagnostics_due = Some(Instant::now() + Duration::from_secs(1));
            self.action = None;
            self.packet = None;
            return;
        }
        self.snapshot.busy = false;
        self.snapshot.writing = false;
        self.snapshot.error = Some(message);
        self.snapshot.flash_usage = None;
        self.snapshot.backup_flash = None;
        self.action = None;
        self.packet = None;
    }
    fn request(
        &mut self,
        op: u32,
        key: u32,
        instance: u32,
        typed: (u32, u32),
        revision: u32,
        session: u32,
    ) {
        self.sequence = self.sequence.wrapping_add(1).max(1);
        let mut p = [0; 64];
        for (i, v) in [
            self.sequence,
            session,
            op,
            key,
            instance,
            typed.0,
            typed.1,
            revision,
            self.snapshot.boot,
        ]
        .into_iter()
        .enumerate()
        {
            put(&mut p, i * 4, v);
        }
        let crc = checksum(&[&p[..60]]);
        put(&mut p, 60, crc);
        self.packet = Some(p);
        self.sent = None;
        self.deadline = Some(Instant::now() + Duration::from_secs(if op == 3 { 15 } else { 3 }));
    }
    pub fn poll(
        &mut self,
        base: u32,
        session: u32,
        mut read: impl FnMut(u32, &mut [u8]) -> Result<(), String>,
        mut write: impl FnMut(u32, &[u8]) -> Result<(), String>,
    ) {
        if !self.snapshot.busy && !matches!(self.action, Some(ParameterAction::Diagnostics)) {
            return;
        }
        let result = (|| {
            let mut h = [0; 16];
            read(base, &mut h)?;
            if word(&h, 0) != MAGIC || word(&h, 4) != 1 || word(&h, 12) != 512 {
                return Err("当前固件未提供兼容的在线配参服务。".into());
            }
            if self.packet.is_some() && word(&h, 8) != self.snapshot.boot {
                self.snapshot.available = false;
                self.snapshot.entries.clear();
                return Err(status(8).into());
            }
            if self.packet.is_none() {
                let boot = word(&h, 8);
                if !matches!(
                    self.action,
                    Some(ParameterAction::Refresh | ParameterAction::Diagnostics)
                ) && boot != self.snapshot.boot
                {
                    self.snapshot.available = false;
                    self.snapshot.entries.clear();
                    return Err(status(8).into());
                }
                if boot != self.snapshot.boot {
                    self.snapshot.available = false;
                    self.snapshot.entries.clear();
                    self.snapshot.flash_usage = None;
                    self.snapshot.backup_flash = None;
                }
                self.snapshot.boot = boot;
                match self.action.clone().ok_or("参数操作已失效。")? {
                    ParameterAction::BackupRead { region, slot, sequence } => {
                        if region > 2 || sequence == 0 { return Err("备份记录无效。".into()); }
                        self.request(10, region, slot, (0, sequence as u32), (sequence >> 32) as u32, session);
                    }
                    ParameterAction::Diagnostics => self.request(8, 0, 0, (0, 0), 0, session),
                    ParameterAction::Refresh => self.request(6, 0, 0, (0, 0), 0, session),
                    ParameterAction::Apply { changes, revision } => self.request(
                        7,
                        changes.len() as u32,
                        checksum(&[&self.batch]),
                        (0, 0),
                        revision,
                        session,
                    ),
                    ParameterAction::Write {
                        key,
                        value,
                        revision,
                    } => self.request(2, key.id, key.instance, value.wire(), revision, session),
                    ParameterAction::Save { revision } => {
                        self.request(3, 0, 0, (0, 0), revision, session)
                    }
                    ParameterAction::RestoreSaved { revision } => {
                        self.request(4, 0, 0, (0, 0), revision, session)
                    }
                    ParameterAction::RestoreDefaults { revision } => {
                        self.request(5, 0, 0, (0, 0), revision, session)
                    }
                }
            }
            let packet = self.packet.unwrap();
            if self
                .sent
                .is_none_or(|sent| sent.elapsed() > Duration::from_millis(200))
            {
                if word(&packet, 8) == 7 {
                    write(base + 336, &self.batch)?;
                }
                write(base + 16 + 4, &packet[4..])?;
                write(base + 16, &packet[..4])?;
                self.sent = Some(Instant::now());
            }
            let mut r = [0; 256];
            read(base + 80, &mut r)?;
            if word(&r, 0) != word(&packet, 0)
                || word(&r, 176) != session
                || word(&r, 180) != word(&packet, 60)
                || checksum(&[&r[..252]]) != word(&r, 252)
            {
                if self.deadline.is_some_and(|end| Instant::now() >= end) {
                    return Err("参数操作未收到确认；请刷新设备值，确认是否已生效或保存。".into());
                }
                return Ok(());
            }
            if word(&r, 8) != self.snapshot.boot {
                return Err(status(8).into());
            }
            if word(&r, 4) != 1 {
                if matches!(word(&r, 4), 4 | 8)
                    && matches!(word(&packet, 8), 1 | 6 | 8 | 9 | 10)
                    && self.deadline.is_some_and(|end| Instant::now() < end)
                {
                    let deadline = self.deadline;
                    self.request(
                        word(&packet, 8),
                        word(&packet, 12),
                        word(&packet, 16),
                        (word(&packet, 20), word(&packet, 24)),
                        word(&packet, 28),
                        session,
                    );
                    self.deadline = deadline;
                    return Ok(());
                }
                if word(&packet, 8) == 8 && matches!(word(&r, 4), 2 | 3 | 7) {
                    self.diagnostics_unsupported = true;
                    return Err("当前固件未提供驱动通信统计，请编译并烧录新版固件。".into());
                }
                return Err(status(word(&r, 4)).into());
            }
            let op = word(&packet, 8);
            self.update_backup_usage(&r)?;
            if op == 9 { return self.read_history_page(&r, &packet, session); }
            if op == 10 { return self.read_archive_page(&r, &packet, session); }

            if op == 8 {
                self.diagnostics = rtcore::driver_diagnostics::DriverDiagnostics::decode(
                    word(&r, 8),
                    &r[28..if word(&r, 108) == 0x324d4954 { 176 } else { 172 }],
                )?;
                self.action = None;
                self.packet = None;
                self.diagnostics_due = Some(Instant::now() + Duration::from_millis(500));
                if self.history_regions != 0 && self.history_epoch != (word(&r, 12), word(&r, 244), word(&r, 248)) {
                    self.start(ParameterAction::Refresh)?;
                }
                return Ok(());
            }
            if op != 1 && op != 6 {
                self.request(6, 0, 0, (0, 0), 0, session);
                return Ok(());
            }
            let count = word(&r, 20) as usize;
            if count > MAX_PARAMETERS {
                return Err("固件参数数量超出当前客户端容量。".into());
            }
            if op == 6 {
                self.scan_revision = word(&r, 12);
                self.count = count;
            } else {
                if word(&r, 12) != self.scan_revision || count != self.count {
                    return Err("读取过程中参数已改变，请刷新。".into());
                }
                let p = descriptor(&r)?;
                if self.entries.iter().any(|e| e.key == p.key) {
                    return Err("固件返回了重复的参数标识。".into());
                }
                self.entries.push(p);
            }
            if self.entries.len() < count {
                self.request(1, self.entries.len() as u32, 0, (0, 0), 0, session);
                return Ok(());
            }
            let flags = word(&r, 24);
            let flash_usage = flash_usage(&r)?;
            let backup_flash = backup_flash_usage(&r, flash_usage)?;
            self.snapshot.available = true;
            self.snapshot.busy = false;
            self.snapshot.writing = false;
            self.snapshot.revision = word(&r, 12);
            self.snapshot.saved_revision = word(&r, 16);
            self.snapshot.storage_available = flags & 1 != 0;
            self.snapshot.storage_readonly = flags & 2 != 0;
            self.snapshot.flash_usage = flash_usage;
            self.snapshot.backup_flash = backup_flash;
            self.snapshot.dirty = flags & 4 != 0;
            self.snapshot.rejected_saved_values = flags & 8 != 0;
            self.snapshot.entries = std::mem::take(&mut self.entries);
            if self.history_regions != 0 {
                self.history = rtcore::BackupHistory::default();
                self.history_epoch = (word(&r, 12), word(&r, 244), word(&r, 248));
                self.snapshot.busy = true;
                self.request(9, self.history_regions.trailing_zeros(), 0, (0, 0), 0, session);
                return Ok(());
            }
            self.action = None;
            self.packet = None;
            Ok(())
        })();
        if let Err(error) = result {
            self.fail(error);
        }
    }

    pub fn poll_diagnostics(&mut self) {
        if !self.diagnostics_unsupported
            && self.action.is_none()
            && !self.snapshot.busy
            && self.diagnostics_due.is_none_or(|due| Instant::now() >= due)
        {
            let _ = self.start(ParameterAction::Diagnostics);
        }
    }
}


