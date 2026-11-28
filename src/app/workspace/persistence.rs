use super::Pane;
use egui_dock::{DockState, Surface};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

pub(super) fn serialize<S: Serializer>(
    dock: &DockState<Pane>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let mut saved = dock.clone();
    for surface in saved.iter_surfaces_mut() {
        if let Surface::Window(_, state) = surface {
            state.prepare_restore();
        }
    }
    for (_, node) in saved.iter_all_nodes_mut() {
        node.set_rect(eframe::egui::Rect::ZERO);
        if let Some(leaf) = node.get_leaf_mut() {
            leaf.viewport = eframe::egui::Rect::ZERO;
        }
    }
    saved.serialize(serializer)
}

pub(super) fn deserialize<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<DockState<Pane>, D::Error> {
    DockState::deserialize(deserializer)
}
