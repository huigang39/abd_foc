use super::*;
use crate::serial::{SerialConfig, SerialParity, SerialPort, SerialStopBits, SerialStream};
use crate::ts1000::{
    DEFAULT_ADS_NET_ID, DEFAULT_ADS_PORT, DutSafetySnapshot, ZhifangControlMode,
    ZhifangCylinderState, ZhifangRig, ZhifangStatusSnapshot,
};
use std::sync::RwLock;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::daemon) struct ZhifangScopeTelemetry {
    pub mask: u8,
    pub position_deg: f64,
    pub speed_rpm: f64,
    pub torque_nm: f64,
    pub target_pos_deg: f64,
    pub target_spd_rpm: f64,
    pub target_torq_nm: f64,
    pub load_enabled: f64,
    pub cylinder_locked: f64,
}

impl ZhifangScopeTelemetry {
    pub fn from_snapshot(snap: &ZhifangStatusSnapshot) -> Option<Self> {
        if !snap.connected {
            return None;
        }
        let fb = snap.feedback.as_ref()?;
        let mut mask = 0x01u8;
        if snap.position_read_available {
            mask |= 0x02;
        }
        if snap.position_write_available {
            mask |= 0x04;
        }
        let cyl_locked =
            fb.cylinder_commanded_lock || fb.cylinder_state == ZhifangCylinderState::Locked;
        Some(Self {
            mask,
            position_deg: fb.position_deg.unwrap_or(f64::NAN),
            speed_rpm: fb.speed_rpm,
            torque_nm: fb.torque_nm,
            target_pos_deg: fb.target_pos_deg.unwrap_or(0.0),
            target_spd_rpm: fb.target_spd_rpm.unwrap_or(0.0),
            target_torq_nm: fb.target_torq_nm.unwrap_or(0.0),
            load_enabled: if fb.load_running { 1.0 } else { 0.0 },
            cylinder_locked: if cyl_locked { 1.0 } else { 0.0 },
        })
    }

    pub fn append_values(&self, out: &mut Vec<f64>) {
        if (self.mask & 0x01) == 0 {
            return;
        }
        if (self.mask & 0x02) != 0 {
            out.push(self.position_deg);
        }
        out.push(self.speed_rpm);
        out.push(self.torque_nm);
        if (self.mask & 0x04) != 0 {
            out.push(self.target_pos_deg);
        }
        out.push(self.target_spd_rpm);
        out.push(self.target_torq_nm);
        out.push(self.load_enabled);
        out.push(self.cylinder_locked);
    }
}

pub(in crate::daemon) fn zhifang_channels_for_mask(mask: u8) -> Vec<(&'static str, &'static str)> {
    if (mask & 0x01) == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(8);
    if (mask & 0x02) != 0 {
        out.push(("zhifang_position_deg", "deg"));
    }
    out.push(("zhifang_speed_rpm", "rpm"));
    out.push(("zhifang_torque_nm", "N·m"));
    if (mask & 0x04) != 0 {
        out.push(("zhifang_target_pos_deg", "deg"));
    }
    out.push(("zhifang_target_spd_rpm", "rpm"));
    out.push(("zhifang_target_torq_nm", "N·m"));
    out.push(("zhifang_load_enabled", ""));
    out.push(("zhifang_cylinder_locked", ""));
    out
}

pub(in crate::daemon) fn zhifang_channel_meta(
    key: &str,
) -> Option<rt_shared::contracts::SampleChannelMeta> {
    let (label, unit, color, axis_group, dashed) = match key {
        "zhifang_position_deg" => ("台架位置", "deg", "#0284c7", "position", false),
        "zhifang_speed_rpm" => ("台架速度", "rpm", "#059669", "velocity", false),
        "zhifang_torque_nm" => ("台架力矩", "N·m", "#d97706", "torque", false),
        "zhifang_target_pos_deg" => ("台架目标位置", "deg", "#38bdf8", "position", true),
        "zhifang_target_spd_rpm" => ("台架目标速度", "rpm", "#34d399", "velocity", true),
        "zhifang_target_torq_nm" => ("台架目标力矩", "N·m", "#fbbf24", "torque", true),
        "zhifang_load_enabled" => ("台架负载使能", "", "#6366f1", "state", false),
        "zhifang_cylinder_locked" => ("台架气缸锁死", "", "#ef4444", "state", false),
        _ => return None,
    };
    Some(rt_shared::contracts::SampleChannelMeta {
        name: key.to_owned(),
        unit: unit.to_owned(),
        label: Some(label.to_owned()),
        group: Some("志方台架".to_owned()),
        color: Some(color.to_owned()),
        axis_group: Some(axis_group.to_owned()),
        dashed: Some(dashed),
    })
}

pub(in crate::daemon) fn zhifang_channel_unit(key: &str) -> Option<&'static str> {
    match key {
        "zhifang_position_deg" | "zhifang_target_pos_deg" => Some("deg"),
        "zhifang_speed_rpm" | "zhifang_target_spd_rpm" => Some("rpm"),
        "zhifang_torque_nm" | "zhifang_target_torq_nm" => Some("N·m"),
        "zhifang_load_enabled" | "zhifang_cylinder_locked" => Some(""),
        _ => None,
    }
}

pub(in crate::daemon) fn store_zhifang_scope(
    slot: &RwLock<Option<ZhifangScopeTelemetry>>,
    snap: &ZhifangStatusSnapshot,
) {
    if let Ok(mut w) = slot.write() {
        *w = ZhifangScopeTelemetry::from_snapshot(snap);
    }
}

