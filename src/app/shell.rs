use super::{Action, Workbench};
use crate::{
    navigation::{ConfigPage, Mode, nav_groups, page_for_issue},
    theme::*,
    widgets::{self as w, Tone},
};
use eframe::egui::{self, RichText};
use rtcore::*;
use std::collections::HashMap;

impl Workbench {
    pub(super) fn toolbar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("toolbar")
            .exact_height(TOOLBAR_HEIGHT)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(surface(ctx))
                    .inner_margin(egui::Margin::symmetric(16, 0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(RichText::new("ABD-FOC").size(14.0).strong().color(ink(ctx)));
                    ui.add_space(SPACE_MD);
                    ui.push_id("workspace-mode", |ui| {
                        w::segmented(
                            ui,
                            &mut self.mode,
                            &[
                                (Mode::Configure, rtcore::tr!("nav.configuration")),
                                (Mode::Operate, rtcore::tr!("nav.operation")),
                                (Mode::Simulate, "仿真"),
                            ],
                        );
                    });
                    ui.add_space(SPACE_MD);
                    if self.mode == Mode::Configure {
                        w::menu(ui, rtcore::tr!("nav.project"), Tone::Ghost, |ui| {
                            self.file_menu(ui, ctx)
                        });
                        w::menu(ui, rtcore::tr!("project.build"), Tone::Ghost, |ui| {
                            self.build_menu(ui, ctx)
                        });
                    }
                    w::menu(ui, rtcore::tr!("settings.appearance"), Tone::Ghost, |ui| {
                        self.appearance_menu(ui, ctx)
                    });
                    w::menu(ui, "窗口", Tone::Ghost, |ui| self.window_menu(ui));
                    if self.mode == Mode::Simulate {
                        self.simulation_toolbar(ui);
                    }
                    if self.mode == Mode::Operate
                        || (self.mode == Mode::Configure && self.page == ConfigPage::Parameters)
                    {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if self.transport != rtlink::TransportKind::CanFd {
                                self.runtime_connection_toolbar(ui);
                                ui.add_space(SPACE_SM);
                            }
                            self.transport_selector(ui);
                        });
                    }
                });
            });
    }

    fn transport_selector(&mut self, ui: &mut egui::Ui) {
        let capabilities = rtlink::capabilities();
        let options: Vec<_> = capabilities.iter().map(|c| (c.kind, c.name)).collect();
        let old = self.transport;
        ui.add_enabled_ui(
            !self.connected() && !self.ethercat.snapshot.connected && !self.busy(),
            |ui| w::segmented(ui, &mut self.transport, &options),
        )
        .response
        .on_disabled_hover_text("断开设备后可切换通信方式。");
        if old != self.transport {
            if old == rtlink::TransportKind::Ethercat
                || self.transport == rtlink::TransportKind::Ethercat
            {
                std::mem::swap(&mut self.history, &mut self.ethercat_history);
            }
            self.scope.clear();
            self.frozen = None;
            self.scope_view.reset_data();
            self.history.live();
            self.select_runtime_transport();
        }
    }

    fn file_menu(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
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

    fn build_menu(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let idle = !self.busy();
        let errors = self.error_count();
        if w::menu_item(ui, rtcore::tr!("build.recheck"), true) {
            self.issues = validate(&self.project);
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

    fn appearance_menu(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        for (preference, label) in [
            (
                egui::ThemePreference::System,
                rtcore::tr!("settings.theme_system"),
            ),
            (
                egui::ThemePreference::Light,
                rtcore::tr!("settings.theme_light"),
            ),
            (
                egui::ThemePreference::Dark,
                rtcore::tr!("settings.theme_dark"),
            ),
        ] {
            let mark = if self.theme == preference {
                "•  "
            } else {
                "    "
            };
            if w::menu_item(ui, &format!("{mark}{label}"), true) {
                self.theme = preference;
                ctx.set_theme(preference);
            }
        }
    }

    pub(super) fn status_bar(&mut self, ctx: &egui::Context) {
        let now = self.started.elapsed().as_secs_f64();
        egui::TopBottomPanel::bottom("status-bar")
            .exact_height(STATUS_HEIGHT)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(surface(ctx))
                    .inner_margin(egui::Margin::symmetric(16, 0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    if (self.mode == Mode::Operate
                        || (self.mode == Mode::Configure && self.page == ConfigPage::Parameters))
                        && self.transport != rtlink::TransportKind::CanFd
                    {
                        self.runtime_connection_status(ui, ctx);
                        ui.add_space(SPACE_SM);
                    }
                    if let Some(title) = self.jobs.title(self.mode) {
                        ui.spinner();
                        ui.add(
                            egui::Label::new(
                                RichText::new(rtcore::tr!("status.running", title = title))
                                    .size(SMALL_SIZE),
                            )
                            .truncate(),
                        );
                        if let Some(progress) = self.jobs.progress() {
                            ui.add(
                                egui::ProgressBar::new(progress.fraction().clamp(0.0, 1.0))
                                    .desired_width(140.0)
                                    .show_percentage(),
                            );
                        }
                    }
                    if self.mode == Mode::Configure {
                        let errors = self.error_count();
                        if errors > 0
                            && w::small(
                                ui,
                                &rtcore::tr!("workbench.issues_to_fix", errors = errors),
                                Tone::Danger,
                            )
                            .clicked()
                        {
                            self.goto_page(ConfigPage::Overview);
                        }
                        if self.dirty || self.path.is_none() {
                            w::pill(ui, rtcore::tr!("status.unsaved"), warn(ctx));
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.mode == Mode::Configure {
                            self.notifications.status_line(ui, now);
                        } else if self.mode == Mode::Simulate {
                            self.simulation_notifications.status_line(ui, now);
                        } else {
                            self.runtime_notifications.status_line(ui, now);
                        }
                    });
                });
            });
    }

    pub(super) fn configure_view(&mut self, ctx: &egui::Context) {
        self.workspace_view(ctx);
    }

    pub(super) fn configuration_content(&mut self, ui: &mut egui::Ui) {
        w::begin_outline(ui.ctx(), (self.mode, self.page));
        let ctx = ui.ctx().clone();
        ui.vertical(|ui| {
            if self.page != ConfigPage::Build {
                ui.set_width(ui.available_width().min(FORM_MAX_WIDTH));
            }
            w::page_header(ui, self.page.title(), self.page.description());
            ui.add_space(SPACE_LG);
            self.configuration_view(ui, &ctx);
        });
    }

    pub(super) fn config_nav(&mut self, ui: &mut egui::Ui) {
        let counts = self.page_issue_counts();
        ui.label(
            RichText::new(self.project.name.as_str())
                .size(14.0)
                .strong()
                .color(ink(ui.ctx())),
        );
        ui.add_space(SPACE_LG);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for page in [
                    ConfigPage::Overview,
                    ConfigPage::Actuator,
                    ConfigPage::Driver,
                    ConfigPage::Build,
                    ConfigPage::Parameters,
                ] {
                    let badge = counts.get(&page).copied().unwrap_or(0);
                    if w::nav_item(ui, page.title(), self.page == page, badge) {
                        self.page = page;
                    }
                }
                ui.add_space(SPACE_XL);
                let page_changed = ui.ctx().data_mut(|data| {
                    let id = egui::Id::new("advanced-navigation-page");
                    let changed = data.get_temp::<ConfigPage>(id) != Some(self.page);
                    data.insert_temp(id, self.page);
                    changed
                });
                crate::widgets::Disclosure::new("高级配置")
                    .open(
                        (page_changed && matches!(self.page, ConfigPage::Module(_)))
                            .then_some(true),
                    )
                    .show(ui, |ui| {
                        for (title, pages) in nav_groups().into_iter().filter(|(_, pages)| {
                            pages
                                .iter()
                                .any(|page| matches!(page, ConfigPage::Module(_)))
                        }) {
                            ui.add_space(8.0);
                            ui.label(RichText::new(title).size(SMALL_SIZE).color(muted(ui.ctx())));
                            ui.add_space(SPACE_XS);
                            for page in pages {
                                let badge = counts.get(&page).copied().unwrap_or(0);
                                if w::nav_item(ui, page.title(), self.page == page, badge) {
                                    self.page = page;
                                }
                            }
                        }
                    });
            });
    }

    fn page_issue_counts(&self) -> HashMap<ConfigPage, usize> {
        let mut counts = HashMap::new();
        for issue in self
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

    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        if self.pending.is_some() {
            self.confirmation(ctx);
        }
    }

    fn confirmation(&mut self, ctx: &egui::Context) {
        let Some(action) = self.pending else {
            return;
        };
        let mut choice = None;
        let close = w::dialog(
            ctx,
            "unsaved-project",
            rtcore::tr!("project.unsaved_title"),
            460.0,
            |ui| {
                ui.label(rtcore::tr!("project.unsaved_body"));
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    if w::primary(ui, rtcore::tr!("project.save_and_continue")).clicked() {
                        choice = Some(0);
                    }
                    if w::secondary(ui, rtcore::tr!("project.discard")).clicked() {
                        choice = Some(1);
                    }
                    if w::secondary(ui, rtcore::tr!("common.cancel")).clicked() {
                        choice = Some(2);
                    }
                });
            },
        );
        if close {
            choice = Some(2);
        }
        match choice {
            Some(0) => {
                self.pending = None;
                self.after_save = Some(action);
                self.save(ctx);
            }
            Some(1) => {
                self.pending = None;
                self.perform(action, ctx);
            }
            Some(2) => self.pending = None,
            _ => {}
        }
    }
}
