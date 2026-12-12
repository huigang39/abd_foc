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
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    Zh,
}

static CURRENT_LANG: AtomicU8 = AtomicU8::new(0);

pub fn set_lang(lang: Lang) {
    let code = match lang {
        Lang::En => 0,
        Lang::Zh => 1,
    };
    CURRENT_LANG.store(code, Ordering::Relaxed);
}

pub fn lang() -> Lang {
    if CURRENT_LANG.load(Ordering::Relaxed) == 1 {
        Lang::Zh
    } else {
        Lang::En
    }
}

pub fn is_zh() -> bool {
    lang() == Lang::Zh
}

pub fn parse_lang(raw: &str) -> Lang {
    match raw.trim().to_ascii_lowercase().as_str() {
        "zh" | "zh-cn" | "zh_cn" | "cn" | "chinese" => Lang::Zh,
        _ => Lang::En,
    }
}

pub fn tr<'a>(en: &'a str, zh: &'a str) -> &'a str {
    if is_zh() { zh } else { en }
}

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
