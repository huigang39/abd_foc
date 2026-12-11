use crate::gui;
use crate::views::form::{self, fields, options, select_field, unique_id};
use crate::widgets as w;
use abd_core::configuration::{self as c, Configuration, catalog, items, label, string};
use abd_core::firmware_policy::{FAULT_CATEGORIES, fault_category};
use serde_json::json;

pub(in crate::views) fn fault(ui: &mut gui::Ui, config: &mut Configuration) {
    let availability: std::collections::HashMap<_, _> = items(&catalog()["faults"])
        .iter()
        .map(|preset| {
            let kind = string(&preset["id"]);
            (
                kind,
                abd_core::firmware_policy::fault_availability(&config.0, kind),
            )
        })
        .collect();
    let period = abd_core::control_timing::period_us(&config.0);
    let mut timing = config.parameters("app-fault").clone();
    let timing_before = timing.clone();
    let separate_foc = items(&config.0["design"]["faults"]).iter()
        .any(|fault| fault["detection"]["kind"] == abd_core::control_timing::FOC_FAULT);
    if items(&config.0["design"]["faults"])
        .iter()
        .any(|f| f["detection"]["kind"] == "adc")
    {
        super::policy::group(ui, config, "protection", "采样保护");
    }
    let faults = config.0["design"]["faults"].as_array_mut().unwrap();
    let mut remove = None;
    for category in FAULT_CATEGORIES {
        let title = format!("{category}故障");
        w::outline_group(ui, category, &title, |ui| {
            ui.add_space(crate::theme::SPACE_SM);
            ui.label(
                gui::RichText::new(&title)
                    .font(crate::theme::heading_font(crate::theme::SECTION_SIZE)),
            );
            if !faults
                .iter()
                .any(|f| fault_category(string(&f["detection"]["kind"])) == category)
            {
                ui.weak("暂无已配置的故障");
                return;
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
                let saved = form::saved(ui);
                let saved_fault =
                    form::member(&saved["configuration"]["design"]["faults"], &fault["id"]);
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
                        if let Some(reason) = availability.get(kind).copied().flatten() {
                            ui.colored_label(crate::theme::palette(ui.ctx()).danger, reason);
                            return;
                        }
                        if let Some(mask) = abd_core::firmware_policy::fault_mask(kind) {
                            ui.monospace(format!("故障码(位掩码): 0x{mask:08X}"));
                        }
                        if kind == "phase_current_offset" {
                            let mut field = c::field("app-fault", "adcOffsetTolerancePercent").clone();
                            field["hidden"] = json!(false);
                            fields(
                                ui,
                                "offset-threshold",
                                &json!([field]),
                                &mut timing,
                                &saved["configuration"]["instances"]["app-fault"]["parameters"],
                            );
                        }
                        if kind == "timing" {
                            use abd_core::control_timing::{BUDGET_PERCENT, INTERVAL_PERCENT};
                            let definitions: Vec<_> = [BUDGET_PERCENT, INTERVAL_PERCENT]
                                .into_iter()
                                .filter(|key| *key != BUDGET_PERCENT || !separate_foc)
                                .map(|key| {
                                    let mut field = c::field("app-fault", key).clone();
                                    field["hidden"] = json!(false);
                                    field
                                })
                                .collect();
                            fields(
                                ui,
                                "timing-limits",
                                &json!(definitions),
                                &mut timing,
                                &form::saved(ui)["configuration"]["instances"]["app-fault"]["parameters"],
                            );
                            if let Some(period) = period {
                                let project =
                                    json!({"instances":{"app-fault":{"parameters":timing}}});
                                match abd_core::control_timing::resolve(&project, period) {
                                    Ok(limits) => {
                                        let mut value = json!({"interval": limits.interval_us});
                                        fields(ui, "interval-time", &json!([{
                                            "key":"interval", "label":"最大间隔", "type":"readonly", "unit":"μs"
                                        }]), &mut value, &json!({}));
                                    }
                                    Err(error) => {
                                        ui.colored_label(
                                            crate::theme::palette(ui.ctx()).danger,
                                            error.message,
                                        );
                                    }
                                }
                            } else {
                                ui.label("请先设置 PWM 频率, 以换算控制中断周期");
                            }
                        }
                        if let Some(preset) = preset {
                            fields(
                                ui,
                                "detection",
                                &preset["fields"],
                                &mut fault["detection"],
                                &saved_fault["detection"],
                            );
                        }
                        if fault["detection"]["kind"] == abd_core::control_timing::FOC_FAULT
                            && let Some(period) = period {
                                let project = json!({"design":{"faults":[fault]}});
                                match abd_core::control_timing::foc_budget_us(&project, period) {
                                    Ok(Some(budget)) => {
                                        let mut value = json!({"period":period,"budget":budget});
                                        fields(ui, "foc-time", &json!([
                                            {"key":"period","label":"中断周期","type":"readonly","unit":"μs"},
                                            {"key":"budget","label":"耗时上限","type":"readonly","unit":"μs"}
                                        ]), &mut value, &json!({}));
                                    }
                                    Err(error) => { ui.colored_label(crate::theme::palette(ui.ctx()).danger, error.message); }
                                    _ => {}
                                }
                            }
                        let actions = options(&[
                            ("none", "无"),
                            ("stop", "SPO"),
                            ("brake", "ASC"),
                        ]);
                        let before = fault["recovery"].clone();
                        let recovery = if abd_core::firmware_policy::manual_recovery_required(string(
                            &fault["detection"]["kind"],
                        )) {
                            options(&[("command", "手动恢复"), ("power_cycle", "重启恢复")])
                        } else {
                            options(&[("command", "手动恢复"), ("automatic", "自动恢复"), ("power_cycle", "重启恢复")])
                        };
                        fields(
                            ui,
                            "action",
                            &json!([
                                select_field(
                                    "action",
                                    abd_core::tr!("configuration.fault_action"),
                                    actions
                                ),
                                select_field("recovery", "恢复方式", recovery)
                            ]),
                            fault,
                            saved_fault,
                        );
                        let latched = fault["recovery"] != "automatic";
                        if before != fault["recovery"]
                            || (fault["latched"] != latched && ui.button("修正恢复设置").clicked())
                        {
                            fault["latched"] = json!(latched);
                        }
                    },
                );
                ui.add_space(crate::theme::SPACE_SM);
                if remove_entry {
                    remove = Some(fault["id"].clone());
                }
            }
        });
    }
    if let Some(id) = remove {
        faults.retain(|f| f["id"] != id);
    }
    let can_add_fault = FAULT_CATEGORIES.iter().any(|category| {
        items(&catalog()["faults"])
            .iter()
            .filter(|p| !p["template"].is_null() && fault_category(string(&p["id"])) == *category)
            .filter(|p| !faults.iter().any(|f| f["detection"]["kind"] == p["id"]))
            .any(|p| {
                availability
                    .get(string(&p["id"]))
                    .copied()
                    .flatten()
                    .is_none()
            })
    });
    let add = w::add_menu_enabled(
        ui,
        abd_core::tr!("configuration.add_fault"),
        can_add_fault,
        |ui| {
            for category in FAULT_CATEGORIES {
                let available: Vec<_> = items(&catalog()["faults"])
                    .iter()
                    .filter(|p| {
                        !p["template"].is_null() && fault_category(string(&p["id"])) == category
                    })
                    .filter(|p| !faults.iter().any(|f| f["detection"]["kind"] == p["id"]))
                    .filter(|p| {
                        availability
                            .get(string(&p["id"]))
                            .copied()
                            .flatten()
                            .is_none()
                    })
                    .collect();
                if available.is_empty() {
                    continue;
                }
                ui.native.menu_label(category);
                for preset in available {
                    if w::menu_item(ui, label(&preset["title"]), true) {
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
            }
        },
    );
    let fault_count = faults.len();
    let _ = fault_count;
    abd_core::firmware_policy::migrate_configuration(&mut config.0);
    let faults = config.0["design"]["faults"].as_array().unwrap();
    form::mark_changed(
        ui,
        &add,
        &form::identities(faults),
        &form::identities(items(&form::saved(ui)["configuration"]["design"]["faults"])),
    );
    if timing != timing_before {
        *config.parameters_mut("app-fault") = timing;
    }
}


