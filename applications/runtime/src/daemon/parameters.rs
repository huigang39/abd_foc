use super::*;
mod install;
use crc32fast::hash as crc32_ieee;
use install::Readback;
pub(super) use install::install_project;
use std::sync::mpsc::{self, Receiver, Sender};

const DESCRIBE: u32 = 1;
const WRITE: u32 = 2;
const SAVE: u32 = 3;
const DEFAULTS: u32 = 5;
const INFO: u32 = 6;
const FRICTION: u32 = 11;
const TUNE: u32 = 12;
const DESCRIBE_LIVE: u32 = 0x3156494C;
const MAX_ENTRIES: usize = 192;
const TIMEOUT: Duration = Duration::from_secs(40);

pub(super) fn word(data: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(data[index * 4..index * 4 + 4].try_into().unwrap())
}

fn text_field(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes.split(|b| *b == 0).next().unwrap_or_default())
        .trim()
        .to_owned()
}

pub(super) fn address(profile: &DeviceProfile) -> Option<u32> {
    profile.diagnostics["parametersAddress"]
        .as_str()
        .or(profile.connection.parameters_address.as_deref())
        .and_then(|s| parse_hex_or_u32(s, "parametersAddress").ok())
        .filter(|v| *v != 0 && v.checked_add(512).is_some())
}

pub(super) fn read_header(
    base: u32,
    read: impl Fn(u32, &mut [u8]) -> Result<(), String>,
) -> Result<[u8; 20], String> {
    let mut header = [0; 20];
    read(base, &mut header).map_err(|e| format!("读取参数邮箱失败（0x{base:08X}），{e}"))?;
    if word(&header, 0) != 0x3152_4150 || word(&header, 1) != 1 || word(&header, 3) != 512 {
        return Err(format!(
            "设备参数邮箱不可用（0x{base:08X}），请核对工程与设备固件"
        ));
    }
    Ok(header)
}

fn description(reply: &[u8; 256]) -> Result<Value, String> {
    let id = word(reply, 7);
    let kind = word(reply, 9);
    let flags = word(reply, 10);
    let min = f32::from_bits(word(reply, 14));
    let max = f32::from_bits(word(reply, 15));
    let name = text_field(&reply[96..160]);
    if name.is_empty()
        || !min.is_finite()
        || !max.is_finite()
        || min > max
        || !matches!(kind, 1 | 2)
    {
        return Err(format!("参数 {id:#x} 的描述无效"));
    }
    let value = match kind {
        2 if word(reply, 11) <= 1 => json!(word(reply, 11)),
        1 if f32::from_bits(word(reply, 11)).is_finite() => json!(f32::from_bits(word(reply, 11))),
        _ => return Err(format!("参数 {id:#x} 的值无效")),
    };
    let active = if flags & 16 != 0 {
        match kind {
            2 if word(reply, 8) <= 1 => json!(word(reply, 8)),
            1 if f32::from_bits(word(reply, 8)).is_finite() => json!(f32::from_bits(word(reply, 8))),
            _ => return Err(format!("参数 {id:#x} 的运行值无效")),
        }
    } else {
        Value::Null
    };
    let section = match flags & 7 {
        f if f & 6 != 0 => "只读",
        _ if !active.is_null() => "重启生效",
        1 => "需停机修改",
        _ => "在线调整",
    };
    Ok(json!({
        "id":format!("param.{id:04X}"), "parameterId":id,"name":name,"label":name,
        "index":format!("0x{id:04X}"),"group":text_field(&reply[64..96]),"section":section,
        "type":if kind==2 {"bool"}else{"f32"},"unit":text_field(&reply[160..176]),
        "options":if kind==2 {json!({"0":"关闭","1":"开启"})}else{Value::Null},
        "integer":flags&8!=0,"activeValue":active,
        "requiresDisabled":flags&1!=0,"writable":flags&6==0,"min":min,"max":max,"value":value,"preview":false
    }))
}

