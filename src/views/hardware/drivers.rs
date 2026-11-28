use crate::views::form::{fields, text_field, unique_id};
use crate::widgets as w;
use eframe::egui;
use rtcore::configuration::{self as c, Configuration, catalog, items, label, string};
use serde_json::{Value, json};

pub(in crate::views) fn drivers(ui: &mut egui::Ui, config: &mut Configuration) {
    let mcu = string(&config.0["target"]["mcu"]).to_owned();
    let mut params = config.parameters("bsp-drivers").clone();
    let mut resources = config.parameters("bsp-peripherals")["resources"].clone();
    let list = resources.as_array_mut().unwrap();
    ui.menu_button(rtcore::tr!("configuration.add_driver"), |ui| {
        let categories = [
            ("encoder", rtcore::tr!("hardware.category_encoder")),
            ("torque", rtcore::tr!("hardware.category_torque")),
            ("gate", rtcore::tr!("hardware.category_gate")),
        ];
        for (category, title) in categories {
            let devices: Vec<_> = items(&catalog()["devices"])
                .iter()
                .filter(|device| string(&device["category"]) == category)
                .collect();
            if devices.is_empty() {
                continue;
            }
            ui.menu_button(title, |ui| {
                for device in devices {
                    let prefix = string(&device["prefix"]);
                    let prefix =
                        if prefix == "motorEncoder" && params["encoderCapability"] == "present" {
                            "outputEncoder"
                        } else {
                            prefix
                        };
                    let role = items(&catalog()["sensorRoles"])
                        .iter()
                        .find(|r| r["prefix"] == prefix)
                        .unwrap();
                    let occupied = params[string(&role["capability"])] == "present"
                        && !(prefix == "gateDriver" && params["gateDriverModel"] == "discrete");
                    let response = ui
                        .add_enabled(!occupied, egui::Button::new(label(&device["title"])))
                        .on_disabled_hover_text(rtcore::tr!("configuration.role_occupied"));
                    if response.clicked() {
                        add_device(&mut params, list, device, prefix);
                        ui.close();
                    }
                }
            });
        }
    });
    let shared = c::shared_encoder(&params, list);
    for role in items(&catalog()["sensorRoles"]) {
        let capability = string(&role["capability"]);
        let prefix = string(&role["prefix"]);
        if params[capability] != "present"
            || (prefix == "outputEncoder" && shared)
            || (prefix == "gateDriver" && params["gateDriverModel"] == "discrete")
        {
            continue;
        }
        let model = string(&params[format!("{prefix}Model")]).to_owned();
        let known = items(&catalog()["devices"]).iter().find(|d| {
            items(&d["aliases"])
                .iter()
                .any(|alias| label(alias) == model)
        });
        let Some(device) = known else {
            continue;
        };
        let title = label(&device["title"]).to_owned();
        let mut remove = false;
        w::removable_section(ui, prefix, &title, 15.0, &mut remove, |ui, remove| {
            if remove {
                return;
            }
            let binding = format!("{prefix}Resource");
            let snapshot = list.clone();
            if !string(&params[&binding]).is_empty()
                && let Some(resource) = list.iter_mut().find(|r| r["id"] == params[&binding])
            {
                let motor_ntc = crate::views::selection::board::motor_ntc_label(config);
                crate::views::selection::board::resource_editor(
                    ui, resource, &mcu, &snapshot, &motor_ntc,
                );
            }
            if prefix == "gateDriver" && model.starts_with("DRV8353") {
                let defs = json!(
                    ["SourceHighMa", "SinkHighMa", "SourceLowMa", "SinkLowMa"]
                        .iter()
                        .map(|key| c::field("bsp-drivers", &format!("gateDriver{key}")).clone())
                        .collect::<Vec<_>>()
                );
                fields(ui, "drive-current", &defs, &mut params);
            }
        });
        if remove {
            let released: Vec<String> = ["Resource", "SinResource", "CosResource"]
                .iter()
                .map(|suffix| string(&params[format!("{prefix}{suffix}")]).to_owned())
                .collect();
            params[capability] = json!("absent");
            if prefix == "motorEncoder" {
                if shared {
                    params["outputEncoderCapability"] = json!("absent");
                }
                config.parameters_mut("alg-feedback")["angleSource"] = json!("forced");
            }
            release_resources(&params, list, &released);
        }
    }
    let shared_now = c::shared_encoder(&params, list);
    if shared_now && params != *config.parameters("bsp-drivers") {
        params["outputEncoderResource"] = params["motorEncoderResource"].clone();
        params["outputEncoderInterface"] = params["motorEncoderInterface"].clone();
        params["outputEncoderBitrate"] = params["motorEncoderBitrate"].clone();
    }
    let mut remove = None;
    let mut released_custom = None;
    if let Some(custom) = params["customDrivers"].as_array_mut() {
        for driver in custom.iter_mut() {
            let id = string(&driver["id"]).to_owned();
            let title = if string(&driver["model"]).is_empty() {
                rtcore::tr!("configuration.other_driver")
            } else {
                string(&driver["model"])
            }
            .to_owned();
            let mut removed_entry = false;
            w::removable_section(
                ui,
                &id,
                &title,
                15.0,
                &mut removed_entry,
                |ui, removed_entry| {
                    if removed_entry {
                        return;
                    }
                    fields(
                        ui,
                        &id,
                        &json!([text_field("model", rtcore::tr!("configuration.model"))]),
                        driver,
                    );
                    let snapshot = list.clone();
                    if !string(&driver["resource"]).is_empty()
                        && let Some(resource) =
                            list.iter_mut().find(|r| r["id"] == driver["resource"])
                    {
                        let motor_ntc = crate::views::selection::board::motor_ntc_label(config);
                        crate::views::selection::board::resource_editor(
                            ui, resource, &mcu, &snapshot, &motor_ntc,
                        );
                    }
                },
            );
            if removed_entry {
                remove = Some(id.clone());
            }
        }
        if let Some(id) = remove {
            released_custom = custom
                .iter()
                .find(|driver| driver["id"] == id)
                .map(|driver| string(&driver["resource"]).to_owned());
            custom.retain(|driver| driver["id"] != id);
        }
    }
    if let Some(resource) = released_custom {
        release_resources(&params, list, &[resource]);
    }
    if &params != config.parameters("bsp-drivers") {
        for role in items(&catalog()["sensorRoles"]) {
            let prefix = string(&role["prefix"]);
            let key = format!("{prefix}Bitrate");
            let binding = format!("{prefix}Resource");
            if (params[&key] != config.parameters("bsp-drivers")[&key]
                || params[&binding] != config.parameters("bsp-drivers")[&binding])
                && let Some(resource) = list.iter_mut().find(|r| r["id"] == params[&binding])
                && params[&key].is_number()
                && let Some(setting) = c::peripheral_rate_key(resource)
            {
                resource["settings"][setting] = params[&key].clone();
            }
        }
        *config.parameters_mut("bsp-drivers") = params;
    }
    if resources != config.parameters("bsp-peripherals")["resources"] {
        config.set_parameter("bsp-peripherals", "resources", resources);
    }
}

