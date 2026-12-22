mod image;
mod layout;
pub use image::{DataSchema, FirmwareImage, HEADER_BYTES, Manifest, Package, inspect, pack};
pub use layout::{
    BootConfiguration, BootCore, BootEntry, BootPlatform, BootRegion, BootSettings, Placement,
    resolve, settings,
};

pub fn build_blocker(project: &serde_json::Value) -> Option<&'static str> {
    if project["build"]["bootloader"]["enabled"] != true {
        return None;
    }
    match crate::platforms::for_project(project).map(|p| p.backend) {
        Some(crate::platforms::Backend::Stm32h7) => None,
        _ => Some(
            "当前平台尚未内置生成式 Bootloader 运行时, 请切换为\"禁用 (直接启动)\"或\"外部保留\"",
        ),
    }
}
