use super::{
    FsaDiscoveredDevice, FsaEndpoint, discover_outbound_ipv4, parse_root_json_to_device,
    trim_c_json_bytes,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket},
    time::{Duration, Instant},
};

pub const FAST_SET_SERVO_ON: u8 = 0x01;
pub const FAST_SET_SERVO_OFF: u8 = 0x02;
pub const FAST_SET_CLEAR_FAULT: u8 = 0x03;
pub const FAST_SET_POSITION_MODE: u8 = 0x04;
pub const FAST_SET_VELOCITY_MODE: u8 = 0x05;
pub const FAST_SET_TORQUE_MODE: u8 = 0x06;
pub const FAST_SET_CURRENT_MODE: u8 = 0x07;
pub const FAST_SET_PD_MODE: u8 = 0x09;

pub const FAST_SET_POSITION_CONTROL: u8 = 0x0A;
pub const FAST_SET_VELOCITY_CONTROL: u8 = 0x0B;
pub const FAST_SET_TORQUE_CONTROL: u8 = 0x0C;
pub const FAST_SET_CURRENT_CONTROL: u8 = 0x0D;
pub const FAST_SET_PD_CONTROL: u8 = 0x0E;

pub const FAST_GET_PVC: u8 = 0x1A;
pub const FAST_GET_ERROR: u8 = 0x1B;
pub const FAST_GET_PID_PARAM: u8 = 0x1C;
pub const FAST_GET_PVCT: u8 = 0x1D;
pub const FAST_GET_PD_PARAM: u8 = 0x1E;
pub const FAST_GET_NTC_TEMP: u8 = 0x22;
pub const FAST_GET_VBUS: u8 = 0x23;

pub const FAST_ACK_SERVO_ON: u8 = 0x51;
pub const FAST_ACK_SERVO_OFF: u8 = 0x52;
pub const FAST_ACK_CLEAR_FAULT: u8 = 0x53;
pub const FAST_ACK_POSITION_MODE: u8 = 0x54;
pub const FAST_ACK_VELOCITY_MODE: u8 = 0x55;
pub const FAST_ACK_TORQUE_MODE: u8 = 0x56;
pub const FAST_ACK_CURRENT_MODE: u8 = 0x57;
pub const FAST_ACK_PD_MODE: u8 = 0x59;

pub const FAST_ACK_POSITION_CONTROL: u8 = 0x5A;
pub const FAST_ACK_VELOCITY_CONTROL: u8 = 0x5B;
pub const FAST_ACK_TORQUE_CONTROL: u8 = 0x5C;
pub const FAST_ACK_CURRENT_CONTROL: u8 = 0x5D;
pub const FAST_ACK_PD_CONTROL: u8 = 0x5E;
pub const FAST_ACK_PID_PARAM_IMM: u8 = 0x60;
pub const FAST_ACK_PD_PARAM_IMM: u8 = 0x61;

pub const SUBS_TAG_POSITION: u8 = 0x02;
pub const SUBS_TAG_VELOCITY: u8 = 0x03;
pub const SUBS_TAG_CURRENT: u8 = 0x04;
pub const SUBS_TAG_TORQUE: u8 = 0x05;
pub const SUBS_TAG_CNT: u8 = 0x06;
pub const SUBS_TAG_ERRCODE: u8 = 0x07;

pub const V2_MODE_NONE: u8 = 0x00;
pub const V2_MODE_POSITION: u8 = 0x01;
pub const V2_MODE_VELOCITY: u8 = 0x03;
pub const V2_MODE_CURRENT: u8 = 0x04;
pub const V2_MODE_PD: u8 = 0x07;

const TOR2CUR_TABLE: [[f64; 3]; 18] = [
    [0.0, 0.0, 0.0],
    [0.0065, 0.0937, 9.5369],
    [0.3207, -0.4802, 11.939],
    [0.2985, 3.5288, 16.617],
    [-1.3579, 2.8727, 15.208],
    [0.0025, -0.036, 3.7474],
    [0.024, 0.2048, 7.4909],
    [0.8029, -0.8867, 16.809],
    [11.658, 1.9163, 16.619],
    [27.904, -13.244, 16.183],
    [36.038, 2.153, 19.128],
    [959.04, -15.07, 62.157],
    [33.63, 2.9368, 15.327],
    [-0.6701, 7.6544, 16.132],
    [0.7572, -2.5867, 16.508],
    [0.0127, -0.1202, 8.5115],
    [0.2677, -1.1434, 11.394],
    [0.1644, -0.9912, 14.024],
];

