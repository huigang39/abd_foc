use super::{SerialConfig, SerialParity, SerialPortInfo, SerialStopBits};
use std::{ffi::CString, fs, io, os::unix::ffi::OsStrExt, path::Path};

pub(super) struct UnixSerialPort {
    fd: libc::c_int,
}

impl Drop for UnixSerialPort {
    fn drop(&mut self) {
        if self.fd >= 0 {
            unsafe {
                libc::close(self.fd);
            }
        }
    }
}

fn baud_to_speed(baud: u32) -> Option<libc::speed_t> {
    Some(match baud {
        9_600 => libc::B9600,
        19_200 => libc::B19200,
        38_400 => libc::B38400,
        57_600 => libc::B57600,
        115_200 => libc::B115200,
        230_400 => libc::B230400,
        #[cfg(target_os = "linux")]
        460_800 => libc::B460800,
        #[cfg(target_os = "linux")]
        500_000 => libc::B500000,
        #[cfg(target_os = "linux")]
        921_600 => libc::B921600,
        #[cfg(target_os = "linux")]
        1_000_000 => libc::B1000000,
        #[cfg(target_os = "linux")]
        2_000_000 => libc::B2000000,
        #[cfg(target_os = "linux")]
        2_500_000 => libc::B2500000,
        #[cfg(target_os = "linux")]
        3_000_000 => libc::B3000000,
        _ => return None,
    })
}

#[cfg(all(
    target_os = "linux",
    any(
        target_arch = "x86_64",
        target_arch = "x86",
        target_arch = "aarch64",
        target_arch = "arm",
        target_arch = "riscv64"
    )
))]
fn set_custom_baud(fd: libc::c_int, baud: u32) -> Result<(), String> {
    const TCGETS2: libc::c_ulong = 0x802C_542A;
    const TCSETS2: libc::c_ulong = 0x402C_542B;
    const BOTHER: libc::tcflag_t = 0x1000;
    const CBAUD: libc::tcflag_t = 0x100F;
    #[repr(C)]
    struct Termios2 {
        c_iflag: libc::tcflag_t,
        c_oflag: libc::tcflag_t,
        c_cflag: libc::tcflag_t,
        c_lflag: libc::tcflag_t,
        c_line: libc::cc_t,
        c_cc: [libc::cc_t; 19],
        c_ispeed: libc::speed_t,
        c_ospeed: libc::speed_t,
    }
    unsafe {
        let mut tio: Termios2 = std::mem::zeroed();
        if libc::ioctl(fd, TCGETS2, &mut tio) != 0 {
            return Err(format!(
                "读取 Linux 串口波特率失败: {}",
                io::Error::last_os_error()
            ));
        }
        tio.c_cflag &= !CBAUD;
        tio.c_cflag |= BOTHER;
        tio.c_ispeed = baud;
        tio.c_ospeed = baud;
        if libc::ioctl(fd, TCSETS2, &tio) != 0 {
            return Err(format!(
                "设置自定义波特率 {baud} bps 失败: {}",
                io::Error::last_os_error()
            ));
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn set_custom_baud(fd: libc::c_int, baud: u32) -> Result<(), String> {
    const IOSSIOSPEED: libc::c_ulong =
        0x8000_5402 | ((std::mem::size_of::<libc::speed_t>() as libc::c_ulong) << 16);
    let speed = baud as libc::speed_t;
    let ret = unsafe { libc::ioctl(fd, IOSSIOSPEED, &speed) };
    if ret != 0 {
        return Err(format!(
            "设置 macOS 自定义波特率 {baud} bps 失败: {}",
            io::Error::last_os_error()
        ));
    }
    Ok(())
}

#[cfg(not(any(
    all(
        target_os = "linux",
        any(
            target_arch = "x86_64",
            target_arch = "x86",
            target_arch = "aarch64",
            target_arch = "arm",
            target_arch = "riscv64"
        )
    ),
    target_os = "macos"
)))]
fn set_custom_baud(_fd: libc::c_int, baud: u32) -> Result<(), String> {
    Err(format!("当前平台不支持自定义波特率 {baud} bps"))
}

