use crate::tool::profile::{DeviceProfile, ObjectEntry};
use rt_shared::gui::{ControlField, GuiChannelSpec};
pub use rt_shared::gui::{
    GuiStreamClient, GuiStreamConfig, GuiWriteCommand, ensure_gui_running,
    find_rtstudio_executable, normalize_controls_json, parse_widget_spec,
};
use serde_json::Value;
use std::collections::HashSet;

fn entry_to_control(entry: &ObjectEntry) -> Option<Value> {
    if !entry.writable {
        return None;
    }
    let field = ControlField {
        key: entry.key(),
        label: entry.display_name(),
        data_type: &entry.data_type,
        min: entry.min,
        max: entry.max,
        group: entry.group.as_deref(),
        unit: entry.unit.as_deref(),
    };
    Some(
        field.widget(
            entry
                .enum_labels
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str())),
        ),
    )
}

pub fn controls_from_profile(profile: &DeviceProfile) -> Vec<Value> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for entry in profile.pdo.rxpdo.iter().chain(profile.sdo.iter()) {
        let key = entry.key().to_owned();
        if seen.insert(key)
            && let Some(ctrl) = entry_to_control(entry)
        {
            out.push(ctrl);
        }
    }
    out
}

pub fn open_stream(
    cfg: &GuiStreamConfig,
    headers: &[String],
    profile: Option<&DeviceProfile>,
) -> Result<GuiStreamClient, String> {
    let channels = headers
        .iter()
        .map(|name| GuiChannelSpec {
            name: name.clone(),
            unit: profile
                .and_then(|p| p.find_any(name))
                .and_then(|entry| entry.unit.clone())
                .unwrap_or_default(),
        })
        .collect();
    GuiStreamClient::open(cfg, channels)
}
