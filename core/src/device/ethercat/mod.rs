pub mod device;
pub mod neofsa;
pub mod profile;
pub mod session;
pub mod telemetry;
pub mod update;
pub mod variables;

pub const FSANEO_XML: &str = include_str!("fsaneo.xml");

pub use rtlink::ethercat::{
    Adapter, DataType, DeviceDescription, DeviceIdentity, Entry, Esi, InitCommand, Layout, Master,
    Object, Pdo, Slave, StationAlias, adapters, available, capability, esi, foe, master, process,
    station_alias, timing,
};
