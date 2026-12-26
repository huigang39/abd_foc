use super::{find_option, tr, tr_format};
use crate::{
    configuration,
    module_layout::{Group, PAGES},
};
use serde_json::{Value, json};

fn english_module(id: &str) -> (&'static str, &'static str) {
    match id {
        "actuator" => ("Actuator", "Motor, gearbox and sensor parameters"),
        "board" => ("Driver board", "MCU, pins, peripherals and device drivers"),
        "algo-current" => (
            "Current loop",
            "Electrical angle and d/q current regulation",
        ),
        "algo-control" => ("Control loops", "Torque, PD, velocity and position control"),
        "algo-modulation" => ("Modulator", "SVPWM and SPWM duty cycles"),
        "algo-observer" => ("Observer", "Electrical state estimation"),
        "algo-filter" => ("Filter", "Low-pass and notch filters"),
        "algo-compensator" => ("Compensator", "Friction and torque ripple compensation"),
        "algo-calibration" => (
            "Calibration",
            "Encoder calibration, electrical zero and identification",
        ),
        "app-scheduler" => ("Scheduler", "Sampling interrupts and periodic tasks"),
        "app-state" => ("State machine", "CiA 402 states, enable and output control"),
        "app-communication" => (
            "Communication",
            "J-Link, EtherCAT and CAN-FD commands and feedback",
        ),
        "app-fault" => ("Faults", "Detection, protection and recovery"),
        _ => ("", ""),
    }
}

fn configuration_modules(detailed: bool) -> Vec<Value> {
    PAGES
        .iter()
        .filter_map(|page| {
            if page.group == Group::Sdo {
                return None;
            }
            let layer = page.group.layer();
            let (name, summary) = english_module(page.id);
            let mut row = json!({"id":page.id,"layer":layer,"title":tr(name,page.title())});
            if detailed {
                row["summary"] = tr(summary, page.purpose).into();
                row["directory"] = page.directory().into();
                if page.modules.len() > 1 {
                    row["components"] = json!(page.modules);
                }
            }
            Some(row)
        })
        .collect()
}

fn select_module(entries: Vec<Value>, filter: Option<&str>) -> Result<Value, String> {
    let Some(id) = filter else {
        return Ok(Value::Array(entries));
    };
    let mut entry = entries
        .into_iter()
        .find(|item| item["id"] == id || item["title"] == id)
        .ok_or_else(|| {
            tr_format!(
                "Unknown module \"{id}\". Run rtcode catalog modules to list IDs.",
                "没有找到模块\"{id}\", 运行 rtcode catalog modules 查看模块 ID"
            )
        })?;
    if let Some(page) = crate::module_layout::page_for_module(entry["id"].as_str().unwrap()) {
        if page.modules.len() == 1 {
            if let Some(fields) = configuration::module(page.id).as_object() {
                for (key, value) in fields {
                    if key != "order" && entry.get(key).is_none() {
                        entry[key] = value.clone();
                    }
                }
            }
        } else if !page.modules.is_empty() {
            entry["params"] = Value::Array(
                page.modules
                    .iter()
                    .flat_map(|mid| {
                        let mod_def = configuration::module(mid);
                        configuration::items(&mod_def["params"])
                            .iter()
                            .map(|field| {
                                let mut item = field.clone();
                                item["moduleId"] = (*mid).into();
                                item
                            })
                            .collect::<Vec<_>>()
                    })
                    .collect(),
            );
        }
    }
    Ok(entry)
}

