use super::{Action, Workbench};
use crate::{
    gui::{self, Ui},
    navigation::{ConfigPage, Mode, nav_groups, page_for_issue},
    theme::*,
    widgets as w,
};
use rtcore::*;
use std::collections::HashMap;
impl Workbench {
    pub(super) fn toolbar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let theme = ui.native.theme();
        ui.container(
            rtui::Style::row()
                .w_fill()
                .h(48)
                .px(10)
                .gap(8)
                .items_center()
                .bg(theme.surface)
                .border(1, theme.border)
                .rounded(8),
            false,
            |ui| {
                if w::icon_action(ui, rtui::IconName::PanelLeft, "切换侧栏", w::Tone::Ghost)
                    .clicked()
                {
                    self.toggle_sidebar();
                }
                ui.native
                    .column()
                    .w(1)
                    .h(20)
                    .bg(theme.border)
                    .children(|_| {});
                ui.container(rtui::Style::column().w(112), false, |ui| self.main_menu(ui));
                ui.native
                    .text(&self.configuration.project.name)
                    .text_size(12)
                    .muted()
                    .truncate()
                    .w_fill();
                {
                    let compact = ui.available_width() < 1100.0;
                    let id = ui.id.with("device-connection");
                    let context = ui.ctx().clone();
                    ui.native.key(id, |native| {
                        native.row().gap(8).items_center().children(|native| {
                            self.connection_controls(
                                &mut Ui {
                                    native,
                                    ctx: context,
                                    id,
                                },
                                compact,
                            );
                        });
                    });
                }
                ui.native
                    .column()
                    .w(1)
                    .h(20)
                    .bg(theme.border)
                    .children(|_| {});
                w::icon_menu(ui, rtui::IconName::Palette, "外观", |ui| {
                    self.appearance_menu(ui)
                });
                w::icon_menu(ui, rtui::IconName::Grid, "窗口", |ui| {
                    self.window_menu(ui)
                });
                w::icon_menu(ui, rtui::IconName::Info, "帮助", |ui| {
                    ui.container(rtui::Style::column().w(260).gap(4), false, |ui| {
                        ui.container(rtui::Style::row().w_fill().p(10).gap(8).items_center(), false, |ui| {
                            ui.native.text("ABD-FOC").font_semibold();
                            ui.native.spacer();
                            ui.native.text(format!("v{}", crate::updates::manifest::CURRENT_VERSION)).text_size(12).muted();
                        });
                        ui.separator();
                        self.app_update_menu(ui, &ctx);
                        self.recording_menu(ui);
                    });

                });
                let now = self.started.elapsed().as_secs_f64();
                match self.mode {
                    Mode::Configure => self.notifications.bell(ui, now),
                    Mode::Operate => self.runtime_notifications.bell(ui, now),
                    Mode::Simulate => self.simulation_notifications.bell(ui, now),
                }
            },
        );
    }
    pub(super) fn mode_navigation(&mut self, ui: &mut Ui, compact: bool) {
        let before = self.mode;
        ui.container(rtui::Style::column().w_fill().p(8).gap(2), false, |ui| {
            for (mode, label, icon) in [
                (Mode::Configure, "配置", rtui::IconName::Settings),
                (Mode::Operate, "运行", rtui::IconName::Monitor),
            ] {
                ui.native
                    .sidebar_item(&mut self.mode, mode, label)
                    .icon(icon)
                    .h(34)
                    .text_size(14)
                    .font_semibold()
                    .when(compact, |item| item.icon_only().tooltip(label))
                    .response();
            }
        });
        if self.mode != before {
            ui.native.request_repaint();
        }
    }
    fn connection_controls(&mut self, ui: &mut Ui, compact: bool) {
        if compact {
            let response = ui
                .native
                .button("设备连接")
                .icon(rtui::IconName::Link)
                .w(104)
                .h(32)
                .response();
            let trigger = gui::Response::new(response, ui.ctx());
            let ctx = ui.ctx().clone();
            let id = ui.id().with(trigger.id);
            ui.native
                .dropdown_menu(&trigger.native)
                .align(rtui::Align::End)
                .w(232)
                .children(|native| {
                    let ui = &mut Ui { native, ctx, id };
                    self.transport_menu(ui);
                    ui.native.menu_separator();
                    self.runtime_connection_menu(ui);
                });
        } else {
            self.transport_selector(ui);
            self.runtime_connection_toolbar(ui);
        }
    }
    fn main_menu(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let context = ctx.clone();
        let id = ui.id().with("main-menu");
        ui.native.menu_bar().inline().children(|native| {
            for (title, menu) in [("工程", 0), ("构建", 1)] {
                native.menu(title).children(|native| {
                    let ui = &mut Ui {
                        native,
                        ctx: context.clone(),
                        id: id.with(menu),
                    };
                    if menu == 0 {
                        self.file_menu(ui, &ctx);
                    } else {
                        self.build_menu(ui, &ctx);
                    }
                });
            }
        });
    }
    pub(super) fn transport_selector(&mut self, ui: &mut gui::Ui) {
        let capabilities = rtlink::capabilities();
        let options: Vec<_> = capabilities.iter().map(|c| (c.kind, c.name)).collect();
        let mut selected = self.runtime.transport;
        ui.add_enabled_ui(
            !self.connected() && !self.runtime.ethercat.snapshot.connected && !self.busy(),
            |ui| w::segmented(ui, &mut selected, &options),
        )
        .response
        .on_disabled_hover_text("断开设备后可切换通信方式。");
        self.change_runtime_transport(selected);
    }

    pub(super) fn transport_menu(&mut self, ui: &mut gui::Ui) {
        let enabled =
            !self.connected() && !self.runtime.ethercat.snapshot.connected && !self.busy();
        let mut selected = self.runtime.transport;
        ui.native.menu_label("通信方式");
        for capability in rtlink::capabilities() {
            let response = ui
                .native
                .menu_item(capability.name)
                .selected(selected == capability.kind)
                .disabled(!enabled)
                .response();
            if !enabled {
                ui.native.tooltip(&response, "断开设备后可切换通信方式。");
            }
            if response.clicked() {
                selected = capability.kind;
            }
        }
        self.change_runtime_transport(selected);
    }

    fn file_menu(&mut self, ui: &mut gui::Ui, ctx: &gui::Context) {
        let idle = !self.busy();
        if w::menu_item(ui, rtcore::tr!("project.new"), idle) {
            self.request_action(Action::New, ctx);
        }
        if w::menu_item(ui, rtcore::tr!("project.open"), idle) {
            self.request_action(Action::Open, ctx);
        }
        ui.separator();
        if w::menu_item(ui, rtcore::tr!("project.save"), !self.busy()) {
            self.save(ctx);
        }
    }

    fn build_menu(&mut self, ui: &mut gui::Ui, ctx: &gui::Context) {
        let idle = !self.busy();
        let errors = self.error_count();
        if w::menu_item(ui, rtcore::tr!("build.recheck"), true) {
            self.configuration.issues = validate(&self.configuration.project);
            let errors = self.error_count();
            self.message(
                rtcore::tr!("build.checks_completed", errors = errors),
                errors > 0,
            );
        }
        if w::menu_item(ui, rtcore::tr!("build.export_bundle"), idle && errors == 0) {
            self.export_bundle(ctx);
        }
        ui.separator();
        if w::menu_item(ui, rtcore::tr!("build.generate_firmware"), idle) {
            self.start_firmware_build(ctx, true);
        }
        if w::menu_item(ui, rtcore::tr!("build.compile_firmware"), idle) {
            self.start_firmware_build(ctx, false);
        }
        if w::menu_item(ui, rtcore::tr!("operation.flash_firmware"), true) {
            self.goto_page(ConfigPage::Build);
        }
    }

    fn appearance_menu(&mut self, ui: &mut Ui) {
        for (theme, title) in [
            (gui::ThemePreference::System, "跟随系统"),
            (gui::ThemePreference::Light, "浅色"),
            (gui::ThemePreference::Dark, "深色"),
        ] {
            ui.selectable_value(&mut self.theme, theme, title);
        }
        ui.separator();
        for (locale, title) in [("zh-CN", "简体中文"), ("en-US", "English")] {
            if w::menu_item(ui, title, true) {
                rtcore::i18n::set_locale(locale);
                let _ = rtstore::save_ui_locale(locale);
            }
        }
    }
    pub(super) fn status_bar(&mut self, ui: &mut Ui) {
        let p = palette(ui.ctx());
        ui.container(
            rtui::Style::row()
                .w_fill()
                .h(28)
                .px(12)
                .gap(8)
                .items_center()
                .bg(gui::color(p.surface))
                .border(1, ui.native.theme().border)
                .rounded(8),
            false,
            |ui| {
                if self.mode == Mode::Configure {
                    let count = self.error_count();
                    if count > 0 {
                        let response = ui
                            .native
                            .button(format!("{count} 项需要修正"))
                            .outline()
                            .small()
                            .response();
                        ui.native.highlight(&response, gui::color(p.danger));
                        if response.clicked() {
                            self.goto_page(ConfigPage::Overview);
                        }
                    }
                    if self.configuration.dirty {
                        w::pill(ui, "未保存", p.accent);
                    }
                } else {
                    let ctx = ui.ctx().clone();
                    self.runtime_connection_status(ui, &ctx);
                }
                if let Some(title) = self.jobs.title(self.mode) {
                    ui.label(title);
                }
                if let Some(progress) = self.jobs.progress() {
                    ui.label(format!("{:.0}%", progress.fraction() * 100.0));
                }
                ui.native.spacer();
                ui.container(rtui::Style::row().w(76).justify_end(), false, |ui| {
                    ui.native
                        .text(format!("{:.1} FPS", self.frame_rate.fps().unwrap_or(0.0)))
                        .text_size(12)
                        .muted();
                });
            },
        );
    }
    pub(super) fn configuration_content(&mut self, ui: &mut Ui) {
        w::begin_outline(ui.ctx(), (self.mode, self.page));
        let ctx = ui.ctx().clone();
        let anchor = w::outline_entry(ui, ("page", self.page), self.page.title());
        w::outline_children(ui, anchor, |ui| self.configuration_view(ui, &ctx));
    }
    pub(super) fn config_nav(&mut self, ui: &mut Ui) {
        let counts = self.page_issue_counts();
        ui.scroll_spaced("configuration-pages", None, 2.0, |ui| {
            for (title, pages) in nav_groups() {
                if matches!(
                    pages.first(),
                    Some(ConfigPage::Module(_) | ConfigPage::Actuator)
                ) {
                    ui.add_space(8.0);
                    ui.native
                        .text(if pages.first() == Some(&ConfigPage::Actuator) {
                            "硬件"
                        } else {
                            title
                        })
                        .text_size(12)
                        .muted();
                }
                for page in pages {
                    let count = counts.get(&page).copied().unwrap_or(0);
                    if w::nav_item(ui, page.title(), self.page == page, count, page.icon())
                        .on_hover_text(page.description())
                        .clicked()
                    {
                        self.page = page;
                    }
                }
            }
        });
    }
    fn page_issue_counts(&self) -> HashMap<ConfigPage, usize> {
        let mut counts = HashMap::new();
        for issue in self
            .configuration
            .issues
            .iter()
            .filter(|issue| issue.severity == Severity::Error)
        {
            *counts
                .entry(page_for_issue(issue.section, issue.field))
                .or_insert(0) += 1;
        }
        counts
    }

    pub(super) fn dialogs(&mut self, ui: &mut Ui) {
        self.app_update_window(ui);
        if self.mode == Mode::Operate {
            self.waveform_settings_window(ui);
        }
        if self.pending.is_some() {
            self.confirmation(ui);
        }
    }
    fn confirmation(&mut self, ui: &mut Ui) {
        let Some(action) = self.pending else {
            return;
        };
        let ctx = ui.ctx().clone();
        let mut choice = None;
        let close = w::dialog_with_actions(
            ui,
            "unsaved-project",
            "工程尚未保存",
            460.0,
            |ui| {
                ui.label("是否保存当前工程的修改？");
            },
            |ui| {
                if w::secondary(ui, "取消").clicked() {
                    choice = Some(2);
                }
                if w::secondary(ui, "不保存").clicked() {
                    choice = Some(1);
                }
                if w::primary(ui, "保存并继续").clicked() {
                    choice = Some(0);
                }
            },
        );
        if close {
            choice = Some(2);
        }
        if choice.is_some() {
            ui.native.close_dialog(gui::Id::new("unsaved-project"));
            ui.data_mut(|d| d.remove::<bool>(gui::Id::new("unsaved-project").with("dialog-open")));
        }
        match choice {
            Some(0) => {
                self.pending = None;
                self.after_save = Some(action);
                self.save(&ctx);
            }
            Some(1) => {
                self.pending = None;
                self.perform(action, &ctx);
            }
            Some(2) => self.pending = None,
            _ => {}
        }
    }
}
impl Workbench {
    pub fn goto_page(&mut self, page: ConfigPage) {
        self.mode = Mode::Configure;
        self.page = page;
    }

    pub fn goto_section(&mut self, section: Section) {
        match section {
            Section::Debug | Section::Scope => self.mode = Mode::Operate,
            _ => self.goto_page(page_for_issue(section, "")),
        }
    }

    pub fn goto_issue(&mut self, issue: &Issue) {
        self.goto_page(page_for_issue(issue.section, issue.field));
    }
}
