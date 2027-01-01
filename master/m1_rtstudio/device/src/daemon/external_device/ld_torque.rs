use super::{
    ActionResult, CATALOG, DeviceDescriptor, DeviceSample, DeviceTickOutput, ExternalDevice,
    ExternalDevicePreview, ExternalDeviceSettings, capabilities_json,
};
use crate::serial::SerialStream;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    thread,
    time::{Duration, Instant},
};

pub(in crate::daemon) const FRAME_HEAD_0: u8 = 0x55;
pub(in crate::daemon) const FRAME_HEAD_1: u8 = 0xAA;
pub(in crate::daemon) const FRAME_TAIL_0: u8 = 0xCC;
pub(in crate::daemon) const FRAME_TAIL_1: u8 = 0x33;
pub(in crate::daemon) const PKT_CMD: u8 = 0x51;
pub(in crate::daemon) const PKT_RESP: u8 = 0x41;
pub(in crate::daemon) const FUNC_CONTINUOUS_UPLOAD: u8 = 0x09;
pub(in crate::daemon) const FUNC_TARE: u8 = 0x0F;
pub(in crate::daemon) const FUNC_DATA: u8 = 0x10;

const MAX_FRAME_LEN_FIELD: usize = 64;
const STARTUP_GRACE: Duration = Duration::from_millis(1200);
const STREAM_TIMEOUT: Duration = Duration::from_millis(250);
const STREAM_RETRY_INTERVAL: Duration = Duration::from_millis(300);

pub(in crate::daemon) fn xor8(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |acc, &b| acc ^ b)
}

pub(in crate::daemon) fn build_frame(addr: u8, pkt_type: u8, func: u8, params: &[u8]) -> Vec<u8> {
    let len = (2 + params.len()) as u16;
    let len_bytes = len.to_be_bytes();
    let mut frame = Vec::with_capacity(8 + len as usize);
    frame.push(FRAME_HEAD_0);
    frame.push(FRAME_HEAD_1);
    frame.push(addr);
    frame.extend_from_slice(&len_bytes);
    frame.push(pkt_type);
    frame.push(func);
    frame.extend_from_slice(params);
    let chk = xor8(&frame[3..]);
    frame.push(chk);
    frame.push(FRAME_TAIL_0);
    frame.push(FRAME_TAIL_1);
    frame
}

pub(in crate::daemon) fn cmd_start_stream(addr: u8) -> Vec<u8> {
    build_frame(addr, PKT_CMD, FUNC_CONTINUOUS_UPLOAD, &[0x01])
}

pub(in crate::daemon) fn cmd_stop_stream(addr: u8) -> Vec<u8> {
    build_frame(addr, PKT_CMD, FUNC_CONTINUOUS_UPLOAD, &[0x00])
}

pub(in crate::daemon) fn cmd_tare(addr: u8) -> Vec<u8> {
    build_frame(addr, PKT_CMD, FUNC_TARE, &[])
}

pub(in crate::daemon) fn cmd_single_read(addr: u8) -> Vec<u8> {
    build_frame(addr, PKT_CMD, FUNC_DATA, &[])
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::daemon) enum ParsedEvent {
    Torque { addr: u8, torque_nm: f32 },
    Ack { addr: u8, func: u8, status: u8 },
    ChecksumError,
    InvalidData,
}

#[derive(Default)]
pub(in crate::daemon) struct LdParser {
    buf: Vec<u8>,
}

impl LdParser {
    pub(in crate::daemon) fn feed(&mut self, bytes: &[u8]) -> Vec<ParsedEvent> {
        self.buf.extend_from_slice(bytes);
        let mut events = Vec::new();
        let mut cursor = 0usize;
        while cursor < self.buf.len() {
            while cursor < self.buf.len() {
                let rem = &self.buf[cursor..];
                if rem[0] != FRAME_HEAD_0 {
                    cursor += 1;
                    continue;
                }
                if rem.len() >= 2 && rem[1] != FRAME_HEAD_1 {
                    cursor += 1;
                    continue;
                }
                break;
            }
            let rem = &self.buf[cursor..];
            if rem.len() < 5 {
                break;
            }
            let len_field = u16::from_be_bytes([rem[3], rem[4]]) as usize;
            if !(2..=MAX_FRAME_LEN_FIELD).contains(&len_field) {
                cursor += 1;
                events.push(ParsedEvent::ChecksumError);
                continue;
            }
            let total_len = 8 + len_field;
            if rem.len() < total_len {
                break;
            }
            let chk_pos = 5 + len_field;
            let tail_ok = rem[chk_pos + 1] == FRAME_TAIL_0 && rem[chk_pos + 2] == FRAME_TAIL_1;
            let xor_ok = xor8(&rem[3..chk_pos]) == rem[chk_pos];
            if !tail_ok || !xor_ok {
                cursor += 1;
                events.push(ParsedEvent::ChecksumError);
                continue;
            }
            let addr = rem[2];
            let pkt_type = rem[5];
            let func = rem[6];
            let params = &rem[7..chk_pos];
            if pkt_type == PKT_RESP && func == FUNC_DATA && params.len() == 4 {
                let raw = f32::from_le_bytes([params[0], params[1], params[2], params[3]]);
                if raw.is_finite() {
                    events.push(ParsedEvent::Torque {
                        addr,
                        torque_nm: raw,
                    });
                } else {
                    events.push(ParsedEvent::InvalidData);
                }
            } else if pkt_type == PKT_RESP
                && matches!(func, FUNC_CONTINUOUS_UPLOAD | FUNC_TARE)
                && params.len() == 1
            {
                events.push(ParsedEvent::Ack {
                    addr,
                    func,
                    status: params[0],
                });
            }
            cursor += total_len;
        }
        if cursor > 0 {
            self.buf.drain(..cursor);
        }
        if self.buf.len() > 256 {
            let drop_n = self.buf.len() - 64;
            self.buf.drain(..drop_n);
        }
        events
    }
}

