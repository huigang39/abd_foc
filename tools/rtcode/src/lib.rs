#![recursion_limit = "256"]
#![allow(dead_code)]
pub mod cli;
pub mod cli_format;
pub mod compiler;
pub mod config;
pub mod control;
pub mod core_diagnostics;
pub mod firmware;
pub mod generator;
pub mod packaging;
pub mod project;
pub mod project_v3;
pub mod rtlink_profile;
pub mod rtscope_profile;
pub mod serve;
pub mod tui;
pub mod validation;

pub mod bootloader {
    pub use crate::firmware::bootloader::*;
    pub use crate::packaging::bootloader::{generate, package};
}

pub use compiler::{
    drivers::{driver_integration, driver_registration},
    foc as compiler_foc, module as module_compiler, process, toolchains,
};
pub(crate) use compiler::{generic as compiler_generic, hpm as compiler_hpm, incremental};
pub use config::{
    actuator, cache_policy, configuration, configuration_validation, i18n, model as config_model,
    paths, platforms, units, validation as config_validation,
};
pub use config::model::*;
pub use config::validation::*;
pub use control::{
    control_loops, control_modes, control_timing, module_layout, schedule, sensorless,
    speed_feedback, temperature, temperature_filters, torque_sensor,
};
pub use firmware::{communication, deployment, execution, fault_timing, firmware_policy};
pub use packaging::{assembly_reports, build_review, flash_usage, layer_packages, seal};
pub(crate) use packaging::{bundle, firmware_image};
pub use project::{diagnostics, model, pipeline, project as project_io, runtime_configuration};
pub use validation as model_validation;

pub use bundle::{BundleFile, configuration_bundle};
pub use diagnostics::friendly_error;
pub use flash_usage::{FlashRegionUsage, FlashUsage, flash_usage};
pub use paths::workspace_root;
pub use pipeline::{
    build, build_with_progress, generate, generate_with_progress, inspect, select_toolchain,
    sync_toolchain,
};
pub use project_io::{build_view, project_document};
pub use runtime_configuration::reload_schemas;

pub mod terminal;
#[path = "terminal/tui.rs"]
pub mod terminal_ui;