pub(in crate::daemon) struct BenchRigController {
    pub(in crate::daemon) zhifang: Arc<Mutex<ZhifangRig>>,
    pub(in crate::daemon) zhifang_scope: Arc<RwLock<Option<ZhifangScopeTelemetry>>>,
    ads_net_id: String,
    ads_port: u16,
    load_mode: String,
    companion_transport: String,
    companion_endpoint: String,
    companion_torque_sign: f64,
    companion_armed: bool,
    dyno_stream: Option<Box<dyn SerialStream>>,
    dyno_slave_addr: u8,
    dyno_reg_setpoint: u16,
    dyno_scale_per_nm: f64,
    torque_source: String,
    torque_stream: Option<Box<dyn SerialStream>>,
    torque_external_dev: Option<Box<dyn external_device::ExternalDevice>>,
    torque_slave_addr: u8,
    torque_protocol: String,
    torque_sign: f64,
    power_source: String,
    power_stream: Option<Box<dyn SerialStream>>,
    power_slave_addr: u8,
    reducer_ratio: f64,
    pole_pairs: f64,
    phase_r_ohm: f64,
    flux_wb: f64,
    nominal_bus_v: f64,
    commanded_load_nm: f64,
}

impl Default for BenchRigController {
    fn default() -> Self {
        Self {
            zhifang: Arc::new(Mutex::new(ZhifangRig::default())),
            zhifang_scope: Arc::new(RwLock::new(None)),
            ads_net_id: DEFAULT_ADS_NET_ID.into(),
            ads_port: DEFAULT_ADS_PORT,
            load_mode: "dual_motor".into(),
            companion_transport: "virtual".into(),
            companion_endpoint: String::new(),
            companion_torque_sign: -1.0,
            companion_armed: false,
            dyno_stream: None,
            dyno_slave_addr: 1,
            dyno_reg_setpoint: 0,
            dyno_scale_per_nm: 100.0,
            torque_source: "builtin".into(),
            torque_stream: None,
            torque_external_dev: None,
            torque_slave_addr: 1,
            torque_protocol: "modbus".into(),
            torque_sign: 1.0,
            power_source: "board_estimate".into(),
            power_stream: None,
            power_slave_addr: 2,
            reducer_ratio: 36.0,
            pole_pairs: 10.0,
            phase_r_ohm: 0.15,
            flux_wb: 0.008,
            nominal_bus_v: 48.0,
            commanded_load_nm: 0.0,
        }
    }
}

pub(in crate::daemon) fn modbus_crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &byte in data {
        crc ^= u16::from(byte);
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xA001;
            } else {
                crc >>= 1;
            }
        }
    }
    crc
}

pub(in crate::daemon) fn build_modbus_write_single(addr: u8, reg: u16, value: u16) -> [u8; 8] {
    let mut frame = [
        addr,
        0x06,
        (reg >> 8) as u8,
        (reg & 0xFF) as u8,
        (value >> 8) as u8,
        (value & 0xFF) as u8,
        0,
        0,
    ];
    let crc = modbus_crc16(&frame[..6]);
    frame[6] = (crc & 0xFF) as u8;
    frame[7] = (crc >> 8) as u8;
    frame
}

pub(in crate::daemon) fn build_modbus_read_holding(
    addr: u8,
    start_reg: u16,
    count: u16,
) -> [u8; 8] {
    let mut frame = [
        addr,
        0x03,
        (start_reg >> 8) as u8,
        (start_reg & 0xFF) as u8,
        (count >> 8) as u8,
        (count & 0xFF) as u8,
        0,
        0,
    ];
    let crc = modbus_crc16(&frame[..6]);
    frame[6] = (crc & 0xFF) as u8;
    frame[7] = (crc >> 8) as u8;
    frame
}

fn read_serial_frame(
    stream: &mut dyn SerialStream,
    expected_min: usize,
    timeout: Duration,
) -> Result<Vec<u8>, String> {
    let deadline = Instant::now() + timeout;
    let mut out = Vec::with_capacity(expected_min + 8);
    let mut chunk = [0u8; 64];
    loop {
        let n = stream.read_available(&mut chunk)?;
        if n > 0 {
            out.extend_from_slice(&chunk[..n]);
            if out.len() >= expected_min {
                return Ok(out);
            }
        }
        if Instant::now() >= deadline {
            break;
        }
        thread::sleep(Duration::from_millis(4));
    }
    Err(format!(
        "串口仪器响应超时 (收到 {}/{} 字节)",
        out.len(),
        expected_min
    ))
}

