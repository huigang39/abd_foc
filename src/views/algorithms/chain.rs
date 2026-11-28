use crate::views::form::{fields, module_fields, section};
use crate::widgets as w;
use eframe::egui::{self};
use rtcore::configuration::{self as c, Configuration, catalog, items, label, string};
use serde_json::{Value, json};

pub(in crate::views) fn fixed_fields(ui: &mut egui::Ui, config: &mut Configuration, kind: &str) {
    fixed_fields_with(ui, config, kind, |_, _| {});
}

pub(in crate::views) fn fixed_fields_with(
    ui: &mut egui::Ui,
    config: &mut Configuration,
    kind: &str,
    extra: impl FnOnce(&mut egui::Ui, &mut Configuration),
) {
    let module = "alg-compensator";
    let saved = items(&config.parameters(module)["children"])
        .iter()
        .find(|child| child["type"] == kind);
    let mut child = saved.cloned().unwrap_or_else(|| {
        c::localized(
            items(&catalog()["fixedDefaults"][module])
                .iter()
                .find(|child| child["type"] == kind)
                .unwrap()
                .clone(),
        )
    });
    let before = child.clone();
    let definition = c::child_definition(module, kind);
    let mut definitions = definition["fields"].clone();
    if kind == "angle_delay" {
        definitions[0]["label"] = json!(rtcore::tr!("configuration.angle_delay"));
    }
    let body = |ui: &mut egui::Ui| {
        extra(ui, config);
        fields(ui, kind, &definitions, &mut child["parameters"]);
    };
    if kind == "current_calibration" {
        section(ui, kind, label(&definition["title"]), body);
    } else {
        body(ui);
    }
    if child != before {
        child["compiled"] = json!(true);
        child["enabled"] = json!(true);
        let children = config.parameters_mut(module)["children"]
            .as_array_mut()
            .unwrap();
        if let Some(existing) = children.iter_mut().find(|c| c["type"] == kind) {
            *existing = child;
        } else {
            children.push(child);
        }
    }
}

