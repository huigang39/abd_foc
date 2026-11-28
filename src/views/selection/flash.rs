use crate::views::form::{fields, select_field};
use eframe::egui;
use rtcore::configuration::{self as c, Configuration, catalog, items, label, string};
use serde_json::{Value, json};

struct Region {
    group: &'static str,
    id: String,
    title: String,
    firmware: bool,
    multiple: bool,
}

fn regions(memory: &Value, definition: &Value) -> Vec<Region> {
    let firmware_mode = memory["placementMode"] != "layers" && memory["firmware"].is_object();
    let mut regions = Vec::new();
    if firmware_mode {
        for core in memory["firmware"].as_object().unwrap().keys() {
            let title = items(&definition["cores"])
                .iter()
                .find(|entry| entry["id"] == *core)
                .map_or(core.as_str(), |entry| label(&entry["label"]));
            regions.push(Region {
                group: "firmware",
                id: core.clone(),
                title: format!("{title} 固件"),
                firmware: true,
                multiple: true,
            });
        }
    }
    for entry in items(&catalog()["memoryRegions"]) {
        let firmware = entry["kind"] == "firmware";
        if !firmware_mode || !firmware {
            regions.push(Region {
                group: "placements",
                id: string(&entry["id"]).into(),
                title: label(&entry["label"]).into(),
                firmware,
                multiple: false,
            });
        }
    }
    regions
}

fn ordered_sectors(bank: &Value) -> Vec<&Value> {
    let mut sectors: Vec<_> = items(&bank["sectors"]).iter().collect();
    sectors.sort_by(|a, b| {
        a["offsetKiB"]
            .as_f64()
            .unwrap_or_default()
            .total_cmp(&b["offsetKiB"].as_f64().unwrap_or_default())
    });
    sectors
}

fn address(bank: &Value, sector: &Value) -> Option<u64> {
    bank["baseAddress"]
        .as_u64()?
        .checked_add((sector["offsetKiB"].as_f64()? * 1024.0) as u64)
}

fn reserved(bank: &Value, sector: &Value, reserve_secondary_boot: bool) -> bool {
    sector["reserved"] == true
        || (reserve_secondary_boot && address(bank, sector) == Some(0x0810_0000))
}

fn owners<'a>(
    memory: &Value,
    regions: &'a [Region],
    bank: &Value,
    sector: &Value,
) -> Vec<&'a Region> {
    regions
        .iter()
        .filter(|region| {
            let p = &memory[region.group][&region.id];
            p["bankId"] == bank["id"] && items(&p["sectorIds"]).contains(&sector["id"])
        })
        .collect()
}

struct Editor<'a> {
    memory: &'a Value,
    regions: &'a [Region],
    rules: &'a Value,
    reserve_secondary_boot: bool,
}

impl Editor<'_> {
    fn available(&self, region: &Region, bank: &Value, sector: &Value) -> bool {
        !reserved(bank, sector, self.reserve_secondary_boot)
            && (!region.firmware || bank["executable"] == true)
            && owners(self.memory, self.regions, bank, sector)
                .iter()
                .all(|other| other.group == region.group && other.id == region.id)
    }

    fn range(
        &self,
        region: &Region,
        bank: &Value,
        start: &Value,
        end: &Value,
    ) -> Option<Vec<Value>> {
        let sectors = ordered_sectors(bank);
        let first = sectors.iter().position(|s| s["id"] == *start)?;
        let last = sectors.iter().position(|s| s["id"] == *end)?;
        let selected = sectors.get(first..=last)?;
        let rule = &self.rules["firmware"][&region.id];
        let minimum = rule["minSectors"].as_u64().unwrap_or(1) as usize;
        if selected.len() < minimum
            || rule["bootAddress"]
                .as_u64()
                .is_some_and(|boot| address(bank, selected[0]) != Some(boot))
            || selected.iter().any(|s| !self.available(region, bank, s))
            || selected.windows(2).any(|pair| {
                pair[0]["offsetKiB"]
                    .as_f64()
                    .zip(pair[0]["sizeKiB"].as_f64())
                    .map(|(offset, size)| offset + size)
                    != pair[1]["offsetKiB"].as_f64()
            })
        {
            return None;
        }
        Some(selected.iter().map(|s| s["id"].clone()).collect())
    }
}

