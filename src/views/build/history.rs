use crate::gui::{self, RichText};
use crate::{app::Workbench, theme::*, widgets as w};

impl Workbench {
    pub(super) fn firmware_history_panel(&mut self, ui: &mut gui::Ui) {
        let theme = ui.native.theme();
        ui.container(
            crate::toolkit::Style::row()
                .w_fill()
                .gap(8)
                .items_center()
                .flex_wrap(),
            false,
            |ui| {
                ui.label(RichText::new("固件历史").font(heading_font(SUBHEADING_SIZE)));
                ui.native
                    .text(format!("{} 次成功编译", self.build.firmware_history.len()))
                    .text_size(12)
                    .muted();
                ui.native.spacer();
                if ui
                    .add_enabled_ui(!self.busy(), |ui| w::small(ui, "刷新", w::Tone::Secondary))
                    .inner
                    .clicked()
                {
                    self.refresh_firmware_history();
                    self.restore_matching_firmware();
                }
                if w::small(ui, "复制目录", w::Tone::Secondary).clicked() {
                    ui.ctx()
                        .copy_text(crate::store::firmware::directory().display().to_string());
                }
            },
        );
        if let Some(error) = &self.build.firmware_history_error {
            ui.colored_label(warn(ui.ctx()), "部分历史读取失败")
                .on_hover_text(error);
        }
        let fingerprint = crate::store::firmware::fingerprint(&self.configuration.project);
        let records = self.build.firmware_history.clone();
        ui.container(
            crate::toolkit::Style::column()
                .w_fill()
                .p(6)
                .bg(theme.muted.alpha(0.35))
                .border(1, theme.border)
                .rounded(8),
            false,
            |ui| {
                if records.is_empty() {
                    ui.container(
                        crate::toolkit::Style::row()
                            .w_fill()
                            .py(18)
                            .justify_center()
                            .items_center(),
                        false,
                        |ui| {
                            ui.native
                                .text("暂无固件编译记录，编译成功后将自动归档")
                                .text_size(12)
                                .muted();
                        },
                    );
                    return;
                }
                gui::ScrollArea::vertical()
                    .id_salt("firmware-history")
                    .max_height(224.0)
                    .spacing(4.0)
                    .show(ui, |ui| {
                        for record in &records {
                            let available = record
                                .hex(&crate::store::firmware::directory())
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
                            let short_sha: String = record.sha256.chars().take(8).collect();
                            let row_style = crate::toolkit::Style::row()
                                .w_fill()
                                .min_h(38)
                                .px(10)
                                .py(4)
                                .gap(10)
                                .items_center()
                                .rounded(6)
                                .bg(if selected {
                                    theme.accent.alpha(0.10)
                                } else {
                                    theme.surface
                                })
                                .border(
                                    1,
                                    if selected {
                                        theme.accent.alpha(0.45)
                                    } else {
                                        theme.border.alpha(0.65)
                                    },
                                );
                            ui.container(row_style, false, |ui| {
                                ui.native.text(&date).mono().text_size(12).muted();
                                ui.native
                                    .text(&record.name)
                                    .font_semibold()
                                    .text_size(13)
                                    .truncate()
                                    .tooltip(format!(
                                        "构建：{}\n校验：{}",
                                        record.build_id, record.sha256
                                    ));
                                if !short_sha.is_empty() {
                                    ui.native
                                        .text(format!("#{short_sha}"))
                                        .mono()
                                        .text_size(11)
                                        .muted();
                                }
                                if !available {
                                    w::pill(ui, "文件缺失", warn(ui.ctx()));
                                } else if record.fingerprint.as_deref()
                                    == Some(fingerprint.as_str())
                                {
                                    w::pill(ui, "配置一致", success(ui.ctx()));
                                }
                                ui.native.spacer();
                                if ui
                                    .add_enabled_ui(available && !self.busy(), |ui| {
                                        w::small(
                                            ui,
                                            if selected { "已选择" } else { "选择烧录" },
                                            if selected {
                                                w::Tone::Primary
                                            } else {
                                                w::Tone::Secondary
                                            },
                                        )
                                    })
                                    .inner
                                    .clicked()
                                {
                                    self.select_firmware_record(record);
                                }
                            });
                        }
                    });
            },
        );
    }
}
