use crate::{app::Workbench, theme::*};
use eframe::egui::{self, RichText};
use rtcore::*;

impl Workbench {
    pub(super) fn operation_logs(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical()
            .id_salt("operation-event-log")
            .stick_to_bottom(true)
            .show(ui, |ui| {
                if self.snapshot.logs.is_empty() {
                    ui.label(
                        RichText::new(rtcore::tr!("operation.no_device_records"))
                            .color(muted(ui.ctx())),
                    );
                }
                for entry in &self.snapshot.logs {
                    let color = match entry.level {
                        EventLevel::Error => error(ui.ctx()),
                        EventLevel::Warning => warn(ui.ctx()),
                        EventLevel::Success => accent(ui.ctx()),
                        EventLevel::Info => muted(ui.ctx()),
                    };
                    ui.horizontal_top(|ui| {
                        ui.label(
                            RichText::new(format!("{:04}", entry.sequence))
                                .monospace()
                                .color(muted(ui.ctx())),
                        );
                        ui.label(RichText::new(&entry.message).color(color));
                    });
                }
            });
    }
}
