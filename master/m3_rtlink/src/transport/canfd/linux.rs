use super::{
    CanFdAdapterInfo, CanFdFrame, CanFdScannedNode, decode_handshake_uid, normalize_canfd_len,
};
use std::{
    collections::BTreeMap,
    ffi::CString,
    fs,
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};

const AF_CAN_VAL: libc::c_int = 29;
const CAN_RAW_VAL: libc::c_int = 1;
const SOL_CAN_RAW_VAL: libc::c_int = 101;
const CAN_RAW_RECV_OWN_MSGS_VAL: libc::c_int = 4;
const CAN_RAW_FD_FRAMES_VAL: libc::c_int = 5;
const CAN_EFF_FLAG_VAL: u32 = 0x8000_0000;
const CAN_ERR_RTR_MASK: u32 = 0x6000_0000;
const CANFD_BRS_VAL: u8 = 0x01;
const SIOCGIFINDEX_VAL: libc::c_ulong = 0x8933;
const ARPHRD_CAN_TYPE: &str = "280";

static OPEN_SOCKETCAN_COUNT: AtomicUsize = AtomicUsize::new(0);

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct RawClassicCanFrame {
    can_id: u32,
    can_dlc: u8,
    pad: u8,
    res0: u8,
    res1: u8,
    data: [u8; 8],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RawCanFdFrame {
    can_id: u32,
    len: u8,
    flags: u8,
    res0: u8,
    res1: u8,
    data: [u8; 64],
}

impl Default for RawCanFdFrame {
    fn default() -> Self {
        Self {
            can_id: 0,
            len: 0,
            flags: 0,
            res0: 0,
            res1: 0,
            data: [0u8; 64],
        }
    }
}

#[repr(C)]
struct RawSockaddrCan {
    can_family: u16,
    can_ifindex: libc::c_int,
    rx_id: u32,
    tx_id: u32,
}

#[repr(C)]
struct RawIfreq {
    ifr_name: [libc::c_char; libc::IFNAMSIZ],
    ifr_ifindex: libc::c_int,
    pad: [u8; 20],
}

pub fn discover_socketcan_adapters() -> Vec<CanFdAdapterInfo> {
    let net_dir = Path::new("/sys/class/net");
    let Ok(entries) = fs::read_dir(net_dir) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let base = entry.path();
        let is_can = fs::read_to_string(base.join("type"))
            .ok()
            .is_some_and(|s| s.trim() == ARPHRD_CAN_TYPE);
        if !is_can {
            continue;
        }
        let mtu = fs::read_to_string(base.join("mtu"))
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0);
        let state = fs::read_to_string(base.join("operstate"))
            .ok()
            .map(|s| s.trim().to_owned())
            .unwrap_or_default();
        names.push((name, mtu, state));
    }
    names.sort_by(|a, b| a.0.cmp(&b.0));
    names
        .into_iter()
        .enumerate()
        .map(|(idx, (ifname, mtu, state))| {
            let mode_tag = if mtu >= 72 { "CAN-FD" } else { "CAN" };
            let note = if state.is_empty() {
                format!("SocketCAN {mode_tag}")
            } else {
                format!("SocketCAN {mode_tag} ({state})")
            };
            CanFdAdapterInfo {
                id: format!("socketcan:{ifname}"),
                device_type: 100,
                device_index: idx as u32,
                channel_index: 0,
                model: "Linux SocketCAN".into(),
                serial: note,
                label: format!("SocketCAN · {ifname}"),
            }
        })
        .collect()
}

pub fn has_open_channels() -> bool {
    OPEN_SOCKETCAN_COUNT.load(Ordering::Acquire) > 0
}