#[derive(Default)]
pub(super) struct Client {
    pub entries: Option<Vec<Value>>,
    pub confirmed_objects: std::collections::BTreeSet<String>,
    pub generation: u64,
    pub failed: bool,
    pub friction: Value,
    friction_requested: bool,
    calibration_refresh: Option<CalibrationRefresh>,
    sequence: u32,
    boot: u32,
    revision: u32,
    job: Option<Job>,
}

enum CalibrationRefresh {
    AwaitingDevice(Instant),
    Reading(Receiver<Result<(), String>>),
}

struct Job {
    readback: Readback,
    expected: Vec<Value>,
    command: [u32; 9],
    sent: Option<(Instant, u32)>,
    started: Instant,
    count: usize,
    staged: Vec<Value>,
    completed: Sender<Result<(), String>>,
}

impl Client {
    pub fn reset(&mut self) {
        self.entries = None;
        self.calibration_refresh = None;
        self.confirmed_objects.clear();
        self.clear_friction();
        self.job = None;
        self.failed = false;
        self.generation = self.generation.wrapping_add(1);
    }
    pub fn expire(&mut self) {
        if self
            .job
            .as_ref()
            .is_some_and(|job| job.started.elapsed() >= TIMEOUT)
        {
            self.reset();
            self.failed = true;
        }
    }
    pub(super) fn mutating(&self) -> bool {
        self.job
            .as_ref()
            .is_some_and(|job| matches!(job.command[2], WRITE | TUNE | SAVE | DEFAULTS))
    }

    pub fn running(&self) -> bool {
        self.job.is_some() || self.friction_requested
    }

    pub fn clear_friction(&mut self) {
        self.friction = Value::Null;
        self.friction_requested = false;
        if self
            .job
            .as_ref()
            .is_some_and(|job| job.command[2] == FRICTION)
        {
            self.job = None;
        }
        self.generation = self.generation.wrapping_add(1);
    }

    pub fn refresh_after_calibration(&mut self) {
        if self.entries.is_some() {
            self.calibration_refresh = Some(CalibrationRefresh::AwaitingDevice(Instant::now()));
        }
    }

    // The confirm pulse is queued before the firmware changes its parameter revision.
    // Read back only after the pending flag clears, without replaying any writes.
    pub fn poll_calibration_refresh(&mut self, ready: bool) -> Option<Result<(), String>> {
        match self.calibration_refresh.as_ref()? {
            CalibrationRefresh::AwaitingDevice(started) => {
                if started.elapsed() >= TIMEOUT {
                    self.calibration_refresh = None;
                    self.entries = None;
                    self.failed = true;
                    self.generation = self.generation.wrapping_add(1);
                    return Some(Err("等待设备确认校准超时，请重新读取参数".into()));
                }
                if ready && !self.running() {
                    let mut command = [0; 9];
                    command[2] = INFO;
                    self.calibration_refresh =
                        Some(CalibrationRefresh::Reading(self.enqueue(command)));
                }
                None
            }
            CalibrationRefresh::Reading(rx) => {
                let result = match rx.try_recv() {
                    Ok(result) => result,
                    Err(mpsc::TryRecvError::Empty) => return None,
                    Err(mpsc::TryRecvError::Disconnected) => Err("校准后参数回读中断".into()),
                };
                self.calibration_refresh = None;
                Some(result)
            }
        }
    }

    pub fn request_friction(&mut self) {
        self.friction_requested = true;
    }