pub(in crate::daemon) struct LdTorqueDevice {
    settings: ExternalDeviceSettings,
    stream: Box<dyn SerialStream>,
    parser: LdParser,
    pending_events: VecDeque<ParsedEvent>,
    started_at: Instant,
    continuous_upload: bool,
    poll_hz: f64,
    zero_offset_nm: f64,
    scale_factor: f64,
    range_nm: f64,
    have_sample: bool,
    raw_torque_nm: f64,
    torque_nm: f64,
    valid_frames: u64,
    checksum_errors: u64,
    invalid_data_errors: u64,
    timeout_count: u64,
    timed_out: bool,
    last_sample_at: Option<Instant>,
    last_sample_t_s: f64,
    est_period_s: f64,
    frame_interval_ms: f64,
    last_start_cmd_at: Instant,
    last_poll_at: Instant,
    sdo_generation: u64,
}

impl LdTorqueDevice {
    pub(in crate::daemon) fn probe_stream(
        address: u8,
        stream: &mut dyn SerialStream,
        timeout: Duration,
    ) -> bool {
        let _ = stream.clear_buffers();
        let start_cmd = cmd_start_stream(address);
        if stream.write_all(&start_cmd).is_err() {
            return false;
        }
        let mut parser = LdParser::default();
        let mut buf = [0u8; 256];
        let started = Instant::now();
        let mut detected = false;
        while started.elapsed() < timeout {
            if let Ok(n) = stream.read_available(&mut buf)
                && n > 0
            {
                for ev in parser.feed(&buf[..n]) {
                    match ev {
                        ParsedEvent::Torque { addr, .. } | ParsedEvent::Ack { addr, .. }
                            if addr == address =>
                        {
                            detected = true;
                            break;
                        }
                        _ => {}
                    }
                }
                if detected {
                    break;
                }
            }
            thread::sleep(Duration::from_millis(3));
        }
        let stop_cmd = cmd_stop_stream(address);
        let _ = stream.write_all(&stop_cmd);
        detected
    }

    pub(in crate::daemon) fn connect(
        settings: ExternalDeviceSettings,
        mut stream: Box<dyn SerialStream>,
    ) -> Result<Self, String> {
        let _ = stream.clear_buffers();
        let start_cmd = cmd_start_stream(settings.address);
        stream.write_all(&start_cmd)?;
        let now = Instant::now();
        Ok(Self {
            settings,
            stream,
            parser: LdParser::default(),
            pending_events: VecDeque::new(),
            started_at: now,
            continuous_upload: true,
            poll_hz: 0.0,
            zero_offset_nm: 0.0,
            scale_factor: 1.0,
            range_nm: 50.0,
            have_sample: false,
            raw_torque_nm: 0.0,
            torque_nm: 0.0,
            valid_frames: 0,
            checksum_errors: 0,
            invalid_data_errors: 0,
            timeout_count: 0,
            timed_out: false,
            last_sample_at: None,
            last_sample_t_s: 0.0,
            est_period_s: 0.001,
            frame_interval_ms: 0.0,
            last_start_cmd_at: now,
            last_poll_at: now,
            sdo_generation: 1,
        })
    }

    fn apply_raw_torque(&mut self, raw_nm: f64, now: Instant) {
        if let Some(prev) = self.last_sample_at {
            let dt_ms = prev.elapsed().as_secs_f64() * 1000.0;
            if dt_ms.is_finite() && dt_ms > 0.0 && dt_ms < 5000.0 {
                self.frame_interval_ms = dt_ms;
            }
        }
        self.raw_torque_nm = raw_nm;
        self.torque_nm = (raw_nm - self.zero_offset_nm) * self.scale_factor;
        self.have_sample = true;
        self.valid_frames = self.valid_frames.saturating_add(1);
        self.last_sample_at = Some(now);
        self.timed_out = false;
    }

    fn build_sample(&self, time_s: f64) -> DeviceSample {
        DeviceSample {
            time_s,
            txpdo: self.txpdo_values(),
            rxpdo_actual: self.rxpdo_actual_values(),
        }
    }

    fn is_overloaded(&self) -> bool {
        self.have_sample && self.torque_nm.abs() > self.range_nm
    }

    fn read_into_queue(&mut self) -> Result<(), String> {
        let mut buf = [0u8; 1024];
        for _ in 0..8 {
            let n = self.stream.read_available(&mut buf)?;
            if n == 0 {
                break;
            }
            for ev in self.parser.feed(&buf[..n]) {
                self.pending_events.push_back(ev);
            }
            if n < buf.len() {
                break;
            }
        }
        Ok(())
    }