fn resolve_ifname(adapter_id: &str) -> Result<String, String> {
    let trimmed = adapter_id.trim();
    if let Some(rest) = trimmed.strip_prefix("socketcan:")
        && !rest.trim().is_empty()
    {
        return Ok(rest.trim().to_owned());
    }
    if !trimmed.is_empty() && !trimmed.starts_with("zlg:") && !trimmed.contains(':') {
        return Ok(trimmed.to_owned());
    }
    discover_socketcan_adapters()
        .into_iter()
        .next()
        .and_then(|a| a.id.strip_prefix("socketcan:").map(str::to_owned))
        .ok_or_else(|| {
            "未检测到 Linux SocketCAN 接口 (如 can0), 请先执行 ip link set can0 up type can bitrate 1000000 dbitrate 4000000 fd on".into()
        })
}

pub struct ZlgCanFdChannel {
    fd: libc::c_int,
    started: Instant,
    pub info: CanFdAdapterInfo,
    pub nominal_bps: u32,
    pub data_bps: u32,
}

impl ZlgCanFdChannel {
    pub fn open(
        adapter_id: &str,
        nominal_bps: u32,
        data_bps: u32,
        termination: bool,
    ) -> Result<Self, String> {
        Self::open_with_mode(adapter_id, nominal_bps, data_bps, termination, false)
    }

    pub fn open_classic(
        adapter_id: &str,
        nominal_bps: u32,
        termination: bool,
    ) -> Result<Self, String> {
        Self::open_with_mode(adapter_id, nominal_bps, nominal_bps, termination, true)
    }

    fn open_with_mode(
        adapter_id: &str,
        nominal_bps: u32,
        data_bps: u32,
        _termination: bool,
        classic_only: bool,
    ) -> Result<Self, String> {
        let ifname = resolve_ifname(adapter_id)?;
        if ifname.len() >= libc::IFNAMSIZ {
            return Err(format!("SocketCAN 接口名称过长: {ifname}"));
        }
        let c_ifname = CString::new(ifname.as_str()).map_err(|_| "SocketCAN 接口名无效")?;

        let fd = unsafe {
            libc::socket(
                AF_CAN_VAL,
                libc::SOCK_RAW | libc::SOCK_NONBLOCK | libc::SOCK_CLOEXEC,
                CAN_RAW_VAL,
            )
        };
        if fd < 0 {
            return Err(format!(
                "创建 Linux SocketCAN 套接字失败: {}",
                std::io::Error::last_os_error()
            ));
        }

        let enable_fd: libc::c_int = 1;
        let fd_ok = unsafe {
            libc::setsockopt(
                fd,
                SOL_CAN_RAW_VAL,
                CAN_RAW_FD_FRAMES_VAL,
                (&enable_fd as *const libc::c_int).cast(),
                std::mem::size_of::<libc::c_int>() as libc::socklen_t,
            )
        };
        if fd_ok < 0 && !classic_only {
            unsafe {
                let _ = libc::close(fd);
            }
            return Err(format!(
                "SocketCAN 接口 {ifname} 开启 CAN_RAW_FD_FRAMES 失败: {}",
                std::io::Error::last_os_error()
            ));
        }

        let recv_own: libc::c_int = 0;
        unsafe {
            let _ = libc::setsockopt(
                fd,
                SOL_CAN_RAW_VAL,
                CAN_RAW_RECV_OWN_MSGS_VAL,
                (&recv_own as *const libc::c_int).cast(),
                std::mem::size_of::<libc::c_int>() as libc::socklen_t,
            );
            let rcvbuf: libc::c_int = 262_144;
            let _ = libc::setsockopt(
                fd,
                libc::SOL_SOCKET,
                libc::SO_RCVBUF,
                (&rcvbuf as *const libc::c_int).cast(),
                std::mem::size_of::<libc::c_int>() as libc::socklen_t,
            );
            let ts_ns: libc::c_int = 1;
            let _ = libc::setsockopt(
                fd,
                libc::SOL_SOCKET,
                libc::SO_TIMESTAMPNS,
                (&ts_ns as *const libc::c_int).cast(),
                std::mem::size_of::<libc::c_int>() as libc::socklen_t,
            );
        }

        let mut ifr = RawIfreq {
            ifr_name: [0; libc::IFNAMSIZ],
            ifr_ifindex: 0,
            pad: [0; 20],
        };
        unsafe {
            std::ptr::copy_nonoverlapping(
                c_ifname.as_ptr(),
                ifr.ifr_name.as_mut_ptr(),
                ifname.len(),
            );
        }
        if unsafe { libc::ioctl(fd, SIOCGIFINDEX_VAL as _, &mut ifr) } < 0 {
            let err = std::io::Error::last_os_error();
            unsafe {
                let _ = libc::close(fd);
            }
            return Err(format!("查询 SocketCAN 接口 {ifname} 失败: {err}"));
        }

        let addr = RawSockaddrCan {
            can_family: AF_CAN_VAL as u16,
            can_ifindex: ifr.ifr_ifindex,
            rx_id: 0,
            tx_id: 0,
        };
        if unsafe {
            libc::bind(
                fd,
                (&addr as *const RawSockaddrCan).cast(),
                std::mem::size_of::<RawSockaddrCan>() as libc::socklen_t,
            )
        } < 0
        {
            let err = std::io::Error::last_os_error();
            unsafe {
                let _ = libc::close(fd);
            }
            return Err(format!("绑定 SocketCAN 接口 {ifname} 失败: {err}"));
        }

        OPEN_SOCKETCAN_COUNT.fetch_add(1, Ordering::AcqRel);
        Ok(Self {
            fd,
            started: Instant::now(),
            info: CanFdAdapterInfo {
                id: format!("socketcan:{ifname}"),
                device_type: 100,
                device_index: ifr.ifr_ifindex.max(0) as u32,
                channel_index: 0,
                model: "Linux SocketCAN".into(),
                serial: "SocketCAN".into(),
                label: format!("SocketCAN · {ifname}"),
            },
            nominal_bps,
            data_bps,
        })
    }

