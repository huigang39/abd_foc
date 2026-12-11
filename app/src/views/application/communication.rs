use crate::gui;
use crate::views::form::{self, unique_id};
use crate::widgets as w;
use abd_core::configuration::{Configuration, items, string};
use serde_json::json;

pub(in crate::views) fn communication(ui: &mut gui::Ui, config: &mut Configuration) {
    let was_shared = abd_core::communication::enabled(&config.0, "shared_memory");
    let mut params = config.parameters("app-communication").clone();
    let buses = params["buses"].as_array_mut().unwrap();
    let had_buses = !buses.is_empty();
    let ethercat_supported =
        abd_core::platforms::for_project(&config.0).is_some_and(|p| p.supports("ethercat"));
    let shared_supported = abd_core::communication::supports_shared_memory(&config.0);
    if !ethercat_supported && buses.iter().any(|bus| bus["transport"] == "ethercat") {
        ui.colored_label(
            gui::Color32::from_rgb(210, 55, 55),
            "当前平台未提供 EtherCAT 支持",
        );
    }
    let mut remove = None;
    for bus in buses.iter_mut() {
        let bus_id = string(&bus["id"]).to_owned();
        let bus_title = string(&bus["name"]).to_owned();
        let mut remove_bus = false;
        w::removable_section(
            ui,
            bus_id.as_str(),
            bus_title.as_str(),
            14.0,
            &mut remove_bus,
            |ui, _remove_bus| {
                let mut choices = vec![
                    json!({"value":"ethercat","label":"EtherCAT","disabled":!ethercat_supported}),
                ];
                if shared_supported {
                    choices.push(json!({"value":"shared_memory","label":"共享内存"}));
                }
                let before = bus["transport"].clone();
                let saved = &form::saved(ui)["configuration"]["instances"]["app-communication"]["parameters"]
                    ["buses"];
                let baseline = items(saved)
                    .iter()
                    .find(|row| row["id"] == bus["id"])
                    .map_or(&serde_json::Value::Null, |row| &row["transport"]);
                w::field_modified(ui, "通信方式", bus["transport"] != *baseline, |ui| {
                    form::choice(ui, "transport", &mut bus["transport"], &json!(choices));
                });
                if bus["transport"] != before {
                    let shared = bus["transport"] == "shared_memory";
                    bus["name"] = json!(if shared { "共享内存" } else { "EtherCAT" });
                    bus["protocol"] = json!(if shared {
                        "neo_shared_memory"
                    } else {
                        "ethercat"
                    });
                }
            },
        );
        if remove_bus {
            remove = Some(bus_id);
        }
    }
    if let Some(id) = remove {
        buses.retain(|b| b["id"] != id);
    }
    let can_add_bus = buses.is_empty() && (ethercat_supported || shared_supported);
    let add = w::add_menu_enabled(
        ui,
        abd_core::tr!("configuration.add_bus"),
        can_add_bus,
        |ui| {
        let occupied = !buses.is_empty();
        if w::menu_item(ui, "EtherCAT", !occupied && ethercat_supported) {
            let id = unique_id(buses, "comms");
            buses.push(
                json!({"id":id,"name":"EtherCAT","transport":"ethercat","protocol":"ethercat","timeoutMs":50}),
            );
            ui.close();
        }
        if shared_supported && w::menu_item(ui, "共享内存", !occupied) {
            let id = unique_id(buses, "comms");
            buses.push(json!({"id":id,"name":"共享内存","transport":"shared_memory","protocol":"neo_shared_memory","timeoutMs":50}));
            ui.close();
        }
    });
    form::mark_changed(
        ui,
        &add,
        &form::identities(buses),
        &form::identities(items(
            &form::saved(ui)["configuration"]["instances"]["app-communication"]["parameters"]["buses"],
        )),
    );
    let first = buses.first().map(|b| b["id"].clone());
    if !had_buses
        && params["protocolBusId"] == ""
        && let Some(first) = first
    {
        params["protocolBusId"] = first;
    }
    if params != *config.parameters("app-communication") {
        let primary = items(&params["buses"])
            .iter()
            .find(|b| b["id"] == params["protocolBusId"])
            .cloned();
        if let Some(bus) = primary {
            let primary_core = abd_core::deployment::inspect(&config.0)
                .primary_core()
                .map(|c| c.id.clone())
                .unwrap_or_else(|| "cm7".into());
            if bus["transport"] == "shared_memory" {
                config.0["execution"]["assignments"]["app-communication"] = json!(primary_core);
            }
            params["bus"] = bus["transport"].clone();
            params["protocol"] = bus["protocol"].clone();
            config.0["design"]["protocol"]["transport"] = bus["transport"].clone();
        } else {
            params["protocolBusId"] = json!("");
            params["bus"] = json!("unselected");
            params["protocol"] = json!("raw");
        }
        let enabled = !items(&params["buses"]).is_empty();
        config.0["instances"]["app-communication"]["enabled"] = json!(enabled);
        config.0["instances"]["app-communication"]["runtimeEnabled"] = json!(enabled);
        *config.parameters_mut("app-communication") = params;
        let now_shared = abd_core::communication::enabled(&config.0, "shared_memory");
        let now_ethercat = abd_core::communication::enabled(&config.0, "ethercat");
        let spec = abd_core::deployment::inspect(&config.0);
        if now_shared && !was_shared && !spec.has_external_core() {
            if let Some(peer) = spec.cores.get(1) {
                let _ = abd_core::deployment::set_core_ownership(
                    &mut config.0,
                    &peer.id,
                    abd_core::deployment::CoreOwnership::External,
                );
            }
        } else if now_ethercat && spec.has_external_core() {
            for peer in spec.cores.iter().skip(1) {
                let _ = abd_core::deployment::set_core_ownership(
                    &mut config.0,
                    &peer.id,
                    abd_core::deployment::CoreOwnership::Managed,
                );
            }
        } else {
            abd_core::deployment::sync_active_profile(&mut config.0);
        }
    }
}
