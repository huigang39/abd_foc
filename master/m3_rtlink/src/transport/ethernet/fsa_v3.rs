use super::{
    FsaDiscoveredDevice, FsaEndpoint, clean_device_model, discover_outbound_ipv4,
    parse_root_json_to_device, trim_c_json_bytes,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket},
    time::{Duration, Instant},
};

pub const RMA_SAVE_MAGIC: u32 = 0x3333_3333;

pub const ADDR_PARAM_SAVE: u16 = 0;
pub const ADDR_BASE_DIRECTION: u16 = 1;
pub const ADDR_BASE_OUTPUT_RATIO: u16 = 2;
pub const ADDR_BASE_MAX_POS_RAD: u16 = 3;
pub const ADDR_BASE_MIN_POS_RAD: u16 = 4;
pub const ADDR_BASE_MAX_VEL_RAD_S: u16 = 5;
pub const ADDR_BASE_MAX_CUR_A: u16 = 6;
pub const ADDR_BASE_MAX_TORQUE_NM: u16 = 7;
pub const ADDR_BASE_MAX_ACC_RAD_SS: u16 = 8;
pub const ADDR_BASE_LPF_POS_WC: u16 = 9;
pub const ADDR_BASE_LPF_VEL_WC: u16 = 10;
pub const ADDR_BASE_LPF_CUR_WC: u16 = 11;

pub const ADDR_CTRL_POS_DIV: u16 = 136;
pub const ADDR_CTRL_POS_KP: u16 = 137;
pub const ADDR_CTRL_POS_KD: u16 = 138;
pub const ADDR_CTRL_VEL_DIV: u16 = 139;
pub const ADDR_CTRL_VEL_KP: u16 = 140;
pub const ADDR_CTRL_VEL_KI: u16 = 141;
pub const ADDR_CTRL_VEL_LPF_WC: u16 = 142;
pub const ADDR_CTRL_CUR_DIV: u16 = 143;
pub const ADDR_CTRL_CUR_WC: u16 = 144;
pub const ADDR_CTRL_CUR_LOW_GAIN: u16 = 145;
pub const ADDR_CTRL_PD_DIV: u16 = 146;
pub const ADDR_CTRL_PD_KP: u16 = 147;
pub const ADDR_CTRL_PD_KD: u16 = 148;

pub const ADDR_FUNC_CTRL_MODE: u16 = 165;
pub const ADDR_FUNC_THETA_SOURCE: u16 = 166;
pub const ADDR_FUNC_FRICTION_COMP: u16 = 167;
pub const ADDR_FUNC_LOAD_COMP: u16 = 168;
pub const ADDR_FUNC_COGGING_COMP: u16 = 169;
pub const ADDR_FUNC_OUT_SHAFT_EN: u16 = 170;

pub const ADDR_MOTOR_NPP: u16 = 187;
pub const ADDR_MOTOR_RS: u16 = 188;
pub const ADDR_MOTOR_LD: u16 = 189;
pub const ADDR_MOTOR_LQ: u16 = 190;
pub const ADDR_MOTOR_FLUX_WB: u16 = 191;
pub const ADDR_MOTOR_KV: u16 = 192;
pub const ADDR_MOTOR_INERTIA: u16 = 193;

pub const ADDR_ERR_IQ_OVER_CUR: u16 = 352;
pub const ADDR_ERR_MOS_OVER_TEMP: u16 = 355;
pub const ADDR_ERR_COIL_OVER_TEMP: u16 = 356;
pub const ADDR_ERR_POS_MAX_RAD: u16 = 360;
pub const ADDR_ERR_POS_MIN_RAD: u16 = 361;
pub const ADDR_ERR_OVER_VBUS: u16 = 365;
pub const ADDR_ERR_UNDER_VBUS: u16 = 366;

pub const ADDR_ACTUATOR_TYPE: u16 = 1008;
pub const ADDR_ACTUATOR_SUBVERSION: u16 = 1016;

pub const ADDR_RT_CONTROL_MODE: u16 = 1024;
pub const ADDR_RT_CONTROL_WORD: u16 = 1025;
pub const ADDR_RT_WORK_MODE: u16 = 1026;

pub const ADDR_RT_SET_P: u16 = 1034;
pub const ADDR_RT_SET_V: u16 = 1035;
pub const ADDR_RT_SET_C: u16 = 1036;
pub const ADDR_RT_SET_T: u16 = 1037;
pub const ADDR_RT_SET_V_FF: u16 = 1038;
pub const ADDR_RT_SET_C_FF: u16 = 1039;
pub const ADDR_RT_SET_T_FF: u16 = 1040;

pub const ADDR_RT_GET_P: u16 = 1049;
pub const ADDR_RT_GET_V: u16 = 1050;
pub const ADDR_RT_GET_C: u16 = 1051;
pub const ADDR_RT_GET_T: u16 = 1052;
pub const ADDR_RT_GET_TE: u16 = 1053;

pub const ADDR_RT_PID_P_KP: u16 = 1061;
pub const ADDR_RT_PID_V_KP: u16 = 1062;
pub const ADDR_RT_PID_V_KI: u16 = 1063;
pub const ADDR_RT_PD_KP: u16 = 1064;
pub const ADDR_RT_PD_KD: u16 = 1065;
pub const ADDR_RT_CUR_POS_KP: u16 = 1066;
pub const ADDR_RT_CUR_VEL_KP: u16 = 1067;
pub const ADDR_RT_CUR_VEL_KI: u16 = 1068;

pub const ADDR_RT_ERROR_BASE: u16 = 1074;
pub const ADDR_RT_TEMP_MOS: u16 = 1082;
pub const ADDR_RT_TEMP_COIL: u16 = 1083;
pub const ADDR_RT_VBUS: u16 = 1084;

pub const ADDR_RT_TIMEOUT_MS: u16 = 1093;
pub const ADDR_RT_TIMEOUT_P_KP: u16 = 1094;
pub const ADDR_RT_TIMEOUT_V_KP: u16 = 1095;
pub const ADDR_RT_TIMEOUT_V_KI: u16 = 1096;

