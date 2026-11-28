use super::assets::asset_picker;
use crate::app::Workbench;
use crate::views::algorithms as algorithms_view;
use crate::views::form::{
    self, fields, module_fields, section, select_field, text_field, unique_id,
};
use crate::views::hardware::drivers::bind_custom_driver;
use eframe::egui::{self, RichText};
use rtcore::configuration::{self as c, Configuration, catalog, items, label, string};
use serde_json::{Value, json};

impl Workbench {
    pub fn driver_view(&mut self, ui: &mut egui::Ui) {
        form::begin_form(ui);
        self.project.ensure_configuration();
        let config = self.project.configuration.as_mut().unwrap();
        asset_picker(ui, config, "driver");
        let previous_mcu = config.0["target"]["mcu"].clone();
        let id = config.0["catalog"]["activeDriverId"].clone();
        if let Some(driver) = config.0["catalog"]["drivers"]
            .as_array_mut()
            .and_then(|a| a.iter_mut().find(|a| a["id"] == id))
        {
            let before = driver.clone();
            let definitions = json!([
                text_field("name", rtcore::tr!("configuration.name")),
                select_field(
                    "mcu",
                    rtcore::tr!("configuration.mcu_model"),
                    catalog()["modelOptions"]["mcu"].clone()
                ),
                text_field("board", rtcore::tr!("configuration.board_version"))
            ]);
            fields(ui, "driver-identity", &definitions, driver);
            if driver != &before {
                if driver["mcu"] != before["mcu"] {
                    driver["vendor"] = c::mcu_definition(string(&driver["mcu"]))["vendor"].clone();
                }
                config.0["target"] =
                    json!({"vendor":driver["vendor"],"mcu":driver["mcu"],"board":driver["board"]});
            }
        } else {
            let definitions = json!([
                select_field(
                    "mcu",
                    rtcore::tr!("configuration.mcu_model"),
                    catalog()["modelOptions"]["mcu"].clone()
                ),
                text_field("board", rtcore::tr!("configuration.board_version"))
            ]);
            fields(ui, "target", &definitions, &mut config.0["target"]);
        }
        let mcu = string(&config.0["target"]["mcu"]).to_owned();
        if config.0["target"]["mcu"] != previous_mcu {
            config.0["target"]["vendor"] = c::mcu_definition(&mcu)["vendor"].clone();
            config.set_parameter(
                "bsp-platform",
                "architecture",
                c::mcu_definition(&mcu)["architecture"].clone(),
            );
        }
        section(ui, "clocks", rtcore::tr!("configuration.clocks"), |ui| {
            module_fields(ui, config, "bsp-platform", &["clockSource", "oscillatorHz"]);
            for core in items(&c::mcu_definition(&mcu)["cores"]) {
                let core_id = string(&core["id"]);
                let Some(definition) = items(&c::mcu_definition(&mcu)["coreFields"][core_id])
                    .iter()
                    .find(|f| f["key"] == "clockHz")
                else {
                    continue;
                };
                let mut field = definition.clone();
                field["label"] = json!(rtcore::tr!(
                    "configuration.core_clock",
                    core = label(&core["label"])
                ));
                fields(
                    ui,
                    core_id,
                    &json!([field]),
                    &mut config.parameters_mut("bsp-platform")["coreConfigs"][core_id],
                );
            }
        });
        resources_panel(ui, config);
        section(ui, "bsp-drivers", rtcore::tr!("hardware.drivers"), |ui| {
            crate::views::hardware::drivers(ui, config)
        });
    }
}

pub(in crate::views) fn motor_ntc_label(config: &Configuration) -> String {
    let raw = config.0["catalog"]["actuators"]
        .as_array()
        .and_then(|a| {
            a.iter()
                .find(|a| a["id"] == config.0["catalog"]["activeActuatorId"])
        })
        .map(|a| string(&a["motor"]["ntcModel"]).to_owned())
        .unwrap_or_default();
    match raw.as_str() {
        "" | "unselected" => String::new(),
        raw => items(&catalog()["ntcModels"])
            .iter()
            .find(|m| string(&m["value"]) == raw)
            .map(|m| label(&m["label"]).to_owned())
            .unwrap_or_else(|| raw.to_owned()),
    }
}