pub(super) fn show(ui: &mut egui::Ui, config: &mut Configuration) {
    let definition = c::mcu_definition(string(&config.0["target"]["mcu"]));
    let use_defaults =
        config.0["target"]["board"] == "NEO" && config.0["build"]["firmwareTarget"] == "foc-v1";
    let memory = if use_defaults && items(&config.0["memory"]["layout"]["banks"]).is_empty() {
        c::localized(definition["memory"].clone())
    } else {
        config.0["memory"].clone()
    };
    if items(&memory["layout"]["banks"]).is_empty() {
        ui.label(rtcore::tr!("configuration.flash_unavailable"));
        return;
    }
    let regions = regions(&memory, definition);
    let rules = &definition["flashRules"];
    let reserve_secondary_boot = use_defaults && memory["placementMode"] == "layers";
    let mut next = memory.clone();
    for region in &regions {
        // Read the latest selections so another row cannot claim the same sector.
        let editor = Editor {
            memory: &next,
            regions: &regions,
            rules,
            reserve_secondary_boot,
        };
        let placement = if region.multiple {
            range_picker(ui, &editor, region)
        } else {
            single_picker(ui, &editor, region)
        };
        if let Some(placement) = placement {
            next[region.group][&region.id] = placement;
        }
    }
    if rules["storageSupported"] == false {
        ui.weak(label(&rules["storageNote"]));
    }
    if next != memory {
        config.0["memory"] = next;
    }
}

fn sector_label(bank: &Value, sector: &Value, index: usize) -> String {
    format!(
        "扇区 {index} · {} · 0x{:08X}",
        label(&bank["name"]),
        address(bank, sector).unwrap_or_default()
    )
}

fn single_picker(ui: &mut egui::Ui, editor: &Editor<'_>, region: &Region) -> Option<Value> {
    let placement = &editor.memory[region.group][&region.id];
    let ids = items(&placement["sectorIds"]);
    let selected = match ids {
        [sector] => json!([placement["bankId"], sector]),
        [] => json!("unassigned"),
        _ => json!("multiple"),
    };
    let mut state = json!({"sector": selected});
    let mut options = vec![json!({"value":"unassigned","label":"未分配"})];
    if ids.len() > 1 {
        options.push(
            json!({"value":"multiple","label":rtcore::tr!("configuration.multiple_sectors")}),
        );
    }
    let supported = region.firmware || editor.rules["storageSupported"] != false;
    for bank in items(&editor.memory["layout"]["banks"]) {
        for (i, sector) in ordered_sectors(bank).iter().enumerate() {
            options.push(json!({"value":[bank["id"],sector["id"]],"label":sector_label(bank,sector,i),"disabled":!supported || !editor.available(region,bank,sector)}));
        }
    }
    ui.add_enabled_ui(supported || !ids.is_empty(), |ui| {
        fields(
            ui,
            &region.id,
            &json!([select_field("sector", &region.title, json!(options))]),
            &mut state,
        );
    });
    if state["sector"] == selected {
        return None;
    }
    let mut next = placement.clone();
    next["bankId"] = state["sector"].get(0).cloned().unwrap_or(json!(""));
    next["sectorIds"] = state["sector"].get(1).map_or(json!([]), |id| json!([id]));
    Some(next)
}

