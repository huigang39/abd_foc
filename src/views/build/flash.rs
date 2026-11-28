use crate::{app::Workbench, theme::*, widgets as w};
use eframe::egui::{self, RichText};

impl Workbench {
    pub(super) fn flash_setup(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let idle = !self.busy();
        let linked = self.connected() || self.ethercat.snapshot.connected;
        w::card(ui, "烧录固件", "", |ui| {
            self.firmware_history_panel(ui);
            ui.add_space(SPACE_SM);
            ui.separator();
            ui.add_space(SPACE_SM);
            ui.add_enabled_ui(idle, |ui| {
                let file = self
                    .flash
                    .file
                    .as_ref()
                    .map(|path| path.display().to_string());
                ui.add(egui::Label::new(file.as_deref().unwrap_or("未选择固件")).truncate())
                    .on_hover_text(file.as_deref().unwrap_or("支持 HEX / BIN"));
                if self
                    .flash
                    .built_digest
                    .as_deref()
                    .is_some_and(|digest| digest != rtstore::firmware::fingerprint(&self.project))
                {
                    ui.label(RichText::new("当前固件与本工程配置不同。").color(warn(ctx)));
                }
                if self
                    .flash
                    .history
                    .as_ref()
                    .is_some_and(|r| r.fingerprint.is_none())
                {
                    ui.label(RichText::new("旧记录，请核对固件版本。").color(warn(ctx)));
                }
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label("调试器");
                    w::jlink_probe(
                        ui,
                        "flash-probe",
                        &mut self.flash.options.probe,
                        &self.flash.probes,
                    );
                    if ui
                        .add_enabled_ui(!linked, |ui| w::secondary(ui, "刷新"))
                        .inner
                        .clicked()
                    {
                        self.refresh_flash_probes(ctx);
                    }
                });
                ui.add_space(8.0);
                w::grid(ui, "flash-settings", |ui| {
                    w::text(ui, "芯片型号", &mut self.flash.options.device);
                    let speed_label = format!("{} 速度", self.flash.options.interface());
                    w::integer(ui, &speed_label, &mut self.flash.options.speed_khz, "kHz");
                    if self.flash.is_binary() {
                        w::text(ui, "起始地址（十六进制）", &mut self.flash.address);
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
                        if let Some(hex) = self.firmware_hex.clone()
                            && w::secondary(ui, "使用编译结果").clicked()
                        {
                            self.flash.history = self
                                .firmware_history
                                .iter()
                                .find(|r| {
                                    r.hex(&rtstore::firmware::directory()).ok().as_ref()
                                        == Some(&hex)
                                })
                                .cloned();
                            self.flash.file = Some(hex);
                            self.flash.built_digest = self.firmware_digest.clone();
                            self.flash.options.device = rtlink::jlink::Target::for_mcu(
                                self.project.document()["target"]["mcu"]
                                    .as_str()
                                    .unwrap_or(""),
                            )
                            .device()
                            .into();
                        }
                    });
                }
                w::ToolbarRegion::Actions => {
                    let problem = if linked {
                        Some("请先断开设备连接。".to_owned())
                    } else {
                        self.flash.request().err()
                    };
                    let response = ui
                        .add_enabled_ui(idle && problem.is_none(), |ui| w::primary(ui, "开始烧录"))
                        .inner;
                    if let Some(problem) = problem {
                        response.on_disabled_hover_text(problem);
                    } else if response.clicked() {
                        self.flash_firmware(ctx);
                    }
                }
            });
        });
    }
}
