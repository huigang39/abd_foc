//! Non-mutating snapshot reads use the same paced mailbox as SDO reads.
//! They never replace the staged/live SDO cache or its revision.
use super::*;
mod records;
#[cfg(test)]
mod tests;

const HISTORY: u32 = 9;
const READ: u32 = 10;
const MAX_BYTES: usize = 4096;
const MAX_SLOTS: u32 = 256;

#[derive(Clone, Copy, Debug)]
struct Slot {
    index: u32,
    seq: u64,
    len: usize,
    crc: u32,
}

#[derive(Default)]
pub(super) struct Snapshot {
    region: u32,
    slots: Vec<Slot>,
    total: u32,
    issues: Vec<Value>,
    selected: Option<Slot>,
    bytes: Vec<u8>,
}

impl Snapshot {
    pub(super) fn view(self, entries: &[Value]) -> Result<Value, String> {
        let rows = records::decode(&self.bytes, entries)?;
        let versions: Vec<_> = self
            .slots
            .iter()
            .map(|s| {
                json!({
                    "sequence":s.seq.to_string(), "slot":s.index, "bytes":s.len
                })
            })
            .collect();
        Ok(json!({
            "region":self.region, "versions":versions, "capacity":self.total,
            "invalid":self.issues.len(), "issues":self.issues, "sequence":self.selected.map(|s|s.seq.to_string()),
            "rows":rows
        }))
    }
}

type Reply = Result<Snapshot, String>;

pub(super) struct Read {
    snapshot: Snapshot,
    wanted: Option<u64>,
    tx: Sender<Reply>,
}

pub(super) fn begin(
    state: &mut RtlinkDaemonState,
    params: &Value,
) -> Result<(Receiver<Reply>, i64, u32), String> {
    if !state.connected || !state.has_seqlock_mailbox() || address(&state.profile).is_none() {
        return Err("请通过支持备份读取的设备邮箱连接".into());
    }
    let device = state.device_session.as_ref().ok_or("请先连接设备")?.id;
    if params["session"].as_i64() != Some(device) {
        return Err("设备已切换，请重新读取".into());
    }
    if state.fault_reset.is_some()
        || state.parameters.running()
        || state.parameters.calibration_refresh.is_some()
    {
        return Err("设备正在读写，请稍后重试".into());
    }
    let client = &mut state.parameters;
    if client.entries.is_none() {
        return Err("请等待读取 SDO 后重试".into());
    }
    let region = params["region"]
        .as_u64()
        .filter(|x| *x < 3)
        .ok_or("未知备份分区")? as u32;
    let wanted = match params.get("sequence") {
        None | Some(Value::Null) => None,
        Some(v) => Some(
            v.as_str()
                .and_then(|s| s.parse::<u64>().ok())
                .filter(|v| *v > 0)
                .ok_or("无效的备份版本")?,
        ),
    };
    Ok((enqueue(client, region, wanted), device, client.boot))
}

fn enqueue(client: &mut Client, region: u32, wanted: Option<u64>) -> Receiver<Reply> {
    let (tx, rx) = mpsc::channel();
    let command = [0, 0, HISTORY, region, 0, 0, 0, 0, client.boot];
    client.start_job(
        command,
        Completion::History(Read {
            snapshot: Snapshot {
                region,
                ..Default::default()
            },
            wanted,
            tx,
        }),
    );
    rx
}

fn wide(data: &[u8], i: usize) -> u64 {
    u64::from(word(data, i)) | (u64::from(word(data, i + 1)) << 32)
}

impl Read {
    pub(super) fn complete(self, result: Result<bool, String>) {
        let _ = self.tx.send(result.map(|_| self.snapshot));
    }

    pub(super) fn receive(
        &mut self,
        cmd: &mut [u32; 9],
        reply: &[u8; 256],
    ) -> Result<bool, String> {
        match word(reply, 1) {
            1 => {}
            2 => return Err("设备未提供此分区或不支持备份读取".into()),
            4 => return Err("设备正忙，请稍后重新读取".into()),
            5 => return Err("备份版本已变化，请重新读取".into()),
            6 => return Err("设备读取备份失败".into()),
            _ => return Err("设备未确认备份读取".into()),
        }
        let s = &mut self.snapshot;
        if word(reply, 8) != s.region {
            return Err("备份分区不符".into());
        }
        if cmd[2] == HISTORY {
            let (total, start, n) = (word(reply, 9), word(reply, 10), word(reply, 11));
            if word(reply, 7) != 0x3154_5348
                || !(1..=MAX_SLOTS).contains(&total)
                || (s.total != 0 && s.total != total)
                || start != cmd[4]
                || start >= total
                || n != (total - start).min(4)
            {
                return Err("备份目录不完整".into());
            }
            s.total = total;
            for i in 0..n {
                let off = 12 + 8 * i as usize;
                let index = word(reply, off);
                if index != start + i {
                    return Err("备份目录顺序错误".into());
                }
                match word(reply, off + 1) {
                    0 => continue,
                    2 => {
                        let code = word(reply, off + 7);
                        let reason = match code {
                            1 => "读取失败",
                            2 => "无法识别的格式",
                            3 => "写入未完成",
                            4 => "版本不兼容",
                            5 => "记录头校验失败",
                            6 => "内容校验失败",
                            7 => "记录结构无效",
                            _ => "记录不可用",
                        };
                        s.issues.push(json!({"slot":index,"code":code,"reason":reason,"bytes":word(reply,off+6)}));
                        continue;
                    }
                    1 => {}
                    _ => return Err("未知备份状态".into()),
                }
                let slot = Slot {
                    index,
                    seq: wide(reply, off + 2),
                    len: word(reply, off + 4) as usize,
                    crc: word(reply, off + 5),
                };
                if slot.seq == 0 || slot.len > MAX_BYTES {
                    return Err("备份目录无效".into());
                }
                s.slots.push(slot);
            }
            cmd[4] += n;
            if cmd[4] < total {
                return Ok(false);
            }
            s.slots.sort_by_key(|slot| std::cmp::Reverse(slot.seq));
            let Some(slot) = s
                .slots
                .iter()
                .copied()
                .find(|slot| self.wanted.is_none_or(|v| slot.seq == v))
            else {
                if self.wanted.is_some() {
                    return Err("此版本已被覆盖，请刷新备份".into());
                }
                return Ok(true);
            };
            s.selected = Some(slot);
            cmd[2] = READ;
            cmd[4] = slot.index;
            cmd[5] = 0;
            cmd[6] = slot.seq as u32;
            cmd[7] = (slot.seq >> 32) as u32;
            return Ok(false);
        }
        let slot = s.selected.ok_or("尚未选择备份版本")?;
        let offset = word(reply, 13) as usize;
        let count = word(reply, 14) as usize;
        if cmd[2] != READ
            || word(reply, 7) != 0x3144_5348
            || word(reply, 9) != slot.index
            || wide(reply, 10) != slot.seq
            || word(reply, 12) as usize != slot.len
            || offset != s.bytes.len()
            || offset > slot.len
            || count != (slot.len - offset).min(112)
            || word(reply, 15) != slot.crc
        {
            return Err("备份分页不匹配，请重新读取".into());
        }
        s.bytes.extend_from_slice(&reply[64..64 + count]);
        cmd[5] = s.bytes.len() as u32;
        if s.bytes.len() != slot.len {
            return Ok(false);
        }
        if crc32_ieee(&s.bytes) != slot.crc {
            return Err("备份内容校验失败".into());
        }
        Ok(true)
    }
}
