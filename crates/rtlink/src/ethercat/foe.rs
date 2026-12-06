use sha2::{Digest, Sha256};
use std::io::Read;
use std::{
    path::Path,
    time::{Duration, Instant},
};

pub const MAX_FIRMWARE_BYTES: usize = 64 * 1024 * 1024;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Preparing,
    Transferring,
    AwaitingFinalAck,
    Transferred,
    Cancelled,
    Failed,
}
#[derive(Clone, Debug)]
pub struct Progress {
    pub stage: Stage,
    pub acknowledged: usize,
    pub total: usize,
}
#[derive(Clone, Debug)]
pub struct Options {
    pub remote_name: String,
    pub password: u32,
    pub bootstrap: bool,
    pub response_timeout: Duration,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            remote_name: String::new(),
            password: 0,
            bootstrap: true,
            response_timeout: Duration::from_secs(5),
        }
    }
}
impl Options {
    pub fn validate(&self) -> Result<(), String> {
        if self.remote_name.is_empty()
            || self.remote_name.len() > 1474
            || self.remote_name.contains(['\0', '\r', '\n'])
        {
            return Err("请填写设备要求的目标文件名。".into());
        }
        if self.response_timeout < Duration::from_millis(100)
            || self.response_timeout > Duration::from_secs(120)
        {
            return Err("FoE 等待时间须为 100 ms～120 s。".into());
        }
        Ok(())
    }
}
#[derive(Clone, Debug)]
pub struct Firmware {
    pub bytes: Vec<u8>,
    pub sha256: String,
}
impl Firmware {
    pub fn verify(&self, expected_sha256: &str) -> Result<(), String> {
        if self.sha256 != expected_sha256 {
            return Err("升级文件已变化，请重新选择文件。".into());
        }
        Ok(())
    }
    pub fn read(path: &Path) -> Result<Self, String> {
        let length = std::fs::metadata(path)
            .map_err(|e| format!("无法读取升级文件：{e}"))?
            .len();
        if length == 0 || length > MAX_FIRMWARE_BYTES as u64 {
            return Err("升级文件须为 1 字节～64 MiB。".into());
        }
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .map_err(|e| format!("无法读取升级文件：{e}"))?
            .take(MAX_FIRMWARE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("无法读取升级文件：{e}"))?;
        Self::from_bytes(bytes)
    }
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, String> {
        if bytes.is_empty() || bytes.len() > MAX_FIRMWARE_BYTES {
            return Err("升级文件大小无效。".into());
        }
        Ok(Self {
            sha256: format!("{:x}", Sha256::digest(&bytes)),
            bytes,
        })
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packet {
    pub opcode: u8,
    pub number: u32,
    pub data: Vec<u8>,
}
pub trait Transport {
    fn capacity(&self) -> usize;
    fn prepare(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn send(&mut self, packet: &Packet) -> Result<(), String>;
    fn receive(&mut self) -> Result<Option<Packet>, String>;
}

pub fn download(
    transport: &mut impl Transport,
    firmware: &Firmware,
    options: &Options,
    mut report: impl FnMut(Progress) -> bool,
) -> Result<(), String> {
    options.validate()?;
    let capacity = transport.capacity();
    if capacity == 0 || capacity > 1474 {
        return Err("设备 FoE 邮箱大小无效。".into());
    }
    if options.remote_name.is_empty()
        || options.remote_name.len() > capacity
        || options.remote_name.contains(['\0', '\r', '\n'])
    {
        return Err("请填写设备要求的目标文件名。".into());
    }
    let mut started = false;
    let result = transfer(transport, firmware, options, &mut report, &mut started);
    if result.is_err() && started {
        let _ = transport.send(&Packet {
            opcode: 5,
            number: 0x8000,
            data: vec![],
        });
    }
    result
}

fn transfer(
    transport: &mut impl Transport,
    firmware: &Firmware,
    options: &Options,
    report: &mut impl FnMut(Progress) -> bool,
    started: &mut bool,
) -> Result<(), String> {
    let capacity = transport.capacity();
    let total = firmware.bytes.len();
    let mut acknowledged = 0;
    let start_time = Instant::now();
    let mut packet = Packet {
        opcode: 2,
        number: options.password,
        data: options.remote_name.as_bytes().to_vec(),
    };
    let mut sequence = 0u32;
    loop {
        let stage = if sequence == 0 {
            Stage::Preparing
        } else if packet.data.len() < capacity {
            Stage::AwaitingFinalAck
        } else {
            Stage::Transferring
        };
        if !report(Progress {
            stage,
            acknowledged,
            total,
        }) {
            return Err("升级已取消；请检查设备状态后再操作。".into());
        }
        if !*started {
            transport.prepare()?;
            if !report(Progress {
                stage,
                acknowledged,
                total,
            }) {
                return Err("升级已取消；尚未发送文件。".into());
            }
            *started = true;
        }
        transport.send(&packet)?;
        let deadline = Instant::now() + options.response_timeout;
        loop {
            if !report(Progress {
                stage,
                acknowledged,
                total,
            }) {
                return Err("升级已取消；请检查设备状态后再操作。".into());
            }
            if Instant::now() >= deadline || start_time.elapsed() > Duration::from_secs(1800) {
                return Err(format!(
                    "设备应答超时（已确认 {acknowledged}/{total} 字节）。请检查设备，勿直接重复升级。"
                ));
            }
            let Some(reply) = transport.receive()? else {
                continue;
            };
            match reply.opcode {
                4 if reply.number == sequence => break,
                4 if reply.number < sequence => continue,
                4 => return Err("设备 FoE 应答顺序错误，升级已停止。".into()),
                5 => {
                    return Err(format!(
                        "设备拒绝升级，请核对升级包和密码。\n\n详情：\nFoE 0x{:08X}：{}",
                        reply.number,
                        String::from_utf8_lossy(&reply.data).trim_end_matches('\0')
                    ));
                }
                6 => {
                    std::thread::sleep(Duration::from_millis(10));
                    transport.send(&packet)?;
                }
                _ => return Err("设备返回了无效的 FoE 应答。".into()),
            }
        }
        if sequence != 0 {
            acknowledged += packet.data.len();
            if packet.data.len() < capacity {
                report(Progress {
                    stage: Stage::Transferred,
                    acknowledged,
                    total,
                });
                return Ok(());
            }
        }
        sequence = sequence.checked_add(1).ok_or("升级包分段数量过多。")?;
        let end = (acknowledged + capacity).min(total);
        packet = Packet {
            opcode: 3,
            number: sequence,
            data: firmware.bytes[acknowledged..end].to_vec(),
        };
    }
}