pub(in crate::daemon) fn query_dyn200_stream(
    stream: &mut dyn SerialStream,
    slave_addr: u8,
    protocol: &str,
) -> Result<(f64, Option<f64>), String> {
    match protocol {
        "active6" => {
            let raw = read_serial_frame(stream, 6, Duration::from_millis(120))?;
            let win = raw
                .windows(6)
                .find(|w| w[0] == 0xAA || w[0] == slave_addr)
                .unwrap_or(&raw[..6]);
            let val = i32::from_be_bytes([
                if (win[1] & 0x80) != 0 { 0xFF } else { 0x00 },
                win[1],
                win[2],
                win[3],
            ]);
            Ok((f64::from(val) * 0.01, None))
        }
        "active8" => {
            let raw = read_serial_frame(stream, 8, Duration::from_millis(120))?;
            let trq_raw = i32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]);
            let rpm_raw = i32::from_be_bytes([raw[4], raw[5], raw[6], raw[7]]);
            let vel_rad_s = f64::from(rpm_raw) * 0.1 * std::f64::consts::TAU / 60.0;
            Ok((f64::from(trq_raw) * 0.01, Some(vel_rad_s)))
        }
        _ => {
            let req = build_modbus_read_holding(slave_addr, 0x0000, 4);
            stream.write_all(&req)?;
            let raw = read_serial_frame(stream, 13, Duration::from_millis(120))?;
            let resp = raw
                .windows(13)
                .find(|w| {
                    w[0] == slave_addr
                        && w[1] == 0x03
                        && w[2] >= 8
                        && modbus_crc16(&w[..11]) == u16::from_le_bytes([w[11], w[12]])
                })
                .ok_or("DYN-200 Modbus 响应帧或 CRC 校验失败")?;
            let trq_raw = i32::from_be_bytes([resp[3], resp[4], resp[5], resp[6]]);
            let rpm_raw = i32::from_be_bytes([resp[7], resp[8], resp[9], resp[10]]);
            let torque_nm = f64::from(trq_raw) * 0.01;
            let vel_rad_s = f64::from(rpm_raw) * std::f64::consts::TAU / 60.0;
            Ok((torque_nm, Some(vel_rad_s)))
        }
    }
}

pub(in crate::daemon) fn query_modbus_power_meter(
    stream: &mut dyn SerialStream,
    slave_addr: u8,
) -> Result<(f64, f64, f64), String> {
    let req = build_modbus_read_holding(slave_addr, 0x0000, 6);
    stream.write_all(&req)?;
    let raw = read_serial_frame(stream, 17, Duration::from_millis(140))?;
    let resp = raw
        .windows(17)
        .find(|w| {
            w[0] == slave_addr
                && w[1] == 0x03
                && w[2] >= 12
                && modbus_crc16(&w[..15]) == u16::from_le_bytes([w[15], w[16]])
        })
        .ok_or("外置功率计 Modbus 响应帧或 CRC 校验失败")?;
    let u_raw = u32::from_be_bytes([resp[3], resp[4], resp[5], resp[6]]);
    let i_raw = i32::from_be_bytes([resp[7], resp[8], resp[9], resp[10]]);
    let p_raw = i32::from_be_bytes([resp[11], resp[12], resp[13], resp[14]]);
    let u_v = f64::from(u_raw) * 0.01;
    let i_a = f64::from(i_raw) * 0.001;
    let p_w = if p_raw != 0 {
        f64::from(p_raw) * 0.01
    } else {
        (u_v * i_a).max(0.0)
    };
    Ok((u_v, i_a, p_w))
}

fn call_companion_shm(endpoint: &str, action: &str, params: Value) -> Result<Value, String> {
    let trimmed = endpoint.trim();
    let shm_path = if trimmed.is_empty() {
        super::server::daemon_shm_file()
    } else {
        PathBuf::from(trimmed)
    };
    let client = rt_shared::shm::ShmCommandClient::open(&shm_path).map_err(|e| {
        format!(
            "连接陪测 RTLink 共享内存节点失败 ({}): {e}",
            shm_path.display()
        )
    })?;
    client
        .call_action(action, &params, Duration::from_millis(1200))
        .map_err(|e| format!("陪测电机错误: {e}"))
}

impl BenchRigController {
    pub(in crate::daemon) fn latest_zhifang_scope(&self) -> Option<ZhifangScopeTelemetry> {
        self.zhifang_scope.try_read().ok().and_then(|g| *g)
    }

    pub fn release_all(&mut self, virtual_dev: &Option<Arc<virtual_device::VirtualActuator>>) {
        if let Some(stream) = self.dyno_stream.as_mut() {
            let zero = build_modbus_write_single(self.dyno_slave_addr, self.dyno_reg_setpoint, 0);
            let _ = stream.write_all(&zero);
        }
        if self.companion_armed && self.companion_transport == "shm" {
            let _ = call_companion_shm(&self.companion_endpoint, "device.disable", json!({}));
        }
        if self.companion_armed
            && self.companion_transport == "twincat_ads"
            && let Ok(mut rig) = self.zhifang.lock()
            && rig.is_connected()
        {
            let _ = rig.stop_load(DutSafetySnapshot::default());
        }
        self.companion_armed = false;
        self.commanded_load_nm = 0.0;
        if let Some(mut ext) = self.torque_external_dev.take() {
            ext.close();
        }
        self.dyno_stream = None;
        self.torque_stream = None;
        self.power_stream = None;
        if let Some(vdev) = virtual_dev {
            vdev.configure_bench(&json!({"active": false}));
        }
    }