fn add_device(params: &mut Value, list: &mut Vec<Value>, device: &Value, prefix: &str) {
    let mut preset = c::localized(device["parameters"].clone());
    let mut added_id = None;
    for resource in items(&device["resources"]) {
        let mut resource = c::localized(resource.clone());
        let old = resource["id"].clone();
        resource["id"] = json!(unique_id(list, string(&device["id"])));
        if list.iter().any(|r| r["instance"] == resource["instance"]) {
            resource["instance"] = json!("");
            resource["pins"] = json!({});
        }
        for value in preset.as_object_mut().unwrap().values_mut() {
            if *value == old {
                *value = resource["id"].clone();
            }
        }
        added_id = Some(string(&resource["id"]).to_owned());
        list.push(resource);
    }
    for (key, value) in preset.as_object().unwrap() {
        let key = if prefix == "outputEncoder" {
            if key == "encoderCapability" {
                "outputEncoderCapability".to_owned()
            } else if key == "encoderBits" {
                "outputEncoderBits".to_owned()
            } else if key.starts_with("motorEncoder") {
                key.replacen("motorEncoder", "outputEncoder", 1)
            } else {
                continue;
            }
        } else {
            key.clone()
        };
        params[&key] = value.clone();
    }
    let role = items(&catalog()["sensorRoles"])
        .iter()
        .find(|r| r["prefix"] == prefix)
        .unwrap();
    params[string(&role["capability"])] = json!("present");
    if let Some(id) = added_id
        && let Some(bound) = list.iter().find(|r| r["id"] == id)
    {
        c::bind_driver(params, prefix, Some(bound));
    }
}

