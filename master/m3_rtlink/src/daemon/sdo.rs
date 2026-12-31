use super::*;
mod history;
mod install;
mod startup_sound;
use crc32fast::hash as crc32_ieee;
use install::Readback;
pub(super) use install::install_project;
use rt_shared::diagnostics::SDO_BUSY;
use std::sync::mpsc::{self, Receiver, Sender};

const DESCRIBE: u32 = 1;
const WRITE: u32 = 2;
const SAVE: u32 = 3;
const DEFAULTS: u32 = 5;
const INFO: u32 = 6;
const FRICTION: u32 = 11;
const TUNE: u32 = 12;
const TABLE: u32 = 14;
const TABLE_READ: u32 = 0;
const TABLE_STAGE: u32 = 1;
const TABLE_COMMIT: u32 = 2;
const TABLE_CHUNK_MAX: usize = 176;
const TABLE_RESERVED_OFFSET: u32 = 336;
const SDO_TYPE_CURVE: u32 = 6;
const SDO_FLAG_MODIFIED: u32 = 64;
pub(super) const DESCRIBE_LIVE: u32 = 0x3156494C;
const MAX_ENTRIES: usize = 384;
const PARAMETER_REJECTED: &str = "设备拒绝了参数或参数组合";
const TABLE_CHANGED: &str = "读取期间设备参数已变化, 请重新读取";
const TIMEOUT: Duration = Duration::from_secs(40);

pub(super) fn word(data: &[u8], index: usize) -> u32 {
    data.get(index * 4..index * 4 + 4)
        .and_then(|s| s.try_into().ok())
        .map_or(0, u32::from_le_bytes)
}

fn text_field(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes.split(|b| *b == 0).next().unwrap_or_default())
        .trim()
        .to_owned()
}

pub(super) fn address(profile: &DeviceProfile) -> Option<u32> {
    profile.diagnostics["sdoMailboxAddress"]
        .as_str()
        .or(profile.connection.sdo_mailbox_address.as_deref())
        .and_then(|s| parse_hex_or_u32(s, "sdoMailboxAddress").ok())
        .filter(|v| *v != 0 && v.checked_add(512).is_some())
}

pub(super) fn read_header(
    base: u32,
    read: impl Fn(u32, &mut [u8]) -> Result<(), String>,
) -> Result<[u8; 20], String> {
    let mut header = [0; 20];
    read(base, &mut header).map_err(|e| format!("读取参数邮箱失败 (0x{base:08X}), {e}"))?;
    if word(&header, 0) != 0x3152_4150 || word(&header, 1) != 1 || word(&header, 3) != 512 {
        return Err(format!(
            "设备参数邮箱不可用 (0x{base:08X}), 请核对工程与设备固件"
        ));
    }
    Ok(header)
}

fn mark_saved(entries: &mut [Value]) {
    for item in entries.iter_mut().filter(|item| item["writable"] == true) {
        item["savedValue"] = item["value"].clone();
        item["modified"] = json!(false);
    }
}

fn description(reply: &[u8; 256]) -> Result<Value, String> {
    let id = word(reply, 7);
    let kind = word(reply, 9);
    let flags = word(reply, 10);
    let min = f32::from_bits(word(reply, 14));
    let max = f32::from_bits(word(reply, 15));
    let name = text_field(&reply[112..160]);
    if name.is_empty()
        || !min.is_finite()
        || !max.is_finite()
        || min > max
        || !matches!(kind, 1 | 2 | SDO_TYPE_CURVE)
    {
        return Err(format!("参数 0x{id:04X} 的描述无效"));
    }
    let decode = |slot| {
        let bits = word(reply, slot);
        match kind {
            2 if bits <= 1 => Some(json!(bits)),
            1 | SDO_TYPE_CURVE if f32::from_bits(bits).is_finite() => {
                Some(json!(f32::from_bits(bits)))
            }
            _ => None,
        }
    };
    let value = decode(11).ok_or_else(|| format!("参数 0x{id:04X} 的值无效"))?;
    let saved = decode(12).unwrap_or(Value::Null);
    let modified = flags & 6 == 0
        && ((kind == SDO_TYPE_CURVE && (flags & SDO_FLAG_MODIFIED) != 0)
            || (!saved.is_null() && saved != value));
    let active = if flags & 16 != 0 {
        decode(8).ok_or_else(|| format!("参数 0x{id:04X} 的运行值无效"))?
    } else {
        Value::Null
    };
    let requires_reboot = flags & 32 != 0;
    let section = match flags & 7 {
        f if f & 6 != 0 => "只读",
        _ if requires_reboot => "重启生效",
        1 => "需停机修改",
        _ => "在线调整",
    };
    let group = text_field(&reply[64..112]);
    let mut entry = json!({
        "id":format!("sdo.{id:04X}"), "sdoId":id,"name":name,"label":name,
        "index":format!("0x{id:04X}"),"group":group,"section":section,
        "type":match kind { 2 => "bool", SDO_TYPE_CURVE => "curve", _ => "f32" },
        "unit":text_field(&reply[160..176]),
        "options":if kind==2 {json!({"0":"关闭","1":"开启"})}else{Value::Null},
        "integer":flags&8!=0,"activeValue":active,"savedValue":saved,"modified":modified,
        "requiresDisabled":flags&1!=0,"requiresReboot":requires_reboot,
        "writable":flags&6==0,"min":min,"max":max,"value":value,"preview":false
    });
    if kind == SDO_TYPE_CURVE {
        entry["points"] = json!([]);
    }
    Ok(entry)
}

#[derive(Default)]
pub(super) struct Client {
    pub entries: Option<Vec<Value>>,
    pub startup_sound: Value,
    pub confirmed_objects: std::collections::BTreeSet<String>,
    pub generation: u64,
    pub failed: bool,
    pub friction: Value,
    pub electrical_zero_rad: Option<f32>,
    pub thermal_models: Vec<Value>,
    friction_requested: bool,
    startup_sound_requested: bool,
    calibration_refresh: Option<CalibrationRefresh>,
    calibration_reader: Option<Sender<Result<(), String>>>,
    sequence: u32,
    pub(super) boot: u32,
    pub(super) revision: u32,
    job: Option<Job>,
}

enum CalibrationRefresh {
    AwaitingDevice {
        started: Instant,
        wait_confirm_clear: bool,
    },
    Reading(Receiver<Result<(), String>>),
}

enum Completion {
    Live(Sender<Result<(), String>>),
    History(history::Read),
    StartupSound(startup_sound::Op),
}

struct Job {
    electrical_zero_rad: Option<f32>,
    thermal_models: Vec<Value>,
    readback: Readback,
    expected: Vec<Value>,
    command: [u32; 9],
    sent: Option<(Instant, u32)>,
    started: Instant,
    count: usize,
    staged: Vec<Value>,
    seen_ids: std::collections::HashSet<u32>,
    table_write: Option<(u32, Vec<u8>, usize)>,
    table_reads: Vec<(usize, u32, u32, Vec<Value>)>,
    completed: Completion,
}

impl Client {
    pub fn reset(&mut self) {
        self.reset_internal(None);
    }

    pub fn reset_with_reason(&mut self, reason: &str) {
        self.reset_internal(Some(reason));
    }

