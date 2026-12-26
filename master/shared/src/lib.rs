#[cfg(feature = "cloud-protocol")]
pub mod cloud_sync;
pub mod contracts;
pub mod device_sn;
pub mod diagnostics;
pub mod drive_error;
pub mod f64_b64;
pub mod friction;
pub mod fs_util;
pub mod gravity;
pub mod gui;
pub mod model;
pub mod project;
pub mod sample_pyramid;
pub mod shm;
#[cfg(feature = "sound")]
pub mod sound;
pub mod spectrum_math;
pub mod sysid;
pub mod terminal;
#[cfg(feature = "tui")]
pub mod terminal_ui;
#[cfg(feature = "updates")]
pub mod updates;

pub(crate) fn json_number(value: &serde_json::Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str()?.trim().parse().ok())
        .filter(|v| v.is_finite())
}
