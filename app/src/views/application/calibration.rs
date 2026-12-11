use crate::gui;
use crate::views::form::{self, fields, module_fields};
use crate::widgets as w;
use abd_core::configuration::{self as c, Configuration, catalog, items, label, string};
use serde_json::json;

pub(in crate::views) fn calibration(ui: &mut gui::Ui, config: &mut Configuration) {
    let mut selected = items(&config.parameters("app-calibration")["procedures"]).to_vec();
    let before = selected.clone();
    let mut enabled = items(&config.parameters("app-calibration")["enabledProcedures"]).to_vec();
    let gongwang = config.parameters("hw-drivers")["motorEncoderVendor"] == "gongwang";
    let mut choices = vec![json!({"value":"forced","label":abd_core::tr!("configuration.forced")})];
    for child in items(&config.parameters("algo-observer")["children"])
        .iter()
        .filter(|child| {
            config.0["instances"]["algo-observer"]["enabled"] == true
                && config.0["instances"]["algo-observer"]["runtimeEnabled"] != false
                && child["compiled"] == true
                && child["enabled"] == true
                && matches!(string(&child["type"]), "smo" | "flux")
        })
    {
        let kind = string(&child["type"]);
        choices.push(json!({"value":format!("observer:{}:{kind}.angle",string(&child["id"])),"label":label(&c::child_definition("algo-observer",kind)["title"])}));
    }
    for item in items(&catalog()["calibration"]).iter().filter(|item| {
        items(&item["procedures"])
            .iter()
            .any(|p| before.contains(p))
    }) {
        let mut remove = false;
        w::removable_section(
            ui,
            string(&item["id"]),
            label(&item["title"]),
            14.0,
            &mut remove,
            |ui, remove| {
                if remove {
                    return;
                }
                if item["id"] == "torque_ripple" {
                    module_fields(ui, config, "app-calibration", &["rippleCurrentA", "rippleSpeedRadS"]);
                }
                if item["id"] == "friction" {
                    module_fields(ui, config, "app-calibration", &["frictionCurrentA", "frictionSpeedRadS"]);
                }
                if let Some(drive) = items(&catalog()["calibrationDrives"])
                    .iter()
                    .find(|d| items(&item["procedures"]).contains(&d["id"]))
                {
                    let source = string(&drive["sourceKey"]);
                    let current = string(&drive["currentKey"]);
                    let mut field = c::field("app-calibration", source).clone();
                    field["hidden"] = json!(false);
                    field["type"] = json!("select");
                    let mut options = choices.clone();
                    if item["id"] == "electrical_zero" {
                        for option in &mut options { option["disabled"] = json!(option["value"] != "forced"); }
                    }
                    field["options"] = json!(options);
                    fields(
                        ui,
                        "source",
                        &json!([field]),
                        config.parameters_mut("app-calibration"),
                        &form::saved(ui)["configuration"]["instances"]["app-calibration"]["parameters"],
                    );
                    let forced = config.parameters("app-calibration")[source] == "forced";
                    let mut current_field = c::field("app-calibration", current).clone();
                    current_field["hidden"] = json!(false);
                    current_field["label"] = json!(if forced { "强拖电流" } else { "电流上限" });
                    fields(ui, "current", &json!([current_field]), config.parameters_mut("app-calibration"),
                        &form::saved(ui)["configuration"]["instances"]["app-calibration"]["parameters"]);
                    if item["id"] == "electrical_zero" { electrical_speed(ui, config); }
                    if gongwang && item["id"] == "nonlinear" {
                        module_fields(ui, config, "app-calibration", &["nonlinearSpeedRadS"]);
                    }
                }
            },
        );
        if remove {
            selected.retain(|p| !items(&item["procedures"]).contains(p));
            enabled.retain(|p| !items(&item["procedures"]).contains(p));
        }
    }
    let can_add_calibration = items(&catalog()["calibration"]).iter().any(|item| {
        !items(&item["procedures"])
            .iter()
            .any(|p| selected.contains(p))
            && c::function_available(&config.0, "app-calibration", string(&item["id"]))
    });
    let add = w::add_menu_enabled(
        ui,
        abd_core::tr!("configuration.add_calibration"),
        can_add_calibration,
        |ui| {
        for item in items(&catalog()["calibration"]) {
            if !items(&item["procedures"])
                .iter()
                .any(|p| selected.contains(p))
                && w::menu_choice(
                    ui,
                    if gongwang && item["id"] == "nonlinear" {
                        "弓望标定"
                    } else {
                        label(&item["title"])
                    },
                    c::function_available(&config.0, "app-calibration", string(&item["id"])),
                )
                .on_disabled_hover_text("当前固件尚未接入此校准流程")
                .clicked()
            {
                let procedure = item["procedures"][0].clone();
                selected.push(procedure.clone());
                enabled.push(procedure);
                ui.close();
            }
        }
    });
    form::mark_changed(
        ui,
        &add,
        &form::identities(&selected),
        &form::identities(items(
            &form::saved(ui)["configuration"]["instances"]["app-calibration"]["parameters"]["procedures"],
        )),
    );
    if selected != before {
        config.0["instances"]["app-calibration"]["enabled"] = json!(!selected.is_empty());
        config.0["instances"]["app-calibration"]["runtimeEnabled"] = json!(!selected.is_empty());
        config.set_parameter("app-calibration", "procedures", json!(selected));
        config.set_parameter("app-calibration", "enabledProcedures", json!(enabled));
    }
}

fn electrical_speed(ui: &mut gui::Ui, config: &mut Configuration) {
    let coefficient = |project: &serde_json::Value| {
        let actuator = abd_core::actuator::selected(project);
        let poles = actuator["motor"]["polePairs"].as_f64()?;
        let ratio = actuator["reducer"]["ratio"].as_f64()?;
        (poles > 0.0 && ratio >= 1.0).then_some(1.5 * std::f64::consts::TAU / (poles * ratio))
    };
    let Some(coefficient) = coefficient(&config.0) else { return; };
    let sweep = config.0["firmwarePolicy"]["calibrationSweepS"].as_f64().unwrap_or(1.0);
    let saved = form::saved(ui);
    let saved_sweep = saved["configuration"]["firmwarePolicy"]["calibrationSweepS"].as_f64().unwrap_or(1.0);
    let saved_actuator = abd_core::actuator::selected(&saved["configuration"]);
    let saved_coefficient = 1.5 * std::f64::consts::TAU /
        (saved_actuator["motor"]["polePairs"].as_f64().unwrap_or(1.0) * saved_actuator["reducer"]["ratio"].as_f64().unwrap_or(1.0));
    let mut values = json!({"speed": coefficient / sweep});
    let before = values.clone();
    let mut field = form::number_field("speed", "强拖速度(峰值)", "rad/s");
    field["min"] = json!(coefficient / 30.0);
    field["max"] = json!((coefficient / 0.01).min(rtcode::model::max_output_speed_rad_s(&config.0).unwrap_or(coefficient / 0.01)));
    fields(ui, "sweep-speed", &json!([field]), &mut values, &json!({"speed": saved_coefficient / saved_sweep}));
    if values != before && let Some(speed) = values["speed"].as_f64().filter(|v| *v > 0.0) {
        config.0["firmwarePolicy"]["calibrationSweepS"] = json!(coefficient / speed);
    }
}
