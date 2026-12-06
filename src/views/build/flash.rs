use crate::gui::{self, RichText};
use crate::{app::Workbench, theme::*, widgets as w};

impl Workbench {
    pub(super) fn flash_setup(&mut self, ui: &mut gui::Ui, ctx: &gui::Context) {
        let idle = !self.busy();
        let linked = self.connected() || self.runtime.ethercat.snapshot.connected;
        w::card(ui, "烧录固件", "", |ui| {
            self.firmware_history_panel(ui);
            ui.add_space(SPACE_SM);
            ui.separator();
            ui.add_space(SPACE_SM);
            ui.add_enabled_ui(idle, |ui| {
                let file = self
                    .build
                    .flash
                    .file
                    .as_ref()
                    .map(|path| path.display().to_string());
                if let Some(file) = &file {
                    ui.native.text(file).w_fill().truncate().tooltip(file);
                }
                if self
                    .build
                    .flash
                    .built_digest
                    .as_deref()
                    .is_some_and(|digest| {
                        digest != rtstore::firmware::fingerprint(&self.configuration.project)
                    })
                {
                    ui.label(RichText::new("当前固件与本工程配置不同。").color(warn(ctx)));
                }
                if self
                    .build
                    .flash
                    .history
                    .as_ref()
                    .is_some_and(|r| r.fingerprint.is_none())
                {
                    ui.label(RichText::new("旧记录，请核对固件版本。").color(warn(ctx)));
                }
                ui.add_space(8.0);
                w::field(ui, "调试器", |ui| ui.horizontal_wrapped(|ui| {
                    w::jlink_probe(
                        ui,
                        "flash-probe",
                        &mut self.build.flash.options.probe,
                        &self.build.flash.probes,
                    );
                    if ui
                        .add_enabled_ui(!linked, |ui| w::secondary(ui, "刷新"))
                        .inner
                        .clicked()
                    {
                        self.refresh_flash_probes(ctx);
                    }
                }));
                ui.add_space(8.0);
                crate::views::form::grid(ui, "flash-settings", |ui| {
                    w::text(ui, "芯片型号", &mut self.build.flash.options.device);
                    w::field(ui, "调试接口", |ui| {
                    gui::ComboBox::from_id_salt("flash-transport")
                        .width(ui.available_width().min(280.0))
                        .selected_text(self.build.flash.options.interface())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.build.flash.options.transport,
                                None,
                                "按适配包选择",
                            );
                            for interface in [
                                rtcore::platforms::DebugInterface::Swd,
                                rtcore::platforms::DebugInterface::Jtag,
                            ] {
                                ui.selectable_value(
                                    &mut self.build.flash.options.transport,
                                    Some(interface),
                                    interface.name(),
                                );
                            }
                        });
                    });
                    let speed_label = format!("{} 速度", self.build.flash.options.interface());
                    w::integer(
                        ui,
                        &speed_label,
                        &mut self.build.flash.options.speed_khz,
                        "kHz",
                    );
                    if self.build.flash.is_binary() {
                        w::text(ui, "起始地址（十六进制）", &mut self.build.flash.address);
                    }
                });
            });
            ui.add_space(10.0);
            w::toolbar(ui, 480.0, |ui, region| match region {
                w::ToolbarRegion::Controls => {
                    ui.add_enabled_ui(idle, |ui| {
                        if w::secondary(ui, "选择固件").clicked() {
                            self.choose_flash_file(ctx);
                        }
                        if let Some(hex) = self.build.firmware_hex.clone()
                            && w::secondary(ui, "使用编译结果").clicked()
                        {
                            self.build.flash.history = self
                                .build
                                .firmware_history
                                .iter()
                                .find(|r| {
                                    r.hex(&rtstore::firmware::directory()).ok().as_ref()
                                        == Some(&hex)
                                })
                                .cloned();
                            self.build.flash.file = Some(hex);
                            self.build.flash.built_digest = self.build.firmware_digest.clone();
                            self.build.flash.options.device = rtlink::jlink::Target::for_mcu(
                                self.configuration.project.document()["target"]["mcu"]
                                    .as_str()
                                    .unwrap_or(""),
                            )
                            .device()
                            .into();
                        }
                    });
                }
                w::ToolbarRegion::Actions => {}
            });
        });
    }

    pub(super) fn flash_action(&mut self, ui: &mut gui::Ui, ctx: &gui::Context) {
        let problem = if self.connected() || self.runtime.ethercat.snapshot.connected {
            Some("请先断开设备连接。".to_owned())
        } else if let Some(reason) = self.configuration.project.configuration.as_ref()
            .and_then(|config| rtcore::bootloader::build_blocker(&config.0))
        {
            Some(reason.to_owned())
        } else {
            self.build.flash.request().err()
        };
        let response = ui.add_enabled_ui(!self.busy() && problem.is_none(), |ui| {
            w::action(ui, rtui::IconName::Download, "烧录固件", w::Tone::Primary)
        }).inner;
        if let Some(problem) = problem {
            response.on_disabled_hover_text(problem);
        } else if response.clicked() {
            self.flash_firmware(ctx);
        }
    }
}
