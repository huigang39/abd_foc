use crate::{app::Workbench, theme::*};
use eframe::egui::{self, RichText};
use rtcore::*;

impl Workbench {
    pub(super) fn log_panel(&mut self, ui: &mut egui::Ui) {
        let mut logs: Vec<_> = self.snapshot.logs.iter().map(|e| ("控制", e)).collect();
        if self.transport == rtlink::TransportKind::Ethercat {
            logs.extend(self.ethercat.logs.iter().map(|e| ("链路", e)));
        }
        egui::ScrollArea::vertical()
            .id_salt("operation-event-log")
            .stick_to_bottom(true)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if logs.is_empty() {
                    ui.label(
                        RichText::new(rtcore::tr!("operation.no_device_records"))
                            .color(muted(ui.ctx())),
                    );
                }
                for (source, entry) in logs {
                    let color = match entry.level {
                        EventLevel::Error => error(ui.ctx()),
                        EventLevel::Warning => warn(ui.ctx()),
                        EventLevel::Success => success(ui.ctx()),
                        EventLevel::Info => ink(ui.ctx()),
                    };
                    ui.horizontal_top(|ui| {
                        ui.label(
                            RichText::new(format!("{source} {:04}", entry.sequence))
                                .monospace()
                                .size(SMALL_SIZE)
                                .color(muted(ui.ctx())),
                        );
                        let (summary, detail) = rtcore::diagnostics::split(&entry.message);
                        ui.vertical(|ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(summary).size(BODY_SIZE).color(color),
                                )
                                .wrap(),
                            );
                            if let Some(detail) = detail {
                                crate::widgets::Disclosure::new("技术详情")
                                    .id_salt((self.transport, source, entry.sequence))
                                    .show(ui, |ui| {
                                        ui.add(egui::Label::new(detail).wrap().selectable(true));
                                    });
                            }
                        });
                    });
                }
            });
    }
}
