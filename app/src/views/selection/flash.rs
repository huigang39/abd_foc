use crate::gui;
use crate::views::form::{self, fields, select_field};
use abd_core::configuration::{self as c, Configuration, catalog, items, label, string};
use serde_json::{Value, json};
use std::borrow::Cow;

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

struct Editor<'a> {
    memory: &'a Value,
    regions: &'a [Region],
    rules: &'a Value,
    reserve_secondary_boot: bool,
}

struct SectorRanges<'a> {
    bank: &'a Value,
    sectors: Vec<&'a Value>,
    available_until: Vec<usize>,
    minimum: usize,
    boot_address: Option<u64>,
}

impl SectorRanges<'_> {
    fn valid(&self, first: usize, last: usize) -> bool {
        first <= last
            && self
                .available_until
                .get(first)
                .is_some_and(|end| last < *end)
            && last - first + 1 >= self.minimum
            && self
                .boot_address
                .is_none_or(|boot| address(self.bank, self.sectors[first]) == Some(boot))
    }

    fn position(&self, id: &Value) -> Option<usize> {
        self.sectors.iter().position(|sector| sector["id"] == *id)
    }

    fn selected(&self, start: &Value, end: &Value) -> Option<Vec<Value>> {
        let first = self.position(start)?;
        let last = self.position(end)?;
        self.valid(first, last).then(|| {
            self.sectors[first..=last]
                .iter()
                .map(|sector| sector["id"].clone())
                .collect()
        })
    }
}

impl Editor<'_> {
    fn available(&self, region: &Region, bank: &Value, sector: &Value) -> bool {
        !reserved(bank, sector, self.reserve_secondary_boot)
            && (!region.firmware || bank["executable"] == true)
            && self.memory["bootloaderReserved"]
                .as_object()
                .into_iter()
                .flatten()
                .all(|(_, placement)| {
                    placement["bankId"] != bank["id"]
                        || !items(&placement["sectorIds"]).contains(&sector["id"])
                })
            && self.regions.iter().all(|other| {
                if other.group == region.group && other.id == region.id {
                    return true;
                }
                let placement = &self.memory[other.group][&other.id];
                placement["bankId"] != bank["id"]
                    || !items(&placement["sectorIds"]).contains(&sector["id"])
            })
    }

    fn ranges<'a>(&self, region: &Region, bank: &'a Value) -> SectorRanges<'a> {
        let sectors = ordered_sectors(bank);
        let mut available_until = vec![0; sectors.len()];
        for i in (0..sectors.len()).rev() {
            available_until[i] = if !self.available(region, bank, sectors[i]) {
                i
            } else if i + 1 < sectors.len()
                && sectors[i]["offsetKiB"]
                    .as_f64()
                    .zip(sectors[i]["sizeKiB"].as_f64())
                    .map(|(offset, size)| offset + size)
                    == sectors[i + 1]["offsetKiB"].as_f64()
            {
                available_until[i + 1]
            } else {
                i + 1
            };
        }
        let rule = &self.rules["firmware"][&region.id];
        SectorRanges {
            bank,
            sectors,
            available_until,
            minimum: rule["minSectors"].as_u64().unwrap_or(1).max(1) as usize,
            boot_address: rule["bootAddress"].as_u64(),
        }
    }
}