    pub fn configure(
        &mut self,
        transport: &str,
        virtual_dev: &Option<Arc<virtual_device::VirtualActuator>>,
        params: &Value,
    ) -> Result<Value, String> {
        self.release_all(virtual_dev);

        if let Some(v) = params["loadMode"].as_str() {
            self.load_mode = v.to_owned();
        }
        if let Some(v) = params["companionTransport"].as_str() {
            self.companion_transport = v.to_owned();
        }
        if let Some(v) = params["companionEndpoint"].as_str()
            && !v.trim().is_empty()
        {
            self.companion_endpoint = v.trim().to_owned();
        }
        if let Some(v) = params["adsNetId"].as_str()
            && !v.trim().is_empty()
        {
            self.ads_net_id = v.trim().to_owned();
        }
        if let Some(v) = params["adsPort"].as_u64() {
            self.ads_port = (v as u16).max(1);
        }
        if let Some(v) = params["companionTorqueSign"].as_f64()
            && v.is_finite()
            && v != 0.0
        {
            self.companion_torque_sign = v.signum();
        }
        if let Some(v) = params["dynoSlaveAddr"].as_u64() {
            self.dyno_slave_addr = (v as u8).clamp(1, 247);
        }
        if let Some(v) = params["dynoRegSetpoint"].as_u64() {
            self.dyno_reg_setpoint = v as u16;
        }
        if let Some(v) = params["dynoScalePerNm"].as_f64()
            && v.is_finite()
            && v > 0.0
        {
            self.dyno_scale_per_nm = v;
        }
        if let Some(v) = params["torqueSource"].as_str() {
            self.torque_source = v.to_owned();
        }
        if let Some(v) = params["torqueSlaveAddr"].as_u64() {
            self.torque_slave_addr = (v as u8).clamp(1, 247);
        }
        if let Some(v) = params["torqueProtocol"].as_str()
            && !v.trim().is_empty()
        {
            self.torque_protocol = v.trim().to_owned();
        }
        if let Some(v) = params["torqueSign"].as_f64()
            && v.is_finite()
            && v != 0.0
        {
            self.torque_sign = v.signum();
        }
        if let Some(v) = params["powerSource"].as_str() {
            self.power_source = v.to_owned();
        }
        if let Some(v) = params["powerSlaveAddr"].as_u64() {
            self.power_slave_addr = (v as u8).clamp(1, 247);
        }

        let spec = &params["actuatorSpec"];
        if spec.is_object() {
            if let Some(r) = spec["reducerRatio"].as_f64().filter(|v| *v > 0.0) {
                self.reducer_ratio = r;
            }
            if let Some(p) = spec["polePairs"].as_f64().filter(|v| *v >= 1.0) {
                self.pole_pairs = p;
            }
            if let Some(rs) = spec["resistanceOhm"].as_f64().filter(|v| *v > 0.0) {
                self.phase_r_ohm = rs;
            }
            if let Some(fl) = spec["fluxWb"].as_f64().filter(|v| *v > 0.0) {
                self.flux_wb = fl;
            }
            if let Some(vb) = spec["nominalBusV"].as_f64().filter(|v| *v > 5.0) {
                self.nominal_bus_v = vb;
            }
            if let Some(vdev) = virtual_dev {
                vdev.configure(&json!({
                    "reducerRatio": self.reducer_ratio,
                    "polePairs": self.pole_pairs,
                    "resistanceOhm": self.phase_r_ohm,
                    "fluxWb": self.flux_wb,
                    "nominalBusV": self.nominal_bus_v,
                    "ratedCurrentA": spec["ratedCurrentA"],
                    "maxCurrentA": spec["maxCurrentA"],
                    "ktMotorNmPerA": spec["nominalKtMotorNmPerA"],
                }));
            }
        }

        let is_virtual = transport == "virtual";
        if !is_virtual {
            if self.load_mode == "modbus_dyno" {
                let port = params["dynoPort"].as_str().unwrap_or("").trim();
                if port.is_empty() {
                    return Err("请选择 Modbus 测功机控制器串口".into());
                }
                let baud = params["dynoBaud"].as_u64().unwrap_or(19_200) as u32;
                let sp = SerialPort::open(
                    port,
                    SerialConfig {
                        baud_rate: baud.clamp(1200, 4_000_000),
                        data_bits: 8,
                        parity: SerialParity::None,
                        stop_bits: SerialStopBits::One,
                    },
                )?;
                self.dyno_stream = Some(Box::new(sp));
            } else if self.load_mode == "dual_motor" && self.companion_transport == "shm" {
                let st = call_companion_shm(
                    &self.companion_endpoint,
                    "device.query",
                    json!({"view": "fast"}),
                )?;
                if st["connected"] != true {
                    return Err(format!(
                        "陪测 RTLink 节点 ({}) 尚未连接陪测电机",
                        self.companion_endpoint
                    ));
                }
            } else if self.companion_transport == "twincat_ads"
                || self.torque_source == "twincat_ads"
            {
                let mut rig = self
                    .zhifang
                    .lock()
                    .map_err(|_| "志方台架服务状态异常, 请重启程序后重试".to_owned())?;
                let need_connect = !rig.is_connected()
                    || rig.config().net_id != self.ads_net_id
                    || rig.config().ads_port != self.ads_port;
                if need_connect {
                    rig.connect(
                        Some(&json!({
                            "netId": self.ads_net_id,
                            "adsPort": self.ads_port,
                        })),
                        false,
                        DutSafetySnapshot::default(),
                    )?;
                } else {
                    rig.poll(DutSafetySnapshot::default())?;
                }
                if self.load_mode == "dual_motor"
                    && self.companion_transport == "twincat_ads"
                    && !rig.status(DutSafetySnapshot::default()).claimed
                {
                    rig.claim(DutSafetySnapshot::default())?;
                }
            }

            if self.torque_source == "dyn200_modbus" {
                let port = params["torquePort"].as_str().unwrap_or("").trim();
                if port.is_empty() {
                    return Err("请选择外置扭矩转速仪串口".into());
                }
                let baud = params["torqueBaud"].as_u64().unwrap_or(38_400) as u32;
                let sp = SerialPort::open(
                    port,
                    SerialConfig {
                        baud_rate: baud.clamp(1200, 4_000_000),
                        data_bits: 8,
                        parity: SerialParity::None,
                        stop_bits: SerialStopBits::One,
                    },
                )?;
                self.torque_stream = Some(Box::new(sp));
            } else if self.torque_source == "external_sensor" {
                let port = params["torquePort"].as_str().unwrap_or("").trim();
                if port.is_empty() {
                    return Err("请选择外置蓝点/三木禾力矩传感器串口".into());
                }
                let dev_id = match self.torque_protocol.as_str() {
                    "smh_torque" => "smh_torque",
                    _ => "ld_torque",
                };
                let mut settings = external_device::ExternalDeviceSettings::default();
                settings.apply_device_defaults(dev_id);
                settings.port = port.to_owned();
                if let Some(baud) = params["torqueBaud"].as_u64().filter(|b| *b >= 9600) {
                    settings.baud_rate = baud as u32;
                }
                settings.address = self.torque_slave_addr;
                let dev = external_device::open_serial_device(&settings)?;
                self.torque_external_dev = Some(dev);
            }

            if self.power_source == "modbus_meter" {
                let port = params["powerPort"].as_str().unwrap_or("").trim();
                if port.is_empty() {
                    return Err("请选择程控电源/直流功率计串口".into());
                }
                let baud = params["powerBaud"].as_u64().unwrap_or(9_600) as u32;
                let sp = SerialPort::open(
                    port,
                    SerialConfig {
                        baud_rate: baud.clamp(1200, 1_000_000),
                        data_bits: 8,
                        parity: SerialParity::None,
                        stop_bits: SerialStopBits::One,
                    },
                )?;
                self.power_stream = Some(Box::new(sp));
            }
        } else if let Some(vdev) = virtual_dev {
            vdev.configure_bench(&json!({
                "active": true,
                "lockedRotor": self.load_mode == "locked_rotor",
                "speedClampRadS": Value::Null,
                "loadTorqueNm": 0.0,
            }));
        }

        Ok(json!({
            "ok": true,
            "loadMode": self.load_mode,
            "torqueSource": self.torque_source,
            "powerSource": self.power_source,
            "virtualRig": is_virtual,
        }))
    }