pub const ADDR_SUBS_ITEM_NUM: u16 = 1280;
pub const ADDR_SUBS_KEEPALIVE_MS: u16 = 1281;
pub const ADDR_SUBS_REMOTE_IP: u16 = 1282;
pub const ADDR_SUBS_REMOTE_PORT: u16 = 1283;
pub const ADDR_SUBS_ITEM_BASE: u16 = 1284;

pub const CTRL_WORD_NONE: u32 = 0x0000;
pub const CTRL_WORD_SERVO_OFF: u32 = 0xF001;
pub const CTRL_WORD_SERVO_ON: u32 = 0xF002;
pub const CTRL_WORD_CLEAR_FAULT: u32 = 0xF086;
pub const CTRL_WORD_CALIBRATE: u32 = 0x101F;
pub const CTRL_WORD_ABS_ZERO: u32 = 0x104F;

pub const V3_MODE_NONE: u32 = 0;
pub const V3_MODE_CURRENT: u32 = 1;
pub const V3_MODE_VELOCITY: u32 = 2;
pub const V3_MODE_POSITION: u32 = 3;
pub const V3_MODE_TORQUE: u32 = 4;
pub const V3_MODE_TORQUE_VEL: u32 = 5;
pub const V3_MODE_TORQUE_POS: u32 = 6;
pub const V3_MODE_PD: u32 = 7;
pub const V3_MODE_BRAKE: u32 = 8;

const RMA_CMD_READ: u16 = 0;
const RMA_CMD_WRITE_ONLY: u16 = 1;
const RMA_CMD_WRITE_FEEDBACK: u16 = 2;
const RMA_ATOMIC_WAIT_50US: u32 = 3;

pub const V3_ERROR2_TYPE_MASK: u32 = 0x0000_0003;
pub const V3_SENSOR_ENCODER1: u32 = 0x01;
pub const V3_SENSOR_LINEAR_HALL: u32 = 0x02;
pub const V3_SENSOR_ENCODER2: u32 = 0x03;
pub const V3_ERROR2_ENC1_WARN_MASK: u32 = 0x01E0_0000;
pub const V3_ERROR3_WARN_MASK: u32 = 0x0000_00FF;
pub const V3_ERROR8_INFO_MASK: u32 = 0x0000_00BF;
pub const V3_ERROR8_WARN_MASK: u32 = 0x0000_0100;
pub const V3_WORK_MODE_FAULT: u32 = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FsaV3Telemetry {
    pub seq: u64,
    pub position_rad: f64,
    pub velocity_rad_s: f64,
    pub current_a: f64,
    pub torque_nm: f64,
    pub em_torque_nm: f64,
    pub mos_temp_c: f64,
    pub coil_temp_c: f64,
    pub vbus_v: f64,
    pub work_mode: u32,
    pub errors: [u32; 8],
}

impl FsaV3Telemetry {
    pub fn sensor_type(&self) -> u32 {
        self.errors[1] & V3_ERROR2_TYPE_MASK
    }

    pub fn fault_and_warning_words(&self) -> ([u32; 6], [u32; 6]) {
        let mut faults = [0u32; 6];
        let mut warnings = [0u32; 6];
        faults[0] = self.errors[0];

        let stype = self.sensor_type();
        let err2 = self.errors[1] & !V3_ERROR2_TYPE_MASK;
        match stype {
            V3_SENSOR_ENCODER1 => {
                warnings[1] = err2 & V3_ERROR2_ENC1_WARN_MASK;
                faults[1] = err2 & !V3_ERROR2_ENC1_WARN_MASK;
            }
            V3_SENSOR_LINEAR_HALL | V3_SENSOR_ENCODER2 => {
                faults[1] = err2;
            }
            _ => {}
        }

        warnings[2] = self.errors[2] & V3_ERROR3_WARN_MASK;
        faults[2] = self.errors[2] & !V3_ERROR3_WARN_MASK;

        let err8 = self.errors[7] & !V3_ERROR8_INFO_MASK;
        warnings[3] = err8 & V3_ERROR8_WARN_MASK;
        faults[3] = err8 & !V3_ERROR8_WARN_MASK;
        (faults, warnings)
    }

    pub fn any_fault(&self) -> bool {
        let (faults, _) = self.fault_and_warning_words();
        self.work_mode == V3_WORK_MODE_FAULT || faults.iter().any(|&w| w != 0)
    }

    pub fn any_warning(&self) -> bool {
        let (_, warnings) = self.fault_and_warning_words();
        warnings.iter().any(|&w| w != 0)
    }

    pub fn any_error(&self) -> bool {
        self.any_fault()
    }

    pub fn primary_error(&self) -> u32 {
        let (faults, _) = self.fault_and_warning_words();
        faults.into_iter().find(|&e| e != 0).unwrap_or(0)
    }
}

pub fn encode_rmaio_frame_head(
    atomic_wait: u32,
    direct_write: bool,
    no_response: bool,
    cnt: u16,
) -> [u8; 4] {
    let head = ((atomic_wait & 0x7) << 11)
        | (u32::from(direct_write) << 14)
        | (u32::from(no_response) << 15)
        | (u32::from(cnt) << 16);
    head.to_le_bytes()
}

pub fn encode_rmaio_item_head(cmd: u16, addr: u16, len: usize) -> [u8; 2] {
    let clamped_len = len.clamp(1, 8) as u16;
    let raw = (cmd & 0x3) | (((clamped_len - 1) & 0x7) << 2) | ((addr & 0x7FF) << 5);
    raw.to_le_bytes()
}

pub fn encode_rma_subs_item(addr: u16, len: usize, freq_hz: u16) -> u32 {
    let clamped_len = len.clamp(1, 8) as u32;
    let low = (((clamped_len - 1) & 0x7) << 2) | ((u32::from(addr) & 0x7FF) << 5);
    low | (u32::from(freq_hz) << 16)
}

pub struct RmaPacketBuilder {
    buf: Vec<u8>,
}

impl RmaPacketBuilder {
    pub fn new(direct_write: bool, no_response: bool, cnt: u16) -> Self {
        let mut buf = Vec::with_capacity(128);
        buf.extend_from_slice(&encode_rmaio_frame_head(
            RMA_ATOMIC_WAIT_50US,
            direct_write,
            no_response,
            cnt,
        ));
        Self { buf }
    }