pub(in crate::views) fn show(ui: &mut gui::Ui, config: &mut Configuration) {
    let definition = c::mcu_definition(string(&config.0["target"]["mcu"]));
    let dep = abd_core::deployment::inspect(&config.0);
    let use_defaults = config.0["build"]["firmwareTarget"] == "foc-v1";
    let mut memory = if use_defaults && items(&config.0["memory"]["layout"]["banks"]).is_empty() {
        Cow::Owned(c::localized(definition["memory"].clone()))
    } else {
        Cow::Borrowed(&config.0["memory"])
    };
    let bootloader = config.0["build"]["bootloader"]["enabled"] == true;
    if bootloader {
        memory.to_mut()["bootloaderReserved"] = config.0["build"]["bootloader"]["regions"].clone();
    } else if dep.boot == abd_core::deployment::BootMode::External || dep.has_external_core() {
        let mut reserved_map = serde_json::Map::new();
        let banks = items(&memory["layout"]["banks"]);
        if dep.boot == abd_core::deployment::BootMode::External
            && let Some(bank1) = banks.first()
            && let Some(sec0) = items(&bank1["sectors"]).first()
        {
            reserved_map.insert(
                "external-bootloader".into(),
                json!({"bankId": bank1["id"], "sectorIds": [sec0["id"]]}),
            );
        }
        for (idx, core) in dep.cores.iter().enumerate() {
            if core.ownership == abd_core::deployment::CoreOwnership::External
                && let Some(bank) = banks.get(idx)
            {
                let all_secs: Vec<_> = items(&bank["sectors"])
                    .iter()
                    .map(|s| s["id"].clone())
                    .collect();
                reserved_map.insert(
                    format!("external-{}", core.id),
                    json!({"bankId": bank["id"], "sectorIds": all_secs}),
                );
            }
        }
        memory.to_mut()["bootloaderReserved"] = Value::Object(reserved_map);
    }
    if items(&memory["layout"]["banks"]).is_empty() {
        ui.label(abd_core::tr!("configuration.flash_unavailable"));
        return;
    }
    let mut regions = regions(&memory, definition);
    regions.retain(|r| !(r.group == "firmware" && dep.is_core_external(&r.id)));
    let mut rules = definition["flashRules"].clone();
    if dep.boot == abd_core::deployment::BootMode::External
        && let Some(entry_addr) = abd_core::deployment::primary_entry_address(&config.0) {
            rules["firmware"]["hw"]["bootAddress"] = json!(entry_addr);
            if let Some(primary) = dep.primary_core() {
                rules["firmware"][&primary.id]["bootAddress"] = json!(entry_addr);
            }
        }
    if bootloader && let Some(cores) = rules["firmware"].as_object_mut() {
        for core in cores.values_mut() {
            core.as_object_mut().unwrap().remove("bootAddress");
        }
    }
    let reserve_secondary_boot = use_defaults && memory["placementMode"] == "layers";
    let mut next = memory;
    let mut changed = false;
    for region in &regions {
        let editor = Editor {
            memory: &next,
            regions: &regions,
            rules: &rules,
            reserve_secondary_boot,
        };
        let placement = if region.multiple {
            range_picker(ui, &editor, region)
        } else {
            single_picker(ui, &editor, region)
        };
        if let Some(placement) = placement {
            next.to_mut()[region.group][&region.id] = placement;
            changed = true;
        }
    }
    
    if changed {
        if let Some(object) = next.to_mut().as_object_mut() {
            object.remove("bootloaderReserved");
        }
        config.0["memory"] = next.into_owned();
    }
}

fn sector_label(bank: &Value, sector: &Value, index: usize) -> String {
    format!(
        "{} · 扇区 {index} · 0x{:08X}",
        label(&bank["name"]),
        address(bank, sector).unwrap_or_default()
    )
}