    pub fn apply_load(
        &mut self,
        transport: &str,
        virtual_dev: &Option<Arc<virtual_device::VirtualActuator>>,
        params: &Value,
    ) -> Result<Value, String> {
        let kind = params["kind"].as_str().unwrap_or("free");
        let is_virtual = transport == "virtual";

        match kind {
            "free" => {
                self.commanded_load_nm = 0.0;
                if is_virtual {
                    if let Some(vdev) = virtual_dev {
                        vdev.configure_bench(&json!({
                            "active": true,
                            "lockedRotor": false,
                            "speedClampRadS": Value::Null,
                            "loadTorqueNm": 0.0,
                        }));
                    }
                } else if let Some(stream) = self.dyno_stream.as_mut() {
                    let frame =
                        build_modbus_write_single(self.dyno_slave_addr, self.dyno_reg_setpoint, 0);
                    stream.write_all(&frame)?;
                } else if self.companion_armed && self.companion_transport == "shm" {
                    let _ =
                        call_companion_shm(&self.companion_endpoint, "device.disable", json!({}));
                    self.companion_armed = false;
                } else if self.companion_transport == "twincat_ads" {
                    let mut rig = self
                        .zhifang
                        .lock()
                        .map_err(|_| "志方台架服务状态异常, 请重启程序后重试".to_owned())?;
                    if rig.is_connected() {
                        rig.stop_load(DutSafetySnapshot::default())?;
                        if self.load_mode == "locked_rotor"
                            && rig
                                .status(DutSafetySnapshot::default())
                                .feedback
                                .is_some_and(|f| f.cylinder_commanded_lock)
                        {
                            let _ = rig.set_cylinder(false, DutSafetySnapshot::default());
                        }
                    }
                    self.companion_armed = false;
                }
            }
            "locked_rotor" => {
                self.commanded_load_nm = 0.0;
                if is_virtual {
                    if let Some(vdev) = virtual_dev {
                        vdev.configure_bench(&json!({
                            "active": true,
                            "lockedRotor": true,
                            "speedClampRadS": Value::Null,
                            "loadTorqueNm": 0.0,
                        }));
                    }
                } else if self.companion_transport == "twincat_ads" {
                    let mut rig = self
                        .zhifang
                        .lock()
                        .map_err(|_| "志方台架服务状态异常, 请重启程序后重试".to_owned())?;
                    if !rig.status(DutSafetySnapshot::default()).claimed {
                        rig.claim(DutSafetySnapshot::default())?;
                    }
                    rig.stop_load(DutSafetySnapshot::default())?;
                    rig.set_cylinder(true, DutSafetySnapshot::default())?;
                }
            }
            "hold_speed" => {
                let vel = params["velocityRadS"].as_f64().unwrap_or(0.0);
                if is_virtual || self.companion_transport == "virtual" {
                    if let Some(vdev) = virtual_dev {
                        vdev.configure_bench(&json!({
                            "active": true,
                            "lockedRotor": false,
                            "speedClampRadS": vel,
                            "loadTorqueNm": 0.0,
                        }));
                    }
                } else if self.load_mode == "dual_motor" && self.companion_transport == "shm" {
                    let cmd_vel = vel * self.companion_torque_sign;
                    if !self.companion_armed {
                        call_companion_shm(
                            &self.companion_endpoint,
                            "pdo.write",
                            json!({"writes": {"rxpdo.mode": 9, "rxpdo.target": 0.0}}),
                        )?;
                        call_companion_shm(
                            &self.companion_endpoint,
                            "pdo.enable_neutral",
                            json!({"expectedMode": 9}),
                        )?;
                        self.companion_armed = true;
                    }
                    call_companion_shm(
                        &self.companion_endpoint,
                        "pdo.write",
                        json!({"writes": {"rxpdo.mode": 9, "rxpdo.target": cmd_vel}}),
                    )?;
                } else if self.load_mode == "dual_motor"
                    && self.companion_transport == "twincat_ads"
                {
                    let cmd_rpm = vel * 60.0 / std::f64::consts::TAU * self.companion_torque_sign;
                    let mut rig = self
                        .zhifang
                        .lock()
                        .map_err(|_| "志方台架服务状态异常, 请重启程序后重试".to_owned())?;
                    let st = rig.status(DutSafetySnapshot::default());
                    if !st.claimed {
                        rig.claim(DutSafetySnapshot::default())?;
                    }
                    let running = rig
                        .status(DutSafetySnapshot::default())
                        .feedback
                        .is_some_and(|f| f.load_running);
                    if !running {
                        rig.select_mode(ZhifangControlMode::Speed, DutSafetySnapshot::default())?;
                        rig.enable_load(DutSafetySnapshot::default())?;
                    } else if rig.status(DutSafetySnapshot::default()).selected_mode
                        != ZhifangControlMode::Speed
                    {
                        rig.stop_load(DutSafetySnapshot::default())?;
                        rig.select_mode(ZhifangControlMode::Speed, DutSafetySnapshot::default())?;
                        rig.enable_load(DutSafetySnapshot::default())?;
                    }
                    self.companion_armed = true;
                    rig.set_target(
                        ZhifangControlMode::Speed,
                        cmd_rpm,
                        DutSafetySnapshot::default(),
                    )?;
                }
            }
            "opposing_torque" | "external_torque" => {
                let raw_trq = params["torqueNm"].as_f64().unwrap_or(0.0);
                let trq = if kind == "external_torque" {
                    raw_trq
                } else {
                    raw_trq.max(0.0)
                };
                self.commanded_load_nm = trq;
                if is_virtual {
                    if let Some(vdev) = virtual_dev {
                        vdev.configure_bench(&json!({
                            "active": true,
                            "lockedRotor": false,
                            "speedClampRadS": Value::Null,
                            "loadTorqueNm": trq,
                        }));
                    }
                } else if self.load_mode == "modbus_dyno"
                    && let Some(stream) = self.dyno_stream.as_mut()
                {
                    let raw = (trq.abs() * self.dyno_scale_per_nm)
                        .round()
                        .clamp(0.0, 65535.0) as u16;
                    let frame = build_modbus_write_single(
                        self.dyno_slave_addr,
                        self.dyno_reg_setpoint,
                        raw,
                    );
                    stream.write_all(&frame)?;
                } else if self.load_mode == "dual_motor" && self.companion_transport == "shm" {
                    let cmd_trq = trq * self.companion_torque_sign;
                    if !self.companion_armed {
                        call_companion_shm(
                            &self.companion_endpoint,
                            "pdo.write",
                            json!({"writes": {"rxpdo.mode": 10, "rxpdo.target": 0.0}}),
                        )?;
                        call_companion_shm(
                            &self.companion_endpoint,
                            "pdo.enable_neutral",
                            json!({"expectedMode": 10}),
                        )?;
                        self.companion_armed = true;
                    }
                    call_companion_shm(
                        &self.companion_endpoint,
                        "pdo.write",
                        json!({"writes": {"rxpdo.mode": 10, "rxpdo.target": cmd_trq}}),
                    )?;
                } else if self.load_mode == "dual_motor"
                    && self.companion_transport == "twincat_ads"
                {
                    let cmd_trq = trq * self.companion_torque_sign;
                    let mut rig = self
                        .zhifang
                        .lock()
                        .map_err(|_| "志方台架服务状态异常, 请重启程序后重试".to_owned())?;
                    if !rig.status(DutSafetySnapshot::default()).claimed {
                        rig.claim(DutSafetySnapshot::default())?;
                    }
                    let running = rig
                        .status(DutSafetySnapshot::default())
                        .feedback
                        .is_some_and(|f| f.load_running);
                    if !running {
                        rig.select_mode(ZhifangControlMode::Torque, DutSafetySnapshot::default())?;
                        rig.enable_load(DutSafetySnapshot::default())?;
                    } else if rig.status(DutSafetySnapshot::default()).selected_mode
                        != ZhifangControlMode::Torque
                    {
                        rig.stop_load(DutSafetySnapshot::default())?;
                        rig.select_mode(ZhifangControlMode::Torque, DutSafetySnapshot::default())?;
                        rig.enable_load(DutSafetySnapshot::default())?;
                    }
                    self.companion_armed = true;
                    rig.set_target(
                        ZhifangControlMode::Torque,
                        cmd_trq,
                        DutSafetySnapshot::default(),
                    )?;
                }
            }
            other => return Err(format!("不支持的台架加载指令: {other}")),
        }

        Ok(json!({
            "ok": true,
            "kind": kind,
            "commandedLoadNm": self.commanded_load_nm,
        }))
    }