pub(super) fn run_catalog(args: &[String]) -> Result<Value, String> {
    let positional = args
        .get(1)
        .filter(|item| !item.starts_with('-'))
        .map(String::as_str);
    let kind_opt = find_option(args, "--kind");
    let kind = kind_opt.as_deref().or(positional).unwrap_or("summary");
    let filter_id = find_option(args, "--id");
    if kind == "modules" {
        let entries = configuration_modules(true);
        return select_module(entries, filter_id.as_deref());
    }

    let catalog = configuration::catalog();
    let platforms: Vec<Value> = crate::platforms::registry()
        .platforms
        .iter()
        .map(|v| json!(v))
        .collect();
    let mcus = configuration::items(&catalog["mcus"]);
    let boards = configuration::items(&catalog["boardPresets"]);
    let actuators = configuration::items(&catalog["actuatorPresets"]);
    let select_by_id = |items: &[Value], key: &str| -> Result<Value, String> {
        if let Some(target) = &filter_id {
            items
                .iter()
                .find(|item| {
                    item[key].as_str() == Some(target.as_str())
                        || item["name"].as_str() == Some(target.as_str())
                        || item["model"].as_str() == Some(target.as_str())
                })
                .cloned()
                .ok_or_else(|| {
                    tr_format!(
                        "No {kind} entry matches \"{target}\"",
                        "未找到标识为\"{target}\"的 {kind} 定义"
                    )
                })
        } else {
            Ok(Value::Array(items.to_vec()))
        }
    };

    match kind {
        "summary" => Ok(json!({
            "platforms": platforms.iter().map(|item| json!({
                "id": item["id"],
                "name": item["name"],
                "backend": item["backend"],
                "mcuPrefixes": item["mcuPrefixes"]
            })).collect::<Vec<_>>(),
            "mcus": mcus.iter().map(|item| json!({
                "mcu": item["mcu"],
                "prefix": item["prefix"],
                "architecture": item["architecture"],
                "vendor": item["vendor"]
            })).collect::<Vec<_>>(),
            "boards": boards.iter().map(|item| json!({
                "id": item["id"],
                "name": item["name"],
                "mcu": item["driver"]["mcu"],
                "vendor": item["driver"]["vendor"]
            })).collect::<Vec<_>>(),
            "actuators": actuators.iter().map(|item| {
                let asset = if item["asset"].is_object() { &item["asset"] } else { item };
                let peak_i = asset["motor"]
                    .get("maxCurrentA")
                    .filter(|v| !v.is_null())
                    .or_else(|| asset["motor"].get("peakCurrentA"))
                    .cloned()
                    .unwrap_or(Value::Null);
                let rated_i = asset["motor"].get("ratedCurrentA").cloned().unwrap_or(Value::Null);
                let max_t = asset["reducer"]
                    .get("maxOutputTorqueNm")
                    .cloned()
                    .unwrap_or(Value::Null);
                json!({
                    "id": asset["id"],
                    "name": asset["name"],
                    "gearRatio": asset["reducer"]["ratio"],
                    "ratedCurrentA": rated_i,
                    "peakCurrentA": peak_i,
                    "maxOutputTorqueNm": max_t
                })
            }).collect::<Vec<_>>(),
            "modules": configuration_modules(false)
        })),
        "platforms" => select_by_id(&platforms, "id"),
        "mcus" => select_by_id(mcus, "mcu"),
        "boards" => select_by_id(boards, "id"),
        "actuators" => {
            if let Some(target) = &filter_id {
                actuators
                    .iter()
                    .find(|item| {
                        let asset = if item["asset"].is_object() {
                            &item["asset"]
                        } else {
                            item
                        };
                        asset["id"].as_str() == Some(target.as_str())
                            || asset["name"].as_str() == Some(target.as_str())
                    })
                    .cloned()
                    .ok_or_else(|| {
                        tr_format!(
                            "Actuator \"{target}\" was not found",
                            "未找到标识为\"{target}\"的 actuators 定义"
                        )
                    })
            } else {
                Ok(Value::Array(actuators.to_vec()))
            }
        }
        _ => Err(tr_format!(
            "Unknown catalog type \"{kind}\". Choose summary, platforms, mcus, boards, actuators or modules.",
            "未知 catalog 类型\"{kind}\". 可选: summary, platforms, mcus, boards, actuators, modules"
        )),
    }
}