fn single_picker(ui: &mut gui::Ui, editor: &Editor<'_>, region: &Region) -> Option<Value> {
    let saved_placement = saved_placement(ui, region);
    let saved_ids = items(&saved_placement["sectorIds"]);
    let saved_state = json!({"sector": match saved_ids {
        [sector] => json!([saved_placement["bankId"], sector]),
        [] => json!("unassigned"),
        _ => json!("multiple"),
    }});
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
            json!({"value":"multiple","label":abd_core::tr!("configuration.multiple_sectors")}),
        );
    }
    let supported = region.firmware || editor.rules["storageSupported"] != false;
    if supported || !ids.is_empty() {
        for bank in items(&editor.memory["layout"]["banks"]) {
            for (i, sector) in ordered_sectors(bank).iter().enumerate() {
                options.push(json!({"value":[bank["id"],sector["id"]],"label":sector_label(bank,sector,i),"disabled":!supported || !editor.available(region,bank,sector)}));
            }
        }
    }
    ui.add_enabled_ui(supported || !ids.is_empty(), |ui| {
        fields(
            ui,
            &region.id,
            &json!([select_field("sector", &region.title, json!(options))]),
            &mut state,
            &saved_state,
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

fn range_picker(ui: &mut gui::Ui, editor: &Editor<'_>, region: &Region) -> Option<Value> {
    let saved_placement = saved_placement(ui, region);
    let saved_ids = items(&saved_placement["sectorIds"]);
    let saved_state = json!({
        "start": saved_ids.first().map_or(json!("unassigned"), |id| json!([saved_placement["bankId"], id])),
        "end": saved_ids.last(),
    });
    let placement = &editor.memory[region.group][&region.id];
    let ids = items(&placement["sectorIds"]);
    let start = ids
        .first()
        .map_or(json!("unassigned"), |id| json!([placement["bankId"], id]));
    let mut state = json!({"start":start,"end":ids.last()});
    let mut starts = vec![json!({"value":"unassigned","label":"未分配"})];
    let banks: Vec<_> = items(&editor.memory["layout"]["banks"])
        .iter()
        .map(|bank| editor.ranges(region, bank))
        .collect();
    for ranges in &banks {
        for (i, sector) in ranges.sectors.iter().enumerate() {
            let valid = i
                .checked_add(ranges.minimum - 1)
                .is_some_and(|last| ranges.valid(i, last));
            starts.push(json!({"value":[ranges.bank["id"],sector["id"]],"label":sector_label(ranges.bank,sector,i),"disabled":!valid}));
        }
    }
    ui.push_id((&region.group, &region.id), |ui| {
        ui.label(
            gui::RichText::new(&region.title)
                .font(crate::theme::heading_font(crate::theme::SUBHEADING_SIZE)),
        );
        fields(
            ui,
            "range-start",
            &json!([select_field("start", "起始扇区", json!(starts))]),
            &mut state,
            &saved_state,
        );
        if let Some(ranges) = banks.iter().find(|ranges| ranges.bank["id"] == state["start"][0]) {
            let mut ends = Vec::new();
            if let Some(first) = ranges.position(&state["start"][1]) {
                for (i, sector) in ranges.sectors.iter().enumerate() {
                    if ranges.valid(first, i) {
                        ends.push(json!({"value":sector["id"],"label":sector_label(ranges.bank,sector,i)}));
                    }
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
                &saved_state,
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
        let ranges = banks
            .iter()
            .find(|ranges| ranges.bank["id"] == state["start"][0])?;
        next["bankId"] = ranges.bank["id"].clone();
        next["sectorIds"] = json!(ranges.selected(&state["start"][1], &state["end"])?);
    }
    Some(next)
}

fn saved_placement(ui: &gui::Ui, region: &Region) -> Value {
    let saved = form::saved(ui);
    let config = &saved["configuration"];
    if region.group == "bootloader" {
        return config["build"]["bootloader"]["regions"][&region.id].clone();
    }
    if config["target"]["board"] == "NEO"
        && config["build"]["firmwareTarget"] == "foc-v1"
        && items(&config["memory"]["layout"]["banks"]).is_empty()
    {
        c::localized(
            c::mcu_definition(string(&config["target"]["mcu"]))["memory"][region.group][&region.id]
                .clone(),
        )
    } else {
        config["memory"][region.group][&region.id].clone()
    }
}

pub(in crate::views) fn bootloader(ui: &mut gui::Ui, config: &Configuration, settings: &mut Value) {
    let definition = c::mcu_definition(string(&config.0["target"]["mcu"]));
    let mut memory = config.0["memory"].clone();
    memory["bootloader"] = settings["regions"].clone();
    let mut entries = regions(&memory, definition);
    let first = entries.len();
    for (id, title) in [
        ("loader", "BootLoader 烧录扇区"),
        ("journal-a", "升级状态 A"),
        ("journal-b", "升级状态 B"),
        ("package-a", "升级包 A"),
        ("package-b", "升级包 B"),
    ] {
        entries.push(Region {
            group: "bootloader",
            id: id.into(),
            title: title.into(),
            firmware: id == "loader",
            multiple: true,
        });
    }
    let rules = json!({});
    for region in &entries[first..] {
        let editor = Editor {
            memory: &memory,
            regions: &entries,
            rules: &rules,
            reserve_secondary_boot: false,
        };
        if let Some(placement) = range_picker(ui, &editor, region) {
            memory["bootloader"][&region.id] =
                json!({"bankId":placement["bankId"],"sectorIds":placement["sectorIds"]});
        }
    }
    settings["regions"] = memory["bootloader"].clone();
}


