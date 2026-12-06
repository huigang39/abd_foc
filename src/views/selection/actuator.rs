use super::assets::asset_picker;
use crate::app::Workbench;
use crate::gui;
use crate::views::form::{self, fields, section, text_field};
use rtcore::configuration::catalog;
use serde_json::{Value, json};

impl Workbench {
    pub fn actuator_view(&mut self, ui: &mut gui::Ui) {
        form::begin_form(ui);
        self.configuration.project.ensure_configuration();
        let config = self.configuration.project.configuration.as_mut().unwrap();
        asset_picker(ui, config, "actuator");
        let id = config.0["catalog"]["activeActuatorId"].clone();
        let saved = form::saved(ui);
        let saved_actuator = form::member(&saved["configuration"]["catalog"]["actuators"], &id);
        let Some(actuator) = config.0["catalog"]["actuators"]
            .as_array_mut()
            .and_then(|a| a.iter_mut().find(|a| a["id"] == id))
        else {
            ui.label(rtcore::tr!("configuration.select_actuator"));
            return;
        };
        fields(
            ui,
            "actuator-name",
            &json!([text_field("name", rtcore::tr!("configuration.name"))]),
            actuator,
            saved_actuator,
        );
        section(
            ui,
            "motor",
            rtcore::tr!("configuration.motor_parameters"),
            |ui| {
                fields(
                    ui,
                    "motor-fields",
                    &catalog()["equipment"]["motor"],
                    &mut actuator["motor"],
                    &saved_actuator["motor"],
                )
            },
        );
        section(
            ui,
            "reducer",
            rtcore::tr!("configuration.reducer_parameters"),
            |ui| {
                fields(
                    ui,
                    "reducer-fields",
                    &catalog()["equipment"]["reducer"],
                    &mut actuator["reducer"],
                    &saved_actuator["reducer"],
                )
            },
        );
        section(ui, "torque-calibration", "力矩标定", |ui| {
            torque_calibration(ui, actuator);
        });
    }
}

