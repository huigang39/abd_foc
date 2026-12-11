mod parameters;
mod scene;
mod scope;
use crate::gui;
use crate::{
    app::{
        Workbench,
        simulation::{Action, Simulation},
    },
    theme::*,
    widgets::{self as w, Tone},
};

impl Workbench {
    pub(crate) fn simulation_toolbar(&mut self, ui: &mut gui::Ui) {
        let action = toolbar(ui, &mut self.simulation);
        if let Some(action) = action {
            self.simulation.request(action, &self.configuration.project);
        }
    }
    pub(crate) fn simulation_control(&mut self, ui: &mut gui::Ui) {
        ui.horizontal(|ui| {
            ui.native
                .text(&self.configuration.project.name)
                .font_semibold()
                .w_fill()
                .truncate();
            ui.add_enabled_ui(
                !self.simulation.running && !self.simulation.pending && !self.simulation.preparing,
                |ui| {
                    w::menu(ui, "方案", Tone::Secondary, |ui| {
                        if w::menu_item(ui, "读取工程参数", true) {
                            self.simulation.load_project(&self.configuration.project);
                        }
                        if w::menu_item(ui, "打开方案", true) {
                            self.simulation.open_scenario();
                        }
                        if w::menu_item(ui, "保存方案", true) {
                            self.simulation.save_scenario();
                        }
                        ui.separator();
                        if w::menu_item(ui, "配置控制器", true) {
                            self.goto_page(crate::navigation::ConfigPage::Module(
                                crate::navigation::ConfigModule::Current,
                            ));
                        }
                    });
                },
            );
        });
        if self
            .simulation
            .config
            .firmware
            .as_ref()
            .is_some_and(|f| f.fingerprint != self.configuration.project.digest())
        {
            ui.colored_label(warn(ui.ctx()), "待更新")
                .on_hover_text("工程已变化, 下次运行会重新构建");
        }
        if let Some(error) = &self.simulation.error {
            ui.colored_label(crate::theme::error(ui.ctx()), error);
        }
        if self
            .simulation
            .active_config
            .as_ref()
            .is_some_and(|c| c != &self.simulation.config)
        {
            ui.colored_label(warn(ui.ctx()), "参数已修改")
                .on_hover_text("下次运行将新建记录并从零开始");
        }
        ui.add_enabled_ui(
            !self.simulation.running && !self.simulation.pending && !self.simulation.preparing,
            |ui| {
                parameters::draw(ui, &mut self.simulation);
            },
        );
    }
    pub(crate) fn simulation_scene(&mut self, ui: &mut gui::Ui) {
        scene::draw(ui, &mut self.simulation);
    }
    pub(crate) fn simulation_scope(&mut self, ui: &mut gui::Ui) {
        scope::draw(ui, &mut self.simulation);
    }
    pub(crate) fn simulation_statistics_header(&self, ui: &mut gui::Ui) {
        crate::views::operation::scope::plots::statistics_channel_summary(
            ui,
            self.simulation.signals.items(),
            &self.simulation.view,
        );
    }
    pub(crate) fn simulation_statistics(&mut self, ui: &mut gui::Ui) {
        scope::draw_statistics(ui, &mut self.simulation);
    }
}
fn toolbar(ui: &mut gui::Ui, sim: &mut Simulation) -> Option<Action> {
    let mut action = None;
    ui.container(crate::toolkit::Style::row().gap(8).items_center(), false, |ui| {
        if sim.running {
            w::pill(ui, "运行中", success(ui.ctx()));
        } else if sim.finished {
            w::pill(ui, "已完成", success(ui.ctx()));
        } else if sim.pending || sim.preparing {
            ui.spinner();
        } else {
            w::pill(
                ui,
                if sim.active_config.is_some() {
                    "已暂停"
                } else {
                    "就绪"
                },
                muted(ui.ctx()),
            );
        }
        let time = sim.scope.samples().back().map_or(0.0, |s| s.time);
        ui.label(gui::RichText::new(format!("{time:.6} s")).monospace())
            .on_hover_text(format!("仿真时间 · 实际 {:.2}×", sim.achieved_speed));
        ui.add_enabled_ui(!sim.running && !sim.pending && !sim.preparing, |ui| {
            gui::ComboBox::from_id_salt("sim-playback-rate")
                .width(76.0)
                .selected_text(format!("{}×", sim.speed))
                .show_ui(ui, |ui| {
                    for (v, label) in [(0.1, "0.1×"), (0.5, "0.5×"), (1.0, "1×"), (5.0, "5×")] {
                        ui.selectable_value(&mut sim.speed, v, label);
                    }
                });
        });
        ui.add_enabled_ui(!sim.pending && !sim.preparing, |ui| {
            ui.add_enabled_ui(!sim.running, |ui| {
                if w::action(ui, crate::toolkit::IconName::RotateCcw, "重置", Tone::Ghost)
                    .on_hover_text("应用当前参数, 从零建立新的记录")
                    .clicked()
                {
                    action = Some(Action::Reset);
                }
                if w::action(ui, crate::toolkit::IconName::SkipForward, "单步", Tone::Secondary)
                    .on_hover_text("推进一个记录周期; 后台计算步长不变")
                    .clicked()
                {
                    action = Some(Action::Step);
                }
                if w::action(ui, crate::toolkit::IconName::Wrench, "构建仿真固件", Tone::Ghost).clicked()
                {
                    action = Some(Action::Prepare);
                }
            });
            if sim.running {
                if w::action(ui, crate::toolkit::IconName::Pause, "暂停仿真", Tone::Secondary).clicked() {
                    sim.pause();
                }
            } else if w::action(
                ui,
                crate::toolkit::IconName::Play,
                if sim.finished {
                    "重新运行"
                } else {
                    "运行仿真"
                },
                Tone::Primary,
            )
            .clicked()
            {
                action = Some(Action::Play);
            }
        });
    });
    action
}


