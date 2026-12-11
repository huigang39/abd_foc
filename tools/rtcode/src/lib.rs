#![allow(dead_code)]
pub mod cli;
pub mod compiler;
pub mod generator;
pub mod packaging;
pub mod project;
pub mod simulation;
pub mod validation;

pub use compiler::{
    drivers::{driver_integration, driver_registration},
    foc as compiler_foc, module as module_compiler, process, toolchains,
};
pub(crate) use compiler::{generic as compiler_generic, hpm as compiler_hpm, incremental};
pub use packaging::{
    assembly_reports, bootloader, build_review, flash_usage, layer_packages, seal,
};
pub(crate) use packaging::{bundle, firmware_image};
pub use project::{
    diagnostics, model, pipeline, project as project_io, runtime_configuration,
};
pub use validation as model_validation;

pub use abd_core::paths::workspace_root;
pub use bundle::{BundleFile, configuration_bundle};
pub use diagnostics::friendly_error;
pub use flash_usage::{FlashRegionUsage, FlashUsage, flash_usage};
pub use pipeline::{
    build, build_with_progress, generate, generate_with_progress, inspect, select_toolchain,
    sync_toolchain,
};
pub use project_io::{build_view, project_document};
