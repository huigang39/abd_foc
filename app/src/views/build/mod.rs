use crate::views::form;
mod bootloader;
mod flash;
mod history;
mod layers {
    use crate::{app::Workbench, gui, widgets as w};

    impl Workbench {
        pub(super) fn layer_packages(&mut self, ui: &mut gui::Ui, ctx: &gui::Context) {
            let available = !self.busy() && !self.connected();
            let supported = abd_core::platforms::for_project(self.configuration.project.document())
                .is_some_and(|platform| platform.backend == abd_core::platforms::Backend::Stm32h7);
            if !supported {
                return;
            }
            w::Disclosure::new("分层版本").show(ui, |ui| {
                ui.add_enabled_ui(available, |ui| {
                    for (layer, title) in rtcode::layer_packages::LAYERS {
                        let selected = self.configuration.project.document()["build"]["layerPackages"]
                            [layer]
                            .clone();
                        let saved =
                            crate::views::form::saved(ui)["configuration"]["build"]["layerPackages"]
                                [layer]
                                .clone();
                        w::field_modified(ui, title, selected != saved, |ui| {
                            let label = if selected.is_null() {
                                "源代码编译".to_owned()
                            } else {
                                format!("编译包 · {}", selected["version"].as_str().unwrap_or(""))
                            };
                            let combo_w = w::control_text_width(&label)
                                .max(w::FORM_SELECT_WIDTH)
                                .min(ui.available_width());
                            gui::ComboBox::from_id_salt(("layer-package", layer))
                                .selected_text(label)
                                .width(combo_w)
                                .show_ui(ui, |ui| {
                                    if ui
                                        .native
                                        .menu_item("源代码编译")
                                        .option()
                                        .selected(selected.is_null())
                                        .response()
                                        .clicked()
                                        && let Some(packages) =
                                            self.configuration.project.configuration.as_mut().and_then(
                                                |c| c.0["build"]["layerPackages"].as_object_mut(),
                                            )
                                    {
                                        packages.remove(layer);
                                    }
                                    if ui.native.menu_item("选择编译包...").response().clicked() {
                                        self.select_layer_package(layer, ctx);
                                    }
                                })
                                .response
                                .on_hover_text(selected["path"].as_str().unwrap_or(""));
                        });
                    }
                });
            });
        }
    }


}

mod toolchains;
mod usage {
    use crate::gui;
    use crate::{theme::*, widgets as w};
    use rtcode::FlashUsage;

    pub(super) fn show(ui: &mut gui::Ui, usage: &FlashUsage) {
        ui.label(gui::RichText::new("固件 Flash 占用").font(heading_font(SUBHEADING_SIZE)));
        bar(ui, "合计", usage.used_bytes, usage.capacity_bytes);
        if usage.regions.len() > 1 {
            w::Disclosure::new("分区占用")
                .id_salt("built-flash-usage")
                .default_open(true)
                .show(ui, |ui| {
                    for region in &usage.regions {
                        let title = match region.id.as_str() {
                            "hw" | "hardware" => "硬件",
                            "algo" | "foc" => "算法",
                            "app" => "应用",
                            "cm7" => "Cortex-M7",
                            "cm4" => "Cortex-M4",
                            "rv32" => "RISC-V",
                            id => id,
                        };
                        bar(ui, title, region.used_bytes, region.capacity_bytes);
                    }
                });
        }
    }

