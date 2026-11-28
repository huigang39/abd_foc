use super::integrity::checksum;
use rtcore::{Parameter, ParameterAction, ParameterKey, ParameterSnapshot, ParameterValue};
use std::time::{Duration, Instant};

#[cfg(test)]
const BASE: u32 = 0x3800_0800;
const MAGIC: u32 = 0x3152_4150;
const MAX_PARAMETERS: usize = 256;

#[derive(Default)]
pub(super) struct Client {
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
        name: string(&r[96..160])?,
        unit: string(&r[160..176])?,
        value: value(kind, word(r, 44))?,
        saved: value(kind, word(r, 48))?,
        default: value(kind, word(r, 52))?,
        minimum: f64::from(f32::from_bits(word(r, 56))),
        maximum: f64::from(f32::from_bits(word(r, 60))),
        disabled_only: word(r, 40) & 1 != 0,
    };
    if word(r, 40) & !1 != 0
        || p.name.is_empty()
        || !p.minimum.is_finite()
        || !p.maximum.is_finite()
        || p.minimum > p.maximum
    {
        return Err("固件参数描述无效。".into());
    }
    Ok(p)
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
        if !matches!(action, ParameterAction::Refresh) && !self.snapshot.available {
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
        self.snapshot.operation = self.snapshot.operation.wrapping_add(1);
        self.snapshot.busy = true;
        self.snapshot.error = None;
        self.action = Some(action);
        self.packet = None;
        self.entries.clear();
        self.deadline = None;
        Ok(())
    }
    pub fn fail(&mut self, message: String) {
        self.snapshot.busy = false;
        self.snapshot.error = Some(message);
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
        if !self.snapshot.busy {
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
                if !matches!(self.action, Some(ParameterAction::Refresh))
                    && boot != self.snapshot.boot
                {
                    self.snapshot.available = false;
                    self.snapshot.entries.clear();
                    return Err(status(8).into());
                }
                self.snapshot.boot = boot;
                match self.action.clone().ok_or("参数操作已失效。")? {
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
                return Err(status(word(&r, 4)).into());
            }
            let op = word(&packet, 8);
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
            self.snapshot.available = true;
            self.snapshot.busy = false;
            self.snapshot.revision = word(&r, 12);
            self.snapshot.saved_revision = word(&r, 16);
            self.snapshot.storage_available = flags & 1 != 0;
            self.snapshot.storage_readonly = flags & 2 != 0;
            self.snapshot.dirty = flags & 4 != 0;
            self.snapshot.rejected_saved_values = flags & 8 != 0;
            self.snapshot.entries = std::mem::take(&mut self.entries);
            self.action = None;
            self.packet = None;
            Ok(())
        })();
        if let Err(error) = result {
            self.fail(error);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct Wire {
        memory: [u8; 512],
        requests: Vec<[u8; 64]>,
        revision: u32,
        value: f32,
        saved: f32,
        corrupt: bool,
    }
    impl Wire {
        fn new() -> Self {
            let mut s = Self {
                memory: [0; 512],
                requests: vec![],
                revision: 1,
                value: 100.0,
                saved: 100.0,
                corrupt: false,
            };
            for (i, v) in [MAGIC, 1, 77, 512].into_iter().enumerate() {
                put(&mut s.memory, i * 4, v);
            }
            s
        }
        fn reply(&mut self) {
            let q: [u8; 64] = self.memory[16..80].try_into().unwrap();
            assert_eq!(word(&q, 60), checksum(&[&q[..60]]));
            self.requests.push(q);
            let op = word(&q, 8);
            if op == 7 {
                let size = word(&q, 12) as usize * 16;
                let data = &self.memory[336..336 + size];
                assert_eq!(checksum(&[data]), word(&q, 16));
                assert_eq!(size, 16);
                assert_eq!(word(data, 0), 0x1001);
                assert_eq!(word(data, 8), 1);
                self.value = f32::from_bits(word(data, 12));
                self.revision += 1;
            }
            if op == 2 {
                assert_eq!(word(&q, 20), 1);
                self.value = f32::from_bits(word(&q, 24));
                self.revision += 1;
            }
            if op == 3 {
                self.saved = self.value;
            }
            let mut r = [0; 256];
            let status = if op == 3 && word(&q, 28) != self.revision {
                5
            } else {
                1
            };
            for (i, v) in [
                word(&q, 0),
                status,
                77,
                self.revision,
                1,
                1,
                1 | if self.value != self.saved { 4 } else { 0 },
                0x1001,
                0,
                1,
                0,
                self.value.to_bits(),
                self.saved.to_bits(),
                100f32.to_bits(),
                1f32.to_bits(),
                1000f32.to_bits(),
            ]
            .into_iter()
            .enumerate()
            {
                put(&mut r, i * 4, v);
            }
            r[64..71].copy_from_slice(b"Current");
            r[96..105].copy_from_slice(b"Bandwidth");
            r[160..162].copy_from_slice(b"Hz");
            put(&mut r, 176, word(&q, 4));
            put(&mut r, 180, word(&q, 60));
            let crc = checksum(&[&r[..252]]);
            put(&mut r, 252, crc ^ u32::from(self.corrupt));
            self.memory[80..336].copy_from_slice(&r);
        }
    }
    fn tick(client: &mut Client, wire: &RefCell<Wire>) {
        client.poll(
            BASE,
            0xfedc_ba98,
            |address, out| {
                let w = wire.borrow();
                let start = (address - BASE) as usize;
                out.copy_from_slice(&w.memory[start..start + out.len()]);
                Ok(())
            },
            |address, data| {
                let mut w = wire.borrow_mut();
                let start = (address - BASE) as usize;
                w.memory[start..start + data.len()].copy_from_slice(data);
                if address == BASE + 16 {
                    w.reply();
                }
                Ok(())
            },
        );
    }
    fn complete(client: &mut Client, wire: &RefCell<Wire>) {
        for _ in 0..10 {
            tick(client, wire);
            if !client.snapshot.busy {
                return;
            }
        }
        panic!("did not complete");
    }
    #[test]
    fn firmware_discovery_typed_write_and_explicit_save() {
        let wire = RefCell::new(Wire::new());
        let mut client = Client::default();
        assert!(client.snapshot.entries.is_empty());
        client.start(ParameterAction::Refresh).unwrap();
        complete(&mut client, &wire);
        assert_eq!(client.snapshot.entries.len(), 1);
        assert_eq!(client.snapshot.entries[0].name, "Bandwidth");
        assert_eq!(
            wire.borrow()
                .requests
                .iter()
                .map(|q| word(q, 8))
                .collect::<Vec<_>>(),
            [6, 1]
        );
        client
            .start(ParameterAction::Write {
                key: ParameterKey {
                    id: 0x1001,
                    instance: 0,
                },
                value: ParameterValue::Float(123.125),
                revision: 1,
            })
            .unwrap();
        complete(&mut client, &wire);
        assert!(client.snapshot.dirty);
        assert_eq!(wire.borrow().saved, 100.0);
        assert_eq!(
            client.snapshot.entries[0].value,
            ParameterValue::Float(123.125)
        );
        assert!(
            wire.borrow()
                .requests
                .iter()
                .all(|q| word(q, 4) == 0xfedc_ba98)
        ); // integer owner token, no f32 conversion
        client.start(ParameterAction::Save { revision: 2 }).unwrap();
        complete(&mut client, &wire);
        assert!(!client.snapshot.dirty);
        assert_eq!(wire.borrow().saved, 123.125);
        assert!(
            client
                .start(ParameterAction::Write {
                    key: ParameterKey {
                        id: 0x1001,
                        instance: 0
                    },
                    value: ParameterValue::Float(f32::NAN),
                    revision: 2
                })
                .is_err()
        );
    }
    #[test]
    fn apply_batch_is_published_before_request_and_does_not_save() {
        let wire = RefCell::new(Wire::new());
        let mut client = Client::default();
        client.start(ParameterAction::Refresh).unwrap();
        complete(&mut client, &wire);
        let changes = vec![(
            ParameterKey {
                id: 0x1001,
                instance: 0,
            },
            ParameterValue::Float(250.0),
        )];
        client
            .start(ParameterAction::Apply {
                changes: changes.clone(),
                revision: 1,
            })
            .unwrap();
        complete(&mut client, &wire);
        assert!(client.snapshot.error.is_none());
        assert_eq!(
            client.snapshot.entries[0].value,
            ParameterValue::Float(250.0)
        );
        assert_eq!(wire.borrow().saved, 100.0);
        assert!(client.snapshot.dirty);
        let duplicate = vec![changes[0], changes[0]];
        assert!(
            client
                .start(ParameterAction::Apply {
                    changes: duplicate,
                    revision: 2
                })
                .is_err()
        );
        assert!(!client.snapshot.busy);
        client.start(ParameterAction::Save { revision: 2 }).unwrap();
        complete(&mut client, &wire);
        assert_eq!(wire.borrow().saved, 250.0);
        assert!(!client.snapshot.dirty);
    }
    #[test]
    fn corrupt_replies_and_reboots_are_never_reported_as_success() {
        let wire = RefCell::new(Wire::new());
        wire.borrow_mut().corrupt = true;
        let mut client = Client::default();
        client.start(ParameterAction::Refresh).unwrap();
        tick(&mut client, &wire);
        assert!(client.snapshot.busy && !client.snapshot.available);
        client.deadline = Some(Instant::now() - Duration::from_secs(1));
        tick(&mut client, &wire);
        assert!(!client.snapshot.busy && client.snapshot.error.is_some());
        wire.borrow_mut().corrupt = false;
        client.start(ParameterAction::Refresh).unwrap();
        tick(&mut client, &wire);
        put(&mut wire.borrow_mut().memory, 8, 78);
        tick(&mut client, &wire);
        assert!(!client.snapshot.available && client.snapshot.entries.is_empty());
        assert!(client.snapshot.error.as_ref().unwrap().contains("重启"));
    }
}
