use crate::navigation::{ConfigPage, Mode};
use crate::{
    app::{Action, Workbench},
    theme::*,
    widgets::{self as w, Tone},
};
use eframe::egui::{self, RichText};
use rtcore::*;

impl Workbench {
    pub fn project_overview(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let idle = !self.busy();
        w::card(ui, "从这里开始", "", |ui| {
            for (number, title, hint, page) in [
                (
                    "01",
                    "选择电机",
                    "核对电流、转速和编码器。",
                    Some(ConfigPage::Actuator),
                ),
                (
                    "02",
                    "选择驱动板",
                    "核对供电和接线。",
                    Some(ConfigPage::Driver),
                ),
                (
                    "03",
                    "编译与烧录",
                    "编译固件并写入设备。",
                    Some(ConfigPage::Build),
                ),
                ("04", "运行调试", "连接 → 校准 → 启用输出", None),
            ] {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(number)
                            .monospace()
                            .size(18.0)
                            .color(accent(ctx)),
                    );
                    ui.label(RichText::new(title).strong()).on_hover_text(hint);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if w::small(ui, "前往", Tone::Secondary).clicked() {
                            if let Some(page) = page {
                                self.goto_page(page);
                            } else {
                                self.mode = Mode::Operate;
                            }
                        }
                    });
                });
                ui.add_space(10.0);
            }
        });
        ui.add_space(12.0);
        w::card(ui, rtcore::tr!("project.info"), "", |ui| {
            ui.add_enabled_ui(idle, |ui| {
                w::grid(ui, "project-information", |ui| {
                    w::text(ui, rtcore::tr!("project.name"), &mut self.project.name);
                    w::readonly(
                        ui,
                        rtcore::tr!("device.actuator"),
                        self.project.motor.name.clone(),
                    );
                    w::readonly(
                        ui,
                        rtcore::tr!("device.driver"),
                        self.project.target.preset.label(),
                    );
                });
            });
            ui.add_space(10.0);
            w::toolbar(ui, 440.0, |ui, region| match region {
                w::ToolbarRegion::Controls => {
                    ui.add_enabled_ui(idle, |ui| {
                        if w::secondary(ui, rtcore::tr!("project.new")).clicked() {
                            self.request_action(Action::New, ctx);
                        }
                        if w::secondary(ui, rtcore::tr!("project.open")).clicked() {
                            self.request_action(Action::Open, ctx);
                        }
                    });
                }
                w::ToolbarRegion::Actions => {
                    ui.add_enabled_ui(!self.busy(), |ui| {
                        let tone = if self.dirty {
                            Tone::Primary
                        } else {
                            Tone::Secondary
                        };
                        if w::button(ui, rtcore::tr!("project.save"), tone).clicked() {
                            self.save(ctx);
                        }
                    });
                }
            });
            if let Some(path) = &self.path {
                ui.add_space(6.0);
                ui.label(
                    RichText::new(path.display().to_string())
                        .size(12.0)
                        .color(muted(ctx)),
                );
            }
        });
        ui.add_space(12.0);
        w::card(ui, rtcore::tr!("project.checks"), "", |ui| {
            let errors = self.error_count();
            if errors == 0 {
                w::note(
                    ui,
                    rtcore::tr!("workbench.basic_checks_passed"),
                    success(ctx),
                );
            } else {
                w::note(
                    ui,
                    &rtcore::tr!("workbench.issues_to_fix", errors = errors),
                    error(ctx),
                );
                if w::secondary(ui, "定位第一个问题").clicked()
                    && let Some(issue) = self
                        .issues
                        .iter()
                        .find(|issue| issue.severity == Severity::Error)
                        .cloned()
                {
                    self.goto_issue(&issue);
                }
            }
            if !self.issues.is_empty() {
                ui.add_space(8.0);
                self.issue_list(ui);
            }
        });
    }

    pub fn issue_list(&mut self, ui: &mut egui::Ui) {
        let issues = self.issues.clone();
        for issue in &issues {
            egui::Frame::new()
                .fill(inset(ui.ctx()))
                .corner_radius(RADIUS)
                .inner_margin(egui::Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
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
                    ui.add(egui::Label::new(RichText::new(&issue.message).size(13.0)).wrap());
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if w::small(ui, rtcore::tr!("workbench.go_to_issue"), Tone::Secondary)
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
