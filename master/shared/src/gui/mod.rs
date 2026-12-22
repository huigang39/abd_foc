mod profile;
mod stream;
mod transport;
mod widgets;

pub use profile::{ControlField, extract_profile_controls_and_units};
pub use stream::{GuiChannelSpec, GuiStreamClient, GuiStreamConfig, GuiWriteCommand};
pub use transport::{
    bridge_discovery_file, bridge_post_json, discover_gui_port, ensure_gui_running,
    find_rtstudio_executable, post_json, probe_gui_health,
};
pub use widgets::{normalize_controls_json, parse_widget_spec};