    fn begin(
        &mut self,
        method: &str,
        params: &Value,
    ) -> Result<Receiver<Result<(), String>>, String> {
        if self.running() || self.calibration_refresh.is_some() {
            return Err("设备参数正在读写，请稍后重试".into());
        }
        let mut command = [0; 9];
        if method == "sdo.refresh" {
            command[2] = INFO;
        } else {
            let entries = self.entries.as_ref().ok_or("请先读取设备参数表")?;
            command[7] = self.revision;
            command[8] = self.boot;
            match method {
                "sdo.write" => {
                    let entry = entries
                        .iter()
                        .find(|e| e["id"] == params["key"])
                        .ok_or("未知设备参数")?;
                    if entry["writable"] != true {
                        return Err("参数只读或由标定流程管理".into());
                    }
                    let temporary = params["temporary"] == true;
                    let separate = !entry["activeValue"].is_null();
                    if let Some(previous) = params.get("expectedValue") {
                        let numeric = |value: &Value| {
                            value
                                .as_f64()
                                .or_else(|| value.as_bool().map(|b| f64::from(u8::from(b))))
                        };
                        let expected = numeric(previous).ok_or("缺少有效的原参数值")? as f32;
                        if !expected.is_finite()
                            || numeric(&entry[if temporary && separate { "activeValue" } else { "value" }])
                                .map(|v| v as f32) != Some(expected)
                        {
                            return Err("参数值已变化，请核对后重新调整".into());
                        }
                    }
                    let value = as_f64(&params["value"])
                        .or_else(|| {
                            params["value"]
                                .as_bool()
                                .map(|flag| if flag { 1.0 } else { 0.0 })
                        })
                        .filter(|v| v.is_finite())
                        .ok_or("参数必须是有限数值")?;
                    if entry["integer"] == true && value.fract() != 0. {
                        return Err("此参数必须为整数".into());
                    }
                    let v = value as f32;
                    if !v.is_finite()
                        || v < entry["min"].as_f64().ok_or("设备未提供参数下限")? as f32
                        || v > entry["max"].as_f64().ok_or("设备未提供参数上限")? as f32
                    {
                        return Err("超出设备参数范围".into());
                    }
                    command[2] = if temporary && separate { TUNE } else { WRITE };
                    command[3] = entry["parameterId"]
                        .as_u64()
                        .and_then(|id| u32::try_from(id).ok())
                        .ok_or("设备参数编号无效")?;
                    if entry["type"] == "bool" {
                        if value != 0.0 && value != 1.0 {
                            return Err("开关值只允许 0 或 1".into());
                        }
                        command[5] = 2;
                        command[6] = value as u32;
                    } else {
                        command[5] = 1;
                        command[6] = v.to_bits();
                    }
                }
                "sdo.save_flash" => command[2] = SAVE,
                "sdo.restore_defaults" => command[2] = DEFAULTS,
                _ => return Err("未知设备参数操作".into()),
            }
        }
        Ok(self.enqueue(command))
    }

    fn enqueue(&mut self, command: [u32; 9]) -> Receiver<Result<(), String>> {
        let (tx, rx) = mpsc::channel();
        self.job = Some(Job {
            readback: Readback::Normal,
            expected: Vec::new(),
            command,
            sent: None,
            started: Instant::now(),
            count: 0,
            staged: Vec::new(),
            completed: tx,
        });
        rx
    }

    pub fn tick(
        &mut self,
        base: u32,
        owner: u32,
        read: impl Fn(u32, &mut [u8]) -> Result<(), String>,
        write: impl Fn(u32, &[u8]) -> Result<(), String>,
    ) {
        if self.job.is_none() && self.friction_requested {
            self.friction_requested = false;
            let mut cmd = [0; 9];
            cmd[2] = FRICTION;
            drop(self.enqueue(cmd));
        }
        let Some(mut job) = self.job.take() else {
            return;
        };
        let result = job
            .step(base, owner, &mut self.sequence, read, write)
            .and_then(|done| if done { job.finish_stage() } else { Ok(false) });
        if matches!(result, Ok(false)) {
            self.job = Some(job);
            return;
        }
        if job.command[2] == FRICTION {
            self.friction = match result {
                Ok(_) => job.staged.pop().unwrap_or_default(),
                Err(error) => json!({"error":error}),
            };
            self.generation = self.generation.wrapping_add(1);
            return;
        }
        self.failed = result.is_err();
        if result.is_ok() {
            self.boot = job.command[8];
            self.revision = job.command[7];
            if job.command[2] != SAVE {
                self.entries = Some(job.staged);
            }
        } else {
            self.entries = None;
        }
        self.generation = self.generation.wrapping_add(1);
        let _ = job.completed.send(result.map(|_| ()));
    }
}

