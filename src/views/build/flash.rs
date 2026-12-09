use crate::gui::{self, RichText};
use crate::{app::Workbench, theme::*, widgets as w};

impl Workbench {
    pub(super) fn flash_setup(&mut self, ui: &mut gui::Ui, ctx: &gui::Context) {
        let idle = !self.busy();
        let linked = self.connected() || self.runtime.ethercat.snapshot.connected;
        let side_by_side = ui.available_width() >= 760.0;
        w::card(ui, "烧录固件", "", |ui| {
            let theme = ui.native.theme();
            if side_by_side {
                ui.container(
                    crate::toolkit::Style::row()
                        .w_fill()
                        .gap(16)
                        .items_start(),
                    false,
                    |ui| {
                        ui.container(
                            crate::toolkit::Style::column()
                                .w_fill()
                                .min_w(0)
                                .gap(10),
                            false,
                            |ui| self.flash_firmware_selector(ui, ctx, idle),
                        );
                        ui.native
                            .column()
                            .w(1)
                            .h_fill()
                            .bg(theme.border)
                            .children(|_| {});
                        ui.container(
                            crate::toolkit::Style::column().w(360).gap(10),
                            false,
                            |ui| self.flash_debugger_config(ui, ctx, idle, linked),
                        );
                    },
                );
            } else {
                self.flash_firmware_selector(ui, ctx, idle);
                ui.add_space(SPACE_SM);
                ui.separator();
                ui.add_space(SPACE_SM);
                self.flash_debugger_config(ui, ctx, idle, linked);
            }
        });
    }

    fn flash_firmware_selector(&mut self, ui: &mut gui::Ui, ctx: &gui::Context, idle: bool) {
        self.firmware_history_panel(ui);
        ui.container(
            crate::toolkit::Style::row()
                .w_fill()
                .gap(8)
                .items_center()
                .flex_wrap(),
            !idle,
            |ui| {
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
                            r.hex(&crate::store::firmware::directory()).ok().as_ref() == Some(&hex)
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
                if self.build.flash.history.is_none()
                    && let Some(path) = &self.build.flash.file
                {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.display().to_string());
                    let full = path.display().to_string();
                    ui.native
                        .text(format!("已选：{name}"))
                        .text_size(12)
                        .muted()
                        .tooltip(full);
                }
            },
        );
        if self
            .build
            .flash
            .built_digest
            .as_deref()
            .is_some_and(|digest| {
                digest != crate::store::firmware::fingerprint(&self.configuration.project)
            })
        {
            ui.label(RichText::new("当前所选固件与本工程配置不同").color(warn(ctx)));
        }
        if self
            .build
            .flash
            .history
            .as_ref()
            .is_some_and(|r| r.fingerprint.is_none())
        {
            ui.label(RichText::new("旧编译记录，请核对固件版本").color(warn(ctx)));
        }
    }

    fn flash_debugger_config(
        &mut self,
        ui: &mut gui::Ui,
        ctx: &gui::Context,
        idle: bool,
        linked: bool,
    ) {
        ui.label(RichText::new("调试器配置").font(heading_font(SUBHEADING_SIZE)));
        ui.add_enabled_ui(idle, |ui| {
            w::field(ui, "调试器", |ui| {
                ui.horizontal(|ui| {
                    ui.container(crate::toolkit::Style::column().w_fill().min_w(0), false, |ui| {
                        w::jlink_probe(
                            ui,
                            "flash-probe",
                            &mut self.build.flash.options.probe,
                            &self.build.flash.probes,
                        );
                    });
                    if ui
                        .add_enabled_ui(!linked, |ui| w::secondary(ui, "刷新"))
                        .inner
                        .clicked()
                    {
                        self.refresh_flash_probes(ctx);
                    }
                });
            });
            w::text(ui, "芯片型号", &mut self.build.flash.options.device);
            w::field(ui, "调试接口", |ui| {
                gui::ComboBox::from_id_salt("flash-transport")
                    .width(ui.available_width())
                    .selected_text(self.build.flash.options.interface())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.build.flash.options.transport,
                            None,
                            "按适配包选择",
                        );
                        for interface in [
                            abd_core::platforms::DebugInterface::Swd,
                            abd_core::platforms::DebugInterface::Jtag,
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
                "KHz",
            );
            if self.build.flash.is_binary() {
                w::text(ui, "起始地址（十六进制）", &mut self.build.flash.address);
            }
        });
    }

    pub(super) fn flash_action(&mut self, ui: &mut gui::Ui, ctx: &gui::Context) {
        let problem = if self.connected() || self.runtime.ethercat.snapshot.connected {
            Some("请先断开设备连接".to_owned())
        } else if let Some(reason) = self
            .configuration
            .project
            .configuration
            .as_ref()
            .and_then(|config| abd_core::bootloader::build_blocker(&config.0))
        {
            Some(reason.to_owned())
        } else {
            self.build.flash.request().err()
        };
        let response = ui
            .add_enabled_ui(!self.busy() && problem.is_none(), |ui| {
                w::action(
                    ui,
                    crate::toolkit::IconName::Download,
                    "烧录固件",
                    w::Tone::Primary,
                )
            })
            .inner;
        if let Some(problem) = problem {
            response.on_disabled_hover_text(problem);
        } else if response.clicked() {
            self.flash_firmware(ctx);
        }
    }
}