    fn wait_for_ack(&mut self, func: u8, cmd: &[u8], timeout: Duration) -> Result<u8, String> {
        let started = Instant::now();
        let mut last_send = Instant::now();
        self.stream.write_all(cmd)?;
        while started.elapsed() < timeout {
            self.read_into_queue()?;
            while let Some(ev) = self.pending_events.pop_front() {
                match ev {
                    ParsedEvent::Ack {
                        addr,
                        func: f,
                        status,
                    } if addr == self.settings.address && f == func => {
                        return Ok(status);
                    }
                    ParsedEvent::Torque { addr, torque_nm } if addr == self.settings.address => {
                        self.apply_raw_torque(f64::from(torque_nm), Instant::now());
                    }
                    ParsedEvent::ChecksumError => {
                        self.checksum_errors = self.checksum_errors.saturating_add(1);
                    }
                    ParsedEvent::InvalidData => {
                        self.invalid_data_errors = self.invalid_data_errors.saturating_add(1);
                    }
                    _ => {}
                }
            }
            if last_send.elapsed() >= Duration::from_millis(50)
                && started.elapsed() + Duration::from_millis(20) < timeout
            {
                self.stream.write_all(cmd)?;
                last_send = Instant::now();
            }
            thread::sleep(Duration::from_millis(2));
        }
        Err("等待传感器应答超时, 请检查 485 接线, 波特率与设备地址".into())
    }

    fn pause_stream_best_effort(&mut self) {
        let stop = cmd_stop_stream(self.settings.address);
        let _ = self.wait_for_ack(FUNC_CONTINUOUS_UPLOAD, &stop, Duration::from_millis(160));
    }

    fn set_streaming_live(&mut self, enable: bool) -> Result<String, String> {
        let cmd = if enable {
            cmd_start_stream(self.settings.address)
        } else {
            cmd_stop_stream(self.settings.address)
        };
        let status = self.wait_for_ack(FUNC_CONTINUOUS_UPLOAD, &cmd, Duration::from_millis(240))?;
        if status != 0 {
            return Err(format!("传感器拒绝连续上传设置 (返回码 0x{status:02X})"));
        }
        self.continuous_upload = enable;
        self.last_start_cmd_at = Instant::now();
        if !enable {
            self.timed_out = false;
        }
        self.sdo_generation = self.sdo_generation.wrapping_add(1);
        Ok(if enable {
            "已启动连续数据上传".into()
        } else {
            "已停止连续数据上传".into()
        })
    }

    fn tare_live(&mut self) -> Result<String, String> {
        let resume = self.continuous_upload;
        if resume {
            self.pause_stream_best_effort();
        }
        let cmd = cmd_tare(self.settings.address);
        let res = self.wait_for_ack(FUNC_TARE, &cmd, Duration::from_millis(320));
        if resume {
            let start = cmd_start_stream(self.settings.address);
            let _ = self.stream.write_all(&start);
            self.last_start_cmd_at = Instant::now();
        }
        let status = res?;
        if status != 0 {
            return Err(format!("传感器去皮失败 (返回码 0x{status:02X})"));
        }
        self.zero_offset_nm = 0.0;
        self.sdo_generation = self.sdo_generation.wrapping_add(1);
        Ok("传感器硬件去皮置零完成".into())
    }

    fn single_read_live(&mut self) -> Result<ActionResult, String> {
        let resume = self.continuous_upload;
        if resume {
            self.pause_stream_best_effort();
        }
        let cmd = cmd_single_read(self.settings.address);
        let started = Instant::now();
        let mut last_send = started;
        self.stream.write_all(&cmd)?;
        let mut got = None;
        while started.elapsed() < Duration::from_millis(240) {
            self.read_into_queue()?;
            while let Some(ev) = self.pending_events.pop_front() {
                if let ParsedEvent::Torque { addr, torque_nm } = ev
                    && addr == self.settings.address
                {
                    let now = Instant::now();
                    self.apply_raw_torque(f64::from(torque_nm), now);
                    let t_s = self
                        .started_at
                        .elapsed()
                        .as_secs_f64()
                        .max(self.last_sample_t_s + 1e-6);
                    self.last_sample_t_s = t_s;
                    got = Some(self.build_sample(t_s));
                    break;
                }
            }
            if got.is_some() {
                break;
            }
            if last_send.elapsed() >= Duration::from_millis(90) {
                self.stream.write_all(&cmd)?;
                last_send = Instant::now();
            }
            thread::sleep(Duration::from_millis(2));
        }
        if resume {
            let start = cmd_start_stream(self.settings.address);
            let _ = self.stream.write_all(&start);
            self.last_start_cmd_at = Instant::now();
        }
        let sample = got.ok_or_else(|| "单次读取超时, 未收到力矩数据帧".to_owned())?;
        Ok(ActionResult {
            message: format!("单次读取力矩: {:.4} N·m", self.torque_nm),
            samples: vec![sample],
        })
    }
}