const CUR2TOR_TABLE: [[f64; 3]; 18] = [
    [0.0, 0.0, 0.0],
    [5e-8, -0.0001, 0.1056],
    [2e-6, -0.0006, 0.0958],
    [3e-6, -0.0005, 0.0578],
    [2e-5, -0.0007, 0.0658],
    [-7e-6, 0.0002, 0.2761],
    [1e-6, -0.0006, 0.1348],
    [-4e-6, -1e-5, 0.0615],
    [2e-5, -0.0015, 0.0641],
    [3e-5, -0.0026, 0.0824],
    [4e-5, -0.002, 0.0574],
    [-1.0e-5, -0.0002, 0.0171],
    [4.0e-5, -0.003, 0.0719],
    [1.0e-5, -0.001, 0.0603],
    [-2e-6, -0.0002, 0.0825],
    [-7e-7, -5e-5, 0.1276],
    [-7e-6, 0.0001, 0.0994],
    [-3e-6, 0.0002, 0.0785],
];

fn poly_index_for_motor_type(motor_type: u32) -> usize {
    match motor_type {
        10 => 1,
        11 => 2,
        12 => 3,
        13 => 4,
        2 => 5,
        4 => 6,
        5 => 7,
        6 => 8,
        8 => 9,
        7 => 10,
        14 => 11,
        15 => 12,
        16 => 13,
        17 => 14,
        18 => 15,
        19 => 16,
        20 => 17,
        _ => 0,
    }
}