impl UnixSerialPort {
    pub(super) fn open(port: &str, config: SerialConfig) -> Result<Self, String> {
        let trimmed = port.trim();
        if !trimmed.starts_with("/dev/") || trimmed.contains("..") {
            return Err(format!("无效串口设备路径: {port}"));
        }
        let cpath = CString::new(Path::new(trimmed).as_os_str().as_bytes())
            .map_err(|_| "串口路径包含无效空字符".to_owned())?;
        let fd = unsafe {
            libc::open(
                cpath.as_ptr(),
                libc::O_RDWR | libc::O_NOCTTY | libc::O_NONBLOCK,
            )
        };
        if fd < 0 {
            return Err(format!(
                "打开串口 {port} 失败: {}",
                io::Error::last_os_error()
            ));
        }
        let guard = Self { fd };
        unsafe {
            let mut tio: libc::termios = std::mem::zeroed();
            if libc::tcgetattr(guard.fd, &mut tio) != 0 {
                return Err(format!("读取串口属性失败: {}", io::Error::last_os_error()));
            }
            libc::cfmakeraw(&mut tio);
            tio.c_cflag |= libc::CREAD | libc::CLOCAL;
            tio.c_cflag &= !libc::CSIZE;
            tio.c_cflag |= match config.data_bits {
                5 => libc::CS5,
                6 => libc::CS6,
                7 => libc::CS7,
                _ => libc::CS8,
            };
            match config.parity {
                SerialParity::None => {
                    tio.c_cflag &= !(libc::PARENB | libc::PARODD);
                }
                SerialParity::Odd => {
                    tio.c_cflag |= libc::PARENB | libc::PARODD;
                }
                SerialParity::Even => {
                    tio.c_cflag |= libc::PARENB;
                    tio.c_cflag &= !libc::PARODD;
                }
            }
            match config.stop_bits {
                SerialStopBits::One => tio.c_cflag &= !libc::CSTOPB,
                SerialStopBits::Two => tio.c_cflag |= libc::CSTOPB,
            }
            tio.c_cc[libc::VMIN] = 0;
            tio.c_cc[libc::VTIME] = 0;
            if let Some(speed) = baud_to_speed(config.baud_rate) {
                libc::cfsetispeed(&mut tio, speed);
                libc::cfsetospeed(&mut tio, speed);
            }
            if libc::tcsetattr(guard.fd, libc::TCSANOW, &tio) != 0 {
                return Err(format!("配置串口属性失败: {}", io::Error::last_os_error()));
            }
        }
        if baud_to_speed(config.baud_rate).is_none() {
            set_custom_baud(guard.fd, config.baud_rate)?;
        }
        unsafe {
            libc::tcflush(guard.fd, libc::TCIOFLUSH);
        }
        Ok(guard)
    }

    pub(super) fn write_all(&mut self, data: &[u8]) -> Result<(), String> {
        let mut offset = 0usize;
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(500);
        while offset < data.len() {
            let ret = unsafe {
                libc::write(
                    self.fd,
                    data[offset..].as_ptr() as *const libc::c_void,
                    data.len() - offset,
                )
            };
            if ret < 0 {
                let err = io::Error::last_os_error();
                if err.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                if err.kind() == io::ErrorKind::WouldBlock {
                    let remaining = deadline
                        .saturating_duration_since(std::time::Instant::now())
                        .as_millis()
                        .min(i32::MAX as u128) as i32;
                    if remaining <= 0 {
                        return Err("串口写入超时".into());
                    }
                    let mut pfd = libc::pollfd {
                        fd: self.fd,
                        events: libc::POLLOUT,
                        revents: 0,
                    };
                    let ready = unsafe { libc::poll(&mut pfd, 1, remaining) };
                    if ready < 0 {
                        let poll_err = io::Error::last_os_error();
                        if poll_err.kind() == io::ErrorKind::Interrupted {
                            continue;
                        }
                        return Err(format!("串口写入等待失败: {poll_err}"));
                    }
                    if ready == 0 {
                        return Err("串口写入超时".into());
                    }
                    continue;
                }
                return Err(format!("串口写入失败: {err}"));
            }
            if ret == 0 {
                return Err("串口写入返回 0 字节".into());
            }
            offset += ret as usize;
        }
        Ok(())
    }

    pub(super) fn read_available(&mut self, buf: &mut [u8]) -> Result<usize, String> {
        if buf.is_empty() {
            return Ok(0);
        }
        let ret = unsafe { libc::read(self.fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
        if ret < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::WouldBlock || err.kind() == io::ErrorKind::Interrupted {
                return Ok(0);
            }
            return Err(format!("串口读取失败: {err}"));
        }
        Ok(ret as usize)
    }

    pub(super) fn clear_buffers(&mut self) -> Result<(), String> {
        let ret = unsafe { libc::tcflush(self.fd, libc::TCIOFLUSH) };
        if ret != 0 {
            return Err(format!(
                "清空串口缓冲区失败: {}",
                io::Error::last_os_error()
            ));
        }
        Ok(())
    }
}

pub(super) fn list_ports() -> Vec<SerialPortInfo> {
    let mut ports = Vec::new();
    let Ok(entries) = fs::read_dir("/dev") else {
        return ports;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let matched = name.starts_with("ttyUSB")
            || name.starts_with("ttyACM")
            || name.starts_with("cu.usb")
            || name.starts_with("cu.wch")
            || name.starts_with("cu.SLAB");
        if !matched {
            continue;
        }
        let path = format!("/dev/{name}");
        ports.push(SerialPortInfo {
            label: format!("{path} · USB 串口"),
            port: path,
            note: "USB 串口".into(),
        });
    }
    ports.sort_by(|a, b| a.port.cmp(&b.port));
    ports
}
