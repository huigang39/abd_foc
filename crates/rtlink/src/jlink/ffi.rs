use super::{
    installation::jlink_library as find_library_file,
    library::{Lease, sdk},
};
use libloading::Library;
use std::ffi::{CStr, CString, c_char};
use std::{
    cell::Cell,
    marker::PhantomData,
    sync::{Mutex, OnceLock},
};

type OpenFn = unsafe extern "C" fn() -> *const c_char;
type CloseFn = unsafe extern "C" fn();
type SetLogFileFn = unsafe extern "C" fn(*const c_char);
type ExecCommandFn = unsafe extern "C" fn(*const c_char, *mut c_char, i32) -> i32;
type SelectInterfaceFn = unsafe extern "C" fn(i32) -> i32;
type ConnectFn = unsafe extern "C" fn() -> i32;
type ReadMemFn = unsafe extern "C" fn(u32, u32, *mut u8, u32) -> i32;
type WriteMemFn = unsafe extern "C" fn(u32, u32, *const u8) -> i32;
type SetSpeedFn = unsafe extern "C" fn(u32);
type IsConnectedFn = unsafe extern "C" fn() -> c_char;
type ClearErrorFn = unsafe extern "C" fn();
type GetListFn = unsafe extern "C" fn(u32, *mut u8, i32) -> i32;
type SelectBySerialFn = unsafe extern "C" fn(u32) -> i32;
type HssStartFn = unsafe extern "C" fn(*const HssBlock, i32, i32, i32) -> i32;
type HssReadFn = unsafe extern "C" fn(*mut u8, u32) -> i32;
type HssStopFn = unsafe extern "C" fn() -> i32;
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
                .map_err(|error| format!("J-Link 软件缺少复位接口，请更新 J-Link 软件。{error}"))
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
                return Err(format!(
                    "J-Link 复位失败（返回值 {code}，错误码 {error}）。"
                ));
            }
            (self.go)();
            let error = (self.has_error)();
            if error != 0 || (self.is_halted)() != 0 {
                return Err(format!("MCU 已复位，但未恢复运行（错误码 {error}）。"));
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
            return Err("HSS 采样地址或长度无效。".into());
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

const HOST_IF_USB: u32 = 1;
const MAX_PROBES: usize = 8;
const PROBE_INFO_SIZE: usize = 264;

pub fn library_available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| find_library_file().is_some())
}

pub fn list_probes() -> Vec<u32> {
    static CACHED: Mutex<Vec<u32>> = Mutex::new(Vec::new());
    let Ok(_lease) = Lease::acquire() else {
        return CACHED.lock().unwrap_or_else(|e| e.into_inner()).clone();
    };
    let Ok(sdk) = sdk() else {
        return Vec::new();
    };
    let library = &sdk.library;
    let mut buffer = vec![0u8; PROBE_INFO_SIZE * MAX_PROBES];
    let count = unsafe {
        let Ok(get_list) = library.get::<GetListFn>(b"JLINKARM_EMU_GetList\0") else {
            return Vec::new();
        };
        get_list(HOST_IF_USB, buffer.as_mut_ptr(), MAX_PROBES as i32)
    };
    let probes = (0..count.clamp(0, MAX_PROBES as i32) as usize)
        .map(|index| {
            let start = index * PROBE_INFO_SIZE;
            u32::from_le_bytes(buffer[start..start + 4].try_into().unwrap())
        })
        .collect();
    CACHED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone_from(&probes);
    probes
}

pub struct Jlink {
    _library: &'static Library,
    _lease: Lease,
    _not_sync: PhantomData<Cell<()>>,
    close_fn: CloseFn,
    exec: ExecCommandFn,
    live_h7: bool,
    read_mem: ReadMemFn,
    write_mem: WriteMemFn,
    clear_error: ClearErrorFn,
    hss: Option<HssApi>,
    hss_running: bool,
    #[allow(dead_code)]
    is_connected: IsConnectedFn,
}