pub(in crate::views) fn resources_panel(ui: &mut egui::Ui, config: &mut Configuration) {
    let mcu = string(&config.0["target"]["mcu"]).to_owned();
    let mut resources = config.parameters("bsp-peripherals")["resources"].clone();
    let list = resources.as_array_mut().unwrap();
    let motor_ntc = motor_ntc_label(config);
    let active_driver_id = config.0["catalog"]["activeDriverId"].clone();
    let mut driver_asset = config.0["catalog"]["drivers"]
        .as_array()
        .and_then(|a| a.iter().find(|d| d["id"] == active_driver_id))
        .cloned();
    let driver_defs = |keys: &[&str]| {
        json!(
            items(&catalog()["equipment"]["driver"])
                .iter()
                .filter(|f| keys.contains(&string(&f["key"])))
                .cloned()
                .collect::<Vec<_>>()
        )
    };
    if mcu.is_empty() {
        ui.label(rtcore::tr!("configuration.select_mcu"));
    }
    for (group, title) in [
        ("phase-current", rtcore::tr!("hardware.current_sampling")),
        ("voltage", rtcore::tr!("hardware.voltage_sampling")),
        ("temperature", rtcore::tr!("hardware.temperature_sampling")),
        ("predriver", rtcore::tr!("hardware.predriver")),
        ("pwm", "PWM"),
        ("flash", "FLASH"),
    ] {
        section(ui, group, title, |ui| {
            if group == "predriver" {
                let mut field = c::field("bsp-drivers", "gateDriverEnablePin").clone();
                field["type"] = json!("select");
                let pins = items(&c::mcu_definition(&mcu)["routes"])
                    .iter()
                    .find(|r| r["kind"] == "gpio")
                    .map(|r| &r["pins"]["IO"])
                    .unwrap_or(&Value::Null);
                field["options"] = json!(
                    items(pins)
                        .iter()
                        .map(|pin| json!({"value":pin,"label":pin}))
                        .collect::<Vec<_>>()
                );
                fields(
                    ui,
                    "gate-pin",
                    &json!([field]),
                    config.parameters_mut("bsp-drivers"),
                );
                return;
            }
            if group == "flash" {
                super::flash::show(ui, config);
                return;
            }
            if group == "phase-current" {
                let count = list
                    .iter()
                    .filter(|r| r["preset"] == "phase-current")
                    .count();
                let mut state = json!({"count":count});
                fields(
                    ui,
                    "count",
                    &json!([select_field(
                        "count",
                        rtcore::tr!("hardware.channel_count"),
                        json!([
                            {"value":1,"label":rtcore::tr!("hardware.single_shunt")},{"value":2,"label":rtcore::tr!("hardware.dual_shunt")},{"value":3,"label":rtcore::tr!("hardware.triple_shunt")}
                        ])
                    )]),
                    &mut state,
                );
                let next = state["count"].as_u64().unwrap_or(count as u64) as usize;
                if next != count {
                    config.set_parameter(
                        "bsp-peripherals",
                        "currentTopology",
                        json!(match next {
                            1 => "single_shunt",
                            2 => "two_shunt",
                            _ => "three_shunt",
                        }),
                    );
                    let mut remaining = next;
                    list.retain(|r| {
                        if r["preset"] == "phase-current" {
                            if remaining > 0 {
                                remaining -= 1;
                                true
                            } else {
                                false
                            }
                        } else {
                            true
                        }
                    });
                    for _ in 0..remaining {
                        add_preset(list, "phase-current");
                    }
                }
            }
            if group == "temperature" {
                let template_name = items(&catalog()["resourcePresets"])
                    .iter()
                    .find(|p| p["id"] == "temperature")
                    .map(|p| label(&p["template"]["name"]).to_owned())
                    .unwrap_or_default();
                let default_location = label(&catalog()["temperatureLocations"][0]).to_owned();
                let taken: Vec<String> = list
                    .iter()
                    .filter(|r| r["preset"] == "temperature")
                    .map(|r| {
                        let n = string(&r["name"]);
                        if n.is_empty() || n == template_name {
                            default_location.clone()
                        } else {
                            n.to_owned()
                        }
                    })
                    .collect();
                let is_taken = |name: &str| taken.iter().any(|n| n == name);
                let locations = items(&catalog()["temperatureLocations"]);
                if locations.iter().all(|location| is_taken(label(location))) {
                    ui.add_enabled(
                        false,
                        egui::Button::new(rtcore::tr!("configuration.add_temperature")),
                    );
                } else {
                    ui.menu_button(rtcore::tr!("configuration.add_temperature"), |ui| {
                        for location in locations {
                            let name = label(location);
                            if is_taken(name) {
                                ui.add_enabled(false, egui::Button::new(name));
                            } else if ui.button(name).clicked() {
                                let r = add_preset(list, "temperature");
                                r["name"] = json!(name);
                                r["settings"]["dividerOhm"] = json!(if name == default_location {
                                    3300
                                } else {
                                    10000
                                });
                                ui.close();
                            }
                        }
                    });
                }
            }
            if group == "pwm" {
                module_fields(ui, config, "bsp-peripherals", &["pwmHz", "deadtimeNs"]);
            }
            if group == "voltage"
                && let Some(driver) = driver_asset.as_mut()
            {
                fields(
                    ui,
                    "driver-voltage",
                    &driver_defs(&[
                        "busVoltageV",
                        "busVoltageRangeV",
                        "busVoltageScale",
                        "terminalVoltageScale",
                    ]),
                    driver,
                );
            }
            let mut remove = None;
            let snapshot = list.clone();
            let gate = string(&config.parameters("bsp-drivers")["gateDriverEnablePin"]);
            let mut index = 0;
            for resource in list.iter_mut().filter(|r| resource_group(r, gate) == group) {
                let id = string(&resource["id"]).to_owned();
                let title = if group == "phase-current" {
                    index += 1;
                    rtcore::tr!("hardware.channel_number", number = index)
                } else {
                    resource_title(resource)
                };
                ui.push_id(&id, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(title)
                                .font(crate::theme::heading_font(14.0))
                                .strong(),
                        );
                        if !matches!(group, "phase-current" | "voltage" | "pwm")
                            && ui
                                .small_button(rtcore::tr!("configuration.remove"))
                                .clicked()
                        {
                            remove = Some(id.clone());
                        }
                    });
                    resource_editor(ui, resource, &mcu, &snapshot, &motor_ntc);
                    ui.add_space(4.0);
                });
            }
            if let Some(id) = remove {
                list.retain(|r| r["id"] != id);
            }
            if group == "phase-current" {
                algorithms_view::fixed_fields_with(
                    ui,
                    config,
                    "current_calibration",
                    |ui, config| {
                        module_fields(ui, config, "bsp-peripherals", &["adcOffsetDurationMs"]);
                        module_fields(ui, config, "app-fault", &["adcOffsetTolerancePercent"]);
                    },
                );
                if let Some(driver) = driver_asset.as_mut() {
                    let before_shunt = driver["shuntResistanceOhm"].clone();
                    let before_gain = driver["currentAmplifierGain"].clone();
                    fields(
                        ui,
                        "driver-current",
                        &driver_defs(&[
                            "maxCurrentA",
                            "shuntResistanceOhm",
                            "currentAmplifierGain",
                        ]),
                        driver,
                    );
                    if (driver["shuntResistanceOhm"] != before_shunt
                        || driver["currentAmplifierGain"] != before_gain)
                        && let (Some(shunt), Some(gain)) = (
                            driver["shuntResistanceOhm"].as_f64(),
                            driver["currentAmplifierGain"].as_f64(),
                        )
                        && shunt > 0.0
                        && gain > 0.0
                    {
                        driver["phaseCurrentScale"] = json!(1.0 / shunt / gain);
                    }
                }
            }
        });
    }
    if let Some(driver) = driver_asset
        && let Some(drivers) = config.0["catalog"]["drivers"].as_array_mut()
        && let Some(slot) = drivers.iter_mut().find(|d| d["id"] == driver["id"])
    {
        *slot = driver;
    }
    if resources != config.parameters("bsp-peripherals")["resources"] {
        let params = config.parameters_mut("bsp-drivers");
        for role in items(&catalog()["sensorRoles"]) {
            let prefix = string(&role["prefix"]);
            let binding = params[format!("{prefix}Resource")].clone();
            if !string(&binding).is_empty() {
                c::bind_driver(
                    params,
                    prefix,
                    items(&resources).iter().find(|r| r["id"] == binding),
                );
            }
        }
        if let Some(custom) = params["customDrivers"].as_array_mut() {
            for driver in custom {
                let binding = driver["resource"].clone();
                if !string(&binding).is_empty() {
                    bind_custom_driver(
                        driver,
                        items(&resources).iter().find(|r| r["id"] == binding),
                    );
                }
            }
        }
        config.set_parameter("bsp-peripherals", "resources", resources);
    }
}