impl ExternalDevice for LdTorqueDevice {
    fn descriptor(&self) -> &'static DeviceDescriptor {
        &CATALOG[0]
    }

    fn connection_summary(&self) -> String {
        format!(
            "Serial · {} · {} bps · 蓝点 LD-FL #{}",
            self.settings.port, self.settings.baud_rate, self.settings.address
        )
    }

    fn tick(&mut self, now: Instant, now_s: f64) -> DeviceTickOutput {
        let mut out = DeviceTickOutput::default();
        if let Err(err) = self.read_into_queue() {
            out.disconnected = Some(err);
            return out;
        }

        let mut torque_readings = Vec::new();
        while let Some(ev) = self.pending_events.pop_front() {
            match ev {
                ParsedEvent::Torque { addr, torque_nm } if addr == self.settings.address => {
                    torque_readings.push(f64::from(torque_nm));
                }
                ParsedEvent::ChecksumError => {
                    if self.have_sample || self.started_at.elapsed() >= STARTUP_GRACE {
                        self.checksum_errors = self.checksum_errors.saturating_add(1);
                    }
                }
                ParsedEvent::InvalidData => {
                    self.invalid_data_errors = self.invalid_data_errors.saturating_add(1);
                }
                _ => {}
            }
        }

        let batch_n = torque_readings.len();
        if batch_n > 0 {
            if self.last_sample_t_s > 0.0 && now_s > self.last_sample_t_s {
                let raw_dt = (now_s - self.last_sample_t_s) / batch_n as f64;
                if raw_dt.is_finite() && (0.0002..=0.05).contains(&raw_dt) {
                    self.est_period_s = self.est_period_s * 0.7 + raw_dt * 0.3;
                }
            }
            let dt = self.est_period_s.clamp(0.0002, 0.05);
            let mut batch_start = now_s - dt * (batch_n.saturating_sub(1) as f64);
            if batch_start <= self.last_sample_t_s {
                batch_start = self.last_sample_t_s + 1e-6;
            }
            let step = if batch_n > 1 {
                ((now_s - batch_start) / (batch_n - 1) as f64).max(1e-6)
            } else {
                0.0
            };
            for (idx, raw_nm) in torque_readings.into_iter().enumerate() {
                self.apply_raw_torque(raw_nm, now);
                if batch_n > 1 {
                    self.frame_interval_ms = dt * 1000.0;
                }
                let sample_t = if batch_n > 1 {
                    batch_start + step * idx as f64
                } else {
                    now_s.max(self.last_sample_t_s + 1e-6)
                };
                self.last_sample_t_s = sample_t;
                out.samples.push(self.build_sample(sample_t));
            }
        }

        if self.continuous_upload {
            let expired = match self.last_sample_at {
                Some(last) => now.saturating_duration_since(last) > STREAM_TIMEOUT,
                None => now.saturating_duration_since(self.started_at) > STARTUP_GRACE,
            };
            if expired {
                if !self.timed_out {
                    self.timed_out = true;
                    self.timeout_count = self.timeout_count.saturating_add(1);
                    out.logs.push((
                        "warn",
                        crate::daemon::LogSource::Connect,
                        format!(
                            "蓝点力矩传感器响应超时 (串口 {}, 地址 0x{:02X})",
                            self.settings.port, self.settings.address
                        ),
                    ));
                }
                if now.saturating_duration_since(self.last_start_cmd_at) >= STREAM_RETRY_INTERVAL {
                    let cmd = cmd_start_stream(self.settings.address);
                    if let Err(err) = self.stream.write_all(&cmd) {
                        out.disconnected = Some(err);
                        return out;
                    }
                    self.last_start_cmd_at = now;
                }
            }
        } else if self.poll_hz > 0.0 {
            let interval = Duration::from_secs_f64((1.0 / self.poll_hz).clamp(0.005, 5.0));
            if now.saturating_duration_since(self.last_poll_at) >= interval {
                let cmd = cmd_single_read(self.settings.address);
                if let Err(err) = self.stream.write_all(&cmd) {
                    out.disconnected = Some(err);
                    return out;
                }
                self.last_poll_at = now;
            }
        }

        out
    }

    fn close(&mut self) {
        if self.continuous_upload {
            let stop = cmd_stop_stream(self.settings.address);
            let _ = self.stream.write_all(&stop);
        }
    }

    fn txpdo_entries(&self) -> Vec<Value> {
        ld_txpdo_entries()
    }

    fn rxpdo_entries(&self) -> Vec<Value> {
        ld_rxpdo_entries()
    }

    fn host_command_entries(&self) -> Vec<Value> {
        ld_rxpdo_entries()
    }

    fn txpdo_values(&self) -> BTreeMap<String, f64> {
        let mut map = BTreeMap::new();
        if self.have_sample {
            map.insert("sensor_torque_nm".into(), self.torque_nm);
            map.insert("sensor_raw_torque_nm".into(), self.raw_torque_nm);
            map.insert("sensor_frame_interval_ms".into(), self.frame_interval_ms);
        }
        map.insert("sensor_frame_count".into(), self.valid_frames as f64);
        map.insert("sensor_checksum_errors".into(), self.checksum_errors as f64);
        map.insert("sensor_timeout_count".into(), self.timeout_count as f64);
        map
    }

    fn rxpdo_actual_values(&self) -> BTreeMap<String, f64> {
        let mut map = BTreeMap::new();
        map.insert(
            "sensor_streaming".into(),
            if self.continuous_upload { 1.0 } else { 0.0 },
        );
        map
    }

    fn host_command_values(&self) -> BTreeMap<String, f64> {
        self.rxpdo_actual_values()
    }

    fn sdo_entries(&self) -> Vec<Value> {
        ld_sdo_entries(
            &self.settings,
            self.continuous_upload,
            self.poll_hz,
            self.zero_offset_nm,
            self.scale_factor,
            self.range_nm,
            false,
        )
    }

    fn sdo_generation(&self) -> u64 {
        self.sdo_generation
    }

    fn refresh_sdo(&mut self) -> Result<String, String> {
        if !self.continuous_upload {
            let _ = self.single_read_live();
        }
        self.sdo_generation = self.sdo_generation.wrapping_add(1);
        Ok("已刷新蓝点力矩传感器参数".into())
    }

    fn write_sdo(&mut self, key: &str, value: &Value) -> Result<String, String> {
        let num = value
            .as_f64()
            .or_else(|| value.as_bool().map(|b| if b { 1.0 } else { 0.0 }))
            .or_else(|| value.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
            .filter(|v| v.is_finite())
            .ok_or_else(|| "参数须为有效数值".to_owned())?;
        match key {
            "serial.ld.continuous_upload" => self.set_streaming_live(num != 0.0),
            "serial.ld.poll_hz" => {
                if !(0.0..=200.0).contains(&num) {
                    return Err("单次轮询频率超出范围 [0, 200] Hz".into());
                }
                self.poll_hz = num;
                self.last_poll_at = Instant::now();
                self.sdo_generation = self.sdo_generation.wrapping_add(1);
                Ok(format!("已更新单次轮询频率: {num:.1} Hz"))
            }
            "serial.ld.zero_offset_nm" => {
                if !(-1000.0..=1000.0).contains(&num) {
                    return Err("软件零偏超出范围 [-1000, 1000] N·m".into());
                }
                self.zero_offset_nm = num;
                if self.have_sample {
                    self.torque_nm = (self.raw_torque_nm - self.zero_offset_nm) * self.scale_factor;
                }
                self.sdo_generation = self.sdo_generation.wrapping_add(1);
                Ok(format!("已更新软件零偏: {num:.4} N·m"))
            }
            "serial.ld.scale_factor" => {
                if !(-1000.0..=1000.0).contains(&num) || num.abs() < 1e-6 {
                    return Err("增益系数须在 [-1000, 1000] 且不为 0".into());
                }
                self.scale_factor = num;
                if self.have_sample {
                    self.torque_nm = (self.raw_torque_nm - self.zero_offset_nm) * self.scale_factor;
                }
                self.sdo_generation = self.sdo_generation.wrapping_add(1);
                Ok(format!("已更新增益系数: {num:.4}"))
            }
            "serial.ld.range_nm" => {
                if !(0.1..=10_000.0).contains(&num) {
                    return Err("量程上限超出范围 [0.1, 10000] N·m".into());
                }
                self.range_nm = num;
                self.sdo_generation = self.sdo_generation.wrapping_add(1);
                Ok(format!("已更新量程上限: {num:.1} N·m"))
            }
            _ => Err(format!("参数 {key} 为只读项或不受支持")),
        }
    }

    fn perform_action(&mut self, action: &str, _params: &Value) -> Result<ActionResult, String> {
        match action {
            "tare" => Ok(ActionResult {
                message: self.tare_live()?,
                samples: Vec::new(),
            }),
            "toggle_stream" => Ok(ActionResult {
                message: self.set_streaming_live(!self.continuous_upload)?,
                samples: Vec::new(),
            }),
            "start_stream" => Ok(ActionResult {
                message: self.set_streaming_live(true)?,
                samples: Vec::new(),
            }),
            "stop_stream" => Ok(ActionResult {
                message: self.set_streaming_live(false)?,
                samples: Vec::new(),
            }),
            "single_read" => self.single_read_live(),
            "soft_zero" => {
                if !self.have_sample {
                    return Err("尚未收到有效力矩读数, 无法执行软件归零".into());
                }
                self.zero_offset_nm = self.raw_torque_nm;
                self.torque_nm = 0.0;
                self.sdo_generation = self.sdo_generation.wrapping_add(1);
                Ok(ActionResult {
                    message: format!("已采集软件零偏: {:.4} N·m", self.zero_offset_nm),
                    samples: Vec::new(),
                })
            }
            "clear_soft_zero" => {
                self.zero_offset_nm = 0.0;
                if self.have_sample {
                    self.torque_nm = self.raw_torque_nm * self.scale_factor;
                }
                self.sdo_generation = self.sdo_generation.wrapping_add(1);
                Ok(ActionResult {
                    message: "已清除软件零偏".into(),
                    samples: Vec::new(),
                })
            }
            "reset_stats" => {
                self.valid_frames = 0;
                self.checksum_errors = 0;
                self.invalid_data_errors = 0;
                self.timeout_count = 0;
                Ok(ActionResult {
                    message: "已清空通信统计计数".into(),
                    samples: Vec::new(),
                })
            }
            other => Err(format!("未知设备操作: {other}")),
        }
    }

    fn panel_snapshot(&self, actual_sample_hz: f64) -> Value {
        let overload = self.is_overloaded();
        let torque_tone = if !self.have_sample {
            "muted"
        } else if overload {
            "danger"
        } else if self.timed_out {
            "warning"
        } else {
            "normal"
        };
        let state_badge = if self.timed_out {
            ("通信超时", "warning")
        } else if overload {
            ("超量程", "danger")
        } else if self.continuous_upload && self.have_sample {
            ("连续采集", "success")
        } else if self.continuous_upload {
            ("等待数据", "info")
        } else {
            ("单次待机", "info")
        };
        json!({
            "kind": "sensor",
            "deviceId": "ld_torque",
            "title": "蓝点力矩传感器",
            "subtitle": format!(
                "LD-FL · {} · {} bps · 地址 0x{:02X}",
                self.settings.port, self.settings.baud_rate, self.settings.address
            ),
            "connected": true,
            "streaming": self.continuous_upload,
            "badgeLabel": state_badge.0,
            "badgeTone": state_badge.1,
            "readouts": [
                {
                    "id": "sensor_torque_nm",
                    "label": "当前力矩",
                    "value": if self.have_sample { json!(self.torque_nm) } else { Value::Null },
                    "decimals": 4,
                    "unit": "N·m",
                    "primary": true,
                    "tone": torque_tone,
                    "rangeText": format!("±{:.0} N·m", self.range_nm)
                },
                {
                    "id": "sensor_raw_torque_nm",
                    "label": "原始力矩",
                    "value": if self.have_sample { json!(self.raw_torque_nm) } else { Value::Null },
                    "decimals": 4,
                    "unit": "N·m",
                    "primary": false,
                    "tone": "normal"
                }
            ],
            "actions": [
                {
                    "id": "tare",
                    "label": "去皮置零",
                    "icon": "target",
                    "tone": "primary",
                    "disabled": false,
                    "tooltip": "向传感器发送 0x0F 去皮命令, 将当前载荷设为硬件零点"
                },
                {
                    "id": "soft_zero",
                    "label": "软件归零",
                    "icon": "sliders",
                    "tone": "outline",
                    "disabled": !self.have_sample,
                    "tooltip": "将当前原始力矩记为上位机软件零偏, 不修改传感器内部设置"
                },
                {
                    "id": "toggle_stream",
                    "label": if self.continuous_upload { "停止上传" } else { "启动上传" },
                    "icon": if self.continuous_upload { "pause" } else { "play" },
                    "tone": "outline",
                    "disabled": false,
                    "tooltip": "发送 0x09 命令启停传感器连续数据上传"
                },
                {
                    "id": "single_read",
                    "label": "单次读取",
                    "icon": "refresh",
                    "tone": "outline",
                    "disabled": false,
                    "tooltip": "发送 0x10 命令立即读取一帧力矩数据"
                },
                {
                    "id": "clear_soft_zero",
                    "label": "清除零偏",
                    "icon": "rotate-ccw",
                    "tone": "subtle",
                    "disabled": self.zero_offset_nm.abs() < 1e-9,
                    "tooltip": "将上位机软件零偏恢复为 0"
                },
                {
                    "id": "reset_stats",
                    "label": "清空统计",
                    "icon": "trash",
                    "tone": "subtle",
                    "disabled": false,
                    "tooltip": "清空有效帧, 校验错误与超时计数"
                }
            ],
            "metrics": [
                {
                    "label": "采样率",
                    "value": if self.have_sample && actual_sample_hz > 0.0 {
                        format!("{actual_sample_hz:.0} Hz")
                    } else {
                        "-".into()
                    },
                    "problem": false
                },
                {
                    "label": "帧间隔",
                    "value": if self.have_sample && self.frame_interval_ms > 0.0 {
                        format!("{:.2} ms", self.frame_interval_ms)
                    } else {
                        "-".into()
                    },
                    "problem": false
                },
                {
                    "label": "有效帧",
                    "value": self.valid_frames.to_string(),
                    "problem": false
                },
                {
                    "label": "校验错误",
                    "value": self.checksum_errors.to_string(),
                    "problem": self.checksum_errors > 0
                },
                {
                    "label": "超时次数",
                    "value": self.timeout_count.to_string(),
                    "problem": self.timed_out
                },
                {
                    "label": "软件零偏",
                    "value": format!("{:.4} N·m", self.zero_offset_nm),
                    "problem": false
                }
            ]
        })
    }

    fn status_summary(&self) -> Value {
        let mut fault_words = [0u32; 5];
        let mut warning_words = [0u32; 5];
        if self.timed_out {
            warning_words[0] |= 1u32 << 0;
        }
        if self.is_overloaded() {
            fault_words[0] |= 1u32 << 1;
        }
        let state = if fault_words[0] != 0 {
            "fault"
        } else if warning_words[0] != 0 {
            "warning"
        } else if self.continuous_upload && self.have_sample {
            "streaming"
        } else {
            "online"
        };
        json!({
            "state": state,
            "deviceKind": "sensor",
            "faultBits": fault_words[0],
            "warningBits": warning_words[0],
            "faultWords": fault_words,
            "warningWords": warning_words,
            "errorCode": 0
        })
    }

    fn diagnostic_profile(&self) -> Value {
        ld_diagnostic_profile()
    }

    fn diagnostics_snapshot(&self) -> Value {
        json!({
            "supported": true,
            "stale": self.timed_out,
            "sample": Value::Null
        })
    }

    fn scope_profile(&self) -> Value {
        ld_scope_profile()
    }

    fn poll_interval(&self) -> Duration {
        Duration::from_millis(2)
    }
}

