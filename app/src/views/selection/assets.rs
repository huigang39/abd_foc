use crate::gui;
use crate::views::form::{self, choice, unique_id};
use crate::widgets as w;
use abd_core::configuration::{self as c, Configuration, catalog, items};
use serde_json::json;

fn asset_keys(kind: &str) -> (&'static str, &'static str, &'static str) {
    if kind == "actuator" {
        ("actuators", "activeActuatorId", "actuatorTemplate")
    } else {
        ("drivers", "activeDriverId", "driverTemplate")
    }
}

pub(in crate::views) fn asset_picker(ui: &mut gui::Ui, config: &mut Configuration, kind: &str) {
    let (collection, active, _) = asset_keys(kind);
    let before = config.0["catalog"][active].clone();
    let mut selected = before.clone();
    let opts = json!(
        items(&config.0["catalog"][collection])
            .iter()
            .map(|a| json!({"value":a["id"],"label":a["name"]}))
            .collect::<Vec<_>>()
    );
    let select_w = items(&opts)
        .iter()
        .map(|o| w::control_text_width(c::label(&o["label"])))
        .fold(w::FORM_SELECT_WIDTH, f32::max);
    let mut action = "";
    let mut preset_id = None;
    w::field(ui, "当前配置", |ui| ui.horizontal(|ui| {
        let max_w = (ui.available_width() - 96.0).max(160.0);
        ui.container(
            crate::toolkit::Style::column().w(select_w.min(max_w)),
            false,
            |ui| {
                choice(ui, kind, &mut selected, &opts);
            },
        );
        if selected != before {
            if kind == "driver" {
                let _ = config.select_board(c::string(&selected));
            } else {
                config.0["catalog"][active] = selected;
            }
        }
        let menu = w::menu(ui, "配置文件", w::Tone::Secondary, |ui| {
            if ui
                .native
                .menu_item(if kind == "actuator" {
                    "添加执行器"
                } else {
                    "添加驱动板"
                })
                .icon(crate::toolkit::IconName::Plus)
                .clicked()
            {
                action = "添加";
            }
            ui.native.menu_separator();
            for (label, icon) in [
                ("复制配置", crate::toolkit::IconName::Copy),
                ("导入配置", crate::toolkit::IconName::FolderOpen),
                ("导出配置", crate::toolkit::IconName::Save),
            ] {
                if ui.native.menu_item(label).icon(icon).clicked() {
                    action = label;
                }
            }
            if kind == "driver" && !items(&catalog()["boardPresets"]).is_empty() {
                ui.native.menu_separator();
                ui.native.menu_label("从预设添加");
                for preset in items(&catalog()["boardPresets"]) {
                    if ui
                        .native
                        .menu_item(c::label(&preset["name"]))
                        .icon(crate::toolkit::IconName::Cpu)
                        .clicked()
                    {
                        preset_id = Some(c::string(&preset["id"]).to_owned());
                    }
                }
            }
            if kind == "actuator" {
                ui.native.menu_separator();
                ui.native.menu_label("NEO 执行器预设");
                for preset in items(&catalog()["actuatorPresets"]) {
                    if ui
                        .native
                        .menu_item(c::string(&preset["asset"]["name"]))
                        .clicked()
                    {
                        preset_id = Some(c::string(&preset["asset"]["id"]).to_owned());
                    }
                }
            }
        });
        form::mark_changed(
            ui,
            &menu,
            &json!({"selected":config.0["catalog"][active],"items":form::identities(items(&config.0["catalog"][collection]))}),
            &json!({"selected":form::saved(ui)["configuration"]["catalog"][active],"items":form::identities(items(
                &form::saved(ui)["configuration"]["catalog"][collection],
            ))}),
        );
    }));
    if let Some(id) = preset_id {
        if kind == "actuator" {
            let _ = config.add_actuator_preset(&id);
        } else {
            let _ = config.add_board_preset(&id);
        }
    }
    profile_actions(ui, config, kind, action);
}

fn add_asset(config: &mut Configuration, kind: &str) {
    let (collection, active, template) = asset_keys(kind);
    let mut asset = c::localized(catalog()["equipment"][template].clone());
    let id = unique_id(items(&config.0["catalog"][collection]), kind);
    asset["id"] = json!(id);
    asset["name"] = json!(if kind == "actuator" {
        abd_core::tr!("selection.actuator")
    } else {
        abd_core::tr!("selection.driver")
    });
    config.0["catalog"][collection]
        .as_array_mut()
        .unwrap()
        .push(asset);
    if kind == "driver" {
        let _ = config.select_board(&id);
    } else {
        config.0["catalog"][active] = json!(id);
    }
}

fn profile_actions(ui: &mut gui::Ui, config: &mut Configuration, kind: &str, action: &str) {
    let status_id = gui::Id::new(("equipment-profile-status", kind));
    let result: Result<Option<String>, String> = (|| match action {
        "添加" => {
            add_asset(config, kind);
            Ok(None)
        }
        "复制配置" => {
            config.duplicate_equipment(kind)?;
            Ok(Some("已复制配置".into()))
        }
        "导出配置" => {
            let Some(path) = rfd::FileDialog::new()
                .add_filter("硬件配置", &["json"])
                .set_file_name(format!("{kind}.json"))
                .save_file()
            else {
                return Ok(None);
            };
            let document = config.export_equipment(kind)?;
            std::fs::write(
                path,
                serde_json::to_vec_pretty(&document).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            Ok(Some("已导出配置".into()))
        }
        "导入配置" => {
            let Some(path) = rfd::FileDialog::new()
                .add_filter("硬件配置", &["json"])
                .pick_file()
            else {
                return Ok(None);
            };
            if std::fs::metadata(&path).map_err(|e| e.to_string())?.len() > 4 * 1024 * 1024 {
                return Err("配置文件超过 4 MiB".into());
            }
            let document = serde_json::from_slice(&std::fs::read(path).map_err(|e| e.to_string())?)
                .map_err(|e| format!("JSON 格式无效: {e}"))?;
            let mut candidate = config.clone();
            candidate.import_equipment(kind, document)?;
            let view = rtcode::build_view(&candidate.0);
            if let Some(problem) = rtcode::model_validation::validate_project(&view)
                .iter()
                .find(|i| i["id"] == "project-format")
            {
                return Err(format!("配置文件无效: {}", c::string(&problem["message"])));
            }
            *config = candidate;
            Ok(Some("已导入并选中配置".into()))
        }
        _ => Ok(None),
    })();
    match result {
        Ok(Some(text)) => ui
            .ctx()
            .data_mut(|d| d.insert_temp(status_id, (false, text))),
        Err(text) => ui
            .ctx()
            .data_mut(|d| d.insert_temp(status_id, (true, text))),
        _ => (),
    }
    if let Some((error, text)) = ui.ctx().data(|d| d.get_temp::<(bool, String)>(status_id)) {
        if error {
            ui.colored_label(gui::Color32::from_rgb(210, 55, 55), text);
        } else {
            ui.label(text);
        }
    }
    if kind == "driver" {
        let mcu = c::string(&config.0["target"]["mcu"]);
        if !mcu.is_empty() && abd_core::platforms::for_mcu(mcu).is_none() {
            ui.colored_label(
                gui::Color32::from_rgb(210, 55, 55),
                "此 MCU 暂未支持, 请选择已支持的型号",
            );
        }
    }
}


