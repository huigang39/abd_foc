use crate::{app::Workbench, theme::*, widgets as w};
use eframe::egui::{self, RichText};

impl Workbench {
    pub(crate) fn selected_toolchain_ready(&self) -> bool {
        let selected = self
            .project
            .configuration
            .as_ref()
            .and_then(|c| c.0["build"]["toolchainId"].as_str())
            .unwrap_or("");
        self.toolchains.iter().any(|tool| {
            codeforge::toolchains::matches_id(tool, selected)
                && codeforge::toolchains::firmware_ready(tool)
                && codeforge::toolchains::matches_target(tool, self.project.document())
        })
    }

    pub(super) fn compiler_setup(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let idle = !self.busy();
        let connected = self.connected();
        ui.horizontal_wrapped(|ui| {
            ui.label("编译器");
            self.project.ensure_configuration();
            let target_document = self.project.document().clone();
            let build = &mut self.project.configuration.as_mut().unwrap().0["build"];
            let selected = build["toolchainId"].as_str().unwrap_or("").to_owned();
            let current = self
                .toolchains
                .iter()
                .find(|tool| codeforge::toolchains::matches_id(tool, &selected));
            let text = current
                .map(|tool| tool["label"].as_str().unwrap_or(""))
                .unwrap_or(if self.toolchains_scanning {
                    "正在扫描…"
                } else if selected.is_empty() {
                    "选择本机编译器"
                } else {
                    "所选编译器未找到"
                });
            ui.add_enabled_ui(idle && !connected && !self.toolchains.is_empty(), |ui| {
                egui::ComboBox::from_id_salt("local-toolchain")
                    .width((ui.available_width() - 110.0).clamp(120.0, 340.0))
                    .selected_text(text)
                    .show_ui(ui, |ui| {
                        for tool in &self.toolchains {
                            let ready = codeforge::toolchains::firmware_ready(tool)
                                && codeforge::toolchains::matches_target(tool, &target_document);
                            let label = format!(
                                "{} · {}",
                                tool["label"].as_str().unwrap_or(""),
                                tool["location"].as_str().unwrap_or("")
                            );
                            let response = ui.add_enabled(
                                ready,
                                egui::Button::selectable(
                                    codeforge::toolchains::matches_id(tool, &selected),
                                    label,
                                ),
                            );
                            let path = tool["executable"].as_str().unwrap_or("");
                            if response.clicked() {
                                for field in ["compiler", "version"] {
                                    build[field] = tool[field].clone();
                                }
                                build["toolchainId"] = tool["id"].clone();
                                if tool["ltoSupported"] != true {
                                    build["lto"] = false.into();
                                }
                                ui.close();
                            }
                            response.on_hover_text(path).on_disabled_hover_text(format!(
                                "{}\n{path}",
                                codeforge::toolchains::firmware_unavailable_reason(tool)
                            ));
                        }
                    });
            });
            ui.add_enabled_ui(idle, |ui| {
                if w::secondary(ui, "重新扫描").clicked() {
                    self.check_build_environment(ctx);
                }
            });
        });
        ui.add_space(SPACE_SM);
        let selected = self.project.configuration.as_ref().unwrap().0["build"]["toolchainId"]
            .as_str()
            .unwrap_or("");
        if self.toolchains_scanning {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("正在查找本机编译器…");
            });
        } else if let Some(tool) = self
            .toolchains
            .iter()
            .find(|tool| codeforge::toolchains::matches_id(tool, selected))
        {
            ui.add(
                egui::Label::new(
                    RichText::new(tool["executable"].as_str().unwrap_or(""))
                        .size(SMALL_SIZE)
                        .color(muted(ctx)),
                )
                .wrap()
                .selectable(true),
            );
            let reason = codeforge::toolchains::firmware_unavailable_reason(tool);
            if !reason.is_empty() {
                w::note(ui, reason, warn(ctx));
            }
        } else if !selected.is_empty() {
            w::note(ui, "所选安装已不可用，请从扫描结果中重新选择。", warn(ctx));
        } else if self.toolchains.is_empty() {
            ui.label("未找到可用的交叉编译器。");
        } else {
            ui.label(
                RichText::new("选择本机安装的具体版本后编译。")
                    .size(SMALL_SIZE)
                    .color(muted(ctx)),
            );
        }
    }
}
