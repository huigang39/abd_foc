pub mod canfd;
pub mod duration;
pub mod ethercat;
pub mod ethernet;
pub mod host_tuning;
pub mod jlink;
pub mod memory;
pub mod profile;
pub mod serial;
pub mod session;
pub mod ts1000;

pub use jlink::{DebugInterface, LiveAttach, flash};
pub use memory::{MemoryVariable, ScalarType, VariableReading};
pub use profile::{DeviceProfile, ObjectEntry, PdoProfile, ProfileConnection};
pub use rt_shared::{terminal, tr_format};
pub use session::{diagnostics, share as session_share};
pub use terminal::{Lang, is_zh, lang, parse_lang, set_lang, tr};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TransportKind {
    Debugger,
    Ethernet,
    Can,
    Serial,
}

impl TransportKind {
    pub fn capability(self) -> AdapterCapability {
        match self {
            Self::Debugger => jlink::capability(),
            Self::Ethernet => ethercat::capability(),
            Self::Can => canfd::capability(),
            Self::Serial => serial::capability(),
        }
    }
}

pub struct AdapterCapability {
    pub kind: TransportKind,
    pub name: &'static str,
    pub available: bool,
    pub reason: &'static str,
}

pub fn capabilities() -> [AdapterCapability; 4] {
    [
        TransportKind::Debugger,
        TransportKind::Ethernet,
        TransportKind::Can,
        TransportKind::Serial,
    ]
    .map(TransportKind::capability)
}