    pub fn clear_buffer(&self) {
        if self.fd < 0 {
            return;
        }
        let mut raw = RawCanFdFrame::default();
        for _ in 0..256 {
            let n = unsafe {
                libc::recv(
                    self.fd,
                    (&mut raw as *mut RawCanFdFrame).cast(),
                    std::mem::size_of::<RawCanFdFrame>(),
                    libc::MSG_DONTWAIT,
                )
            };
            if n <= 0 {
                break;
            }
        }
    }

    pub fn send_classic(&self, id: u32, extended: bool, payload: &[u8]) -> Result<(), String> {
        if self.fd < 0 {
            return Err("SocketCAN 通道已关闭".into());
        }
        if payload.len() > 8 {
            return Err("经典 CAN 2.0 帧负载长度超过 8 字节".into());
        }
        let mut frame = RawClassicCanFrame {
            can_id: (id & if extended { 0x1FFF_FFFF } else { 0x7FF })
                | if extended { CAN_EFF_FLAG_VAL } else { 0 },
            can_dlc: payload.len() as u8,
            pad: 0,
            res0: 0,
            res1: 0,
            data: [0u8; 8],
        };
        frame.data[..payload.len()].copy_from_slice(payload);
        let frame_size = std::mem::size_of::<RawClassicCanFrame>();
        let written = unsafe {
            libc::send(
                self.fd,
                (&frame as *const RawClassicCanFrame).cast(),
                frame_size,
                libc::MSG_DONTWAIT,
            )
        };
        if written == frame_size as isize {
            Ok(())
        } else {
            Err(format!(
                "SocketCAN 发送 CAN 2.0 帧失败: {}",
                std::io::Error::last_os_error()
            ))
        }
    }

    pub fn receive_classic_batch(&mut self, timeout_ms: i32) -> Result<Vec<CanFdFrame>, String> {
        self.receive_batch(timeout_ms)
    }

