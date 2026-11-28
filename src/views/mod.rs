mod algorithms;
mod application;
mod build;
mod configuration;
mod form;
mod hardware;
pub(crate) mod operation;
pub(crate) mod parameters;
mod project;
pub(in crate::views) mod selection;
mod simulation;

#[cfg(test)]
mod tests {
    use eframe::egui;
    use rtcore::configuration::{self as c, Configuration};
    use serde_json::json;

    #[test]
    fn repeated_configuration_sections_render_without_id_clashes() {
        let pages = [
            (
                "scheduler",
                super::application::scheduler as fn(&mut egui::Ui, &mut Configuration),
            ),
            ("fault", super::application::fault),
        ];
        let mut clashes = Vec::new();
        for (name, draw) in pages {
            let ctx = egui::Context::default();
            ctx.options_mut(|options| options.warn_on_id_clash = true);
            let mut config = Configuration::example();
            if name == "fault" {
                config.0["design"]["faults"] = json!(
                    c::items(&c::catalog()["faults"])
                        .iter()
                        .filter(|preset| !preset["template"].is_null())
                        .map(|preset| preset["template"].clone())
                        .collect::<Vec<_>>()
                );
            }
            let original = config.clone();
            for _ in 0..3 {
                let output = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1100.0, 9000.0),
                        )),
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            super::form::begin_form(ui);
                            draw(ui, &mut config);
                        });
                    },
                );
                let mut drawn = String::new();
                for shape in output.shapes {
                    if let egui::Shape::Text(text) = shape.shape {
                        drawn.push_str(text.galley.text());
                        drawn.push('\n');
                        if text.galley.text().contains("use of ")
                            && text.galley.text().contains(" ID ")
                        {
                            clashes.push(format!("{name}: {}", text.galley.text()));
                        }
                    }
                }
                if name == "fault" {
                    for expected in [
                        "机械故障",
                        "硬件故障",
                        "软件故障",
                        "校准故障",
                        "电机过温",
                        "逆变器过温",
                        "警告阈值",
                        "过温阈值",
                        "恢复温度",
                        "相电流过流",
                        "母线欠压/过压",
                        "故障码（位掩码）：0x00000002",
                        "故障码（位掩码）：0x00001000",
                        "控制中断执行预算",
                        "控制中断最大间隔",
                        "100% = 50.00 μs",
                        "执行预算 40 μs，最大间隔 75 μs",
                    ] {
                        assert!(
                            drawn.contains(expected),
                            "Missing fault setting: {expected}"
                        );
                    }
                    assert!(!drawn.contains("校准失败"));
                    assert!(!drawn.contains("硬件保护触发"));
                } else {
                    assert!(!drawn.contains("控制中断执行预算"));
                    assert!(!drawn.contains("控制中断最大间隔"));
                }
                assert!(config == original, "Rendering {name} rewrote configuration");
            }
        }
        assert!(clashes.is_empty(), "{}", clashes.join("\n"));
    }

    #[test]
    fn foc_scheduler_shows_saved_tasks_and_temperature_without_rewriting_them() {
        let mut config = Configuration::example();
        let original = config.clone();
        let names: Vec<_> = c::items(&config.0["design"]["schedule"]["tasks"])
            .iter()
            .map(|task| c::label(&task["name"]).to_owned())
            .collect();
        assert_eq!(names.len(), 6);
        let ctx = egui::Context::default();
        let mut drawn = String::new();
        for _ in 0..2 {
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1100.0, 2200.0),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        super::application::scheduler(ui, &mut config);
                    });
                },
            );
            drawn = output
                .shapes
                .iter()
                .filter_map(|shape| {
                    if let egui::Shape::Text(text) = &shape.shape {
                        Some(text.galley.text())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
        }
        for title in names {
            assert!(drawn.contains(&title), "Missing task: {title}");
        }
        assert_eq!(drawn.matches("温度采样").count(), 1);
        assert!(!drawn.contains("跟随采样"));
        assert!(!drawn.contains("跟随电流环"));
        assert!(!drawn.contains("参数存储"));
        assert!(!drawn.contains("未接入"));
        assert!(config == original);
    }

    #[test]
    fn viewing_configuration_pages_does_not_rewrite_source_data() {
        let mut imported = Configuration::example();
        imported.0["memory"] = c::localized(c::mcu_definition("STM32H745IIK6")["memory"].clone());
        imported.0["memory"]["placements"]["hardware"]["sectorIds"] =
            json!(["sector-0", "sector-1"]);
        imported.set_parameter("bsp-drivers", "motorEncoderBitrate", json!(123456));
        imported.set_parameter("bsp-drivers", "customDrivers", json!([{"id":"custom","model":"Custom device","interface":"uart","resource":"","enabled":true,"bitrate":null}]));
        for mut config in [Configuration::empty(), Configuration::example(), imported] {
            let original = config.clone();
            let ctx = egui::Context::default();
            for _ in 0..3 {
                let _ = ctx.run(egui::RawInput::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.push_id("drivers", |ui| super::hardware::drivers(ui, &mut config));
                        for id in ["alg-observer", "alg-filter", "alg-compensator"] {
                            ui.push_id(id, |ui| super::algorithms::editor(ui, &mut config, id));
                        }
                        super::algorithms::fixed_fields(ui, &mut config, "angle_delay");
                        ui.push_id("motion", |ui| super::application::control(ui, &mut config));
                        ui.push_id("calibration", |ui| {
                            super::application::calibration(ui, &mut config)
                        });
                        ui.push_id("safety", |ui| super::application::fault(ui, &mut config));
                        ui.push_id("comms", |ui| {
                            super::application::communication(ui, &mut config)
                        });
                        ui.push_id("schedule", |ui| {
                            super::application::scheduler(ui, &mut config)
                        });
                    });
                });
                assert!(
                    config == original,
                    "Opening configuration views changed project data"
                );
            }
        }
    }

    #[test]
    fn configured_speed_pll_and_feedback_selection_are_visible() {
        let ctx = egui::Context::default();
        let mut config = Configuration::example();
        let before = config.clone();
        let mut drawn = String::new();
        for _ in 0..3 {
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1200.0, 2200.0),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        super::form::begin_form(ui);
                        ui.push_id("observer", |ui| {
                            super::algorithms::editor(ui, &mut config, "alg-observer")
                        });
                        ui.push_id("control", |ui| super::application::control(ui, &mut config));
                    });
                },
            );
            drawn = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(text) => Some(text.galley.text()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n");
        }
        for label in ["电机速度锁相环", "带宽", "速度反馈来源"] {
            assert!(drawn.contains(label), "Missing {label}");
        }
        assert_eq!(config, before);
    }
}
