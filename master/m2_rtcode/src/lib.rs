#![recursion_limit = "256"]
pub mod cli;
pub mod commands;
pub mod engine;
pub mod tui;
pub use cli::format as cli_format;
pub use rt_shared::terminal_ui;
pub mod compiler;
pub mod config;
pub mod control;
pub use project::errors as core_diagnostics;
pub mod deployment;
pub mod generator;
mod neo_pins;
pub mod packaging;
pub mod profiles;
pub mod project;
pub(crate) use profiles::sdo;
pub use profiles::{link as rtlink_profile, scope as rtscope_profile};
pub use project::schema as project_schema;
pub mod service;
pub mod validation;

pub mod bootloader {
    pub use crate::deployment::bootloader::*;
    pub use crate::packaging::bootloader::{generate, package};
}

pub use compiler::{
    drivers::{driver_integration, driver_registration},
    foc as compiler_foc, process, toolchains,
};
pub(crate) use compiler::{generic as compiler_generic, hpm as compiler_hpm, incremental};
pub use config::model::*;
pub use config::validation::*;
pub use config::{
    actuator, configuration, configuration_validation, core_policy, core_policy as cache_policy,
    i18n, model as config_model, paths, platforms, units, validation as config_validation,
};
pub use control::{
    control_loops, control_modes, control_timing, module_layout, schedule, sensorless, temperature,
    temperature_filters, torque_sensor, velocity_feedback,
};
pub use deployment::{communication, execution, fault_timing, firmware_policy};
pub use packaging::{assembly_reports, build_review, flash_usage, layer_packages, seal};
pub(crate) use packaging::{bundle, firmware_image};
pub use project::{model, pipeline, runtime_configuration, workspace as project_io};
pub use validation as model_validation;

pub use bundle::{BundleFile, configuration_bundle};
pub use core_diagnostics::friendly_error;
pub use flash_usage::{FlashRegionUsage, FlashUsage, flash_usage};
pub use paths::workspace_root;
pub use pipeline::{
    build, build_with_progress, generate, generate_with_progress, inspect, select_toolchain,
    sync_toolchain,
};
pub use project_io::{build_view, project_document};
pub use runtime_configuration::reload_schemas;

pub use rt_shared::{terminal, tr_format};