pub fn eval_fsa_v2_cubic(x: f64, coeffs: &[f64; 3]) -> f64 {
    let mut result = 0.0;
    let mut power = x;
    for i in 0..3 {
        result += coeffs[2 - i] * power;
        power *= x;
    }
    result
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FsaV2CtrlConfig {
    pub actuator_type: String,
    pub sub_version: String,
    pub motor_type: u32,
    pub motor_hardware_type: u32,
    pub actuator_comm_hardware_type: u32,
    pub actuator_direction: i32,
    pub actuator_reduction_ratio: f64,
    pub motor_vbus: u32,
    pub motor_direction: i32,
    pub motor_max_speed: f64,
    pub motor_max_acceleration: f64,
    pub motor_max_current: f64,
}

pub const V2_ERROR2_TYPE_MASK: u32 = 0x0000_0003;
pub const V2_EXT_OVERLOAD_FAULT_MASK: u32 = 0x0000_0001;
pub const V2_EXT_WARN_MASK: u32 = 0x0000_000E;
pub const V2_USER_WARN_MASK: u32 = 0x0000_007F;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FsaV2Telemetry {
    pub seq: u64,
    pub position_rad: f64,
    pub velocity_rad_s: f64,
    pub current_a: f64,
    pub torque_nm: f64,
    pub em_torque_nm: f64,
    pub mos_temp_c: f64,
    pub coil_temp_c: f64,
    pub vbus_v: f64,
    pub errors: [u32; 8],
}

impl FsaV2Telemetry {
    pub fn sensor_type(&self) -> u32 {
        self.errors[1] & V2_ERROR2_TYPE_MASK
    }

    pub fn fault_and_warning_words(&self) -> ([u32; 6], [u32; 6]) {
        let mut faults = [0u32; 6];
        let mut warnings = [0u32; 6];
        faults[0] = self.errors[0];
        if self.sensor_type() != 0 {
            faults[1] = self.errors[1] & !V2_ERROR2_TYPE_MASK;
        }
        faults[2] = self.errors[2] & V2_EXT_OVERLOAD_FAULT_MASK;
        warnings[2] = self.errors[2] & V2_EXT_WARN_MASK;
        warnings[3] = self.errors[3] & V2_USER_WARN_MASK;
        (faults, warnings)
    }

    pub fn any_fault(&self) -> bool {
        let (faults, _) = self.fault_and_warning_words();
        faults.iter().any(|&w| w != 0)
    }

    pub fn any_error(&self) -> bool {
        self.any_fault()
    }

    pub fn primary_error(&self) -> u32 {
        let (faults, _) = self.fault_and_warning_words();
        faults.into_iter().find(|&e| e != 0).unwrap_or(0)
    }
}

pub fn probe_v2_device_identity(
    endpoint: FsaEndpoint,
    timeout: Duration,
) -> Option<FsaDiscoveredDevice> {
    let bind_ip = if endpoint.ip.is_loopback() {
        Ipv4Addr::LOCALHOST
    } else {
        discover_outbound_ipv4(endpoint.ip, endpoint.ports.comm).unwrap_or(Ipv4Addr::UNSPECIFIED)
    };
    let comm_sock = UdpSocket::bind(SocketAddrV4::new(bind_ip, 0)).ok()?;
    comm_sock
        .connect(SocketAddrV4::new(endpoint.ip, endpoint.ports.comm))
        .ok()?;
    let step_timeout = timeout.max(Duration::from_millis(80));
    let root = FsaV2Client::exchange_json(
        &comm_sock,
        "COMM",
        &json!({
            "property": "COMM_GET_ROOT",
            "method": "GET",
            "reqTarget": "/"
        }),
        step_timeout,
    )
    .ok()?;
    let mut dev = parse_root_json_to_device(endpoint, &root)?;
    dev.protocol = "fsa_v2".into();

    if let Ok(ctrl_sock) = UdpSocket::bind(SocketAddrV4::new(bind_ip, 0))
        && ctrl_sock
            .connect(SocketAddrV4::new(endpoint.ip, endpoint.ports.ctrl))
            .is_ok()
        && let Ok(cfg) = FsaV2Client::exchange_json(
            &ctrl_sock,
            "CTRL",
            &json!({
                "property": "CTRL_GET_CONFIG",
                "method": "GET",
                "reqTarget": "/config"
            }),
            Duration::from_millis(120),
        )
        && let Some(ty) = cfg
            .get("actuator_type")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    {
        if super::clean_device_model(&dev.actuator_type).is_none() {
            dev.actuator_type = ty.to_owned();
        }
        if super::clean_device_model(&dev.model).is_none()
            && let Some(clean_ty) = super::clean_device_model(ty)
        {
            dev.model = clean_ty.to_owned();
        }
    }
    Some(dev)
}

pub fn parse_v2_subs_packet(
    packet: &[u8],
    cur2tor: &[f64; 3],
    reduction_ratio: f64,
    prev: &FsaV2Telemetry,
) -> Option<FsaV2Telemetry> {
    if packet.len() < 5 || packet[0] == 0 {
        return None;
    }
    let mut out = *prev;
    let mut idx = 0usize;
    let mut any_tag = false;
    while idx + 5 <= packet.len() {
        let tag = packet[idx];
        let raw_u32 = u32::from_be_bytes([
            packet[idx + 1],
            packet[idx + 2],
            packet[idx + 3],
            packet[idx + 4],
        ]);
        match tag {
            SUBS_TAG_POSITION => {
                out.position_rad = (f32::from_bits(raw_u32) as f64).to_radians();
                any_tag = true;
            }
            SUBS_TAG_VELOCITY => {
                out.velocity_rad_s = (f32::from_bits(raw_u32) as f64).to_radians();
                any_tag = true;
            }
            SUBS_TAG_CURRENT => {
                out.current_a = f32::from_bits(raw_u32) as f64;
                any_tag = true;
            }
            SUBS_TAG_TORQUE => {
                out.torque_nm = f32::from_bits(raw_u32) as f64;
                any_tag = true;
            }
            SUBS_TAG_CNT => {
                out.seq = u64::from(raw_u32);
                any_tag = true;
            }
            0x07..=0x0E => {
                out.errors[(tag - 0x07) as usize] = raw_u32;
                any_tag = true;
            }
            _ => break,
        }
        idx += 5;
    }
    if !any_tag {
        return None;
    }
    if out.seq == prev.seq {
        out.seq = prev.seq.wrapping_add(1);
    }
    out.em_torque_nm = current_to_torque_nm(out.current_a, cur2tor, reduction_ratio);
    Some(out)
}

pub fn torque_to_current_a(torque_nm: f64, tor2cur: &[f64; 3], reduction_ratio: f64) -> f64 {
    let ratio = if reduction_ratio > 1.0 {
        reduction_ratio
    } else {
        36.0
    };
    if tor2cur.iter().all(|c| c.abs() < 1e-12) {
        return torque_nm / (0.1 * ratio);
    }
    eval_fsa_v2_cubic(torque_nm / ratio, tor2cur)
}

pub fn current_to_torque_nm(current_a: f64, cur2tor: &[f64; 3], reduction_ratio: f64) -> f64 {
    let ratio = if reduction_ratio > 1.0 {
        reduction_ratio
    } else {
        36.0
    };
    if cur2tor.iter().all(|c| c.abs() < 1e-12) {
        return current_a * 0.1 * ratio;
    }
    eval_fsa_v2_cubic(current_a, cur2tor) * ratio
}

pub struct FsaV2Client {
    pub endpoint: FsaEndpoint,
    pub device: FsaDiscoveredDevice,
    pub ctrl_config: FsaV2CtrlConfig,
    pub pid_pd: [f32; 5],
    ctrl_sock: UdpSocket,
    comm_sock: UdpSocket,
    fast_sock: UdpSocket,
    subs_sock: UdpSocket,
    local_subs_port: u16,
    cnt: u32,
    tor2cur: [f64; 3],
    cur2tor: [f64; 3],
    pub telemetry: FsaV2Telemetry,
    last_subs_rx_at: Instant,
    last_fast_poll_at: Instant,
    last_aux_poll_at: Instant,
    subs_enabled: bool,
}

fn drain_udp_socket(sock: &UdpSocket) {
    if sock.set_nonblocking(true).is_ok() {
        let mut scrap = [0u8; 2048];
        while sock.recv(&mut scrap).is_ok() {}
        let _ = sock.set_nonblocking(false);
    }
}

impl FsaV2Client {
    pub fn connect(host: &str) -> Result<Self, String> {
        let endpoint = FsaEndpoint::parse(host)?;
        let local_ip = discover_outbound_ipv4(endpoint.ip, endpoint.ports.comm)?;
        let bind_ip = if endpoint.ip.is_loopback() {
            Ipv4Addr::LOCALHOST
        } else {
            local_ip
        };

        let ctrl_sock = UdpSocket::bind(SocketAddrV4::new(bind_ip, 0))
            .map_err(|e| format!("绑定 FSA v2 CTRL 套接字失败: {e}"))?;
        ctrl_sock
            .connect(SocketAddrV4::new(endpoint.ip, endpoint.ports.ctrl))
            .map_err(|e| format!("连接 FSA v2 CTRL 端口失败: {e}"))?;
        let _ = ctrl_sock.set_read_timeout(Some(Duration::from_millis(350)));

        let comm_sock = UdpSocket::bind(SocketAddrV4::new(bind_ip, 0))
            .map_err(|e| format!("绑定 FSA v2 COMM 套接字失败: {e}"))?;
        comm_sock
            .connect(SocketAddrV4::new(endpoint.ip, endpoint.ports.comm))
            .map_err(|e| format!("连接 FSA v2 COMM 端口失败: {e}"))?;
        let _ = comm_sock.set_read_timeout(Some(Duration::from_millis(350)));

        let fast_sock = UdpSocket::bind(SocketAddrV4::new(bind_ip, 0))
            .map_err(|e| format!("绑定 FSA v2 FAST 套接字失败: {e}"))?;
        fast_sock
            .connect(SocketAddrV4::new(endpoint.ip, endpoint.ports.fast))
            .map_err(|e| format!("连接 FSA v2 FAST 端口失败: {e}"))?;
        let _ = fast_sock.set_read_timeout(Some(Duration::from_millis(180)));

        let subs_sock = UdpSocket::bind(SocketAddrV4::new(bind_ip, 0))
            .map_err(|e| format!("绑定 FSA v2 SUBS 套接字失败: {e}"))?;
        let local_subs_port = match subs_sock
            .local_addr()
            .map_err(|e| format!("读取 FSA v2 SUBS 本地端口失败: {e}"))?
        {
            SocketAddr::V4(v4) => v4.port(),
            _ => return Err("FSA v2 SUBS 仅支持 IPv4".into()),
        };
        let _ = subs_sock.set_nonblocking(true);

        let mut client = Self {
            endpoint,
            device: FsaDiscoveredDevice {
                ip: endpoint.ip.to_string(),
                endpoint: endpoint.canonical_host(),
                protocol: "fsa_v2".into(),
                ..FsaDiscoveredDevice::default()
            },
            ctrl_config: FsaV2CtrlConfig {
                actuator_reduction_ratio: 36.0,
                motor_max_current: 30.0,
                motor_max_speed: 3000.0,
                motor_max_acceleration: 60000.0,
                ..FsaV2CtrlConfig::default()
            },
            pid_pd: [0.0; 5],
            ctrl_sock,
            comm_sock,
            fast_sock,
            subs_sock,
            local_subs_port,
            cnt: 1,
            tor2cur: TOR2CUR_TABLE[1],
            cur2tor: CUR2TOR_TABLE[1],
            telemetry: FsaV2Telemetry::default(),
            last_subs_rx_at: Instant::now(),
            last_fast_poll_at: Instant::now(),
            last_aux_poll_at: Instant::now(),
            subs_enabled: false,
        };

        client.refresh_root_and_config()?;
        let _ = client.refresh_pid_pd();
        let _ = client.query_pvct_once();
        let _ = client.query_aux_status();
        let _ = client.enable_subscribe();
        Ok(client)
    }

    fn next_cnt(&mut self) -> u32 {
        let c = self.cnt;
        self.cnt = self.cnt.wrapping_add(1);
        if self.cnt == 0 {
            self.cnt = 1;
        }
        c
    }

    fn exchange_json(
        sock: &UdpSocket,
        label: &str,
        req: &Value,
        timeout: Duration,
    ) -> Result<Value, String> {
        drain_udp_socket(sock);
        let _ = sock.set_read_timeout(Some(timeout.max(Duration::from_millis(50))));
        let bytes = serde_json::to_vec(req).map_err(|e| e.to_string())?;
        for attempt in 0..3 {
            sock.send(&bytes)
                .map_err(|e| format!("FSA v2 {label} 发送失败: {e}"))?;
            let mut rx = [0u8; 2048];
            match sock.recv(&mut rx) {
                Ok(n) if n > 0 => {
                    let slice = trim_c_json_bytes(&rx[..n]);
                    if let Ok(val) = serde_json::from_slice::<Value>(slice) {
                        return Ok(val);
                    }
                }
                Ok(_) => {}
                Err(e)
                    if attempt < 2
                        && matches!(
                            e.kind(),
                            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                        ) =>
                {
                    continue;
                }
                Err(e) => return Err(format!("FSA v2 {label} 响应超时: {e}")),
            }
        }
        Err(format!("FSA v2 {label} 多次重试无响应"))
    }

    pub fn comm_request(&self, req: &Value, timeout: Duration) -> Result<Value, String> {
        Self::exchange_json(&self.comm_sock, "COMM", req, timeout)
    }

    pub fn ctrl_request(&self, req: &Value, timeout: Duration) -> Result<Value, String> {
        Self::exchange_json(&self.ctrl_sock, "CTRL", req, timeout)
    }

    pub fn refresh_root_and_config(&mut self) -> Result<(), String> {
        let root = self.comm_request(
            &json!({
                "property": "COMM_GET_ROOT",
                "method": "GET",
                "reqTarget": "/"
            }),
            Duration::from_millis(400),
        )?;
        if let Some(mut dev) = parse_root_json_to_device(self.endpoint, &root) {
            dev.protocol = "fsa_v2".into();
            self.device = dev;
        }

        if let Ok(cfg) = self.ctrl_request(
            &json!({
                "property": "CTRL_GET_CONFIG",
                "method": "GET",
                "reqTarget": "/config"
            }),
            Duration::from_millis(400),
        ) {
            self.apply_ctrl_config_json(&cfg);
        }
        Ok(())
    }

    pub fn apply_ctrl_config_json(&mut self, cfg: &Value) {
        let str_f = |k: &str| {
            cfg.get(k)
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_owned()
        };
        let u32_f = |k: &str, d: u32| {
            cfg.get(k)
                .and_then(Value::as_u64)
                .map(|v| v as u32)
                .unwrap_or(d)
        };
        let i32_f = |k: &str, d: i32| {
            cfg.get(k)
                .and_then(Value::as_i64)
                .map(|v| v as i32)
                .unwrap_or(d)
        };
        let f64_f = |k: &str, d: f64| cfg.get(k).and_then(Value::as_f64).unwrap_or(d);

        let actuator_type = str_f("actuator_type");
        if !actuator_type.is_empty() {
            self.ctrl_config.actuator_type = actuator_type.clone();
            if super::clean_device_model(&self.device.actuator_type).is_none() {
                self.device.actuator_type = actuator_type.clone();
            }
            if super::clean_device_model(&self.device.model).is_none()
                && let Some(clean_ty) = super::clean_device_model(&actuator_type)
            {
                self.device.model = clean_ty.to_owned();
            }
        }
        let sub_ver = str_f("sub_version");
        if !sub_ver.is_empty() {
            self.ctrl_config.sub_version = sub_ver;
        }
        self.ctrl_config.motor_type = u32_f("motor_type", self.ctrl_config.motor_type);
        self.ctrl_config.motor_hardware_type =
            u32_f("motor_hardware_type", self.ctrl_config.motor_hardware_type);
        self.ctrl_config.actuator_comm_hardware_type = u32_f(
            "actuator_comm_hardware_type",
            self.ctrl_config.actuator_comm_hardware_type,
        );
        self.ctrl_config.actuator_direction =
            i32_f("actuator_direction", self.ctrl_config.actuator_direction);
        let ratio = f64_f(
            "actuator_reduction_ratio",
            self.ctrl_config.actuator_reduction_ratio,
        );
        if ratio > 1.0 {
            self.ctrl_config.actuator_reduction_ratio = ratio;
        }
        self.ctrl_config.motor_vbus = u32_f("motor_vbus", self.ctrl_config.motor_vbus);
        self.ctrl_config.motor_direction =
            i32_f("motor_direction", self.ctrl_config.motor_direction);
        self.ctrl_config.motor_max_speed =
            f64_f("motor_max_speed", self.ctrl_config.motor_max_speed);
        self.ctrl_config.motor_max_acceleration = f64_f(
            "motor_max_acceleration",
            self.ctrl_config.motor_max_acceleration,
        );
        self.ctrl_config.motor_max_current =
            f64_f("motor_max_current", self.ctrl_config.motor_max_current);

        let poly_idx = poly_index_for_motor_type(self.ctrl_config.motor_type);
        self.tor2cur = TOR2CUR_TABLE[poly_idx];
        self.cur2tor = CUR2TOR_TABLE[poly_idx];
    }

    pub fn fast_send_no_ack(&self, cmd: u8, be_words: &[u32]) -> Result<(), String> {
        let mut pkt = Vec::with_capacity(1 + be_words.len() * 4);
        pkt.push(cmd);
        for &w in be_words {
            pkt.extend_from_slice(&w.to_be_bytes());
        }
        self.fast_sock
            .send(&pkt)
            .map_err(|e| format!("FSA v2 FAST 发送失败: {e}"))?;
        Ok(())
    }

    pub fn fast_send_ack(&mut self, cmd: u8, be_words: &[u32]) -> Result<u32, String> {
        let cnt = self.next_cnt();
        let mut pkt = Vec::with_capacity(5 + be_words.len() * 4);
        pkt.push(cmd);
        pkt.extend_from_slice(&cnt.to_be_bytes());
        for &w in be_words {
            pkt.extend_from_slice(&w.to_be_bytes());
        }
        drain_udp_socket(&self.fast_sock);
        let _ = self
            .fast_sock
            .set_read_timeout(Some(Duration::from_millis(120)));
        for attempt in 0..3 {
            self.fast_sock
                .send(&pkt)
                .map_err(|e| format!("FSA v2 FAST ACK 发送失败: {e}"))?;
            let mut rx = [0u8; 64];
            match self.fast_sock.recv(&mut rx) {
                Ok(n) if n >= 9 && rx[0] == cmd => {
                    let rx_cnt = u32::from_be_bytes([rx[1], rx[2], rx[3], rx[4]]);
                    if rx_cnt == cnt {
                        let ret = u32::from_be_bytes([rx[5], rx[6], rx[7], rx[8]]);
                        return Ok(ret);
                    }
                }
                Ok(_) => {}
                Err(e)
                    if attempt < 2
                        && matches!(
                            e.kind(),
                            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                        ) =>
                {
                    continue;
                }
                Err(e) => return Err(format!("FSA v2 FAST ACK (0x{cmd:02X}) 超时: {e}")),
            }
        }
        Err(format!("FSA v2 FAST ACK (0x{cmd:02X}) 多次重试无响应"))
    }

    pub fn fast_get_words(&self, cmd: u8, word_count: usize) -> Result<Vec<u32>, String> {
        let expected_bytes = 1 + word_count * 4;
        drain_udp_socket(&self.fast_sock);
        let _ = self
            .fast_sock
            .set_read_timeout(Some(Duration::from_millis(120)));
        for attempt in 0..2 {
            self.fast_sock
                .send(&[cmd])
                .map_err(|e| format!("FSA v2 FAST GET 发送失败: {e}"))?;
            let mut rx = [0u8; 128];
            match self.fast_sock.recv(&mut rx) {
                Ok(n) if n >= expected_bytes && rx[0] == cmd => {
                    let mut out = Vec::with_capacity(word_count);
                    for i in 0..word_count {
                        let base = 1 + i * 4;
                        out.push(u32::from_be_bytes([
                            rx[base],
                            rx[base + 1],
                            rx[base + 2],
                            rx[base + 3],
                        ]));
                    }
                    return Ok(out);
                }
                Ok(_) => {}
                Err(e)
                    if attempt == 0
                        && matches!(
                            e.kind(),
                            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                        ) =>
                {
                    continue;
                }
                Err(e) => return Err(format!("FSA v2 FAST GET (0x{cmd:02X}) 超时: {e}")),
            }
        }
        Err(format!("FSA v2 FAST GET (0x{cmd:02X}) 无响应"))
    }

    pub fn query_pvct_once(&mut self) -> Result<FsaV2Telemetry, String> {
        let words = self.fast_get_words(FAST_GET_PVCT, 4)?;
        let pos_deg = f32::from_bits(words[0]) as f64;
        let vel_deg_s = f32::from_bits(words[1]) as f64;
        let cur_a = f32::from_bits(words[2]) as f64;
        let tor_nm = f32::from_bits(words[3]) as f64;
        self.telemetry.seq = self.telemetry.seq.wrapping_add(1);
        self.telemetry.position_rad = pos_deg.to_radians();
        self.telemetry.velocity_rad_s = vel_deg_s.to_radians();
        self.telemetry.current_a = cur_a;
        self.telemetry.torque_nm = tor_nm;
        self.telemetry.em_torque_nm = current_to_torque_nm(
            cur_a,
            &self.cur2tor,
            self.ctrl_config.actuator_reduction_ratio,
        );
        Ok(self.telemetry)
    }

    pub fn query_aux_status(&mut self) -> Result<(), String> {
        if let Ok(t) = self.fast_get_words(FAST_GET_NTC_TEMP, 2) {
            self.telemetry.mos_temp_c = f32::from_bits(t[0]) as f64;
            self.telemetry.coil_temp_c = f32::from_bits(t[1]) as f64;
        }
        if let Ok(v) = self.fast_get_words(FAST_GET_VBUS, 1) {
            self.telemetry.vbus_v = f32::from_bits(v[0]) as f64;
        }
        if let Ok(err) = self.fast_get_words(FAST_GET_ERROR, 8) {
            for (i, w) in err.into_iter().take(8).enumerate() {
                self.telemetry.errors[i] = w;
            }
        }
        Ok(())
    }

    pub fn refresh_pid_pd(&mut self) -> Result<[f32; 5], String> {
        if let Ok(pid) = self.fast_get_words(FAST_GET_PID_PARAM, 3) {
            self.pid_pd[0] = f32::from_bits(pid[0]);
            self.pid_pd[1] = f32::from_bits(pid[1]);
            self.pid_pd[2] = f32::from_bits(pid[2]);
        }
        if let Ok(pd) = self.fast_get_words(FAST_GET_PD_PARAM, 2) {
            self.pid_pd[3] = f32::from_bits(pd[0]);
            self.pid_pd[4] = f32::from_bits(pd[1]);
        }
        Ok(self.pid_pd)
    }

    pub fn enable_subscribe(&mut self) -> Result<(), String> {
        let _ = self.comm_request(
            &json!({
                "property": "COMM_SET_SUBSCRIBE",
                "method": "SET",
                "reqTarget": "/subscribe",
                "reply_enable": true,
                "port": self.local_subs_port,
                "enable": 1,
                "position": 1,
                "velocity": 1,
                "current": 1,
                "torque": 1,
                "error": 1,
                "error_ext2": 1,
                "error_ext3": 1,
                "error_ext4": 1,
                "error_ext5": 1,
                "error_ext6": 1,
                "error_ext7": 1,
                "error_ext8": 1
            }),
            Duration::from_millis(300),
        )?;
        self.subs_enabled = true;
        let now = Instant::now();
        self.last_subs_rx_at = now;
        self.last_fast_poll_at = now;
        Ok(())
    }

    pub fn disable_subscribe(&mut self) {
        let _ = self.comm_request(
            &json!({
                "property": "COMM_SET_SUBSCRIBE",
                "method": "SET",
                "reqTarget": "/subscribe",
                "reply_enable": true,
                "port": self.local_subs_port,
                "enable": 0,
                "position": 0,
                "velocity": 0,
                "current": 0,
                "torque": 0,
                "error": 0,
                "error_ext2": 0,
                "error_ext3": 0,
                "error_ext4": 0,
                "error_ext5": 0,
                "error_ext6": 0,
                "error_ext7": 0,
                "error_ext8": 0
            }),
            Duration::from_millis(150),
        );
        self.subs_enabled = false;
    }

    pub fn poll_telemetry(&mut self) -> Result<(FsaV2Telemetry, bool), String> {
        let mut got_subs = false;
        let mut rx = [0u8; 256];
        while let Ok((n, _)) = self.subs_sock.recv_from(&mut rx) {
            if let Some(next) = parse_v2_subs_packet(
                &rx[..n],
                &self.cur2tor,
                self.ctrl_config.actuator_reduction_ratio,
                &self.telemetry,
            ) {
                self.telemetry = next;
                got_subs = true;
            }
        }

        if self.last_aux_poll_at.elapsed() >= Duration::from_millis(500) {
            self.last_aux_poll_at = Instant::now();
            let _ = self.query_aux_status();
        }

        if got_subs {
            let now = Instant::now();
            self.last_subs_rx_at = now;
            self.last_fast_poll_at = now;
            return Ok((self.telemetry, true));
        }

        let subs_stalled =
            !self.subs_enabled || self.last_subs_rx_at.elapsed() >= Duration::from_millis(80);
        if subs_stalled && self.last_fast_poll_at.elapsed() >= Duration::from_millis(25) {
            self.last_fast_poll_at = Instant::now();
            let tel = self.query_pvct_once()?;
            return Ok((tel, true));
        }
        Ok((self.telemetry, false))
    }

    pub fn enable_control(&mut self, v2_mode: u8) -> Result<(), String> {
        let snap = self.query_pvct_once().unwrap_or(self.telemetry);
        let pos_deg_bits = (snap.position_rad.to_degrees() as f32).to_bits();
        let zero_bits = 0.0f32.to_bits();
        match v2_mode {
            V2_MODE_POSITION => {
                self.fast_send_ack(
                    FAST_ACK_POSITION_CONTROL,
                    &[pos_deg_bits, zero_bits, zero_bits],
                )?;
                self.fast_send_ack(FAST_ACK_POSITION_MODE, &[])?;
            }
            V2_MODE_VELOCITY => {
                self.fast_send_ack(FAST_ACK_VELOCITY_CONTROL, &[zero_bits, zero_bits])?;
                self.fast_send_ack(FAST_ACK_VELOCITY_MODE, &[])?;
            }
            V2_MODE_CURRENT => {
                self.fast_send_ack(FAST_ACK_CURRENT_CONTROL, &[zero_bits])?;
                self.fast_send_ack(FAST_ACK_CURRENT_MODE, &[])?;
            }
            V2_MODE_PD => {
                self.fast_send_ack(FAST_ACK_PD_CONTROL, &[pos_deg_bits, zero_bits, zero_bits])?;
                self.fast_send_ack(FAST_ACK_PD_MODE, &[])?;
            }
            _ => {}
        }
        self.fast_send_ack(FAST_ACK_SERVO_ON, &[])?;
        Ok(())
    }

    pub fn disable_control(&mut self) -> Result<(), String> {
        if self.fast_send_ack(FAST_ACK_SERVO_OFF, &[]).is_err() {
            let _ = self.fast_send_no_ack(FAST_SET_SERVO_OFF, &[]);
        }
        Ok(())
    }

    pub fn clear_fault(&mut self) -> Result<(), String> {
        if self.fast_send_ack(FAST_ACK_CLEAR_FAULT, &[]).is_err() {
            let _ = self.ctrl_request(
                &json!({
                    "property": "CTRL_SET_CLEAR_FAULT",
                    "method": "SET",
                    "reqTarget": "/control_word",
                    "reply_enable": true,
                    "control_word": 0x86
                }),
                Duration::from_millis(250),
            );
        }
        let _ = self.query_aux_status();
        Ok(())
    }

    pub fn stream_position(
        &self,
        pos_rad: f64,
        vel_ff_rad_s: f64,
        tor_ff_nm: f64,
    ) -> Result<(), String> {
        let pos_deg = (pos_rad.to_degrees() as f32).to_bits();
        let vel_deg = (vel_ff_rad_s.to_degrees() as f32).to_bits();
        let cur_ff = (torque_to_current_a(
            tor_ff_nm,
            &self.tor2cur,
            self.ctrl_config.actuator_reduction_ratio,
        ) as f32)
            .to_bits();
        self.fast_send_no_ack(FAST_SET_POSITION_CONTROL, &[pos_deg, vel_deg, cur_ff])
    }

    pub fn stream_velocity(&self, vel_rad_s: f64, tor_ff_nm: f64) -> Result<(), String> {
        let vel_deg = (vel_rad_s.to_degrees() as f32).to_bits();
        let cur_ff = (torque_to_current_a(
            tor_ff_nm,
            &self.tor2cur,
            self.ctrl_config.actuator_reduction_ratio,
        ) as f32)
            .to_bits();
        self.fast_send_no_ack(FAST_SET_VELOCITY_CONTROL, &[vel_deg, cur_ff])
    }

    pub fn stream_torque(&self, torque_nm: f64) -> Result<(), String> {
        let cur_a = (torque_to_current_a(
            torque_nm,
            &self.tor2cur,
            self.ctrl_config.actuator_reduction_ratio,
        ) as f32)
            .to_bits();
        self.fast_send_no_ack(FAST_SET_CURRENT_CONTROL, &[cur_a])
    }

    pub fn stream_current(&self, current_a: f64) -> Result<(), String> {
        self.fast_send_no_ack(FAST_SET_CURRENT_CONTROL, &[(current_a as f32).to_bits()])
    }

    pub fn stream_pd(&self, pos_rad: f64, vel_rad_s: f64, tor_ff_nm: f64) -> Result<(), String> {
        let pos_deg = (pos_rad.to_degrees() as f32).to_bits();
        let vel_deg = (vel_rad_s.to_degrees() as f32).to_bits();
        let tor_ff = (tor_ff_nm as f32).to_bits();
        self.fast_send_no_ack(FAST_SET_PD_CONTROL, &[pos_deg, vel_deg, tor_ff])
    }

    pub fn set_pid_imm(&mut self, pos_kp: f32, vel_kp: f32, vel_ki: f32) -> Result<(), String> {
        self.fast_send_ack(
            FAST_ACK_PID_PARAM_IMM,
            &[pos_kp.to_bits(), vel_kp.to_bits(), vel_ki.to_bits()],
        )?;
        self.pid_pd[0] = pos_kp;
        self.pid_pd[1] = vel_kp;
        self.pid_pd[2] = vel_ki;
        Ok(())
    }

    pub fn set_pd_imm(&mut self, pd_kp: f32, pd_kd: f32) -> Result<(), String> {
        self.fast_send_ack(FAST_ACK_PD_PARAM_IMM, &[pd_kp.to_bits(), pd_kd.to_bits()])?;
        self.pid_pd[3] = pd_kp;
        self.pid_pd[4] = pd_kd;
        Ok(())
    }

    pub fn save_parameters(&mut self) -> Result<(), String> {
        self.ctrl_request(
            &json!({
                "property": "CTRL_SET_PID_PARAM",
                "method": "SET",
                "reqTarget": "/pid_param",
                "reply_enable": true,
                "control_position_kp": self.pid_pd[0],
                "control_velocity_kp": self.pid_pd[1],
                "control_velocity_ki": self.pid_pd[2],
                "control_PD_kp": self.pid_pd[3],
                "control_PD_kd": self.pid_pd[4]
            }),
            Duration::from_millis(400),
        )?;
        self.ctrl_request(
            &json!({
                "property": "",
                "method": "SET",
                "reqTarget": "/control_param",
                "reply_enable": true,
                "motor_max_speed": self.ctrl_config.motor_max_speed,
                "motor_max_acceleration": self.ctrl_config.motor_max_acceleration,
                "motor_max_current": self.ctrl_config.motor_max_current
            }),
            Duration::from_millis(400),
        )?;
        Ok(())
    }

    pub fn reboot(&mut self) -> Result<(), String> {
        let _ = self.disable_control();
        self.disable_subscribe();
        let _ = self.ctrl_request(
            &json!({
                "property": "CTRL_REBOOT",
                "method": "SET",
                "reqTarget": "/reboot",
                "reply_enable": true
            }),
            Duration::from_millis(300),
        );
        Ok(())
    }
}

impl Drop for FsaV2Client {
    fn drop(&mut self) {
        if self.subs_enabled {
            self.disable_subscribe();
        }
    }
}