    pub fn sample(
        &mut self,
        transport: &str,
        virtual_dev: &Option<Arc<virtual_device::VirtualActuator>>,
        txpdo_values: &telemetry::batch::TrackedValueMap,
        now_s: f64,
    ) -> Result<Value, String> {
        let is_virtual = transport == "virtual";
        let v_metrics = if is_virtual {
            virtual_dev
                .as_ref()
                .map(|d| d.bench_metrics())
                .unwrap_or(Value::Null)
        } else {
            Value::Null
        };

        let dut_pos = txpdo_values
            .get("output_position_rad")
            .copied()
            .or_else(|| {
                txpdo_values
                    .get("motor_position_rad")
                    .copied()
                    .map(|p| p / self.reducer_ratio.max(1.0))
            })
            .or_else(|| v_metrics["positionRad"].as_f64())
            .unwrap_or(0.0);
        let dut_vel = txpdo_values
            .get("output_velocity_rad_s")
            .copied()
            .or_else(|| v_metrics["velocityRadS"].as_f64())
            .unwrap_or(0.0);
        let dut_iq = txpdo_values
            .get("iq_a")
            .copied()
            .or_else(|| v_metrics["iqA"].as_f64())
            .unwrap_or(0.0);
        let dut_id = txpdo_values
            .get("id_a")
            .copied()
            .or_else(|| v_metrics["idA"].as_f64())
            .unwrap_or(0.0);
        let dut_vbus = txpdo_values
            .get("bus_voltage_v")
            .copied()
            .or_else(|| v_metrics["busVoltageV"].as_f64())
            .unwrap_or(self.nominal_bus_v);
        let motor_temp = txpdo_values
            .get("motor_temp_c")
            .copied()
            .or_else(|| v_metrics["motorTempC"].as_f64())
            .unwrap_or(25.0);
        let inv_temp = txpdo_values
            .get("inverter_temp_c")
            .copied()
            .or_else(|| v_metrics["inverterTempC"].as_f64())
            .unwrap_or(25.0);

        let (torque_nm, vel_rad_s) = if !is_virtual && self.torque_source == "twincat_ads" {
            let mut rig = self
                .zhifang
                .lock()
                .map_err(|_| "志方台架服务状态异常, 请重启程序后重试".to_owned())?;
            let st = rig.poll(DutSafetySnapshot::default())?;
            let fb = st.feedback.ok_or("志方台架 PLC 反馈缺失")?;
            let vel = fb.speed_rpm * std::f64::consts::TAU / 60.0;
            (fb.torque_nm * self.torque_sign, vel)
        } else if !is_virtual && self.torque_source == "dyn200_modbus" {
            let stream = self
                .torque_stream
                .as_mut()
                .ok_or("DYN-200 外置扭矩仪未连接")?;
            let (t, v_opt) = query_dyn200_stream(
                stream.as_mut(),
                self.torque_slave_addr,
                &self.torque_protocol,
            )?;
            (t * self.torque_sign, v_opt.unwrap_or(dut_vel))
        } else if !is_virtual && self.torque_source == "external_sensor" {
            let ext = self
                .torque_external_dev
                .as_mut()
                .ok_or("外置串口力矩传感器未连接")?;
            let _ = ext.tick(Instant::now(), now_s);
            let tx = ext.txpdo_values();
            let t = tx
                .get("torque_nm")
                .or_else(|| tx.get("load_torque_nm"))
                .or_else(|| tx.values().next())
                .copied()
                .ok_or("尚未收到外置力矩传感器有效帧")?;
            (t * self.torque_sign, dut_vel)
        } else {
            let t = txpdo_values
                .get("load_torque_nm")
                .copied()
                .or_else(|| v_metrics["torqueNm"].as_f64())
                .unwrap_or(0.0);
            (t * self.torque_sign, dut_vel)
        };

        let omega_e = vel_rad_s.abs() * self.reducer_ratio * self.pole_pairs;
        let back_emf_v = v_metrics["backEmfV"]
            .as_f64()
            .unwrap_or_else(|| omega_e * self.flux_wb * 3.0_f64.sqrt());
        let mech_power_w = (torque_nm * vel_rad_s).abs();

        let (bus_v, dc_current_a, input_power_w) =
            if !is_virtual && self.power_source == "modbus_meter" {
                let stream = self
                    .power_stream
                    .as_mut()
                    .ok_or("外置程控电源/直流功率计未连接")?;
                query_modbus_power_meter(stream.as_mut(), self.power_slave_addr)?
            } else if is_virtual && v_metrics["inputPowerW"].is_f64() {
                (
                    dut_vbus,
                    v_metrics["dcCurrentA"].as_f64().unwrap_or(0.05),
                    v_metrics["inputPowerW"].as_f64().unwrap_or(2.4),
                )
            } else {
                let p_cu = 1.5 * (dut_iq * dut_iq + dut_id * dut_id) * self.phase_r_ohm;
                let p_inv_fe =
                    2.5 + (vel_rad_s.abs() * self.reducer_ratio) * 0.02 + dut_iq.abs() * 0.30;
                let p_in = (mech_power_w + p_cu + p_inv_fe).max(2.0);
                let i_dc = (p_in / dut_vbus.max(5.0)).max(0.02);
                (dut_vbus, i_dc, p_in)
            };

        let efficiency_pct = if input_power_w > 0.1 {
            ((mech_power_w / input_power_w) * 100.0).clamp(0.0, 99.5)
        } else {
            0.0
        };
        let velocity_rpm = vel_rad_s * 60.0 / std::f64::consts::TAU;

        Ok(json!({
            "torqueNm": torque_nm,
            "outputPositionRad": dut_pos,
            "velocityRadS": vel_rad_s,
            "velocityRpm": velocity_rpm,
            "iqA": dut_iq,
            "idA": dut_id,
            "busVoltageV": bus_v,
            "dcCurrentA": dc_current_a,
            "inputPowerW": input_power_w,
            "mechPowerW": mech_power_w,
            "efficiencyPct": efficiency_pct,
            "backEmfV": back_emf_v,
            "motorTempC": motor_temp,
            "inverterTempC": inv_temp,
            "torqueSource": self.torque_source,
            "powerSource": self.power_source,
        }))
    }
}

