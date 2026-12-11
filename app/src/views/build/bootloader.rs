use crate::{
    app::Workbench,
    gui::{self, RichText},
    theme::*,
    views::form,
    widgets as w,
};
use abd_core::{
    configuration::{items, label, mcu_definition, string},
    deployment::{self, BootMode, CoreOwnership},
};
use serde_json::json;

impl Workbench {
    pub(super) fn bootloader_setup(&mut self, ui: &mut gui::Ui) {
        let idle = !self.busy() && !self.connected();
        let ctx = ui.ctx().clone();
        let theme = ui.native.theme();

        w::card(ui, "部署与引导", "", |ui| {
            let mut dismiss_error = false;
            if let Some(err) = &self.build.deployment_error {
                ui.container(
                    crate::toolkit::Style::row()
                        .w_fill()
                        .px(12)
                        .py(9)
                        .gap(10)
                        .items_center()
                        .rounded(6)
                        .bg(theme.danger.alpha(0.10))
                        .border(1, theme.danger.alpha(0.45)),
                    false,
                    |ui| {
                        ui.native
                            .text(err)
                            .w_fill()
                            .text_size(13)
                            .text_color(gui::color(error(&ctx)));
                        if w::small(ui, "知道了", w::Tone::Ghost).clicked() {
                            dismiss_error = true;
                        }
                    },
                );
            }
            if dismiss_error {
                self.build.deployment_error = None;
            }

            ui.add_enabled_ui(idle, |ui| {
                self.configuration.project.ensure_configuration();
                let configuration = self.configuration.project.configuration.as_mut().unwrap();

                let spec = deployment::inspect(&configuration.0);
                let mut boot_mode = spec.boot;
                let boot_options = if spec.has_external_core() {
                    vec![
                        (BootMode::External, BootMode::External.label()),
                        (BootMode::None, BootMode::None.label()),
                    ]
                } else {
                    vec![
                        (BootMode::None, BootMode::None.label()),
                        (BootMode::Managed, BootMode::Managed.label()),
                        (BootMode::External, BootMode::External.label()),
                    ]
                };
                w::field(ui, "Bootloader", |ui| {
                    if w::segmented(ui, &mut boot_mode, &boot_options) {
                        match deployment::set_boot_mode(&mut configuration.0, boot_mode) {
                            Ok(()) => self.build.deployment_error = None,
                            Err(err) => self.build.deployment_error = Some(err),
                        }
                    }
                });

                let spec = deployment::inspect(&configuration.0);
                for core in spec.cores.iter().skip(1) {
                    let mut own = core.ownership;
                    w::field(ui, &format!("{} 固件", core.label), |ui| {
                        if w::segmented(
                            ui,
                            &mut own,
                            &[
                                (CoreOwnership::Managed, "ABD 生成"),
                                (CoreOwnership::External, "外部保留"),
                            ],
                        ) {
                            match deployment::set_core_ownership(
                                &mut configuration.0,
                                &core.id,
                                own,
                            ) {
                                Ok(()) => self.build.deployment_error = None,
                                Err(err) => self.build.deployment_error = Some(err),
                            }
                        }
                    });
                }

                let spec = deployment::inspect(&configuration.0);
                match spec.boot {
                    BootMode::None => {
                        if let Some(addr) = deployment::primary_entry_address(&configuration.0) {
                            ui.label(
                                RichText::new(format!(
                                    "复位直启: 主核直接链接至 0x{addr:08X}, 无需烧录额外引导程序"
                                ))
                                .size(SMALL_SIZE)
                                .color(muted(&ctx)),
                            );
                        }
                    }
                    BootMode::External => {
                        let choices: Vec<_> =
                            deployment::primary_bank_sector_choices(&configuration.0)
                                .into_iter()
                                .skip(1)
                                .collect();
                        if !choices.is_empty() {
                            let current =
                                deployment::current_primary_entry_choice(&configuration.0)
                                    .unwrap_or_else(|| choices[0].0.clone());
                            let current_label = choices
                                .iter()
                                .find(|(val, _, _)| *val == current)
                                .map(|(_, l, _)| l.as_str())
                                .unwrap_or(&current);
                            w::field(ui, "主核起始扇区", |ui| {
                                let mut picked = current.clone();
                                w::combo("external-boot-entry-sector")
                                    .width(w::FORM_SELECT_WIDTH)
                                    .selected_text(current_label)
                                    .show_ui(ui, |ui| {
                                        for (val, text, _) in &choices {
                                            ui.selectable_value(&mut picked, val.clone(), text);
                                        }
                                    });
                                if picked != current {
                                    match deployment::set_primary_entry_choice(
                                        &mut configuration.0,
                                        &picked,
                                    ) {
                                        Ok(()) => self.build.deployment_error = None,
                                        Err(err) => self.build.deployment_error = Some(err),
                                    }
                                }
                            });
                        }
                        let protected = deployment::protected_flash_ranges(&configuration.0);
                        let ext_desc: Vec<_> = protected
                            .iter()
                            .filter(|(_, _, name)| name.starts_with("外部"))
                            .map(|(s, e, name)| format!("{name} (0x{s:08X}..0x{e:08X})"))
                            .collect();
                        if !ext_desc.is_empty() {
                            ui.label(
                                RichText::new(format!(
                                    "烧录保护: 已自动锁定 {}, 仅编译并增量烧录托管核",
                                    ext_desc.join(",")
                                ))
                                .size(SMALL_SIZE)
                                .color(muted(&ctx)),
                            );
                        }
                    }
                    BootMode::Managed => {
                        match abd_core::bootloader::resolve(&configuration.0) {
                            Ok(Some(resolved)) => {
                                let apps: Vec<_> = resolved
                                    .applications
                                    .iter()
                                    .map(|(c, r)| {
                                        format!("{} @ 0x{:08X}", c.id.to_uppercase(), r.address)
                                    })
                                    .collect();
                                ui.label(
                                    RichText::new(format!(
                                        "已自动分配引导扇区 (0x{:08X}, {} KiB) 与双备份升级区 · {}",
                                        resolved.loader.address,
                                        resolved.loader.bytes / 1024,
                                        apps.join(" · ")
                                    ))
                                    .size(SMALL_SIZE)
                                    .color(muted(&ctx)),
                                );
                            }
                            Ok(None) => {}
                            Err(err) => {
                                ui.container(
                                    crate::toolkit::Style::row()
                                        .w_fill()
                                        .px(12)
                                        .py(8)
                                        .rounded(6)
                                        .bg(theme.danger.alpha(0.10))
                                        .border(1, theme.danger.alpha(0.45)),
                                    false,
                                    |ui| {
                                        ui.native
                                            .text(err)
                                            .w_fill()
                                            .text_size(13)
                                            .text_color(gui::color(error(&ctx)));
                                    },
                                );
                            }
                        }
                        if let Some(blocker) =
                            abd_core::bootloader::build_blocker(&configuration.0)
                        {
                            ui.container(
                                crate::toolkit::Style::row()
                                    .w_fill()
                                    .px(12)
                                    .py(8)
                                    .rounded(6)
                                    .bg(theme.warning.alpha(0.12))
                                    .border(1, theme.warning.alpha(0.45)),
                                false,
                                |ui| {
                                    ui.native
                                        .text(blocker)
                                        .w_fill()
                                        .text_size(13)
                                        .text_color(gui::color(warn(&ctx)));
                                },
                            );
                        }
                        w::Disclosure::new("高级引导分区")
                            .id_salt("bootloader-advanced-regions")
                            .default_open(false)
                            .show(ui, |ui| {
                                let definition =
                                    mcu_definition(string(&configuration.0["target"]["mcu"]));
                                let before = configuration.0["build"]["bootloader"].clone();
                                let mut values = if before.is_object() {
                                    before.clone()
                                } else {
                                    json!({"enabled":true,"core":definition["cores"][0]["id"],"regions":{}})
                                };
                                let saved =
                                    form::saved(ui)["configuration"]["build"]["bootloader"].clone();
                                if items(&definition["cores"]).len() > 1 {
                                    let options: Vec<_> = items(&definition["cores"])
                                        .iter()
                                        .map(|core| {
                                            json!({"value":core["id"],"label":label(&core["label"])})
                                        })
                                        .collect();
                                    form::fields(
                                        ui,
                                        "bootloader-core",
                                        &json!([form::select_field(
                                            "core",
                                            "引导协调核",
                                            json!(options)
                                        )]),
                                        &mut values,
                                        &saved,
                                    );
                                }
                                for key in
                                    ["loader", "journal-a", "journal-b", "package-a", "package-b"]
                                {
                                    if !values["regions"][key].is_object() {
                                        values["regions"][key] =
                                            json!({"bankId":"","sectorIds":[]});
                                    }
                                }
                                super::super::selection::flash::bootloader(
                                    ui,
                                    configuration,
                                    &mut values,
                                );
                                if before != values {
                                    configuration.0["build"]["bootloader"] = values;
                                    deployment::sync_active_profile(&mut configuration.0);
                                }
                            });
                    }
                }
            });
        });
    }
}
