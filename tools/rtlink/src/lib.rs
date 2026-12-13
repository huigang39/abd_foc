#![recursion_limit = "256"]

pub mod canfd;
pub mod cli;
pub mod daemon;
pub mod driver_diagnostics;
pub mod duration;
pub mod ethercat;
pub mod gravity;
pub mod gui_bridge;
pub mod jlink;
pub mod memory;
pub mod midi;
pub mod profile;
pub mod session;
pub mod stream;
pub mod tui;

pub use cli::format as cli_format;
pub use jlink::{DebugInterface, LiveAttach, flash};
pub use memory::{MemoryVariable, ScalarType, VariableReading};
pub use profile::{DeviceProfile, ObjectEntry, PdoProfile, ProfileConnection};
pub use session::{diagnostics, share as session_share};
pub use crate::terminal::{Lang, is_zh, lang, parse_lang, set_lang, tr};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TransportKind {
    Jlink,
    Ethercat,
    CanFd,
}

impl TransportKind {
    pub fn capability(self) -> AdapterCapability {
        match self {
            Self::Jlink => jlink::capability(),
            Self::Ethercat => ethercat::capability(),
            Self::CanFd => canfd::capability(),
        }
    }
}

pub struct AdapterCapability {
    pub kind: TransportKind,
    pub name: &'static str,
    pub available: bool,
    pub reason: &'static str,
}

pub fn capabilities() -> [AdapterCapability; 3] {
    [
        TransportKind::Jlink,
        TransportKind::Ethercat,
        TransportKind::CanFd,
    ]
    .map(TransportKind::capability)
}

#[path = "../../rtcode/src/terminal/mod.rs"]
pub mod terminal;
#[path = "../../rtcode/src/terminal/tui.rs"]
pub mod terminal_ui;
