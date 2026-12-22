use super::{SerialConfig, SerialParity, SerialPortInfo, SerialStopBits};
use std::{ffi::OsStr, os::windows::ffi::OsStrExt, ptr};
use windows_sys::Win32::{
    Devices::Communication::{
        COMMTIMEOUTS, COMSTAT, ClearCommError, DCB, EVENPARITY, GetCommState, NOPARITY, ODDPARITY,
        ONESTOPBIT, PURGE_RXABORT, PURGE_RXCLEAR, PURGE_TXABORT, PURGE_TXCLEAR, PurgeComm,
        SetCommState, SetCommTimeouts, SetupComm, TWOSTOPBITS,
    },
    Foundation::{
        CloseHandle, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS, GENERIC_READ, GENERIC_WRITE, GetLastError,
        HANDLE, INVALID_HANDLE_VALUE,
    },
    Storage::FileSystem::{CreateFileW, FILE_ATTRIBUTE_NORMAL, OPEN_EXISTING, ReadFile, WriteFile},
    System::Registry::{
        HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ, RegCloseKey, RegEnumValueW, RegOpenKeyExW,
    },
};

pub(super) struct WinSerialPort {
    handle: HANDLE,
}

unsafe impl Send for WinSerialPort {}

impl Drop for WinSerialPort {
    fn drop(&mut self) {
        if !self.handle.is_null() && self.handle != INVALID_HANDLE_VALUE {
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }
}

fn wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

fn format_win_error(action: &str) -> String {
    let code = unsafe { GetLastError() };
    match code {
        2 => format!("{action}: 串口不存在或已拔出 (错误码 {code})"),
        5 => format!("{action}: 串口被其他程序占用或无访问权限 (错误码 {code})"),
        31 | 1167 => format!("{action}: 串口设备连接异常或已断开 (错误码 {code})"),
        _ => format!("{action}: Windows 错误码 {code}"),
    }
}

fn normalize_com_device_path(port: &str) -> Result<String, String> {
    let trimmed = port.trim();
    let base = trimmed.strip_prefix(r"\\.\").unwrap_or(trimmed);
    let upper = base.to_ascii_uppercase();
    let num = upper.strip_prefix("COM").unwrap_or("");
    if num.is_empty() || !num.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("无效串口名称: {port} (仅允许 COMx)"));
    }
    Ok(format!(r"\\.\{upper}"))
}

impl WinSerialPort {
    pub(super) fn open(port: &str, config: SerialConfig) -> Result<Self, String> {
        let device_path = normalize_com_device_path(port)?;
        let wide = wide_null(&device_path);
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                ptr::null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                ptr::null_mut(),
            )
        };
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            return Err(format_win_error(&format!("打开串口 {port} 失败")));
        }
        let port_guard = Self { handle };

        unsafe {
            let _ = SetupComm(port_guard.handle, 16_384, 4_096);
            let mut dcb: DCB = std::mem::zeroed();
            dcb.DCBlength = std::mem::size_of::<DCB>() as u32;
            if GetCommState(port_guard.handle, &mut dcb) == 0 {
                return Err(format_win_error("读取串口参数失败"));
            }
            dcb.BaudRate = config.baud_rate.max(300);
            dcb.ByteSize = config.data_bits.clamp(5, 8);
            dcb.Parity = match config.parity {
                SerialParity::None => NOPARITY,
                SerialParity::Odd => ODDPARITY,
                SerialParity::Even => EVENPARITY,
            };
            dcb.StopBits = match config.stop_bits {
                SerialStopBits::One => ONESTOPBIT,
                SerialStopBits::Two => TWOSTOPBITS,
            };
            let mut flags = 1u32;
            if config.parity != SerialParity::None {
                flags |= 1u32 << 1;
            }
            dcb._bitfield = flags;
            if SetCommState(port_guard.handle, &dcb) == 0 {
                return Err(format_win_error(&format!(
                    "配置串口参数失败 ({} bps)",
                    config.baud_rate
                )));
            }
            let timeouts = COMMTIMEOUTS {
                ReadIntervalTimeout: u32::MAX,
                ReadTotalTimeoutMultiplier: 0,
                ReadTotalTimeoutConstant: 0,
                WriteTotalTimeoutMultiplier: 0,
                WriteTotalTimeoutConstant: 200,
            };
            if SetCommTimeouts(port_guard.handle, &timeouts) == 0 {
                return Err(format_win_error("配置串口超时失败"));
            }
            let _ = PurgeComm(
                port_guard.handle,
                PURGE_RXCLEAR | PURGE_TXCLEAR | PURGE_RXABORT | PURGE_TXABORT,
            );
        }

        Ok(port_guard)
    }

    pub(super) fn write_all(&mut self, data: &[u8]) -> Result<(), String> {
        let mut written_total = 0usize;
        while written_total < data.len() {
            let remaining = &data[written_total..];
            let mut written = 0u32;
            let ok = unsafe {
                WriteFile(
                    self.handle,
                    remaining.as_ptr(),
                    remaining.len().min(u32::MAX as usize) as u32,
                    &mut written,
                    ptr::null_mut(),
                )
            };
            if ok == 0 {
                return Err(format_win_error("串口写入失败"));
            }
            if written == 0 {
                return Err("串口写入超时".into());
            }
            written_total += written as usize;
        }
        Ok(())
    }

    pub(super) fn read_available(&mut self, buf: &mut [u8]) -> Result<usize, String> {
        if buf.is_empty() {
            return Ok(0);
        }
        let mut errors = 0u32;
        let mut stat: COMSTAT = unsafe { std::mem::zeroed() };
        let ok = unsafe { ClearCommError(self.handle, &mut errors, &mut stat) };
        if ok == 0 {
            return Err(format_win_error("读取串口状态失败"));
        }
        let queued = stat.cbInQue as usize;
        if queued == 0 {
            return Ok(0);
        }
        let want = queued.min(buf.len());
        let mut read = 0u32;
        let ok = unsafe {
            ReadFile(
                self.handle,
                buf.as_mut_ptr(),
                want as u32,
                &mut read,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(format_win_error("串口读取失败"));
        }
        Ok(read as usize)
    }

    pub(super) fn clear_buffers(&mut self) -> Result<(), String> {
        let ok = unsafe {
            PurgeComm(
                self.handle,
                PURGE_RXCLEAR | PURGE_TXCLEAR | PURGE_RXABORT | PURGE_TXABORT,
            )
        };
        if ok == 0 {
            return Err(format_win_error("清空串口缓冲区失败"));
        }
        Ok(())
    }
}

