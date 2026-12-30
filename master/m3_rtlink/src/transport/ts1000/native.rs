use super::{
    ADS_SYMBOL_INFO_BY_NAME, ADS_SYMBOL_UPLOAD, ADS_SYMBOL_UPLOAD_INFO, AdsSymbolInfo,
    AdsTransport, parse_symbol_entry, parse_uploaded_symbols,
};
use libloading::Library;
use libloading::os::windows::{
    LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, Library as WinLibrary,
};
use std::ffi::{CString, c_void};
use std::path::Path;

#[cfg(target_pointer_width = "64")]
const ADS_DLL_CANDIDATES: &[&str] = &[
    r"C:\TwinCAT\Common64\TcAdsDll.dll",
    r"C:\TwinCAT\AdsApi\TcAdsDll\x64\TcAdsDll.dll",
];

#[cfg(target_pointer_width = "32")]
const ADS_DLL_CANDIDATES: &[&str] = &[
    r"C:\TwinCAT\Common32\TcAdsDll.dll",
    r"C:\TwinCAT\AdsApi\TcAdsDll\TcAdsDll.dll",
];

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct AmsAddr {
    net_id: [u8; 6],
    port: u16,
}

const _: () = assert!(size_of::<AmsAddr>() == 8);

type AdsPortOpenExFn = unsafe extern "system" fn() -> i32;
type AdsPortCloseExFn = unsafe extern "system" fn(i32) -> i32;
type AdsSyncSetTimeoutExFn = unsafe extern "system" fn(i32, i32) -> i32;
type AdsSyncReadStateReqExFn =
    unsafe extern "system" fn(i32, *mut AmsAddr, *mut u16, *mut u16) -> i32;
type AdsSyncReadWriteReqEx2Fn = unsafe extern "system" fn(
    i32,
    *mut AmsAddr,
    u32,
    u32,
    u32,
    *mut c_void,
    u32,
    *const c_void,
    *mut u32,
) -> i32;
type AdsSyncReadReqEx2Fn =
    unsafe extern "system" fn(i32, *mut AmsAddr, u32, u32, u32, *mut c_void, *mut u32) -> i32;
type AdsSyncWriteReqExFn =
    unsafe extern "system" fn(i32, *mut AmsAddr, u32, u32, u32, *mut c_void) -> i32;

pub struct NativeAdsClient {
    _library: Library,
    client_port: i32,
    address: AmsAddr,
    close_fn: AdsPortCloseExFn,
    timeout_fn: AdsSyncSetTimeoutExFn,
    state_fn: AdsSyncReadStateReqExFn,
    read_write_fn: AdsSyncReadWriteReqEx2Fn,
    read_fn: AdsSyncReadReqEx2Fn,
    write_fn: AdsSyncWriteReqExFn,
}

fn check_ads(code: i32, op: &str) -> Result<(), String> {
    if code != 0 {
        let hint = match code as u32 {
            0x0006 => "目标端口未找到或 PLC 运行时未启动",
            0x0007 => "目标 AMS 路由缺失或台架 IP 不可达",
            0x0704 => "读写服务不被目标支持",
            0x0705 => "索引偏移越界",
            0x0706 => "数据长度无效",
            0x0710 => "PLC 符号不存在或未导出符号表",
            0x0745 => "ADS 通信响应超时",
            _ => "请核对 TwinCAT Router 路由与台架电源",
        };
        return Err(format!("ADS {op}失败 (0x{code:08X}: {hint})"));
    }
    Ok(())
}

