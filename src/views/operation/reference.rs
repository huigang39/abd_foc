use crate::views::form;
use crate::{app::Workbench, theme::*};
use eframe::egui::{self, Color32, RichText, vec2};
use rtcore::*;
use serde_json::json;

impl Workbench {
    pub(super) fn operation_reference(&mut self, ui: &mut egui::Ui) {
        ui.push_id("operation-control", |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            form::begin_form(ui);
            ui.add_enabled_ui(!self.connected(), |ui| {
                let mut values = json!({"mode":if self.project.control.mode == ControlMode::Speed {"speed"} else {"current"}});
                form::fields(ui, "operation-mode", &json!([form::select_field(
                    "mode", rtcore::tr!("operation.cia402_mode"), form::options(&[
                        ("speed", rtcore::tr!("operation.csv_mode")),
                        ("current", rtcore::tr!("operation.cst_mode"))
                    ])
                )]), &mut values);
                self.project.control.mode = if values["mode"] == "speed" { ControlMode::Speed } else { ControlMode::Current };
            });
            ui.add_space(2.0);
            let disable_color = error(ui.ctx());
            ui.columns(3, |cols| {
                if cols[0]
                    .add_enabled(
                        self.snapshot.state == DeviceState::Ready,
                        egui::Button::new(
                            RichText::new(rtcore::tr!("operation.enable")).color(Color32::WHITE),
                        )
                        .fill(SELECTED)
                        .min_size(vec2(cols[0].available_width(), CONTROL_HEIGHT)),
                    )
                    .clicked()
                {
                    self.command(AppCommand::Enable);
                }
                if cols[1]
                    .add_enabled(
                        self.connected(),
                        egui::Button::new(
                            RichText::new(rtcore::tr!("operation.disable")).color(disable_color),
                        )
                        .min_size(vec2(cols[1].available_width(), CONTROL_HEIGHT)),
                    )
                    .clicked()
                {
                    self.command(AppCommand::Disable);
                }
                if cols[2]
                    .add_enabled(
                        self.snapshot.state == DeviceState::Fault,
                        egui::Button::new(rtcore::tr!("operation.reset_fault"))
                            .min_size(vec2(cols[2].available_width(), CONTROL_HEIGHT)),
                    )
                    .clicked()
                {
                    self.command(AppCommand::ResetFault);
                }
            });
            ui.add_space(2.0);
            ui.separator();
            ui.add_space(2.0);
            ui.label(
                RichText::new(rtcore::tr!("operation.command"))
                    .font(crate::theme::heading_font(14.0))
                    .strong(),
            );
            let speed = self.project.control.mode == ControlMode::Speed;
            let limit = if speed {
                self.project.motor.max_speed_rpm
            } else {
                self.project.control.iq_limit_a
            }
            .max(0.0);
            if self.target.abs() > limit {
                self.target = 0.0;
            }
            let mut values = json!({"target":self.target});
            form::fields(ui, "operation-target", &json!([form::number_field(
                "target",
                if speed { rtcore::tr!("operation.target_speed") } else { rtcore::tr!("operation.target_current_q") },
                if speed { "rpm" } else { "A" }
            )]), &mut values);
            if let Some(target) = values["target"].as_f64() {
                self.target = target;
            }
            if ui
                .add_enabled(
                    matches!(
                        self.snapshot.state,
                        DeviceState::Ready | DeviceState::Enabled
                    ),
                    egui::Button::new(rtcore::tr!("operation.send_command")),
                )
                .clicked()
            {
                self.command(AppCommand::SetTarget(self.target));
            }
        });
    }
}