fn range_picker(ui: &mut egui::Ui, editor: &Editor<'_>, region: &Region) -> Option<Value> {
    let placement = &editor.memory[region.group][&region.id];
    let ids = items(&placement["sectorIds"]);
    let start = ids
        .first()
        .map_or(json!("unassigned"), |id| json!([placement["bankId"], id]));
    let mut state = json!({"start":start,"end":ids.last()});
    let mut starts = vec![json!({"value":"unassigned","label":"未分配"})];
    let banks = items(&editor.memory["layout"]["banks"]);
    for bank in banks {
        let sectors = ordered_sectors(bank);
        let min = editor.rules["firmware"][&region.id]["minSectors"]
            .as_u64()
            .unwrap_or(1) as usize;
        for (i, sector) in sectors.iter().enumerate() {
            let valid = sectors.get(i + min.saturating_sub(1)).is_some_and(|end| {
                editor
                    .range(region, bank, &sector["id"], &end["id"])
                    .is_some()
            });
            starts.push(json!({"value":[bank["id"],sector["id"]],"label":sector_label(bank,sector,i),"disabled":!valid}));
        }
    }
    ui.push_id((&region.group, &region.id), |ui| {
        ui.strong(&region.title);
        fields(
            ui,
            "range-start",
            &json!([select_field("start", "起始扇区", json!(starts))]),
            &mut state,
        );
        if let Some(bank) = banks.iter().find(|bank| bank["id"] == state["start"][0]) {
            let mut ends = Vec::new();
            for (i, sector) in ordered_sectors(bank).iter().enumerate() {
                if editor
                    .range(region, bank, &state["start"][1], &sector["id"])
                    .is_some()
                {
                    ends.push(json!({"value":sector["id"],"label":sector_label(bank,sector,i)}));
                }
            }
            if state["start"] != start && !ends.iter().any(|option| option["value"] == state["end"])
            {
                state["end"] = ends
                    .first()
                    .map_or(Value::Null, |option| option["value"].clone());
            }
            fields(
                ui,
                "range-end",
                &json!([select_field("end", "结束扇区", json!(ends))]),
                &mut state,
            );
        }
    });
    if state["start"] == start && state["end"] == ids.last().cloned().unwrap_or(Value::Null) {
        return None;
    }
    let mut next = placement.clone();
    if state["start"] == "unassigned" {
        next["bankId"] = json!("");
        next["sectorIds"] = json!([]);
    } else {
        let bank = banks.iter().find(|bank| bank["id"] == state["start"][0])?;
        next["bankId"] = bank["id"].clone();
        next["sectorIds"] = json!(editor.range(region, bank, &state["start"][1], &state["end"])?);
    }
    Some(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hpm() -> Configuration {
        let mut config = Configuration::example();
        config.add_board_preset("ytd-hpm5e3y").unwrap();
        config
    }

    fn selected_range(memory: &Value, start: &str, end: &str) -> Option<Vec<Value>> {
        let definition = c::mcu_definition("HPM5E3YIGN1");
        let regions = regions(memory, definition);
        let editor = Editor {
            memory,
            regions: &regions,
            rules: &definition["flashRules"],
            reserve_secondary_boot: false,
        };
        editor.range(
            &regions[0],
            &memory["layout"]["banks"][0],
            &json!(start),
            &json!(end),
        )
    }

    #[test]
    fn ranges_follow_erase_sectors_and_exclude_reserved_or_occupied_space() {
        let mut memory = hpm().0["memory"].clone();
        let ids = selected_range(&memory, "s0", "s127").unwrap();
        assert_eq!(ids.len(), 128);
        assert_eq!(ids.first(), Some(&json!("s0")));
        assert_eq!(ids.last(), Some(&json!("s127")));
        assert!(selected_range(&memory, "s1", "s127").is_none());
        assert!(selected_range(&memory, "s0", "s2").is_none());
        assert!(selected_range(&memory, "s0", "s256").is_none());
        memory["placements"]["parameters"] = json!({"bankId":"xpi0","sectorIds":["s128"]});
        assert!(selected_range(&memory, "s0", "s128").is_none());
        assert!(selected_range(&memory, "s0", "s127").is_some());
        memory["layout"]["banks"][0]["sectors"][127]["reserved"] = json!(true);
        assert!(selected_range(&memory, "s0", "s127").is_none());
        memory["layout"]["banks"][0]["sectors"][127]["reserved"] = json!(false);
        memory["layout"]["banks"][0]["sectors"][126]["offsetKiB"] = json!(503);
        assert!(selected_range(&memory, "s0", "s127").is_none());
    }

    #[test]
    fn both_layout_modes_keep_sector_pickers_without_rewriting_the_project() {
        let mut hpm = hpm();
        hpm.0["memory"]["firmware"]["rv32"]["sectorIds"] =
            json!(selected_range(&hpm.0["memory"], "s0", "s127").unwrap());
        let mut broken = hpm.clone();
        broken.0["memory"]["firmware"]["rv32"]["sectorIds"] = json!(["s0", "s2", "s3"]);
        for (mut config, expected) in [
            (hpm, vec!["起始扇区", "结束扇区", "扇区 127"]),
            (broken, vec!["起始扇区", "结束扇区", "扇区 3"]),
            (
                Configuration::example(),
                vec!["硬件", "算法", "应用", "扇区 0"],
            ),
        ] {
            let original = config.clone();
            let ctx = egui::Context::default();
            ctx.options_mut(|options| options.warn_on_id_clash = true);
            for _ in 0..3 {
                let output = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1000.0, 2400.0),
                        )),
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            crate::views::form::begin_form(ui);
                            show(ui, &mut config);
                        });
                    },
                );
                let drawn: String = output
                    .shapes
                    .iter()
                    .filter_map(|shape| {
                        if let egui::Shape::Text(text) = &shape.shape {
                            Some(text.galley.text())
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                for text in &expected {
                    assert!(drawn.contains(text), "missing {text}: {drawn}");
                }
                assert!(!drawn.contains("use of "), "ID clash: {drawn}");
                assert!(!drawn.contains("固件容量"));
                assert!(!drawn.contains("每扇区"));
                assert!(!drawn.contains("个扇区"));
                assert_eq!(config, original);
            }
        }
    }
}