pub(in crate::daemon) fn preview(settings: &ExternalDeviceSettings) -> ExternalDevicePreview {
    let desc = &CATALOG[0];
    let port_label = if settings.port.trim().is_empty() {
        "未选择串口"
    } else {
        settings.port.as_str()
    };
    ExternalDevicePreview {
        capabilities: capabilities_json(desc),
        txpdo_entries: ld_txpdo_entries(),
        rxpdo_entries: ld_rxpdo_entries(),
        host_command_entries: ld_rxpdo_entries(),
        sdo_entries: ld_sdo_entries(settings, true, 0.0, 0.0, 1.0, 50.0, true),
        panel: json!({
            "kind": "sensor",
            "deviceId": "ld_torque",
            "title": "蓝点力矩传感器",
            "subtitle": format!(
                "LD-FL · {} · {} bps · 地址 0x{:02X}",
                port_label, settings.baud_rate, settings.address
            ),
            "connected": false,
            "streaming": false,
            "badgeLabel": "未连接",
            "badgeTone": "neutral",
            "readouts": [
                {
                    "id": "sensor_torque_nm",
                    "label": "当前力矩",
                    "value": Value::Null,
                    "decimals": 4,
                    "unit": "N·m",
                    "primary": true,
                    "tone": "muted",
                    "rangeText": "±50 N·m"
                },
                {
                    "id": "sensor_raw_torque_nm",
                    "label": "原始力矩",
                    "value": Value::Null,
                    "decimals": 4,
                    "unit": "N·m",
                    "primary": false,
                    "tone": "muted"
                }
            ],
            "actions": [
                { "id": "tare", "label": "去皮置零", "icon": "target", "tone": "primary", "disabled": true },
                { "id": "soft_zero", "label": "软件归零", "icon": "sliders", "tone": "outline", "disabled": true },
                { "id": "toggle_stream", "label": "启动上传", "icon": "play", "tone": "outline", "disabled": true },
                { "id": "single_read", "label": "单次读取", "icon": "refresh", "tone": "outline", "disabled": true }
            ],
            "metrics": []
        }),
        diagnostic_profile: ld_diagnostic_profile(),
        status_summary: json!({
            "state": "disconnected",
            "deviceKind": "sensor",
            "faultBits": 0,
            "warningBits": 0,
            "faultWords": [0, 0, 0, 0, 0],
            "warningWords": [0, 0, 0, 0, 0],
            "errorCode": 0
        }),
        scope_profile: ld_scope_profile(),
    }
}