    pub fn send_fd(
        &self,
        id: u32,
        extended: bool,
        brs: bool,
        payload: &[u8],
    ) -> Result<(), String> {
        if self.fd < 0 {
            return Err("SocketCAN 通道已关闭".into());
        }
        if payload.len() > 64 {
            return Err("CAN-FD 负载长度超过 64 字节".into());
        }
        let padded = normalize_canfd_len(payload.len());
        let mut frame = RawCanFdFrame {
            can_id: (id & if extended { 0x1FFF_FFFF } else { 0x7FF })
                | if extended { CAN_EFF_FLAG_VAL } else { 0 },
            len: padded as u8,
            flags: if brs { CANFD_BRS_VAL } else { 0 },
            res0: 0,
            res1: 0,
            data: [0u8; 64],
        };
        frame.data[..payload.len()].copy_from_slice(payload);
        let frame_size = std::mem::size_of::<RawCanFdFrame>();
        let written = unsafe {
            libc::send(
                self.fd,
                (&frame as *const RawCanFdFrame).cast(),
                frame_size,
                libc::MSG_DONTWAIT,
            )
        };
        if written == frame_size as isize {
            Ok(())
        } else {
            Err(format!(
                "SocketCAN 发送 CAN-FD 帧失败 (请确认接口已开启 fd on 且处于 UP 状态): {}",
                std::io::Error::last_os_error()
            ))
        }
    }

    pub fn receive_batch(&mut self, timeout_ms: i32) -> Result<Vec<CanFdFrame>, String> {
        if self.fd < 0 {
            return Err("SocketCAN 通道已关闭".into());
        }
        if timeout_ms > 0 {
            let mut pfd = libc::pollfd {
                fd: self.fd,
                events: libc::POLLIN,
                revents: 0,
            };
            let _ = unsafe { libc::poll(&mut pfd, 1, timeout_ms) };
        }

        const BATCH_CAP: usize = 64;
        let mut frames = [RawCanFdFrame::default(); BATCH_CAP];
        let mut iovecs: [libc::iovec; BATCH_CAP] = unsafe { std::mem::zeroed() };
        let mut cmsgs = [[0u8; 64]; BATCH_CAP];
        let mut msgs: [libc::mmsghdr; BATCH_CAP] = unsafe { std::mem::zeroed() };

        for i in 0..BATCH_CAP {
            iovecs[i].iov_base = (&mut frames[i] as *mut RawCanFdFrame).cast();
            iovecs[i].iov_len = std::mem::size_of::<RawCanFdFrame>();
            msgs[i].msg_hdr.msg_iov = &mut iovecs[i];
            msgs[i].msg_hdr.msg_iovlen = 1;
            msgs[i].msg_hdr.msg_control = cmsgs[i].as_mut_ptr().cast();
            msgs[i].msg_hdr.msg_controllen = cmsgs[i].len() as _;
        }

        let n = unsafe {
            libc::recvmmsg(
                self.fd,
                msgs.as_mut_ptr(),
                BATCH_CAP as libc::c_uint,
                libc::MSG_DONTWAIT,
                std::ptr::null_mut(),
            )
        };
        if n < 0 {
            let err = std::io::Error::last_os_error();
            if matches!(err.raw_os_error(), Some(libc::EAGAIN | libc::EINTR)) {
                return Ok(Vec::new());
            }
            return Err(format!("SocketCAN 批量接收异常: {err}"));
        }

        let fallback_us = self.started.elapsed().as_micros() as u64;
        let mut out = Vec::with_capacity(n as usize);
        for i in 0..(n as usize) {
            let bytes = msgs[i].msg_len as usize;
            if bytes < 16 {
                continue;
            }
            let f = &frames[i];
            if (f.can_id & CAN_ERR_RTR_MASK) != 0 {
                continue;
            }
            let max_payload = if bytes >= std::mem::size_of::<RawCanFdFrame>() {
                64
            } else {
                8
            };
            let len = (f.len as usize).min(max_payload);
            let ts_us = extract_timestamp_us(&msgs[i].msg_hdr).unwrap_or(fallback_us);
            out.push(CanFdFrame {
                id: f.can_id & 0x1FFF_FFFF,
                extended: (f.can_id & CAN_EFF_FLAG_VAL) != 0,
                brs: (f.flags & CANFD_BRS_VAL) != 0,
                data: f.data[..len].to_vec(),
                timestamp_us: ts_us,
            });
        }
        Ok(out)
    }

