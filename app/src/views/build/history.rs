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
                                .text("暂无固件编译记录, 编译成功后将自动归档")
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
                            let can_select = available && !self.busy();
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
                                .min_h(36)
                                .px(10)
                                .py(4)
                                .gap(10)
                                .items_center()
                                .rounded(6)
                                .bg(if selected {
                                    theme.accent.alpha(0.12)
                                } else {
                                    theme.surface
                                })
                                .border(
                                    1,
                                    if selected {
                                        theme.accent.alpha(0.55)
                                    } else {
                                        theme.border.alpha(0.65)
                                    },
                                );
                            let tip = format!("构建: {}\n校验: {}", record.build_id, record.sha256);
                            let ctx = ui.ctx().clone();
                            let row_id = ui.id().with(&record.id);
                            let warn_color = warn(&ctx);
                            let ok_color = success(&ctx);
                            let clicked = ui.native.key(&record.id, |native| {
                                let (_, resp) = native
                                    .container(row_style)
                                    .interactive()
                                    .disabled(!can_select)
                                    .children_with_response(|native| {
                                        let mut child_ui = gui::Ui {
                                            ctx: ctx.clone(),
                                            id: row_id,
                                            native,
                                        };
                                        child_ui
                                            .native
                                            .text(if selected { "●" } else { "○" })
                                            .text_size(11)
                                            .text_color(if selected {
                                                theme.accent
                                            } else {
                                                theme.muted_foreground.alpha(0.45)
                                            });
                                        child_ui.native.text(&date).mono().text_size(12).muted();
                                        child_ui
                                            .native
                                            .text(&record.name)
                                            .font_semibold()
                                            .text_size(13)
                                            .truncate()
                                            .text_color(if selected {
                                                theme.accent
                                            } else {
                                                theme.foreground
                                            });
                                        if !short_sha.is_empty() {
                                            child_ui
                                                .native
                                                .text(format!("#{short_sha}"))
                                                .mono()
                                                .text_size(11)
                                                .muted();
                                        }
                                        child_ui.native.spacer();
                                        if !available {
                                            w::pill(&mut child_ui, "文件缺失", warn_color);
                                        } else if record.fingerprint.as_deref()
                                            == Some(fingerprint.as_str())
                                        {
                                            w::pill(&mut child_ui, "配置一致", ok_color);
                                        }
                                    });
                                native.tooltip(&resp, tip);
                                resp.clicked()
                            });
                            if can_select && clicked {
                                self.select_firmware_record(record);
                            }
                        }
                    });
            },
        );
    }
}