fn torque_calibration(ui: &mut gui::Ui, actuator: &mut Value) {
    let saved = form::saved(ui);
    let saved_rows = &form::member(
        &saved["configuration"]["catalog"]["actuators"],
        &actuator["id"],
    )["torqueCalibration"];
    let mut enabled = rtcore::actuator::torque_calibration_enabled(actuator);
    let response = ui.checkbox(&mut enabled, "启用");
    let saved_actuator = form::member(&saved["configuration"]["catalog"]["actuators"], &actuator["id"]);
    form::mark_changed(ui, &response, &json!(enabled), &json!(rtcore::actuator::torque_calibration_enabled(saved_actuator)));
    if response.changed() { actuator["torqueCalibrationEnabled"] = json!(enabled); }
    let mut rows = actuator["torqueCalibration"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let before = rows.clone();
    let mut remove = None;
    torque_table(ui, &mut rows, saved_rows, &mut remove);
    if let Some(index) = remove {
        rows.remove(index);
    }
    if enabled && let Err(error) = rtcore::actuator::enabled_torque_curve(&json!({"torqueCalibrationEnabled":true,"torqueCalibration":rows})) {
        ui.colored_label(gui::Color32::LIGHT_RED, error);
    }
    let add = ui
        .add_enabled_ui(rows.len() < rtcore::actuator::MAX_TORQUE_POINTS, |ui| {
            crate::widgets::add_button(ui, "添加测量点")
        })
        .inner;
    if add.clicked() {
        rows.push(json!({"currentA":null,"torqueNm":null}));
    }
    form::mark_changed(
        ui,
        &add,
        &json!(rows.len()),
        &json!(rtcore::configuration::items(saved_rows).len()),
    );
    ui.add_space(16.0);
    torque_plot(ui, &rows);
    if rows != before {
        actuator["torqueCalibration"] = json!(rows);
    }
}

fn torque_table(ui: &mut gui::Ui, rows: &mut [Value], saved: &Value, remove: &mut Option<usize>) {
    let mut labels = Vec::new();
    ui.container(rtui::Style::row().w_fill().gap(8).items_center(), false, |ui| {
        for (name, width) in [("Iq (A)", None), ("输出轴力矩 (N·m)", None), ("Kt (Nm/A)", Some(80.0)), ("", Some(32.0))] {
            let text = ui.native.text(name).text_size(12).muted();
            labels.push(if let Some(width) = width { text.w(width).response() } else { text.w_fill().response() });
        }
    });
    gui::ScrollArea::vertical().id_salt("torque-calibration-table").max_height(360.0).show(ui, |ui| {
        for (index, row) in rows.iter_mut().enumerate() {
            ui.push_id(index, |ui| {
                ui.container(rtui::Style::row().w_fill().gap(8).items_center(), false, |ui| {
                    for (column, key) in ["currentA", "torqueNm"].into_iter().enumerate() {
                        ui.container(rtui::Style::column().w_fill().min_w(0), false, |ui| {
                            form::numeric(ui, key, &mut row[key], &json!({"type":"number"}), 1.0);
                            let label = gui::Response::new(labels[column], ui.ctx());
                            form::mark_changed(ui, &label, &row[key], &saved[index][key]);
                        });
                    }
                    let kt = row["currentA"].as_f64().zip(row["torqueNm"].as_f64())
                        .filter(|(current, _)| *current != 0.0)
                        .map(|(current, torque)| format!("{:.4}", torque / current))
                        .unwrap_or_else(|| "—".into());
                    ui.native.text(kt).text_size(13).w(80);
                    if ui.native.button("删除测量点").icon(rtui::IconName::Trash).icon_only().size(32).danger().tooltip("删除").clicked() {
                        *remove = Some(index);
                    }
                });
            });
        }
    });
}

fn torque_plot(ui: &mut gui::Ui, rows: &[Value]) {
    ui.native.text("力矩曲线").font_semibold();
    let curve = rtcore::actuator::torque_curve(&json!({"torqueCalibration":rows})).ok().filter(|c| !c.is_empty());
    let points: Vec<(f64, f64)> = rows.iter().filter_map(|row| {
        let (x, y) = (row["currentA"].as_f64()?, row["torqueNm"].as_f64()?);
        (x.is_finite() && y.is_finite()).then_some((x, y))
    }).collect();
    ui.native.canvas(rtui::Sizing::FILL, 340.0).aria_label("电流—输出轴力矩曲线")
        .aria_value(format!("{} 个测量点", points.len())).paint(|p| {
            let (width, height) = p.size();
            let theme = *p.theme();
            let area = rtui::Rect::new(58.0, 30.0, (width - 80.0).max(1.0), height - 74.0);
            p.rounded(rtui::Rect::new(0.0, 0.0, width, height), 6.0, theme.muted.alpha(0.45));
            let bounds = |column: usize| {
                let (mut low, mut high) = (0.0_f64, 0.0_f64);
                for &(x, y) in &points {
                    let value = if column == 0 { x } else { y };
                    low = low.min(value); high = high.max(value);
                }
                if high - low < 1e-9 { high = low + 1.0; }
                let margin = (high - low) * 0.06;
                (low - margin, high + margin)
            };
            let (xmin, xmax) = bounds(0);
            let (ymin, ymax) = bounds(1);
            let project = |x: f64, y: f64| (area.x + ((x - xmin) / (xmax - xmin)) as f32 * area.w,
                area.y + (1.0 - (y - ymin) / (ymax - ymin)) as f32 * area.h);
            for i in 0..=4 {
                let fraction = i as f32 / 4.0;
                let (x, y) = (area.x + area.w * fraction, area.y + area.h * (1.0 - fraction));
                p.line((x, area.y), (x, area.y + area.h), 1.0, theme.border.alpha(0.6));
                p.line((area.x, y), (area.x + area.w, y), 1.0, theme.border.alpha(0.6));
                p.text(rtui::Font::ui(11.0), (x - 16.0, area.y + area.h + 7.0), axis_number(xmin + (xmax - xmin) * fraction as f64), theme.muted_foreground);
                p.text(rtui::Font::ui(11.0), (4.0, y - 7.0), axis_number(ymin + (ymax - ymin) * fraction as f64), theme.muted_foreground);
            }
            p.text(rtui::Font::ui(12.0), (area.x, 5.0), "输出轴力矩 (N·m)", theme.muted_foreground);
            p.text(rtui::Font::ui(12.0), (width - 66.0, height - 19.0), "Iq (A)", theme.muted_foreground);
            if let Some(curve) = &curve {
                let mut currents: Vec<_> = curve.iter().map(|point| point.current_a as f64).chain([0.0]).collect();
                currents.sort_by(f64::total_cmp);
                currents.dedup();
                for pair in currents.windows(2) {
                    p.line(project(pair[0], rtcore::actuator::torque_at_current(curve, pair[0])),
                        project(pair[1], rtcore::actuator::torque_at_current(curve, pair[1])), 2.0, theme.accent);
                }
            }
            for &(x, y) in &points {
                let (x, y) = project(x, y);
                p.rounded(rtui::Rect::new(x - 3.5, y - 3.5, 7.0, 7.0), 3.5, theme.accent);
                p.rounded(rtui::Rect::new(x - 1.5, y - 1.5, 3.0, 3.0), 1.5, theme.surface);
            }
        });
}

fn axis_number(value: f64) -> String {
    if value == 0.0 { return "0".into(); }
    if value.abs() >= 10000.0 || value.abs() < 0.01 { return format!("{value:.1e}"); }
    format!("{value:.2}").trim_end_matches('0').trim_end_matches('.').to_owned()
}