fn ld_txpdo_entries() -> Vec<Value> {
    vec![
        json!({
            "id": "sensor_torque_nm",
            "label": "力矩",
            "group": "测量",
            "type": "f32",
            "unit": "N·m",
            "binding": "RS485 0x10"
        }),
        json!({
            "id": "sensor_raw_torque_nm",
            "label": "原始力矩",
            "group": "测量",
            "type": "f32",
            "unit": "N·m",
            "binding": "RS485 0x10 raw"
        }),
        json!({
            "id": "sensor_frame_interval_ms",
            "label": "帧间隔",
            "group": "通信",
            "type": "f32",
            "unit": "ms",
            "binding": "Host rx Δt"
        }),
        json!({
            "id": "sensor_frame_count",
            "label": "有效帧数",
            "group": "通信",
            "type": "u32",
            "unit": "",
            "binding": "Host rx count"
        }),
        json!({
            "id": "sensor_checksum_errors",
            "label": "校验错误",
            "group": "通信",
            "type": "u32",
            "unit": "",
            "binding": "Host XOR err"
        }),
        json!({
            "id": "sensor_timeout_count",
            "label": "超时次数",
            "group": "通信",
            "type": "u32",
            "unit": "",
            "binding": "Host timeout"
        }),
    ]
}

fn ld_rxpdo_entries() -> Vec<Value> {
    vec![json!({
        "id": "sensor_streaming",
        "label": "连续上传",
        "group": "采集",
        "type": "u8",
        "unit": "",
        "options": { "0": "停止", "1": "上传中" },
        "binding": "RS485 0x09"
    })]
}