pub(in crate::daemon) fn dispatch_zhifang_action(
    rig_mutex: &Mutex<ZhifangRig>,
    scope_cache: &RwLock<Option<ZhifangScopeTelemetry>>,
    action: &str,
    params: &Value,
    dut: DutSafetySnapshot,
    allow_virtual: bool,
) -> Result<Value, String> {
    let mut rig = rig_mutex
        .lock()
        .map_err(|_| "志方台架通信状态异常, 请重启程序后重试".to_owned())?;
    let snap = match action {
        "bench.zhifang_status" => {
            if params["poll"] == true && rig.is_connected() {
                rig.poll(dut)?
            } else {
                rig.status(dut)
            }
        }
        "bench.zhifang_connect" => {
            let use_virt = allow_virtual || params["virtual"] == true;
            rig.connect(Some(params), use_virt, dut)?
        }
        "bench.zhifang_disconnect" => rig.disconnect(dut),
        "bench.zhifang_poll" => rig.poll(dut)?,
        "bench.zhifang_configure" => rig.update_config(params, dut)?,
        "bench.zhifang_claim" => rig.claim(dut)?,
        "bench.zhifang_release_control" => rig.release_control(dut)?,
        "bench.zhifang_enable_load" => rig.enable_load(dut)?,
        "bench.zhifang_stop_load" => rig.stop_load(dut)?,
        "bench.zhifang_select_mode" => {
            let mode = ZhifangControlMode::parse(params["mode"].as_str().unwrap_or("speed"));
            rig.select_mode(mode, dut)?
        }
        "bench.zhifang_set_target" => {
            let mode = ZhifangControlMode::parse(params["mode"].as_str().unwrap_or("speed"));
            let value = params["value"]
                .as_f64()
                .ok_or_else(|| "缺少有效的数值型目标 value".to_owned())?;
            rig.set_target(mode, value, dut)?
        }
        "bench.zhifang_zero_target" => rig.zero_target(dut)?,
        "bench.zhifang_cylinder" => {
            let lock = params["lock"]
                .as_bool()
                .ok_or_else(|| "缺少布尔型气缸指令 lock".to_owned())?;
            rig.set_cylinder(lock, dut)?
        }
        "bench.zhifang_reset_alarm" => rig.reset_alarm(dut)?,
        "bench.zhifang_scan_symbols" => {
            let filter = params["filter"].as_str().unwrap_or("");
            return rig.scan_symbols(filter);
        }
        other => return Err(format!("未知的志方台架动作: {other}")),
    };
    store_zhifang_scope(scope_cache, &snap);
    serde_json::to_value(snap).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::serial::MemorySerialStream;

    #[test]
    fn modbus_rtu_dyno_and_dyn200_and_power_meter_codecs_roundtrip() {
        let mut dyno = MemorySerialStream::default();
        let frame = build_modbus_write_single(1, 0x0002, 2500);
        dyno.write_all(&frame).unwrap();
        assert_eq!(dyno.tx_log.len(), 1);
        assert_eq!(dyno.tx_log[0][0], 1);
        assert_eq!(dyno.tx_log[0][1], 0x06);
        assert_eq!(
            modbus_crc16(&dyno.tx_log[0][..6]),
            u16::from_le_bytes([dyno.tx_log[0][6], dyno.tx_log[0][7]])
        );

        let mut dyn200 = MemorySerialStream::default();
        let mut resp = vec![1u8, 0x03, 8, 0x00, 0x00, 0x09, 0xC4, 0x00, 0x00, 0x00, 0x3C];
        let crc = modbus_crc16(&resp);
        resp.push((crc & 0xFF) as u8);
        resp.push((crc >> 8) as u8);
        dyn200.push_rx(&resp);
        let (trq, vel) = query_dyn200_stream(&mut dyn200, 1, "modbus").unwrap();
        assert!((trq - 25.0).abs() < 1e-6);
        assert!((vel.unwrap() - std::f64::consts::TAU).abs() < 1e-4);

        let mut meter = MemorySerialStream::default();
        let mut p_resp = vec![
            2u8, 0x03, 12, 0x00, 0x00, 0x12, 0xC0, 0x00, 0x00, 0x13, 0x88, 0x00, 0x00, 0x5D, 0xC0,
        ];
        let pcrc = modbus_crc16(&p_resp);
        p_resp.push((pcrc & 0xFF) as u8);
        p_resp.push((pcrc >> 8) as u8);
        meter.push_rx(&p_resp);
        let (u_v, i_a, p_w) = query_modbus_power_meter(&mut meter, 2).unwrap();
        assert!((u_v - 48.0).abs() < 1e-6);
        assert!((i_a - 5.0).abs() < 1e-6);
        assert!((p_w - 240.0).abs() < 1e-6);
    }
}
