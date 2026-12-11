use crate::gui;
use crate::views::form::{self, fields, section};
use crate::widgets as w;
use abd_core::configuration::{self as c, Configuration, catalog, items, label, string};
use serde_json::{Value, json};

pub(in crate::views) fn fixed_fields(ui: &mut gui::Ui, config: &mut Configuration, kind: &str) {
    fixed_fields_with(ui, config, kind, |_, _| {});
}

pub(in crate::views) fn fixed_fields_with(
    ui: &mut gui::Ui,
    config: &mut Configuration,
    kind: &str,
    extra: impl FnOnce(&mut gui::Ui, &mut Configuration),
) {
    let module = "algo-compensator";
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
    let baseline = form::saved(ui);
    let saved_child =
        items(&baseline["configuration"]["instances"][module]["parameters"]["children"])
            .iter()
            .find(|child| child["type"] == kind)
            .or_else(|| {
                items(&catalog()["fixedDefaults"][module])
                    .iter()
                    .find(|child| child["type"] == kind)
            })
            .unwrap_or(&Value::Null);
    let definition = c::child_definition(module, kind);
    let mut definitions = definition["fields"].clone();
    if kind == "angle_delay" {
        definitions[0]["label"] = json!(abd_core::tr!("configuration.angle_delay"));
    }
    let body = |ui: &mut gui::Ui| {
        extra(ui, config);
        fields(
            ui,
            kind,
            &definitions,
            &mut child["parameters"],
            &saved_child["parameters"],
        );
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

pub(in crate::views) fn editor(ui: &mut gui::Ui, config: &mut Configuration, module: &str) {
    let mut children = items(&config.parameters(module)["children"]).to_vec();
    let legacy_friction = module == "algo-compensator"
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
                        let enabled_state =
                            std::cell::Cell::new(child["enabled"].as_bool().unwrap_or(true));
                        let saved_enabled = form::member(
                            &form::saved(ui)["configuration"]["instances"][module]["parameters"]
                                ["children"],
                            &child["id"],
                        )["enabled"]
                            .as_bool()
                            .unwrap_or(true);
                        let toggled = std::cell::Cell::new(false);
                        w::removable_section_with_actions(
                            ui,
                            kind,
                            label(&member["title"]),
                            14.0,
                            false,
                            &mut remove,
                            |ui| {
                                let mut cur = enabled_state.get();
                                let tip = if cur { "已启用" } else { "已禁用" };
                                let r = gui::Response::new(
                                    ui.native
                                        .toggle(&mut cur, "")
                                        .aria_label("启用")
                                        .tooltip(tip)
                                        .response(),
                                    ui.ctx(),
                                );
                                enabled_state.set(cur);
                                form::mark_changed(
                                    ui,
                                    &r,
                                    &json!(cur),
                                    &json!(saved_enabled),
                                );
                                if r.changed() {
                                    toggled.set(true);
                                }
                            },
                            |ui, remove| {
                                if remove {
                                    return;
                                }
                                if toggled.get() {
                                    child["enabled"] = json!(enabled_state.get());
                                }
                                child_fields(ui, child, module);
                            },
                        );
                        if toggled.get() {
                            child["enabled"] = json!(enabled_state.get());
                        }
                        if remove {
                            removed.push(string(&child["id"]).to_owned());
                        }
                    });
                }
            }
            let missing: Vec<_> = members
                .iter()
                .filter(|member| {
                    !children
                        .iter()
                        .any(|child| child["type"] == member["id"] && child["compiled"] == true)
                })
                .collect();
            if !missing.is_empty() {
                let can_add_member = missing
                    .iter()
                    .any(|member| c::function_available(&config.0, module, string(&member["id"])));
                w::add_menu_enabled(
                    ui,
                    &format!("添加{}", label(&group["title"])),
                    can_add_member,
                    |ui| {
                        for member in missing {
                            let kind = string(&member["id"]);
                            if w::menu_item(
                                ui,
                                label(&member["title"]),
                                c::function_available(&config.0, module, kind),
                            ) {
                                add_child(&mut children, module, kind);
                                ui.close();
                            }
                        }
                    },
                );
            }
        });
    }
    for child in children.iter_mut().filter(|child| {
        child["compiled"] == true
            && !(module == "algo-observer" && matches!(string(&child["type"]), "flux" | "smo"))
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
        let enabled_state = std::cell::Cell::new(child["enabled"].as_bool().unwrap_or(true));
        let saved_enabled = form::member(
            &form::saved(ui)["configuration"]["instances"][module]["parameters"]["children"],
            &child["id"],
        )["enabled"]
            .as_bool()
            .unwrap_or(true);
        let toggled = std::cell::Cell::new(false);
        w::removable_section_with_actions(
            ui,
            child_id.as_str(),
            label(&definition["title"]),
            14.0,
            false,
            &mut remove,
            |ui| {
                let mut cur = enabled_state.get();
                let tip = if cur { "已启用" } else { "已禁用" };
                let r = gui::Response::new(
                    ui.native
                        .toggle(&mut cur, "")
                        .aria_label("启用")
                        .tooltip(tip)
                        .response(),
                    ui.ctx(),
                );
                enabled_state.set(cur);
                form::mark_changed(
                    ui,
                    &r,
                    &json!(cur),
                    &json!(saved_enabled),
                );
                if r.changed() {
                    toggled.set(true);
                }
            },
            |ui, remove| {
                if remove {
                    return;
                }
                if toggled.get() {
                    child["enabled"] = json!(enabled_state.get());
                }
                child_fields(ui, child, module);
            },
        );
        if toggled.get() {
            child["enabled"] = json!(enabled_state.get());
        }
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
    let add_label = match module {
        "algo-filter" => "添加滤波器",
        "algo-compensator" => "添加补偿器",
        "algo-observer" => "添加观测器",
        "algo-modulation" => "添加调制器",
        _ => "添加模块",
    };
    let available_kinds: Vec<&str> = if module == "algo-observer" {
        vec!["torque_dob"]
    } else if config.0["build"]["firmwareTarget"] == "foc-v1" {
        items(&c::module(module)["firmware"]["functions"])
            .iter()
            .map(string)
            .filter(|kind| {
                !matches!(
                    *kind,
                    "angle_delay" | "current_calibration" | "motor_pll" | "output_pll"
                )
            })
            .filter(|kind| {
                !items(&catalog()["algorithmGroups"])
                    .iter()
                    .any(|g| items(&g["members"]).iter().any(|m| m["id"] == *kind))
            })
            .collect()
    } else if module == "algo-compensator" {
        vec!["friction"]
    } else {
        vec![]
    };
    let can_add_sensorless =
        module == "algo-observer" && abd_core::sensorless::selection(&config.0) == "none";
    let can_add_group = items(&catalog()["algorithmGroups"])
        .iter()
        .filter(|g| g["moduleId"] == module)
        .any(|group| {
            !items(&group["members"]).iter().any(|m| {
                children
                    .iter()
                    .any(|c| c["compiled"] == true && c["type"] == m["id"])
            }) && items(&group["members"])
                .iter()
                .all(|m| c::function_available(&config.0, module, string(&m["id"])))
        });
    let can_add_kind = available_kinds.iter().any(|kind| {
        !children
            .iter()
            .any(|c| c["type"] == *kind && c["compiled"] == true)
            && c::function_available(&config.0, module, kind)
    });
    let mut add_sensorless = false;
    let add = w::add_menu_enabled(
        ui,
        add_label,
        can_add_sensorless || can_add_group || can_add_kind,
        |ui| {
            if can_add_sensorless && w::menu_choice(ui, "无感", true).clicked() {
                add_sensorless = true;
                ui.close();
            }
            for group in items(&catalog()["algorithmGroups"])
                .iter()
                .filter(|g| g["moduleId"] == module)
            {
                if !items(&group["members"]).iter().any(|m| {
                    children
                        .iter()
                        .any(|c| c["compiled"] == true && c["type"] == m["id"])
                }) && w::menu_choice(
                    ui,
                    label(&group["title"]),
                    items(&group["members"])
                        .iter()
                        .all(|m| c::function_available(&config.0, module, string(&m["id"]))),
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
            for kind in &available_kinds {
                if !children
                    .iter()
                    .any(|c| c["type"] == *kind && c["compiled"] == true)
                    && w::menu_choice(
                        ui,
                        label(&c::child_definition(module, kind)["title"]),
                        c::function_available(&config.0, module, kind),
                    )
                    .on_disabled_hover_text("当前固件尚未接入此算法")
                    .clicked()
                {
                    add_child(&mut children, module, kind);
                    ui.close();
                }
            }
        },
    );
    let compiled_ids = |children: &[Value]| {
        form::identities(
            &children
                .iter()
                .filter(|child| child["compiled"] == true)
                .cloned()
                .collect::<Vec<_>>(),
        )
    };
    form::mark_changed(
        ui,
        &add,
        &compiled_ids(&children),
        &compiled_ids(items(
            &form::saved(ui)["configuration"]["instances"][module]["parameters"]["children"],
        )),
    );
    if children != before {
        let included = children.iter().any(|child| child["compiled"] == true);
        config.0["instances"][module]["enabled"] = json!(included);
        config.0["instances"][module]["runtimeEnabled"] = json!(included);
        config.set_parameter(module, "children", json!(children));
    }
    if add_sensorless {
        let kind = match config.parameters(module)["sensorlessObserver"].as_str() {
            Some("smo") => "smo", _ => "flux",
        };
        let _ = abd_core::sensorless::select(&mut config.0, kind);
    }
}

fn child_fields(ui: &mut gui::Ui, child: &mut Value, module: &str) {
    let baseline = form::saved(ui);
    let saved_child = form::member(
        &baseline["configuration"]["instances"][module]["parameters"]["children"],
        &child["id"],
    );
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
    fields(
        ui,
        "parameters",
        &definitions,
        &mut child["parameters"],
        &saved_child["parameters"],
    );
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
