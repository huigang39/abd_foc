#![allow(dead_code)]
mod atomic;
pub mod calibration;
pub mod diagnostics;
pub mod firmware;
mod preferences;
mod project;
mod project_session;
pub mod recording;
pub mod scope_history;
pub use atomic::write_atomic;
pub use preferences::{
    EthercatPreferences, load_display_units, load_ethercat_preferences, load_ethercat_update,
    load_fft_points, load_sample_rate_hz, load_ui_locale, load_workspace_layout,
    save_display_units, save_ethercat_preferences, save_ethercat_update, save_fft_points,
    save_sample_rate_hz, save_ui_locale, save_workspace_layout,
};
pub use preferences::{load_command_waveforms, save_command_waveforms};
pub use preferences::{load_scope_panel_names, save_scope_panel_names};
pub use preferences::{load_high_speed_sampling, save_high_speed_sampling};
pub use preferences::{load_scope_styles, save_scope_style};
pub use preferences::{load_position_single_turn, save_position_single_turn};
pub use project::{load_project, save_project};
pub use project_session::{
    clear_recent_projects, load_recent_projects, record_recent_project, remember_last_project,
    restore_last_project,
};



mod scope_variables;
