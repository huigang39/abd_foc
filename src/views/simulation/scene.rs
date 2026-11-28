use crate::{
    app::simulation::{Component, Simulation},
    theme::*,
};
use eframe::egui;

pub(super) fn draw(ui: &mut egui::Ui, sim: &mut Simulation) {
    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
    let cfg = sim.active_config.as_ref().unwrap_or(&sim.config);
    let node_width =
        ((ui.available_width() - 4.0 * 16.0 - 8.0 * ui.spacing().item_spacing.x) / 5.0).max(64.0);
    egui::ScrollArea::horizontal()
        .id_salt("simulation-chain")
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                for (n, component) in Component::ALL.into_iter().enumerate() {
                    if n > 0 {
                        ui.add_sized(
                            [16.0, 56.0],
                            egui::Label::new(egui::RichText::new("→").color(muted(ui.ctx()))),
                        );
                    }
                    let detail = match component {
                        Component::Controller => {
                            if cfg.firmware.is_some() {
                                "工程固件".into()
                            } else {
                                "等待构建".into()
                            }
                        }
                        Component::Inverter => format!(
                            "{:.1} V · {}",
                            cfg.inverter.bus_voltage,
                            if cfg.inverter.fidelity == rtsim::Fidelity::Average {
                                "平均"
                            } else {
                                "开关"
                            }
                        ),
                        Component::Motor => format!("{} 极对", cfg.motor.pole_pairs),
                        Component::Gear => format!("{:.1} : 1", cfg.gear.ratio),
                        Component::Load => format!("J = {:.4}", cfg.gear.load_inertia),
                    };
                    let label =
                        egui::RichText::new(format!("{}\n{detail}", component.label())).size(13.0);
                    if ui
                        .add_sized(
                            [node_width, 56.0],
                            egui::Button::new(label).selected(sim.selected == component),
                        )
                        .on_hover_text("查看参数")
                        .clicked()
                    {
                        sim.selected = component;
                    }
                }
            })
        });
}
