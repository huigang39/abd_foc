pub mod canopen;

use crate::transport::profile::MailboxTargetRoute;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CanProtocol {
    #[default]
    CanFd,
    Canopen,
}

impl CanProtocol {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "canopen" | "cia402" | "cia301" | "can_open" => Self::Canopen,
            _ => Self::CanFd,
        }
    }

    pub fn try_parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "canfd" | "can-fd" | "can_fd" => Some(Self::CanFd),
            "canopen" | "cia402" | "cia301" | "can_open" => Some(Self::Canopen),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::CanFd => "canfd",
            Self::Canopen => "canopen",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::CanFd => "CAN-FD",
            Self::Canopen => "CANopen (CiA 301/402)",
        }
    }
}

pub trait CanBusIo: Send {
    fn clear_rx(&mut self);
    fn send_classic(&mut self, id: u32, extended: bool, payload: &[u8]) -> Result<(), String>;
    fn receive_classic(&mut self, timeout_ms: i32) -> Result<Vec<CanFdFrame>, String>;
}

impl<T: CanBusIo + ?Sized> CanBusIo for Box<T> {
    fn clear_rx(&mut self) {
        (**self).clear_rx();
    }

    fn send_classic(&mut self, id: u32, extended: bool, payload: &[u8]) -> Result<(), String> {
        (**self).send_classic(id, extended, payload)
    }

    fn receive_classic(&mut self, timeout_ms: i32) -> Result<Vec<CanFdFrame>, String> {
        (**self).receive_classic(timeout_ms)
    }
}

#[derive(Default)]
pub struct MemoryCanBus {
    pub tx_frames: Vec<CanFdFrame>,
    pub rx_queue: VecDeque<CanFdFrame>,
}

impl CanBusIo for MemoryCanBus {
    fn clear_rx(&mut self) {
        self.rx_queue.clear();
    }

    fn send_classic(&mut self, id: u32, extended: bool, payload: &[u8]) -> Result<(), String> {
        if payload.len() > 8 {
            return Err("经典 CAN 2.0 帧负载长度超过 8 字节".into());
        }
        self.tx_frames.push(CanFdFrame {
            id,
            extended,
            brs: false,
            data: payload.to_vec(),
            timestamp_us: 0,
        });
        Ok(())
    }

    fn receive_classic(&mut self, _timeout_ms: i32) -> Result<Vec<CanFdFrame>, String> {
        Ok(self.rx_queue.drain(..).collect())
    }
}

#[cfg(target_os = "linux")]
mod linux;

#[cfg(windows)]
use std::{
    ffi::{CString, c_char, c_void},
    sync::Mutex,
};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanFdFieldEntry {
    pub id: String,
    pub offset: usize,
    #[serde(rename = "type", default = "default_f32_type")]
    pub data_type: String,
    #[serde(default = "default_one_scale")]
    pub scale: f64,
}

fn default_f32_type() -> String {
    "f32".into()
}

