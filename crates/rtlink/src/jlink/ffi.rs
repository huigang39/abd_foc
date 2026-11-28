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
    read_mem: ReadMemFn,
    write_mem: WriteMemFn,
    clear_error: ClearErrorFn,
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
            read_mem,
            write_mem,
            clear_error,
            is_connected,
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

    pub fn read(&self, address: u32, buffer: &mut [u8]) -> Result<(), String> {
        let width = if address.is_multiple_of(4) && buffer.len().is_multiple_of(4) {
            4
        } else {
            1
        };
        let code =
            unsafe { (self.read_mem)(address, buffer.len() as u32, buffer.as_mut_ptr(), width) };
        if !transfer_succeeded(code, buffer.len()) {
            return Err(format!(
                "读取目标内存 0x{address:08X} 失败（返回值 {code}）。"
            ));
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

impl Drop for Jlink {
    fn drop(&mut self) {
        unsafe { (self.close_fn)() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires an idle physical J-Link and powered STM32H745"]
    fn physical_connect_disconnect_repeatedly() {
        let probes = list_probes();
        assert_eq!(probes.len(), 1, "physical test requires exactly one probe");
        for cycle in 0..10 {
            eprintln!("J-Link cycle {cycle}: open");
            let link = Jlink::open(Some(probes[0]), 4000).unwrap();
            let mut uid = [0; 12];
            link.read(0x1ff1e800, &mut uid).unwrap();
            eprintln!("J-Link cycle {cycle}: close");
            drop(link);
            eprintln!("J-Link cycle {cycle}: closed");
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }

    #[test]
    #[ignore = "requires an installed J-Link SDK; never probe hardware during ordinary tests"]
    fn unknown_probe_serial_is_rejected_before_opening() {
        assert!(Jlink::open(Some(999_999_999), 4000).is_err());
    }

    #[test]
    fn memory_transfer_codes_follow_the_dll_convention() {
        assert!(!transfer_succeeded(0, 16));
        assert!(transfer_succeeded(0, 0));
        assert!(transfer_succeeded(16, 16));
        assert!(!transfer_succeeded(8, 16));
        assert!(!transfer_succeeded(-1, 16));
    }
}