impl Job {
    fn friction_page(&mut self, reply: &[u8; 256]) -> Result<(), String> {
        let sample = |i| {
            let value = f32::from_bits(word(reply, i));
            if value.is_finite() {
                Ok(value)
            } else {
                Err("摩擦辨识数据无效")
            }
        };
        let start = word(reply, 7);
        let index = word(reply, 15);
        if index != self.command[3] * 12 {
            return Err("摩擦辨识数据顺序错误".into());
        }
        if index == 0 {
            let width = sample(13)?;
            if width <= 0. {
                return Err("摩擦辨识特征速度无效".into());
            }
            self.staged.push(json!({
                "start":start, "coulomb":sample(8)?, "viscous":sample(9)?, "bias":sample(10)?,
                "positive":sample(11)?, "negative":sample(12)?, "width":width,
                "residual":sample(14)?, "samples":[]
            }));
        }
        let model = self.staged.first_mut().ok_or("缺少摩擦辨识数据")?;
        if model["start"] != start {
            return Err("摩擦辨识结果已改变".into());
        }
        let points = model["samples"]
            .as_array_mut()
            .ok_or("摩擦辨识数据格式无效")?;
        for i in 0..12 {
            points.push(json!([sample(16 + 2 * i)?, sample(17 + 2 * i)?]));
        }
        Ok(())
    }

    fn step(
        &mut self,
        base: u32,
        owner: u32,
        sequence: &mut u32,
        read: impl Fn(u32, &mut [u8]) -> Result<(), String>,
        write: impl Fn(u32, &[u8]) -> Result<(), String>,
    ) -> Result<bool, String> {
        if self.started.elapsed() >= TIMEOUT {
            return Err("设备参数操作超时，请重新读取".into());
        }
        if let Some((at, crc)) = self.sent {
            let mut reply = [0; 256];
            read(base + 80, &mut reply)?;
            if word(&reply, 0) != self.command[0]
                || word(&reply, 44) != owner
                || word(&reply, 45) != crc
                || word(&reply, 63) != crc32_ieee(&reply[..252])
            {
                if at.elapsed() > Duration::from_secs(if self.command[2] == SAVE { 10 } else { 2 })
                {
                    return Err("未收到有效参数应答，请重新读取".into());
                }
                return Ok(false);
            }
            if word(&reply, 2) != self.command[8] {
                return Err("设备已重启，请重新读取".into());
            }
            match word(&reply, 1) {
                1 => {}
                2 => return Err("设备不支持此参数操作".into()),
                3 => return Err("设备拒绝了参数或参数组合".into()),
                4 => return Err("设备正忙或需要先停机".into()),
                5 => return Err("设备参数版本已改变，请重新读取".into()),
                6 => return Err("设备保存参数失败".into()),
                7 => return Err("设备参数或存储区只读".into()),
                _ => return Err("设备会话无效，请重新连接".into()),
            }
            let count = word(&reply, 5) as usize;
            let rev = word(&reply, 3);
            if count > MAX_ENTRIES {
                return Err("设备参数数量超出协议范围".into());
            }
            self.check_storage(&reply, count, rev)?;
            if self.readback == Readback::Header {
                self.command[7] = rev;
                return Ok(true);
            }
            if self.command[2] == SAVE && self.readback == Readback::Normal {
                return Ok(true);
            }
            if self.command[2] == FRICTION {
                self.friction_page(&reply)?;
                if self.command[3] == 1 {
                    return Ok(true);
                }
                self.command[3] = 1;
            } else if self.command[2] == DESCRIBE {
                if self.command[7] != rev || self.count != count {
                    return Err("读取期间设备参数已变化，请重新读取".into());
                }
                let item = description(&reply)?;
                self.check_value(&reply, &item)?;
                if self.staged.iter().any(|v| v["id"] == item["id"]) {
                    return Err("设备参数编号重复".into());
                }
                self.staged.push(item);
            }
            if self.command[2] != FRICTION {
                self.count = count;
                self.command[7] = rev;
                if self.staged.len() == count {
                    return Ok(true);
                }
                self.command[2] = DESCRIBE;
                self.command[3] = self.staged.len() as u32;
                self.command[4] = DESCRIBE_LIVE;
                self.command[5] = 0;
                self.command[6] = 0;
            }
        } else {
            let header = read_header(base, read)?;
            let boot = word(&header, 2);
            if (self.readback != Readback::Normal || !matches!(self.command[2], INFO | FRICTION))
                && boot != self.command[8]
            {
                return Err("设备已重启，请重新读取".into());
            }
            self.command[8] = boot;
            if sequence.wrapping_add(1) | 0x8000_0000 == word(&header, 4) {
                *sequence = sequence.wrapping_add(1);
            }
        }
        *sequence = sequence.wrapping_add(1) | 0x8000_0000;
        self.command[0] = *sequence;
        self.command[1] = owner;
        let mut pkt = [0; 64];
        for (chunk, v) in pkt.chunks_exact_mut(4).zip(self.command) {
            chunk.copy_from_slice(&v.to_le_bytes());
        }
        let crc = crc32_ieee(&pkt[..60]);
        pkt[60..].copy_from_slice(&crc.to_le_bytes());
        write(base + 20, &pkt[4..])?;
        write(base + 16, &pkt[..4])?;
        self.sent = Some((Instant::now(), crc));
        Ok(false)
    }
}

