use crate::views::form::{fields, options, select_field, unique_id};
use crate::widgets as w;
use eframe::egui;
use rtcore::configuration::{self as c, Configuration, catalog, items, label, string};
use rtcore::firmware_policy::{FAULT_CATEGORIES, fault_category, fault_description};
use serde_json::json;

pub(in crate::views) fn fault(ui: &mut egui::Ui, config: &mut Configuration) {
    let period = rtcore::control_timing::period_us(&config.0);
    let mut timing = config.parameters("app-fault").clone();
    let timing_before = timing.clone();
    if items(&config.0["design"]["faults"])
        .iter()
        .any(|f| f["detection"]["kind"] == "adc")
    {
        super::policy::group(ui, config, "protection", "采样保护");
    }
    let faults = config.0["design"]["faults"].as_array_mut().unwrap();
    ui.menu_button(rtcore::tr!("configuration.add_fault"), |ui| {
        for category in FAULT_CATEGORIES {
            let available: Vec<_> = items(&catalog()["faults"])
                .iter()
                .filter(|p| {
                    !p["template"].is_null() && fault_category(string(&p["id"])) == category
                })
                .filter(|p| !faults.iter().any(|f| f["detection"]["kind"] == p["id"]))
                .collect();
            if available.is_empty() {
                ui.add_enabled(false, egui::Button::new(category));
                continue;
            }
            ui.menu_button(category, |ui| {
                for preset in available {
                    if ui.button(label(&preset["title"])).clicked() {
                        let mut fault = c::localized(preset["template"].clone());
                        fault["id"] = json!(unique_id(faults, string(&preset["id"])));
                        let code = (0x4001u32..)
                            .find(|code| !faults.iter().any(|f| f["code"] == *code))
                            .unwrap();
                        fault["code"] = json!(code);
                        faults.push(fault);
                        ui.close();
                    }
                }
            });
        }
    });
    let mut remove = None;
    for category in FAULT_CATEGORIES {
        ui.label(egui::RichText::new(format!("{category}故障")).strong());
        if !faults
            .iter()
            .any(|f| fault_category(string(&f["detection"]["kind"])) == category)
        {
            ui.weak("暂无已配置的故障");
            continue;
        }
        for fault in faults
            .iter_mut()
            .filter(|f| fault_category(string(&f["detection"]["kind"])) == category)
        {
            let preset = items(&catalog()["faults"])
                .iter()
                .find(|p| p["id"] == fault["detection"]["kind"]);
            let title = preset
                .map(|p| label(&p["title"]))
                .unwrap_or(string(&fault["name"]))
                .to_owned();
            let fault_id = string(&fault["id"]).to_owned();
            let mut remove_entry = false;
            w::removable_section(
                ui,
                fault_id.as_str(),
                &title,
                14.0,
                &mut remove_entry,
                |ui, remove_entry| {
                    if remove_entry {
                        return;
                    }
                    let kind = string(&fault["detection"]["kind"]);
                    if let Some(reason) = rtcore::firmware_policy::fault_unavailable_reason(kind) {
                        ui.colored_label(crate::theme::palette(ui.ctx()).danger, reason);
                        return;
                    }
                    if let Some(mask) = rtcore::firmware_policy::fault_mask(kind) {
                        ui.monospace(format!("故障码（位掩码）：0x{mask:08X}"));
                    }
                    let description = fault_description(kind);
                    if !description.is_empty() {
                        ui.label(description);
                    }
                    if kind == "timing" {
                        use rtcore::control_timing::{BUDGET_PERCENT, INTERVAL_PERCENT};
                        let definitions: Vec<_> = [BUDGET_PERCENT, INTERVAL_PERCENT]
                            .into_iter()
                            .map(|key| {
                                let mut field = c::field("app-fault", key).clone();
                                field["hidden"] = json!(false);
                                field
                            })
                            .collect();
                        fields(ui, "timing-limits", &json!(definitions), &mut timing);
                        if let Some(period) = period {
                            let project = json!({"instances":{"app-fault":{"parameters":timing}}});
                            match rtcore::control_timing::resolve(&project, period) {
                                Ok(limits) => {
                                    ui.label(format!(
                                        "100% = {period:.2} μs；执行预算 {} μs，最大间隔 {} μs",
                                        limits.budget_us, limits.interval_us
                                    ));
                                }
                                Err(error) => {
                                    ui.colored_label(
                                        crate::theme::palette(ui.ctx()).danger,
                                        error.message,
                                    );
                                }
                            }
                        } else {
                            ui.label("请先设置 PWM 频率，以换算控制中断周期。");
                        }
                    }
                    if let Some(preset) = preset {
                        fields(ui, "detection", &preset["fields"], &mut fault["detection"]);
                    }
                    let mut actions =
                        options(&[("stop", rtcore::tr!("configuration.disable_pwm"))]);
                    if !items(&actions)
                        .iter()
                        .any(|a| a["value"] == fault["action"])
                    {
                        actions
                            .as_array_mut()
                            .unwrap()
                            .push(json!({"value":fault["action"],"label":fault["action"]}));
                    }
                    let before = fault["recovery"].clone();
                    let recovery = if rtcore::firmware_policy::manual_recovery_required(string(
                        &fault["detection"]["kind"],
                    )) {
                        options(&[("command", "手动清除")])
                    } else {
                        options(&[("command", "手动清除"), ("automatic", "异常消失后恢复")])
                    };
                    fields(
                        ui,
                        "action",
                        &json!([
                            select_field(
                                "action",
                                rtcore::tr!("configuration.fault_action"),
                                actions
                            ),
                            select_field("recovery", "恢复方式", recovery)
                        ]),
                        fault,
                    );
                    let latched = fault["recovery"] == "command";
                    if before != fault["recovery"]
                        || (fault["latched"] != latched && ui.button("修正恢复设置").clicked())
                    {
                        fault["latched"] = json!(latched);
                    }
                },
            );
            if remove_entry {
                remove = Some(fault["id"].clone());
            }
        }
    }
    if let Some(id) = remove {
        faults.retain(|f| f["id"] != id);
    }
    if timing != timing_before {
        *config.parameters_mut("app-fault") = timing;
    }
}
