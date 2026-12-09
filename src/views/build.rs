use crate::views::form;
mod bootloader;
mod flash;
mod history;
mod layers;
mod toolchains;
mod usage;

use crate::gui;
use crate::{app::Workbench, theme::*, widgets as w};
use abd_core::{
    configuration::{catalog, items},
    *,
};
use serde_json::json;

impl Workbench {
    pub fn build_view(&mut self, ui: &mut gui::Ui, ctx: &gui::Context) {
        super::form::begin_form(ui);
        let current_mcu = self.configuration.project.document()["target"]["mcu"]
            .as_str()
            .unwrap_or("")
            .trim()
            .to_owned();
        if self.build.environment_checked_mcu.as_deref() != Some(current_mcu.as_str())
            && !self.busy()
        {
            self.check_build_environment(ctx, false);
        }
        let idle = !self.busy();
        let mut rescan = false;
        w::card_with_actions(
            ui,
            "检查环境",
            "",
            |ui| {
                ui.add_enabled_ui(idle, |ui| {
                    if w::action(ui, crate::toolkit::IconName::Refresh, "重新检查", w::Tone::Ghost).clicked()
                    {
                        rescan = true;
                    }
                });
            },
            |ui| {
                if let Some(checks) = &self.build.environment_checks {
                    let theme = ui.native.theme();
                    let width = ui.available_width();
                    let columns = if width >= 840.0 {
                        5
                    } else if width >= 560.0 {
                        3
                    } else {
                        2
                    };
                    ui.native
                        .grid_cols(columns)
                        .w_fill()
                        .gap(8)
                        .children(|native| {
                            for (name, ready, detail) in checks {
                                native
                                    .row()
                                    .w_fill()
                                    .gap(8)
                                    .p(10)
                                    .items_center()
                                    .bg(theme.muted)
                                    .rounded(6)
                                    .children(|native| {
                                        native
                                            .text(name)
                                            .w_fill()
                                            .truncate()
                                            .text_size(13)
                                            .tooltip(detail);
                                        native
                                            .text(if *ready { "就绪" } else { "缺少" })
                                            .text_size(12)
                                            .text_color(gui::color(if *ready {
                                                success(ctx)
                                            } else {
                                                warn(ctx)
                                            }));
                                    });
                            }
                        });
                    for (name, ready, detail) in checks {
                        if !ready && !detail.is_empty() {
                            ui.native
                                .text(format!("{name}：{detail}"))
                                .w_fill()
                                .text_size(12)
                                .text_color(gui::color(warn(ctx)));
                        }
                    }
                }
            },
        );
        if rescan {
            self.check_build_environment(ctx, true);
        }
        ui.add_space(12.0);
        self.bootloader_setup(ui);
        ui.add_space(12.0);
        let errors = self.error_count();
        let bootloader_blocker = self
            .configuration
            .project
            .configuration
            .as_ref()
            .and_then(|configuration| abd_core::bootloader::build_blocker(&configuration.0));
        let hex = self.build.firmware_hex.clone();
        w::card(ui, "编译固件", "编译时自动生成源码。", |ui| {
            self.compiler_setup(ui, ctx);
            ui.add_enabled_ui(idle && !self.connected(), |ui| {
                self.configuration.project.ensure_configuration();
                let configuration = self.configuration.project.configuration.as_mut().unwrap();
                let definitions = json!([
                    super::form::select_field(
                        "optimization",
                        abd_core::tr!("build.optimization"),
                        json!(
                            items(&catalog()["optimization"])
                                .iter()
                                .map(|level| json!({"value":level,"label":level}))
                                .collect::<Vec<_>>()
                        )
                    ),
                    super::form::bool_field("lto", abd_core::tr!("build.link_optimization")),
                    super::form::bool_field(
                        "encryptFirmware",
                        abd_core::tr!("configuration.encrypt_firmware")
                    )
                ]);
                super::form::fields(
                    ui,
                    "compiler-options",
                    &definitions,
                    &mut configuration.0["build"],
                    &form::saved(ui)["configuration"]["build"],
                );
            });
            self.layer_packages(ui, ctx);
            ui.add_space(SPACE_SM);
            ui.separator();
            ui.add_space(SPACE_SM);
            if errors > 0 {
                w::pill(ui, &format!("{errors} 项待修正"), error(ctx));
            }
            if let Some(reason) = bootloader_blocker {
                ui.colored_label(warn(ctx), reason);
            }
            ui.add_space(10.0);
            w::toolbar(ui, 640.0, |ui, region| match region {
                w::ToolbarRegion::Controls => {
                    ui.add_enabled_ui(idle && errors == 0, |ui| {
                        if w::action(ui, crate::toolkit::IconName::Code, "仅生成源码", w::Tone::Secondary)
                            .clicked()
                        {
                            self.start_firmware_build(ctx, true);
                        }
                        if w::action(
                            ui,
                            crate::toolkit::IconName::Download,
                            "导出配置备份",
                            w::Tone::Secondary,
                        )
                        .clicked()
                        {
                            self.export_bundle(ctx);
                        }
                    });
                    if w::secondary(ui, "重新检查").clicked() {
                        self.configuration.issues = validate(&self.configuration.project);
                    }
                }
                w::ToolbarRegion::Actions => {}
            });
            ui.add_space(10.0);
            if let Some(usage) = &self.build.firmware_usage {
                usage::show(ui, usage);
                ui.add_space(SPACE_MD);
            }
            let directory = self.build_directory();
            crate::widgets::Disclosure::new("文件位置").show(ui, |ui| {
                ui.label(directory.display().to_string());
                let guide = [
                    directory.join("firmware/CODE_STRUCTURE.md"),
                    directory.join("CODE_STRUCTURE.md"),
                ]
                .into_iter()
                .find(|candidate| candidate.is_file());
                if let Some(guide) = guide {
                    ui.label(format!("代码结构说明：{}", guide.display()));
                }
                if let Some(hex) = &hex {
                    ui.label(format!("固件：{}", hex.display()));
                }
                ui.label(format!(
                    "生效配置：{}",
                    directory
                        .join("build/reports/firmware-policy.json")
                        .display()
                ));
                if w::small(ui, "复制目录", crate::widgets::Tone::Secondary).clicked() {
                    ctx.copy_text(directory.display().to_string());
                }
            });
        });
        ui.add_space(12.0);
        self.flash_setup(ui, ctx);
        ui.footer(|ui| {
            ui.horizontal_actions(|ui| {
                let ready = !self.busy()
                    && self.error_count() == 0
                    && self.selected_toolchain_ready()
                    && self
                        .configuration
                        .project
                        .configuration
                        .as_ref()
                        .and_then(|c| abd_core::bootloader::build_blocker(&c.0))
                        .is_none();
                if ui
                    .add_enabled_ui(ready, |ui| {
                        w::action(
                            ui,
                            crate::toolkit::IconName::Wrench,
                            "编译固件",
                            w::Tone::Primary,
                        )
                    })
                    .inner
                    .clicked()
                {
                    self.start_firmware_build(ctx, false);
                }
                self.flash_action(ui, ctx);
            });
        });
    }
}
