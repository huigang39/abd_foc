mod atomic;
pub mod calibration;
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
pub use project::{load_project, save_project};
pub use project_session::{remember_last_project, restore_last_project};
pub use recording::*;

#[cfg(test)]
mod tests;

mod scope_variables;