    pub fn add_read(&mut self, addr: u16, len: usize) {
        let mut offset = 0usize;
        while offset < len {
            let chunk = (len - offset).min(8);
            self.buf.extend_from_slice(&encode_rmaio_item_head(
                RMA_CMD_READ,
                addr + offset as u16,
                chunk,
            ));
            offset += chunk;
        }
    }

    pub fn add_write_only(&mut self, addr: u16, words: &[u32]) {
        let mut offset = 0usize;
        while offset < words.len() {
            let chunk = (words.len() - offset).min(8);
            self.buf.extend_from_slice(&encode_rmaio_item_head(
                RMA_CMD_WRITE_ONLY,
                addr + offset as u16,
                chunk,
            ));
            for &w in &words[offset..offset + chunk] {
                self.buf.extend_from_slice(&w.to_le_bytes());
            }
            offset += chunk;
        }
    }

    pub fn add_write_feedback(&mut self, addr: u16, words: &[u32]) {
        let mut offset = 0usize;
        while offset < words.len() {
            let chunk = (words.len() - offset).min(8);
            self.buf.extend_from_slice(&encode_rmaio_item_head(
                RMA_CMD_WRITE_FEEDBACK,
                addr + offset as u16,
                chunk,
            ));
            for &w in &words[offset..offset + chunk] {
                self.buf.extend_from_slice(&w.to_le_bytes());
            }
            offset += chunk;
        }
    }

    pub fn finish(self) -> Vec<u8> {
        self.buf
    }
}

pub fn parse_rmaio_response(packet: &[u8], mem: &mut [u32; 2048]) -> Result<u16, String> {
    if packet.len() < 4 {
        return Err("FSA v3 RMAIO 响应帧长度不足 4 字节".into());
    }
    let head = u32::from_le_bytes([packet[0], packet[1], packet[2], packet[3]]);
    let version = head & 0xF;
    let frame_type = (head >> 4) & 0xF;
    if version != 0 || frame_type != 0 {
        return Err(format!(
            "FSA v3 RMAIO 响应帧头异常 (version={version}, type={frame_type})"
        ));
    }
    let cnt = (head >> 16) as u16;
    let mut idx = 4usize;
    while idx < packet.len() {
        if packet.len() - idx < 2 {
            return Err("FSA v3 RMAIO 数据项头截断".into());
        }
        let dhead = u16::from_le_bytes([packet[idx], packet[idx + 1]]);
        idx += 2;
        let cmd = dhead & 0x3;
        let len = (((dhead >> 2) & 0x7) + 1) as usize;
        let addr = ((dhead >> 5) & 0x7FF) as usize;
        match cmd {
            0 => {
                let bytes_needed = len * 4;
                if packet.len() - idx < bytes_needed {
                    return Err("FSA v3 RMAIO 读取载荷截断".into());
                }
                for i in 0..len {
                    let base = idx + i * 4;
                    let w = u32::from_le_bytes([
                        packet[base],
                        packet[base + 1],
                        packet[base + 2],
                        packet[base + 3],
                    ]);
                    if addr + i < mem.len() {
                        mem[addr + i] = w;
                    }
                }
                idx += bytes_needed;
            }
            1 => {}
            2 => {
                if packet.len() - idx < 4 {
                    return Err("FSA v3 RMAIO 写入反馈状态字截断".into());
                }
                let status = u32::from_le_bytes([
                    packet[idx],
                    packet[idx + 1],
                    packet[idx + 2],
                    packet[idx + 3],
                ]);
                idx += 4;
                for i in 0..len {
                    let nib = (status >> (i * 4)) & 0xF;
                    if nib != 0 && nib != 0xF {
                        return Err(format!(
                            "FSA v3 RMAIO 地址 {} 写入返回错误状态 0x{nib:X}",
                            addr + i
                        ));
                    }
                }
            }
            3 => {
                return Err(format!("FSA v3 RMAIO 非法访问地址 {addr}"));
            }
            _ => unreachable!(),
        }
    }
    Ok(cnt)
}

pub fn parse_rma_subs_frame(packet: &[u8], mem: &mut [u32; 2048]) -> Result<u16, String> {
    if packet.len() < 4 {
        return Err("FSA v3 RMA_SUBS 帧长度不足 4 字节".into());
    }
    let head = u32::from_le_bytes([packet[0], packet[1], packet[2], packet[3]]);
    let version = head & 0xF;
    let frame_type = (head >> 4) & 0xF;
    if version != 0 || frame_type != 3 {
        return Err(format!(
            "FSA v3 RMA_SUBS 帧头不匹配 (version={version}, type={frame_type})"
        ));
    }
    let cnt = (head >> 16) as u16;
    let mut idx = 4usize;
    while idx < packet.len() {
        if packet.len() - idx < 2 {
            break;
        }
        let dhead = u16::from_le_bytes([packet[idx], packet[idx + 1]]);
        idx += 2;
        let len = (((dhead >> 2) & 0x7) + 1) as usize;
        let addr = ((dhead >> 5) & 0x7FF) as usize;
        let needed = len * 4;
        if packet.len() - idx < needed {
            break;
        }
        for i in 0..len {
            let base = idx + i * 4;
            let w = u32::from_le_bytes([
                packet[base],
                packet[base + 1],
                packet[base + 2],
                packet[base + 3],
            ]);
            if addr + i < mem.len() {
                mem[addr + i] = w;
            }
        }
        idx += needed;
    }
    Ok(cnt)
}

fn decode_rma_ascii(words: &[u32]) -> String {
    let mut bytes = Vec::with_capacity(words.len() * 4);
    for &w in words {
        bytes.extend_from_slice(&w.to_le_bytes());
    }
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).trim().to_owned()
}

pub fn decode_rma_ascii_str(words: &[u32]) -> String {
    decode_rma_ascii(words)
}