    pub fn configure_stream_rate(
        &self,
        node_id: u8,
        stream_cob_base: u16,
        enable: bool,
        sample_hz: f64,
    ) -> Result<(), String> {
        let period_us = (1_000_000.0 / sample_hz.clamp(16.0, 2000.0))
            .round()
            .clamp(500.0, 62_500.0) as u16;
        let mut req = [0u8; 8];
        req[0] = u8::from(enable);
        req[2..4].copy_from_slice(&period_us.to_le_bytes());
        let brs = self.data_bps > self.nominal_bps;
        let cob_id = stream_cob_base
            .checked_add(u16::from(node_id))
            .ok_or_else(|| "CAN-FD 流控 COB-ID 溢出".to_owned())?;
        self.send_fd(u32::from(cob_id), false, brs, &req)
    }

    pub fn scan_online_nodes(
        &mut self,
        sdo_req_base: u16,
        sdo_resp_base: u16,
    ) -> Vec<CanFdScannedNode> {
        let brs = self.data_bps > self.nominal_bps;
        let mut req = [0u8; 8];
        req[0] = 0x01;
        req[1] = 0x00;
        let _ = self.send_fd(u32::from(sdo_req_base), false, brs, &req);
        for nid in 1..=8u16 {
            if let Some(cob) = sdo_req_base.checked_add(nid) {
                let _ = self.send_fd(u32::from(cob), false, brs, &req);
            }
        }
        let deadline = Instant::now() + Duration::from_millis(45);
        let mut by_id: BTreeMap<u8, CanFdScannedNode> = BTreeMap::new();
        let resp_max = u32::from(sdo_resp_base).saturating_add(31);
        while Instant::now() < deadline {
            let Ok(frames) = self.receive_batch(8) else {
                break;
            };
            for f in frames {
                if f.id > u32::from(sdo_resp_base)
                    && f.id <= resp_max
                    && f.data.len() >= 16
                    && f.data[0] == 0x81
                {
                    let nid = f.data[1];
                    let proto_ver = u16::from_le_bytes([f.data[2], f.data[3]]);
                    let boot = u32::from_le_bytes([f.data[4], f.data[5], f.data[6], f.data[7]]);
                    let faults = u32::from_le_bytes([f.data[8], f.data[9], f.data[10], f.data[11]]);
                    let sw = u16::from_le_bytes([f.data[12], f.data[13]]);
                    let mode = f.data[14] as i8;
                    let hex: String = f.data[16..f.data.len().min(24)]
                        .iter()
                        .map(|b| format!("{b:02x}"))
                        .collect();
                    let mcu_uid = decode_handshake_uid(&f.data);
                    by_id.insert(
                        nid,
                        CanFdScannedNode {
                            node_id: nid,
                            protocol_version: proto_ver,
                            boot_count: boot,
                            faults,
                            statusword: sw,
                            mode,
                            build_prefix_hex: hex,
                            mcu_uid,
                        },
                    );
                } else if f.id > 0x180 && f.id <= 0x180 + 31 && f.data.len() >= 16 {
                    let nid = (f.id - 0x180) as u8;
                    by_id.entry(nid).or_insert_with(|| {
                        let sw = u16::from_le_bytes([f.data[0], f.data[1]]);
                        let mode = f.data[2] as i8;
                        let faults =
                            u32::from_le_bytes([f.data[4], f.data[5], f.data[6], f.data[7]]);
                        CanFdScannedNode {
                            node_id: nid,
                            protocol_version: 1,
                            boot_count: 1,
                            faults,
                            statusword: sw,
                            mode,
                            build_prefix_hex: String::new(),
                            mcu_uid: None,
                        }
                    });
                }
            }
        }
        by_id.into_values().collect()
    }