pub(in crate::views) fn editor(ui: &mut egui::Ui, config: &mut Configuration, module: &str) {
    let mut children = items(&config.parameters(module)["children"]).to_vec();
    let legacy_friction = module == "alg-compensator"
        && !children.iter().any(|c| c["type"] == "friction")
        && (config.0["instances"][module]["enabled"] == true
            || ["viscousNmPerRadS", "coulombNm", "maxCompensationNm"]
                .iter()
                .any(|key| config.parameters(module)[*key].is_number()));
    if legacy_friction {
        let mut child = c::localized(c::child_definition(module, "friction")["template"].clone());
        child["enabled"] = config.0["instances"][module]["runtimeEnabled"].clone();
        children.push(child);
    }
    let before = children.clone();
    ui.menu_button(rtcore::tr!("configuration.add"), |ui| {
        for group in items(&catalog()["algorithmGroups"])
            .iter()
            .filter(|g| g["moduleId"] == module)
        {
            if !items(&group["members"]).iter().any(|m| {
                children
                    .iter()
                    .any(|c| c["compiled"] == true && c["type"] == m["id"])
            }) && ui
                .add_enabled(
                    items(&group["members"])
                        .iter()
                        .all(|m| c::function_available(&config.0, module, string(&m["id"]))),
                    egui::Button::new(label(&group["title"])),
                )
                .on_disabled_hover_text("当前固件尚未接入此滤波器")
                .clicked()
            {
                for member in items(&group["members"]) {
                    let kind = string(&member["id"]);
                    add_child(&mut children, module, kind);
                }
                ui.close();
            }
        }
        let available: Vec<_> = if config.0["build"]["firmwareTarget"] == "foc-v1" {
            items(&c::module(module)["firmware"]["functions"])
                .iter()
                .map(string)
                .filter(|kind| !matches!(*kind, "angle_delay" | "current_calibration"))
                .collect()
        } else if module == "alg-observer" {
            vec!["motor_pll", "output_pll", "smo", "flux"]
        } else if module == "alg-compensator" {
            vec!["friction"]
        } else {
            vec![]
        };
        for kind in available {
            if !children
                .iter()
                .any(|c| c["type"] == kind && c["compiled"] == true)
                && ui
                    .add_enabled(
                        c::function_available(&config.0, module, kind),
                        egui::Button::new(label(&c::child_definition(module, kind)["title"])),
                    )
                    .on_disabled_hover_text("当前固件尚未接入此算法")
                    .clicked()
            {
                add_child(&mut children, module, kind);
                ui.close();
            }
        }
    });
    let mut removed = Vec::new();
    for group in items(&catalog()["algorithmGroups"])
        .iter()
        .filter(|g| g["moduleId"] == module)
    {
        let members = items(&group["members"]);
        if !members.iter().any(|m| {
            children
                .iter()
                .any(|c| c["type"] == m["id"] && c["compiled"] == true)
        }) {
            continue;
        }
        section(ui, string(&group["id"]), label(&group["title"]), |ui| {
            for member in members {
                let kind = string(&member["id"]);
                if let Some(child) = children
                    .iter_mut()
                    .find(|c| c["type"] == kind && c["compiled"] == true)
                {
                    ui.push_id(kind, |ui| {
                        let mut remove = false;
                        w::removable_section(
                            ui,
                            kind,
                            label(&member["title"]),
                            14.0,
                            &mut remove,
                            |ui, remove| {
                                if remove {
                                    return;
                                }
                                child_fields(ui, child, module);
                            },
                        );
                        if remove {
                            removed.push(string(&child["id"]).to_owned());
                        }
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.label(label(&member["title"]));
                        if ui
                            .add_enabled(
                                c::function_available(&config.0, module, kind),
                                egui::Button::new(rtcore::tr!("configuration.add")),
                            )
                            .clicked()
                        {
                            add_child(&mut children, module, kind);
                        }
                    });
                }
            }
        });
    }
    for child in children.iter_mut().filter(|child| {
        child["compiled"] == true
            && !matches!(
                string(&child["type"]),
                "angle_delay" | "current_calibration"
            )
    }) {
        let kind = string(&child["type"]).to_owned();
        if items(&catalog()["algorithmGroups"])
            .iter()
            .any(|g| items(&g["members"]).iter().any(|m| m["id"] == kind))
        {
            continue;
        }
        let definition = c::child_definition(module, &kind);
        if definition.is_null() {
            continue;
        }
        let child_id = string(&child["id"]).to_owned();
        let mut remove = false;
        w::removable_section(
            ui,
            child_id.as_str(),
            label(&definition["title"]),
            14.0,
            &mut remove,
            |ui, remove| {
                if remove {
                    return;
                }
                if kind == "friction" {
                    module_fields(ui, config, module, &[]);
                } else {
                    child_fields(ui, child, module);
                }
            },
        );
        if remove {
            removed.push(child_id);
        }
    }
    for child in &mut children {
        if removed.contains(&string(&child["id"]).to_owned()) {
            child["compiled"] = json!(false);
            child["enabled"] = json!(false);
        }
    }
    if children != before {
        let included = children.iter().any(|child| child["compiled"] == true);
        config.0["instances"][module]["enabled"] = json!(included);
        config.0["instances"][module]["runtimeEnabled"] = json!(included);
        config.set_parameter(module, "children", json!(children));
    }
}

fn child_fields(ui: &mut egui::Ui, child: &mut Value, module: &str) {
    let definition = c::child_definition(module, string(&child["type"]));
    let definitions = json!(
        items(&definition["fields"])
            .iter()
            .filter(|f| {
                f["whenRoute"]
                    .as_array()
                    .is_none_or(|condition| child["routing"][string(&condition[0])] == condition[1])
            })
            .cloned()
            .collect::<Vec<_>>()
    );
    fields(ui, "parameters", &definitions, &mut child["parameters"]);
}
fn add_child(children: &mut Vec<Value>, module: &str, kind: &str) {
    if let Some(child) = children.iter_mut().find(|c| c["type"] == kind) {
        child["compiled"] = json!(true);
        child["enabled"] = json!(true);
    } else {
        let mut child = c::localized(c::child_definition(module, kind)["template"].clone());
        child["enabled"] = json!(true);
        children.push(child);
    }
}