    fn reset_internal(&mut self, reason: Option<&str>) {
        if let Some(reason) = reason {
            if let Some(job) = self.job.take() {
                match job.completed {
                    Completion::Live(tx) => {
                        let _ = tx.send(Err(reason.to_owned()));
                    }
                    Completion::History(read) => read.complete(Err(reason.to_owned())),
                    Completion::StartupSound(op) => op.complete(Err(reason.to_owned())),
                }
            }
            if let Some(reader) = self.calibration_reader.take() {
                let _ = reader.send(Err(reason.to_owned()));
            }
        }
        self.entries = None;
        self.startup_sound = Value::Null;
        self.startup_sound_requested = false;
        self.electrical_zero_rad = None;
        self.thermal_models.clear();
        self.calibration_refresh = None;
        self.calibration_reader = None;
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
            if let Some(completed) = self.job.take().map(|job| job.completed) {
                match completed {
                    Completion::History(read) => {
                        read.complete(Err("读取备份超时".into()));
                        return;
                    }
                    Completion::StartupSound(op) => {
                        op.complete(Err("上电音效操作超时".into()));
                        return;
                    }
                    Completion::Live(_) => {}
                }
            }
            self.reset();
            self.failed = true;
        }
    }
    pub(super) fn mutating(&self) -> bool {
        self.job.as_ref().is_some_and(|job| {
            matches!(job.command[2], WRITE | TUNE | SAVE | DEFAULTS)
                || (job.command[2] == TABLE && job.command[3] != TABLE_READ)
                || startup_sound::Op::is_mutating(&job.command)
        })
    }

    pub fn running(&self) -> bool {
        self.job.is_some() || self.friction_requested
    }

    pub fn has_pending_probe(&self) -> bool {
        self.startup_sound_requested
    }

    pub fn background_probe_active(&self) -> bool {
        self.friction_requested
            || self.startup_sound_requested
            || self.job.as_ref().is_some_and(|job| {
                job.command[2] == FRICTION
                    || matches!(&job.completed, Completion::StartupSound(op) if op.is_background())
            })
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

    pub fn refresh_pending_calibration(&mut self) {
        self.calibration_refresh = Some(CalibrationRefresh::AwaitingDevice {
            started: Instant::now(),
            wait_confirm_clear: false,
        });
    }

    pub fn refresh_after_calibration(&mut self) {
        if self.entries.is_some() {
            self.calibration_refresh = Some(CalibrationRefresh::AwaitingDevice {
                started: Instant::now(),
                wait_confirm_clear: true,
            });
        }
    }

    #[cfg(test)]
    pub fn poll_calibration_refresh(&mut self, ready: bool) -> Option<Result<(), String>> {
        self.poll_calibration_refresh_state(ready, ready)
    }

    pub fn poll_calibration_refresh_state(
        &mut self,
        idle: bool,
        confirmed: bool,
    ) -> Option<Result<(), String>> {
        let result = self.advance_calibration_refresh(idle, confirmed)?;
        if let Some(reader) = self.calibration_reader.take() {
            let _ = reader.send(result.clone());
        }
        Some(result)
    }

    fn advance_calibration_refresh(
        &mut self,
        idle: bool,
        confirmed: bool,
    ) -> Option<Result<(), String>> {
        match self.calibration_refresh.as_ref()? {
            CalibrationRefresh::AwaitingDevice {
                started,
                wait_confirm_clear,
            } => {
                if started.elapsed() >= TIMEOUT {
                    self.calibration_refresh = None;
                    self.entries = None;
                    self.failed = true;
                    self.generation = self.generation.wrapping_add(1);
                    return Some(Err("等待设备确认校准超时, 请重新读取参数".into()));
                }
                let ready = if *wait_confirm_clear { confirmed } else { idle };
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
        if method == "sdo.read"
            && self.calibration_refresh.is_some()
            && self.calibration_reader.is_none()
        {
            let (tx, rx) = mpsc::channel();
            self.calibration_reader = Some(tx);
            return Ok(rx);
        }
        if self.running() || self.calibration_refresh.is_some() {
            return Err(SDO_BUSY.into());
        }
        let mut command = [0; 9];
        let mut single_slot = None;
        let mut table_write = None;
        if method == "sdo.read" {
            command[2] = INFO;
        } else {
            let entries = self.entries.as_ref().ok_or("请先读取设备参数表")?;
            command[7] = self.revision;
            command[8] = self.boot;
            match method {
                "sdo.write" => {
                    let (slot, entry) = entries
                        .iter()
                        .enumerate()
                        .find(|(_, e)| e["id"] == params["key"])
                        .ok_or("未知设备参数")?;
                    if params["singleReadback"] == true {
                        single_slot = Some((slot, entries.len()));
                    }
                    if entry["writable"] != true {
                        return Err("参数只读或由校准流程管理".into());
                    }
                    if entry["type"] == "curve" {
                        let sdo_id = entry["sdoId"]
                            .as_u64()
                            .and_then(|id| u32::try_from(id).ok())
                            .ok_or("设备参数编号无效")?;
                        let raw_points = params
                            .get("points")
                            .or_else(|| params.get("value"))
                            .and_then(Value::as_array)
                            .ok_or("曲线表参数须为数据点数组")?;
                        if raw_points.len() > 32 {
                            return Err("最多填写 32 组数据点".into());
                        }
                        let mut blob = Vec::with_capacity(4 + raw_points.len() * 8);
                        blob.extend_from_slice(&(raw_points.len() as u32).to_le_bytes());
                        for pt in raw_points {
                            let (x, y) = if let Some(arr) = pt.as_array() {
                                (arr.first().and_then(as_f64), arr.get(1).and_then(as_f64))
                            } else {
                                (
                                    pt.get("currentA").and_then(as_f64),
                                    pt.get("torqueNm")
                                        .or_else(|| pt.get("durationS"))
                                        .and_then(as_f64),
                                )
                            };
                            let (Some(x), Some(y)) = (x, y) else {
                                return Err("曲线表数据点无效".into());
                            };
                            let (xf, yf) = (x as f32, y as f32);
                            if !xf.is_finite() || !yf.is_finite() {
                                return Err("曲线表数据点必须为有限数值".into());
                            }
                            blob.extend_from_slice(&xf.to_le_bytes());
                            blob.extend_from_slice(&yf.to_le_bytes());
                        }
                        command[2] = TABLE;
                        command[3] = TABLE_STAGE;
                        command[4] = sdo_id;
                        table_write = Some((sdo_id, blob, 0usize));
                        single_slot = Some((slot, entries.len()));
                    } else {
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
                                || numeric(
                                    &entry[if temporary && separate {
                                        "activeValue"
                                    } else {
                                        "value"
                                    }],
                                )
                                .map(|v| v as f32)
                                    != Some(expected)
                            {
                                return Err("参数值已变化, 请核对后重新调整".into());
                            }
                        }
                        let value = as_f64(&params["value"])
                            .or_else(|| {
                                params["value"]
                                    .as_bool()
                                    .map(|flag| if flag { 1.0 } else { 0.0 })
                            })
                            .filter(|v| v.is_finite())
                            .ok_or("参数须为有效数值")?;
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
                        command[3] = entry["sdoId"]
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
                }
                "sdo.save" => command[2] = SAVE,
                "sdo.restore" => command[2] = DEFAULTS,
                _ => return Err("未知设备参数操作".into()),
            }
        }
        let rx = self.enqueue(command);
        if let Some(job) = self.job.as_mut() {
            job.table_write = table_write;
            if let Some((slot, count)) = single_slot {
                let target_id = if job.command[2] == TABLE {
                    job.command[4]
                } else {
                    job.command[3]
                };
                job.count = count;
                job.readback = Readback::Single {
                    slot,
                    sdo_id: target_id,
                };
            }
        }
        Ok(rx)
    }

    fn enqueue(&mut self, command: [u32; 9]) -> Receiver<Result<(), String>> {
        let (tx, rx) = mpsc::channel();
        self.start_job(command, Completion::Live(tx));
        rx
    }

    fn start_job(&mut self, command: [u32; 9], completed: Completion) {
        self.job = Some(Job {
            electrical_zero_rad: self.electrical_zero_rad,
            thermal_models: self.thermal_models.clone(),
            readback: Readback::Normal,
            expected: Vec::new(),
            command,
            sent: None,
            started: Instant::now(),
            count: 0,
            staged: Vec::new(),
            seen_ids: Default::default(),
            table_write: None,
            table_reads: Vec::new(),
            completed,
        });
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
        } else if self.job.is_none() && self.startup_sound_requested {
            self.startup_sound_requested = false;
            if self.boot != 0 {
                let mut cmd = [0; 9];
                cmd[2] = startup_sound::OP_STARTUP_SOUND;
                cmd[3] = startup_sound::SUBOP_INFO;
                cmd[8] = self.boot;
                self.start_job(
                    cmd,
                    Completion::StartupSound(startup_sound::Op::info(None, true)),
                );
            }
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
        let completed = match job.completed {
            Completion::Live(sender) => sender,
            Completion::History(read) => {
                read.complete(result);
                return;
            }
            Completion::StartupSound(op) => {
                let outcome = match result {
                    Ok(_) => {
                        let status = job.staged.pop().unwrap_or(Value::Null);
                        if !status.is_null() {
                            self.startup_sound = status.clone();
                            self.generation = self.generation.wrapping_add(1);
                        }
                        Ok(status)
                    }
                    Err(e) => Err(e),
                };
                op.complete(outcome);
                return;
            }
        };
        if job.command[2] == FRICTION {
            self.friction = match result {
                Ok(_) => {
                    let mut report = job.staged.last().cloned().unwrap_or_default();
                    if report["targetC"].is_number() {
                        report["temperatures"] = Value::Array(job.staged);
                    }
                    report
                }
                Err(error) => json!({"error":error}),
            };
            self.generation = self.generation.wrapping_add(1);
            return;
        }
        let preserve_on_reject = matches!(job.readback, Readback::Single { .. })
            && (matches!(job.command[2], WRITE | TUNE)
                || (job.command[2] == TABLE && job.command[3] != TABLE_READ))
            && matches!(&result, Err(e) if e == PARAMETER_REJECTED);
        self.failed = result.is_err() && !preserve_on_reject;
        if result.is_ok() {
            self.boot = job.command[8];
            self.revision = job.command[7];
            if let Readback::Single { slot, .. } = job.readback {
                if let (Some(entries), Some(item)) = (&mut self.entries, job.staged.pop())
                    && let Some(target) = entries.get_mut(slot)
                {
                    *target = item;
                }
            } else {
                self.electrical_zero_rad = job.electrical_zero_rad;
                self.thermal_models = job.thermal_models;
                if job.command[2] != SAVE {
                    self.entries = Some(job.staged);
                    if self.startup_sound.is_null() && job.readback == Readback::Normal {
                        self.startup_sound_requested = true;
                    }
                } else if let Some(entries) = &mut self.entries {
                    mark_saved(entries);
                }
            }
        } else if !preserve_on_reject {
            self.entries = None;
        }
        self.generation = self.generation.wrapping_add(1);
        let _ = completed.send(result.map(|_| ()));
    }
}

fn read_friction_table(reply: &[u8]) -> Result<Vec<Value>, String> {
    let tag = word(reply, 9);
    let mut models = Vec::new();
    if tag & !7 != 0x3154_4600 {
        return Ok(models);
    }
    for slot in 0..3 {
        if tag & (1 << slot) == 0 {
            continue;
        }
        let p: [f32; 8] = std::array::from_fn(|i| f32::from_bits(word(reply, 10 + slot * 8 + i)));
        let target = 30 + 20 * slot;
        let stribeck_ok =
            (p[3] == 0. && p[4] == 0. && p[5] == 0.) || (p[3] >= p[1] && p[4] >= p[1] && p[5] > 0.);
        let dynamic_ok =
            (p[6] == 0. && p[7] == 0.) || (p[6] > 0. && p[6] <= 1e6 && p[7] <= 0.05 * p[6]);
        if p.iter().any(|v| !v.is_finite() || *v < 0.)
            || !stribeck_ok
            || !dynamic_ok
            || (p[0] - target as f32).abs() > 10.
        {
            return Err("设备温点模型无效".into());
        }
        models.push(json!({
            "targetC":target, "meanC":p[0], "coulomb":p[1], "viscous":p[2],
            "positive":p[3], "negative":p[4], "width":p[5], "bias":0.,
            "modelBound":5., "lugre":{"sigma0":p[6],"sigma1":p[7]}, "samples":[]
        }));
    }
    Ok(models)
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
        let meta = word(reply, 49);
        let thermal = meta >> 24 == 0x54;
        let mask = (meta >> 20) & 15;
        let slot = (meta >> 16) & 15;
        let target = 30 + 20 * slot;
        let mean = f64::from(meta & 0xffff) / 100.;
        let all = thermal && mask == 7;
        if thermal
            && (slot >= 3
                || (mask != 1 << slot && !all)
                || (all && slot != self.command[3] / 3)
                || (mean - target as f64).abs() > 10.0)
        {
            return Err("摩擦辨识温点信息无效".into());
        }
        let page = if all {
            self.command[3] % 3
        } else {
            self.command[3]
        };
        if index != page * 12 {
            return Err("摩擦辨识数据顺序错误".into());
        }
        let tag = word(reply, 40);
        if tag & 0x00ff_ffff != 0x0047_554c {
            return Err("摩擦辨识数据格式不兼容".into());
        }
        let count = tag >> 24;
        if !(12..=36).contains(&count) || !count.is_multiple_of(4) || index >= count {
            return Err("摩擦辨识点数无效".into());
        }
        if index == 0 {
            let positive = sample(11)?;
            let negative = sample(12)?;
            let width = sample(13)?;
            if width < 0. || (width == 0. && (positive != 0. || negative != 0.)) {
                return Err("摩擦辨识特征速度无效".into());
            }
            let (k, d, rms) = (sample(41)?, sample(42)?, sample(43)?);
            if k < 0. || d < 0. || rms < 0. || (k == 0. && d != 0.) {
                return Err("LuGre 动态参数无效".into());
            }
            let mut fit = json!({
                "start":start, "coulomb":sample(8)?, "viscous":sample(9)?, "bias":sample(10)?,
                "positive":positive, "negative":negative, "width":width,
                "residual":sample(14)?, "samples":[],
                "sampleCount":count,
                "lugre":{"sigma0":k, "sigma1":d, "residual":rms}
            });
            if thermal {
                if count != 36
                    || self.staged.first().is_some_and(|prior| {
                        prior["start"] != start || prior["temperatureMask"] != mask
                    })
                {
                    return Err("温点辨识数据已变化".into());
                }
                fit["temperatureMask"] = json!(mask);
                fit["targetC"] = json!(target);
                fit["meanC"] = json!(mean);
            }
            self.staged.push(fit);
        }
        let model = self.staged.last_mut().ok_or("缺少摩擦辨识数据")?;
        if model["start"] != start
            || model["sampleCount"] != count
            || model["targetC"].is_number() != thermal
            || (thermal
                && (model["targetC"] != target
                    || model["temperatureMask"] != mask
                    || model["meanC"] != mean))
        {
            return Err("摩擦辨识结果已改变".into());
        }
        let points = model["samples"]
            .as_array_mut()
            .ok_or("摩擦辨识数据格式无效")?;
        for i in 0..12.min((count - index) as usize) {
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
            return Err("设备参数操作超时, 请重新读取".into());
        }
        if let Some((at, crc)) = self.sent {
            let mut reply = [0; 256];
            read(base + 80, &mut reply)?;
            if word(&reply, 0) != self.command[0]
                || word(&reply, 44) != owner
                || word(&reply, 45) != crc
                || word(&reply, 63) != crc32_ieee(&reply[..252])
            {
                let slow_write =
                    self.command[2] == SAVE || startup_sound::Op::is_flash_write(&self.command);
                if at.elapsed() > Duration::from_secs(if slow_write { 10 } else { 2 }) {
                    return Err("未收到有效参数应答, 请重新读取".into());
                }
                return Ok(false);
            }
            if word(&reply, 2) != self.command[8] {
                return Err("设备已重启, 请重新读取".into());
            }
            if let Completion::History(history) = &mut self.completed {
                if history.receive(&mut self.command, &reply)? {
                    return Ok(true);
                }
                return self.send(base, owner, sequence, write);
            }
            if let Completion::StartupSound(op) = &mut self.completed {
                if let Some(status) = op.receive(&mut self.command, &reply)? {
                    self.staged.push(status);
                    return Ok(true);
                }
                return self.send(base, owner, sequence, write);
            }
            match word(&reply, 1) {
                1 => {}
                2 => return Err("设备不支持此参数操作".into()),
                3 => return Err(PARAMETER_REJECTED.into()),
                4 if self.readback.installing() => {
                    std::thread::sleep(Duration::from_millis(80));
                    return self.send(base, owner, sequence, write);
                }
                4 => return Err("设备正忙或需要先停机".into()),
                5 => return Err("设备参数版本已改变, 请重新读取".into()),
                6 => return Err("设备保存参数失败".into()),
                7 => return Err("设备参数或存储区只读".into()),
                _ => return Err("设备会话无效, 请重新连接".into()),
            }
            let count = word(&reply, 5) as usize;
            let rev = word(&reply, 3);
            if count > MAX_ENTRIES {
                return Err("设备参数数量超出协议范围".into());
            }
            self.check_storage(&reply, count, rev)?;
            if self.command[2] == INFO {
                self.thermal_models = read_friction_table(&reply)?;
                let angle = f32::from_bits(word(&reply, 8));
                self.electrical_zero_rad =
                    (word(&reply, 7) == 0x314c_4541 && angle.is_finite()).then_some(angle);
            }
            if self.readback == Readback::Header {
                self.command[7] = rev;
                return Ok(true);
            }
            if self.command[2] == SAVE && self.readback == Readback::Normal {
                return Ok(true);
            }
            if self.command[2] == TABLE && self.command[3] == TABLE_STAGE {
                if let Some((sdo_id, blob, offset)) = self.table_write.as_mut() {
                    let chunk = (blob.len() - *offset).min(TABLE_CHUNK_MAX);
                    *offset += chunk;
                    if *offset < blob.len() {
                        self.command[2] = TABLE;
                        self.command[3] = TABLE_STAGE;
                        self.command[4] = *sdo_id;
                    } else {
                        self.command[2] = TABLE;
                        self.command[3] = TABLE_COMMIT;
                        self.command[4] = *sdo_id;
                        self.command[5] = blob.len() as u32;
                        self.command[6] = crc32_ieee(blob);
                    }
                    self.command[7] = rev;
                    return self.send(base, owner, sequence, write);
                }
                return Err("曲线表暂存状态无效".into());
            }
            if self.command[2] == TABLE && self.command[3] == TABLE_COMMIT {
                self.table_write = None;
            }
            if self.command[2] == TABLE && self.command[3] == TABLE_READ {
                if self.command[7] != rev || self.count != count {
                    return Err(TABLE_CHANGED.into());
                }
                let Some((staged_slot, sdo_id, page, collected)) = self.table_reads.last_mut()
                else {
                    return Err("曲线表读取状态无效".into());
                };
                if word(&reply, 7) != *sdo_id || word(&reply, 8) != *page {
                    return Err("曲线表分页应答不匹配".into());
                }
                let total = word(&reply, 9);
                let first = word(&reply, 10);
                let chunk = word(&reply, 11);
                if total > 32 || first != *page * 16 || chunk > 16 || first + chunk > total {
                    return Err("曲线表分页范围无效".into());
                }
                for i in 0..chunk as usize {
                    let x = f32::from_bits(word(&reply, 12 + 2 * i));
                    let y = f32::from_bits(word(&reply, 13 + 2 * i));
                    if !x.is_finite() || !y.is_finite() {
                        return Err("曲线表包含无效数值".into());
                    }
                    collected.push(json!([f64::from(x), f64::from(y)]));
                }
                if first + chunk < total && *page == 0 {
                    *page = 1;
                    self.command[2] = TABLE;
                    self.command[3] = TABLE_READ;
                    self.command[4] = *sdo_id;
                    self.command[5] = 1;
                    self.command[6] = 0;
                    self.command[7] = rev;
                    return self.send(base, owner, sequence, write);
                }
                let slot_idx = *staged_slot;
                let pts = std::mem::take(collected);
                self.table_reads.pop();
                if let Some(target) = self.staged.get_mut(slot_idx) {
                    target["points"] = Value::Array(pts);
                }
                if let Some((_, next_id, next_page, _)) = self.table_reads.last() {
                    self.command[2] = TABLE;
                    self.command[3] = TABLE_READ;
                    self.command[4] = *next_id;
                    self.command[5] = *next_page;
                    self.command[6] = 0;
                    self.command[7] = rev;
                    return self.send(base, owner, sequence, write);
                }
                return Ok(true);
            }
            if self.command[2] == FRICTION {
                self.friction_page(&reply)?;
                self.command[3] += 1;
                let points = if self.staged[0]["temperatureMask"] == 7 {
                    3
                } else {
                    1
                };
                if self.command[3] * 12
                    >= points * self.staged[0]["sampleCount"].as_u64().unwrap() as u32
                {
                    return Ok(true);
                }
            } else if self.command[2] == DESCRIBE {
                if self.command[7] != rev || self.count != count {
                    return Err(TABLE_CHANGED.into());
                }
                let id = word(&reply, 7);
                if let Readback::Single { sdo_id, .. } = self.readback
                    && id != sdo_id
                {
                    return Err(TABLE_CHANGED.into());
                }
                let item = description(&reply)?;
                self.check_value(&reply, &item)?;
                if !self.seen_ids.insert(id) {
                    return Err("设备参数编号重复".into());
                }
                self.staged.push(item);
                if matches!(self.readback, Readback::Single { .. }) {
                    if let Some(last) = self.staged.last()
                        && last["type"] == "curve"
                        && last["value"].as_f64().unwrap_or(0.0) > 0.0
                    {
                        self.table_reads.push((0, id, 0, Vec::new()));
                        self.command[2] = TABLE;
                        self.command[3] = TABLE_READ;
                        self.command[4] = id;
                        self.command[5] = 0;
                        self.command[6] = 0;
                        self.command[7] = rev;
                        return self.send(base, owner, sequence, write);
                    }
                    return Ok(true);
                }
            }
            if self.command[2] != FRICTION {
                let slot = if let Readback::Single { slot, .. } = self.readback {
                    if self.count != count || slot >= count {
                        return Err(TABLE_CHANGED.into());
                    }
                    slot
                } else {
                    self.staged.len()
                };
                self.count = count;
                self.command[7] = rev;
                if slot == count {
                    for (idx, item) in self.staged.iter().enumerate() {
                        if item["type"] == "curve"
                            && item["value"].as_f64().unwrap_or(0.0) > 0.0
                            && let Some(id) =
                                item["sdoId"].as_u64().and_then(|v| u32::try_from(v).ok())
                        {
                            self.table_reads.push((idx, id, 0, Vec::new()));
                        }
                    }
                    if let Some((_, next_id, next_page, _)) = self.table_reads.last() {
                        self.command[2] = TABLE;
                        self.command[3] = TABLE_READ;
                        self.command[4] = *next_id;
                        self.command[5] = *next_page;
                        self.command[6] = 0;
                        return self.send(base, owner, sequence, write);
                    }
                    return Ok(true);
                }
                self.command[2] = DESCRIBE;
                self.command[3] = slot as u32;
                self.command[4] = DESCRIBE_LIVE;
                self.command[5..7].fill(0);
            }
        } else {
            let header = read_header(base, read)?;
            let boot = word(&header, 2);
            if (self.readback.installing() || !matches!(self.command[2], INFO | FRICTION))
                && boot != self.command[8]
            {
                return Err("设备已重启, 请重新读取".into());
            }
            self.command[8] = boot;
            if sequence.wrapping_add(1) | 0x8000_0000 == word(&header, 4) {
                *sequence = sequence.wrapping_add(1);
            }
        }
        self.send(base, owner, sequence, write)
    }

    fn send(
        &mut self,
        base: u32,
        owner: u32,
        sequence: &mut u32,
        write: impl Fn(u32, &[u8]) -> Result<(), String>,
    ) -> Result<bool, String> {
        if let Completion::StartupSound(op) = &self.completed {
            op.prepare_send(&mut self.command, base, &write)?;
        }
        if self.command[2] == TABLE
            && self.command[3] == TABLE_STAGE
            && let Some((sdo_id, blob, offset)) = &self.table_write
        {
            let end = (*offset + TABLE_CHUNK_MAX).min(blob.len());
            let chunk = &blob[*offset..end];
            let mut padded = chunk.to_vec();
            while !padded.len().is_multiple_of(4) {
                padded.push(0);
            }
            write(base + TABLE_RESERVED_OFFSET, &padded)?;
            self.command[4] = *sdo_id;
            self.command[5] = (*offset as u32) | ((chunk.len() as u32) << 16);
            self.command[6] = crc32_ieee(chunk);
        }
        *sequence = sequence.wrapping_add(1) | 0x8000_0000;
        self.command[0] = *sequence;
        self.command[1] = owner;
        let mut pkt = [0; 64];
        for (chunk, v) in pkt.as_chunks_mut::<4>().0.iter_mut().zip(self.command) {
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

fn parameter_log(entry: &Value, params: &Value) -> String {
    let group = entry["group"].as_str().unwrap_or("").trim();
    let label = ["label", "name", "index"]
        .into_iter()
        .filter_map(|key| entry[key].as_str().map(str::trim))
        .find(|name| !name.is_empty())
        .unwrap_or("参数");
    let name = if group.is_empty() || label.starts_with(group) {
        label.to_owned()
    } else if label.starts_with(|c: char| c.is_ascii_alphanumeric()) {
        format!("{group} {label}")
    } else {
        format!("{group}{label}")
    };
    if entry["type"] == "curve" {
        let count = params
            .get("points")
            .or_else(|| params.get("value"))
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        return format!("写入 SDO 配置 {name} = {count} 组数据点");
    }
    let raw = &params["value"];
    let number = raw
        .as_bool()
        .map(|v| u8::from(v).to_string())
        .or_else(|| as_f64(raw).map(|n| n.to_string()))
        .unwrap_or_else(|| raw.to_string());
    let value = entry["options"][number.as_str()]
        .as_str()
        .unwrap_or(&number);
    let unit = entry["unit"].as_str().unwrap_or("").trim();
    let space = if unit.is_empty() { "" } else { " " };
    let action = if params["temporary"] == true {
        "临时调节"
    } else {
        "写入 SDO 配置"
    };
    format!("{action} {name} = {value}{space}{unit}")
}

pub(super) fn guarded_write(params: &Value) -> bool {
    [
        "expectedSessionId",
        "expectedSdoVersion",
        "expectedEnabled",
        "requireDisabled",
        "expectedMode",
        "expectedValue",
        "temporary",
    ]
    .iter()
    .any(|key| params.get(*key).is_some())
}

fn check_write_context(state: &RtlinkDaemonState, params: &Value) -> Result<(), String> {
    if let Some(token) = params.get("expectedSdoVersion") {
        let current_version = if let Some(fsa) = &state.fsa_active {
            json!([0, fsa.sdo.generation])
        } else if let Some(co) = &state.canopen_active {
            json!([0, co.sdo.generation])
        } else if let Some(tchl) = &state.tchl_active {
            json!([0, tchl.sdo.generation])
        } else if let Some(huayan) = &state.huayan_active {
            json!([0, huayan.sdo.generation])
        } else if let Some(yita) = &state.yita_active {
            json!([0, yita.sdo.generation])
        } else {
            json!([state.sdo.boot, state.sdo.revision])
        };
        if *token != current_version
            || params["expectedEnabled"].as_bool() != Some(state.is_drive_enabled())
            || state.feedback_calibrating()
            || state.running_calibration().is_some()
            || state.jog_deadline.is_some()
        {
            return Err("设备状态或 SDO 版本已变化, 请重新核对".into());
        }
    }
    if let Some(expected) = params.get("expectedEnabled")
        && expected.as_bool() != Some(state.is_drive_enabled())
    {
        return Err("使能状态已变化, 请重新核对".into());
    }
    if let Some(required) = params.get("requireDisabled") {
        let required = required.as_bool().ok_or("失能条件无效")?;
        if required
            && (state.disable_available()
                || state.jog_deadline.is_some()
                || state.rxpdo_values.get("controlword").and_then(as_f64) == Some(15.))
        {
            return Err("请先失能".into());
        }
    }
    if let Some(id) = params.get("expectedSessionId") {
        let id = id.as_i64().ok_or("设备会话编号无效")?;
        if state.device_session.as_ref().map(|s| s.id) != Some(id) {
            return Err("设备会话已切换, 请重新调整".into());
        }
    }
    if let Some(mode) = params.get("expectedMode") {
        let mode = mode.as_i64().ok_or("控制模式无效")?;
        if state.motion_mode() != mode {
            return Err("控制模式已切换, 请重新调整".into());
        }
    }
    Ok(())
}

pub(super) fn dispatch(shared: &StateMutex, method: &str, params: &Value) -> Result<Value, String> {
    let mut session = None;
    let mut run = || -> Result<Value, String> {
        if method.starts_with("band.") {
            return super::actions::band::dispatch(shared, method, params);
        }
        if let Some(res) = super::actions::sound::dispatch_shared(shared, method, params) {
            return res;
        }
        if method == "update.transfer" {
            return programming::flash_shared(shared, params, &|_| {});
        }
        if method == "device.erase_backup" {
            return programming::erase_backup_shared(shared, params, &|_| {});
        }
        let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
        if method == "sdo.history" {
            if state.tchl_active.is_some()
                || state.huayan_active.is_some()
                || state.yita_active.is_some()
                || state.fsa_active.is_some()
                || state.canopen_active.is_some()
            {
                return Err("当前外部总线设备暂不支持参数历史备份".into());
            }
            let wait_deadline = Instant::now() + Duration::from_millis(250);
            while (state.sdo.running() || state.sdo.calibration_refresh.is_some())
                && Instant::now() < wait_deadline
            {
                drop(state);
                thread::sleep(Duration::from_millis(2));
                state = shared.lock().map_err(|_| "服务状态不可用")?;
            }
            let (rx, device, boot) = history::begin(&mut state, params)?;
            drop(state);
            let snapshot = rx
                .recv_timeout(TIMEOUT + Duration::from_secs(1))
                .map_err(|_| "读取备份超时或连接已断开")??;
            let state = shared.lock().map_err(|_| "服务状态不可用")?;
            if !state.connected
                || state.device_session.as_ref().map(|s| s.id) != Some(device)
                || state.sdo.boot != boot
            {
                return Err("设备已切换, 请重新读取备份".into());
            }
            let entries = state.sdo.entries.clone().unwrap_or_default();
            let diagnostics = state.profile.diagnostics.clone();
            drop(state);
            return snapshot.view(&entries, &diagnostics);
        }
        if method == "device.load_description" {
            let params_snapshot = params.clone();
            drop(state);
            let (prof, path_opt, background) =
                super::actions::parse_profile_description(&params_snapshot)?;
            let skip_preload = background
                && shared
                    .lock()
                    .map(|g| g.should_skip_background_profile(&prof, path_opt.as_deref()))
                    .unwrap_or(false);
            let preloaded_elf = if skip_preload {
                None
            } else {
                preload_profile_elf(&prof, path_opt.as_deref())
            };
            let scope_profile = params_snapshot.get("scopeProfile").cloned();
            let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
            let result = super::actions::finish_load_description(
                &mut state,
                prof,
                path_opt,
                background,
                preloaded_elf,
                scope_profile,
            );
            return Ok(result);
        }
        if method == "device.configure"
            && params["realtimeMode"].as_str().is_some_and(|s| {
                realtime::RealtimeMode::parse(s) == realtime::RealtimeMode::Extreme
            })
            && !realtime::is_process_elevated()
            && !cfg!(test)
            && state.transport != "virtual"
            && state.command_shm_path.is_some()
            && std::env::var_os("RTLINK_VIRTUAL").is_none()
            && std::env::var_os("RTLINK_NO_ELEVATE").is_none()
        {
            super::actions::check_assistant_context(&state, method, params)?;
            if state.fault_reset.is_some() {
                return Err("正在清除故障, 请等待设备确认".into());
            }
            if state.connected
                && (state.disable_available()
                    || state.jog_deadline.is_some()
                    || state.feedback_calibrating())
            {
                return Err(
                    "切换顶级模式需请求管理员/sudo 权限并重启通信服务, 请先失能电机".into(),
                );
            }
            let exe = std::env::current_exe().map_err(|e| format!("无法获取当前程序路径: {e}"))?;
            execute_state_action(&mut state, method, params)?;
            if state.connected {
                state.end_link();
                state.mbox_release_requested = true;
                let mut live = state.live_jlink.take();
                state.release_jlink(&mut live);
                let mut live_ecat = state.live_ethercat.take();
                state.close_ethercat_session(&mut live_ecat);
            }
            if state.ensemble.is_connected() {
                state.band.stop();
                state.ensemble.disconnect();
            }
            state.finish_records();
            state.prefs_dirty = true;
            state.flush_prefs();
            let profile_path = state.profile_path.clone();
            let scope_shm = state.scope_shm_path.clone();
            let prefs_path = state.prefs_path.clone();
            let Some(cmd_shm_path) = state.command_shm_path.clone() else {
                return Err("缺少共享内存服务文件路径".into());
            };
            drop(state);

            let outcome = realtime::spawn_elevated_daemon(
                &exe,
                profile_path.as_deref(),
                scope_shm.as_deref(),
                prefs_path.as_deref(),
                &cmd_shm_path,
            );
            let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
            match outcome {
                realtime::ElevationOutcome::AlreadyElevated
                | realtime::ElevationOutcome::Spawned => {
                    state.push_log(
                        "info",
                        LogSource::Rtlink,
                        "已获管理员/root 授权, 正在接管顶级模式通信服务...",
                    );
                }
                realtime::ElevationOutcome::Cancelled => {
                    state.realtime_mode = realtime::RealtimeMode::HighPerformance;
                    state.prefs.global.realtime_mode =
                        Some(realtime::RealtimeMode::HighPerformance.as_str().to_owned());
                    state.prefs_dirty = true;
                    state.flush_prefs();
                    state.push_log(
                        "warn",
                        LogSource::Rtlink,
                        "已取消管理员/sudo 授权, 自动回退至性能模式",
                    );
                }
                realtime::ElevationOutcome::Failed(reason) => {
                    state.realtime_mode = realtime::RealtimeMode::HighPerformance;
                    state.prefs.global.realtime_mode =
                        Some(realtime::RealtimeMode::HighPerformance.as_str().to_owned());
                    state.prefs_dirty = true;
                    state.flush_prefs();
                    state.push_log(
                        "warn",
                        LogSource::Rtlink,
                        format!("管理员/sudo 提权未成功 ({reason}), 已回退至性能模式"),
                    );
                }
            }
            state.revision += 1;
            return Ok(state.build_full_state());
        }
        if method == "device.configure"
            && let Some(elf) = params["elfPath"].as_str().filter(|s| !s.trim().is_empty())
        {
            let elf_path = PathBuf::from(elf);
            drop(state);
            let preloaded = elf_path
                .is_file()
                .then(|| preload_elf_symbols(&elf_path))
                .flatten();
            let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
            super::actions::check_assistant_context(&state, method, params)?;
            if state.fault_reset.is_some() {
                return Err("正在清除故障, 请等待设备确认".into());
            }
            state.elf_path = elf_path.display().to_string();
            if let Some(loaded) = preloaded {
                state.apply_preloaded_elf_symbols(loaded);
            }
            let mut sanitized = params.clone();
            if let Some(obj) = sanitized.as_object_mut() {
                obj.remove("elfPath");
            }
            return execute_state_action(&mut state, method, &sanitized);
        }
        if method == "device.optimize_host" {
            super::actions::check_assistant_context(&state, method, params)?;
            let (target, nic, nic_label) =
                super::actions::prepare_host_optimize(&mut state, params)?;
            let elevated = realtime::is_process_elevated();
            drop(state);
            let outcome = crate::transport::host_tuning::optimize_host_realtime(
                target,
                &nic,
                nic_label.as_deref(),
                elevated,
            )?;
            let refreshed = matches!(
                outcome,
                crate::transport::host_tuning::HostOptimizeOutcome::Applied {
                    restarted_nic: true,
                    ..
                }
            )
            .then(HardwareOptions::network_list);
            let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
            return Ok(super::actions::apply_host_optimize_outcome(
                &mut state, outcome, refreshed,
            ));
        }
        if method == "device.discover" {
            let kind = params["kind"].as_str().unwrap_or("probes").to_owned();
            if kind == "ota_versions" {
                drop(state);
                let cat = crate::transport::ethernet::ota::fetch_cloud_version_catalog()?;
                let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
                let count = state.apply_ota_version_catalog(cat);
                state.revision += 1;
                return Ok(json!({
                    "kind": kind,
                    "count": count,
                    "state": state.build_full_state()
                }));
            }
            if kind == "ethernet_devices" {
                let host_hint = state.ethernet_host.clone();
                let filter = crate::transport::ethernet::EthernetProtocol::try_parse(
                    &state.ethernet_protocol,
                )
                .filter(|p| p.is_fsa());
                drop(state);
                let hint = (!host_hint.trim().is_empty()).then_some(host_hint.as_str());
                let list = crate::transport::ethernet::discover_fsa_devices(
                    hint,
                    filter,
                    Duration::from_millis(320),
                );
                let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
                let count = state.apply_discovered_fsa_devices(list, false);
                state.revision += 1;
                return Ok(json!({
                    "kind": kind,
                    "count": count,
                    "state": state.build_full_state()
                }));
            }
            if matches!(kind.as_str(), "auto" | "auto_poll") {
                let poll_only = kind == "auto_poll";
                if state.connected {
                    return Ok(json!({
                        "kind": kind,
                        "changed": false,
                        "count": 0,
                        "state": Value::Null
                    }));
                }
                let target_opt = params["target"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned);
                let scope = target_opt
                    .as_deref()
                    .unwrap_or(state.transport.as_str())
                    .to_owned();
                let want_probes = matches!(scope.as_str(), "debugger" | "probes" | "startup");
                let eff_transport = if scope == "startup" {
                    state.transport.clone()
                } else {
                    scope
                };
                let eth_proto = state.ethernet_protocol.clone();
                let eth_host = state.ethernet_host.clone();
                let eth_devs_empty = state.ethernet_devices.is_empty();
                let active_canfd = state.has_active_canfd_session();
                drop(state);

                let probes = want_probes.then(list_debugger_probes);
                let adapters = (eff_transport == "ethernet").then(HardwareOptions::network_list);
                let serials = (eff_transport == "serial").then(crate::serial::list_ports);
                let canfds = (eff_transport == "can").then(|| {
                    if active_canfd {
                        crate::canfd::cached_or_active_adapters()
                    } else {
                        crate::canfd::list_adapters()
                    }
                });
                let fsa_devices = (eff_transport == "ethernet"
                    && eth_proto != "ethercat"
                    && (!poll_only || eth_devs_empty))
                    .then(|| {
                        let filter =
                            crate::transport::ethernet::EthernetProtocol::try_parse(&eth_proto)
                                .filter(|p| p.is_fsa());
                        let hint = (!eth_host.trim().is_empty()).then_some(eth_host.as_str());
                        crate::transport::ethernet::discover_fsa_devices(
                            hint,
                            filter,
                            Duration::from_millis(320),
                        )
                    });

                let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
                return super::actions::apply_auto_discovered_hardware(
                    &mut state,
                    poll_only,
                    target_opt.as_deref(),
                    probes,
                    adapters,
                    serials,
                    canfds,
                    fsa_devices,
                );
            }
            if matches!(
                kind.as_str(),
                "probes" | "adapters" | "serial" | "can" | "all"
            ) {
                let active_canfd = state.has_active_canfd_session();
                drop(state);
                let probes = matches!(kind.as_str(), "probes" | "all").then(list_debugger_probes);
                let adapters =
                    matches!(kind.as_str(), "adapters" | "all").then(HardwareOptions::network_list);
                let serials =
                    matches!(kind.as_str(), "serial" | "all").then(crate::serial::list_ports);
                let canfds = if matches!(kind.as_str(), "can" | "all") {
                    Some(if active_canfd {
                        crate::canfd::cached_or_active_adapters()
                    } else {
                        crate::canfd::list_adapters()
                    })
                } else {
                    None
                };
                let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
                return super::actions::apply_discovered_hardware(
                    &mut state, &kind, probes, adapters, serials, canfds,
                );
            }
        }
        if method == "acoustic.start" {
            super::actions::check_assistant_context(&state, method, params)?;
            if state.external_device.is_some() {
                return Err("当前设备不支持声学辨识".into());
            }
            if state.jog_deadline.is_some() {
                return Err("限时试转尚未结束, 请先失能".into());
            }
            if state.fault_reset.is_some() {
                return Err("正在清除故障, 请等待设备确认".into());
            }
            let (dev_id, need_devices, simulated, motor_key, motor_label, auto_disable) =
                state.prepare_acoustic_start(params)?;
            drop(state);
            let devices = need_devices.then(crate::daemon::mic_capture::list_input_devices);
            let mic = if simulated {
                None
            } else {
                Some(crate::daemon::mic_capture::MicCapture::start_acoustic_monitor(&dev_id)?)
            };
            let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
            if let Some(devs) = devices {
                state.audio.set_live_devices(devs);
            }
            if !state.connected {
                drop(mic);
                return Err("设备已断开连接".into());
            }
            state.begin_acoustic_run(mic, simulated, motor_key, motor_label, auto_disable)?;
            state.revision += 1;
            return Ok(state.build_full_state());
        }
        if matches!(
            method,
            "sound.startup_info"
                | "sound.startup_save"
                | "sound.startup_toggle"
                | "sound.startup_clear"
                | "sound.startup_preview"
        ) {
            let wait_deadline = Instant::now() + Duration::from_millis(250);
            while state.connected
                && state.sdo.background_probe_active()
                && Instant::now() < wait_deadline
            {
                drop(state);
                thread::sleep(Duration::from_millis(2));
                state = shared.lock().map_err(|_| "服务状态不可用")?;
            }
            session = state.device_session.as_ref().map(|s| s.id);
            let (rx, device, log_msg) = startup_sound::begin(&mut state, method, params)?;
            session = Some(device);
            drop(state);
            let _status = rx
                .recv_timeout(TIMEOUT + Duration::from_secs(1))
                .map_err(|_| "上电音效操作超时或连接已断开")??;
            let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
            if !state.connected || state.device_session.as_ref().map(|s| s.id) != Some(device) {
                return Err("设备已切换, 请重新连接".into());
            }
            if let Some(msg) = log_msg {
                state.push_log("info", LogSource::Sound, msg);
            }
            state.revision += 1;
            return Ok(state.build_full_state());
        }
        if method == "sdo.read" && params["cached"] == true {
            return Ok(json!({
                "profile": state.profile.name,
                "sdo": state.sdo_values
            }));
        }
        if method == "sdo.save" && !state.device_capabilities().can_sdo_save {
            return Err("当前设备不支持参数掉电保存".into());
        }
        if method == "sdo.restore" && !state.device_capabilities().can_sdo_restore {
            return Err("当前设备不支持恢复出厂默认值".into());
        }
        if method.starts_with("sdo.") && state.connected && state.external_device.is_some() {
            let silent = params["silent"] == true;
            let message = {
                let dev = state.external_device.as_mut().unwrap();
                match method {
                    "sdo.read" => dev.refresh_sdo()?,
                    "sdo.write" => {
                        let key = params["key"].as_str().ok_or("缺少参数 key")?;
                        dev.write_sdo(key, &params["value"])?
                    }
                    "sdo.save" => dev.save_sdo()?,
                    "sdo.restore" => dev.restore_sdo()?,
                    _ => return Err("未知设备参数操作".into()),
                }
            };
            let (tx, rx) = {
                let Some(dev) = state.external_device.as_ref() else {
                    return Err("外部设备未连接".into());
                };
                (dev.txpdo_values(), dev.rxpdo_actual_values())
            };
            state.txpdo_values.replace_map(tx);
            state.rxpdo_actual_values.replace_map(rx);
            if !silent && !message.is_empty() {
                state.push_log("info", LogSource::from_action(method), message);
            }
            state.revision += 1;
            let res = state.build_full_state();
            if !silent {
                state.record_parameters(method, &res);
            }
            return Ok(res);
        }
        if method.starts_with("sdo.") && state.connected && state.tchl_active.is_some() {
            if state.fault_reset.is_some() && method != "sdo.read" {
                return Err("正在清除故障, 请等待设备确认".into());
            }
            check_write_context(&state, params)?;
            let silent = params["silent"] == true;
            if method == "sdo.write"
                && let Some(key @ ("tchl.4003" | "tchl.4004")) = params["key"].as_str()
            {
                let value = as_f64(&params["value"])
                    .filter(|v| v.is_finite())
                    .ok_or("参数须为有效数值")?;
                let (pdo_key, max_val) = if key == "tchl.4003" {
                    ("pd_kp", 1000.0)
                } else {
                    ("pd_kd", 100.0)
                };
                if !(0.0..=max_val).contains(&value) {
                    return Err(format!("参数超出范围 [0, {max_val}]"));
                }
                state
                    .rxpdo_values
                    .insert(pdo_key.into(), json!(value as f32));
                let kp = state
                    .rxpdo_values
                    .get("pd_kp")
                    .and_then(as_f64)
                    .unwrap_or(50.0);
                let kd = state
                    .rxpdo_values
                    .get("pd_kd")
                    .and_then(as_f64)
                    .unwrap_or(1.0);
                if let Some(tchl) = state.tchl_active.as_mut() {
                    tchl.sdo.sync_mit_gains(kp, kd);
                }
                if !silent {
                    state.push_log(
                        "info",
                        LogSource::Sdo,
                        format!("更新 TCHL MIT 增益 {pdo_key} = {}", value as f32),
                    );
                }
                state.revision += 1;
                let res = state.build_full_state();
                if !silent {
                    state.record_parameters(method, &res);
                }
                return Ok(res);
            }
            session = state.device_session.as_ref().map(|s| s.id);
            let disabled_needed = state.disable_available();
            let description = if method == "sdo.write" && !silent {
                state
                    .tchl_active
                    .as_ref()
                    .and_then(|tchl| tchl.sdo.entries.iter().find(|e| e["id"] == params["key"]))
                    .map(|entry| parameter_log(entry, params))
            } else {
                None
            };
            let rx = {
                let tchl = state.tchl_active.as_mut().unwrap();
                match method {
                    "sdo.read" => tchl.sdo.enqueue_refresh(),
                    "sdo.write" => {
                        let key = params["key"].as_str().ok_or("缺少参数 key")?;
                        let value = as_f64(&params["value"])
                            .or_else(|| {
                                params["value"]
                                    .as_bool()
                                    .map(|flag| f64::from(u8::from(flag)))
                            })
                            .ok_or("参数须为有效数值")?;
                        let (rx, _) = tchl.sdo.enqueue_write(key, value, disabled_needed)?;
                        rx
                    }
                    "sdo.save" => tchl.sdo.enqueue_save_eeprom(disabled_needed)?,
                    "sdo.restore" => tchl.sdo.enqueue_restore_defaults(disabled_needed)?,
                    _ => return Err("未知 CoE SDO 操作".into()),
                }
            };
            drop(state);
            rx.recv_timeout(TIMEOUT + Duration::from_secs(1))
                .map_err(|_| "通信已中断或 CoE SDO 操作超时")??;
            let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
            if !state.connected
                || state.tchl_active.is_none()
                || session != state.device_session.as_ref().map(|s| s.id)
            {
                return Err("设备已切换, 请重新读取".into());
            }
            if let Some(description) = description {
                state.push_log("info", LogSource::Sdo, description);
            }
            state.revision += 1;
            let res = state.build_full_state();
            if !silent {
                state.record_parameters(method, &res);
            }
            return Ok(res);
        }
        if method.starts_with("sdo.") && state.connected && state.huayan_active.is_some() {
            if state.fault_reset.is_some() && method != "sdo.read" {
                return Err("正在清除故障, 请等待设备确认".into());
            }
            check_write_context(&state, params)?;
            let silent = params["silent"] == true;
            if method == "sdo.write"
                && let Some(key) = params["key"].as_str()
                && ethercat_huayan::catalog::is_virtual_scaling_key(key)
            {
                let value = as_f64(&params["value"])
                    .filter(|v| v.is_finite())
                    .ok_or("参数须为有效数值")?;
                state.apply_huayan_virtual_sdo(key, value, silent)?;
                let res = state.build_full_state();
                if !silent {
                    state.record_parameters(method, &res);
                }
                return Ok(res);
            }
            session = state.device_session.as_ref().map(|s| s.id);
            let disabled_needed = state.disable_available();
            let description = if method == "sdo.write" && !silent {
                state
                    .huayan_active
                    .as_ref()
                    .and_then(|huayan| huayan.sdo.entries.iter().find(|e| e["id"] == params["key"]))
                    .map(|entry| parameter_log(entry, params))
            } else {
                None
            };
            let rx = {
                let huayan = state.huayan_active.as_mut().unwrap();
                match method {
                    "sdo.read" => huayan.sdo.enqueue_refresh(),
                    "sdo.write" => {
                        let key = params["key"].as_str().ok_or("缺少参数 key")?;
                        let value = as_f64(&params["value"])
                            .or_else(|| {
                                params["value"]
                                    .as_bool()
                                    .map(|flag| f64::from(u8::from(flag)))
                            })
                            .ok_or("参数须为有效数值")?;
                        let (rx, _) = huayan.sdo.enqueue_write(key, value, disabled_needed)?;
                        rx
                    }
                    "sdo.save" => huayan.sdo.enqueue_save_flash(disabled_needed)?,
                    _ => return Err("未知 CoE SDO 操作".into()),
                }
            };
            drop(state);
            rx.recv_timeout(TIMEOUT + Duration::from_secs(1))
                .map_err(|_| "通信已中断或 CoE SDO 操作超时")??;
            let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
            if !state.connected
                || state.huayan_active.is_none()
                || session != state.device_session.as_ref().map(|s| s.id)
            {
                return Err("设备已切换, 请重新读取".into());
            }
            if let Some(description) = description {
                state.push_log("info", LogSource::Sdo, description);
            }
            state.revision += 1;
            let res = state.build_full_state();
            if !silent {
                state.record_parameters(method, &res);
            }
            return Ok(res);
        }
        if method.starts_with("sdo.") && state.connected && state.fsa_active.is_some() {
            if state.fault_reset.is_some() && method != "sdo.read" {
                return Err("正在清除故障, 请等待设备确认".into());
            }
            check_write_context(&state, params)?;
            let silent = params["silent"] == true;
            let msg = {
                let fsa = state.fsa_active.as_mut().unwrap();
                match method {
                    "sdo.read" => {
                        fsa.refresh_sdo()?;
                        None
                    }
                    "sdo.write" => {
                        let key = params["key"].as_str().ok_or("缺少参数 key")?;
                        let val = as_f64(&params["value"])
                            .or_else(|| params["value"].as_bool().map(|b| f64::from(u8::from(b))))
                            .ok_or("参数须为有效数值")?;
                        Some(fsa.write_sdo(key, val)?)
                    }
                    "sdo.save" => Some(fsa.save_sdo()?),
                    _ => return Err("当前 FSA 执行器不支持该 SDO 操作".into()),
                }
            };
            if !silent && let Some(m) = msg {
                state.push_log("info", LogSource::Sdo, m);
            }
            state.revision += 1;
            let res = state.build_full_state();
            if !silent {
                state.record_parameters(method, &res);
            }
            return Ok(res);
        }
        if method.starts_with("sdo.") && state.connected && state.canopen_active.is_some() {
            if state.fault_reset.is_some() && method != "sdo.read" {
                return Err("正在清除故障, 请等待设备确认".into());
            }
            check_write_context(&state, params)?;
            let silent = params["silent"] == true;
            let enabled = state.disable_available();
            let msg = {
                let co = state.canopen_active.as_mut().unwrap();
                match method {
                    "sdo.read" => {
                        co.sdo.refresh(&mut co.master);
                        None
                    }
                    "sdo.write" => {
                        let key = params["key"].as_str().ok_or("缺少参数 key")?;
                        let val = as_f64(&params["value"])
                            .or_else(|| params["value"].as_bool().map(|b| f64::from(u8::from(b))))
                            .ok_or("参数须为有效数值")?;
                        Some(co.sdo.write(&mut co.master, key, val, enabled)?)
                    }
                    "sdo.save" => Some(co.sdo.save(&mut co.master, enabled)?),
                    "sdo.restore" => Some(co.sdo.restore(&mut co.master, enabled)?),
                    _ => return Err("未知 CANopen SDO 操作".into()),
                }
            };
            if !silent && let Some(m) = msg {
                state.push_log("info", LogSource::Sdo, m);
            }
            state.revision += 1;
            let res = state.build_full_state();
            if !silent {
                state.record_parameters(method, &res);
            }
            return Ok(res);
        }
        if method.starts_with("sdo.") && state.connected && state.yita_active.is_some() {
            if state.fault_reset.is_some() && method != "sdo.read" {
                return Err("正在清除故障, 请等待设备确认".into());
            }
            check_write_context(&state, params)?;
            let silent = params["silent"] == true;
            session = state.device_session.as_ref().map(|s| s.id);
            let disabled_needed = state.disable_available();
            let description = if method == "sdo.write" && !silent {
                state
                    .yita_active
                    .as_ref()
                    .and_then(|yita| yita.sdo.entries.iter().find(|e| e["id"] == params["key"]))
                    .map(|entry| parameter_log(entry, params))
            } else {
                None
            };
            let rx = {
                let yita = state.yita_active.as_mut().unwrap();
                match method {
                    "sdo.read" => yita.sdo.enqueue_refresh(),
                    "sdo.write" => {
                        let key = params["key"].as_str().ok_or("缺少参数 key")?;
                        let value = as_f64(&params["value"])
                            .or_else(|| {
                                params["value"]
                                    .as_bool()
                                    .map(|flag| f64::from(u8::from(flag)))
                            })
                            .ok_or("参数须为有效数值")?;
                        let (rx, _) = yita.sdo.enqueue_write(key, value, disabled_needed)?;
                        rx
                    }
                    "sdo.save" => yita.sdo.enqueue_save_flash(disabled_needed)?,
                    "sdo.restore" => yita.sdo.enqueue_restore_defaults(disabled_needed)?,
                    _ => return Err("未知 CoE SDO 操作".into()),
                }
            };
            drop(state);
            rx.recv_timeout(TIMEOUT + Duration::from_secs(1))
                .map_err(|_| "通信已中断或 CoE SDO 操作超时")??;
            let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
            if !state.connected
                || state.yita_active.is_none()
                || session != state.device_session.as_ref().map(|s| s.id)
            {
                return Err("设备已切换, 请重新读取".into());
            }
            if let Some(description) = description {
                state.push_log("info", LogSource::Sdo, description);
            }
            state.revision += 1;
            let res = state.build_full_state();
            if !silent {
                state.record_parameters(method, &res);
            }
            return Ok(res);
        }
        if !method.starts_with("sdo.") || !state.connected || !state.has_seqlock_mailbox() {
            return execute_state_action(&mut state, method, params);
        }
        let wait_deadline = Instant::now() + Duration::from_millis(250);
        while state.connected
            && state.sdo.background_probe_active()
            && Instant::now() < wait_deadline
        {
            drop(state);
            thread::sleep(Duration::from_millis(2));
            state = shared.lock().map_err(|_| "服务状态不可用")?;
        }
        let silent = params["silent"] == true;
        if state.fault_reset.is_some() && method != "sdo.read" {
            return Err("正在清除故障, 请等待设备确认".into());
        }
        if matches!(method, "sdo.save" | "sdo.restore") && state.disable_available() {
            return Err("请先失能后再保存或重置 SDO".into());
        }
        if method == "sdo.write"
            && state.disable_available()
            && state
                .sdo
                .entries
                .as_deref()
                .unwrap_or_default()
                .iter()
                .any(|entry| entry["id"] == params["key"] && entry["requiresDisabled"] == true)
        {
            return Err("请先失能后再修改此参数".into());
        }
        check_write_context(&state, params)?;
        session = state.device_session.as_ref().map(|s| s.id);
        address(&state.profile).ok_or("当前配置未提供参数邮箱地址")?;
        let rx = state.sdo.begin(method, params)?;
        let description = if method == "sdo.write" && !silent {
            state
                .sdo
                .entries
                .as_deref()
                .unwrap_or_default()
                .iter()
                .find(|entry| entry["id"] == params["key"])
                .map(|entry| parameter_log(entry, params))
        } else {
            None
        };
        drop(state);
        rx.recv_timeout(TIMEOUT + Duration::from_secs(1))
            .map_err(|_| "通信已中断或设备参数操作超时")??;
        let mut state = shared.lock().map_err(|_| "服务状态不可用")?;
        if session != state.device_session.as_ref().map(|s| s.id) || state.sdo.entries.is_none() {
            return Err("设备已切换, 请重新读取".into());
        }
        if let Some(description) = description {
            state.push_log("info", LogSource::Sdo, description);
        }
        if method == "sdo.write"
            && let Some(key) = params["key"].as_str()
        {
            state.disarm_if_sensorless_switch_disabled(key);
        }
        state.revision += 1;
        if silent
            && method == "sdo.write"
            && params["singleReadback"] == true
            && params["compact"] == true
        {
            let item = state
                .sdo
                .entries
                .as_deref()
                .unwrap_or_default()
                .iter()
                .find(|entry| entry["id"] == params["key"])
                .ok_or("单项回读缺少目标参数")?;
            return Ok(json!({
                "deviceSessionId": session,
                "sdoVersion": [state.sdo.boot, state.sdo.revision],
                "sdoEntries": [item]
            }));
        }
        let res = state.build_full_state();
        if !silent {
            state.record_parameters(method, &res);
        }
        Ok(res)
    };
    run().map_err(|err| {
        let silent_reject = params["silent"] == true && err == PARAMETER_REJECTED;
        if !silent_reject
            && session.is_some()
            && let Ok(mut state) = shared.lock()
            && state.device_session.as_ref().map(|s| s.id) == session
        {
            state.push_log(
                if err == SDO_BUSY { "warn" } else { "error" },
                LogSource::from_action(method),
                &err,
            );
        }
        err
    })
}

#[cfg(test)]
mod tests;
