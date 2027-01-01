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

pub(in crate::daemon) const CF_TORQUE: u8 = 0x8A;
pub(in crate::daemon) const CF_TEMPERATURE: u8 = 0x92;
pub(in crate::daemon) const CF_ZERO: u8 = 0xBA;
pub(in crate::daemon) const CF_DIAGNOSTICS: u8 = 0x1A;

pub(in crate::daemon) const CMD_START_STREAM: [u8; 11] = [
    0x1F, 0x10, 0x01, 0x9A, 0x00, 0x01, 0x02, 0x00, 0x03, 0x6A, 0xCB,
];
pub(in crate::daemon) const CMD_STOP_STREAM: [u8; 30] = [0xFF; 30];
pub(in crate::daemon) const CMD_ZERO_POS_SAVE: [u8; 5] = [CF_ZERO, 0x00, 0x00, 0x01, 0xBB];
pub(in crate::daemon) const CMD_ZERO_NEG_SAVE: [u8; 5] = [CF_ZERO, 0x00, 0x00, 0x02, 0xB8];
pub(in crate::daemon) const CMD_ZERO_POS_TEMP: [u8; 5] = [CF_ZERO, 0x00, 0x00, 0x03, 0xB9];
pub(in crate::daemon) const CMD_ZERO_NEG_TEMP: [u8; 5] = [CF_ZERO, 0x00, 0x00, 0x04, 0xBE];

const STARTUP_GRACE: Duration = Duration::from_millis(1200);
const STREAM_TIMEOUT: Duration = Duration::from_millis(250);
const STREAM_RETRY_INTERVAL: Duration = Duration::from_millis(300);

pub(in crate::daemon) fn xor8(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |acc, &b| acc ^ b)
}

pub(in crate::daemon) fn decode_torque_i24_nm(df0: u8, df1: u8, df2: u8) -> f64 {
    let raw = u32::from(df0) | (u32::from(df1) << 8) | (u32::from(df2) << 16);
    let signed = if (raw & 0x0080_0000) != 0 {
        (raw as i32) - 0x0100_0000
    } else {
        raw as i32
    };
    f64::from(signed) * 0.01
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::daemon) enum SmhEvent {
    Torque { status: u8, torque_nm: f64 },
    Temperature { temp_c: f64 },
    Diagnostic { status: u8, diag_byte: u8 },
    ChecksumError,
}

#[derive(Default)]
pub(in crate::daemon) struct SmhParser {
    buf: Vec<u8>,
    pub(in crate::daemon) accept_temperature: bool,
    pub(in crate::daemon) accept_diagnostic: bool,
}

impl SmhParser {
    pub(in crate::daemon) fn clear(&mut self) {
        self.buf.clear();
    }

    fn accepted_header(&self, byte: u8) -> bool {
        byte == CF_TORQUE
            || (self.accept_temperature && byte == CF_TEMPERATURE)
            || (self.accept_diagnostic && byte == CF_DIAGNOSTICS)
    }

