mod image;
mod layout;
pub use image::{DataSchema, FirmwareImage, HEADER_BYTES, Manifest, Package, inspect, pack};
pub use layout::{
    BootConfiguration, BootCore, BootEntry, BootPlatform, BootRegion, BootSettings, Placement,
    resolve, settings,
};

pub fn build_blocker(project: &serde_json::Value) -> Option<&'static str> {
    (project["build"]["bootloader"]["enabled"] == true).then_some(
        "新版 Bootloader 的启动流程、EtherCAT OTA 和应用确认尚未接通，暂不能编译或烧录。",
    )
}
