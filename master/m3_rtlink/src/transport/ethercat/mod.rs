mod adapters;
pub mod esi;
pub mod foe;
pub mod master;
mod native;
pub mod nic_tuning;
pub mod process;
pub mod station_alias;

pub use adapters::{Adapter, adapters};
pub use esi::{DeviceDescription, DeviceIdentity, Esi, InitCommand, Object, Pdo};
pub use master::{Master, Slave, available, backend_label};
pub use nic_tuning::{NicRealtimeReport, inspect_nic_realtime};
pub use process::{DataType, Entry, Layout};
pub use station_alias::StationAlias;
pub use timing::{MAX_CYCLE_US, MIN_CYCLE_US};

pub mod float16 {
    pub fn decode(value: u16) -> f32 {
        let sign = u32::from(value & 0x8000) << 16;
        let mut exponent = u32::from((value >> 10) & 31);
        let mut fraction = u32::from(value & 1023);
        let bits = if exponent == 0 {
            if fraction == 0 {
                sign
            } else {
                exponent = 113;
                while fraction & 1024 == 0 {
                    fraction <<= 1;
                    exponent -= 1;
                }
                sign | exponent << 23 | (fraction & 1023) << 13
            }
        } else {
            sign | (if exponent == 31 { 255 } else { exponent + 112 }) << 23 | fraction << 13
        };
        f32::from_bits(bits)
    }

    pub fn encode(value: f32) -> u16 {
        let bits = value.to_bits();
        let sign = (bits >> 16) & 0x8000;
        let exponent = (bits >> 23) & 255;
        let fraction = bits & 0x7fffff;
        let magnitude = if exponent == 255 {
            0x7c00
                | if fraction != 0 {
                    0x200 | fraction >> 13
                } else {
                    0
                }
        } else if exponent >= 143 {
            0x7c00
        } else if exponent < 102 {
            0
        } else if exponent < 113 {
            let shift = 126 - exponent;
            let significand = fraction | 0x800000;
            (significand + ((1 << (shift - 1)) - 1) + ((significand >> shift) & 1)) >> shift
        } else {
            ((exponent - 112) << 10) + ((fraction + 0xfff + ((fraction >> 13) & 1)) >> 13)
        };
        (sign | magnitude) as u16
    }
}

pub mod timing {
    use std::time::Duration;

    pub const MIN_CYCLE_US: u32 = 100;
    pub const MAX_CYCLE_US: u32 = 100_000;

    pub fn receive<T>(
        rx: &std::sync::mpsc::Receiver<T>,
        wait: Duration,
        waiter: &crate::transport::duration::DeadlineWaiter,
    ) -> Result<T, std::sync::mpsc::RecvTimeoutError> {
        if wait >= Duration::from_millis(1) {
            return rx.recv_timeout(wait);
        }
        match rx.try_recv() {
            Ok(command) => return Ok(command),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                return Err(std::sync::mpsc::RecvTimeoutError::Disconnected);
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
        waiter.wait(wait);
        rx.try_recv().map_err(|error| match error {
            std::sync::mpsc::TryRecvError::Empty => std::sync::mpsc::RecvTimeoutError::Timeout,
            std::sync::mpsc::TryRecvError::Disconnected => {
                std::sync::mpsc::RecvTimeoutError::Disconnected
            }
        })
    }
}

pub fn capability() -> crate::transport::AdapterCapability {
    crate::transport::AdapterCapability {
        kind: crate::transport::TransportKind::Ethernet,
        name: "ethernet",
        available: true,
        reason: if available() {
            ""
        } else {
            crate::transport::tr(
                "Ethernet UDP ready; install Npcap and restart for EtherCAT raw frames",
                "以太网 UDP 已就绪; 如需使用 EtherCAT 原始帧请安装 Npcap 后重启程序",
            )
        },
    }
}