fn load_ads_library(override_path: Option<&Path>) -> Result<Library, String> {
    if let Some(explicit) = override_path {
        let win = unsafe {
            WinLibrary::load_with_flags(
                explicit,
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        }
        .map_err(|e| format!("无法加载指定 ADS 动态库 ({}): {e}", explicit.display()))?;
        return Ok(Library::from(win));
    }

    let mut errors = Vec::new();
    for candidate in ADS_DLL_CANDIDATES {
        let p = Path::new(candidate);
        if p.is_file() {
            match unsafe {
                WinLibrary::load_with_flags(
                    p,
                    LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
                )
            } {
                Ok(win) => return Ok(Library::from(win)),
                Err(e) => errors.push(format!("{candidate}: {e}")),
            }
        }
    }

    match unsafe { Library::new("TcAdsDll.dll") } {
        Ok(lib) => Ok(lib),
        Err(e) => {
            if errors.is_empty() {
                Err(format!(
                    "未检测到 TwinCAT ADS 动态库 (TcAdsDll.dll), 请确认台架上位机已安装 TwinCAT: {e}"
                ))
            } else {
                Err(format!(
                    "加载 TwinCAT ADS 动态库失败 ({}; TcAdsDll.dll: {e})",
                    errors.join("; ")
                ))
            }
        }
    }
}

impl NativeAdsClient {
    pub fn open(
        net_id: [u8; 6],
        ads_port: u16,
        timeout_ms: u32,
        dll_override: Option<&Path>,
    ) -> Result<Self, String> {
        let library = load_ads_library(dll_override)?;
        unsafe fn sym<T: Copy>(lib: &Library, name: &[u8], label: &str) -> Result<T, String> {
            unsafe { lib.get::<T>(name) }
                .map(|s| *s)
                .map_err(|e| format!("TcAdsDll 缺少接口 {label}: {e}"))
        }

        let open_fn =
            unsafe { sym::<AdsPortOpenExFn>(&library, b"AdsPortOpenEx\0", "AdsPortOpenEx")? };
        let close_fn =
            unsafe { sym::<AdsPortCloseExFn>(&library, b"AdsPortCloseEx\0", "AdsPortCloseEx")? };
        let timeout_fn = unsafe {
            sym::<AdsSyncSetTimeoutExFn>(&library, b"AdsSyncSetTimeoutEx\0", "AdsSyncSetTimeoutEx")?
        };
        let state_fn = unsafe {
            sym::<AdsSyncReadStateReqExFn>(
                &library,
                b"AdsSyncReadStateReqEx\0",
                "AdsSyncReadStateReqEx",
            )?
        };
        let read_write_fn = unsafe {
            sym::<AdsSyncReadWriteReqEx2Fn>(
                &library,
                b"AdsSyncReadWriteReqEx2\0",
                "AdsSyncReadWriteReqEx2",
            )?
        };
        let read_fn = unsafe {
            sym::<AdsSyncReadReqEx2Fn>(&library, b"AdsSyncReadReqEx2\0", "AdsSyncReadReqEx2")?
        };
        let write_fn = unsafe {
            sym::<AdsSyncWriteReqExFn>(&library, b"AdsSyncWriteReqEx\0", "AdsSyncWriteReqEx")?
        };

        let client_port = unsafe { open_fn() };
        if client_port <= 0 {
            return Err(
                "无法打开本地 ADS 客户端端口, 请确认 TwinCAT System Service / Router 已启动".into(),
            );
        }

        let client = Self {
            _library: library,
            client_port,
            address: AmsAddr {
                net_id,
                port: ads_port,
            },
            close_fn,
            timeout_fn,
            state_fn,
            read_write_fn,
            read_fn,
            write_fn,
        };
        let clamped_ms = timeout_ms.clamp(80, 5000) as i32;
        check_ads(
            unsafe { (client.timeout_fn)(client_port, clamped_ms) },
            "设置超时",
        )?;
        Ok(client)
    }
}

impl AdsTransport for NativeAdsClient {
    fn set_timeout(&mut self, timeout_ms: u32) -> Result<(), String> {
        let clamped = timeout_ms.clamp(80, 5000) as i32;
        check_ads(
            unsafe { (self.timeout_fn)(self.client_port, clamped) },
            "更新超时",
        )
    }

    fn read_state(&mut self) -> Result<(u16, u16), String> {
        let mut ads = 0u16;
        let mut dev = 0u16;
        let code =
            unsafe { (self.state_fn)(self.client_port, &mut self.address, &mut ads, &mut dev) };
        check_ads(code, "读取 PLC 状态")?;
        Ok((ads, dev))
    }

    fn lookup_symbol(&mut self, name: &str) -> Result<AdsSymbolInfo, String> {
        let query = CString::new(name).map_err(|_| format!("无效 PLC 符号名: {name}"))?;
        let mut buf = [0u8; 2048];
        let mut got = 0u32;
        let code = unsafe {
            (self.read_write_fn)(
                self.client_port,
                &mut self.address,
                ADS_SYMBOL_INFO_BY_NAME,
                0,
                buf.len() as u32,
                buf.as_mut_ptr().cast(),
                query.as_bytes_with_nul().len() as u32,
                query.as_ptr().cast(),
                &mut got,
            )
        };
        check_ads(code, &format!("查询符号 {name} "))?;
        let slice = buf
            .get(..got as usize)
            .ok_or_else(|| format!("ADS 符号响应长度越界: {name} ({got})"))?;
        parse_symbol_entry(slice, Some(name))
    }

    fn upload_symbols(&mut self) -> Result<Vec<AdsSymbolInfo>, String> {
        let mut info = [0u8; 64];
        let mut got_info = 0u32;
        let code = unsafe {
            (self.read_fn)(
                self.client_port,
                &mut self.address,
                ADS_SYMBOL_UPLOAD_INFO,
                0,
                8,
                info.as_mut_ptr().cast(),
                &mut got_info,
            )
        };
        check_ads(code, "读取 PLC 符号表摘要 ")?;
        if got_info < 8 {
            return Err(format!("PLC 符号表摘要长度不足 ({got_info} < 8)"));
        }
        let total_bytes = u32::from_le_bytes([info[4], info[5], info[6], info[7]]) as usize;
        if total_bytes == 0 {
            return Ok(Vec::new());
        }
        if total_bytes > 16 * 1024 * 1024 {
            return Err(format!("PLC 符号表体积过大 ({total_bytes} 字节)"));
        }
        let mut blob = vec![0u8; total_bytes];
        let mut got_blob = 0u32;
        let code_up = unsafe {
            (self.read_fn)(
                self.client_port,
                &mut self.address,
                ADS_SYMBOL_UPLOAD,
                0,
                total_bytes as u32,
                blob.as_mut_ptr().cast(),
                &mut got_blob,
            )
        };
        check_ads(code_up, "上传 PLC 符号表 ")?;
        let valid_len = (got_blob as usize).min(blob.len());
        parse_uploaded_symbols(&blob[..valid_len])
    }

    fn read_bytes(&mut self, group: u32, offset: u32, size: usize) -> Result<Vec<u8>, String> {
        if size == 0 || size > 65536 {
            return Err(format!("ADS 读取长度越界 ({size})"));
        }
        let mut buf = vec![0u8; size];
        let mut got = 0u32;
        let code = unsafe {
            (self.read_fn)(
                self.client_port,
                &mut self.address,
                group,
                offset,
                size as u32,
                buf.as_mut_ptr().cast(),
                &mut got,
            )
        };
        check_ads(code, &format!("读取 0x{group:X}:0x{offset:X} "))?;
        if got as usize != size {
            return Err(format!(
                "ADS 短读: 收到 {got} 字节, 预期 {size} 字节, 已丢弃该帧"
            ));
        }
        Ok(buf)
    }

    fn write_bytes(&mut self, group: u32, offset: u32, data: &[u8]) -> Result<(), String> {
        if data.is_empty() || data.len() > 4096 {
            return Err(format!("ADS 写入长度越界 ({})", data.len()));
        }
        let mut copy = data.to_vec();
        let code = unsafe {
            (self.write_fn)(
                self.client_port,
                &mut self.address,
                group,
                offset,
                copy.len() as u32,
                copy.as_mut_ptr().cast(),
            )
        };
        check_ads(code, &format!("写入 0x{group:X}:0x{offset:X} "))
    }
}

impl Drop for NativeAdsClient {
    fn drop(&mut self) {
        unsafe {
            let _ = (self.close_fn)(self.client_port);
        }
    }
}