pub(in crate::views) fn bind_custom_driver(driver: &mut Value, resource: Option<&Value>) {
    driver["resource"] = resource.map(|r| r["id"].clone()).unwrap_or(json!(""));
    driver["interface"] = json!(
        resource
            .and_then(c::peripheral_interface)
            .unwrap_or("unselected")
    );
    driver["bitrate"] = resource
        .and_then(|r| c::peripheral_rate_key(r).map(|key| r["settings"][key].clone()))
        .unwrap_or(Value::Null);
}

fn release_resources(params: &Value, list: &mut Vec<Value>, released: &[String]) {
    let mut bound: Vec<&str> = Vec::new();
    for role in items(&catalog()["sensorRoles"]) {
        let prefix = string(&role["prefix"]);
        if params[string(&role["capability"])] == "present" {
            for suffix in ["Resource", "SinResource", "CosResource"] {
                bound.push(string(&params[format!("{prefix}{suffix}")]));
            }
        }
    }
    for driver in items(&params["customDrivers"]) {
        bound.push(string(&driver["resource"]));
    }
    list.retain(|resource| {
        let id = string(&resource["id"]);
        id.is_empty() || !released.iter().any(|r| r.as_str() == id) || bound.contains(&id)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[Value]) -> Vec<&str> {
        list.iter().map(|r| r["id"].as_str().unwrap()).collect()
    }

    #[test]
    fn shared_bus_is_kept_while_the_other_encoder_still_uses_it() {
        let params = json!({
            "encoderCapability": "absent",
            "motorEncoderResource": "USART2",
            "outputEncoderCapability": "present",
            "outputEncoderResource": "USART2",
            "customDrivers": []
        });
        let mut list = vec![json!({"id": "USART2"}), json!({"id": "current-0"})];
        release_resources(&params, &mut list, &["USART2".to_owned()]);
        assert_eq!(ids(&list), ["USART2", "current-0"]);
    }

    #[test]
    fn dual_encoder_device_puts_both_shafts_on_its_port() {
        let mut params =
            json!({"encoderCapability": "absent", "outputEncoderCapability": "absent"});
        let mut list = Vec::new();
        let device = items(&catalog()["devices"])
            .iter()
            .find(|d| d["id"] == "gw")
            .unwrap();
        add_device(&mut params, &mut list, device, "motorEncoder");
        assert_eq!(list.len(), 1);
        assert_eq!(
            params["outputEncoderResource"],
            params["motorEncoderResource"]
        );
        assert!(c::shared_encoder(&params, &list));
    }

    #[test]
    fn bus_is_released_once_no_remaining_driver_binds_it() {
        let params = json!({
            "encoderCapability": "absent",
            "motorEncoderResource": "USART2",
            "outputEncoderCapability": "absent",
            "outputEncoderResource": "USART2",
            "customDrivers": [{"id": "custom-1", "resource": "UART5"}]
        });
        let mut list = vec![json!({"id": "USART2"}), json!({"id": "UART5"})];
        release_resources(&params, &mut list, &["USART2".to_owned()]);
        assert_eq!(ids(&list), ["UART5"]);
    }
}
