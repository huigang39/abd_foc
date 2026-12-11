use crate::gui::{self, RichText};
use crate::navigation::{ConfigModule, ConfigPage, Mode};
use crate::{
    app::{Action, Workbench},
    theme::*,
    widgets::{self as w, Tone},
};
use abd_core::*;

impl Workbench {
    pub fn project_overview(&mut self, ui: &mut gui::Ui, ctx: &gui::Context) {
        let idle = !self.busy();
        let mut project_action = None;
        let mut hardware_page = None;
        w::card_with_actions(ui, abd_core::tr!("project.info"), "", |ui| {
            ui.add_enabled_ui(idle, |ui| {
                if w::action(ui, crate::toolkit::IconName::FilePlus, abd_core::tr!("project.new"), Tone::Ghost).clicked() {
                    project_action = Some(Action::New);
                }
                if w::action(ui, crate::toolkit::IconName::FolderOpen, abd_core::tr!("project.open"), Tone::Ghost).clicked() {
                    project_action = Some(Action::Open);
                }
            });
        }, |ui| {
            ui.add_enabled_ui(idle, |ui| {
                let modified = super::form::saved(ui)["name"] != self.configuration.project.name;
                let theme = ui.native.theme();
                let columns = ((ui.available_width() + 16.0) / 256.0).floor().clamp(1.0, 3.0) as u32;
                let (actuator_name, board_name) =
                    if let Some(cfg) = &self.configuration.project.configuration {
                        let act = abd_core::configuration::string(&cfg.selected("actuator")["name"]).trim();
                        let drv = abd_core::configuration::string(&cfg.selected("driver")["name"]).trim();
                        let act_label = if !act.is_empty() {
                            act.to_owned()
                        } else {
                            self.configuration.project.motor.name.clone()
                        };
                        let drv_label = if !drv.is_empty() {
                            drv.to_owned()
                        } else {
                            let board = abd_core::configuration::string(&cfg.0["target"]["board"]).trim();
                            let mcu = abd_core::configuration::string(&cfg.0["target"]["mcu"]).trim();
                            if !board.is_empty() {
                                board.to_owned()
                            } else if !mcu.is_empty() {
                                mcu.to_owned()
                            } else {
                                self.configuration.project.target.preset.label().to_owned()
                            }
                        };
                        (act_label, drv_label)
                    } else {
                        (
                            self.configuration.project.motor.name.clone(),
                            self.configuration.project.target.preset.label().to_owned(),
                        )
                    };
                ui.native.grid_cols(columns).w_fill().gap(12).children(|native| {
                    native.column().w_fill().gap(6).children(|native| {
                        native.text(abd_core::tr!("project.name")).text_size(13)
                            .text_color(if modified { theme.accent } else { theme.muted_foreground });
                        native.text_input(&mut self.configuration.project.name).w_fill();
                    });
                    for (label, value, page) in [
                        (abd_core::tr!("device.actuator"), actuator_name.as_str(), ConfigPage::Actuator),
                        ("驱动板", board_name.as_str(), ConfigPage::Board),
                    ] {
                        native.column().w_fill().gap(6).children(|native| {
                            native.text(label).text_size(13).muted();
                            if native.button(value).w_fill().align_start().outline().truncate().icon(page.icon()).clicked() {
                                hardware_page = Some(page);
                            }
                        });
                    }
                });
            });
        });
        if let Some(action) = project_action { self.request_action(action, ctx); }
        if let Some(page) = hardware_page { self.goto_page(page); }
        w::card(ui, "配置流程", "", |ui| {
            let mut destination = None;
            let theme = ui.native.theme();
            let columns = (ui.available_width() / 232.0).floor().clamp(1.0, 3.0) as u32;
            ui.native.grid_cols(columns).gap(12).w_fill().children(|native| {
                for (group, entries) in [
                    ("硬件", [("执行器", Some(ConfigPage::Actuator)), ("驱动板", Some(ConfigPage::Board))]),
                    ("控制", [("算法", Some(ConfigPage::Module(ConfigModule::Current))), ("应用", Some(ConfigPage::Module(ConfigModule::Scheduler)))]),
                    ("交付", [("编译与烧录", Some(ConfigPage::Build)), ("运行调试", None)]),
                ] {
                    native.column().w_fill().p(10).gap(4).bg(theme.muted).rounded(6).children(|native| {
                        native.text(group).muted().text_size(12);
                        for (title, page) in entries {
                            if native.button(title).icon(page.map_or(crate::toolkit::IconName::Monitor, ConfigPage::icon))
                                .ghost().w_fill().align_start().h(34).clicked() {
                                destination = Some(page);
                            }
                        }
                    });
                }
            });
            if let Some(page) = destination {
                if let Some(page) = page {
                    self.goto_page(page);
                } else {
                    self.mode = Mode::Operate;
                }
            }
        });
        w::card(ui, abd_core::tr!("project.checks"), "", |ui| {
            let errors = self.error_count();
            if errors == 0 {
                w::note(
                    ui,
                    abd_core::tr!("workbench.basic_checks_passed"),
                    success(ctx),
                );
            } else {
                w::note(
                    ui,
                    &abd_core::tr!("workbench.issues_to_fix", errors = errors),
                    error(ctx),
                );
                if w::secondary(ui, "定位第一个问题").clicked()
                    && let Some(issue) = self
                        .configuration
                        .issues
                        .iter()
                        .find(|issue| issue.severity == Severity::Error)
                        .cloned()
                {
                    self.goto_issue(&issue);
                }
            }
            if !self.configuration.issues.is_empty() {
                w::Disclosure::new(format!("问题详情 · {}", self.configuration.issues.len()))
                    .default_open(self.configuration.issues.len() <= 5)
                    .show(ui, |ui| self.issue_list(ui));
            }
        });
    }

    pub fn issue_list(&mut self, ui: &mut gui::Ui) {
        let issues = self.configuration.issues.clone();
        for issue in &issues {
            gui::Frame::new()
                .fill(inset(ui.ctx()))
                .corner_radius(RADIUS)
                .inner_margin(gui::Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let color = if issue.severity == Severity::Error {
                            error(ui.ctx())
                        } else {
                            warn(ui.ctx())
                        };
                        w::dot(ui, color);
                        ui.label(
                            RichText::new(issue.section.title())
                                .size(12.0)
                                .color(muted(ui.ctx())),
                        );
                    });
                    ui.add(gui::Label::new(RichText::new(&issue.message).size(13.0)).wrap());
                    ui.horizontal(|ui| {
                        ui.horizontal_actions(|ui| {
                            if w::small(ui, abd_core::tr!("workbench.go_to_issue"), Tone::Secondary)
                                .clicked()
                            {
                                self.goto_issue(issue);
                            }
                        });
                    });
                });
            ui.add_space(4.0);
        }
    }
}