    pub(in crate::daemon) fn feed(&mut self, bytes: &[u8]) -> Vec<SmhEvent> {
        self.buf.extend_from_slice(bytes);
        let mut events = Vec::new();
        let mut cursor = 0usize;
        while cursor < self.buf.len() {
            while cursor < self.buf.len() {
                if self.accepted_header(self.buf[cursor]) {
                    break;
                }
                cursor += 1;
            }
            if cursor >= self.buf.len() {
                break;
            }
            let rem = &self.buf[cursor..];
            let head = rem[0];
            let frame_len = match head {
                CF_TORQUE => 6usize,
                CF_TEMPERATURE => 3usize,
                CF_DIAGNOSTICS => 9usize,
                _ => {
                    cursor += 1;
                    continue;
                }
            };
            if rem.len() < frame_len {
                break;
            }
            let valid = xor8(&rem[..frame_len - 1]) == rem[frame_len - 1]
                && (head != CF_DIAGNOSTICS || rem[5] == 0x11);
            if !valid {
                cursor += 1;
                events.push(SmhEvent::ChecksumError);
                continue;
            }
            match head {
                CF_TORQUE => {
                    let status = rem[1];
                    let torque_nm = decode_torque_i24_nm(rem[2], rem[3], rem[4]);
                    events.push(SmhEvent::Torque { status, torque_nm });
                }
                CF_TEMPERATURE => {
                    let temp_c = f64::from(rem[1] as i8);
                    events.push(SmhEvent::Temperature { temp_c });
                }
                CF_DIAGNOSTICS => {
                    events.push(SmhEvent::Diagnostic {
                        status: rem[1],
                        diag_byte: rem[7],
                    });
                }
                _ => {}
            }
            cursor += frame_len;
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

fn descriptor_ref() -> &'static DeviceDescriptor {
    CATALOG
        .iter()
        .find(|d| d.id == "smh_torque")
        .unwrap_or(&CATALOG[0])
}

pub(in crate::daemon) struct SmhTorqueDevice {
    settings: ExternalDeviceSettings,
    stream: Box<dyn SerialStream>,
    parser: SmhParser,
    pending_events: VecDeque<SmhEvent>,
    started_at: Instant,
    continuous_upload: bool,
    poll_hz: f64,
    zero_offset_nm: f64,
    scale_factor: f64,
    range_nm: f64,
    have_sample: bool,
    raw_torque_nm: f64,
    torque_nm: f64,
    temperature_c: Option<f64>,
    status_byte: u8,
    diag_byte: u8,
    diag_valid: bool,
    valid_frames: u64,
    checksum_errors: u64,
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

impl SmhTorqueDevice {
    pub(in crate::daemon) fn probe_stream(
        stream: &mut dyn SerialStream,
        timeout: Duration,
    ) -> bool {
        let _ = stream.clear_buffers();
        if stream.write_all(&CMD_START_STREAM).is_err() {
            return false;
        }
        let mut parser = SmhParser::default();
        let mut buf = [0u8; 256];
        let started = Instant::now();
        let mut detected = false;
        while started.elapsed() < timeout {
            if let Ok(n) = stream.read_available(&mut buf)
                && n > 0
            {
                for ev in parser.feed(&buf[..n]) {
                    if matches!(
                        ev,
                        SmhEvent::Torque { .. }
                            | SmhEvent::Temperature { .. }
                            | SmhEvent::Diagnostic { .. }
                    ) {
                        detected = true;
                        break;
                    }
                }
                if detected {
                    break;
                }
            }
            thread::sleep(Duration::from_millis(3));
        }
        let _ = stream.write_all(&CMD_STOP_STREAM);
        detected
    }

    pub(in crate::daemon) fn connect(
        settings: ExternalDeviceSettings,
        mut stream: Box<dyn SerialStream>,
    ) -> Result<Self, String> {
        let _ = stream.clear_buffers();
        stream.write_all(&CMD_START_STREAM)?;
        let now = Instant::now();
        Ok(Self {
            settings,
            stream,
            parser: SmhParser::default(),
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
            temperature_c: None,
            status_byte: 0,
            diag_byte: 0,
            diag_valid: false,
            valid_frames: 0,
            checksum_errors: 0,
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

    fn apply_raw_torque(&mut self, status: u8, raw_nm: f64, now: Instant) {
        if let Some(prev) = self.last_sample_at {
            let dt_ms = prev.elapsed().as_secs_f64() * 1000.0;
            if dt_ms.is_finite() && dt_ms > 0.0 && dt_ms < 5000.0 {
                self.frame_interval_ms = dt_ms;
            }
        }
        self.status_byte = status;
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

    fn has_device_fault(&self) -> bool {
        self.status_byte != 0 || (self.diag_valid && (self.diag_byte & 0xFE) != 0)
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

    fn stop_stream_quietly(&mut self) -> Result<(), String> {
        self.stream.write_all(&CMD_STOP_STREAM)?;
        thread::sleep(Duration::from_millis(8));
        let _ = self.stream.clear_buffers();
        self.parser.clear();
        self.pending_events.clear();
        Ok(())
    }

    fn set_streaming_live(&mut self, enable: bool) -> Result<String, String> {
        if enable {
            self.parser.accept_temperature = false;
            self.parser.accept_diagnostic = false;
            let _ = self.stream.clear_buffers();
            self.parser.clear();
            self.pending_events.clear();
            self.stream.write_all(&CMD_START_STREAM)?;
            self.continuous_upload = true;
            self.last_start_cmd_at = Instant::now();
            self.sdo_generation = self.sdo_generation.wrapping_add(1);
            Ok("已启动 1000 Hz 连续扭矩上报".into())
        } else {
            self.stop_stream_quietly()?;
            self.continuous_upload = false;
            self.timed_out = false;
            self.sdo_generation = self.sdo_generation.wrapping_add(1);
            Ok("已取消 1000 Hz 连续扭矩上报".into())
        }
    }

    fn single_read_live(&mut self) -> Result<ActionResult, String> {
        let resume = self.continuous_upload;
        if resume {
            self.stop_stream_quietly()?;
        }
        self.parser.accept_temperature = false;
        self.parser.accept_diagnostic = false;
        let started = Instant::now();
        let mut last_send = started;
        self.stream.write_all(&[CF_TORQUE])?;
        let mut got = None;
        while started.elapsed() < Duration::from_millis(200) {
            self.read_into_queue()?;
            while let Some(ev) = self.pending_events.pop_front() {
                if let SmhEvent::Torque { status, torque_nm } = ev {
                    let now = Instant::now();
                    self.apply_raw_torque(status, torque_nm, now);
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
            if last_send.elapsed() >= Duration::from_millis(70) {
                self.stream.write_all(&[CF_TORQUE])?;
                last_send = Instant::now();
            }
            thread::sleep(Duration::from_millis(2));
        }
        if resume {
            let _ = self.stream.write_all(&CMD_START_STREAM);
            self.last_start_cmd_at = Instant::now();
        }
        let sample = got.ok_or_else(|| "单次读取超时, 未收到 0x8A 力矩回复帧".to_owned())?;
        Ok(ActionResult {
            message: format!("单次读取力矩: {:.2} N·m", self.torque_nm),
            samples: vec![sample],
        })
    }

    fn read_temperature_live(&mut self) -> Result<ActionResult, String> {
        let resume = self.continuous_upload;
        if resume {
            self.stop_stream_quietly()?;
        }
        self.parser.accept_temperature = true;
        self.parser.accept_diagnostic = false;
        let started = Instant::now();
        let mut last_send = started;
        let mut temp_res = None;
        let write_err = self.stream.write_all(&[CF_TEMPERATURE]);
        if write_err.is_ok() {
            while started.elapsed() < Duration::from_millis(200) {
                if self.read_into_queue().is_err() {
                    break;
                }
                while let Some(ev) = self.pending_events.pop_front() {
                    if let SmhEvent::Temperature { temp_c } = ev {
                        self.temperature_c = Some(temp_c);
                        temp_res = Some(temp_c);
                        break;
                    }
                }
                if temp_res.is_some() {
                    break;
                }
                if last_send.elapsed() >= Duration::from_millis(70) {
                    let _ = self.stream.write_all(&[CF_TEMPERATURE]);
                    last_send = Instant::now();
                }
                thread::sleep(Duration::from_millis(2));
            }
        }
        self.parser.accept_temperature = false;
        if resume {
            let _ = self.stream.write_all(&CMD_START_STREAM);
            self.last_start_cmd_at = Instant::now();
        }
        write_err?;
        let temp_c = temp_res.ok_or_else(|| "读取温度超时, 未收到 0x92 回复帧".to_owned())?;
        let t_s = self
            .started_at
            .elapsed()
            .as_secs_f64()
            .max(self.last_sample_t_s + 1e-6);
        self.last_sample_t_s = t_s;
        Ok(ActionResult {
            message: format!("传感器温度: {temp_c:.0} °C"),
            samples: vec![self.build_sample(t_s)],
        })
    }

    fn read_diagnostics_live(&mut self) -> Result<ActionResult, String> {
        let resume = self.continuous_upload;
        if resume {
            self.stop_stream_quietly()?;
        }
        self.parser.accept_temperature = false;
        self.parser.accept_diagnostic = true;
        let started = Instant::now();
        let mut last_send = started;
        let mut diag_res = None;
        let write_err = self.stream.write_all(&[CF_DIAGNOSTICS]);
        if write_err.is_ok() {
            while started.elapsed() < Duration::from_millis(200) {
                if self.read_into_queue().is_err() {
                    break;
                }
                while let Some(ev) = self.pending_events.pop_front() {
                    if let SmhEvent::Diagnostic { status, diag_byte } = ev {
                        self.status_byte = status;
                        self.diag_byte = diag_byte;
                        self.diag_valid = true;
                        diag_res = Some((status, diag_byte));
                        break;
                    }
                }
                if diag_res.is_some() {
                    break;
                }
                if last_send.elapsed() >= Duration::from_millis(70) {
                    let _ = self.stream.write_all(&[CF_DIAGNOSTICS]);
                    last_send = Instant::now();
                }
                thread::sleep(Duration::from_millis(2));
            }
        }
        self.parser.accept_diagnostic = false;
        if resume {
            let _ = self.stream.write_all(&CMD_START_STREAM);
            self.last_start_cmd_at = Instant::now();
        }
        write_err?;
        let (sf, diag) = diag_res.ok_or_else(|| "读取诊断超时, 未收到 0x1A 回复帧".to_owned())?;
        let msg = if sf == 0 && (diag & 0xFE) == 0 {
            format!("传感器自检正常 (SF=0x{sf:02X}, DIAG=0x{diag:02X})")
        } else {
            format!("传感器存在诊断异常 (SF=0x{sf:02X}, DIAG=0x{diag:02X})")
        };
        Ok(ActionResult {
            message: msg,
            samples: Vec::new(),
        })
    }

    fn send_zero_command(&mut self, cmd: &[u8; 5], label: &str) -> Result<ActionResult, String> {
        let resume = self.continuous_upload;
        if resume {
            self.stop_stream_quietly()?;
        }
        let write_res = self.stream.write_all(cmd);
        thread::sleep(Duration::from_millis(20));
        let _ = self.stream.clear_buffers();
        self.parser.clear();
        self.pending_events.clear();
        if resume {
            let _ = self.stream.write_all(&CMD_START_STREAM);
            self.last_start_cmd_at = Instant::now();
        }
        write_res?;
        self.zero_offset_nm = 0.0;
        self.sdo_generation = self.sdo_generation.wrapping_add(1);
        Ok(ActionResult {
            message: format!("已发送{label}指令"),
            samples: Vec::new(),
        })
    }
}

impl ExternalDevice for SmhTorqueDevice {
    fn descriptor(&self) -> &'static DeviceDescriptor {
        descriptor_ref()
    }

    fn connection_summary(&self) -> String {
        format!(
            "Serial · {} · {} bps · 三木禾 SMH",
            self.settings.port, self.settings.baud_rate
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
                SmhEvent::Torque { status, torque_nm } => {
                    torque_readings.push((status, torque_nm));
                }
                SmhEvent::Temperature { temp_c } => {
                    self.temperature_c = Some(temp_c);
                }
                SmhEvent::Diagnostic { status, diag_byte } => {
                    self.status_byte = status;
                    self.diag_byte = diag_byte;
                    self.diag_valid = true;
                }
                SmhEvent::ChecksumError => {
                    if self.have_sample || self.started_at.elapsed() >= STARTUP_GRACE {
                        self.checksum_errors = self.checksum_errors.saturating_add(1);
                    }
                }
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
            for (idx, (status, raw_nm)) in torque_readings.into_iter().enumerate() {
                self.apply_raw_torque(status, raw_nm, now);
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
                        format!("三木禾力矩传感器响应超时 (串口 {})", self.settings.port),
                    ));
                }
                if now.saturating_duration_since(self.last_start_cmd_at) >= STREAM_RETRY_INTERVAL {
                    if let Err(err) = self.stream.write_all(&CMD_START_STREAM) {
                        out.disconnected = Some(err);
                        return out;
                    }
                    self.last_start_cmd_at = now;
                }
            }
        } else if self.poll_hz > 0.0 {
            let interval = Duration::from_secs_f64((1.0 / self.poll_hz).clamp(0.005, 5.0));
            if now.saturating_duration_since(self.last_poll_at) >= interval {
                if let Err(err) = self.stream.write_all(&[CF_TORQUE]) {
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
            let _ = self.stream.write_all(&CMD_STOP_STREAM);
        }
    }

    fn txpdo_entries(&self) -> Vec<Value> {
        smh_txpdo_entries()
    }

    fn rxpdo_entries(&self) -> Vec<Value> {
        smh_rxpdo_entries()
    }

    fn host_command_entries(&self) -> Vec<Value> {
        smh_rxpdo_entries()
    }

    fn txpdo_values(&self) -> BTreeMap<String, f64> {
        let mut map = BTreeMap::new();
        if self.have_sample {
            map.insert("sensor_torque_nm".into(), self.torque_nm);
            map.insert("sensor_raw_torque_nm".into(), self.raw_torque_nm);
            map.insert("sensor_status_byte".into(), f64::from(self.status_byte));
            map.insert("sensor_frame_interval_ms".into(), self.frame_interval_ms);
        }
        if let Some(temp_c) = self.temperature_c {
            map.insert("sensor_temperature_c".into(), temp_c);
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
        smh_sdo_entries(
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
        let _ = self.read_temperature_live();
        self.sdo_generation = self.sdo_generation.wrapping_add(1);
        Ok("已刷新三木禾力矩传感器参数".into())
    }

    fn write_sdo(&mut self, key: &str, value: &Value) -> Result<String, String> {
        let num = value
            .as_f64()
            .or_else(|| value.as_bool().map(|b| if b { 1.0 } else { 0.0 }))
            .or_else(|| value.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
            .filter(|v| v.is_finite())
            .ok_or_else(|| "参数须为有效数值".to_owned())?;
        match key {
            "serial.smh.continuous_upload" => self.set_streaming_live(num != 0.0),
            "serial.smh.poll_hz" => {
                if !(0.0..=200.0).contains(&num) {
                    return Err("单次轮询频率超出范围 [0, 200] Hz".into());
                }
                self.poll_hz = num;
                self.last_poll_at = Instant::now();
                self.sdo_generation = self.sdo_generation.wrapping_add(1);
                Ok(format!("已更新单次轮询频率: {num:.1} Hz"))
            }
            "serial.smh.zero_offset_nm" => {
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
            "serial.smh.scale_factor" => {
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
            "serial.smh.range_nm" => {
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
            "read_temperature" => self.read_temperature_live(),
            "read_diagnostics" => self.read_diagnostics_live(),
            "zero_pos_save" => self.send_zero_command(&CMD_ZERO_POS_SAVE, "正向清零并保存"),
            "zero_neg_save" => self.send_zero_command(&CMD_ZERO_NEG_SAVE, "负向清零并保存"),
            "zero_pos_temp" => self.send_zero_command(&CMD_ZERO_POS_TEMP, "正向清零 (不保存)"),
            "zero_neg_temp" => self.send_zero_command(&CMD_ZERO_NEG_TEMP, "负向清零 (不保存)"),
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
        let fault = self.has_device_fault();
        let torque_tone = if !self.have_sample {
            "muted"
        } else if overload || fault {
            "danger"
        } else if self.timed_out {
            "warning"
        } else {
            "normal"
        };
        let state_badge = if fault {
            ("传感器异常", "danger")
        } else if overload {
            ("超量程", "danger")
        } else if self.timed_out {
            ("通信超时", "warning")
        } else if self.continuous_upload && self.have_sample {
            ("连续采集", "success")
        } else if self.continuous_upload {
            ("等待数据", "info")
        } else {
            ("单次待机", "info")
        };
        json!({
            "kind": "sensor",
            "deviceId": "smh_torque",
            "title": "三木禾力矩传感器",
            "subtitle": format!(
                "SMH 多摩川 · {} · {} bps",
                self.settings.port, self.settings.baud_rate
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
                    "decimals": 2,
                    "unit": "N·m",
                    "primary": true,
                    "tone": torque_tone,
                    "rangeText": format!("±{:.0} N·m", self.range_nm)
                },
                {
                    "id": "sensor_raw_torque_nm",
                    "label": "原始力矩",
                    "value": if self.have_sample { json!(self.raw_torque_nm) } else { Value::Null },
                    "decimals": 2,
                    "unit": "N·m",
                    "primary": false,
                    "tone": "normal"
                },
                {
                    "id": "sensor_temperature_c",
                    "label": "传感器温度",
                    "value": self.temperature_c.map(|v| json!(v)).unwrap_or(Value::Null),
                    "decimals": 0,
                    "unit": "°C",
                    "primary": false,
                    "tone": "normal"
                }
            ],
            "actions": [
                {
                    "id": "toggle_stream",
                    "label": if self.continuous_upload { "停止上报" } else { "启动上报" },
                    "icon": if self.continuous_upload { "pause" } else { "play" },
                    "tone": "primary",
                    "disabled": false,
                    "tooltip": "发送 1000 Hz 连续上报指令或 30 字节 0xFF 取消连续上报"
                },
                {
                    "id": "single_read",
                    "label": "单次读取",
                    "icon": "refresh",
                    "tone": "outline",
                    "disabled": false,
                    "tooltip": "发送 0x8A 命令读取一帧力矩数据"
                },
                {
                    "id": "read_temperature",
                    "label": "读取温度",
                    "icon": "thermometer",
                    "tone": "outline",
                    "disabled": false,
                    "tooltip": "发送 0x92 命令读取传感器温度"
                },
                {
                    "id": "read_diagnostics",
                    "label": "读取诊断",
                    "icon": "shield",
                    "tone": "outline",
                    "disabled": false,
                    "tooltip": "发送 0x1A 命令查询传感器内部硬件诊断状态"
                },
                {
                    "id": "zero_pos_save",
                    "label": "正向清零 (保存)",
                    "icon": "target",
                    "tone": "outline",
                    "disabled": false,
                    "tooltip": "发送 BA 00 00 01 BB, 设当前 AD 值为正向零位并保存"
                },
                {
                    "id": "zero_neg_save",
                    "label": "负向清零 (保存)",
                    "icon": "target",
                    "tone": "outline",
                    "disabled": false,
                    "tooltip": "发送 BA 00 00 02 B8, 设当前 AD 值为负向零位并保存"
                },
                {
                    "id": "zero_pos_temp",
                    "label": "正向清零 (临时)",
                    "icon": "target",
                    "tone": "subtle",
                    "disabled": false,
                    "tooltip": "发送 BA 00 00 03 B9, 设当前 AD 值为正向零位不保存"
                },
                {
                    "id": "zero_neg_temp",
                    "label": "负向清零 (临时)",
                    "icon": "target",
                    "tone": "subtle",
                    "disabled": false,
                    "tooltip": "发送 BA 00 00 04 BE, 设当前 AD 值为负向零位不保存"
                },
                {
                    "id": "soft_zero",
                    "label": "软件归零",
                    "icon": "sliders",
                    "tone": "subtle",
                    "disabled": !self.have_sample,
                    "tooltip": "将当前原始力矩记为上位机软件零偏"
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
                    "label": "状态字节 SF",
                    "value": if self.have_sample {
                        format!("0x{:02X}", self.status_byte)
                    } else {
                        "-".into()
                    },
                    "problem": self.status_byte != 0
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
        if self.status_byte != 0 {
            fault_words[0] |= 1u32 << 2;
        }
        if self.diag_valid {
            for bit in 1..=7u32 {
                if (self.diag_byte & (1u8 << bit)) != 0 {
                    fault_words[0] |= 1u32 << (bit + 2);
                }
            }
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
        smh_diagnostic_profile()
    }

    fn diagnostics_snapshot(&self) -> Value {
        json!({
            "supported": true,
            "stale": self.timed_out,
            "sample": Value::Null
        })
    }

    fn scope_profile(&self) -> Value {
        smh_scope_profile()
    }

    fn poll_interval(&self) -> Duration {
        Duration::from_millis(2)
    }
}

pub(in crate::daemon) fn preview(settings: &ExternalDeviceSettings) -> ExternalDevicePreview {
    let desc = descriptor_ref();
    let port_label = if settings.port.trim().is_empty() {
        "未选择串口"
    } else {
        settings.port.as_str()
    };
    ExternalDevicePreview {
        capabilities: capabilities_json(desc),
        txpdo_entries: smh_txpdo_entries(),
        rxpdo_entries: smh_rxpdo_entries(),
        host_command_entries: smh_rxpdo_entries(),
        sdo_entries: smh_sdo_entries(settings, true, 0.0, 0.0, 1.0, 50.0, true),
        panel: json!({
            "kind": "sensor",
            "deviceId": "smh_torque",
            "title": "三木禾力矩传感器",
            "subtitle": format!("SMH 多摩川 · {} · {} bps", port_label, settings.baud_rate),
            "connected": false,
            "streaming": false,
            "badgeLabel": "未连接",
            "badgeTone": "neutral",
            "readouts": [
                {
                    "id": "sensor_torque_nm",
                    "label": "当前力矩",
                    "value": Value::Null,
                    "decimals": 2,
                    "unit": "N·m",
                    "primary": true,
                    "tone": "muted",
                    "rangeText": "±50 N·m"
                },
                {
                    "id": "sensor_raw_torque_nm",
                    "label": "原始力矩",
                    "value": Value::Null,
                    "decimals": 2,
                    "unit": "N·m",
                    "primary": false,
                    "tone": "muted"
                },
                {
                    "id": "sensor_temperature_c",
                    "label": "传感器温度",
                    "value": Value::Null,
                    "decimals": 0,
                    "unit": "°C",
                    "primary": false,
                    "tone": "muted"
                }
            ],
            "actions": [
                { "id": "toggle_stream", "label": "启动上报", "icon": "play", "tone": "primary", "disabled": true },
                { "id": "single_read", "label": "单次读取", "icon": "refresh", "tone": "outline", "disabled": true },
                { "id": "read_temperature", "label": "读取温度", "icon": "thermometer", "tone": "outline", "disabled": true },
                { "id": "zero_pos_save", "label": "正向清零 (保存)", "icon": "target", "tone": "outline", "disabled": true }
            ],
            "metrics": []
        }),
        diagnostic_profile: smh_diagnostic_profile(),
        status_summary: json!({
            "state": "disconnected",
            "deviceKind": "sensor",
            "faultBits": 0,
            "warningBits": 0,
            "faultWords": [0, 0, 0, 0, 0],
            "warningWords": [0, 0, 0, 0, 0],
            "errorCode": 0
        }),
        scope_profile: smh_scope_profile(),
    }
}

fn smh_txpdo_entries() -> Vec<Value> {
    vec![
        json!({
            "id": "sensor_torque_nm",
            "label": "力矩",
            "group": "测量",
            "type": "f32",
            "unit": "N·m",
            "binding": "RS485 0x8A"
        }),
        json!({
            "id": "sensor_raw_torque_nm",
            "label": "原始力矩",
            "group": "测量",
            "type": "f32",
            "unit": "N·m",
            "binding": "RS485 0x8A raw"
        }),
        json!({
            "id": "sensor_temperature_c",
            "label": "传感器温度",
            "group": "温度",
            "type": "i8",
            "unit": "°C",
            "binding": "RS485 0x92"
        }),
        json!({
            "id": "sensor_status_byte",
            "label": "状态字节 SF",
            "group": "状态",
            "type": "u8",
            "unit": "",
            "format": "hex",
            "binding": "RS485 0x8A SF"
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

fn smh_rxpdo_entries() -> Vec<Value> {
    vec![json!({
        "id": "sensor_streaming",
        "label": "1000 Hz 连续上报",
        "group": "采集",
        "type": "u8",
        "unit": "",
        "options": { "0": "停止", "1": "上报中" },
        "binding": "RS485 0x1F10"
    })]
}

fn smh_sdo_entries(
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
            "id": "serial.smh.continuous_upload",
            "name": "1000 Hz 连续上报",
            "label": "1000 Hz 连续上报",
            "index": "0x1F10",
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
            "id": "serial.smh.poll_hz",
            "name": "单次轮询频率 (0x8A)",
            "label": "单次轮询频率",
            "index": "0x8A",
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
            "id": "serial.smh.zero_offset_nm",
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
            "id": "serial.smh.scale_factor",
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
            "id": "serial.smh.range_nm",
            "name": "量程上限 (25 / 50 / 70)",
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
            "id": "serial.smh.baud_rate",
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

fn smh_diagnostic_profile() -> Value {
    json!({
        "modalTitle": "传感器状态",
        "note": "三木禾 / 众辰多摩川 RS-485 扭矩传感器 (2.5 Mbps)",
        "faults": [
            { "slot": 0, "category": "通信", "title": "传感器响应超时" },
            { "slot": 1, "category": "量程", "title": "力矩超过设定量程上限" },
            { "slot": 2, "category": "硬件", "title": "传感器状态字节异常 (SF != 0)" },
            { "slot": 3, "category": "硬件", "title": "传感器过热" },
            { "slot": 4, "category": "硬件", "title": "传感器内部 CRC 校验错误" },
            { "slot": 5, "category": "硬件", "title": "VIN 与 GND 短路" },
            { "slot": 6, "category": "硬件", "title": "VIN 开路或与 VREF 短路" },
            { "slot": 7, "category": "硬件", "title": "VIP 与 GND 短路" },
            { "slot": 8, "category": "硬件", "title": "VIP 开路或与 VREF 短路" },
            { "slot": 9, "category": "硬件", "title": "传感器内部通信中断" }
        ],
        "drivers": []
    })
}

fn smh_scope_profile() -> Value {
    json!({
        "schema": "rtscope-profile/v1",
        "name": "三木禾力矩传感器 (SMH)",
        "axisGroups": {
            "torque": { "title": "力矩 (N·m)" },
            "temperature": { "title": "温度 (°C)" },
            "timing": { "title": "时间 (ms)" },
            "count": { "title": "计数 / 状态" }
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
                "id": "sensor_streaming",
                "label": "1000 Hz 连续上报",
                "group": "采集",
                "unit": "",
                "axisGroup": "count",
                "defaultVisible": false,
                "hidden": true,
                "dashed": true
            },
            {
                "id": "sensor_temperature_c",
                "label": "传感器温度",
                "group": "温度",
                "unit": "°C",
                "axisGroup": "temperature",
                "defaultVisible": false
            },
            {
                "id": "sensor_status_byte",
                "label": "状态字节 SF",
                "group": "状态",
                "unit": "",
                "axisGroup": "count",
                "defaultVisible": false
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
