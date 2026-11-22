use crate::{app::Workbench, theme::*};
use eframe::egui::{self, RichText};

impl Workbench {
    pub(super) fn operation_feedback(&self, ui: &mut egui::Ui) {
        let value = |number: f64, precision| {
            if self.connected() {
                format!("{number:.precision$}")
            } else {
                "—".into()
            }
        };
        for (label, reading, unit) in [
            (rtcore::tr!("telemetry.position"), "—".to_owned(), "rad"),
            (
                rtcore::tr!("telemetry.speed"),
                value(self.snapshot.telemetry.speed_rpm, 1),
                "rpm",
            ),
            (
                rtcore::tr!("operation.iq_current"),
                value(self.snapshot.telemetry.iq_a, 3),
                "A",
            ),
            (
                rtcore::tr!("field.bus_voltage"),
                value(self.snapshot.telemetry.bus_v, 1),
                "V",
            ),
        ] {
            secondary_reading(ui, label, &reading, unit);
        }
        ui.separator();
        for (label, unit) in [
            (rtcore::tr!("telemetry.electromagnetic_torque"), "N·m"),
            (rtcore::tr!("telemetry.load_torque"), "N·m"),
        ] {
            secondary_reading(ui, label, "—", unit);
        }
        ui.separator();
        for (label, unit) in [
            (rtcore::tr!("telemetry.inverter_temperature"), "°C"),
            (rtcore::tr!("telemetry.motor_temperature"), "°C"),
        ] {
            secondary_reading(ui, label, "—", unit);
        }
    }
}

fn secondary_reading(ui: &mut egui::Ui, label: &str, value: &str, unit: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(muted(ui.ctx())));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_sized(
                [40.0, CONTROL_HEIGHT],
                egui::Label::new(RichText::new(unit).monospace().color(muted(ui.ctx()))),
            );
            ui.label(RichText::new(value).monospace());
        });
    });
}
