use crate::gui::{self, RichText};
use crate::{app::Workbench, theme::*, widgets as w};

impl Workbench {
    pub(super) fn firmware_history_panel(&mut self, ui: &mut gui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("固件历史").font(heading_font(SUBHEADING_SIZE)));
            ui.label(format!("{} 次成功编译", self.build.firmware_history.len()));
            if ui
                .add_enabled_ui(!self.busy(), |ui| w::secondary(ui, "刷新"))
                .inner
                .clicked()
            {
                self.refresh_firmware_history();
                self.restore_matching_firmware();
            }
            if w::secondary(ui, "复制目录").clicked() {
                ui.ctx()
                    .copy_text(rtstore::firmware::directory().display().to_string());
            }
        });
        if let Some(error) = &self.build.firmware_history_error {
            ui.colored_label(warn(ui.ctx()), "部分历史读取失败")
                .on_hover_text(error);
        }
        let fingerprint = rtstore::firmware::fingerprint(&self.configuration.project);
        let records = self.build.firmware_history.clone();
        gui::ScrollArea::vertical()
            .id_salt("firmware-history")
            .max_height(240.0)
            .show(ui, |ui| {
                for record in &records {
                    let available = record
                        .hex(&rtstore::firmware::directory())
                        .is_ok_and(|path| path.is_file());
                    let selected = self
                        .build
                        .flash
                        .history
                        .as_ref()
                        .is_some_and(|r| r.id == record.id);
                    let date = chrono::DateTime::parse_from_rfc3339(&record.compiled_at)
                        .map(|date| {
                            date.with_timezone(&chrono::Local)
                                .format("%Y-%m-%d %H:%M:%S")
                                .to_string()
                        })
                        .unwrap_or_else(|_| "时间未知".into());
                    w::toolbar(ui, 540.0, |ui, region| match region {
                        w::ToolbarRegion::Controls => {
                            ui.label(RichText::new(&date).monospace().size(12.0));
                            ui.add(gui::Label::new(&record.name).truncate())
                                .on_hover_text(format!(
                                    "构建：{}\n校验：{}",
                                    record.build_id, record.sha256
                                ));
                            if !available {
                                w::pill(ui, "文件缺失", warn(ui.ctx()));
                            } else if record.fingerprint.as_deref() == Some(fingerprint.as_str()) {
                                w::pill(ui, "配置一致", success(ui.ctx()));
                            }
                        }
                        w::ToolbarRegion::Actions => {
                            if ui
                                .add_enabled_ui(available && !self.busy(), |ui| {
                                    w::secondary(
                                        ui,
                                        if selected {
                                            "已选择"
                                        } else {
                                            "选择烧录"
                                        },
                                    )
                                })
                                .inner
                                .clicked()
                            {
                                self.select_firmware_record(record);
                            }
                        }
                    });
                }
            });
    }
}
