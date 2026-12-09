mod diagnostics;
mod ethercat;
mod firmware;
mod firmware_history;
mod flashing;
mod frame;
mod frame_rate;
mod history;
mod jlink;
mod jobs;
mod layer_packages;
mod messages;
mod progress;
mod project;
mod runtime;
mod sampling;
pub(crate) mod sound;
pub(crate) mod scope;
mod shell;
pub(crate) mod simulation;
mod startup;
mod update;
pub(crate) mod waveform;
mod workspace;

pub use jobs::Outcome;
pub use progress::BuildProgress;
pub use project::Action;

use crate::gui;
use crate::{
    navigation::{ConfigPage, Mode, OperationTab},
    notifications::Notifications,
};
use jobs::Jobs;
use std::time::Instant;

pub struct Workbench {
    gui: crate::gui::Context,
    ticker: crate::gui::Ticker,

    pub(crate) simulation: simulation::Simulation,
    pub(crate) configuration: project::ProjectSession,
    pub(crate) build: firmware::BuildState,
    pub(crate) runtime: runtime::RuntimeSession,
    pub(crate) scope: scope::ScopeSession,
    simulation_notifications: Notifications,
    workspace: Option<workspace::Workspace>,
    pub(crate) mode: Mode,
    pub(crate) theme: gui::ThemePreference,
    pub(crate) page: ConfigPage,
    pub(crate) operation_tab: OperationTab,
    pub(crate) pending: Option<Action>,
    after_save: Option<Action>,
    close_confirmed: bool,
    remember_project_on_exit: bool,
    pub(crate) recent_projects: Vec<std::path::PathBuf>,
    pub(crate) notifications: Notifications,
    pub(crate) runtime_notifications: Notifications,
    pub(crate) jobs: Jobs,
    pub(crate) started: Instant,
    frame_rate: frame_rate::FrameRate,
    app_update: update::AppUpdate,
    smoke_seconds: Option<f64>,
    recording_error: Option<String>,
    diagnostics_sampled: Instant,
    recording: crate::store::diagnostics::Recorder,
}
