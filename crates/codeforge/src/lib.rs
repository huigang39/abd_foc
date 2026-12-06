#[allow(dead_code)]
pub mod assembly_reports;
#[allow(dead_code)]
pub mod build_review;
#[allow(dead_code)]
pub mod cli;
#[allow(dead_code)]
pub mod codeforge;
#[allow(dead_code)]
pub mod compiler;
#[allow(dead_code)]
pub mod compiler_foc;
mod compiler_generic;
mod compiler_hpm;
#[allow(dead_code)]
pub mod driver_integration;
#[allow(dead_code)]
pub mod driver_registration;
mod firmware_image;
#[allow(dead_code)]
pub mod generator;
pub mod layer_packages;
#[allow(dead_code)]
pub mod model;
#[allow(dead_code)]
pub mod model_validation;
#[allow(dead_code)]
pub mod module_compiler;
#[allow(dead_code)]
pub mod process;
#[allow(dead_code)]
pub mod runtime_configuration;
#[allow(dead_code)]
pub mod toolchains;

pub mod bootloader;
mod bundle;
mod diagnostics;
mod flash_usage;
mod pipeline;
mod project;
pub mod simulation;

pub use bundle::{BundleFile, configuration_bundle};
pub use diagnostics::friendly_error;
pub use flash_usage::{FlashRegionUsage, FlashUsage, flash_usage};
pub use pipeline::{
    build, build_with_progress, generate, generate_with_progress, inspect, sync_toolchain,
};
pub use project::{build_view, project_document};
pub use rtcore::paths::workspace_root;





