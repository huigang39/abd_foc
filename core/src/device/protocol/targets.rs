pub use rtlink::{DebugInterface, LiveAttach};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugTarget {
    pub device: String,
    pub interface: DebugInterface,
    pub mailbox: u32,
    pub parameters: u32,
    pub image_address: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code_address: Option<u32>,
    #[serde(default)]
    pub uid_address: u32,
    #[serde(default)]
    pub uid_bytes: usize,
    #[serde(default)]
    pub identity_address: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live_attach: Option<LiveAttach>,
}

const STM32H7_LIVE_ATTACH_SCRIPT: &str = "int InitTarget(void) { return 0; }\nint OnDisconnectTarget(void) { JLINK_ExecCommand(\"SetSkipDebugDeInit=1\"); return 0; }\n";

#[derive(Clone, Debug)]
pub struct PlatformDebugInfo {
    pub id: String,
    pub name: String,
    pub mcus: Vec<String>,
    pub capabilities: Vec<String>,
    pub debug: DebugTarget,
}

impl PlatformDebugInfo {
    pub fn supports(&self, capability: &str) -> bool {
        self.capabilities.iter().any(|c| c == capability)
    }
}

pub struct TargetRegistry {
    pub platforms: &'static [PlatformDebugInfo],
}

pub fn registry() -> TargetRegistry {
    TargetRegistry {
        platforms: builtin_platforms(),
    }
}

pub fn builtin_platforms() -> &'static [PlatformDebugInfo] {
    static LIST: OnceLock<Vec<PlatformDebugInfo>> = OnceLock::new();
    LIST.get_or_init(|| {
        vec![
            PlatformDebugInfo {
                id: "stm32h7".into(),
                name: "STM32H7".into(),
                mcus: vec![
                    "STM32H7".into(),
                    "STM32H745".into(),
                    "STM32H745II".into(),
                    "STM32H745IIK6".into(),
                ],
                capabilities: vec!["calibrationBackup".into()],
                debug: DebugTarget {
                    device: "STM32H745II".into(),
                    interface: DebugInterface::Swd,
                    mailbox: 0x3800_0100,
                    parameters: 0x3800_0800,
                    image_address: 0x0800_0000,
                    code_address: None,
                    uid_address: 0x1FF1_E800,
                    uid_bytes: 12,
                    identity_address: 0x2001_FFC0,
                    live_attach: Some(LiveAttach {
                        script: STM32H7_LIVE_ATTACH_SCRIPT.into(),
                        core: "Cortex-M7".into(),
                    }),
                },
            },
            PlatformDebugInfo {
                id: "hpm5e".into(),
                name: "HPM5E".into(),
                mcus: vec![
                    "HPM5E".into(),
                    "HPM5E3Y".into(),
                    "HPM5E3YIGN1".into(),
                    "HPM5E3YxGNx".into(),
                ],
                capabilities: vec![],
                debug: DebugTarget {
                    device: "HPM5E3YxGNx".into(),
                    interface: DebugInterface::Jtag,
                    mailbox: 0xF020_0000,
                    parameters: 0xF020_0200,
                    image_address: 0x8000_0000,
                    code_address: None,
                    uid_address: 0,
                    uid_bytes: 0,
                    identity_address: 0xF020_1FC0,
                    live_attach: None,
                },
            },
            PlatformDebugInfo {
                id: "psc3".into(),
                name: "PSC3".into(),
                mcus: vec!["PSC3".into(), "PSC3M5".into(), "PSC3M5FDS2LGQ1".into()],
                capabilities: vec![],
                debug: DebugTarget {
                    device: "PSC3M5FDS2LGQ1".into(),
                    interface: DebugInterface::Swd,
                    mailbox: 0x3400_F000,
                    parameters: 0x3400_F200,
                    image_address: 0x3200_0000,
                    code_address: Some(0x1200_0000),
                    uid_address: 0,
                    uid_bytes: 0,
                    identity_address: 0x3400_F780,
                    live_attach: None,
                },
            },
        ]
    })
}

pub fn find_by_id(id: &str) -> Option<&'static PlatformDebugInfo> {
    builtin_platforms()
        .iter()
        .find(|p| p.id.eq_ignore_ascii_case(id))
        .or_else(|| find_for_mcu(id))
}

pub fn find_for_mcu(mcu: &str) -> Option<&'static PlatformDebugInfo> {
    let upper = mcu.trim().to_ascii_uppercase();
    if upper.is_empty() {
        return None;
    }
    builtin_platforms().iter().find(|p| {
        p.id.eq_ignore_ascii_case(&upper)
            || p.debug.device.eq_ignore_ascii_case(&upper)
            || p.mcus.iter().any(|m| {
                upper.starts_with(&m.to_ascii_uppercase()) || m.eq_ignore_ascii_case(&upper)
            })
    })
}

#[derive(Clone, Copy, Debug)]
pub struct Target(Option<&'static PlatformDebugInfo>);

impl Default for Target {
    fn default() -> Self {
        Self(find_by_id("stm32h7"))
    }
}

impl PartialEq for Target {
    fn eq(&self, other: &Self) -> bool {
        match (self.0, other.0) {
            (Some(a), Some(b)) => a.id == b.id,
            (None, None) => true,
            _ => false,
        }
    }
}

impl Eq for Target {}

impl Target {
    pub fn all() -> Vec<Self> {
        builtin_platforms()
            .iter()
            .map(|info| Self(Some(info)))
            .collect()
    }

    pub fn for_mcu(mcu: &str) -> Self {
        if mcu.trim().is_empty() {
            Self(None)
        } else {
            Self(find_for_mcu(mcu).or_else(|| find_by_id(mcu)))
        }
    }

    pub fn definition(self) -> Option<&'static PlatformDebugInfo> {
        self.0
    }

    fn resolved(self) -> &'static PlatformDebugInfo {
        self.0.unwrap_or(&builtin_platforms()[0])
    }

    pub fn device(self) -> &'static str {
        self.resolved().debug.device.as_str()
    }

    pub fn interface(self) -> &'static str {
        self.resolved().debug.interface.name()
    }

    pub fn debug_interface(self) -> DebugInterface {
        self.resolved().debug.interface
    }

    pub fn mailbox(self) -> u32 {
        self.resolved().debug.mailbox
    }

    pub fn parameters(self) -> u32 {
        self.resolved().debug.parameters
    }

    pub fn image_address(self) -> u32 {
        self.resolved().debug.image_address
    }

    pub fn live_attach(self) -> Option<LiveAttach> {
        self.resolved().debug.live_attach.clone()
    }
}