pub(in crate::views) fn add_preset<'a>(list: &'a mut Vec<Value>, preset: &str) -> &'a mut Value {
    let definition = items(&catalog()["resourcePresets"])
        .iter()
        .find(|p| p["id"] == preset)
        .unwrap();
    let mut resource = c::localized(definition["template"].clone());
    resource["id"] = json!(unique_id(list, preset));
    list.push(resource);
    list.last_mut().unwrap()
}

fn resource_group<'a>(resource: &'a Value, gate: &str) -> &'a str {
    match string(&resource["preset"]) {
        "phase-current" => "phase-current",
        "bus-voltage" | "terminal-voltage" => "voltage",
        "temperature" => "temperature",
        "pwm" => "pwm",
        _ => {
            if resource["kind"] == "pwm" {
                "pwm"
            } else if resource["kind"] == "gpio"
                && !gate.is_empty()
                && resource["pins"]
                    .as_object()
                    .is_some_and(|p| p.values().any(|v| v == gate))
            {
                "predriver"
            } else {
                "other"
            }
        }
    }
}

fn resource_title(resource: &Value) -> String {
    if !string(&resource["name"]).is_empty() {
        return string(&resource["name"]).to_owned();
    }
    if !string(&resource["instance"]).is_empty() {
        return string(&resource["instance"]).to_owned();
    }
    items(&catalog()["resourceKinds"])
        .iter()
        .find(|r| r["id"] == resource["kind"])
        .map(|r| label(&r["title"]))
        .unwrap_or("—")
        .to_owned()
}