fn ld_sdo_entries(
    settings: &ExternalDeviceSettings,
    continuous_upload: bool,
    poll_hz: f64,
    zero_offset_nm: f64,
    scale_factor: f64,
    range_nm: f64,
    preview: bool,
) -> Vec<Value> {
    let editable = !preview;
    vec![
        json!({
            "id": "serial.ld.continuous_upload",
            "name": "连续数据上传 (0x09)",
            "label": "连续数据上传",
            "index": "0x09",
            "page": "采样控制",
            "group": "采样控制",
            "layer": "传感器",
            "section": "在线调整",
            "type": "bool",
            "unit": "",
            "options": { "0": "停止", "1": "开启" },
            "integer": true,
            "min": 0.0,
            "max": 1.0,
            "value": if continuous_upload { 1 } else { 0 },
            "activeValue": if continuous_upload { 1 } else { 0 },
            "savedValue": Value::Null,
            "modified": false,
            "requiresDisabled": false,
            "requiresReboot": false,
            "writable": editable,
            "readback": false,
            "preview": preview,
            "hidden": false
        }),
        json!({
            "id": "serial.ld.poll_hz",
            "name": "单次轮询频率 (0x10)",
            "label": "单次轮询频率",
            "index": "0x10",
            "page": "采样控制",
            "group": "采样控制",
            "layer": "传感器",
            "section": "在线调整",
            "type": "f32",
            "unit": "Hz",
            "options": Value::Null,
            "integer": false,
            "min": 0.0,
            "max": 200.0,
            "value": poll_hz,
            "activeValue": poll_hz,
            "savedValue": Value::Null,
            "modified": false,
            "requiresDisabled": false,
            "requiresReboot": false,
            "writable": editable,
            "readback": false,
            "preview": preview,
            "hidden": false
        }),
        json!({
            "id": "serial.ld.zero_offset_nm",
            "name": "软件零偏",
            "label": "软件零偏",
            "index": "HOST.01",
            "page": "标定补偿",
            "group": "标定补偿",
            "layer": "传感器",
            "section": "在线调整",
            "type": "f32",
            "unit": "N·m",
            "options": Value::Null,
            "integer": false,
            "min": -1000.0,
            "max": 1000.0,
            "value": zero_offset_nm,
            "activeValue": zero_offset_nm,
            "savedValue": Value::Null,
            "modified": false,
            "requiresDisabled": false,
            "requiresReboot": false,
            "writable": editable,
            "readback": false,
            "preview": preview,
            "hidden": false
        }),
        json!({
            "id": "serial.ld.scale_factor",
            "name": "增益系数",
            "label": "增益系数",
            "index": "HOST.02",
            "page": "标定补偿",
            "group": "标定补偿",
            "layer": "传感器",
            "section": "在线调整",
            "type": "f32",
            "unit": "",
            "options": Value::Null,
            "integer": false,
            "min": -1000.0,
            "max": 1000.0,
            "value": scale_factor,
            "activeValue": scale_factor,
            "savedValue": Value::Null,
            "modified": false,
            "requiresDisabled": false,
            "requiresReboot": false,
            "writable": editable,
            "readback": false,
            "preview": preview,
            "hidden": false
        }),
        json!({
            "id": "serial.ld.range_nm",
            "name": "量程上限",
            "label": "量程上限",
            "index": "HOST.03",
            "page": "标定补偿",
            "group": "标定补偿",
            "layer": "传感器",
            "section": "在线调整",
            "type": "f32",
            "unit": "N·m",
            "options": Value::Null,
            "integer": false,
            "min": 0.1,
            "max": 10_000.0,
            "value": range_nm,
            "activeValue": range_nm,
            "savedValue": Value::Null,
            "modified": false,
            "requiresDisabled": false,
            "requiresReboot": false,
            "writable": editable,
            "readback": false,
            "preview": preview,
            "hidden": false
        }),
        json!({
            "id": "serial.ld.device_address",
            "name": "设备地址",
            "label": "设备地址",
            "index": "ADDR",
            "page": "通信配置",
            "group": "通信配置",
            "layer": "传感器",
            "section": "只读",
            "type": "u8",
            "unit": "",
            "options": Value::Null,
            "integer": true,
            "min": 1.0,
            "max": 247.0,
            "value": settings.address,
            "activeValue": settings.address,
            "savedValue": Value::Null,
            "modified": false,
            "requiresDisabled": false,
            "requiresReboot": false,
            "writable": false,
            "readback": !preview,
            "preview": preview,
            "hidden": false
        }),
        json!({
            "id": "serial.ld.baud_rate",
            "name": "波特率",
            "label": "波特率",
            "index": "BAUD",
            "page": "通信配置",
            "group": "通信配置",
            "layer": "传感器",
            "section": "只读",
            "type": "u32",
            "unit": "bps",
            "options": Value::Null,
            "integer": true,
            "min": 9600.0,
            "max": 5_000_000.0,
            "value": settings.baud_rate,
            "activeValue": settings.baud_rate,
            "savedValue": Value::Null,
            "modified": false,
            "requiresDisabled": false,
            "requiresReboot": false,
            "writable": false,
            "readback": !preview,
            "preview": preview,
            "hidden": false
        }),
    ]
}