    fn bar(ui: &mut gui::Ui, title: &str, used: u64, capacity: u64) {
        let fraction = used as f64 / capacity as f64;
        ui.horizontal_wrapped(|ui| {
            ui.label(title);
            ui.label(format!(
                "{:.1} / {:.1} KB ({:.1}%)",
                used as f64 / 1024.0,
                capacity as f64 / 1024.0,
                fraction * 100.0,
            ));
        });
        let color = if fraction >= 1.0 {
            error(ui.ctx())
        } else if fraction >= 0.85 {
            warn(ui.ctx())
        } else {
            accent(ui.ctx())
        };
        ui.add(
            gui::ProgressBar::new(fraction.clamp(0.0, 1.0) as f32)
                .desired_height(12.0)
                .fill(color),
        )
        .on_hover_text(format!(
            "已用 {used} 字节 / {capacity} 字节. 容量为本次编译的固件分区, 不含校准, 参数和日志存储"
        ));
    }
}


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
        let has_overrides = abd_core::paths::BuildPaths::load().has_overrides();
        let mcu_ready = !current_mcu.is_empty();
        let mut rescan = false;
        let pick_codebase = std::cell::Cell::new(false);
        let pick_sdk = std::cell::Cell::new(false);
        let mut reset_paths = false;
        w::card_with_actions(
            ui,
            "检查环境",
            "源码库与平台 SDK 均独立于可执行文件, 可随时从外部目录导入切换",
            |ui| {
                ui.add_enabled_ui(idle, |ui| {
                    if w::action(
                        ui,
                        crate::toolkit::IconName::FolderOpen,
                        "导入源码库",
                        w::Tone::Ghost,
                    )
                    .on_hover_text("选择外部 codebase 目录 (含 library.json)")
                    .clicked()
                    {
                        pick_codebase.set(true);
                    }
                    if ui
                        .add_enabled_ui(mcu_ready, |ui| {
                            w::action(
                                ui,
                                crate::toolkit::IconName::FolderOpen,
                                "导入平台 SDK",
                                w::Tone::Ghost,
                            )
                        })
                        .inner
                        .on_hover_text("为当前所选 MCU 选择外部厂商 SDK 目录")
                        .on_disabled_hover_text("请先在驱动板页面选择 MCU")
                        .clicked()
                    {
                        pick_sdk.set(true);
                    }
                    if has_overrides
                        && w::action(
                            ui,
                            crate::toolkit::IconName::RotateCcw,
                            "重置路径",
                            w::Tone::Ghost,
                        )
                        .on_hover_text("清除自定义导入路径, 恢复自动探测")
                        .clicked()
                    {
                        reset_paths = true;
                    }
                    if w::action(
                        ui,
                        crate::toolkit::IconName::Refresh,
                        "重新检查",
                        w::Tone::Ghost,
                    )
                    .clicked()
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
                                let clickable = idle
                                    && (name == "源码库" || (name == "平台 SDK" && mcu_ready));
                                let tip = if clickable {
                                    format!("{detail}\n点击选择外部{name}目录")
                                } else {
                                    detail.clone()
                                };
                                let mut tile = native.container(
                                    crate::toolkit::Style::row()
                                        .w_fill()
                                        .gap(8)
                                        .p(10)
                                        .items_center()
                                        .bg(theme.muted)
                                        .rounded(6),
                                );
                                if clickable {
                                    tile = tile.interactive();
                                }
                                let (_, resp) = tile.children_with_response(|native| {
                                        native
                                            .text(name)
                                            .w_fill()
                                            .truncate()
                                            .text_size(13)
                                            .tooltip(&tip);
                                        native
                                            .text(if *ready { "就绪" } else { "缺少" })
                                            .text_size(12)
                                            .text_color(gui::color(if *ready {
                                                success(ctx)
                                            } else {
                                                warn(ctx)
                                            }));
                                    });
                                if clickable && resp.clicked() {
                                    if name == "源码库" {
                                        pick_codebase.set(true);
                                    } else if name == "平台 SDK" {
                                        pick_sdk.set(true);
                                    }
                                }
                            }
                        });
                    for (name, ready, detail) in checks {
                        if !ready && !detail.is_empty() {
                            ui.native
                                .text(format!("{name}: {detail}"))
                                .w_fill()
                                .text_size(12)
                                .text_color(gui::color(warn(ctx)));
                        }
                    }
                }
            },
        );
        if pick_codebase.get() {
            self.import_codebase(ctx);
        } else if pick_sdk.get() {
            self.import_platform_sdk(ctx);
        } else if reset_paths {
            self.reset_environment_paths(ctx);
        } else if rescan {
            self.check_build_environment(ctx, true);
        }
        self.bootloader_setup(ui);
        let errors = self.error_count();
        let bootloader_blocker = self
            .configuration
            .project
            .configuration
            .as_ref()
            .and_then(|configuration| abd_core::bootloader::build_blocker(&configuration.0));
        let hex = self.build.firmware_hex.clone();
        w::card(ui, "编译固件", "编译时自动生成源码", |ui| {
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
            ui.separator();
            if errors > 0 {
                w::pill(ui, &format!("{errors} 项待修正"), error(ctx));
            }
            if let Some(reason) = bootloader_blocker {
                ui.colored_label(warn(ctx), reason);
            }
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
            if let Some(usage) = &self.build.firmware_usage {
                usage::show(ui, usage);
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
                    ui.label(format!("代码结构说明: {}", guide.display()));
                }
                if let Some(hex) = &hex {
                    ui.label(format!("固件: {}", hex.display()));
                }
                ui.label(format!(
                    "生效配置: {}",
                    directory
                        .join("build/reports/firmware-policy.json")
                        .display()
                ));
                if w::small(ui, "复制目录", crate::widgets::Tone::Secondary).clicked() {
                    ctx.copy_text(directory.display().to_string());
                }
            });
        });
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
