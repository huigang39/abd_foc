use crate::gui;
use crate::{app::Workbench, theme::*, widgets as w};



impl Workbench {
    pub(crate) fn selected_toolchain_ready(&self) -> bool {
        let selected = self
            .configuration
            .project
            .configuration
            .as_ref()
            .and_then(|c| c.0["build"]["toolchainId"].as_str())
            .unwrap_or("");
        self.build.toolchains.iter().any(|tool| {
            rtcode::toolchains::matches_id(tool, selected)
                && rtcode::toolchains::firmware_ready(tool)
                && rtcode::toolchains::matches_target(
                    tool,
                    self.configuration.project.document(),
                )
        })
    }

    pub(super) fn compiler_setup(&mut self, ui: &mut gui::Ui, ctx: &gui::Context) {
        let idle = !self.busy();
        let connected = self.connected();
        w::field(ui, "编译器", |ui| {
            ui.horizontal(|ui| {
                self.configuration.project.ensure_configuration();
                let target_document = self.configuration.project.document().clone();
                let missing_label = format!(
                    "{}(本机未匹配)",
                    rtcode::toolchains::selection_label(&target_document)
                );
                let build =
                    &mut self.configuration.project.configuration.as_mut().unwrap().0["build"];
                let selected = build["toolchainId"].as_str().unwrap_or("").to_owned();
                let current = self
                    .build
                    .toolchains
                    .iter()
                    .find(|tool| rtcode::toolchains::matches_id(tool, &selected));
                let text = current
                    .map(|tool| tool["label"].as_str().unwrap_or(""))
                    .unwrap_or(if self.build.toolchains_scanning {
                        "正在扫描本机编译器..."
                    } else if selected.is_empty() {
                        "选择本机编译器"
                    } else {
                        &missing_label
                    });
                let select_w = w::control_text_width(text).max(w::FORM_SELECT_WIDTH);
                let max_w = (ui.available_width() - 116.0).max(160.0);
                let combo_w = select_w.min(max_w);
                ui.container(
                    crate::toolkit::Style::column().w(combo_w),
                    !idle || connected || self.build.toolchains.is_empty(),
                    |ui| {
                        let response = gui::ComboBox::from_id_salt("local-toolchain")
                            .width(combo_w)
                            .selected_text(text)
                            .show_ui(ui, |ui| {
                                for tool in &self.build.toolchains {
                                    let ready = rtcode::toolchains::firmware_ready(tool)
                                        && rtcode::toolchains::matches_target(
                                            tool,
                                            &target_document,
                                        );
                                    let response = ui
                                        .native
                                        .menu_item(tool["label"].as_str().unwrap_or(""))
                                        .option()
                                        .selected(rtcode::toolchains::matches_id(
                                            tool, &selected,
                                        ))
                                        .disabled(!ready)
                                        .response();
                                    let path = tool["executable"].as_str().unwrap_or("");
                                    if response.clicked() {
                                        for field in ["compiler", "version"] {
                                            build[field] = tool[field].clone();
                                        }
                                        build["toolchainId"] = tool["id"].clone();
                                        if tool["ltoSupported"] != true {
                                            build["lto"] = false.into();
                                        }
                                    }
                                    let reason =
                                        rtcode::toolchains::firmware_unavailable_reason(tool);
                                    let help = if ready {
                                        path.to_owned()
                                    } else {
                                        let reason = if reason.is_empty() {
                                            "不适用于当前驱动板的 MCU"
                                        } else {
                                            reason
                                        };
                                        format!("{reason}\n{path}")
                                    };
                                    ui.native.tooltip(&response, help);
                                }
                            })
                            .response;
                        crate::views::form::mark_changed(
                            ui,
                            &response,
                            &build["toolchainId"],
                            &crate::views::form::saved(ui)["configuration"]["build"]["toolchainId"],
                        );
                    },
                );
                ui.add_enabled_ui(idle && !self.build.toolchains_scanning, |ui| {
                    let scan_label = if self.build.toolchains_scanning {
                        "扫描中..."
                    } else {
                        "重新扫描"
                    };
                    if w::action(
                        ui,
                        crate::toolkit::IconName::Refresh,
                        scan_label,
                        w::Tone::Secondary,
                    )
                    .clicked()
                    {
                        self.check_build_environment(ctx, true);
                    }
                });
            });
        });
        let selected =
            self.configuration.project.configuration.as_ref().unwrap().0["build"]["toolchainId"]
                .as_str()
                .unwrap_or("");
        if self.build.toolchains_scanning {
        } else if let Some(tool) = self
            .build
            .toolchains
            .iter()
            .find(|tool| rtcode::toolchains::matches_id(tool, selected))
        {
            let reason = rtcode::toolchains::firmware_unavailable_reason(tool);
            if !reason.is_empty() {
                w::note(ui, reason, warn(ctx));
            }
        } else if !selected.is_empty() {
            w::note(
                ui,
                &format!(
                    "工程保存的 {} 安装未匹配到本机列表. 请重新选择并保存工程; 安装或移动编译器后可点击\"重新扫描\"",
                    rtcode::toolchains::selection_label(self.configuration.project.document())
                ),
                warn(ctx),
            );
        } else if self.build.toolchains.is_empty() {
            ui.label("未找到可用的交叉编译器");
        }
    }
}