fn ld_diagnostic_profile() -> Value {
    json!({
        "modalTitle": "传感器状态",
        "note": "蓝点触控 LD-FL RS-485 扭矩传感器",
        "faults": [
            { "slot": 0, "category": "通信", "title": "传感器响应超时" },
            { "slot": 1, "category": "量程", "title": "力矩超过设定量程上限" }
        ],
        "drivers": []
    })
}

fn ld_scope_profile() -> Value {
    json!({
        "schema": "rtscope-profile/v1",
        "name": "蓝点力矩传感器 (LD-FL)",
        "axisGroups": {
            "torque": { "title": "力矩 (N·m)" },
            "timing": { "title": "时间 (ms)" },
            "count": { "title": "计数" }
        },
        "channels": [
            {
                "id": "sensor_torque_nm",
                "label": "力矩",
                "group": "测量",
                "unit": "N·m",
                "axisGroup": "torque",
                "defaultVisible": true
            },
            {
                "id": "sensor_raw_torque_nm",
                "label": "原始力矩",
                "group": "测量",
                "unit": "N·m",
                "axisGroup": "torque",
                "defaultVisible": false,
                "dashed": false
            },
            {
                "id": "sensor_frame_interval_ms",
                "label": "帧间隔",
                "group": "通信",
                "unit": "ms",
                "axisGroup": "timing",
                "defaultVisible": false
            },
            {
                "id": "sensor_frame_count",
                "label": "有效帧数",
                "group": "通信",
                "unit": "",
                "axisGroup": "count",
                "defaultVisible": false
            },
            {
                "id": "sensor_checksum_errors",
                "label": "校验错误",
                "group": "通信",
                "unit": "",
                "axisGroup": "count",
                "defaultVisible": false
            },
            {
                "id": "sensor_timeout_count",
                "label": "超时次数",
                "group": "通信",
                "unit": "",
                "axisGroup": "count",
                "defaultVisible": false
            },
            {
                "id": "sensor_streaming",
                "label": "连续上传",
                "group": "采集",
                "unit": "",
                "axisGroup": "count",
                "defaultVisible": false,
                "hidden": true,
                "dashed": true
            }
        ],
        "presetTabs": [
            {
                "id": "sensor-live",
                "title": "力矩实时",
                "kind": "live",
                "channels": ["sensor_torque_nm"],
                "windowSeconds": 5.0,
                "scaleMode": "single"
            }
        ]
    })
}
