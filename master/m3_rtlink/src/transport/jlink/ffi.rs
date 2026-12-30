use super::{
    installation::jlink_library as find_library_file,
    library::{Lease, sdk},
};
use libloading::Library;
use std::ffi::{CStr, CString, c_char};
use std::{cell::Cell, marker::PhantomData, sync::Mutex};

type OpenFn = unsafe extern "C" fn() -> *const c_char;
type CloseFn = unsafe extern "C" fn();
type SetLogFileFn = unsafe extern "C" fn(*const c_char);
type ExecCommandFn = unsafe extern "C" fn(*const c_char, *mut c_char, i32) -> i32;
type SelectInterfaceFn = unsafe extern "C" fn(i32) -> i32;
type ConnectFn = unsafe extern "C" fn() -> i32;
type ReadMemFn = unsafe extern "C" fn(u32, u32, *mut u8, u32) -> i32;
type WriteMemFn = unsafe extern "C" fn(u32, u32, *const u8) -> i32;
type SetSpeedFn = unsafe extern "C" fn(u32);
type GetSpeedFn = unsafe extern "C" fn() -> u32;
type IsConnectedFn = unsafe extern "C" fn() -> c_char;
type ClearErrorFn = unsafe extern "C" fn();
type GetListFn = unsafe extern "C" fn(u32, *mut u8, i32) -> i32;
type GetSnFn = unsafe extern "C" fn() -> i32;
type SelectBySerialFn = unsafe extern "C" fn(u32) -> i32;
type HssStartFn = unsafe extern "C" fn(*const HssBlock, i32, i32, i32) -> i32;
type HssReadFn = unsafe extern "C" fn(*mut u8, u32) -> i32;
type HssStopFn = unsafe extern "C" fn() -> i32;
type RttControlFn = unsafe extern "C" fn(u32, *mut std::ffi::c_void) -> i32;
type RttReadFn = unsafe extern "C" fn(u32, *mut u8, u32) -> i32;
type RttWriteFn = unsafe extern "C" fn(u32, *const u8, u32) -> i32;
type ResetFn = unsafe extern "C" fn() -> i32;
type GoFn = unsafe extern "C" fn();
type HasErrorFn = unsafe extern "C" fn() -> i32;
type IsHaltedFn = unsafe extern "C" fn() -> c_char;
type SetResetTypeFn = unsafe extern "C" fn(u32) -> u32;

struct ResetApi {
    reset: ResetFn,
    go: GoFn,
    has_error: HasErrorFn,
    is_halted: IsHaltedFn,
    set_type: SetResetTypeFn,
}

impl ResetApi {
    fn load(library: &Library) -> Result<Self, String> {
        unsafe fn symbol<T: Copy>(library: &Library, name: &[u8]) -> Result<T, String> {
            unsafe { library.get::<T>(name) }
                .map(|symbol| *symbol)
                .map_err(|error| format!("J-Link 软件缺少复位接口, 请更新 J-Link 软件. {error}"))
        }
        unsafe {
            Ok(Self {
                reset: symbol(library, b"JLINKARM_Reset\0")?,
                go: symbol(library, b"JLINKARM_Go\0")?,
                has_error: symbol(library, b"JLINKARM_HasError\0")?,
                is_halted: symbol(library, b"JLINKARM_IsHalted\0")?,
                set_type: symbol(library, b"JLINKARM_SetResetType\0")?,
            })
        }
    }