pub fn query_v3_rma_model(endpoint: FsaEndpoint, timeout: Duration) -> Option<String> {
    let bind_ip = if endpoint.ip.is_loopback() {
        Ipv4Addr::LOCALHOST
    } else {
        discover_outbound_ipv4(endpoint.ip, endpoint.ports.rmaio).unwrap_or(Ipv4Addr::UNSPECIFIED)
    };
    let rmaio_sock = UdpSocket::bind(SocketAddrV4::new(bind_ip, 0)).ok()?;
    rmaio_sock
        .connect(SocketAddrV4::new(endpoint.ip, endpoint.ports.rmaio))
        .ok()?;
    let step_wait = timeout.clamp(Duration::from_millis(40), Duration::from_millis(200));
    let _ = rmaio_sock.set_read_timeout(Some(step_wait));
    let mut rx = [0u8; 512];
    for attempt in 0..2u16 {
        let mut pkt = RmaPacketBuilder::new(false, false, attempt + 1);
        pkt.add_read(ADDR_ACTUATOR_TYPE, 8);
        let _ = rmaio_sock.send(&pkt.finish());
        if let Ok(n) = rmaio_sock.recv(&mut rx)
            && n >= 4
        {
            let mut mem = Box::new([0u32; 2048]);
            if parse_rmaio_response(&rx[..n], &mut mem).is_ok() {
                let raw = decode_rma_ascii(
                    &mem[ADDR_ACTUATOR_TYPE as usize..ADDR_ACTUATOR_TYPE as usize + 8],
                );
                if let Some(clean) = clean_device_model(&raw) {
                    return Some(clean.to_owned());
                }
            }
        }
    }
    None
}

pub fn probe_v3_device_identity(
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
    let _ = comm_sock.set_read_timeout(Some(step_timeout));

    let req_root = serde_json::to_vec(&json!({
        "method": "GET",
        "reqTarget": "/",
        "property": ""
    }))
    .ok()?;
    let mut dev = None;
    let mut rx = [0u8; 2048];
    for _ in 0..2 {
        let _ = comm_sock.send(&req_root);
        if let Ok(n) = comm_sock.recv(&mut rx)
            && n > 0
            && let Ok(val) = serde_json::from_slice::<Value>(trim_c_json_bytes(&rx[..n]))
            && let Some(mut parsed) = parse_root_json_to_device(endpoint, &val)
        {
            parsed.protocol = "fsa_v3".into();
            dev = Some(parsed);
            break;
        }
    }
    let mut device = dev?;

    if let Ok(req_custom) = serde_json::to_vec(&json!({
        "method": "GET",
        "reqTarget": "/custom",
        "cnt": "    1",
        "name": true,
        "type": true,
        "mcu_fw_version": true,
        "mac_address": true,
        "uid": true,
        "sn": true
    })) {
        let _ = comm_sock.send(&req_custom);
        if let Ok(n) = comm_sock.recv(&mut rx)
            && n > 0
            && let Ok(custom) = serde_json::from_slice::<Value>(trim_c_json_bytes(&rx[..n]))
        {
            if let Some(fw) = custom
                .get("mcu_fw_version")
                .and_then(Value::as_str)
                .map(|s| s.trim().trim_start_matches(['v', 'V']))
                .filter(|s| !s.is_empty())
            {
                device.firmware_version = fw.to_owned();
            }
            if let Some(name) = custom
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                device.name = name.to_owned();
            }
            if let Some(ty) = custom
                .get("type")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                device.actuator_type = ty.to_owned();
                if clean_device_model(&device.model).is_none()
                    && let Some(clean_ty) = clean_device_model(ty)
                {
                    device.model = clean_ty.to_owned();
                }
            }
            if let Some(sn) = custom
                .get("sn")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                device.serial_number = sn.to_owned();
            }
            if let Some(uid) = custom
                .get("uid")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                device.uid = uid.to_owned();
            }
        }
    }

    if clean_device_model(&device.model).is_none()
        && let Some(rma_model) = query_v3_rma_model(endpoint, Duration::from_millis(120))
    {
        device.model = rma_model.clone();
        if clean_device_model(&device.actuator_type).is_none() {
            device.actuator_type = rma_model;
        }
    }
    Some(device)
}

pub fn send_v3_safe_pre_ota(endpoint: FsaEndpoint) -> Result<(), String> {
    let bind_ip = if endpoint.ip.is_loopback() {
        Ipv4Addr::LOCALHOST
    } else {
        Ipv4Addr::UNSPECIFIED
    };
    let sock = UdpSocket::bind(SocketAddrV4::new(bind_ip, 0))
        .map_err(|e| format!("绑定 FSA v3 RMAIO 套接字失败: {e}"))?;
    let _ = sock.set_read_timeout(Some(Duration::from_millis(200)));
    let mut pkt = RmaPacketBuilder::new(true, false, 1);
    pkt.add_write_feedback(ADDR_RT_CONTROL_WORD, &[CTRL_WORD_SERVO_OFF]);
    pkt.add_write_feedback(ADDR_SUBS_ITEM_NUM, &[0]);
    let _ = sock.send_to(&pkt.finish(), SocketAddr::V4(endpoint.rmaio_addr()));
    let mut rx = [0u8; 256];
    let _ = sock.recv_from(&mut rx);
    Ok(())
}

pub struct FsaV3Client {
    pub endpoint: FsaEndpoint,
    pub device: FsaDiscoveredDevice,
    pub actuator_type_str: String,
    pub subversion_str: String,
    comm_sock: UdpSocket,
    rmaio_sock: UdpSocket,
    subs_sock: UdpSocket,
    local_ip: Ipv4Addr,
    local_subs_port: u16,
    cnt: u16,
    comm_cnt: u16,
    pub mem: Box<[u32; 2048]>,
    pub telemetry: FsaV3Telemetry,
    last_subs_cnt: Option<u16>,
    last_subs_rx_at: Instant,
    keepalive_ms: u32,
    last_keepalive_at: Instant,
    last_aux_poll_at: Instant,
    last_stream_words: Option<[u32; 7]>,
    last_stream_at: Instant,
    subs_enabled: bool,
}

fn drain_udp_socket(sock: &UdpSocket) {
    if sock.set_nonblocking(true).is_ok() {
        let mut scrap = [0u8; 1480];
        while sock.recv(&mut scrap).is_ok() {}
        let _ = sock.set_nonblocking(false);
    }
}