fn friendly_driver_note(device_name: &str) -> String {
    let trimmed = device_name
        .strip_prefix(r"\Device\")
        .unwrap_or(device_name)
        .trim();
    if trimmed.is_empty() {
        return "串口".into();
    }
    let upper = trimmed.to_ascii_uppercase();
    if upper.contains("VCP")
        || upper.contains("FTDI")
        || upper.contains("USBSER")
        || upper.contains("SILAB")
        || upper.contains("PROLIFIC")
    {
        format!("USB 串口 ({trimmed})")
    } else if upper.contains("CH34") || upper.contains("WCH") {
        format!("USB-RS485/CH34x ({trimmed})")
    } else {
        trimmed.to_owned()
    }
}

fn com_sort_key(port: &str) -> (u8, u32, String) {
    let upper = port.to_ascii_uppercase();
    if let Some(num) = upper
        .strip_prefix("COM")
        .and_then(|rest| rest.parse::<u32>().ok())
    {
        (0, num, upper)
    } else {
        (1, 0, upper)
    }
}

pub(super) fn list_ports() -> Vec<SerialPortInfo> {
    let mut ports = Vec::new();
    let subkey = wide_null(r"HARDWARE\DEVICEMAP\SERIALCOMM");
    let mut hkey: HKEY = ptr::null_mut();
    let status =
        unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey.as_ptr(), 0, KEY_READ, &mut hkey) };
    if status != ERROR_SUCCESS {
        return ports;
    }

    let mut index = 0u32;
    loop {
        let mut name_buf = [0u16; 256];
        let mut name_len = name_buf.len() as u32;
        let mut data_buf = [0u16; 256];
        let mut data_bytes = (data_buf.len() * 2) as u32;
        let mut kind = 0u32;
        let ret = unsafe {
            RegEnumValueW(
                hkey,
                index,
                name_buf.as_mut_ptr(),
                &mut name_len,
                ptr::null_mut(),
                &mut kind,
                data_buf.as_mut_ptr() as *mut u8,
                &mut data_bytes,
            )
        };
        if ret == ERROR_NO_MORE_ITEMS {
            break;
        }
        index += 1;
        if ret != ERROR_SUCCESS || kind != REG_SZ {
            continue;
        }
        let dev_name = String::from_utf16_lossy(&name_buf[..name_len as usize])
            .trim_end_matches('\0')
            .to_owned();
        let word_count = (data_bytes as usize / 2).min(data_buf.len());
        let port = String::from_utf16_lossy(&data_buf[..word_count])
            .trim_end_matches('\0')
            .trim()
            .to_owned();
        if port.is_empty() {
            continue;
        }
        let note = friendly_driver_note(&dev_name);
        ports.push(SerialPortInfo {
            label: format!("{port} · {note}"),
            port,
            note,
        });
    }

    unsafe {
        RegCloseKey(hkey);
    }

    ports.sort_by_key(|item| com_sort_key(&item.port));
    ports.dedup_by(|a, b| a.port.eq_ignore_ascii_case(&b.port));
    ports
}
