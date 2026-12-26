mod adapters;
pub mod esi;
pub mod float16;
pub mod foe;
pub mod master;
mod native;
pub mod process;
pub mod station_alias;
pub mod timing;

pub use adapters::{Adapter, adapters};
pub use esi::{DeviceDescription, DeviceIdentity, Esi, InitCommand, Object, Pdo};
pub use master::{Master, Slave, available};
pub use process::{DataType, Entry, Layout};
pub use station_alias::StationAlias;

pub fn capability() -> crate::transport::AdapterCapability {
    crate::transport::AdapterCapability {
        kind: crate::transport::TransportKind::Ethercat,
        name: "EtherCAT",
        available: available(),
        reason: crate::transport::tr(
            "Install Npcap and restart the program",
            "请安装 Npcap 后重启程序",
        ),
    }
}