impl FsaV3Client {
    pub fn connect(host: &str, subscribe_hz: u16) -> Result<Self, String> {
        let endpoint = FsaEndpoint::parse(host)?;
        let local_ip = discover_outbound_ipv4(endpoint.ip, endpoint.ports.comm)?;
        let bind_ip = if endpoint.ip.is_loopback() {
            Ipv4Addr::LOCALHOST
        } else {
            local_ip
        };

        let comm_sock = UdpSocket::bind(SocketAddrV4::new(bind_ip, 0))
            .map_err(|e| format!("绑定 FSA v3 COMM 套接字失败: {e}"))?;
        comm_sock
            .connect(SocketAddrV4::new(endpoint.ip, endpoint.ports.comm))
            .map_err(|e| format!("连接 FSA v3 COMM 端口失败: {e}"))?;
        let _ = comm_sock.set_read_timeout(Some(Duration::from_millis(350)));

        let rmaio_sock = UdpSocket::bind(SocketAddrV4::new(bind_ip, 0))
            .map_err(|e| format!("绑定 FSA v3 RMAIO 套接字失败: {e}"))?;
        rmaio_sock
            .connect(SocketAddrV4::new(endpoint.ip, endpoint.ports.rmaio))
            .map_err(|e| format!("连接 FSA v3 RMAIO 端口失败: {e}"))?;
        let _ = rmaio_sock.set_read_timeout(Some(Duration::from_millis(250)));

        let subs_sock = UdpSocket::bind(SocketAddrV4::new(bind_ip, 0))
            .map_err(|e| format!("绑定 FSA v3 RMA_SUB 套接字失败: {e}"))?;
        let local_subs_port = match subs_sock
            .local_addr()
            .map_err(|e| format!("读取 RMA_SUB 本地端口失败: {e}"))?
        {
            SocketAddr::V4(v4) => v4.port(),
            _ => return Err("RMA_SUB 仅支持 IPv4".into()),
        };
        let _ = subs_sock.set_nonblocking(true);

        let mut client = Self {
            endpoint,
            device: FsaDiscoveredDevice {
                ip: endpoint.ip.to_string(),
                endpoint: endpoint.canonical_host(),
                protocol: "fsa_v3".into(),
                ..FsaDiscoveredDevice::default()
            },
            actuator_type_str: String::new(),
            subversion_str: String::new(),
            comm_sock,
            rmaio_sock,
            subs_sock,
            local_ip: bind_ip,
            local_subs_port,
            cnt: 1,
            comm_cnt: 0,
            mem: Box::new([0u32; 2048]),
            telemetry: FsaV3Telemetry::default(),
            last_subs_cnt: None,
            last_subs_rx_at: Instant::now(),
            keepalive_ms: 2_000,
            last_keepalive_at: Instant::now(),
            last_aux_poll_at: Instant::now(),
            last_stream_words: None,
            last_stream_at: Instant::now(),
            subs_enabled: false,
        };

        client.refresh_device_info()?;
        client.prime_initial_memory()?;
        let _ = client.enable_subscribe(subscribe_hz.clamp(10, 1000));
        Ok(client)
    }

    fn next_cnt(&mut self) -> u16 {
        let c = self.cnt;
        self.cnt = self.cnt.wrapping_add(1);
        if self.cnt == 0 {
            self.cnt = 1;
        }
        c
    }

    fn next_comm_cnt_str(&mut self) -> String {
        let c = self.comm_cnt;
        self.comm_cnt = self.comm_cnt.wrapping_add(1);
        format!("{c:5}")
    }

    pub fn comm_request(&mut self, req: &Value, timeout: Duration) -> Result<Value, String> {
        let _ = self
            .comm_sock
            .set_read_timeout(Some(timeout.max(Duration::from_millis(50))));
        let raw = serde_json::to_vec(req).map_err(|e| e.to_string())?;
        for attempt in 0..3 {
            self.comm_sock
                .send(&raw)
                .map_err(|e| format!("发送 FSA v3 COMM 请求失败: {e}"))?;
            let mut rx = [0u8; 2048];
            match self.comm_sock.recv(&mut rx) {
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
                Err(e) => {
                    return Err(format!(
                        "FSA v3 ({}) COMM (端口 {}) 响应超时: {e}",
                        self.endpoint.canonical_host(),
                        self.endpoint.ports.comm
                    ));
                }
            }
        }
        Err(format!(
            "FSA v3 ({}) COMM 多次重试无响应",
            self.endpoint.canonical_host()
        ))
    }

