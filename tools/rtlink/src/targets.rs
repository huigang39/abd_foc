use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DebugInterface {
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
}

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
}

#[derive(Clone, Debug)]
pub struct PlatformDebugInfo {
    pub id: String,
    pub name: String,
    pub backend: String,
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
                backend: "stm32h7".into(),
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
                },
            },
            PlatformDebugInfo {
                id: "hpm5e".into(),
                name: "HPM5E".into(),
                backend: "hpm5e".into(),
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
                },
            },
            PlatformDebugInfo {
                id: "psc3".into(),
                name: "PSC3".into(),
                backend: "gcc".into(),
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
            || p.mcus
                .iter()
                .any(|m| upper.starts_with(&m.to_ascii_uppercase()) || m.eq_ignore_ascii_case(&upper))
    })
}
