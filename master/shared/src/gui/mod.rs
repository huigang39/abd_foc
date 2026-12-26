mod profile;
mod transport;
mod widgets;

pub use profile::{ControlField, GuiChannelSpec, extract_profile_controls_and_units};
pub use transport::find_rtstudio_executable;
pub use widgets::{normalize_controls_json, parse_widget_spec};
