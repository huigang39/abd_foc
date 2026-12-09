use super::assets::asset_picker;
use crate::app::Workbench;
use crate::gui::{self, RichText};
use crate::views::algorithms as algorithms_view;
use crate::views::board::drivers::bind_custom_driver;
use crate::views::form::{
    self, fields, module_fields, section, select_field, text_field, unique_id,
};
use crate::widgets as w;
use abd_core::configuration::{self as c, Configuration, catalog, items, label, string};
use serde_json::{Value, json};



fn supported_mcu_options() -> Value {
    json!(
        items(&catalog()["modelOptions"]["mcu"])
            .iter()
            .filter(|option| abd_core::platforms::for_mcu(string(&option["value"])).is_some())
            .cloned()
            .collect::<Vec<_>>()
    )
}

impl Workbench {
    pub fn board_view(&mut self, ui: &mut gui::Ui) {
        form::begin_form(ui);
        self.configuration.project.ensure_configuration();
        let config = self.configuration.project.configuration.as_mut().unwrap();
        asset_picker(ui, config, "driver");
        let previous_mcu = config.0["target"]["mcu"].clone();
        let id = config.0["catalog"]["activeDriverId"].clone();
        let saved = form::saved(ui);
        let saved_driver = form::member(&saved["configuration"]["catalog"]["drivers"], &id);
        if let Some(driver) = config.0["catalog"]["drivers"]
            .as_array_mut()
            .and_then(|a| a.iter_mut().find(|a| a["id"] == id))
        {
            let before = driver.clone();
            let definitions = json!([
                text_field("name", abd_core::tr!("configuration.name")),
                select_field(
                    "mcu",
                    abd_core::tr!("configuration.mcu_model"),
                    supported_mcu_options()
                ),
                text_field("board", abd_core::tr!("configuration.board_version"))
            ]);
            fields(ui, "driver-identity", &definitions, driver, saved_driver);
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
                    abd_core::tr!("configuration.mcu_model"),
                    supported_mcu_options()
                ),
                text_field("board", abd_core::tr!("configuration.board_version"))
            ]);
            fields(
                ui,
                "target",
                &definitions,
                &mut config.0["target"],
                &form::saved(ui)["configuration"]["target"],
            );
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
        section(ui, "clocks", abd_core::tr!("configuration.clocks"), |ui| {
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
                field["label"] = json!(abd_core::tr!(
                    "configuration.core_clock",
                    core = label(&core["label"])
                ));
                fields(
                    ui,
                    core_id,
                    &json!([field]),
                    &mut config.parameters_mut("bsp-platform")["coreConfigs"][core_id],
                    &form::saved(ui)["configuration"]["instances"]["bsp-platform"]["parameters"]["coreConfigs"]
                        [core_id],
                );
            }
        });
        resources_panel(ui, config);
        section(ui, "bsp-drivers", abd_core::tr!("hardware.drivers"), |ui| {
            crate::views::board::drivers(ui, config)
        });
    }
}