pub(super) fn guarded_write(params: &Value) -> bool {
    ["expectedSessionId", "expectedMode", "expectedValue", "temporary"]
        .iter()
        .any(|key| params.get(*key).is_some())
}

fn check_write_context(state: &RtlinkDaemonState, params: &Value) -> Result<(), String> {
    if let Some(id) = params.get("expectedSessionId") {
        let id = id.as_i64().ok_or("设备会话编号无效")?;
        if state.device_session.as_ref().map(|s| s.id) != Some(id) {
            return Err("设备会话已切换，请重新调整".into());
        }
    }
    if let Some(mode) = params.get("expectedMode") {
        let mode = mode.as_i64().ok_or("控制模式无效")?;
        if state.motion_mode() != mode {
            return Err("控制模式已切换，请重新调整".into());
        }
    }
    Ok(())
}

pub(super) fn dispatch(shared: &Mutex<RtlinkDaemonState>, req: &Value) -> Value {
    let method = req["method"].as_str().unwrap_or_default();
    let mut session = None;
    let mut run = || -> Result<Value, String> {
        let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
        if !method.starts_with("sdo.") || !state.connected || !state.has_seqlock_mailbox() {
            return Ok(handle_rpc_request(&mut state, req));
        }
        if state.fault_reset.is_some() && method != "sdo.refresh" {
            return Err("正在清除故障，请等待设备确认".into());
        }
        if method == "sdo.write" {
            check_write_context(&state, &req["params"])?;
        }
        session = state.device_session.as_ref().map(|s| s.id);
        address(&state.profile).ok_or("当前配置未提供参数邮箱地址")?;
        let rx = state.parameters.begin(method, &req["params"])?;
        if method == "sdo.write"
            && let Some(key) = req["params"]["key"].as_str()
        {
            let value = &req["params"]["value"];
            state.push_log(
                "info",
                "sdo.write",
                if req["params"]["temporary"] == true {
                    format!("临时调节 {key} = {value}")
                } else {
                    format!("写入 SDO 配置 {key} = {value}")
                },
            );
        }
        drop(state);
        rx.recv_timeout(TIMEOUT + Duration::from_secs(1))
            .map_err(|_| "通信已中断或设备参数操作超时")??;
        let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
        if session != state.device_session.as_ref().map(|s| s.id)
            || state.parameters.entries.is_none()
        {
            return Err("设备已切换，请重新读取".into());
        }
        state.revision += 1;
        let mut response = json!({"jsonrpc":"2.0","id":req["id"]});
        response["result"] = state.build_full_state();
        state.record_parameters(method, &response["result"]);
        Ok(response)
    };
    run().unwrap_or_else(|err| {
        if session.is_some()
            && let Ok(mut state) = shared.lock()
            && state.device_session.as_ref().map(|s| s.id) == session
        {
            state.push_log("error", method, &err);
        }
        json!({"jsonrpc":"2.0","id":req["id"],"error":{"code":-32000,"message":err}})
    })
}

#[cfg(test)]
mod tests;