pub(in crate::views) fn resource_editor(
    ui: &mut egui::Ui,
    resource: &mut Value,
    mcu: &str,
    all: &[Value],
    motor_ntc_model: &str,
) {
    let editor_id = string(&resource["id"]).to_owned();
    ui.push_id(editor_id, |ui| {
        resource_editor_body(ui, resource, mcu, all, motor_ntc_model)
    });
}

fn is_motor_temperature(resource: &Value) -> bool {
    string(&resource["name"]) != label(&catalog()["temperatureLocations"][0])
}

fn resource_editor_body(
    ui: &mut egui::Ui,
    resource: &mut Value,
    mcu: &str,
    all: &[Value],
    motor_ntc_model: &str,
) {
    let kind = string(&resource["kind"]).to_owned();
    let routes = items(&c::mcu_definition(mcu)["routes"]);
    if resource["preset"] == "temperature" {
        let default = items(&catalog()["resourcePresets"])
            .iter()
            .find(|p| p["id"] == "temperature")
            .unwrap();
        let name = string(&resource["name"]);
        let name = if name.is_empty() || name == label(&default["template"]["name"]) {
            label(&catalog()["temperatureLocations"][0])
        } else {
            name
        };
        let mut location = json!({"name":name});
        let before_location = location.clone();
        let mut definitions = vec![select_field(
            "name",
            rtcore::tr!("configuration.measurement_location"),
            json!(
                items(&catalog()["temperatureLocations"])
                    .iter()
                    .map(|name| json!({"value":label(name),"label":name}))
                    .collect::<Vec<_>>()
            ),
        )];
        let motor_channel = is_motor_temperature(resource);
        if motor_channel && !motor_ntc_model.is_empty() {
            definitions.push(json!({
                "key": "ntcModel",
                "label": rtcore::tr!("configuration.ntc_model"),
                "type": "readonly",
                "defaultValue": motor_ntc_model
            }));
        }
        fields(ui, "temperature-name", &json!(definitions), &mut location);
        if location != before_location {
            resource["name"] = location["name"].clone();
        }
        if !motor_channel {
            fields(
                ui,
                "ntc",
                &json!([select_field(
                    "ntcModel",
                    rtcore::tr!("configuration.ntc_model"),
                    catalog()["ntcModels"].clone()
                )]),
                &mut resource["settings"],
            );
        }
        fields(
            ui,
            "temperature-divider",
            &json!([{"key":"dividerOhm","label":"分压电阻","type":"number","unit":"Ω","min":1,"max":1000000}]),
            &mut resource["settings"],
        );
    }
    let opts = json!(
        routes
            .iter()
            .filter(|r| r["kind"] == kind)
            .map(|route| {
                let owner = all.iter().find(|other| {
                    other["id"] != resource["id"] && other["instance"] == route["instance"]
                });
                let occupied = !matches!(kind.as_str(), "adc" | "gpio") && owner.is_some();
                let text = match owner {
                    Some(other) if occupied => {
                        let name = if string(&other["name"]).is_empty() {
                            string(&other["id"])
                        } else {
                            string(&other["name"])
                        };
                        rtcore::tr!(
                            "configuration.instance_in_use",
                            instance = string(&route["instance"]),
                            owner = name
                        )
                    }
                    _ => string(&route["instance"]).to_owned(),
                };
                json!({"value":route["instance"],"label":text,"disabled":occupied})
            })
            .collect::<Vec<_>>()
    );
    let old = resource["instance"].clone();
    fields(
        ui,
        "instance",
        &json!([select_field(
            "instance",
            if kind == "adc" {
                "ADC"
            } else {
                rtcore::tr!("configuration.peripheral_instance")
            },
            opts
        )]),
        resource,
    );
    if resource["instance"] != old {
        let route = routes
            .iter()
            .find(|r| r["kind"] == kind && r["instance"] == resource["instance"]);
        if let Some(route) = route {
            resource["pins"]
                .as_object_mut()
                .unwrap()
                .retain(|signal, pin| items(&route["pins"][signal]).contains(pin));
        }
    }
    let route = routes
        .iter()
        .find(|r| r["kind"] == kind && r["instance"] == resource["instance"])
        .unwrap_or(&Value::Null);
    if kind == "adc" {
        let channel = resource["pins"]
            .as_object()
            .and_then(|p| {
                p.keys()
                    .find(|s| s.starts_with("INP") || s.starts_with("INN"))
            })
            .cloned()
            .unwrap_or_default();
        let mut state = json!({"channel":channel});
        let opts = json!(
            route["pins"]
                .as_object()
                .into_iter()
                .flat_map(|p| p.keys())
                .filter(|s| s.starts_with("INP") || s.starts_with("INN"))
                .map(|channel| json!({"value":channel,"label":channel}))
                .collect::<Vec<_>>()
        );
        fields(
            ui,
            "channel",
            &json!([select_field(
                "channel",
                rtcore::tr!("hardware.adc_channel"),
                opts
            )]),
            &mut state,
        );
        let next = string(&state["channel"]);
        if next != channel {
            resource["pins"].as_object_mut().unwrap().remove(&channel);
            resource["pins"][next] = json!("");
        }
        if !next.is_empty() {
            pin_field(
                ui,
                resource,
                next,
                rtcore::tr!("hardware.sampling_pin"),
                route,
                all,
            );
        }
    } else {
        let mut signals = items(&route["layout"]["primary"])
            .iter()
            .map(|v| string(v).to_owned())
            .collect::<Vec<_>>();
        for pair in items(&route["layout"]["pairs"]) {
            signals.push(string(&pair["complementary"]).to_owned());
        }
        for signal in resource["pins"]
            .as_object()
            .into_iter()
            .flat_map(|p| p.keys())
        {
            if !signals.contains(signal) {
                signals.push(signal.clone());
            }
        }
        if route.is_null() && signals.is_empty() {
            ui.label(rtcore::tr!("configuration.select_peripheral"));
        }
        for signal in signals {
            pin_field(ui, resource, &signal, &signal, route, all);
        }
    }
    let definition = items(&catalog()["resourcePresets"])
        .iter()
        .find(|r| r["id"] == resource["preset"])
        .or_else(|| {
            items(&catalog()["resourceKinds"])
                .iter()
                .find(|r| r["id"] == kind)
        })
        .unwrap_or(&Value::Null);
    let definitions = definition
        .get("visibleFields")
        .unwrap_or(&definition["fields"]);
    let settings = json!(
        items(definitions)
            .iter()
            .filter(|field| !matches!(string(&field["key"]), "parity" | "stopBits" | "physical"))
            .map(|field| {
                let mut field = field.clone();
                let options = &route["settings"][string(&field["key"])];
                if options.is_array() {
                    field["options"] = options.clone();
                    field["type"] = json!("select");
                }
                field
            })
            .collect::<Vec<_>>()
    );
    fields(ui, "settings", &settings, &mut resource["settings"]);
}

fn pin_field(
    ui: &mut egui::Ui,
    resource: &mut Value,
    signal: &str,
    title: &str,
    route: &Value,
    all: &[Value],
) {
    let mut options =
        vec![json!({"value":"none","label":rtcore::tr!("configuration.unconnected")})];
    options.extend(items(&route["pins"][signal]).iter().map(|pin| {
        let busy = all.iter().any(|r| {
            r["pins"].as_object().is_some_and(|pins| {
                pins.iter()
                    .any(|(s, p)| p == pin && (r["id"] != resource["id"] || s != signal))
            })
        });
        json!({"value":pin,"label":pin,"disabled":busy})
    }));
    fields(
        ui,
        signal,
        &json!([select_field(signal, title, json!(options))]),
        &mut resource["pins"],
    );
}
