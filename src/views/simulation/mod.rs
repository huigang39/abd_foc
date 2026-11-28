mod parameters;
mod scene;
mod scope;
use crate::{
    app::{
        Workbench,
        simulation::{Action, Simulation},
    },
    theme::*,
    widgets::{self as w, Tone},
};
use eframe::egui;

impl Workbench {
    pub(crate) fn simulation_view(&mut self, ctx: &egui::Context) {
        self.workspace_view(ctx);
    }
    pub(crate) fn simulation_toolbar(&mut self, ui: &mut egui::Ui) {
        let action = toolbar(ui, &mut self.simulation);
        if let Some(action) = action {
            self.simulation.request(action, &self.project);
        }
    }
    pub(crate) fn simulation_control(&mut self, ui: &mut egui::Ui) {
        ui.add_enabled_ui(
            !self.simulation.running && !self.simulation.pending && !self.simulation.preparing,
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    if w::small(ui, "读取工程参数", Tone::Secondary)
                        .on_hover_text("读取电机、减速机与驱动器的物理参数；惯量、刚度和负载需按实际对象设置。")
                        .clicked() {
                        self.simulation.load_project(&self.project);
                    }
                    if w::small(ui, "打开方案", Tone::Ghost).clicked() {
                        self.simulation.open_scenario();
                    }
                    if w::small(ui, "保存方案", Tone::Ghost).clicked() {
                        self.simulation.save_scenario();
                    }
                });
            },
        );
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new(&self.project.name).strong())
                .on_hover_text("控制器使用当前工程生成的固件功能与参数");
            if ui.link("配置").clicked() {
                self.goto_page(crate::navigation::ConfigPage::Module(
                    crate::navigation::ConfigModule::Current,
                ));
            }
            if self
                .simulation
                .config
                .firmware
                .as_ref()
                .is_some_and(|f| f.fingerprint != self.project.digest())
            {
                ui.colored_label(warn(ui.ctx()), "待更新")
                    .on_hover_text("工程已变化，下次运行会重新构建");
            }
        });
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
    pub(crate) fn simulation_scene(&mut self, ui: &mut egui::Ui) {
        scene::draw(ui, &mut self.simulation);
    }
    pub(crate) fn simulation_scope(&mut self, ui: &mut egui::Ui) {
        scope::draw(ui, &mut self.simulation);
    }
}
fn toolbar(ui: &mut egui::Ui, sim: &mut Simulation) -> Option<Action> {
    let mut action = None;
    ui.spacing_mut().item_spacing.x = 6.0;
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if sim.running {
            w::pill(
                ui,
                &format!("运行中 · 实际 {:.2}×", sim.achieved_speed),
                success(ui.ctx()),
            );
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
        ui.label(egui::RichText::new(format!("t = {time:.6} s")).monospace());
        ui.add_enabled_ui(!sim.running && !sim.pending && !sim.preparing, |ui| {
            egui::ComboBox::from_id_salt("sim-playback-rate")
                .width(60.0)
                .selected_text(format!("{}×", sim.speed))
                .show_ui(ui, |ui| {
                    for (v, label) in [(0.1, "0.1×"), (0.5, "0.5×"), (1.0, "1×"), (5.0, "5×")] {
                        ui.selectable_value(&mut sim.speed, v, label);
                    }
                });
        });
        ui.add_enabled_ui(!sim.pending && !sim.preparing, |ui| {
            ui.add_enabled_ui(!sim.running, |ui| {
                if w::button(ui, "重置", Tone::Ghost)
                    .on_hover_text("应用当前参数，从零建立新的记录。")
                    .clicked()
                {
                    action = Some(Action::Reset);
                }
                if w::button(ui, "单步", Tone::Secondary)
                    .on_hover_text("推进一个记录周期；后台计算步长不变。")
                    .clicked()
                {
                    action = Some(Action::Step);
                }
                if w::button(ui, "构建仿真固件", Tone::Ghost).clicked() {
                    action = Some(Action::Prepare);
                }
            });
            if sim.running {
                if w::button(ui, "暂停仿真", Tone::Secondary).clicked() {
                    sim.pause();
                }
            } else if w::button(
                ui,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::simulation::Component;
    #[test]
    fn model_components_render_real_samples_without_changing_configuration() {
        let mut sim = Simulation::default();
        let mut engine = rtsim::Engine::new(sim.config.clone()).unwrap();
        for _ in 0..2200 {
            let f = engine.advance().unwrap();
            sim.scope.push([rtcore::Sample {
                time: f.time,
                channels: f.values.into(),
                ..Default::default()
            }]);
        }
        let original = sim.config.clone();
        let ctx = egui::Context::default();
        for component in Component::ALL {
            sim.selected = component;
            sim.default_channels();
            for _ in 0..2 {
                let _ = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1280.0, 900.0),
                        )),
                        ..Default::default()
                    },
                    |ctx| {
                        egui::TopBottomPanel::top("test-toolbar")
                            .show(ctx, |ui| toolbar(ui, &mut sim));
                        egui::SidePanel::left("test-parameters")
                            .exact_width(300.0)
                            .show(ctx, |ui| {
                                egui::ScrollArea::vertical()
                                    .show(ui, |ui| parameters::draw(ui, &mut sim));
                            });
                        egui::TopBottomPanel::top("test-scene")
                            .exact_height(240.0)
                            .show(ctx, |ui| scene::draw(ui, &mut sim));
                        egui::CentralPanel::default().show(ctx, |ui| scope::draw(ui, &mut sim));
                    },
                );
            }
            assert_eq!(sim.config, original);
        }
    }
}