    fn run(&self) -> Result<(), String> {
        unsafe {
            (self.set_type)(0);
            let code = (self.reset)();
            let error = (self.has_error)();
            if code < 0 || error != 0 {
                return Err(format!("J-Link 复位失败 (返回值 {code}, 错误码 {error})"));
            }
            (self.go)();
            let error = (self.has_error)();
            if error != 0 || (self.is_halted)() != 0 {
                return Err(format!("MCU 已复位, 但未恢复运行 (错误码 {error})"));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct HssBlock {
    address: u32,
    size: u32,
    flags: u32,
    reserved: u32,
}

impl HssBlock {
    pub fn new(address: u32, size: u32) -> Result<Self, String> {
        if size == 0 || size > 4096 || address.checked_add(size).is_none() {
            return Err("HSS 采样地址或长度无效".into());
        }
        Ok(Self {
            address,
            size,
            flags: 0,
            reserved: 0,
        })
    }
}

struct HssApi {
    start: HssStartFn,
    read: HssReadFn,
    stop: HssStopFn,
}

const RTT_CMD_START: u32 = 0;
const RTT_CMD_STOP: u32 = 1;
const RTT_CMD_GETDESC: u32 = 2;
const RTT_CMD_GETNUMBUF: u32 = 3;

#[repr(C)]
struct RttStartConfig {
    config_block_address: u32,
    reserved: [u32; 3],
}

#[repr(C)]
struct RttBufDesc {
    buffer_index: i32,
    direction: u32,
    name: [u8; 32],
    size_of_buffer: u32,
    flags: u32,
}

struct RttApi {
    control: RttControlFn,
    read: RttReadFn,
    write: RttWriteFn,
}

const HOST_IF_USB: u32 = 1;
const MAX_PROBES: usize = 8;
const PROBE_INFO_SIZE: usize = 264;

pub fn library_available() -> bool {
    find_library_file().is_some()
}

pub fn list_debugger_probes() -> Vec<super::usb_probes::DebuggerProbeInfo> {
    use super::usb_probes::{DebuggerProbeInfo, list_os_usb_debuggers};
    static CACHED: Mutex<Vec<DebuggerProbeInfo>> = Mutex::new(Vec::new());
    let mut list = Vec::new();
    let jlink_queried = if let Ok(_lease) = Lease::acquire() {
        if let Ok(sdk) = sdk() {
            let library = &sdk.library;
            let mut buffer = vec![0u8; PROBE_INFO_SIZE * MAX_PROBES];
            let count = unsafe {
                library
                    .get::<GetListFn>(b"JLINKARM_EMU_GetList\0")
                    .ok()
                    .map_or(0, |get_list| {
                        get_list(HOST_IF_USB, buffer.as_mut_ptr(), MAX_PROBES as i32)
                    })
            };
            for index in 0..count.clamp(0, MAX_PROBES as i32) as usize {
                let start = index * PROBE_INFO_SIZE;
                let serial =
                    u32::from_le_bytes(buffer[start..start + 4].try_into().unwrap_or([0; 4]));
                if serial == 0 {
                    continue;
                }
                let prod_slice = &buffer[start + 50..start + 82];
                let prod_end = prod_slice
                    .iter()
                    .position(|&b| b == 0)
                    .unwrap_or(prod_slice.len());
                let raw_prod = String::from_utf8_lossy(&prod_slice[..prod_end]);
                let info = DebuggerProbeInfo::jlink(serial, &raw_prod);
                if !list.iter().any(|p: &DebuggerProbeInfo| p.id == info.id) {
                    list.push(info);
                }
            }
            true
        } else {
            false
        }
    } else {
        let cached = CACHED.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if !cached.is_empty() {
            return cached;
        }
        false
    };

    for usb in list_os_usb_debuggers() {
        if usb.kind == "jlink" && jlink_queried {
            continue;
        }
        if !list.iter().any(|p| p.id == usb.id) {
            list.push(usb);
        }
    }

    CACHED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone_from(&list);
    list
}

pub fn list_probes() -> Vec<u32> {
    list_debugger_probes()
        .into_iter()
        .filter_map(|p| p.serial)
        .collect()
}

pub struct Jlink {
    _library: &'static Library,
    _lease: Lease,
    _not_sync: PhantomData<Cell<()>>,
    close_fn: CloseFn,
    exec: ExecCommandFn,
    live_attach: Option<super::LiveAttach>,
    read_mem: ReadMemFn,
    write_mem: WriteMemFn,
    clear_error: ClearErrorFn,
    hss: Option<HssApi>,
    hss_running: bool,
    rtt: Option<RttApi>,
    rtt_running: bool,
    serial: Option<u32>,
    set_speed: SetSpeedFn,
    get_speed: Option<GetSpeedFn>,
    is_connected: IsConnectedFn,
}

impl Jlink {
    pub fn set_speed_khz(&mut self, speed_khz: u32) -> Result<(), String> {
        unsafe {
            if (self.is_connected)() == 0 {
                return Err("J-Link 已断开, 未修改调试速度".into());
            }
            (self.set_speed)(speed_khz);
        }
        Ok(())
    }

    pub fn actual_speed_khz(&self) -> Option<u32> {
        let get = self.get_speed?;
        let khz = unsafe { get() };
        (khz > 0 && khz <= 100_000).then_some(khz)
    }

    pub fn hss_is_running(&self) -> bool {
        self.hss_running
    }

    pub fn serial(&self) -> Option<u32> {
        self.serial
    }
    pub fn open_device(
        probe: Option<u32>,
        speed_khz: u32,
        device: &str,
        interface: super::DebugInterface,
    ) -> Result<Self, String> {
        Self::open_device_with_attach(probe, speed_khz, device, interface, None)
    }

    pub fn open_device_with_attach(
        probe: Option<u32>,
        speed_khz: u32,
        device: &str,
        interface: super::DebugInterface,
        live_attach: Option<super::LiveAttach>,
    ) -> Result<Self, String> {
        super::gate::check_connect()?;
        let trimmed = device.trim();
        if trimmed.is_empty() || trimmed.len() > 128 {
            return Err("J-Link 目标芯片名称无效".into());
        }
        let lease = Lease::acquire()?;
        let sdk = sdk()?;
        unsafe {
            Self::from_library(
                &sdk.library,
                lease,
                probe,
                speed_khz,
                trimmed,
                interface,
                live_attach,
            )
        }
        .map_err(|error| format!("{}: {error}", sdk.path.display()))
    }

    unsafe fn from_library(
        library: &'static Library,
        lease: Lease,
        probe: Option<u32>,
        speed_khz: u32,
        device_name: &str,
        interface_kind: super::DebugInterface,
        live_attach: Option<super::LiveAttach>,
    ) -> Result<Self, String> {
        unsafe fn symbol<T: Copy>(library: &Library, name: &[u8]) -> Result<T, String> {
            unsafe { library.get::<T>(name) }
                .map(|symbol| *symbol)
                .map_err(|error| {
                    format!(
                        "J-Link 软件缺少接口 {}, 请重新安装或更新. {error}",
                        String::from_utf8_lossy(name)
                    )
                })
        }
        let (
            open,
            close,
            exec,
            read_mem,
            write_mem,
            set_speed,
            is_connected,
            connect,
            select_interface,
            clear_error,
        ) = unsafe {
            (
                symbol::<OpenFn>(library, b"JLINKARM_Open\0")?,
                symbol::<CloseFn>(library, b"JLINKARM_Close\0")?,
                symbol::<ExecCommandFn>(library, b"JLINKARM_ExecCommand\0")?,
                symbol::<ReadMemFn>(library, b"JLINKARM_ReadMemEx\0")?,
                symbol::<WriteMemFn>(library, b"JLINKARM_WriteMem\0")?,
                symbol::<SetSpeedFn>(library, b"JLINKARM_SetSpeed\0")?,
                symbol::<IsConnectedFn>(library, b"JLINKARM_IsConnected\0")?,
                symbol::<ConnectFn>(library, b"JLINKARM_Connect\0")?,
                symbol::<SelectInterfaceFn>(library, b"JLINKARM_TIF_Select\0")?,
                symbol::<ClearErrorFn>(library, b"JLINKARM_ClrError\0")?,
            )
        };
        if let Ok(path) = std::env::var("RTLINK_JLINK_LOG")
            && let Ok(path) = CString::new(path)
        {
            unsafe { symbol::<SetLogFileFn>(library, b"JLINKARM_SetLogFile\0")?(path.as_ptr()) };
        }
        if let Some(serial) = probe {
            let code = unsafe {
                symbol::<SelectBySerialFn>(library, b"JLINKARM_EMU_SelectByUSBSN\0")?(serial)
            };
            if code < 0 {
                return Err(format!(
                    "无法选择 J-Link {serial}. 请重新插拔调试器并刷新列表 (错误码 {code})"
                ));
            }
        }
        let open_error = unsafe { open() };
        if !open_error.is_null() {
            let detail = unsafe { CStr::from_ptr(open_error) }
                .to_string_lossy()
                .into_owned();
            unsafe { close() };
            return Err(crate::transport::diagnostics::message(
                "无法打开 J-Link",
                "请检查 USB 连接, 并关闭正在占用此调试器的其他程序",
                detail,
            ));
        }
        let resolved_serial = probe.or_else(|| unsafe {
            library
                .get::<GetSnFn>(b"JLINKARM_GetSN\0")
                .ok()
                .map(|get_sn| get_sn())
                .filter(|&sn| sn > 0)
                .map(|sn| sn as u32)
        });
        let session = Self {
            _library: library,
            _lease: lease,
            _not_sync: PhantomData,
            close_fn: close,
            exec,
            live_attach,
            read_mem,
            write_mem,
            clear_error,
            set_speed,
            get_speed: unsafe {
                library
                    .get::<GetSpeedFn>(b"JLINKARM_GetSpeed\0")
                    .ok()
                    .map(|f| *f)
            },
            is_connected,
            serial: resolved_serial,
            hss: unsafe {
                library
                    .get::<HssStartFn>(b"JLINK_HSS_Start\0")
                    .ok()
                    .and_then(|start| {
                        Some(HssApi {
                            start: *start,
                            read: *library.get::<HssReadFn>(b"JLINK_HSS_Read\0").ok()?,
                            stop: *library.get::<HssStopFn>(b"JLINK_HSS_Stop\0").ok()?,
                        })
                    })
            },
            hss_running: false,
            rtt: unsafe {
                library
                    .get::<RttControlFn>(b"JLINK_RTTERMINAL_Control\0")
                    .ok()
                    .and_then(|control| {
                        Some(RttApi {
                            control: *control,
                            read: *library.get::<RttReadFn>(b"JLINK_RTTERMINAL_Read\0").ok()?,
                            write: *library
                                .get::<RttWriteFn>(b"JLINK_RTTERMINAL_Write\0")
                                .ok()?,
                        })
                    })
            },
            rtt_running: false,
        };
        let mut detail = [0 as c_char; 512];
        if device_name.is_empty()
            || device_name
                .chars()
                .any(|c| c.is_control() || matches!(c, '\0' | ';' | '"' | '\''))
        {
            return Err("目标芯片名称包含非法字符".into());
        }
        let device = std::ffi::CString::new(format!("Device = {device_name}"))
            .map_err(|_| "目标芯片名称包含非法空字符".to_owned())?;
        let code = unsafe { exec(device.as_ptr(), detail.as_mut_ptr(), detail.len() as i32) };
        detail[detail.len() - 1] = 0;
        if code < 0 || detail[0] != 0 {
            let detail: Vec<u8> = detail
                .iter()
                .take_while(|c| **c != 0)
                .map(|c| *c as u8)
                .collect();
            return Err(crate::transport::diagnostics::message(
                "J-Link 无法选择目标芯片",
                "请核对当前板型, 并检查 J-Link 软件是否支持该芯片",
                String::from_utf8_lossy(&detail),
            ));
        }
        let interface = unsafe { select_interface(interface_kind.id()) };
        if interface < 0 {
            return Err(format!(
                "无法选择 {} 接口, 请检查调试器是否支持该接口",
                interface_kind.name()
            ));
        }
        unsafe { set_speed(speed_khz) };
        for command in [
            "SetRestartOnClose=1",
            "SetSkipDebugDeInit=1",
            "SetDbgPowerDownOnClose=0",
            "ForceAttachTarget=1",
            "InhibitConnectRetries=1",
            "SetAllowStopMode=0",
        ] {
            session.configure(command)?;
        }
        let mut temp_script_path: Option<std::path::PathBuf> = None;
        if let Some(attach) = session.live_attach.clone() {
            static SCRIPT_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
            let directory = std::env::temp_dir().join("rtlink");
            std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
            let seq = SCRIPT_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let script = directory.join(format!(
                "live_attach_{}_{}.JLinkScript",
                std::process::id(),
                seq
            ));
            std::fs::write(&script, attach.script.as_bytes()).map_err(|e| e.to_string())?;
            let path = script.to_string_lossy().replace('\\', "/");
            if path.contains(['"', '\n', '\r']) {
                let _ = std::fs::remove_file(&script);
                return Err("J-Link 脚本路径无效".into());
            }
            temp_script_path = Some(script);
            if let Err(err) = session.configure(&format!("ScriptFile = \"{path}\"")) {
                if let Some(p) = temp_script_path.take() {
                    let _ = std::fs::remove_file(p);
                }
                return Err(err);
            }
        } else {
            session.configure("ScriptFile = \"\"")?;
        }
        let code = unsafe { connect() };
        if let Some(p) = temp_script_path {
            let _ = std::fs::remove_file(p);
        }
        if code < 0 || unsafe { is_connected() } == 0 {
            return Err(format!(
                "调试器已打开, 但无法连接芯片. 请检查设备供电, 调试接口接线, 或降低调试速度 (错误码 {code})"
            ));
        }
        detail.fill(0);
        let code = unsafe {
            exec(
                c"SetEnableMemCache = 0".as_ptr(),
                detail.as_mut_ptr(),
                detail.len() as i32,
            )
        };
        detail[detail.len() - 1] = 0;
        if code < 0 || detail[0] != 0 {
            return Err("J-Link 无法开启实时内存读取, 请更新 J-Link 软件".into());
        }
        Ok(session)
    }

    fn configure(&self, command: &str) -> Result<(), String> {
        let command = CString::new(command).map_err(|e| e.to_string())?;
        let mut detail = [0 as c_char; 512];
        let code =
            unsafe { (self.exec)(command.as_ptr(), detail.as_mut_ptr(), detail.len() as i32) };
        detail[detail.len() - 1] = 0;
        if code < 0 {
            return Err(format!(
                "J-Link 后台访问配置失败: {}; {}",
                command.to_string_lossy(),
                unsafe { CStr::from_ptr(detail.as_ptr()) }.to_string_lossy()
            ));
        }
        Ok(())
    }

    pub fn read(&self, address: u32, buffer: &mut [u8]) -> Result<(), String> {
        if buffer.len() > i32::MAX as usize {
            return Err("J-Link 内存读取长度超过上限".into());
        }
        let width = if address.is_multiple_of(4) && buffer.len().is_multiple_of(4) {
            4
        } else {
            1
        };
        match read_transfer(
            buffer,
            |buffer| unsafe {
                (self.read_mem)(address, buffer.len() as u32, buffer.as_mut_ptr(), width)
            },
            || self.recover_transfer(),
        ) {
            Ok(_) => Ok(()),
            Err(code) => Err(format!(
                "连续 3 次读取目标内存 0x{address:08X} 未完成 (返回值 {code})"
            )),
        }
    }

    pub fn reset_and_run(&mut self) -> Result<(), String> {
        let api = ResetApi::load(self._library)?;
        self.hss_stop()?;
        self.rtt_stop()?;
        self.configure("SetRestartOnClose=0")?;
        unsafe { (self.clear_error)() };
        api.run()
    }

    pub fn rtt_start(
        &mut self,
        block_address: Option<u32>,
        search_ranges: Option<&str>,
    ) -> Result<(), String> {
        self.rtt_stop()?;
        if let Some(ranges) = search_ranges {
            if ranges
                .chars()
                .any(|c| c.is_control() || matches!(c, '\0' | ';' | '"' | '\''))
            {
                return Err("RTT 搜索范围包含非法字符".into());
            }
            let normalized = ranges.trim().replace(',', " ");
            if !normalized.is_empty() {
                self.configure(&format!("SetRTTSearchRanges {normalized}"))?;
            }
        }
        let api = self
            .rtt
            .as_ref()
            .ok_or("当前 J-Link SDK 未提供 RTTERMINAL 接口")?;
        let code = if let Some(addr) = block_address {
            let mut cfg = RttStartConfig {
                config_block_address: addr,
                reserved: [0; 3],
            };
            unsafe { (api.control)(RTT_CMD_START, (&mut cfg as *mut RttStartConfig).cast()) }
        } else {
            unsafe { (api.control)(RTT_CMD_START, std::ptr::null_mut()) }
        };
        if code < 0 {
            return Err(format!("J-Link RTT 启动失败 (返回值 {code})"));
        }
        self.rtt_running = true;
        Ok(())
    }

    pub fn rtt_stop(&mut self) -> Result<(), String> {
        if self.rtt_running {
            self.rtt_running = false;
            if let Some(api) = &self.rtt {
                let code = unsafe { (api.control)(RTT_CMD_STOP, std::ptr::null_mut()) };
                if code < 0 {
                    return Err(format!("J-Link RTT 停止失败 (返回值 {code})"));
                }
            }
        }
        Ok(())
    }

    pub fn rtt_num_buffers(&self, up: bool) -> Result<usize, String> {
        let api = self
            .rtt
            .as_ref()
            .ok_or("当前 J-Link SDK 未提供 RTTERMINAL 接口")?;
        let mut dir: i32 = if up { 0 } else { 1 };
        let count = unsafe { (api.control)(RTT_CMD_GETNUMBUF, (&mut dir as *mut i32).cast()) };
        if count < 0 {
            return Err(format!("尚未发现目标 RTT 控制块 (返回值 {count})"));
        }
        Ok(count as usize)
    }

    pub fn rtt_buffer_desc(&self, index: u32, up: bool) -> Result<(String, u32, u32), String> {
        let api = self
            .rtt
            .as_ref()
            .ok_or("当前 J-Link SDK 未提供 RTTERMINAL 接口")?;
        let mut desc = RttBufDesc {
            buffer_index: index as i32,
            direction: if up { 0 } else { 1 },
            name: [0; 32],
            size_of_buffer: 0,
            flags: 0,
        };
        let code = unsafe { (api.control)(RTT_CMD_GETDESC, (&mut desc as *mut RttBufDesc).cast()) };
        if code < 0 {
            return Err(format!("读取 RTT 通道 {index} 描述失败 (返回值 {code})"));
        }
        let nul_pos = desc
            .name
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(desc.name.len());
        let name = String::from_utf8_lossy(&desc.name[..nul_pos]).into_owned();
        Ok((name, desc.size_of_buffer, desc.flags))
    }

    pub fn rtt_read(&self, index: u32, buffer: &mut [u8]) -> Result<usize, String> {
        if !self.rtt_running || buffer.is_empty() {
            return Ok(0);
        }
        let api = self
            .rtt
            .as_ref()
            .ok_or("当前 J-Link SDK 未提供 RTTERMINAL 接口")?;
        let chunk_len = buffer.len().min(i32::MAX as usize);
        let result = unsafe { (api.read)(index, buffer.as_mut_ptr(), chunk_len as u32) };
        if result < 0 {
            return Err(format!(
                "J-Link RTT 读取通道 {index} 失败 (返回值 {result})"
            ));
        }
        Ok((result as usize).min(chunk_len))
    }

    pub fn rtt_write_all(
        &self,
        index: u32,
        data: &[u8],
        timeout: std::time::Duration,
    ) -> Result<(), String> {
        let api = self
            .rtt
            .as_ref()
            .ok_or("当前 J-Link SDK 未提供 RTTERMINAL 接口")?;
        let started = std::time::Instant::now();
        let mut offset = 0usize;
        while offset < data.len() {
            let rest = &data[offset..];
            let chunk_len = rest.len().min(i32::MAX as usize);
            let written = unsafe { (api.write)(index, rest.as_ptr(), chunk_len as u32) };
            if written < 0 {
                return Err(format!(
                    "J-Link RTT 写入通道 {index} 失败 (返回值 {written})"
                ));
            }
            offset += (written as usize).min(chunk_len);
            if offset < data.len() {
                if started.elapsed() >= timeout {
                    return Err(format!(
                        "J-Link RTT 写入通道 {index} 超时 (已写入 {offset}/{} 字节)",
                        data.len()
                    ));
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        }
        Ok(())
    }

    pub fn hss_start(&mut self, blocks: &[HssBlock], hz: u32) -> Result<u32, String> {
        self.hss_stop()?;
        if blocks.is_empty() || blocks.len() > 64 || !(10..=50_000).contains(&hz) {
            return Err("HSS 需要 1~64 个采样块, 目标频率为 10~50000 Hz".into());
        }
        let api = self.hss.as_ref().ok_or("当前 J-Link SDK 未提供 HSS 接口")?;
        let period_us = (1_000_000_u32 / hz.max(1)).clamp(20, 100_000);
        let result =
            unsafe { (api.start)(blocks.as_ptr(), blocks.len() as i32, period_us as i32, 1) };
        if result < 0 {
            return Err(format!(
                "HSS 启动失败 ({result}), 请减少通道, 降低采样率或检查调试器是否支持 HSS"
            ));
        }
        self.hss_running = true;
        Ok(period_us)
    }

    pub fn hss_read(&mut self, buffer: &mut [u8]) -> Result<usize, String> {
        if !self.hss_running || buffer.len() > 65_536 {
            return Err("HSS 未启动或读取缓冲区过大".into());
        }
        let api = self.hss.as_ref().ok_or("当前 J-Link SDK 未提供 HSS 接口")?;
        let result = unsafe { (api.read)(buffer.as_mut_ptr(), buffer.len() as u32) };
        if result < 0 || result as usize > buffer.len() {
            return Err(format!("HSS 读取失败 ({result})"));
        }
        Ok(result as usize)
    }

    pub fn hss_stop(&mut self) -> Result<(), String> {
        if self.hss_running {
            self.hss_running = false;
            if let Some(api) = &self.hss {
                let result = unsafe { (api.stop)() };
                if result < 0 {
                    return Err(format!("HSS 停止失败 ({result})"));
                }
            }
        }
        Ok(())
    }

    pub fn write(&self, address: u32, buffer: &[u8]) -> Result<(), String> {
        if buffer.len() > i32::MAX as usize {
            return Err("J-Link 内存写入长度超过上限".into());
        }
        let mut last_code = -1;
        for attempt in 0..3 {
            if attempt > 0 {
                self.recover_transfer();
            }
            last_code = unsafe { (self.write_mem)(address, buffer.len() as u32, buffer.as_ptr()) };
            if transfer_succeeded(last_code, buffer.len()) {
                return Ok(());
            }
        }
        Err(format!(
            "写入目标内存 0x{address:08X} 失败 (返回值 {last_code})"
        ))
    }

    pub fn recover_transfer(&self) {
        unsafe { (self.clear_error)() };
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

fn transfer_succeeded(code: i32, len: usize) -> bool {
    code >= 0 && code as usize == len
}

fn read_transfer(
    buffer: &mut [u8],
    mut read: impl FnMut(&mut [u8]) -> i32,
    mut recover: impl FnMut(),
) -> Result<usize, i32> {
    let mut last_code = -1;
    for attempt in 0..3 {
        if attempt > 0 {
            recover();
        }
        last_code = read(buffer);
        if transfer_succeeded(last_code, buffer.len()) {
            return Ok(attempt);
        }
    }
    Err(last_code)
}

impl Drop for Jlink {
    fn drop(&mut self) {
        let _ = self.hss_stop();
        let _ = self.rtt_stop();
        if let Some(attach) = &self.live_attach {
            let core = format!("Device = {}", attach.core);
            for command in [
                core.as_str(),
                "ScriptFile = \"\"",
                "SetSkipDebugDeInit=1",
                "SetDbgPowerDownOnClose=0",
            ] {
                if self.configure(command).is_err() {
                    break;
                }
            }
        }
        unsafe { (self.close_fn)() };
    }
}
