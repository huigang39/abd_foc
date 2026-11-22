use crate::{app::Workbench, theme::*, widgets as w};
use eframe::egui::{self, RichText};
use rtcore::*;
impl Workbench {
    pub fn build_view(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        super::form::begin_form(ui);
        let errors = self.error_count();
        w::card(
            ui,
            rtcore::tr!("build.preparation"),
            rtcore::tr!("build.configuration_revision_hint"),
            |ui| {
                egui::Grid::new("build-stages")
                    .num_columns(3)
                    .spacing([12.0, 8.0])
                    .min_row_height(36.0)
                    .show(ui, |ui| {
                        for (number, title, status, color) in [
                            (
                                "01",
                                rtcore::tr!("build.configuration_checks"),
                                if errors == 0 {
                                    rtcore::tr!("build.basic_checks_passed")
                                } else {
                                    rtcore::tr!("build.configuration_errors")
                                },
                                if errors == 0 {
                                    accent(ui.ctx())
                                } else {
                                    error(ui.ctx())
                                },
                            ),
                            (
                                "02",
                                rtcore::tr!("build.export_bundle_title"),
                                rtcore::tr!("build.available"),
                                accent(ui.ctx()),
                            ),
                            (
                                "03",
                                rtcore::tr!("build.board_codegen"),
                                rtcore::tr!("build.generator_unavailable"),
                                muted(ui.ctx()),
                            ),
                            (
                                "04",
                                rtcore::tr!("build.compile_and_verify"),
                                rtcore::tr!("build.not_run"),
                                muted(ui.ctx()),
                            ),
                            (
                                "05",
                                rtcore::tr!("build.connect_and_flash"),
                                rtcore::tr!("build.awaiting_firmware"),
                                muted(ui.ctx()),
                            ),
                        ] {
                            ui.label(RichText::new(number).monospace().color(muted(ui.ctx())));
                            ui.label(title);
                            w::tag(ui, status, color);
                            ui.end_row();
                        }
                    });
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    if ui.button(rtcore::tr!("build.recheck")).clicked() {
                        self.issues = validate(&self.project);
                        self.message(
                            rtcore::tr!("build.checks_completed", errors = self.error_count()),
                            self.error_count() > 0,
                        );
                    }
                    if ui
                        .add_enabled(
                            errors == 0 && !self.busy,
                            egui::Button::new(
                                RichText::new(rtcore::tr!("build.export_bundle"))
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(SELECTED),
                        )
                        .clicked()
                    {
                        self.export_bundle(ctx);
                    }
                    if ui
                        .button(RichText::new(rtcore::tr!("build.generate_firmware")).size(12.0))
                        .clicked()
                    {
                        self.start_firmware_build(ctx, true);
                    }
                    if ui
                        .button(RichText::new(rtcore::tr!("build.compile_firmware")).size(12.0))
                        .clicked()
                    {
                        self.start_firmware_build(ctx, false);
                    }
                });
            },
        );
        if errors > 0 {
            let issues = self.issues.clone();
            w::card(
                ui,
                rtcore::tr!("build.required_configuration"),
                rtcore::tr!("build.issue_navigation_hint"),
                |ui| {
                    for issue in issues.iter().filter(|i| i.severity == Severity::Error) {
                        if ui
                            .button(
                                RichText::new(format!(
                                    "{} · {}",
                                    issue.section.title(),
                                    issue.message
                                ))
                                .color(error(ui.ctx())),
                            )
                            .clicked()
                        {
                            self.goto_issue(issue);
                        }
                    }
                },
            );
        }
        w::card(
            ui,
            rtcore::tr!("build.toolchain_settings"),
            rtcore::tr!("build.toolchain_paths_hint"),
            |ui| {
                ui.add_enabled_ui(!self.connected() && !self.busy, |ui| {
                    self.project.ensure_configuration();
                    let configuration = self.project.configuration.as_mut().unwrap();
                    let definitions = serde_json::json!([
                        super::form::select_field(
                            "compiler",
                            rtcore::tr!("build.compiler"),
                            super::form::options(&[
                                ("unselected", rtcore::tr!("configuration.select")),
                                ("gcc", "GCC"),
                                ("armclang", "Arm Compiler")
                            ])
                        ),
                        super::form::select_field(
                            "optimization",
                            rtcore::tr!("build.optimization"),
                            serde_json::json!(
                                rtcore::configuration::items(
                                    &rtcore::configuration::catalog()["optimization"]
                                )
                                .iter()
                                .map(|level| serde_json::json!({"value":level,"label":level}))
                                .collect::<Vec<_>>()
                            )
                        ),
                        super::form::bool_field("lto", rtcore::tr!("build.link_optimization")),
                        super::form::bool_field(
                            "encryptFirmware",
                            rtcore::tr!("configuration.encrypt_firmware")
                        )
                    ]);
                    super::form::fields(
                        ui,
                        "compiler-options",
                        &definitions,
                        &mut configuration.0["build"],
                    );
                });
            },
        );
        w::card(
            ui,
            rtcore::tr!("build.export_preview"),
            rtcore::tr!("build.bundle_description"),
            |ui| {
                ui.horizontal(|ui| {
                    for (i, label) in [
                        rtcore::tr!("build.build_plan"),
                        rtcore::tr!("build.project_configuration"),
                        rtcore::tr!("build.pin_map"),
                    ]
                    .iter()
                    .enumerate()
                    {
                        ui.selectable_value(&mut self.selected_preview, i, *label);
                    }
                });
                ui.add_space(10.0);
                let contents = match codeforge::configuration_bundle(&self.project) {
                    Ok(files) => files[match self.selected_preview {
                        0 => 1,
                        1 => 0,
                        _ => 2,
                    }]
                    .contents
                    .clone(),
                    Err(_) => serde_json::to_string_pretty(&self.project).unwrap_or_default(),
                };
                egui::ScrollArea::both()
                    .max_height(245.0)
                    .id_salt("build-preview")
                    .show(ui, |ui| {
                        ui.label(RichText::new(contents).monospace().size(13.0));
                    });
            },
        );
    }
}
