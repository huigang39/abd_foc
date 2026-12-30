pub mod communication;
pub mod ffi;
pub mod flash;
pub mod gate;
pub mod hss;
mod installation;
mod probe;
pub(crate) use probe::library;
pub mod symbols;
pub mod tuning;
pub mod usb_probes;
pub mod watch;

pub use ffi::{list_debugger_probes, list_probes};
pub use installation::{jlink_executable, jlink_library, jlink_version};
use serde::{Deserialize, Serialize};
pub use usb_probes::DebuggerProbeInfo;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DebugInterface {
    #[default]
    Swd,
    Jtag,
}

impl DebugInterface {
    pub fn name(self) -> &'static str {
        match self {
            Self::Swd => "SWD",
            Self::Jtag => "JTAG",
        }
    }

    pub fn id(self) -> i32 {
        match self {
            Self::Swd => 1,
            Self::Jtag => 0,
        }
    }

    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "swd" => Ok(Self::Swd),
            "jtag" => Ok(Self::Jtag),
            other => Err(if crate::transport::is_zh() {
                format!("未知 J-Link 调试接口\"{other}\"(可选: swd, jtag)")
            } else {
                format!("Unknown J-Link debug interface \"{other}\" (expected: swd, jtag)")
            }),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveAttach {
    pub script: String,
    pub core: String,
}

pub fn capability() -> crate::transport::AdapterCapability {
    crate::transport::AdapterCapability {
        kind: crate::transport::TransportKind::Debugger,
        name: "debugger",
        available: ffi::library_available(),
        reason: crate::transport::tr(
            "SEGGER J-Link runtime library not found; install SEGGER J-Link software first",
            "未检测到 SEGGER J-Link 运行库, 请先安装 SEGGER J-Link 驱动",
        ),
    }
}
