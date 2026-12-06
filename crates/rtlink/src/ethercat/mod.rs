pub mod device;
pub mod esi;
pub mod foe;
pub mod master;
mod native;
pub mod neofsa;
pub mod process;
pub mod profile;
pub mod session;
pub mod timing;
mod station_alias;
pub mod telemetry;
pub mod update;
pub mod variables;

pub use esi::{DeviceDescription, DeviceIdentity, Esi, Object, Pdo};
pub use master::{Adapter, Master, Slave, adapters, available};
pub use process::{DataType, Entry, Layout};
pub use station_alias::StationAlias;

pub fn capability() -> crate::AdapterCapability {
    crate::AdapterCapability {
        kind: crate::TransportKind::Ethercat,
        name: "EtherCAT",
        available: available(),
        reason: "请安装 Npcap 后重启程序。",
    }
}
mod float16;