fn default_one_scale() -> f64 {
    1.0
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanFdPdoLayout {
    #[serde(default = "default_pdo_size")]
    pub size: usize,
    #[serde(default)]
    pub sequence_offset: Option<usize>,
    #[serde(default)]
    pub timestamp_offset: Option<usize>,
    #[serde(default)]
    pub timestamp_scale_sec: Option<f64>,
    #[serde(default)]
    pub entries: Vec<CanFdFieldEntry>,
}

fn default_pdo_size() -> usize {
    64
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanFdProfileSpec {
    #[serde(default)]
    pub protocol: String,
    #[serde(default = "default_node_id")]
    pub node_id: u8,
    #[serde(default = "default_nominal_bps")]
    pub nominal_bitrate: u32,
    #[serde(default = "default_data_bps")]
    pub data_bitrate: u32,
    #[serde(default)]
    pub termination: bool,
    #[serde(default = "default_tx_cob")]
    pub tx_pdo_cob_base: u16,
    #[serde(default = "default_aux_fault_cob")]
    pub aux_fault_cob_base: u16,
    #[serde(default = "default_rx_cob")]
    pub rx_pdo_cob_base: u16,
    #[serde(default = "default_stream_cob")]
    pub stream_cfg_cob_base: u16,
    #[serde(default = "default_sdo_req_cob")]
    pub sdo_req_cob_base: u16,
    #[serde(default = "default_sdo_resp_cob")]
    pub sdo_resp_cob_base: u16,
    #[serde(default)]
    pub enable_sequence: Vec<u16>,
    #[serde(default)]
    pub target_routing: Vec<MailboxTargetRoute>,
    #[serde(default)]
    pub rx_pdo: CanFdPdoLayout,
    #[serde(default)]
    pub tx_pdo: CanFdPdoLayout,
}

fn default_node_id() -> u8 {
    1
}
fn default_nominal_bps() -> u32 {
    1_000_000
}
fn default_data_bps() -> u32 {
    4_000_000
}
fn default_tx_cob() -> u16 {
    0x180
}
fn default_aux_fault_cob() -> u16 {
    0x1A0
}
fn default_rx_cob() -> u16 {
    0x200
}
fn default_stream_cob() -> u16 {
    0x2A0
}
fn default_sdo_req_cob() -> u16 {
    0x600
}
fn default_sdo_resp_cob() -> u16 {
    0x580
}

impl Default for CanFdProfileSpec {
    fn default() -> Self {
        Self {
            protocol: "generic-canfd-pdo-v1".into(),
            node_id: 1,
            nominal_bitrate: 1_000_000,
            data_bitrate: 4_000_000,
            termination: false,
            tx_pdo_cob_base: 0x180,
            aux_fault_cob_base: 0x1A0,
            rx_pdo_cob_base: 0x200,
            stream_cfg_cob_base: 0x2A0,
            sdo_req_cob_base: 0x600,
            sdo_resp_cob_base: 0x580,
            enable_sequence: vec![6, 7, 15],
            target_routing: Vec::new(),
            rx_pdo: CanFdPdoLayout::default(),
            tx_pdo: CanFdPdoLayout::default(),
        }
    }
}

impl CanFdPdoLayout {
    pub fn decode_entries(&self, payload: &[u8]) -> BTreeMap<String, f64> {
        let mut out = BTreeMap::new();
        for entry in &self.entries {
            if let Some(raw) = decode_scalar(payload, entry.offset, &entry.data_type) {
                let scale = if entry.scale.is_finite() && entry.scale != 0.0 {
                    entry.scale
                } else {
                    1.0
                };
                let val = raw * scale;
                if val.is_finite() {
                    out.insert(entry.id.clone(), val);
                }
            }
        }
        out
    }

    pub fn decode_timestamp_us(&self, payload: &[u8]) -> Option<u32> {
        let off = self.timestamp_offset?;
        if off + 4 <= payload.len() {
            Some(u32::from_le_bytes(payload[off..off + 4].try_into().ok()?))
        } else {
            None
        }
    }
}

fn decode_scalar(buf: &[u8], off: usize, ty: &str) -> Option<f64> {
    match ty {
        "u8" => buf.get(off).map(|&v| f64::from(v)),
        "i8" => buf.get(off).map(|&v| f64::from(v as i8)),
        "u16" if off + 2 <= buf.len() => Some(f64::from(u16::from_le_bytes(
            buf[off..off + 2].try_into().ok()?,
        ))),
        "i16" if off + 2 <= buf.len() => Some(f64::from(i16::from_le_bytes(
            buf[off..off + 2].try_into().ok()?,
        ))),
        "u32" if off + 4 <= buf.len() => Some(f64::from(u32::from_le_bytes(
            buf[off..off + 4].try_into().ok()?,
        ))),
        "i32" if off + 4 <= buf.len() => Some(f64::from(i32::from_le_bytes(
            buf[off..off + 4].try_into().ok()?,
        ))),
        "f32" if off + 4 <= buf.len() => {
            let v = f32::from_le_bytes(buf[off..off + 4].try_into().ok()?);
            v.is_finite().then_some(f64::from(v))
        }
        _ => None,
    }
}

pub fn encode_scalar_into(buf: &mut [u8], off: usize, ty: &str, val: f64) {
    if !val.is_finite() {
        return;
    }
    match ty {
        "u8" if off < buf.len() => {
            buf[off] = val.round().clamp(0.0, 255.0) as u8;
        }
        "i8" if off < buf.len() => {
            buf[off] = (val.round().clamp(-128.0, 127.0) as i8) as u8;
        }
        "u16" if off + 2 <= buf.len() => {
            let v = val.round().clamp(0.0, 65535.0) as u16;
            buf[off..off + 2].copy_from_slice(&v.to_le_bytes());
        }
        "i16" if off + 2 <= buf.len() => {
            let v = val.round().clamp(-32768.0, 32767.0) as i16;
            buf[off..off + 2].copy_from_slice(&v.to_le_bytes());
        }
        "u32" if off + 4 <= buf.len() => {
            let v = val.round().clamp(0.0, f64::from(u32::MAX)) as u32;
            buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
        }
        "i32" if off + 4 <= buf.len() => {
            let v = val.round().clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32;
            buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
        }
        "f32" if off + 4 <= buf.len() => {
            let v = val as f32;
            buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
        }
        _ => {}
    }
}

pub fn normalize_canfd_len(len: usize) -> usize {
    for &valid in &[0usize, 1, 2, 3, 4, 5, 6, 7, 8, 12, 16, 20, 24, 32, 48, 64] {
        if valid >= len {
            return valid;
        }
    }
    64
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanFdAdapterInfo {
    pub id: String,
    pub device_type: u32,
    pub device_index: u32,
    pub channel_index: u32,
    pub model: String,
    pub serial: String,
    pub label: String,
}

impl CanFdAdapterInfo {
    pub fn to_option_json(&self) -> Value {
        json!({
            "value": self.id,
            "label": self.label,
            "note": if self.serial.is_empty() { "USB".to_owned() } else { self.serial.clone() }
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanFdScannedNode {
    pub node_id: u8,
    pub protocol_version: u16,
    pub boot_count: u32,
    pub faults: u32,
    pub statusword: u16,
    pub mode: i8,
    pub build_prefix_hex: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcu_uid: Option<String>,
}

pub fn decode_handshake_uid(data: &[u8]) -> Option<String> {
    if data.len() < 48 || data[0] != 0x81 {
        return None;
    }
    let len = usize::from(data[15]);
    if !(1..=16).contains(&len) || 32 + len > data.len() {
        return None;
    }
    let bytes = &data[32..32 + len];
    if bytes.iter().all(|&b| b == 0) || bytes.iter().all(|&b| b == 0xff) {
        return None;
    }
    Some(bytes.iter().map(|b| format!("{b:02X}")).collect())
}

impl CanFdScannedNode {
    pub fn to_option_json(&self) -> Value {
        let state_txt = if self.faults != 0 || (self.statusword & 0x0008) != 0 {
            format!("故障 0x{:04X}", self.faults)
        } else if (self.statusword & 0x0004) != 0 {
            "使能".to_owned()
        } else {
            "就绪".to_owned()
        };
        json!({
            "value": self.node_id,
            "label": format!("节点 #{} · CAN-FD 从站", self.node_id),
            "note": state_txt
        })
    }
}

#[derive(Clone, Debug)]
pub struct CanFdFrame {
    pub id: u32,
    pub extended: bool,
    pub brs: bool,
    pub data: Vec<u8>,
    pub timestamp_us: u64,
}

pub fn find_zlgcan_library() -> Option<PathBuf> {
    if let Ok(env_path) = std::env::var("ZLGCAN_LIBRARY") {
        let p = PathBuf::from(env_path);
        if p.is_file() {
            return Some(p);
        }
    }
    let mut candidates = Vec::new();
    let vendor = Path::new("master/m3_rtlink/vendor/zlgcan_x64/zlgcan.dll");
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("zlgcan_x64/zlgcan.dll"));
        candidates.push(dir.join("zlgcan.dll"));
        if let Some(ws) = dir.parent().and_then(Path::parent) {
            candidates.push(ws.join(vendor));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join(vendor));
    }
    for key in ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(root) = std::env::var_os(key) {
            candidates.push(PathBuf::from(root).join("ZCANPRO/zlgcan.dll"));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

pub fn capability() -> crate::transport::AdapterCapability {
    #[cfg(windows)]
    {
        if find_zlgcan_library().is_some() {
            return crate::transport::AdapterCapability {
                kind: crate::transport::TransportKind::Can,
                name: "can",
                available: true,
                reason: crate::transport::tr("zlgcan.dll ready", "ZLG CAN/CAN-FD 驱动已就绪"),
            };
        }
        crate::transport::AdapterCapability {
            kind: crate::transport::TransportKind::Can,
            name: "can",
            available: false,
            reason: crate::transport::tr(
                "zlgcan.dll x64 SDK not found; set ZLGCAN_LIBRARY",
                "未检测到 zlgcan.dll (x64 SDK), 请设置环境变量 ZLGCAN_LIBRARY",
            ),
        }
    }
    #[cfg(target_os = "linux")]
    {
        let adapters = linux::discover_socketcan_adapters();
        crate::transport::AdapterCapability {
            kind: crate::transport::TransportKind::Can,
            name: "can",
            available: true,
            reason: if adapters.is_empty() {
                crate::transport::tr(
                    "Linux SocketCAN ready (no active canX interface detected)",
                    "Linux 内核 SocketCAN 已就绪 (当前未检测到活动 canX 接口)",
                )
            } else {
                crate::transport::tr(
                    "Linux SocketCAN kernel driver ready",
                    "Linux 内核 SocketCAN 驱动已就绪",
                )
            },
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        crate::transport::AdapterCapability {
            kind: crate::transport::TransportKind::Can,
            name: "can",
            available: false,
            reason: crate::transport::tr(
                "CAN driver is supported on Windows (ZLG) and Linux (SocketCAN)",
                "CAN 驱动当前支持 Windows (ZLG) 与 Linux (SocketCAN)",
            ),
        }
    }
}

pub fn parse_adapter_id(adapter_id: &str) -> (u32, u32, u32) {
    let parts: Vec<&str> = adapter_id.split(':').collect();
    if parts.len() >= 4 && parts[0] == "zlg" {
        let dt = parts[1].parse::<u32>().unwrap_or(42);
        let di = parts[2].parse::<u32>().unwrap_or(0);
        let ch = parts[3].parse::<u32>().unwrap_or(0);
        (dt, di, ch)
    } else {
        (42, 0, 0)
    }
}

#[cfg(windows)]
mod win_zlg {
    use super::*;

    const LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR: u32 = 0x0000_0100;
    const LOAD_LIBRARY_SEARCH_DEFAULT_DIRS: u32 = 0x0000_1000;
    const ZLG_LOAD_FLAGS: u32 = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS;
    const CAN_EFF_FLAG: u32 = 0x8000_0000;
    const CAN_INVALID_FLAGS: u32 = 0x6000_0000;
    const TX_ECHO_FLAG: u8 = 0x20;
    const CANFD_BRS: u8 = 0x01;
    const INIT_CFG_SIZE: usize = 32;
    const TX_CLASSIC_DATA_SIZE: usize = 20;
    const RX_CLASSIC_DATA_SIZE: usize = 24;
    const TX_FD_DATA_SIZE: usize = 76;
    const RX_FD_DATA_SIZE: usize = 80;

    unsafe extern "system" {
        fn AddDllDirectory(new_directory: *const u16) -> *mut c_void;
        fn LoadLibraryExW(
            lp_lib_file_name: *const u16,
            h_file: *mut c_void,
            dw_flags: u32,
        ) -> *mut c_void;
        fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const c_char) -> *mut c_void;
    }

    type OpenDeviceFn = unsafe extern "system" fn(u32, u32, u32) -> *mut c_void;
    type DeviceCallFn = unsafe extern "system" fn(*mut c_void) -> u32;
    type GetDeviceInfFn = unsafe extern "system" fn(*mut c_void, *mut u8) -> u32;
    type InitCanFn = unsafe extern "system" fn(*mut c_void, u32, *const u8) -> *mut c_void;
    type GetPropertyFn = unsafe extern "system" fn(*mut c_void) -> *mut ZlgIProperty;
    type ReleasePropertyFn = unsafe extern "system" fn(*mut ZlgIProperty) -> u32;
    type TransmitFdFn = unsafe extern "system" fn(*mut c_void, *const u8, u32) -> u32;
    type ReceiveFdFn = unsafe extern "system" fn(*mut c_void, *mut u8, u32, i32) -> u32;
    type SetValueFn = unsafe extern "system" fn(*const c_char, *const c_char) -> i32;

    #[repr(C)]
    struct ZlgIProperty {
        set_value: Option<SetValueFn>,
        get_value: *const c_void,
        get_propeties: *const c_void,
    }

    #[derive(Clone, Copy)]
    struct ZlgApi {
        open_device: OpenDeviceFn,
        close_device: DeviceCallFn,
        get_device_inf: GetDeviceInfFn,
        init_can: InitCanFn,
        start_can: DeviceCallFn,
        reset_can: DeviceCallFn,
        clear_buffer: DeviceCallFn,
        get_property: GetPropertyFn,
        release_property: ReleasePropertyFn,
        transmit: TransmitFdFn,
        receive: ReceiveFdFn,
        transmit_fd: TransmitFdFn,
        receive_fd: ReceiveFdFn,
    }

    unsafe impl Send for ZlgApi {}
    unsafe impl Sync for ZlgApi {}

    #[derive(Clone)]
    struct SharedZlgDevice {
        handle: usize,
        ref_count: usize,
        model: String,
        serial: String,
        channel_count: u32,
    }

    struct ZlgDeviceRegistry {
        open_devices: BTreeMap<(u32, u32), SharedZlgDevice>,
        cached_adapters: Vec<CanFdAdapterInfo>,
    }

    static LOADED_ZLG_API: std::sync::OnceLock<Result<ZlgApi, String>> = std::sync::OnceLock::new();
    static ZLG_REGISTRY: Mutex<ZlgDeviceRegistry> = Mutex::new(ZlgDeviceRegistry {
        open_devices: BTreeMap::new(),
        cached_adapters: Vec::new(),
    });

    fn to_wide_null(p: &Path) -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt;
        p.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    unsafe fn load_proc<T: Copy>(module: *mut c_void, name: &str) -> Result<T, String> {
        let c_name = CString::new(name).map_err(|e| e.to_string())?;
        let ptr = unsafe { GetProcAddress(module, c_name.as_ptr()) };
        if ptr.is_null() {
            return Err(format!("zlgcan.dll 缺少导出符号 {name}"));
        }
        Ok(unsafe { std::mem::transmute_copy(&ptr) })
    }

    fn get_api() -> Result<ZlgApi, String> {
        LOADED_ZLG_API
            .get_or_init(|| {
                let dll_path = find_zlgcan_library()
                    .ok_or_else(|| "未找到 zlgcan.dll (周立功 x64 SDK)".to_owned())?;
                let full_dll = std::fs::canonicalize(&dll_path).unwrap_or(dll_path);
                let clean_str = full_dll
                    .display()
                    .to_string()
                    .trim_start_matches(r"\\?\")
                    .to_owned();
                let clean_path = PathBuf::from(clean_str);
                let lib_dir = clean_path
                    .parent()
                    .ok_or_else(|| "zlgcan.dll 目录无效".to_owned())?;

                unsafe {
                    let w_dir = to_wide_null(lib_dir);
                    let _ = AddDllDirectory(w_dir.as_ptr());
                    let kernel_dir = lib_dir.join("kerneldlls");
                    if kernel_dir.is_dir() {
                        let w_kdir = to_wide_null(&kernel_dir);
                        let _ = AddDllDirectory(w_kdir.as_ptr());
                    }
                }

                for rt in ["msvcr120.dll", "msvcp120.dll"] {
                    let rt_path = lib_dir.join(rt);
                    if rt_path.is_file() {
                        let w = to_wide_null(&rt_path);
                        unsafe {
                            let _ =
                                LoadLibraryExW(w.as_ptr(), std::ptr::null_mut(), ZLG_LOAD_FLAGS);
                        }
                    }
                }

                let w_dll = to_wide_null(&clean_path);
                let module =
                    unsafe { LoadLibraryExW(w_dll.as_ptr(), std::ptr::null_mut(), ZLG_LOAD_FLAGS) };
                if module.is_null() {
                    return Err(format!("加载 {} 失败", clean_path.display()));
                }

                unsafe {
                    Ok(ZlgApi {
                        open_device: load_proc(module, "ZCAN_OpenDevice")?,
                        close_device: load_proc(module, "ZCAN_CloseDevice")?,
                        get_device_inf: load_proc(module, "ZCAN_GetDeviceInf")?,
                        init_can: load_proc(module, "ZCAN_InitCAN")?,
                        start_can: load_proc(module, "ZCAN_StartCAN")?,
                        reset_can: load_proc(module, "ZCAN_ResetCAN")?,
                        clear_buffer: load_proc(module, "ZCAN_ClearBuffer")?,
                        get_property: load_proc(module, "GetIProperty")?,
                        release_property: load_proc(module, "ReleaseIProperty")?,
                        transmit: load_proc(module, "ZCAN_Transmit")?,
                        receive: load_proc(module, "ZCAN_Receive")?,
                        transmit_fd: load_proc(module, "ZCAN_TransmitFD")?,
                        receive_fd: load_proc(module, "ZCAN_ReceiveFD")?,
                    })
                }
            })
            .clone()
    }

    fn default_model_and_channels(dev_type: u32) -> (&'static str, u32) {
        match dev_type {
            41 => ("USBCANFD-200U", 2),
            43 => ("USBCANFD-MINI", 1),
            76 => ("USBCANFD-400U", 4),
            59 => ("USBCANFD-800U", 8),
            _ => ("USBCANFD-100U", 1),
        }
    }

    fn match_hw_model(hw_type: &str) -> Option<(u32, &'static str)> {
        let hw_upper = hw_type.to_ascii_uppercase();
        if hw_upper.contains("100U") {
            Some((42, "USBCANFD-100U"))
        } else if hw_upper.contains("200U") {
            Some((41, "USBCANFD-200U"))
        } else if hw_upper.contains("MINI") {
            Some((43, "USBCANFD-MINI"))
        } else if hw_upper.contains("400U") {
            Some((76, "USBCANFD-400U"))
        } else if hw_upper.contains("800U") {
            Some((59, "USBCANFD-800U"))
        } else {
            None
        }
    }

    unsafe fn read_device_metadata(
        api: &ZlgApi,
        dev: *mut c_void,
        default_channels: u32,
    ) -> (String, String, u32) {
        let mut info = [0u8; 160];
        let mut serial = String::new();
        let mut hw_type = String::new();
        let mut can_num = default_channels;
        if unsafe { (api.get_device_inf)(dev, info.as_mut_ptr()) } == 1 {
            if info[10] >= 1 && info[10] <= 8 {
                can_num = u32::from(info[10]);
            }
            let raw_sn = &info[11..31];
            let sn_end = raw_sn.iter().position(|&b| b == 0).unwrap_or(raw_sn.len());
            serial = String::from_utf8_lossy(&raw_sn[..sn_end]).trim().to_owned();
            let raw_hw = &info[31..71];
            let hw_end = raw_hw.iter().position(|&b| b == 0).unwrap_or(raw_hw.len());
            hw_type = String::from_utf8_lossy(&raw_hw[..hw_end]).trim().to_owned();
        }
        (serial, hw_type, can_num)
    }

    fn merge_open_devices_into_adapters(reg: &ZlgDeviceRegistry) -> Vec<CanFdAdapterInfo> {
        let mut out = reg.cached_adapters.clone();
        for (&(dev_type, dev_idx), shared) in &reg.open_devices {
            for ch in 0..shared.channel_count.max(1) {
                let id = format!("zlg:{dev_type}:{dev_idx}:{ch}");
                if !out.iter().any(|a| a.id == id) {
                    out.push(CanFdAdapterInfo {
                        id,
                        device_type: dev_type,
                        device_index: dev_idx,
                        channel_index: ch,
                        model: shared.model.clone(),
                        serial: shared.serial.clone(),
                        label: format!("{} · CAN{ch}", shared.model),
                    });
                }
            }
        }
        out
    }

    pub fn has_open_channels() -> bool {
        let reg = ZLG_REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
        !reg.open_devices.is_empty()
    }

    pub fn cached_or_active_adapters() -> Vec<CanFdAdapterInfo> {
        let reg = ZLG_REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
        merge_open_devices_into_adapters(&reg)
    }

    pub fn discover_zlg_adapters() -> Vec<CanFdAdapterInfo> {
        let mut reg = ZLG_REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
        if !reg.open_devices.is_empty() {
            return merge_open_devices_into_adapters(&reg);
        }
        let Ok(api) = get_api() else {
            return Vec::new();
        };
        let mut found = Vec::new();
        let mut seen_serials = std::collections::BTreeSet::new();
        for &(dev_type, model_name, default_channels) in &[
            (42u32, "USBCANFD-100U", 1u32),
            (41u32, "USBCANFD-200U", 2u32),
            (43u32, "USBCANFD-MINI", 1u32),
            (76u32, "USBCANFD-400U", 4u32),
            (59u32, "USBCANFD-800U", 8u32),
        ] {
            for dev_idx in 0..2u32 {
                unsafe {
                    let dev = (api.open_device)(dev_type, dev_idx, 0);
                    if !dev.is_null() {
                        let (serial, hw_type, can_num) =
                            read_device_metadata(&api, dev, default_channels);
                        let _ = (api.close_device)(dev);

                        let matched_type = match_hw_model(&hw_type);
                        if let Some((true_dt, _)) = matched_type
                            && true_dt != dev_type
                        {
                            continue;
                        }
                        let dedup_key = if !serial.is_empty() {
                            serial.clone()
                        } else {
                            format!("{dev_type}:{dev_idx}")
                        };
                        if !seen_serials.insert(dedup_key) {
                            continue;
                        }
                        let disp_model = matched_type.map(|(_, m)| m).unwrap_or(model_name);
                        for ch in 0..can_num {
                            found.push(CanFdAdapterInfo {
                                id: format!("zlg:{dev_type}:{dev_idx}:{ch}"),
                                device_type: dev_type,
                                device_index: dev_idx,
                                channel_index: ch,
                                model: disp_model.to_owned(),
                                serial: serial.clone(),
                                label: format!("{disp_model} · CAN{ch}"),
                            });
                        }
                    }
                }
            }
        }
        reg.cached_adapters.clone_from(&found);
        found
    }

    pub struct ZlgCanFdChannel {
        api: ZlgApi,
        device: *mut c_void,
        channel: *mut c_void,
        pub info: CanFdAdapterInfo,
        pub nominal_bps: u32,
        pub data_bps: u32,
        pub classic_only: bool,
        rx_buf: Vec<u8>,
        classic_rx_buf: Vec<u8>,
    }

    unsafe impl Send for ZlgCanFdChannel {}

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
            termination: bool,
            classic_only: bool,
        ) -> Result<Self, String> {
            let api = get_api()?;
            let (dev_type, dev_idx, ch_idx) = parse_adapter_id(adapter_id);
            let (fallback_model, default_channels) = default_model_and_channels(dev_type);
            let mut reg = ZLG_REGISTRY.lock().unwrap_or_else(|e| e.into_inner());

            unsafe {
                let (dev, disp_model, serial) = if let Some(shared) =
                    reg.open_devices.get_mut(&(dev_type, dev_idx))
                {
                    shared.ref_count += 1;
                    (
                        shared.handle as *mut c_void,
                        shared.model.clone(),
                        shared.serial.clone(),
                    )
                } else {
                    let opened = (api.open_device)(dev_type, dev_idx, 0);
                    if opened.is_null() {
                        return Err(format!(
                            "无法打开 {fallback_model} (通道 CAN{ch_idx}), 请检查 USB 连接并关闭占用设备的其他软件 (如 ZCANPRO)"
                        ));
                    }
                    let (sn, hw_type, can_num) =
                        read_device_metadata(&api, opened, default_channels);
                    let model = match_hw_model(&hw_type)
                        .map(|(_, m)| m)
                        .unwrap_or(fallback_model)
                        .to_owned();
                    reg.open_devices.insert(
                        (dev_type, dev_idx),
                        SharedZlgDevice {
                            handle: opened as usize,
                            ref_count: 1,
                            model: model.clone(),
                            serial: sn.clone(),
                            channel_count: can_num,
                        },
                    );
                    (opened, model, sn)
                };

                let release_on_err = |reg: &mut ZlgDeviceRegistry| {
                    if let Some(shared) = reg.open_devices.get_mut(&(dev_type, dev_idx)) {
                        shared.ref_count = shared.ref_count.saturating_sub(1);
                        if shared.ref_count == 0 {
                            reg.open_devices.remove(&(dev_type, dev_idx));
                            let _ = (api.close_device)(dev);
                        }
                    }
                };

                let prop = (api.get_property)(dev);
                if prop.is_null() {
                    release_on_err(&mut reg);
                    return Err("ZLG SDK 未能获取 GetIProperty 属性接口".into());
                }

                let set_prop = |key: &str, val: &str| -> Result<(), String> {
                    let Some(setter) = (*prop).set_value else {
                        return Err("ZLG IProperty.SetValue 为空".into());
                    };
                    let ck = CString::new(key).map_err(|e| e.to_string())?;
                    let cv = CString::new(val).map_err(|e| e.to_string())?;
                    if setter(ck.as_ptr(), cv.as_ptr()) == 1 {
                        Ok(())
                    } else {
                        Err(format!("设置 CAN-FD 属性失败: {key}={val}"))
                    }
                };

                let cfg_res = (|| -> Result<*mut c_void, String> {
                    if classic_only {
                        if set_prop(&format!("{ch_idx}/protocol"), "0").is_ok() {
                            let _ =
                                set_prop(&format!("{ch_idx}/baud_rate"), &nominal_bps.to_string());
                            let _ = set_prop(
                                &format!("{ch_idx}/canfd_abit_baud_rate"),
                                &nominal_bps.to_string(),
                            );
                            let _ = set_prop(
                                &format!("{ch_idx}/canfd_dbit_baud_rate"),
                                &nominal_bps.to_string(),
                            );
                        } else {
                            set_prop(&format!("{ch_idx}/protocol"), "1")?;
                            set_prop(&format!("{ch_idx}/canfd_standard"), "0")?;
                            set_prop(
                                &format!("{ch_idx}/canfd_abit_baud_rate"),
                                &nominal_bps.to_string(),
                            )?;
                            set_prop(
                                &format!("{ch_idx}/canfd_dbit_baud_rate"),
                                &nominal_bps.to_string(),
                            )?;
                        }
                    } else {
                        set_prop(&format!("{ch_idx}/protocol"), "1")?;
                        set_prop(&format!("{ch_idx}/canfd_standard"), "0")?;
                        set_prop(
                            &format!("{ch_idx}/canfd_abit_baud_rate"),
                            &nominal_bps.to_string(),
                        )?;
                        set_prop(
                            &format!("{ch_idx}/canfd_dbit_baud_rate"),
                            &data_bps.to_string(),
                        )?;
                    }

                    let mut init_cfg = [0u8; INIT_CFG_SIZE];
                    let can_type_val = if classic_only { 0u32 } else { 1u32 };
                    init_cfg[0..4].copy_from_slice(&can_type_val.to_le_bytes());
                    init_cfg[8..12].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
                    let mut ch = (api.init_can)(dev, ch_idx, init_cfg.as_ptr());
                    if ch.is_null() && classic_only {
                        init_cfg[0..4].copy_from_slice(&1u32.to_le_bytes());
                        ch = (api.init_can)(dev, ch_idx, init_cfg.as_ptr());
                    }
                    if ch.is_null() {
                        return Err(format!(
                            "初始化 CAN{ch_idx} 失败 (波特率 {} / {} bps)",
                            nominal_bps, data_bps
                        ));
                    }
                    let _ = set_prop(
                        &format!("{ch_idx}/initenal_resistance"),
                        if termination { "1" } else { "0" },
                    );
                    if (api.start_can)(ch) != 1 {
                        let _ = (api.reset_can)(ch);
                        return Err(format!("启动 CAN{ch_idx} 失败"));
                    }
                    let _ = (api.clear_buffer)(ch);
                    Ok(ch)
                })();

                let _ = (api.release_property)(prop);

                let channel = match cfg_res {
                    Ok(ch) => ch,
                    Err(e) => {
                        release_on_err(&mut reg);
                        return Err(e);
                    }
                };

                reg.cached_adapters = merge_open_devices_into_adapters(&reg);

                Ok(Self {
                    api,
                    device: dev,
                    channel,
                    info: CanFdAdapterInfo {
                        id: format!("zlg:{dev_type}:{dev_idx}:{ch_idx}"),
                        device_type: dev_type,
                        device_index: dev_idx,
                        channel_index: ch_idx,
                        model: disp_model.clone(),
                        serial,
                        label: format!("{disp_model} · CAN{ch_idx}"),
                    },
                    nominal_bps,
                    data_bps,
                    classic_only,
                    rx_buf: vec![0u8; RX_FD_DATA_SIZE * 64],
                    classic_rx_buf: vec![0u8; RX_CLASSIC_DATA_SIZE * 64],
                })
            }
        }

        pub fn clear_buffer(&self) {
            if !self.channel.is_null() {
                unsafe {
                    let _ = (self.api.clear_buffer)(self.channel);
                }
            }
        }

        pub fn send_classic(&self, id: u32, extended: bool, payload: &[u8]) -> Result<(), String> {
            if self.channel.is_null() {
                return Err("CAN 通道已关闭".into());
            }
            if payload.len() > 8 {
                return Err("经典 CAN 2.0 帧负载长度超过 8 字节".into());
            }
            let mut raw = [0u8; TX_CLASSIC_DATA_SIZE];
            let can_id = (id & if extended { 0x1FFF_FFFF } else { 0x7FF })
                | if extended { CAN_EFF_FLAG } else { 0 };
            raw[0..4].copy_from_slice(&can_id.to_le_bytes());
            raw[4] = payload.len() as u8;
            raw[8..8 + payload.len()].copy_from_slice(payload);
            let sent = unsafe { (self.api.transmit)(self.channel, raw.as_ptr(), 1) };
            if sent == 1 {
                Ok(())
            } else {
                Err("CAN 2.0 帧发送失败, 请检查总线波特率与终端电阻及目标节点连接".into())
            }
        }

        pub fn receive_classic_batch(
            &mut self,
            timeout_ms: i32,
        ) -> Result<Vec<CanFdFrame>, String> {
            if self.channel.is_null() {
                return Err("CAN 通道已关闭".into());
            }
            let count = unsafe {
                (self.api.receive)(
                    self.channel,
                    self.classic_rx_buf.as_mut_ptr(),
                    64,
                    timeout_ms,
                )
            };
            if count == 0xFFFF_FFFF {
                return Err("CAN 接收异常, 适配器可能已断开".into());
            }
            let mut out = Vec::new();
            if (1..=64).contains(&count) {
                out.reserve(count as usize);
                for i in 0..(count as usize) {
                    let off = i * RX_CLASSIC_DATA_SIZE;
                    let raw_id = u32::from_le_bytes(
                        self.classic_rx_buf[off..off + 4]
                            .try_into()
                            .unwrap_or([0; 4]),
                    );
                    let len = (self.classic_rx_buf[off + 4] as usize).min(8);
                    let pad = self.classic_rx_buf[off + 5];
                    if (raw_id & CAN_INVALID_FLAGS) != 0 || (pad & TX_ECHO_FLAG) != 0 {
                        continue;
                    }
                    let ts = u64::from_le_bytes(
                        self.classic_rx_buf[off + 16..off + 24]
                            .try_into()
                            .unwrap_or([0; 8]),
                    );
                    out.push(CanFdFrame {
                        id: raw_id & 0x1FFF_FFFF,
                        extended: (raw_id & CAN_EFF_FLAG) != 0,
                        brs: false,
                        data: self.classic_rx_buf[off + 8..off + 8 + len].to_vec(),
                        timestamp_us: ts,
                    });
                }
            }
            if out.is_empty()
                && let Ok(fd_frames) = self.receive_batch(0)
            {
                for f in fd_frames {
                    if f.data.len() <= 8 {
                        out.push(f);
                    }
                }
            }
            Ok(out)
        }

        pub fn send_fd(
            &self,
            id: u32,
            extended: bool,
            brs: bool,
            payload: &[u8],
        ) -> Result<(), String> {
            if self.channel.is_null() {
                return Err("CAN-FD 通道已关闭".into());
            }
            if payload.len() > 64 {
                return Err("CAN-FD 负载长度超过 64 字节".into());
            }
            let padded = normalize_canfd_len(payload.len());
            let mut raw = [0u8; TX_FD_DATA_SIZE];
            let can_id = (id & if extended { 0x1FFF_FFFF } else { 0x7FF })
                | if extended { CAN_EFF_FLAG } else { 0 };
            raw[0..4].copy_from_slice(&can_id.to_le_bytes());
            raw[4] = padded as u8;
            raw[5] = if brs { CANFD_BRS } else { 0 };
            raw[8..8 + payload.len()].copy_from_slice(payload);
            let sent = unsafe { (self.api.transmit_fd)(self.channel, raw.as_ptr(), 1) };
            if sent == 1 {
                Ok(())
            } else {
                Err("CAN-FD 帧发送失败, 请检查总线终端电阻与目标节点连接".into())
            }
        }

        pub fn receive_batch(&mut self, timeout_ms: i32) -> Result<Vec<CanFdFrame>, String> {
            if self.channel.is_null() {
                return Err("CAN-FD 通道已关闭".into());
            }
            let count = unsafe {
                (self.api.receive_fd)(self.channel, self.rx_buf.as_mut_ptr(), 64, timeout_ms)
            };
            if count == 0xFFFF_FFFF || count > 64 {
                return Err("CAN-FD 接收异常, 适配器可能已断开".into());
            }
            let mut out = Vec::with_capacity(count as usize);
            for i in 0..(count as usize) {
                let off = i * RX_FD_DATA_SIZE;
                let raw_id =
                    u32::from_le_bytes(self.rx_buf[off..off + 4].try_into().unwrap_or([0; 4]));
                let len = self.rx_buf[off + 4] as usize;
                let flags = self.rx_buf[off + 5];
                if (raw_id & CAN_INVALID_FLAGS) != 0 || (flags & TX_ECHO_FLAG) != 0 || len > 64 {
                    continue;
                }
                let ts = u64::from_le_bytes(
                    self.rx_buf[off + 72..off + 80].try_into().unwrap_or([0; 8]),
                );
                out.push(CanFdFrame {
                    id: raw_id & 0x1FFF_FFFF,
                    extended: (raw_id & CAN_EFF_FLAG) != 0,
                    brs: (flags & CANFD_BRS) != 0,
                    data: self.rx_buf[off + 8..off + 8 + len].to_vec(),
                    timestamp_us: ts,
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
            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(45);
            let mut by_id: BTreeMap<u8, CanFdScannedNode> = BTreeMap::new();
            let resp_max = u32::from(sdo_resp_base).saturating_add(31);
            while std::time::Instant::now() < deadline {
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
                        let faults =
                            u32::from_le_bytes([f.data[8], f.data[9], f.data[10], f.data[11]]);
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
            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(45);
            while std::time::Instant::now() < deadline {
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
            let mut reg = ZLG_REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
            unsafe {
                if !self.channel.is_null() {
                    let _ = (self.api.reset_can)(self.channel);
                    self.channel = std::ptr::null_mut();
                }
                if !self.device.is_null() {
                    let key = (self.info.device_type, self.info.device_index);
                    let should_close = if let Some(shared) = reg.open_devices.get_mut(&key) {
                        shared.ref_count = shared.ref_count.saturating_sub(1);
                        if shared.ref_count == 0 {
                            reg.open_devices.remove(&key);
                            true
                        } else {
                            false
                        }
                    } else {
                        true
                    };
                    if should_close {
                        let _ = (self.api.close_device)(self.device);
                    }
                    self.device = std::ptr::null_mut();
                }
            }
        }
    }
}

#[cfg(windows)]
pub use win_zlg::ZlgCanFdChannel;

#[cfg(target_os = "linux")]
pub use linux::ZlgCanFdChannel;

#[cfg(not(any(windows, target_os = "linux")))]
pub struct ZlgCanFdChannel {
    pub info: CanFdAdapterInfo,
    pub nominal_bps: u32,
    pub data_bps: u32,
}

#[cfg(not(any(windows, target_os = "linux")))]
impl ZlgCanFdChannel {
    pub fn open(
        _adapter_id: &str,
        _nominal_bps: u32,
        _data_bps: u32,
        _termination: bool,
    ) -> Result<Self, String> {
        Err("CAN 驱动当前支持 Windows x64 与 Linux SocketCAN".into())
    }

    pub fn open_classic(
        _adapter_id: &str,
        _nominal_bps: u32,
        _termination: bool,
    ) -> Result<Self, String> {
        Err("CAN 驱动当前支持 Windows x64 与 Linux SocketCAN".into())
    }

    pub fn clear_buffer(&self) {}

    pub fn send_classic(&self, _id: u32, _extended: bool, _payload: &[u8]) -> Result<(), String> {
        Err("CAN 驱动当前支持 Windows x64 与 Linux SocketCAN".into())
    }

    pub fn receive_classic_batch(&mut self, _timeout_ms: i32) -> Result<Vec<CanFdFrame>, String> {
        Err("CAN 驱动当前支持 Windows x64 与 Linux SocketCAN".into())
    }

    pub fn send_fd(
        &self,
        _id: u32,
        _extended: bool,
        _brs: bool,
        _payload: &[u8],
    ) -> Result<(), String> {
        Err("CAN-FD 驱动当前支持 Windows x64 与 Linux SocketCAN".into())
    }

    pub fn receive_batch(&mut self, _timeout_ms: i32) -> Result<Vec<CanFdFrame>, String> {
        Err("CAN-FD 驱动当前支持 Windows x64 与 Linux SocketCAN".into())
    }

    pub fn configure_stream_rate(
        &self,
        _node_id: u8,
        _stream_cob_base: u16,
        _enable: bool,
        _sample_hz: f64,
    ) -> Result<(), String> {
        Err("CAN-FD 驱动当前支持 Windows x64 与 Linux SocketCAN".into())
    }

    pub fn scan_online_nodes(
        &mut self,
        _sdo_req_base: u16,
        _sdo_resp_base: u16,
    ) -> Vec<CanFdScannedNode> {
        Vec::new()
    }

    pub fn probe_node_uid(
        &mut self,
        _node_id: u8,
        _sdo_req_base: u16,
        _sdo_resp_base: u16,
    ) -> Option<String> {
        None
    }

    pub fn request_diagnostics_slice(
        &self,
        _node_id: u8,
        _sdo_req_base: u16,
        _slice: u8,
    ) -> Result<(), String> {
        Err("CAN-FD 驱动当前支持 Windows x64 与 Linux SocketCAN".into())
    }

    pub fn request_telemetry_frame(
        &self,
        _node_id: u8,
        _sdo_req_base: u16,
        _sub: u8,
        _arg0: u8,
        _arg1: u8,
    ) -> Result<(), String> {
        Err("CAN-FD 驱动当前支持 Windows x64 与 Linux SocketCAN".into())
    }

    pub fn send_software_reboot(&self, _node_id: u8, _sdo_req_base: u16) -> Result<(), String> {
        Err("CAN-FD 驱动当前支持 Windows x64 与 Linux SocketCAN".into())
    }
}

impl CanBusIo for ZlgCanFdChannel {
    fn clear_rx(&mut self) {
        self.clear_buffer();
    }

    fn send_classic(&mut self, id: u32, extended: bool, payload: &[u8]) -> Result<(), String> {
        ZlgCanFdChannel::send_classic(self, id, extended, payload)
    }

    fn receive_classic(&mut self, timeout_ms: i32) -> Result<Vec<CanFdFrame>, String> {
        self.receive_classic_batch(timeout_ms)
    }
}

pub fn has_open_channels() -> bool {
    #[cfg(windows)]
    {
        win_zlg::has_open_channels()
    }
    #[cfg(target_os = "linux")]
    {
        linux::has_open_channels()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        false
    }
}

pub fn cached_or_active_adapters() -> Vec<CanFdAdapterInfo> {
    #[cfg(windows)]
    {
        win_zlg::cached_or_active_adapters()
    }
    #[cfg(target_os = "linux")]
    {
        linux::discover_socketcan_adapters()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        Vec::new()
    }
}

pub fn list_adapters() -> Vec<CanFdAdapterInfo> {
    #[cfg(windows)]
    {
        win_zlg::discover_zlg_adapters()
    }
    #[cfg(target_os = "linux")]
    {
        linux::discover_socketcan_adapters()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        Vec::new()
    }
}
