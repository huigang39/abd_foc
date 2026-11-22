use crate::views::form::unique_id;
use crate::widgets as w;
use eframe::egui;
use rtcore::configuration::{Configuration, items, string};
use serde_json::json;

pub(in crate::views) fn communication(ui: &mut egui::Ui, config: &mut Configuration) {
    let mut params = config.parameters("app-communication").clone();
    let buses = params["buses"].as_array_mut().unwrap();
    let had_buses = !buses.is_empty();
    ui.menu_button(rtcore::tr!("configuration.add_bus"), |ui| {
        for (name, transport, protocol) in [
            ("CANopen", "can", "canopen"),
            ("EtherCAT", "ethercat", "ethercat"),
        ] {
            let occupied = buses
                .iter()
                .any(|b| b["transport"] == json!(transport) && b["protocol"] == json!(protocol));
            if ui
                .add_enabled(!occupied, egui::Button::new(name))
                .clicked()
            {
                let id = unique_id(buses, "comms");
                buses.push(
                    json!({"id":id,"name":name,"transport":transport,"protocol":protocol,"timeoutMs":null}),
                );
                ui.close();
            }
        }
    });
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
            |_ui, _remove_bus| {},
        );
        if remove_bus {
            remove = Some(bus_id);
        }
    }
    if let Some(id) = remove {
        buses.retain(|b| b["id"] != id);
    }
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
    }
}