    pub fn refresh_device_info(&mut self) -> Result<(), String> {
        let root = self.comm_request(
            &json!({
                "method": "GET",
                "reqTarget": "/",
                "property": ""
            }),
            Duration::from_millis(350),
        )?;
        if let Some(mut dev) = parse_root_json_to_device(self.endpoint, &root) {
            dev.protocol = "fsa_v3".into();
            self.device = dev;
        }
        let cnt = self.next_comm_cnt_str();
        if let Ok(custom) = self.comm_request(
            &json!({
                "method": "GET",
                "reqTarget": "/custom",
                "cnt": cnt,
                "name": true,
                "type": true,
                "mcu_fw_version": true,
                "mac_address": true,
                "uid": true,
                "sn": true
            }),
            Duration::from_millis(220),
        ) {
            if let Some(fw) = custom
                .get("mcu_fw_version")
                .and_then(Value::as_str)
                .map(|s| s.trim().trim_start_matches(['v', 'V']))
                .filter(|s| !s.is_empty())
            {
                self.device.firmware_version = fw.to_owned();
            }
            if let Some(name) = custom
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                self.device.name = name.to_owned();
            }
            if let Some(ty) = custom
                .get("type")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                self.device.actuator_type = ty.to_owned();
            }
            if let Some(sn) = custom
                .get("sn")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                self.device.serial_number = sn.to_owned();
            }
            if let Some(uid) = custom
                .get("uid")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                self.device.uid = uid.to_owned();
            }
        }
        Ok(())
    }

    pub fn exchange_rmaio(&mut self, tx: &[u8], timeout: Duration) -> Result<u16, String> {
        let step_timeout = timeout.clamp(Duration::from_millis(25), Duration::from_millis(200));
        let expected_cnt = (tx.len() >= 4).then(|| u16::from_le_bytes([tx[2], tx[3]]));
        drain_udp_socket(&self.rmaio_sock);
        let _ = self.rmaio_sock.set_read_timeout(Some(step_timeout));
        for attempt in 0..2 {
            self.rmaio_sock
                .send(tx)
                .map_err(|e| format!("FSA v3 RMAIO 发送失败: {e}"))?;
            let attempt_start = Instant::now();
            let mut rx = [0u8; 1480];
            loop {
                match self.rmaio_sock.recv(&mut rx) {
                    Ok(n) if n >= 4 => {
                        let head = u32::from_le_bytes([rx[0], rx[1], rx[2], rx[3]]);
                        let rx_cnt = (head >> 16) as u16;
                        if expected_cnt.is_some_and(|exp| rx_cnt != exp) {
                            if attempt_start.elapsed() < step_timeout {
                                continue;
                            }
                            break;
                        }
                        return parse_rmaio_response(&rx[..n], &mut self.mem);
                    }
                    Ok(_) => {
                        if attempt_start.elapsed() >= step_timeout {
                            break;
                        }
                    }
                    Err(e)
                        if attempt == 0
                            && matches!(
                                e.kind(),
                                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                            ) =>
                    {
                        break;
                    }
                    Err(e) => {
                        return Err(format!("FSA v3 RMAIO 通信超时: {e}"));
                    }
                }
            }
        }
        Err("FSA v3 RMAIO 多次重试无响应".into())
    }

    fn prime_initial_memory(&mut self) -> Result<(), String> {
        let cnt = self.next_cnt();
        let mut pkt = RmaPacketBuilder::new(false, false, cnt);
        pkt.add_read(ADDR_BASE_DIRECTION, 11);
        pkt.add_read(ADDR_CTRL_POS_DIV, 13);
        pkt.add_read(ADDR_FUNC_CTRL_MODE, 6);
        pkt.add_read(ADDR_MOTOR_NPP, 7);
        pkt.add_read(ADDR_ACTUATOR_TYPE, 8);
        pkt.add_read(ADDR_ACTUATOR_SUBVERSION, 8);
        pkt.add_read(ADDR_RT_CONTROL_MODE, 3);
        pkt.add_read(ADDR_RT_GET_P, 5);
        pkt.add_read(ADDR_RT_PID_P_KP, 8);
        pkt.add_read(ADDR_RT_ERROR_BASE, 8);
        pkt.add_read(ADDR_RT_TEMP_MOS, 3);
        self.exchange_rmaio(&pkt.finish(), Duration::from_millis(300))?;

        self.actuator_type_str = decode_rma_ascii(
            &self.mem[ADDR_ACTUATOR_TYPE as usize..ADDR_ACTUATOR_TYPE as usize + 8],
        );
        self.subversion_str = decode_rma_ascii(
            &self.mem[ADDR_ACTUATOR_SUBVERSION as usize..ADDR_ACTUATOR_SUBVERSION as usize + 8],
        );
        if clean_device_model(&self.device.model).is_none()
            && let Some(clean_rma) = clean_device_model(&self.actuator_type_str)
        {
            self.device.model = clean_rma.to_owned();
        }
        if clean_device_model(&self.device.actuator_type).is_none()
            && let Some(clean_rma) = clean_device_model(&self.actuator_type_str)
        {
            self.device.actuator_type = clean_rma.to_owned();
        }
        self.sync_telemetry_from_mem(1);
        Ok(())
    }

    pub fn enable_subscribe(&mut self, freq_hz: u16) -> Result<(), String> {
        let cnt = self.next_cnt();
        let mut pkt = RmaPacketBuilder::new(false, false, cnt);
        let items = [
            encode_rma_subs_item(ADDR_RT_GET_P, 5, freq_hz),
            encode_rma_subs_item(ADDR_RT_ERROR_BASE, 8, freq_hz),
            encode_rma_subs_item(ADDR_RT_TEMP_MOS, 3, freq_hz.min(200).max(10)),
        ];
        for (idx, word) in items.iter().copied().enumerate() {
            pkt.add_write_feedback(ADDR_SUBS_ITEM_BASE + idx as u16, &[word]);
        }
        let ip_u32 = u32::from_be_bytes(self.local_ip.octets());
        let cfg_words = [self.keepalive_ms, ip_u32, u32::from(self.local_subs_port)];
        pkt.add_write_feedback(ADDR_SUBS_KEEPALIVE_MS, &cfg_words);
        pkt.add_write_feedback(ADDR_SUBS_ITEM_NUM, &[items.len() as u32]);
        self.exchange_rmaio(&pkt.finish(), Duration::from_millis(250))?;
        self.subs_enabled = true;
        let now = Instant::now();
        self.last_keepalive_at = now;
        self.last_subs_rx_at = now;
        self.last_aux_poll_at = now;
        Ok(())
    }

    pub fn disable_subscribe(&mut self) {
        let cnt = self.next_cnt();
        let mut pkt = RmaPacketBuilder::new(false, false, cnt);
        pkt.add_write_feedback(ADDR_SUBS_ITEM_NUM, &[0]);
        let _ = self.exchange_rmaio(&pkt.finish(), Duration::from_millis(150));
        self.subs_enabled = false;
    }

    fn sync_telemetry_from_mem(&mut self, seq_delta: u64) {
        let rd_f32 = |addr: u16| f32::from_bits(self.mem[addr as usize]) as f64;
        self.telemetry.seq = self.telemetry.seq.wrapping_add(seq_delta);
        self.telemetry.position_rad = rd_f32(ADDR_RT_GET_P);
        self.telemetry.velocity_rad_s = rd_f32(ADDR_RT_GET_V);
        self.telemetry.current_a = rd_f32(ADDR_RT_GET_C);
        self.telemetry.torque_nm = rd_f32(ADDR_RT_GET_T);
        self.telemetry.em_torque_nm = rd_f32(ADDR_RT_GET_TE);
        self.telemetry.mos_temp_c = rd_f32(ADDR_RT_TEMP_MOS);
        self.telemetry.coil_temp_c = rd_f32(ADDR_RT_TEMP_COIL);
        self.telemetry.vbus_v = rd_f32(ADDR_RT_VBUS);
        self.telemetry.work_mode = self.mem[ADDR_RT_WORK_MODE as usize];
        for i in 0..8 {
            self.telemetry.errors[i] = self.mem[ADDR_RT_ERROR_BASE as usize + i];
        }
    }

    pub fn poll_telemetry(&mut self) -> Result<(FsaV3Telemetry, bool), String> {
        if self.subs_enabled
            && self.last_keepalive_at.elapsed()
                >= Duration::from_millis(u64::from(self.keepalive_ms / 10).max(150))
        {
            let cnt = self.next_cnt();
            let mut ka = RmaPacketBuilder::new(false, true, cnt);
            ka.add_write_only(ADDR_SUBS_KEEPALIVE_MS, &[self.keepalive_ms]);
            let _ = self.rmaio_sock.send(&ka.finish());
            self.last_keepalive_at = Instant::now();
        }

        let mut got_subs = false;
        let mut rx = [0u8; 1480];
        let mut delta_total = 0u64;
        while let Ok((n, _)) = self.subs_sock.recv_from(&mut rx) {
            if n >= 4
                && let Ok(cnt) = parse_rma_subs_frame(&rx[..n], &mut self.mem)
            {
                let step = match self.last_subs_cnt {
                    Some(prev) => u64::from(cnt.wrapping_sub(prev)).max(1),
                    None => 1,
                };
                self.last_subs_cnt = Some(cnt);
                delta_total += step;
                got_subs = true;
            }
        }
        if got_subs {
            let now = Instant::now();
            self.last_subs_rx_at = now;
            self.last_aux_poll_at = now;
            self.sync_telemetry_from_mem(delta_total.max(1));
            return Ok((self.telemetry, true));
        }

        let subs_stalled =
            !self.subs_enabled || self.last_subs_rx_at.elapsed() >= Duration::from_millis(80);
        if subs_stalled && self.last_aux_poll_at.elapsed() >= Duration::from_millis(25) {
            self.last_aux_poll_at = Instant::now();
            let cnt = self.next_cnt();
            let mut pkt = RmaPacketBuilder::new(false, false, cnt);
            pkt.add_read(ADDR_RT_CONTROL_MODE, 3);
            pkt.add_read(ADDR_RT_GET_P, 5);
            pkt.add_read(ADDR_RT_ERROR_BASE, 8);
            pkt.add_read(ADDR_RT_TEMP_MOS, 3);
            let _ = self
                .rmaio_sock
                .set_read_timeout(Some(Duration::from_millis(25)));
            if self.rmaio_sock.send(&pkt.finish()).is_ok()
                && let Ok(n) = self.rmaio_sock.recv(&mut rx)
                && n >= 4
                && parse_rmaio_response(&rx[..n], &mut self.mem).is_ok()
            {
                self.sync_telemetry_from_mem(1);
                return Ok((self.telemetry, true));
            }
        }

        Ok((self.telemetry, false))
    }

    pub fn refresh_pvct_now(&mut self) -> Result<FsaV3Telemetry, String> {
        let cnt = self.next_cnt();
        let mut pkt = RmaPacketBuilder::new(false, false, cnt);
        pkt.add_read(ADDR_RT_GET_P, 5);
        pkt.add_read(ADDR_RT_ERROR_BASE, 8);
        self.exchange_rmaio(&pkt.finish(), Duration::from_millis(120))?;
        self.sync_telemetry_from_mem(1);
        Ok(self.telemetry)
    }

    pub fn read_words(&mut self, addr: u16, len: usize) -> Result<Vec<u32>, String> {
        let cnt = self.next_cnt();
        let mut pkt = RmaPacketBuilder::new(false, false, cnt);
        pkt.add_read(addr, len);
        self.exchange_rmaio(&pkt.finish(), Duration::from_millis(200))?;
        let start = addr as usize;
        let end = (start + len).min(self.mem.len());
        Ok(self.mem[start..end].to_vec())
    }

    pub fn write_words(&mut self, addr: u16, words: &[u32], direct: bool) -> Result<(), String> {
        let cnt = self.next_cnt();
        let mut pkt = RmaPacketBuilder::new(direct, false, cnt);
        pkt.add_write_feedback(addr, words);
        self.exchange_rmaio(&pkt.finish(), Duration::from_millis(200))?;
        for (i, &w) in words.iter().enumerate() {
            let slot = addr as usize + i;
            if slot < self.mem.len() {
                self.mem[slot] = w;
            }
        }
        Ok(())
    }

    pub fn enable_control_atomic(&mut self, v3_mode: u32, pos_rad: f32) -> Result<(), String> {
        let cnt = self.next_cnt();
        let zero = 0.0f32.to_bits();
        let pos_bits = pos_rad.to_bits();
        let mut pkt = RmaPacketBuilder::new(true, false, cnt);
        match v3_mode {
            V3_MODE_TORQUE_POS | V3_MODE_POSITION => {
                pkt.add_write_feedback(ADDR_RT_SET_P, &[pos_bits]);
                pkt.add_write_feedback(ADDR_RT_SET_V_FF, &[zero, zero, zero]);
            }
            V3_MODE_TORQUE_VEL | V3_MODE_VELOCITY => {
                pkt.add_write_feedback(ADDR_RT_SET_V, &[zero]);
                pkt.add_write_feedback(ADDR_RT_SET_C_FF, &[zero, zero]);
            }
            V3_MODE_TORQUE => {
                pkt.add_write_feedback(ADDR_RT_SET_T, &[zero]);
            }
            V3_MODE_CURRENT => {
                pkt.add_write_feedback(ADDR_RT_SET_C, &[zero]);
            }
            V3_MODE_PD => {
                pkt.add_write_feedback(ADDR_RT_SET_P, &[pos_bits, zero]);
                pkt.add_write_feedback(ADDR_RT_SET_T_FF, &[zero]);
            }
            _ => {}
        }
        pkt.add_write_feedback(ADDR_RT_CONTROL_MODE, &[v3_mode, CTRL_WORD_SERVO_ON]);
        self.exchange_rmaio(&pkt.finish(), Duration::from_millis(120))?;
        self.mem[ADDR_RT_CONTROL_MODE as usize] = v3_mode;
        self.mem[ADDR_RT_CONTROL_WORD as usize] = CTRL_WORD_SERVO_ON;
        self.last_stream_words = None;
        Ok(())
    }

    pub fn switch_mode_atomic(&mut self, v3_mode: u32, pos_rad: f32) -> Result<(), String> {
        let cnt = self.next_cnt();
        let zero = 0.0f32.to_bits();
        let pos_bits = pos_rad.to_bits();
        let mut pkt = RmaPacketBuilder::new(true, false, cnt);
        match v3_mode {
            V3_MODE_TORQUE_POS | V3_MODE_POSITION => {
                pkt.add_write_feedback(ADDR_RT_SET_P, &[pos_bits]);
                pkt.add_write_feedback(ADDR_RT_SET_V_FF, &[zero, zero, zero]);
            }
            V3_MODE_TORQUE_VEL | V3_MODE_VELOCITY => {
                pkt.add_write_feedback(ADDR_RT_SET_V, &[zero]);
                pkt.add_write_feedback(ADDR_RT_SET_C_FF, &[zero, zero]);
            }
            V3_MODE_TORQUE => {
                pkt.add_write_feedback(ADDR_RT_SET_T, &[zero]);
            }
            V3_MODE_CURRENT => {
                pkt.add_write_feedback(ADDR_RT_SET_C, &[zero]);
            }
            V3_MODE_PD => {
                pkt.add_write_feedback(ADDR_RT_SET_P, &[pos_bits, zero]);
                pkt.add_write_feedback(ADDR_RT_SET_T_FF, &[zero]);
            }
            _ => {}
        }
        pkt.add_write_feedback(ADDR_RT_CONTROL_MODE, &[v3_mode]);
        self.exchange_rmaio(&pkt.finish(), Duration::from_millis(120))?;
        self.mem[ADDR_RT_CONTROL_MODE as usize] = v3_mode;
        self.last_stream_words = None;
        Ok(())
    }

    pub fn disable_control_atomic(&mut self) -> Result<(), String> {
        let cnt = self.next_cnt();
        let zero = 0.0f32.to_bits();
        let mut pkt = RmaPacketBuilder::new(true, false, cnt);
        pkt.add_write_feedback(ADDR_RT_SET_V, &[zero, zero, zero, zero, zero, zero]);
        pkt.add_write_feedback(ADDR_RT_CONTROL_MODE, &[V3_MODE_NONE, CTRL_WORD_SERVO_OFF]);
        self.exchange_rmaio(&pkt.finish(), Duration::from_millis(120))?;
        self.mem[ADDR_RT_CONTROL_MODE as usize] = V3_MODE_NONE;
        self.mem[ADDR_RT_CONTROL_WORD as usize] = CTRL_WORD_SERVO_OFF;
        self.last_stream_words = None;
        Ok(())
    }

    pub fn flush_next_stream(&mut self) {
        self.last_stream_words = None;
    }

    pub fn set_control_mode(&mut self, v3_mode: u32) -> Result<(), String> {
        self.last_stream_words = None;
        self.write_words(ADDR_RT_CONTROL_MODE, &[v3_mode], true)
    }

    pub fn set_control_word(&mut self, ctrl_word: u32) -> Result<(), String> {
        self.last_stream_words = None;
        self.write_words(ADDR_RT_CONTROL_WORD, &[ctrl_word], true)
    }

    pub fn stream_pvct_ffd(
        &mut self,
        pos_rad: f32,
        vel_rad_s: f32,
        cur_a: f32,
        tor_nm: f32,
        vel_ff_rad_s: f32,
        cur_ff_a: f32,
        tor_ff_nm: f32,
    ) -> Result<(), String> {
        let words = [
            pos_rad.to_bits(),
            vel_rad_s.to_bits(),
            cur_a.to_bits(),
            tor_nm.to_bits(),
            vel_ff_rad_s.to_bits(),
            cur_ff_a.to_bits(),
            tor_ff_nm.to_bits(),
        ];
        if self.last_stream_words == Some(words)
            && self.last_stream_at.elapsed() < Duration::from_millis(12)
        {
            return Ok(());
        }
        let cnt = self.next_cnt();
        let mut pkt = RmaPacketBuilder::new(true, true, cnt);
        pkt.add_write_only(ADDR_RT_SET_P, &words);
        self.rmaio_sock
            .send(&pkt.finish())
            .map_err(|e| format!("发送 FSA v3 实时控制帧失败: {e}"))?;
        for (i, &w) in words.iter().enumerate() {
            self.mem[ADDR_RT_SET_P as usize + i] = w;
        }
        self.last_stream_words = Some(words);
        self.last_stream_at = Instant::now();
        Ok(())
    }

    pub fn set_realtime_pid(
        &mut self,
        pos_kp: f32,
        vel_kp: f32,
        vel_ki: f32,
    ) -> Result<(), String> {
        let words = [pos_kp.to_bits(), vel_kp.to_bits(), vel_ki.to_bits()];
        self.write_words(ADDR_RT_PID_P_KP, &words, true)
    }

    pub fn set_realtime_cur_pid(
        &mut self,
        pos_kp: f32,
        vel_kp: f32,
        vel_ki: f32,
    ) -> Result<(), String> {
        let words = [pos_kp.to_bits(), vel_kp.to_bits(), vel_ki.to_bits()];
        self.write_words(ADDR_RT_CUR_POS_KP, &words, true)
    }

    pub fn set_realtime_pd(&mut self, pd_kp: f32, pd_kd: f32) -> Result<(), String> {
        let words = [pd_kp.to_bits(), pd_kd.to_bits()];
        self.write_words(ADDR_RT_PD_KP, &words, true)
    }

    pub fn save_parameters(&mut self) -> Result<(), String> {
        self.write_words(ADDR_PARAM_SAVE, &[RMA_SAVE_MAGIC], false)
    }

    pub fn reboot(&mut self) -> Result<(), String> {
        let _ = self.set_control_word(CTRL_WORD_SERVO_OFF);
        self.disable_subscribe();
        let cnt = self.next_comm_cnt_str();
        if self
            .comm_request(
                &json!({
                    "method": "SET",
                    "reqTarget": "/custom",
                    "cnt": cnt,
                    "reboot_ms": 50
                }),
                Duration::from_millis(250),
            )
            .is_ok()
        {
            return Ok(());
        }
        let _ = self.comm_request(
            &json!({
                "method": "SET",
                "reqTarget": "/reboot",
                "property": ""
            }),
            Duration::from_millis(250),
        );
        Ok(())
    }
}

impl Drop for FsaV3Client {
    fn drop(&mut self) {
        if self.subs_enabled {
            self.disable_subscribe();
        }
    }
}