pub(in crate::views) fn resources_panel(ui: &mut gui::Ui, config: &mut Configuration) {
    let mcu = string(&config.0["target"]["mcu"]).to_owned();
    let mut resources = config.parameters("bsp-peripherals")["resources"].clone();
    let list = resources.as_array_mut().unwrap();
    let active_driver_id = config.0["catalog"]["activeDriverId"].clone();
    let saved = form::saved(ui);
    let saved_driver = form::member(
        &saved["configuration"]["catalog"]["drivers"],
        &active_driver_id,
    );
    let saved_count = json!({"count": items(&saved["configuration"]["instances"]["bsp-peripherals"]["parameters"]["resources"])
        .iter().filter(|r| r["preset"] == "phase-current").count()});
    let mut driver_asset = config.0["catalog"]["drivers"]
        .as_array()
        .and_then(|a| a.iter().find(|d| d["id"] == active_driver_id))
        .cloned();
    let driver_defs = |keys: &[&str]| {
        json!(
            abd_core::configuration_validation::equipment_fields("driver")
                .into_iter()
                .filter(|f| keys.contains(&string(&f["key"])))
                .collect::<Vec<_>>()
        )
    };
    if mcu.is_empty() {
        ui.label(abd_core::tr!("configuration.select_mcu"));
    }
    for (group, title) in [
        ("phase-current", abd_core::tr!("hardware.current_sampling")),
        ("voltage", abd_core::tr!("hardware.voltage_sampling")),
        ("temperature", abd_core::tr!("hardware.temperature_sampling")),
        ("predriver", abd_core::tr!("hardware.predriver")),
        ("pwm", "PWM"),
        ("flash", "FLASH"),
    ] {
        section(ui, group, title, |ui| {
            let mut add_temperature = None;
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
                    &form::saved(ui)["configuration"]["instances"]["bsp-drivers"]["parameters"],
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
                        abd_core::tr!("hardware.channel_count"),
                        json!([
                            {"value":1,"label":abd_core::tr!("hardware.single_shunt")},{"value":2,"label":abd_core::tr!("hardware.dual_shunt")},{"value":3,"label":abd_core::tr!("hardware.triple_shunt")}
                        ])
                    )]),
                    &mut state,
                    &saved_count,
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
                    saved_driver,
                );
            }
            let mut remove = None;
            let snapshot = list.clone();
            let gate = string(&config.parameters("bsp-drivers")["gateDriverEnablePin"]).to_owned();
            let mut index = 0;
            for resource in list
                .iter_mut()
                .filter(|r| resource_group(r, &gate) == group)
            {
                let id = string(&resource["id"]).to_owned();
                let phase_index = index;
                let title = if group == "phase-current" {
                    index += 1;
                    format!(
                        "{} · {} 相",
                        abd_core::tr!("hardware.channel_number", number = index),
                        c::phase_current_role(resource, phase_index).to_uppercase()
                    )
                } else {
                    resource_title(resource)
                };
                ui.push_id(&id, |ui| {
                    if matches!(group, "phase-current" | "voltage" | "pwm") {
                        w::outline_group(ui, &id, &title, |ui| {
                            ui.label(
                                RichText::new(&title)
                                    .font(crate::theme::heading_font(14.0))
                                    .strong(),
                            );
                            if group == "phase-current" {
                                phase_role_field(ui, resource, phase_index, &saved);
                            }
                            resource_editor(ui, resource, &mcu, &snapshot, config);
                            ui.add_space(4.0);
                        });
                    } else {
                        let mut removed = false;
                        w::removable_section(ui, &id, &title, 14.0, &mut removed, |ui, removed| {
                            if !removed {
                                resource_editor(ui, resource, &mcu, &snapshot, config);
                            }
                        });
                        if removed {
                            remove = Some(id.clone());
                        }
                    }
                });
            }
            if let Some(id) = remove {
                list.retain(|r| r["id"] != id);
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
                    add_temperature = Some(
                        ui.add_enabled_ui(false, |ui| {
                            w::add_button(ui, abd_core::tr!("configuration.add_temperature"))
                        })
                        .inner,
                    );
                } else {
                    add_temperature = Some(w::add_menu(
                        ui,
                        abd_core::tr!("configuration.add_temperature"),
                        |ui| {
                            for location in locations {
                                let name = label(location);
                                if w::menu_item(ui, name, !is_taken(name)) {
                                    let r = add_preset(list, "temperature");
                                    r["name"] = json!(name);
                                    r["settings"]["dividerOhm"] =
                                        json!(if name == default_location {
                                            3300
                                        } else {
                                            10000
                                        });
                                    ui.close();
                                }
                            }
                        },
                    ));
                }
            }
            if let Some(rect) = add_temperature {
                let temperatures = |resources: &[Value]| {
                    form::identities(
                        &resources
                            .iter()
                            .filter(|r| r["preset"] == "temperature")
                            .cloned()
                            .collect::<Vec<_>>(),
                    )
                };
                form::mark_changed(
                    ui,
                    &rect,
                    &temperatures(list),
                    &temperatures(items(
                        &saved["configuration"]["instances"]["bsp-peripherals"]["parameters"]["resources"],
                    )),
                );
            }
            if group == "phase-current" {
                algorithms_view::fixed_fields_with(
                    ui,
                    config,
                    "current_calibration",
                    |ui, config| {
                        module_fields(ui, config, "bsp-peripherals", &["adcOffsetDurationMs"]);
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
                        saved_driver,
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

fn phase_role_field(ui: &mut gui::Ui, resource: &mut Value, index: usize, saved: &Value) {
    let current = c::phase_current_role(resource, index).to_owned();
    let saved_resource = form::member(
        &saved["configuration"]["instances"]["bsp-peripherals"]["parameters"]["resources"],
        &resource["id"],
    );
    let saved_state = if saved_resource.is_null() {
        json!({})
    } else {
        json!({"role": c::phase_current_role(saved_resource, index)})
    };
    let mut state = json!({"role": current});
    fields(
        ui,
        "phase-role",
        &json!([select_field(
            "role",
            "采样相",
            json!([
                {"value":"u","label":"U 相"},
                {"value":"v","label":"V 相"},
                {"value":"w","label":"W 相"}
            ])
        )]),
        &mut state,
        &saved_state,
    );
    if state["role"] != json!(current) {
        resource["role"] = state["role"].clone();
    }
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
    ui: &mut gui::Ui,
    resource: &mut Value,
    mcu: &str,
    all: &[Value],
    config: &mut Configuration,
) {
    let editor_id = string(&resource["id"]).to_owned();
    let drv8353 = c::is_drv8353_spi_resource(config.parameters("bsp-drivers"), resource);
    if drv8353 {
        if resource["settings"]["mode"] != json!("1") {
            resource["settings"]["mode"] = json!("1");
        }
        if resource["settings"]["wordBits"] != json!(16) {
            resource["settings"]["wordBits"] = json!(16);
        }
    }
    let actuator_id = config.0["catalog"]["activeActuatorId"].clone();
    let saved = form::saved(ui);
    let saved_motor = &form::member(
        &saved["configuration"]["catalog"]["actuators"],
        &actuator_id,
    )["motor"];
    let motor = config.0["catalog"]["actuators"]
        .as_array_mut()
        .and_then(|actuators| actuators.iter_mut().find(|a| a["id"] == actuator_id))
        .and_then(|actuator| actuator.get_mut("motor"));
    ui.push_id(editor_id, |ui| {
        resource_editor_body(ui, resource, mcu, all, motor, saved_motor, drv8353)
    });
}

fn is_motor_temperature(resource: &Value) -> bool {
    if let Some(role) = resource["role"].as_str() {
        role == "motor"
    } else {
        string(&resource["name"]) != label(&catalog()["temperatureLocations"][0])
    }
}

fn resource_editor_body(
    ui: &mut gui::Ui,
    resource: &mut Value,
    mcu: &str,
    all: &[Value],
    motor: Option<&mut Value>,
    saved_motor: &Value,
    drv8353: bool,
) {
    let saved = form::saved(ui);
    let saved_resource = form::member(
        &saved["configuration"]["instances"]["bsp-peripherals"]["parameters"]["resources"],
        &resource["id"],
    );
    let kind = string(&resource["kind"]).to_owned();
    let routes = items(&c::mcu_definition(mcu)["routes"]);
    let generic = abd_core::platforms::for_mcu(mcu)
        .is_some_and(|p| p.backend == abd_core::platforms::Backend::Gcc);
    if generic {
        let options = match string(&resource["preset"]) {
            "phase-current" => json!([]),
            "temperature" => {
                json!([{"value":"inverter","label":"逆变器"},{"value":"motor","label":"电机"}])
            }
            _ => json!([]),
        };
        if !items(&options).is_empty() {
            fields(
                ui,
                "resource-role",
                &json!([select_field("role", "采样对象", options)]),
                resource,
                saved_resource,
            );
        }
    }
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
        let saved_name = string(&saved_resource["name"]);
        let saved_name =
            if saved_name.is_empty() || saved_name == label(&default["template"]["name"]) {
                label(&catalog()["temperatureLocations"][0])
            } else {
                saved_name
            };
        let saved_location = if saved_resource.is_null() {
            Value::Null
        } else {
            json!({"name":saved_name})
        };
        let before_location = location.clone();
        let definitions = [select_field(
            "name",
            abd_core::tr!("configuration.measurement_location"),
            json!(
                items(&catalog()["temperatureLocations"])
                    .iter()
                    .map(|name| json!({"value":label(name),"label":name}))
                    .collect::<Vec<_>>()
            ),
        )];
        fields(
            ui,
            "temperature-name",
            &json!(definitions),
            &mut location,
            &saved_location,
        );
        if location != before_location {
            resource["name"] = location["name"].clone();
        }
        let ntc_field = json!([select_field(
            "ntcModel",
            abd_core::tr!("configuration.ntc_model"),
            catalog()["ntcModels"].clone()
        )]);
        if is_motor_temperature(resource) {
            ui.add_enabled_ui(motor.is_some(), |ui| {
                let mut empty = json!({});
                fields(
                    ui,
                    "ntc",
                    &ntc_field,
                    motor.unwrap_or(&mut empty),
                    saved_motor,
                );
            })
            .response
            .on_disabled_hover_text(abd_core::tr!("configuration.select_actuator"));
        } else {
            fields(
                ui,
                "ntc",
                &ntc_field,
                &mut resource["settings"],
                &saved_resource["settings"],
            );
        }
        fields(
            ui,
            "temperature-divider",
            &json!([{"key":"dividerOhm","label":"分压电阻","type":"number","unit":"Ω","min":1,"max":1000000}]),
            &mut resource["settings"],
            &saved_resource["settings"],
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
                        abd_core::tr!(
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
                abd_core::tr!("configuration.peripheral_instance")
            },
            opts
        )]),
        resource,
        saved_resource,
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
        let channels = adc_channels(route);
        let channel = adc_channel(resource, &channels).to_owned();
        let mut state = json!({"channel":channel});
        let saved_route =
            items(&c::mcu_definition(string(&saved["configuration"]["target"]["mcu"]))["routes"])
                .iter()
                .find(|route| {
                    route["kind"] == "adc" && route["instance"] == saved_resource["instance"]
                })
                .unwrap_or(&Value::Null);
        let saved_channel =
            json!({"channel":adc_channel(saved_resource, &adc_channels(saved_route))});
        let opts = json!(
            channels
                .iter()
                .map(|channel| json!({"value":channel,"label":channel}))
                .collect::<Vec<_>>()
        );
        fields(
            ui,
            "channel",
            &json!([select_field(
                "channel",
                abd_core::tr!("hardware.adc_channel"),
                opts
            )]),
            &mut state,
            &saved_channel,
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
                abd_core::tr!("hardware.sampling_pin"),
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
            ui.label(abd_core::tr!("configuration.select_peripheral"));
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
            .filter(|field| !(drv8353 && matches!(string(&field["key"]), "mode" | "wordBits")))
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
    fields(
        ui,
        "settings",
        &settings,
        &mut resource["settings"],
        &saved_resource["settings"],
    );
}

fn adc_channels(route: &Value) -> Vec<&str> {
    let primary = items(&route["layout"]["primary"]);
    if !primary.is_empty() {
        return primary
            .iter()
            .filter_map(Value::as_str)
            .filter(|channel| route["pins"].get(*channel).is_some())
            .collect();
    }

    route["pins"]
        .as_object()
        .into_iter()
        .flat_map(|pins| pins.keys())
        .filter(|signal| signal.starts_with("INP") || signal.starts_with("INN"))
        .map(String::as_str)
        .collect()
}

fn adc_channel<'a>(resource: &'a Value, channels: &[&str]) -> &'a str {
    resource["pins"]
        .as_object()
        .and_then(|pins| {
            pins.keys()
                .find(|channel| channels.contains(&channel.as_str()))
        })
        .map(String::as_str)
        .unwrap_or_default()
}

fn pin_field(
    ui: &mut gui::Ui,
    resource: &mut Value,
    signal: &str,
    title: &str,
    route: &Value,
    all: &[Value],
) {
    let saved = form::saved(ui);
    let saved_resource = form::member(
        &saved["configuration"]["instances"]["bsp-peripherals"]["parameters"]["resources"],
        &resource["id"],
    );
    let mut options =
        vec![json!({"value":"none","label":abd_core::tr!("configuration.unconnected")})];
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
        &saved_resource["pins"],
    );
}
