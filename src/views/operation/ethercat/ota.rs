use crate::gui;
use crate::{app::Workbench, widgets as w};
use rtlink::ethercat::{Slave, foe, process::number, session::Command, update};

impl Workbench {
    pub(super) fn ethercat_ota(&mut self, ui: &mut gui::Ui, ctx: &gui::Context) {
        let idle = !self.busy() && !self.jlink_connected();
        let slave = self.selected_ethercat_slave();
        let supported = slave.as_ref().is_some_and(Slave::foe);
        let neo = slave.as_ref().is_some_and(update::is_neo);
        if neo && idle {
            self.runtime.ethercat.bootstrap = true;
        }
        ui.add_enabled_ui(idle && !self.runtime.ethercat.snapshot.running, |ui| {
            if w::secondary(ui, "选择升级文件").clicked() {
                self.choose_ota_firmware(ctx);
            }
            if let Some(path) = &self.runtime.ethercat.firmware {
                ui.label(path.file_name().unwrap_or_default().to_string_lossy());
            }
            if let Some(preview) = &self.runtime.ethercat.firmware_preview {
                ui.label(&preview.description)
                    .on_hover_text(&preview.details);
            }
            ui.horizontal(|ui| {
                ui.label("目标文件名");
                ui.add(w::input(gui::TextEdit::singleline(
                    &mut self.runtime.ethercat.remote_name,
                )))
                .on_hover_text("按设备厂商要求填写。");
            });
            crate::widgets::Disclosure::new("升级选项").show(ui, |ui| {
                ui.add_enabled(
                    !neo,
                    gui::Checkbox::new(&mut self.runtime.ethercat.bootstrap, "在 BOOT 状态传输"),
                )
                .on_hover_text(if neo {
                    "此 NEO 升级必须使用 BOOT。"
                } else {
                    "取消后使用 PREOP；按厂商要求选择。"
                });
                ui.horizontal(|ui| {
                    ui.label("FoE 密码");
                    ui.add(w::input(
                        gui::TextEdit::singleline(&mut self.runtime.ethercat.password)
                            .password(true)
                            .hint_text("默认 0"),
                    ));
                });
                ui.label(format!("{} 字节", self.runtime.ethercat.firmware_bytes));
                ui.horizontal(|ui| {
                    ui.label("应答等待");
                    ui.add(w::input(
                        gui::DragValue::new(&mut self.runtime.ethercat.response_timeout_secs)
                            .range(1..=120)
                            .suffix(" s"),
                    ));
                });
                ui.label(format!("SHA-256：{}", self.runtime.ethercat.firmware_hash));
            });
        });
        ui.add_space(10.0);
        if slave.is_some() && !supported {
            ui.label("设备未声明支持 FoE。");
        }
        ui.add_enabled_ui(
            idle && !self.runtime.ethercat.snapshot.running
                && self.runtime.ethercat.snapshot.connected
                && supported
                && self.runtime.ethercat.firmware.is_some()
                && !self.runtime.ethercat.remote_name.trim().is_empty(),
            |ui| {
                if w::primary(ui, "传输固件")
                    .on_hover_text("传输厂商升级包；重启后需核对版本。")
                    .clicked()
                {
                    let password = if self.runtime.ethercat.password.trim().is_empty() {
                        Some(0)
                    } else {
                        number(&self.runtime.ethercat.password).and_then(|v| u32::try_from(v).ok())
                    };
                    if let Some(password) = password {
                        self.ethercat_command(Command::Update {
                            interface: self.runtime.ethercat.interface.clone(),
                            expected: slave.clone().unwrap(),
                            topology: self.runtime.ethercat.snapshot.slaves.clone(),
                            path: self.runtime.ethercat.firmware.clone().unwrap(),
                            expected_sha256: self.runtime.ethercat.firmware_hash.clone(),
                            options: foe::Options {
                                remote_name: self.runtime.ethercat.remote_name.clone(),
                                password,
                                bootstrap: self.runtime.ethercat.bootstrap,
                                response_timeout: std::time::Duration::from_secs(
                                    self.runtime.ethercat.response_timeout_secs,
                                ),
                            },
                        });
                    } else {
                        self.runtime_message("FoE 密码须为 32 位整数。", true);
                    }
                }
            },
        );
        if let Some(progress) = &self.runtime.ethercat.snapshot.progress
            && self.runtime.ethercat.snapshot.busy
        {
            let label = match progress.stage {
                foe::Stage::Preparing => "准备中",
                foe::Stage::Transferring => "传输中",
                foe::Stage::AwaitingFinalAck => "等待设备最终确认",
                foe::Stage::Transferred => "已传输，升级未确认",
                foe::Stage::Cancelled => "已取消",
                foe::Stage::Failed => "传输失败",
            };
            ui.add(
                gui::ProgressBar::new(progress.acknowledged as f32 / progress.total.max(1) as f32)
                    .text(label),
            );
            if progress.stage != foe::Stage::Transferred && w::secondary(ui, "取消传输").clicked()
            {
                self.runtime.ethercat.controller.cancel();
            }
        }
        self.ethercat_update_receipt(ui, idle);
    }

    fn ethercat_update_receipt(&mut self, ui: &mut gui::Ui, idle: bool) {
        let Some(receipt) = self
            .runtime
            .ethercat
            .snapshot
            .update
            .as_ref()
            .or(self.runtime.ethercat.last_update.as_ref())
            .cloned()
        else {
            return;
        };
        if self.runtime.ethercat.snapshot.busy {
            return;
        }
        ui.add_space(10.0);
        ui.label(format!(
            "上次传输：{} · 从站 {}",
            receipt.remote_name, receipt.slave.position
        ));
        ui.horizontal_wrapped(|ui| {
            ui.label(receipt.status());
            if ui
                .add_enabled(
                    idle && !self.runtime.ethercat.snapshot.running && receipt.transferred,
                    gui::Button::new("核对版本"),
                )
                .on_hover_text("按厂商要求重启后，读取上次传输设备的 0x100A 软件版本。")
                .clicked()
            {
                self.ethercat_command(Command::CheckUpdate(Box::new(receipt.clone())));
            }
        });
        crate::widgets::Disclosure::new("传输记录").show(ui, |ui| {
            ui.label(format!(
                "从站 {} · {}",
                receipt.slave.position, receipt.slave.name
            ));
            ui.label(format!(
                "{} → {}",
                receipt.path.display(),
                receipt.remote_name
            ));
            ui.label(&receipt.image.description)
                .on_hover_text(&receipt.image.details);
            ui.label(format!(
                "{} · 已确认 {}/{} 字节",
                if receipt.bootstrap { "BOOT" } else { "PREOP" },
                receipt.acknowledged,
                receipt.total
            ));
            let response = ui.label(format!("传输前版本：{}", receipt.version_before.label()));
            if let update::SoftwareVersion::Unavailable(reason) = &receipt.version_before {
                response.on_hover_text(reason);
            }
            if let Some(after) = &receipt.version_after {
                let response = ui.label(format!("重连后版本：{}", after.label()));
                if let update::SoftwareVersion::Unavailable(reason) = after {
                    response.on_hover_text(reason);
                }
            }
            ui.label(format!("SHA-256：{}", receipt.sha256));
            for error in [&receipt.transfer_error, &receipt.check_error]
                .into_iter()
                .flatten()
            {
                ui.label(abd_core::diagnostics::split(error).0)
                    .on_hover_text(error);
            }
            if w::secondary(ui, "复制记录").clicked()
                && let Ok(text) = serde_json::to_string_pretty(&receipt)
            {
                ui.ctx().copy_text(text);
            }
        });
    }
}
