mod flash;
mod history;
mod toolchains;
mod usage;

use crate::{app::Workbench, theme::*, widgets as w};
use eframe::egui::{self, RichText};
use rtcore::{
    configuration::{catalog, items},
    *,
};
use serde_json::json;

impl Workbench {
    pub fn build_view(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        super::form::begin_form(ui);
        if !self.environment_scan_started && !self.busy() {
            self.check_build_environment(ctx);
        }
        let idle = !self.busy();
        w::card(ui, "检查环境", "", |ui| {
            ui.add_enabled_ui(idle, |ui| {
                if w::secondary(ui, "检查本机环境").clicked() {
                    self.check_build_environment(ctx);
                }
            });
            if let Some(checks) = &self.environment_checks {
                for (name, ready, detail) in checks {
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        w::dot(ui, if *ready { success(ctx) } else { warn(ctx) });
                        ui.label(RichText::new(name).strong()).on_hover_text(detail);
                        w::pill(
                            ui,
                            if *ready { "就绪" } else { "缺少" },
                            if *ready { success(ctx) } else { warn(ctx) },
                        );
                    });
                    if !ready {
                        ui.add(egui::Label::new(detail).wrap().selectable(true));
                    }
                }
            }
        });
        ui.add_space(12.0);
        if let Some(progress) = self.jobs.progress() {
            let title = progress.title;
            w::card(ui, title, "", |ui| {
                ui.label(&progress.label);
                ui.add(
                    egui::ProgressBar::new(progress.fraction().clamp(0.0, 1.0)).show_percentage(),
                );
                if let Some((done, total)) = progress.counter() {
                    ui.label(
                        RichText::new(format!("{} {done}/{total}", progress.active))
                            .monospace()
                            .size(12.0)
                            .color(muted(ctx)),
                    );
                }
            });
            ui.add_space(12.0);
        }
        let errors = self.error_count();
        let compiler_ready = self.selected_toolchain_ready();
        let hex = self.firmware_hex.clone();
        w::card(ui, "编译固件", "编译时自动生成源码。", |ui| {
            self.compiler_setup(ui, ctx);
            ui.add_space(SPACE_MD);
            ui.add_enabled_ui(idle && !self.connected(), |ui| {
                self.project.ensure_configuration();
                let configuration = self.project.configuration.as_mut().unwrap();
                let definitions = json!([
                    super::form::select_field(
                        "optimization",
                        rtcore::tr!("build.optimization"),
                        json!(
                            items(&catalog()["optimization"])
                                .iter()
                                .map(|level| json!({"value":level,"label":level}))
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
            ui.add_space(SPACE_SM);
            ui.separator();
            ui.add_space(SPACE_SM);
            if errors > 0 {
                w::pill(ui, &format!("{errors} 项待修正"), error(ctx));
            } else if hex.is_some() {
                w::pill(ui, "已编译", success(ctx));
            } else {
                w::pill(ui, if idle { "可以编译" } else { "处理中" }, accent(ctx));
            }
            ui.add_space(10.0);
            w::toolbar(ui, 640.0, |ui, region| match region {
                w::ToolbarRegion::Controls => {
                    ui.add_enabled_ui(idle && errors == 0, |ui| {
                        if w::secondary(ui, "仅生成源码").clicked() {
                            self.start_firmware_build(ctx, true);
                        }
                        if w::secondary(ui, "导出配置备份").clicked() {
                            self.export_bundle(ctx);
                        }
                    });
                    if w::secondary(ui, "重新检查").clicked() {
                        self.issues = validate(&self.project);
                    }
                }
                w::ToolbarRegion::Actions => {
                    ui.add_enabled_ui(idle && errors == 0 && compiler_ready, |ui| {
                        if w::primary(ui, "编译固件").clicked() {
                            self.start_firmware_build(ctx, false);
                        }
                    });
                }
            });
            ui.add_space(10.0);
            if let Some(usage) = &self.firmware_usage {
                usage::show(ui, usage);
                ui.add_space(SPACE_MD);
            }
            let directory = self.build_directory();
            crate::widgets::Disclosure::new("文件位置").show(ui, |ui| {
                ui.label(directory.display().to_string());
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
    }
}