impl Jlink {
    pub fn open(probe: Option<u32>, speed_khz: u32) -> Result<Self, String> {
        Self::open_target(probe, speed_khz, super::Target::default())
    }
    pub fn open_target(
        probe: Option<u32>,
        speed_khz: u32,
        target: super::Target,
    ) -> Result<Self, String> {
        if target.definition().is_none() {
            return Err("当前 MCU 尚未安装平台适配包，无法连接调试器。".into());
        }
        let lease = Lease::acquire()?;
        let sdk = sdk()?;
        unsafe { Self::from_library(&sdk.library, lease, probe, speed_khz, target) }
            .map_err(|error| format!("{}：{error}", sdk.path.display()))
    }

    unsafe fn from_library(
        library: &'static Library,
        lease: Lease,
        probe: Option<u32>,
        speed_khz: u32,
        target: super::Target,
    ) -> Result<Self, String> {
        unsafe fn symbol<T: Copy>(library: &Library, name: &[u8]) -> Result<T, String> {
            unsafe { library.get::<T>(name) }
                .map(|symbol| *symbol)
                .map_err(|error| {
                    format!(
                        "J-Link 软件缺少接口 {}，请重新安装或更新。{error}",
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
        if let Ok(path) =
            std::env::var("ABD_FOC_JLINK_LOG").or_else(|_| std::env::var("ADB_FOC_JLINK_LOG"))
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
                    "无法选择 J-Link {serial}。请重新插入探针并刷新列表（错误码 {code}）。"
                ));
            }
        }
        let open_error = unsafe { open() };
        if !open_error.is_null() {
            let detail = unsafe { CStr::from_ptr(open_error) }
                .to_string_lossy()
                .into_owned();
            unsafe { close() };
            return Err(rtcore::diagnostics::message(
                "无法打开 J-Link。",
                "请检查 USB 连接，并关闭正在使用此探针的其他程序。",
                detail,
            ));
        }
        let session = Self {
            _library: library,
            _lease: lease,
            _not_sync: PhantomData,
            close_fn: close,
            exec,
            live_h7: target.device().to_ascii_uppercase().starts_with("STM32H7"),
            read_mem,
            write_mem,
            clear_error,
            is_connected,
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
        };
        let mut detail = [0 as c_char; 512];
        let device = std::ffi::CString::new(format!("Device = {}", target.device())).unwrap();
        let code = unsafe { exec(device.as_ptr(), detail.as_mut_ptr(), detail.len() as i32) };
        if code < 0 || detail[0] != 0 {
            let detail: Vec<u8> = detail
                .iter()
                .take_while(|c| **c != 0)
                .map(|c| *c as u8)
                .collect();
            return Err(rtcore::diagnostics::message(
                "J-Link 无法选择目标芯片。",
                "请核对当前板型，并检查 J-Link 软件是否支持该芯片。",
                String::from_utf8_lossy(&detail),
            ));
        }
        let interface = unsafe { select_interface(target.interface_id()) };
        if interface < 0 {
            return Err(format!(
                "无法选择 {} 接口，请检查探针支持情况。",
                target.interface()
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
        if session.live_h7 {
            let directory = std::env::temp_dir().join("abd_foc");
            std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
            let script = directory.join("stm32h7_live_attach.JLinkScript");
            std::fs::write(&script, "int InitTarget(void) { return 0; }\nint OnDisconnectTarget(void) { JLINK_ExecCommand(\"SetSkipDebugDeInit=1\"); return 0; }\n").map_err(|e| e.to_string())?;
            let path = script.to_string_lossy().replace('\\', "/");
            if path.contains(['"', '\n', '\r']) {
                return Err("J-Link 脚本路径无效。".into());
            }
            session.configure(&format!("ScriptFile = \"{path}\""))?;
        } else {
            session.configure("ScriptFile = \"\"")?;
        }
        let code = unsafe { connect() };
        if code < 0 || unsafe { is_connected() } == 0 {
            return Err(format!(
                "探针已打开，但无法连接芯片。请检查设备供电、调试接口接线，或降低调试速度（错误码 {code}）。"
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
        if code < 0 || detail[0] != 0 {
            return Err("J-Link 无法开启实时内存读取，请更新 J-Link 软件。".into());
        }
        Ok(session)
    }

    fn configure(&self, command: &str) -> Result<(), String> {
        let command = CString::new(command).map_err(|e| e.to_string())?;
        let mut detail = [0 as c_char; 512];
        let code =
            unsafe { (self.exec)(command.as_ptr(), detail.as_mut_ptr(), detail.len() as i32) };
        if code < 0 {
            return Err(format!(
                "J-Link 后台访问配置失败：{}；{}",
                command.to_string_lossy(),
                unsafe { CStr::from_ptr(detail.as_ptr()) }.to_string_lossy()
            ));
        }
        Ok(())
    }

    pub fn read(&self, address: u32, buffer: &mut [u8]) -> Result<(), String> {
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
            Ok(retries) => {
                if retries > 0 {
                    eprintln!("J-Link read recovered after {retries} retries at 0x{address:08X}");
                }
                Ok(())
            }
            Err(code) => Err(format!(
                "连续 3 次读取目标内存 0x{address:08X} 未完成（返回值 {code}）。"
            )),
        }
    }

    pub fn reset_and_run(&mut self) -> Result<(), String> {
        let api = ResetApi::load(self._library)?;
        self.hss_stop()?;
        self.configure("SetRestartOnClose=0")?;
        unsafe { (self.clear_error)() };
        api.run()
    }

    pub fn hss_start(&mut self, blocks: &[HssBlock], hz: u32) -> Result<u32, String> {
        self.hss_stop()?;
        if blocks.is_empty() || blocks.len() > 64 || !(10..=50_000).contains(&hz) {
            return Err("HSS 需要 1～64 个采样块，目标频率为 10～50000 Hz。".into());
        }
        let api = self
            .hss
            .as_ref()
            .ok_or("当前 J-Link SDK 未提供 HSS 接口。")?;
        let period_us = 1_000_000_u32.div_ceil(hz);
        let result =
            unsafe { (api.start)(blocks.as_ptr(), blocks.len() as i32, period_us as i32, 1) };
        if result < 0 {
            return Err(format!(
                "HSS 启动失败（{result}），请减少通道、降低采样率或检查探针是否支持 HSS。"
            ));
        }
        self.hss_running = true;
        Ok(period_us)
    }

    pub fn hss_read(&mut self, buffer: &mut [u8]) -> Result<usize, String> {
        if !self.hss_running || buffer.len() > 65_536 {
            return Err("HSS 未启动或读取缓冲区过大。".into());
        }
        let result =
            unsafe { (self.hss.as_ref().unwrap().read)(buffer.as_mut_ptr(), buffer.len() as u32) };
        if result < 0 || result as usize > buffer.len() {
            return Err(format!("HSS 读取失败（{result}）。"));
        }
        Ok(result as usize)
    }

    pub fn hss_stop(&mut self) -> Result<(), String> {
        if self.hss_running {
            self.hss_running = false;
            let result = unsafe { (self.hss.as_ref().unwrap().stop)() };
            if result < 0 {
                return Err(format!("HSS 停止失败（{result}）。"));
            }
        }
        Ok(())
    }

    pub fn write(&self, address: u32, buffer: &[u8]) -> Result<(), String> {
        let code = unsafe { (self.write_mem)(address, buffer.len() as u32, buffer.as_ptr()) };
        if !transfer_succeeded(code, buffer.len()) {
            return Err(format!(
                "写入目标内存 0x{address:08X} 失败（返回值 {code}）。"
            ));
        }
        Ok(())
    }

    pub(super) fn recover_transfer(&self) {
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
        if self.live_h7 {
            for command in [
                "Device = Cortex-M7",
                "ScriptFile = \"\"",
                "SetSkipDebugDeInit=1",
                "SetDbgPowerDownOnClose=0",
            ] {
                if let Err(error) = self.configure(command) {
                    eprintln!("{error}");
                    break;
                }
            }
        }
        unsafe { (self.close_fn)() };
    }
}