    pub fn probe_node_uid(
        &mut self,
        node_id: u8,
        sdo_req_base: u16,
        sdo_resp_base: u16,
    ) -> Option<String> {
        let brs = self.data_bps > self.nominal_bps;
        let mut req = [0u8; 8];
        req[0] = 0x01;
        req[1] = 0x00;
        if let Some(cob) = sdo_req_base.checked_add(u16::from(node_id)) {
            let _ = self.send_fd(u32::from(cob), false, brs, &req);
        }
        let _ = self.send_fd(u32::from(sdo_req_base), false, brs, &req);
        let target_resp = u32::from(sdo_resp_base).saturating_add(u32::from(node_id));
        let resp_max = u32::from(sdo_resp_base).saturating_add(31);
        let mut fallback = None;
        let deadline = Instant::now() + Duration::from_millis(45);
        while Instant::now() < deadline {
            let Ok(frames) = self.receive_batch(8) else {
                break;
            };
            for f in frames {
                if f.id > u32::from(sdo_resp_base)
                    && f.id <= resp_max
                    && let Some(uid) = decode_handshake_uid(&f.data)
                {
                    if f.id == target_resp || f.data[1] == node_id {
                        return Some(uid);
                    }
                    if fallback.is_none() {
                        fallback = Some(uid);
                    }
                }
            }
        }
        fallback
    }

    pub fn request_diagnostics_slice(
        &self,
        node_id: u8,
        sdo_req_base: u16,
        slice: u8,
    ) -> Result<(), String> {
        let mut req = [0u8; 8];
        req[0] = 0x10;
        req[1] = slice;
        let brs = self.data_bps > self.nominal_bps;
        let cob_id = sdo_req_base
            .checked_add(u16::from(node_id))
            .ok_or_else(|| "CAN-FD SDO COB-ID 溢出".to_owned())?;
        self.send_fd(u32::from(cob_id), false, brs, &req)
    }

    pub fn request_telemetry_frame(
        &self,
        node_id: u8,
        sdo_req_base: u16,
        sub: u8,
        arg0: u8,
        arg1: u8,
    ) -> Result<(), String> {
        let mut req = [0u8; 8];
        req[0] = 0x11;
        req[1] = sub;
        req[2] = arg0;
        req[3] = arg1;
        let brs = self.data_bps > self.nominal_bps;
        let cob_id = sdo_req_base
            .checked_add(u16::from(node_id))
            .ok_or_else(|| "CAN-FD SDO COB-ID 溢出".to_owned())?;
        self.send_fd(u32::from(cob_id), false, brs, &req)
    }

    pub fn send_software_reboot(&self, node_id: u8, sdo_req_base: u16) -> Result<(), String> {
        let mut req = [0u8; 8];
        req[0] = 0x7F;
        req[4..8].copy_from_slice(&0x5253_5431u32.to_le_bytes());
        let brs = self.data_bps > self.nominal_bps;
        let cob_id = sdo_req_base
            .checked_add(u16::from(node_id))
            .ok_or_else(|| "CAN-FD SDO COB-ID 溢出".to_owned())?;
        self.send_fd(u32::from(cob_id), false, brs, &req)
    }
}

impl Drop for ZlgCanFdChannel {
    fn drop(&mut self) {
        if self.fd >= 0 {
            unsafe {
                let _ = libc::close(self.fd);
            }
            self.fd = -1;
            OPEN_SOCKETCAN_COUNT.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

fn extract_timestamp_us(hdr: &libc::msghdr) -> Option<u64> {
    unsafe {
        let mut cmsg = libc::CMSG_FIRSTHDR(hdr);
        while !cmsg.is_null() {
            if (*cmsg).cmsg_level == libc::SOL_SOCKET && (*cmsg).cmsg_type == libc::SO_TIMESTAMPNS {
                let ts_ptr = libc::CMSG_DATA(cmsg).cast::<libc::timespec>();
                let ts = std::ptr::read_unaligned(ts_ptr);
                if ts.tv_sec >= 0 && ts.tv_nsec >= 0 {
                    return Some(
                        (ts.tv_sec as u64)
                            .saturating_mul(1_000_000)
                            .saturating_add((ts.tv_nsec as u64) / 1_000),
                    );
                }
            }
            cmsg = libc::CMSG_NXTHDR(hdr, cmsg);
        }
    }
    None
}
