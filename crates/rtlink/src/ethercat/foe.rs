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
                        "设备拒绝升级，请核对升级包和密码。\n\n技术详情：\nFoE 0x{:08X}：{}",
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    struct Mock {
        sent: Vec<Packet>,
        replies: VecDeque<Packet>,
    }
    impl Transport for Mock {
        fn capacity(&self) -> usize {
            8
        }
        fn send(&mut self, p: &Packet) -> Result<(), String> {
            self.sent.push(p.clone());
            Ok(())
        }
        fn receive(&mut self) -> Result<Option<Packet>, String> {
            Ok(self.replies.pop_front())
        }
    }
    fn mock(replies: &[(u8, u32)]) -> Mock {
        Mock {
            sent: vec![],
            replies: replies
                .iter()
                .map(|&(opcode, number)| Packet {
                    opcode,
                    number,
                    data: vec![],
                })
                .collect(),
        }
    }
    fn options() -> Options {
        Options {
            remote_name: "fw.bin".into(),
            ..Options::default()
        }
    }
    #[test]
    fn exact_multiple_requires_final_empty_packet_and_counts_only_acknowledgments() {
        let mut transport = mock(&[(4, 0), (4, 1), (4, 1), (4, 2), (4, 3)]);
        let firmware = Firmware::from_bytes((0..16).collect()).unwrap();
        let mut progress = vec![];
        download(&mut transport, &firmware, &options(), |p| {
            progress.push(p);
            true
        })
        .unwrap();
        assert_eq!(
            transport
                .sent
                .iter()
                .map(|p| p.data.len())
                .collect::<Vec<_>>(),
            [6, 8, 8, 0]
        );
        let last = progress.last().unwrap();
        assert_eq!(last.stage, Stage::Transferred);
        assert_eq!(last.acknowledged, 16);
    }
    #[test]
    fn busy_resends_same_packet_and_device_errors_never_report_success() {
        let mut t = mock(&[(4, 0), (6, 0), (4, 1)]);
        let fw = Firmware::from_bytes(vec![1, 2, 3]).unwrap();
        download(&mut t, &fw, &options(), |_| true).unwrap();
        assert_eq!(t.sent[1], t.sent[2]);
        let mut t = mock(&[(4, 0), (5, 0x8002)]);
        let mut success = false;
        assert!(
            download(&mut t, &fw, &options(), |p| {
                success |= p.stage == Stage::Transferred;
                true
            })
            .is_err()
        );
        assert!(!success);
    }
    #[test]
    fn cancellation_prevents_first_write() {
        let mut t = mock(&[]);
        let fw = Firmware::from_bytes(vec![1]).unwrap();
        assert!(download(&mut t, &fw, &options(), |_| false).is_err());
        assert!(t.sent.is_empty());
    }
    #[test]
    fn cancellation_during_mailbox_preparation_prevents_the_request() {
        let mut t = mock(&[]);
        let fw = Firmware::from_bytes(vec![1]).unwrap();
        let mut polls = 0;
        assert!(
            download(&mut t, &fw, &options(), |_| {
                polls += 1;
                polls < 2
            })
            .is_err()
        );
        assert!(t.sent.is_empty());
    }
    #[test]
    fn cancellation_after_ack_does_not_send_another_block() {
        let mut t = mock(&[(4, 0), (4, 1)]);
        let fw = Firmware::from_bytes(vec![7; 24]).unwrap();
        assert!(download(&mut t, &fw, &options(), |p| p.acknowledged < 8).is_err());
        assert_eq!(
            t.sent
                .iter()
                .map(|p| (p.opcode, p.number))
                .collect::<Vec<_>>(),
            [(2, 0), (3, 1), (5, 0x8000)]
        );
    }
    #[test]
    fn invalid_options_and_modified_file_fail_before_sending() {
        let mut t = mock(&[]);
        let fw = Firmware::from_bytes(vec![1, 2]).unwrap();
        let mut options = options();
        options.remote_name = "too-long-for-mailbox.bin".into();
        assert!(download(&mut t, &fw, &options, |_| true).is_err());
        assert!(t.sent.is_empty());
        fw.verify(&fw.sha256).unwrap();
        assert!(
            Firmware::from_bytes(vec![2, 1])
                .unwrap()
                .verify(&fw.sha256)
                .is_err()
        );
    }
    #[test]
    fn timeout_and_out_of_order_ack_never_restart_the_file() {
        let fw = Firmware::from_bytes(vec![1]).unwrap();
        for replies in [vec![], vec![(4, 2)]] {
            let mut t = mock(&replies);
            let mut options = options();
            options.response_timeout = Duration::from_millis(100);
            assert!(
                download(&mut t, &fw, &options, |p| {
                    assert_ne!(p.stage, Stage::Transferred);
                    true
                })
                .is_err()
            );
            assert_eq!(t.sent.iter().map(|p| p.opcode).collect::<Vec<_>>(), [2, 5]);
        }
    }
    #[test]
    fn all_data_acked_without_the_final_empty_ack_is_not_transferred() {
        let fw = Firmware::from_bytes(vec![1; 8]).unwrap();
        let mut t = mock(&[(4, 0), (4, 1)]);
        let mut options = options();
        options.response_timeout = Duration::from_millis(100);
        let mut waiting = false;
        assert!(
            download(&mut t, &fw, &options, |progress| {
                assert_ne!(progress.stage, Stage::Transferred);
                if progress.stage == Stage::AwaitingFinalAck {
                    waiting = true;
                    assert_eq!(progress.acknowledged, progress.total);
                }
                true
            })
            .is_err()
        );
        assert!(waiting);
        assert_eq!(
            t.sent
                .iter()
                .map(|p| (p.opcode, p.number))
                .collect::<Vec<_>>(),
            [(2, 0), (3, 1), (3, 2), (5, 0x8000)]
        );
    }
}
