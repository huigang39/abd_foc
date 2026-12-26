use super::*;
use std::collections::HashMap;

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

pub(super) fn layout_entries(
    rows: &mut Vec<Value>,
    workbench: &Value,
    workspace: &str,
    code: &Value,
    visible: impl Fn(&Value) -> bool,
) {
    let Some(ws) = list(&workbench["workspaces"])
        .iter()
        .find(|w| w["id"] == workspace)
    else {
        return;
    };
    let shown = |block: &Value| block["when"].is_null() || visible(&block["when"]);
    let mut device = std::mem::take(rows);
    let by_index: HashMap<_, _> = device
        .iter()
        .enumerate()
        .filter_map(|(pos, entry)| {
            let index = entry["index"]
                .as_str()
                .map(str::to_owned)
                .or_else(|| entry["sdoId"].as_u64().map(|id| format!("0x{id:04X}")))?;
            Some((index, pos))
        })
        .collect();
    for group in list(&ws["groups"]) {
        let Some(layer) = group["title"].as_str().filter(|t| !t.is_empty()) else {
            continue;
        };
        for item in list(&group["items"]) {
            let Some(page) = list(&ws["pages"]).iter().find(|p| p["id"] == item["id"]) else {
                continue;
            };
            let page_name = page["title"].as_str().unwrap_or_default();
            let mut emit = |title: &str,
                            toc_group: Option<&str>,
                            toc_title: Option<&str>,
                            kind: &str,
                            field: &Value| {
                if field["projectOnly"] == true {
                    return;
                }
                let indices = match field["valuePath"].as_str() {
                    Some(path) => &code["sdoFieldIndices"][path],
                    None => &field["sdoIndex"],
                };
                let mut matched = false;
                for index in indices.as_str().unwrap_or_default().lines() {
                    if let Some(&pos) = by_index.get(index) {
                        matched = true;
                        let mut row = device[pos].take();
                        if !row.is_null() {
                            if row["sdoHidden"] == true
                                || (row["preview"] == true
                                    && field["disabled"] == true
                                    && !(kind == "projectSchema"
                                        && field["op"] == "set_peripheral_pin"
                                        && field["group"] != "pwm"))
                            {
                                continue;
                            }
                            row["group"] = json!(title);
                            if let Some(tg) = toc_group {
                                row["tocGroup"] = json!(tg);
                            }
                            if let Some(tt) = toc_title {
                                row["tocTitle"] = json!(tt);
                            }
                            if row["preview"] == true
                                && (field["sdoEditOffline"] == true
                                    || (kind == "projectSchema"
                                        && field["op"] == "set_peripheral_pin"
                                        && field["disabled"] != true))
                            {
                                row[kind] = field.clone();
                            }
                            rows.push(row);
                        }
                    }
                }
                if matched
                    || field["requiresSdo"] == true
                    || field["readonly"] == true
                    || field["disabled"] == true
                {
                    return;
                }
                if page["id"] == "actuator" && field["sdoProjectLabel"].is_null() {
                    return;
                }
                let label = field["sdoProjectLabel"]
                    .as_str()
                    .or_else(|| field["label"].as_str().filter(|s| !s.is_empty()))
                    .unwrap_or(title);
                let mut row = json!({
                    "id":format!("project.{}.{}",page["id"].as_str().unwrap_or(""),rows.len()),
                    "page":page_name,"icon":page["icon"],"layer":layer,"label":label,"group":title
                });
                if let Some(tg) = toc_group {
                    row["tocGroup"] = json!(tg);
                }
                if let Some(tt) = toc_title {
                    row["tocTitle"] = json!(tt);
                }
                let mut editor = field.clone();
                if let Some(obj) = editor.as_object_mut() {
                    obj.remove("sdoIndex");
                }
                if kind == "projectField" {
                    editor["label"] = json!(label);
                }
                row[kind] = editor;
                if kind == "projectBlock" && field["kind"] == "data_table" {
                    let mut inline_sdo = Vec::new();
                    let mut search_terms = Vec::new();
                    if let Some(path) = field["rowsPath"]
                        .as_str()
                        .and_then(|p| p.strip_prefix("$code"))
                        && let Some(items) = code.pointer(path).and_then(Value::as_array)
                    {
                        let filter = field["filter"]
                            .as_object()
                            .and_then(|obj| Some((obj.get("key")?.as_str()?, obj.get("value")?)));
                        for item in items {
                            if let Some((fkey, fval)) = filter
                                && item.get(fkey) != Some(fval)
                            {
                                continue;
                            }
                            for key in ["codeHex", "codesText", "displayName", "reason"] {
                                if let Some(s) = item[key].as_str().filter(|s| !s.is_empty()) {
                                    search_terms.push(s.to_ascii_lowercase());
                                }
                            }
                        }
                    }
                    if let Some(path) = field["detailCardsPath"]
                        .as_str()
                        .and_then(|p| p.strip_prefix("$code"))
                        && let Some(cards) = code.pointer(path).and_then(Value::as_array)
                    {
                        for sub in cards {
                            let sub_id = sub["id"].as_str().unwrap_or("");
                            let sub_title = sub["title"].as_str().unwrap_or(title);
                            if !sub_title.is_empty() {
                                search_terms.push(sub_title.to_ascii_lowercase());
                            }
                            for item in list(&sub["fields"]).iter().filter(|f| shown(f)) {
                                if item["projectOnly"] == true {
                                    continue;
                                }
                                if let Some(lbl) = item["label"].as_str().filter(|s| !s.is_empty())
                                {
                                    search_terms.push(lbl.to_ascii_lowercase());
                                }
                                for index in item["sdoIndex"].as_str().unwrap_or_default().lines() {
                                    if let Some(&pos) = by_index.get(index) {
                                        let mut sdo_row = device[pos].take();
                                        if !sdo_row.is_null() {
                                            sdo_row["group"] = json!(sub_title);
                                            if !sub_id.is_empty() {
                                                sdo_row["faultId"] = json!(sub_id);
                                            }
                                            inline_sdo.push(sdo_row);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if !inline_sdo.is_empty() {
                        row["inlineSdoEntries"] = Value::Array(inline_sdo);
                    }
                    if !search_terms.is_empty() {
                        row["inlineSearch"] = json!(search_terms.join("\n"));
                    }
                }
                rows.push(row);
            };

            for card in list(&page["blocks"]).iter().filter(|b| shown(b)) {
                if card["projectOnly"] == true {
                    continue;
                }
                let title = card["title"].as_str().unwrap_or(page_name);
                let toc_group = card["tocGroup"].as_str().filter(|s| !s.is_empty());
                let toc_title = card["tocTitle"].as_str().filter(|s| !s.is_empty());
                if card["kind"] == "catalog_module" {
                    let Some(module) = list(&code["moduleCatalog"])
                        .iter()
                        .find(|m| m["id"] == card["moduleId"])
                    else {
                        continue;
                    };
                    let title = module["title"].as_str().unwrap_or(title);
                    let (selections, fields): (Vec<_>, Vec<_>) = list(&module["params"])
                        .iter()
                        .filter(|f| shown(f))
                        .partition(|f| catalog_selection(f));
                    if card["onlyGrouped"] != true {
                        for field in selections {
                            let label = field["label"]
                                .as_str()
                                .filter(|s| !s.is_empty())
                                .unwrap_or(title);
                            emit(label, None, None, "projectSelection", field);
                        }
                    }
                    let groups: Vec<_> = list(&card["groups"])
                        .iter()
                        .map(CatalogGroup::parse)
                        .collect();
                    let (sections, remaining) =
                        group_parameters(&fields, &groups, |when| when.is_null() || visible(when));
                    for (group, section) in groups.iter().zip(sections) {
                        for field in section {
                            emit(
                                group.title.as_deref().unwrap_or(title),
                                None,
                                None,
                                "projectSchema",
                                field,
                            );
                        }
                    }
                    if card["onlyGrouped"] != true {
                        for field in remaining {
                            emit(title, toc_group, toc_title, "projectSchema", field);
                        }
                    }
                    for sub in list(&module["children"])
                        .iter()
                        .filter(|s| s["compiled"] != false)
                    {
                        for field in list(&sub["fields"]).iter().filter(|f| shown(f)) {
                            emit(
                                sub["title"].as_str().unwrap_or(title),
                                None,
                                None,
                                "projectSchema",
                                field,
                            );
                        }
                    }
                    continue;
                }
                if card["kind"] == "dynamic_cards" {
                    for sub in list(&code["faultThresholdCards"]) {
                        for field in list(&sub["fields"]).iter().filter(|f| shown(f)) {
                            emit(
                                sub["title"].as_str().unwrap_or(title),
                                None,
                                None,
                                "projectSchema",
                                field,
                            );
                        }
                    }
                    continue;
                }
                for block in list(&card["children"]).iter().filter(|b| shown(b)) {
                    let fields = if block["kind"] == "param_table" {
                        list(&block["children"])
                    } else {
                        std::slice::from_ref(block)
                    };
                    for field in fields.iter().filter(|f| shown(f)) {
                        if field["projectOnly"] == true {
                            continue;
                        }
                        match field["kind"].as_str() {
                            Some("dynamic_fields") => {
                                for row in project_schema_fields(code, field).filter(|f| shown(f)) {
                                    emit(title, toc_group, toc_title, "projectSchema", row);
                                }
                            }
                            Some("field") if block["kind"] == "param_table" => {
                                emit(title, toc_group, toc_title, "projectField", field);
                            }
                            Some("field" | "data_table") => {
                                emit(title, toc_group, toc_title, "projectBlock", field);
                            }
                            Some("actuator_torque_table") => {
                                emit(
                                    title,
                                    toc_group,
                                    toc_title,
                                    "projectField",
                                    &json!({"valuePath": "$act/torqueCalibration", "requiresSdo": true}),
                                );
                            }
                            Some("actuator_stall_table") => {
                                emit(
                                    title,
                                    toc_group,
                                    toc_title,
                                    "projectField",
                                    &json!({"valuePath": "$act/stallCurve", "requiresSdo": true}),
                                );
                            }
                            _ => {}
                        }
                    }
                }
            }
            for row in &mut device {
                if row["sdoHidden"] != true && row["page"] == page_name && row["layer"] == layer {
                    rows.push(row.take());
                }
            }
        }
    }
    rows.extend(
        device
            .into_iter()
            .filter(|row| !row.is_null() && row["sdoHidden"] != true),
    );
}

fn format_divider_rate(hz: f64) -> String {
    if !hz.is_finite() || hz <= 0.0 {
        return String::new();
    }
    if hz >= 1000.0 {
        let khz = hz / 1000.0;
        let text = format!("{khz:.2}");
        let trimmed = text.trim_end_matches('0').trim_end_matches('.');
        format!("{trimmed} kHz")
    } else {
        let text = format!("{hz:.2}");
        let trimmed = text.trim_end_matches('0').trim_end_matches('.');
        format!("{trimmed} Hz")
    }
}

fn divider_options_and_notes(
    upstream_hz: f64,
    current: Option<u64>,
    min_out_hz: f64,
    max_div: u64,
) -> (
    serde_json::Map<String, Value>,
    serde_json::Map<String, Value>,
) {
    let mut divs: Vec<u64> = [1u64, 2, 4, 5, 8, 10, 20]
        .into_iter()
        .filter(|&d| {
            d <= max_div
                && (!upstream_hz.is_finite()
                    || upstream_hz <= 0.0
                    || upstream_hz / d as f64 >= min_out_hz)
        })
        .collect();
    if let Some(c) = current
        && !divs.contains(&c)
    {
        divs.push(c);
        divs.sort_unstable();
    }
    if divs.is_empty() {
        divs.push(1);
    }
    let mut opts = serde_json::Map::new();
    let mut notes = serde_json::Map::new();
    for d in divs {
        let key = d.to_string();
        opts.insert(key.clone(), json!(key));
        let note = format_divider_rate(upstream_hz / d as f64);
        if !note.is_empty() {
            notes.insert(key, json!(note));
        }
    }
    (opts, notes)
}

fn pwm_pin_spec(timer: u32, slot: usize) -> Option<(&'static str, &'static [(u32, &'static str)])> {
    match (timer, slot) {
        (0, 0) => Some(("HRTIM1 A1", &[(0x36, "PC6")])),
        (0, 1) => Some(("HRTIM1 A2", &[(0x37, "PC7")])),
        (0, 2) => Some(("HRTIM1 B1", &[(0x38, "PC8")])),
        (0, 3) => Some(("HRTIM1 B2", &[(0x18, "PA8")])),
        (0, 4) => Some(("HRTIM1 C1", &[(0x19, "PA9")])),
        (0, 5) => Some(("HRTIM1 C2", &[(0x1A, "PA10")])),
        (1, 0) => Some(("TIM1 CH1", &[(0x18, "PA8"), (0x59, "PE9")])),
        (1, 1) => Some(("TIM1 CH1N", &[(0x17, "PA7"), (0x2D, "PB13"), (0x58, "PE8")])),
        (1, 2) => Some(("TIM1 CH2", &[(0x19, "PA9"), (0x5B, "PE11")])),
        (1, 3) => Some((
            "TIM1 CH2N",
            &[(0x20, "PB0"), (0x2E, "PB14"), (0x5A, "PE10")],
        )),
        (1, 4) => Some(("TIM1 CH3", &[(0x1A, "PA10"), (0x5D, "PE13")])),
        (1, 5) => Some((
            "TIM1 CH3N",
            &[(0x21, "PB1"), (0x2F, "PB15"), (0x5C, "PE12")],
        )),
        (8, 0) => Some(("TIM8 CH1", &[(0x36, "PC6")])),
        (8, 1) => Some(("TIM8 CH1N", &[(0x15, "PA5"), (0x17, "PA7"), (0x8D, "PH13")])),
        (8, 2) => Some(("TIM8 CH2", &[(0x37, "PC7")])),
        (8, 3) => Some((
            "TIM8 CH2N",
            &[(0x20, "PB0"), (0x2E, "PB14"), (0x8E, "PH14")],
        )),
        (8, 4) => Some(("TIM8 CH3", &[(0x38, "PC8")])),
        (8, 5) => Some((
            "TIM8 CH3N",
            &[(0x21, "PB1"), (0x2F, "PB15"), (0x8F, "PH15")],
        )),
        _ => None,
    }
}

fn sdo_numeric_value(rows: &[Value], metadata: &HashMap<u64, &Value>, id: u64) -> Option<f64> {
    rows.iter()
        .find(|row| row["sdoId"].as_u64() == Some(id))
        .and_then(|row| row["value"].as_f64())
        .or_else(|| metadata.get(&id).and_then(|row| row["value"].as_f64()))
        .filter(|v| v.is_finite())
}

fn sdo_u32_value(rows: &[Value], metadata: &HashMap<u64, &Value>, id: u64) -> Option<u32> {
    sdo_numeric_value(rows, metadata, id)
        .filter(|v| *v >= 0.0 && v.fract() == 0.0)
        .map(|v| v as u32)
}

pub(super) fn order_entries(
    rows: &mut [Value],
    preview: &Value,
    workbench: &Value,
    workspace: &str,
) {
    let groups = workbench["workspaces"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|w| w["id"] == workspace)
        .and_then(|w| w["groups"].as_array());
    let mut pages = HashMap::new();
    for group in groups.into_iter().flatten() {
        for item in group["items"].as_array().into_iter().flatten() {
            if let Some(id) = item["id"].as_str() {
                pages.insert(
                    id,
                    (
                        &group["title"],
                        &item["title"],
                        item.get("icon").unwrap_or(&item["id"]),
                    ),
                );
            }
        }
    }
    let metadata: HashMap<_, _> = preview
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| Some((p["sdoId"].as_u64()?, p)))
        .collect();
    for row in rows.iter_mut() {
        let Some(id) = row["sdoId"].as_u64() else {
            continue;
        };
        let Some(descriptor) = metadata.get(&id) else {
            continue;
        };
        for k in ["label", "unit"] {
            if descriptor[k].is_string() {
                row[k] = descriptor[k].clone();
            }
        }
        if descriptor["field"]
            .as_str()
            .is_some_and(|path| path.starts_with("$sdo/"))
        {
            row["readback"] = json!(true);
        }
        if row["integer"] == true && row["options"].is_null() && descriptor["options"].is_object() {
            row["options"] = descriptor["options"].clone();
            if let Some(n) = row["value"].as_f64().filter(|n| n.fract() == 0.) {
                row["value"] = json!(n as i64);
            }
        }
        if descriptor["optionNotes"].is_object() {
            row["optionNotes"] = descriptor["optionNotes"].clone();
        }
        let Some(page) = descriptor["moduleId"].as_str() else {
            continue;
        };
        if let Some(&(layer, title, icon)) = pages.get(page) {
            row["layer"] = layer.clone();
            row["page"] = title.clone();
            row["icon"] = icon.clone();
            row["group"] = descriptor["group"].clone();
        }
    }
    let pwm_hz = sdo_numeric_value(rows, &metadata, 0x2401).filter(|&v| v > 0.0);
    let ctrl_hz = sdo_numeric_value(rows, &metadata, 0xA303).filter(|&v| v > 0.0);
    let has_torque_loop = rows.iter().any(|r| r["sdoId"].as_u64() == Some(0x4201));
    let torque_div = if has_torque_loop {
        sdo_numeric_value(rows, &metadata, 0x4201)
            .filter(|&v| v >= 1.0)
            .unwrap_or(1.0)
    } else {
        1.0
    };
    let torque_hz = ctrl_hz.map(|hz| hz / torque_div);
    let velocity_div = sdo_numeric_value(rows, &metadata, 0x4401)
        .filter(|&v| v >= 1.0)
        .unwrap_or(1.0);
    let velocity_hz = torque_hz.map(|hz| hz / velocity_div);
    let pwm_timer = sdo_u32_value(rows, &metadata, 0x2403);
    let hpm_pwm = metadata
        .get(&0x2403)
        .and_then(|d| d["options"]["0"].as_str())
        == Some("PWM0");
    let hpm_uart = metadata
        .get(&0x2601)
        .and_then(|d| d["options"]["0"].as_str())
        == Some("UART0");
    let enc_uart = sdo_u32_value(rows, &metadata, 0x2601);
    let gate_model = sdo_u32_value(rows, &metadata, 0x2501);
    for row in rows.iter_mut() {
        let Some(id) = row["sdoId"].as_u64() else {
            continue;
        };
        match id {
            0x3101 | 0x4201 | 0x4301 | 0x4401 | 0x4502 => {
                let (upstream_hz, min_out_hz) = match id {
                    0x3101 => (pwm_hz, 1000.0),
                    0x4201 => (ctrl_hz, 1.0),
                    0x4301 | 0x4401 => (torque_hz, 1.0),
                    0x4502 => (velocity_hz, 1.0),
                    _ => (None, 1.0),
                };
                if let Some(hz) = upstream_hz {
                    let max_div = row["max"].as_f64().unwrap_or(65535.0).floor().max(1.0) as u64;
                    let cur = row["value"]
                        .as_f64()
                        .filter(|v| v.is_finite() && *v >= 1.0 && v.fract() == 0.0)
                        .map(|v| v as u64);
                    let (opts, notes) = divider_options_and_notes(hz, cur, min_out_hz, max_div);
                    row["options"] = Value::Object(opts);
                    if !notes.is_empty() {
                        row["optionNotes"] = Value::Object(notes);
                    }
                    if let Some(c) = cur {
                        row["value"] = json!(c);
                    }
                }
            }
            0x2404..=0x2409 => {
                if hpm_pwm {
                    let slot = (id - 0x2404) as usize;
                    row["label"] = json!(format!("PWM0 P{slot}"));
                    let code = 0xA0u32 + slot as u32;
                    let mut opts = serde_json::Map::new();
                    opts.insert(code.to_string(), json!(format!("PE0{slot}")));
                    row["options"] = Value::Object(opts);
                    if let Some(n) = row["value"].as_f64().filter(|n| n.fract() == 0.0) {
                        row["value"] = json!(n as i64);
                    }
                    row["sdoHidden"] = json!(true);
                } else if let Some(timer) = pwm_timer
                    && let Some((label, pins)) = pwm_pin_spec(timer, (id - 0x2404) as usize)
                {
                    row["label"] = json!(label);
                    let mut opts = serde_json::Map::new();
                    for &(code, name) in pins {
                        opts.insert(code.to_string(), json!(name));
                    }
                    row["options"] = Value::Object(opts);
                    if let Some(n) = row["value"].as_f64().filter(|n| n.fract() == 0.0) {
                        row["value"] = json!(n as i64);
                    }
                    if pins.len() <= 1 {
                        row["sdoHidden"] = json!(true);
                    }
                }
            }
            0x2504..=0x2508 if gate_model == Some(0) => {
                row["sdoHidden"] = json!(true);
            }
            0x2602..=0x2604 if hpm_uart => {
                if let Some(inst) = enc_uart {
                    let slot = (id - 0x2602) as u32;
                    let pair = match (inst, slot) {
                        (0, 0) => Some((0x60u32, "PC00")),
                        (0, 1) => Some((0x61u32, "PC01")),
                        (0, 2) => Some((0x62u32, "PC02")),
                        (4, 0) => Some((0x70u32, "PC16")),
                        (4, 1) => Some((0x71u32, "PC17")),
                        (4, 2) => Some((0x72u32, "PC18")),
                        _ => None,
                    };
                    if let Some((code, name)) = pair {
                        let mut opts = serde_json::Map::new();
                        opts.insert(code.to_string(), json!(name));
                        row["options"] = Value::Object(opts);
                        if let Some(n) = row["value"].as_f64().filter(|n| n.fract() == 0.0) {
                            row["value"] = json!(n as i64);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    rows.sort_by_key(|row| row["sdoId"].as_u64().unwrap_or(u64::MAX));
}

pub(super) fn module(entry: &Value) -> (&str, &str, &str) {
    let group = entry["group"].as_str().unwrap_or("其他");
    (
        entry["layer"].as_str().unwrap_or("应用"),
        entry["page"].as_str().unwrap_or(group),
        entry["icon"].as_str().unwrap_or("sliders"),
    )
}

pub(super) fn heading(entry: &Value) -> &str {
    if entry["sdoId"].is_null()
        && let Some(section) = entry["section"].as_str().filter(|s| !s.is_empty())
    {
        return section;
    }
    entry["group"].as_str().unwrap_or("其他")
}

fn entry_count(entry: &Value) -> u64 {
    entry["inlineSdoEntries"]
        .as_array()
        .map_or(1, |items| items.len().max(1) as u64)
}

pub(super) fn navigation(entries: &[Value]) -> Vec<Value> {
    let total: u64 = entries.iter().map(entry_count).sum();
    let mut groups = vec![
        json!({"title":"","items":[{"id":"全部","title":"全部参数","icon":"grid","count":total}]}),
    ];
    for entry in entries {
        let count = entry_count(entry);
        let (layer, page, icon) = module(entry);
        let index = groups
            .iter()
            .position(|g| g["title"] == layer)
            .unwrap_or_else(|| {
                groups.push(json!({"title":layer,"items":[]}));
                groups.len() - 1
            });
        if let Some(items) = groups[index]["items"].as_array_mut() {
            if let Some(existing) = items.iter_mut().find(|item| item["id"] == page) {
                existing["count"] = json!(existing["count"].as_u64().unwrap_or(0) + count);
            } else {
                items.push(json!({"id":page,"title":page,"icon":icon,"count":count}));
            }
        }
    }
    groups
}

pub(super) fn matches_filter(entry: &Value, layer: &str, page: &str, query: &str) -> bool {
    let (category, name, _) = module(entry);
    if layer != "全部" && category != layer {
        return false;
    }
    let inline = list(&entry["inlineSdoEntries"]);
    let page_ok = page == "全部"
        || page == name
        || page == heading(entry)
        || inline.iter().any(|sub| heading(sub) == page);
    if !page_ok {
        return false;
    }
    if query.is_empty() {
        return true;
    }
    let matches_row = |row: &Value| {
        [
            row["group"].as_str().unwrap_or(""),
            row["id"].as_str().unwrap_or(""),
            row["index"].as_str().unwrap_or(""),
            row["label"].as_str().unwrap_or(""),
            row["value"].as_str().unwrap_or(""),
        ]
        .into_iter()
        .any(|s| s.to_ascii_lowercase().contains(query))
    };
    name.to_ascii_lowercase().contains(query)
        || heading(entry).to_ascii_lowercase().contains(query)
        || matches_row(entry)
        || inline.iter().any(matches_row)
        || entry["inlineSearch"]
            .as_str()
            .is_some_and(|terms| terms.contains(query))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_and_project_fields_share_the_configuration_order_with_device_rows() {
        let wb: Value = crate::ui::workbench::load_repo_workbench();
        let code = json!({"moduleCatalog":[
            {"id":"algo-control", "params":[
                {"key":"positionKp","sdoIndex":"0x4503"},
                {"key":"torqueKt","sdoIndex":"0x4203"},
                {"key":"velocityFeedbackMethod","label":"速度计算方式"},
                {"key":"velocityFeedbackBandwidthHz","sdoIndex":"0x4102"}
            ]},
            {"id":"app-state", "params":[
                {"key":"time","label":"延时"},
                {"key":"cia402Modes","type":"multiselect","label":"可选控制模式"}
            ]},
            {"id":"algo-modulation", "params":[
                {"key":"method","label":"调制方式"},
                {"key":"dutyMin","label":"最小占空比","disabled":true,"computed":true},
                {"key":"dutyMax","sdoIndex":"0x5102"}
            ]}
        ]});
        let preview = json!([
            {"sdoId":0x4503,"moduleId":"algo-control","group":"位置环"},
            {"sdoId":0x4203,"moduleId":"algo-control","group":"力矩环"},
            {"sdoId":0x4102,"moduleId":"algo-control","group":"速度源"},
            {"sdoId":0x5102,"moduleId":"algo-modulation","group":"调制器"}
        ]);
        let mut rows = vec![
            json!({"index":"0x5102","sdoId":0x5102,"label":"最大占空比"}),
            json!({"index":"0x4102","sdoId":0x4102,"label":"带宽","value":11.0,"writable":true,"preview":false}),
            json!({"index":"0x4203","sdoId":0x4203,"label":"Kt"}),
            json!({"index":"0x4503","sdoId":0x4503,"label":"Kp"}),
        ];
        order_entries(&mut rows, &preview, &wb, "configure");
        layout_entries(&mut rows, &wb, "configure", &code, |_| true);
        let selected: Vec<_> = rows
            .iter()
            .filter(|r| matches!(module(r).1, "控制环" | "调制器"))
            .collect();
        assert_eq!(
            selected.iter().map(|r| heading(r)).collect::<Vec<_>>(),
            [
                "可选控制环",
                "速度源",
                "速度源",
                "力矩环",
                "位置环",
                "调制器",
                "调制器"
            ]
        );
        assert!(selected[0]["projectBlock"].is_object());
        assert!(selected[1]["index"].is_null());
        assert_eq!(selected[2]["value"], 11.0);
        assert!(is_live_entry(selected[2]));
        assert!(!selected.iter().any(|r| r["label"] == "最小占空比"));
        assert_eq!(selected[6]["index"], "0x5102");
        let state: Vec<_> = rows.iter().filter(|r| module(r).1 == "状态机").collect();
        assert_eq!(heading(state[0]), "可选控制模式");
        assert!(state[0]["projectSelection"].is_object());
        assert_eq!(state[1]["label"], "延时");
    }

    #[test]
    fn current_divider_is_first_and_board_pwm_keeps_carrier_and_deadtime() {
        let wb: Value = crate::ui::workbench::load_repo_workbench();
        let code = json!({"moduleCatalog":[{"id":"algo-current","params":[
            {"key":"currentLoopDivider","type":"integer"},
            {"key":"bandwidthHz","type":"number"}
        ]}]});
        let mut rows = Vec::new();
        layout_entries(&mut rows, &wb, "configure", &code, |_| true);
        assert!(!rows.iter().any(|r| heading(r) == "电流环频率"));
        let current: Vec<_> = rows.iter().filter(|r| heading(r) == "电流环参数").collect();
        assert_eq!(current.len(), 2);
        assert_eq!(current[0]["projectSchema"]["key"], "currentLoopDivider");
        assert_eq!(current[1]["projectSchema"]["key"], "bandwidthHz");
        let pwm: Vec<_> = rows
            .iter()
            .filter(|r| heading(r) == "PWM")
            .map(|r| r["projectField"]["valuePath"].as_str().unwrap())
            .collect();
        assert_eq!(
            pwm,
            [
                "$code/project/board/power/pwmHz",
                "$code/project/board/power/deadtimeNs",
                "$code/pwmTimer"
            ]
        );
        assert!(!rows.iter().any(|r| r["projectField"]["valuePath"]
            == "$code/configuration/instances/hw-peripherals/parameters/currentLoopDivider"));
    }

    #[test]
    fn inline_pins_follow_their_cards_and_stay_project_only() {
        let wb: Value = crate::ui::workbench::load_repo_workbench();
        let code = json!({"pinFields": [
            {"group":"current", "label":"U相电流 ADC1", "key":"ADC1/INP0"},
            {"group":"gate", "label":"SPI2 SCK", "key":"drv8353-spi/SCK"},
            {"group":"encoder", "label":"TX", "key":"USART2/TX"},
            {"group":"torque", "label":"RX", "key":"ld-uart/RX"},
            {"group":"pwm", "label":"HRTIM1 A1", "key":"HRTIM1/A1", "disabled":true}
        ]});
        let mut rows = Vec::new();
        layout_entries(&mut rows, &wb, "configure", &code, |condition| {
            condition["path"] != "$code/driverDevices/hasTorque"
        });
        let pins: Vec<_> = rows
            .iter()
            .filter(|row| row["projectSchema"]["key"].is_string())
            .collect();
        assert_eq!(pins.len(), 3);
        for (key, group) in [
            ("ADC1/INP0", "电流采样"),
            ("drv8353-spi/SCK", "栅极驱动器"),
            ("USART2/TX", "编码器"),
        ] {
            let pin = pins
                .iter()
                .find(|row| row["projectSchema"]["key"] == key)
                .unwrap();
            assert_eq!(pin["group"], group);
            assert!(!is_live_entry(pin));
        }
        let mut both = Vec::new();
        layout_entries(&mut both, &wb, "configure", &code, |_| true);
        let torque = both
            .iter()
            .find(|r| r["projectSchema"]["key"] == "ld-uart/RX")
            .unwrap();
        assert_eq!(torque["group"], "力矩传感器");
        assert_eq!(torque["page"], "驱动板");
    }

    #[test]
    fn project_only_editors_exclude_sensor_selection_and_respect_device_capabilities() {
        let wb: Value = crate::ui::workbench::load_repo_workbench();
        let mut rows = vec![json!({"index":"0x1302"})];
        layout_entries(
            &mut rows,
            &wb,
            "configure",
            &json!({
                "sdoFieldIndices":{"$code/driverDevices/encoderBitrate":"0x1302"},
                "clockFields":[
                    {"key":"oscillatorHz","label":"外部晶振频率","type":"number"},
                    {"key":"clockHz","label":"Cortex-M7 主频","type":"number"},
                    {"key":"microsecondTimer","label":"微秒计时器","type":"select"}
                ]
            }),
            |_| true,
        );
        let paths: Vec<_> = rows
            .iter()
            .filter_map(|row| row["projectField"]["valuePath"].as_str())
            .collect();
        for path in [
            "$act/id",
            "$act/name",
            "$code/boardPresetId",
            "$drv/name",
            "$code/configuration/target/mcu",
        ] {
            assert!(!paths.contains(&path), "unexpected SDO field {path}");
        }
        let board = list(&wb["workspaces"])
            .iter()
            .flat_map(|w| list(&w["pages"]))
            .find(|p| p["id"] == "board")
            .unwrap();
        let fields = list(&board["blocks"][0]["children"][0]["children"]);
        for (path, op) in [
            ("$code/boardPresetId", "apply_board_preset"),
            ("$drv/name", "set_pointer"),
            ("$code/configuration/target/mcu", "set_mcu"),
        ] {
            let f = fields.iter().find(|f| f["valuePath"] == path).unwrap();
            assert_eq!(f["projectOnly"], true);
            assert_ne!(
                f["requiresSdo"], true,
                "{path} must be visible without a device"
            );
            assert_eq!(f["onChange"]["params"]["op"], op);
        }
        assert!(paths.contains(&"$act/motor/ntcModel"));
        assert!(paths.contains(&"$code/boardNtcModel"));
        assert!(paths.contains(&"$code/driverDevices/encoderDeviceId"));
        assert!(paths.contains(&"$code/driverDevices/torqueDeviceId"));
        assert!(paths.contains(&"$code/driverDevices/torqueBitrate"));
        assert!(!paths.contains(&"$code/driverDevices/encoderBitrate"));
        assert!(!paths.contains(&"$code/actuatorSensors"));
        assert!(paths.contains(&"$code/project/board/power/adcBits"));
        assert!(
            rows.iter()
                .any(|row| row["projectBlock"]["valuePath"] == "$code/communicationSelection")
        );
        assert!(
            !rows.iter().any(|row| {
                row["projectBlock"]["rowsPath"]
                    .as_str()
                    .is_some_and(|p| p.starts_with("$code/sharedMemory/"))
            }),
            "read-only shared memory tables should not appear in SDO"
        );
        assert!(
            !rows.iter().any(|row| heading(row) == "时钟"
                || row["label"] == "外部晶振频率"
                || row["label"] == "微秒计时器"),
            "clock configuration should not appear in SDO"
        );
        assert!(
            rows.iter()
                .filter(|r| r["id"]
                    .as_str()
                    .is_some_and(|id| id.starts_with("project.")))
                .all(|r| r["index"].is_null() && !is_live_entry(r))
        );
    }

    #[test]
    fn indexed_torque_sensor_replaces_the_project_selector_in_sdo() {
        let wb: Value = crate::ui::workbench::load_repo_workbench();
        let code = json!({"sdoFieldIndices":{"$code/driverDevices/torqueDeviceId":"0x1401"}});
        for preview in [true, false] {
            let mut rows =
                vec![json!({"index":"0x1401","label":"力矩传感器型号","preview":preview})];
            layout_entries(&mut rows, &wb, "configure", &code, |_| true);
            assert_eq!(rows.iter().filter(|r| r["index"] == "0x1401").count(), 1);
            assert!(!rows.iter().any(|r| r["projectField"]["valuePath"] == "$code/driverDevices/torqueDeviceId"));
        }
    }

    #[test]
    fn ntc_uses_one_indexed_project_dropdown_offline_and_device_values_online() {
        let wb: Value = crate::ui::workbench::load_repo_workbench();
        let paths = [
            ("$act/motor/ntcModel", "0x110B"),
            ("$code/boardNtcModel", "0x2301"),
        ];
        let code = json!({"sdoFieldIndices": {
            "$act/motor/ntcModel": "0x110B", "$code/boardNtcModel": "0x2301"
        }});
        for offline in [true, false] {
            let mut rows = paths.map(|(_, index)| json!({
                "index":index, "preview":offline, "writable":!offline, "requiresDisabled":true
            })).to_vec();
            layout_entries(&mut rows, &wb, "configure", &code, |_| true);
            for (path, index) in paths {
                let matches: Vec<_> = rows.iter().filter(|r| r["index"] == index).collect();
                assert_eq!(matches.len(), 1);
                let row = matches[0];
                assert_eq!(is_live_entry(row), !offline);
                assert_eq!(row["requiresDisabled"], true);
                if offline {
                    assert_eq!(row["projectField"]["valuePath"], path);
                    assert_eq!(row["projectField"]["control"], "select");
                } else {
                    assert!(row.get("projectField").is_none());
                }
            }
        }
    }

    #[test]
    fn indexed_board_pins_and_gate_fields_edit_offline_and_use_device_values_online() {
        let wb: Value = crate::ui::workbench::load_repo_workbench();
        let code = json!({
            "sdoFieldIndices": {
                "$code/driverDevices/gateDeviceId": "0x2501",
                "$code/configuration/instances/hw-drivers/parameters/gateDriverEnablePin": "0x2502",
                "$code/configuration/instances/hw-drivers/parameters/gateDriverEnableLevel": "0x2503",
                "$code/driverDevices/encoderInterfaceValue": "0x2601"
            },
            "pinFields": [
                {"group":"current", "label":"U相电流 ADC1", "key":"ADC1/INP0", "op":"set_peripheral_pin", "sdoIndex":"0x2107"},
                {"group":"encoder", "label":"TX", "key":"USART2/TX", "op":"set_peripheral_pin", "sdoIndex":"0x2602"}
            ]
        });
        for offline in [true, false] {
            let mut rows = ["0x2107", "0x2501", "0x2502", "0x2503", "0x2601", "0x2602"]
                .map(|index| {
                    json!({
                        "index": index,
                        "preview": offline,
                        "writable": !offline,
                        "requiresDisabled": true,
                        "requiresReboot": true
                    })
                })
                .to_vec();
            layout_entries(&mut rows, &wb, "configure", &code, |_| true);
            for index in ["0x2107", "0x2602"] {
                let row = rows.iter().find(|r| r["index"] == index).unwrap();
                if offline {
                    assert_eq!(row["projectSchema"]["op"], "set_peripheral_pin");
                    assert_eq!(row["projectSchema"]["sdoIndex"], index);
                } else {
                    assert!(row.get("projectSchema").is_none());
                }
            }
            for index in ["0x2501", "0x2502", "0x2503", "0x2601"] {
                let row = rows.iter().find(|r| r["index"] == index).unwrap();
                if offline {
                    assert_eq!(row["projectField"]["sdoEditOffline"], true);
                } else {
                    assert!(row.get("projectField").is_none());
                }
            }
        }
    }

    #[test]
    fn calibration_result_sdos_are_hidden_from_online_sdo_page() {
        let wb: Value = crate::ui::workbench::load_repo_workbench();
        let code = json!({"sdoFieldIndices":{
            "$code/configuration/instances/hw-drivers/parameters/torqueSensorResidualMode":"0x1404"
        }});
        let preview = json!([
            {"sdoId":0x1404,"moduleId":"actuator","group":"力矩传感器","options":{"2":"动态滞回"}}
        ]);
        let mut rows = vec![
            json!({"sdoId":0x1404,"integer":true,"writable":true,"preview":false,"value":2.0}),
            json!({"sdoId":0xE401,"writable":false,"preview":false,"value":0.25}),
            json!({"sdoId":0xE402,"writable":false,"preview":false,"value":-0.41}),
            json!({"sdoId":0xE403,"writable":false,"preview":false,"value":206.6}),
        ];
        order_entries(&mut rows, &preview, &wb, "configure");
        rows.retain(|row| visible_sdo_entry(row, false));
        layout_entries(&mut rows, &wb, "configure", &code, |_| true);
        rows.retain(|row| row["sdoId"].is_number());
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["sdoId"], 0x1404);
        assert_eq!(rows[0]["options"]["2"], "动态滞回");
        assert_eq!(rows[0]["value"], 2);
        assert_eq!(module(&rows[0]).1, "执行器");
        assert_eq!(heading(&rows[0]), "力矩传感器");
    }

    #[test]
    fn explicit_readback_entries_stay_visible_but_not_editable() {
        let preview = json!([
            {"sdoId":0x1404,"options":{"2":"动态滞回"}},
            {"sdoId":0xE402,"field":"$sdo/sdo.E402","value":0}
        ]);
        let mut rows = vec![
            json!({"sdoId":0x1404,"integer":true,"writable":true,"preview":false,"value":2.0}),
            json!({"sdoId":0xE402,"writable":false,"preview":false,"value":-0.12}),
            json!({"sdoId":0xE401,"writable":false,"preview":false}),
        ];
        order_entries(&mut rows, &preview, &Value::Null, "");
        assert!(!visible_sdo_entry(&rows[1], false));
        assert_eq!(rows[0]["options"]["2"], "动态滞回");
        assert_eq!(rows[0]["value"], 2);
        assert_eq!(rows[2]["value"], -0.12);
        assert!(visible_sdo_entry(&rows[2], false));
        assert!(!visible_sdo_entry(&rows[2], true));
        assert!(!is_live_entry(&rows[2]));
        rows[2]["hidden"] = json!(true);
        assert!(!visible_sdo_entry(&rows[2], false));
    }

    #[test]
    fn live_entries_use_configuration_sections_and_keep_their_values() {
        let workbench = json!({"workspaces":[{"id":"config","groups":[
            {"title":"硬件","items":[{"id":"motor","title":"执行器","icon":"gear"}]},
            {"title":"算法","items":[{"id":"control","title":"控制环"}]}
        ]}]});
        let preview = json!([
            {"sdoId":0x1101,"moduleId":"motor","group":"电机参数","value":0.2},
            {"sdoId":0x1201,"moduleId":"motor","group":"力矩传感器"},
            {"sdoId":0x4201,"moduleId":"control","group":"力矩环"},
            {"sdoId":0x4203,"moduleId":"control","group":"力矩环"}
        ]);
        let mut rows = vec![
            json!({"sdoId":0x1201,"group":"力矩传感器"}),
            json!({"sdoId":0x4203,"label":"Kt"}),
            json!({"sdoId":0x1101,"group":"执行器","value":0.6,"writable":true}),
            json!({"sdoId":0x4201,"label":"分频系数"}),
            json!({"sdoId":0xff00,"group":"扩展参数"}),
        ];
        order_entries(&mut rows, &preview, &workbench, "config");
        assert_eq!(module(&rows[0]), ("硬件", "执行器", "gear"));
        assert_eq!(heading(&rows[0]), "电机参数");
        assert_eq!(rows[0]["value"], 0.6);
        assert_eq!(rows[0]["writable"], true);
        assert_eq!(heading(&rows[1]), "力矩传感器");
        assert_eq!(rows[2]["label"], "分频系数");
        assert_eq!(heading(&rows[4]), "扩展参数");
        assert!(matches_filter(&rows[3], "算法", "控制环", "kt"));
        assert_eq!(navigation(&rows)[1]["items"][0]["count"], 2);
    }

    #[test]
    fn profile_entries_keep_declared_section_and_order() {
        let mut rows = vec![
            json!({"group":"page","section":"B"}),
            json!({"group":"page","section":"A"}),
        ];
        order_entries(&mut rows, &Value::Null, &Value::Null, "");
        assert_eq!(heading(&rows[0]), "B");
        assert_eq!(heading(&rows[1]), "A");
    }

    #[test]
    fn fault_table_merges_sdo_rows_inline_without_separate_threshold_cards() {
        let wb: Value = crate::ui::workbench::load_repo_workbench();
        let code = json!({
            "faultRows": [
                {"id": "fault-phase_loss", "codeHex": "0x2380", "displayName": "电机缺相"},
                {"id": "fault-motor_overtemperature", "codeHex": "0x4301", "displayName": "电机过温"}
            ],
            "faultThresholdCards": [
                {
                    "id": "fault-phase_loss",
                    "title": "电机缺相",
                    "fields": [
                        {"key": "durationMs", "label": "持续时间", "sdoIndex": "0xD301"},
                        {"key": "phaseMinSamples", "label": "最少采样点数"}
                    ]
                },
                {
                    "id": "fault-motor_overtemperature",
                    "title": "电机过温",
                    "fields": [
                        {"key": "warningC", "label": "预警温度", "sdoIndex": "0xD201"}
                    ]
                }
            ]
        });
        let preview = json!([
            {"sdoId": 0xD201, "moduleId": "app-fault", "group": "电机过温"},
            {"sdoId": 0xD301, "moduleId": "app-fault", "group": "缺相保护"}
        ]);
        let mut rows = vec![
            json!({"index": "0xD201", "sdoId": 0xD201, "label": "预警温度", "writable": true, "preview": false}),
            json!({"index": "0xD301", "sdoId": 0xD301, "label": "持续时间", "writable": true, "preview": false}),
        ];
        order_entries(&mut rows, &preview, &wb, "configure");
        layout_entries(&mut rows, &wb, "configure", &code, |_| true);
        let fault_rows: Vec<_> = rows.iter().filter(|r| module(r).1 == "故障").collect();
        assert_eq!(
            fault_rows.iter().map(|r| heading(r)).collect::<Vec<_>>(),
            [
                "可选故障",
                "故障表",
                "故障字 0 · 执行器",
                "故障字 1 · 驱动板",
                "故障字 2 · 软件",
                "故障字 3 · 校准 · 编码器",
                "故障字 4 · 校准 · 力矩传感器",
                "故障字 5 · 校准 · 摩擦与齿槽",
            ]
        );
        assert!(fault_rows[0]["tocGroup"].is_null());
        assert!(fault_rows[1]["tocGroup"].is_null());
        for (idx, row) in fault_rows[2..].iter().enumerate() {
            assert_eq!(row["tocGroup"], "故障字");
            assert!(
                row["tocTitle"]
                    .as_str()
                    .is_some_and(|t| t.starts_with(&format!("字 {idx}")))
            );
        }
        let inline = fault_rows[1]["inlineSdoEntries"].as_array().unwrap();
        assert_eq!(inline.len(), 2);
        assert_eq!(inline[0]["index"], "0xD301");
        assert_eq!(inline[0]["group"], "电机缺相");
        assert_eq!(inline[0]["faultId"], "fault-phase_loss");
        assert_eq!(inline[1]["index"], "0xD201");
        assert_eq!(inline[1]["group"], "电机过温");
        assert_eq!(inline[1]["faultId"], "fault-motor_overtemperature");
        assert!(matches_filter(fault_rows[1], "全部", "故障", "0xd201"));
        assert!(matches_filter(
            fault_rows[1],
            "全部",
            "故障",
            "最少采样点数"
        ));
        assert!(matches_filter(fault_rows[1], "全部", "电机过温", ""));
        assert!(!fault_rows.iter().any(|r| r["label"] == "最少采样点数"));
    }

    #[test]
    fn live_divider_notes_and_pwm_or_gate_pin_visibility_follow_live_sdo_values() {
        let wb: Value = crate::ui::workbench::load_repo_workbench();
        let preview = json!([
            {"sdoId": 0x2401, "moduleId": "board", "group": "PWM", "label": "PWM 载波频率", "value": 20000.0},
            {"sdoId": 0x2403, "moduleId": "board", "group": "PWM", "label": "定时器", "options": {"0": "HRTIM1", "1": "TIM1", "8": "TIM8"}, "value": 0},
            {"sdoId": 0x2404, "moduleId": "board", "group": "PWM", "label": "HRTIM1 A1"},
            {"sdoId": 0x2405, "moduleId": "board", "group": "PWM", "label": "HRTIM1 A2"},
            {"sdoId": 0x2406, "moduleId": "board", "group": "PWM", "label": "HRTIM1 B1"},
            {"sdoId": 0x2407, "moduleId": "board", "group": "PWM", "label": "HRTIM1 B2"},
            {"sdoId": 0x2408, "moduleId": "board", "group": "PWM", "label": "HRTIM1 C1"},
            {"sdoId": 0x2409, "moduleId": "board", "group": "PWM", "label": "HRTIM1 C2"},
            {"sdoId": 0x2501, "moduleId": "board", "group": "栅极驱动器", "label": "驱动方案", "options": {"0": "分立驱动", "1": "DRV8353"}},
            {"sdoId": 0x2504, "moduleId": "board", "group": "栅极驱动器", "label": "通信接口", "options": {"2": "SPI2"}},
            {"sdoId": 0x2505, "moduleId": "board", "group": "栅极驱动器", "label": "SPI2 SCK"},
            {"sdoId": 0x3101, "moduleId": "algo-current", "group": "电流环", "label": "PWM 分频系数"},
            {"sdoId": 0x4201, "moduleId": "algo-control", "group": "力矩环", "label": "控制任务分频系数"},
            {"sdoId": 0x4401, "moduleId": "algo-control", "group": "速度环", "label": "力矩环分频系数"},
            {"sdoId": 0x4502, "moduleId": "algo-control", "group": "位置环", "label": "速度环分频系数"},
            {"sdoId": 0xA303, "moduleId": "app-scheduler", "group": "调度任务频率", "label": "控制环", "value": 1000.0}
        ]);
        let code = json!({
            "pwmTimer": "HRTIM1",
            "sdoFieldIndices": {
                "$code/project/board/power/pwmHz": "0x2401",
                "$code/pwmTimer": "0x2403",
                "$code/driverDevices/gateDeviceId": "0x2501",
                "$code/driverDevices/gateInterfaceValue": "0x2504"
            },
            "pinFields": [
                {"group": "pwm", "label": "HRTIM1 A1", "key": "PWM/A1", "op": "set_peripheral_pin", "disabled": true, "sdoIndex": "0x2404"},
                {"group": "pwm", "label": "HRTIM1 A2", "key": "PWM/A2", "op": "set_peripheral_pin", "disabled": true, "sdoIndex": "0x2405"},
                {"group": "pwm", "label": "HRTIM1 B1", "key": "PWM/B1", "op": "set_peripheral_pin", "disabled": true, "sdoIndex": "0x2406"},
                {"group": "pwm", "label": "HRTIM1 B2", "key": "PWM/B2", "op": "set_peripheral_pin", "disabled": true, "sdoIndex": "0x2407"},
                {"group": "pwm", "label": "HRTIM1 C1", "key": "PWM/C1", "op": "set_peripheral_pin", "disabled": true, "sdoIndex": "0x2408"},
                {"group": "pwm", "label": "HRTIM1 C2", "key": "PWM/C2", "op": "set_peripheral_pin", "disabled": true, "sdoIndex": "0x2409"},
                {"group": "gate", "label": "SPI2 SCK", "key": "SPI2/SCK", "op": "set_peripheral_pin", "sdoIndex": "0x2505"}
            ]
        });
        let make_rows = |timer: u32, gate: u32| {
            vec![
                json!({"sdoId": 0x2401, "index": "0x2401", "value": 25000.0, "writable": true, "preview": false}),
                json!({"sdoId": 0x2403, "index": "0x2403", "integer": true, "value": timer, "writable": true, "preview": false}),
                json!({"sdoId": 0x2404, "index": "0x2404", "integer": true, "value": 54, "writable": true, "preview": false}),
                json!({"sdoId": 0x2405, "index": "0x2405", "integer": true, "value": 55, "writable": true, "preview": false}),
                json!({"sdoId": 0x2406, "index": "0x2406", "integer": true, "value": 56, "writable": true, "preview": false}),
                json!({"sdoId": 0x2407, "index": "0x2407", "integer": true, "value": 24, "writable": true, "preview": false}),
                json!({"sdoId": 0x2408, "index": "0x2408", "integer": true, "value": 25, "writable": true, "preview": false}),
                json!({"sdoId": 0x2409, "index": "0x2409", "integer": true, "value": 26, "writable": true, "preview": false}),
                json!({"sdoId": 0x2501, "index": "0x2501", "integer": true, "value": gate, "writable": true, "preview": false}),
                json!({"sdoId": 0x2504, "index": "0x2504", "integer": true, "value": 2, "writable": true, "preview": false}),
                json!({"sdoId": 0x2505, "index": "0x2505", "integer": true, "value": 42, "writable": true, "preview": false}),
                json!({"sdoId": 0x3101, "index": "0x3101", "integer": true, "value": 1, "max": 65536.0, "writable": true, "preview": false}),
                json!({"sdoId": 0x4201, "index": "0x4201", "integer": true, "value": 2, "max": 65535.0, "writable": true, "preview": false}),
                json!({"sdoId": 0x4401, "index": "0x4401", "integer": true, "value": 2, "max": 65535.0, "writable": true, "preview": false}),
                json!({"sdoId": 0x4502, "index": "0x4502", "integer": true, "value": 1, "max": 65535.0, "writable": true, "preview": false}),
                json!({"sdoId": 0xA303, "index": "0xA303", "value": 1000.0, "writable": true, "preview": false}),
            ]
        };

        let mut hrtim_discrete = make_rows(0, 0);
        order_entries(&mut hrtim_discrete, &preview, &wb, "configure");
        layout_entries(&mut hrtim_discrete, &wb, "configure", &code, |_| true);
        fn find(rows: &[Value], id: u64) -> Option<&Value> {
            rows.iter().find(|r| r["sdoId"] == id)
        }
        assert_eq!(
            find(&hrtim_discrete, 0x3101).unwrap()["optionNotes"]["1"],
            "25 kHz"
        );
        assert_eq!(
            find(&hrtim_discrete, 0x4201).unwrap()["optionNotes"]["1"],
            "1 kHz"
        );
        assert_eq!(
            find(&hrtim_discrete, 0x4201).unwrap()["optionNotes"]["2"],
            "500 Hz"
        );
        assert_eq!(
            find(&hrtim_discrete, 0x4401).unwrap()["optionNotes"]["1"],
            "500 Hz"
        );
        assert_eq!(
            find(&hrtim_discrete, 0x4502).unwrap()["optionNotes"]["1"],
            "250 Hz"
        );
        assert!(find(&hrtim_discrete, 0x2403).is_some());
        for id in 0x2404..=0x2409 {
            assert!(
                find(&hrtim_discrete, id).is_none(),
                "HRTIM pin 0x{id:04X} should hide"
            );
        }
        assert!(find(&hrtim_discrete, 0x2504).is_none());
        assert!(find(&hrtim_discrete, 0x2505).is_none());

        let mut tim1_drv = make_rows(1, 1);
        order_entries(&mut tim1_drv, &preview, &wb, "configure");
        layout_entries(&mut tim1_drv, &wb, "configure", &code, |_| true);
        for (idx, expected) in [
            "TIM1 CH1",
            "TIM1 CH1N",
            "TIM1 CH2",
            "TIM1 CH2N",
            "TIM1 CH3",
            "TIM1 CH3N",
        ]
        .into_iter()
        .enumerate()
        {
            let row = find(&tim1_drv, 0x2404 + idx as u64).unwrap();
            assert_eq!(row["label"], expected);
        }
        assert_eq!(
            find(&tim1_drv, 0x2404).unwrap()["options"],
            json!({"24": "PA8", "89": "PE9"})
        );
        assert!(find(&tim1_drv, 0x2504).is_some());
        assert!(find(&tim1_drv, 0x2505).is_some());

        let mut tim8 = make_rows(8, 1);
        order_entries(&mut tim8, &preview, &wb, "configure");
        layout_entries(&mut tim8, &wb, "configure", &code, |_| true);
        for fixed_id in [0x2404, 0x2406, 0x2408] {
            assert!(
                find(&tim8, fixed_id).is_none(),
                "TIM8 fixed 0x{fixed_id:04X} should hide"
            );
        }
        for (id, expected) in [
            (0x2405, "TIM8 CH1N"),
            (0x2407, "TIM8 CH2N"),
            (0x2409, "TIM8 CH3N"),
        ] {
            assert_eq!(find(&tim8, id).unwrap()["label"], expected);
        }
    }

    #[test]
    fn yita_board_sdo_hides_fixed_pwm_and_terminal_voltage_and_tracks_live_uart() {
        let wb: Value = crate::ui::workbench::load_repo_workbench();
        let preview = json!([
            {"sdoId": 0x2107, "moduleId": "board", "group": "电流采样", "label": "U 相电流 ADC0", "options": {"1500": "PF28 · IN5"}},
            {"sdoId": 0x2202, "moduleId": "board", "group": "电压采样", "label": "母线电压转换系数"},
            {"sdoId": 0x2204, "moduleId": "board", "group": "电压采样", "label": "母线电压 ADC1", "options": {"2015": "PF31 · IN7"}},
            {"sdoId": 0x2403, "moduleId": "board", "group": "PWM", "label": "定时器", "options": {"0": "PWM0"}, "value": 0},
            {"sdoId": 0x2404, "moduleId": "board", "group": "PWM", "label": "PWM0 P0", "options": {"160": "PE00"}},
            {"sdoId": 0x2405, "moduleId": "board", "group": "PWM", "label": "PWM0 P1", "options": {"161": "PE01"}},
            {"sdoId": 0x2501, "moduleId": "board", "group": "栅极驱动器", "label": "驱动方案", "options": {"0": "分立驱动"}},
            {"sdoId": 0x2502, "moduleId": "board", "group": "栅极驱动器", "label": "使能引脚", "options": {"198": "PF06"}},
            {"sdoId": 0x2503, "moduleId": "board", "group": "栅极驱动器", "label": "有效电平", "options": {"0": "低电平", "1": "高电平"}},
            {"sdoId": 0x2601, "moduleId": "board", "group": "编码器", "label": "通信接口", "options": {"0": "UART0", "4": "UART4"}},
            {"sdoId": 0x2602, "moduleId": "board", "group": "编码器", "label": "TX", "options": {"96": "PC00"}},
            {"sdoId": 0x2603, "moduleId": "board", "group": "编码器", "label": "RX", "options": {"97": "PC01"}},
            {"sdoId": 0x2604, "moduleId": "board", "group": "编码器", "label": "DE", "options": {"98": "PC02"}}
        ]);
        let code = json!({
            "hasTerminalVoltage": false,
            "pwmTimer": "PWM0",
            "driverDevices": {"hasEncoder": true, "hasTorque": false, "hasGateBus": false, "gateDeviceId": "discrete"},
            "sdoFieldIndices": {
                "$code/project/board/power/busVoltageScaleV": "0x2202",
                "$code/pwmTimer": "0x2403",
                "$code/driverDevices/gateDeviceId": "0x2501",
                "$code/configuration/instances/hw-drivers/parameters/gateDriverEnablePin": "0x2502",
                "$code/configuration/instances/hw-drivers/parameters/gateDriverEnableLevel": "0x2503",
                "$code/driverDevices/encoderInterfaceValue": "0x2601"
            },
            "pinFields": [
                {"group": "current", "label": "U 相电流 ADC0", "key": "iu/IN5", "op": "set_peripheral_pin", "disabled": true, "sdoIndex": "0x2107"},
                {"group": "voltage", "label": "母线电压 ADC1", "key": "vbus/IN7", "op": "set_peripheral_pin", "disabled": true, "sdoIndex": "0x2204"},
                {"group": "pwm", "label": "PWM0 P0", "key": "pwm/P0", "op": "set_peripheral_pin", "disabled": true, "sdoIndex": "0x2404"},
                {"group": "pwm", "label": "PWM0 P1", "key": "pwm/P1", "op": "set_peripheral_pin", "disabled": true, "sdoIndex": "0x2405"},
                {"group": "encoder", "label": "TX", "key": "gw-uart/TX", "op": "set_peripheral_pin", "disabled": true, "sdoIndex": "0x2602"},
                {"group": "encoder", "label": "RX", "key": "gw-uart/RX", "op": "set_peripheral_pin", "disabled": true, "sdoIndex": "0x2603"},
                {"group": "encoder", "label": "DE", "key": "gw-uart/DE", "op": "set_peripheral_pin", "disabled": true, "sdoIndex": "0x2604"}
            ]
        });
        let visible = |when: &Value| {
            let path = when["path"].as_str().unwrap_or("");
            let actual = path
                .strip_prefix("$code")
                .and_then(|p| code.pointer(p))
                .unwrap_or(&Value::Null);
            if !when["eq"].is_null() {
                actual == &when["eq"]
            } else if !when["ne"].is_null() {
                actual != &when["ne"]
            } else {
                true
            }
        };
        let make_rows = |offline: bool, uart_inst: u32| {
            let base = if uart_inst == 4 { 0x70 } else { 0x60 };
            vec![
                json!({"sdoId": 0x2107, "index": "0x2107", "integer": true, "value": 1500, "writable": !offline, "preview": offline}),
                json!({"sdoId": 0x2202, "index": "0x2202", "value": 25.0, "writable": !offline, "preview": offline}),
                json!({"sdoId": 0x2204, "index": "0x2204", "integer": true, "value": 2015, "writable": !offline, "preview": offline}),
                json!({"sdoId": 0x2403, "index": "0x2403", "integer": true, "value": 0, "writable": !offline, "preview": offline}),
                json!({"sdoId": 0x2404, "index": "0x2404", "integer": true, "value": 160, "writable": !offline, "preview": offline}),
                json!({"sdoId": 0x2405, "index": "0x2405", "integer": true, "value": 161, "writable": !offline, "preview": offline}),
                json!({"sdoId": 0x2501, "index": "0x2501", "integer": true, "value": 0, "writable": !offline, "preview": offline}),
                json!({"sdoId": 0x2502, "index": "0x2502", "integer": true, "value": 198, "writable": !offline, "preview": offline}),
                json!({"sdoId": 0x2503, "index": "0x2503", "integer": true, "value": 0, "writable": !offline, "preview": offline}),
                json!({"sdoId": 0x2601, "index": "0x2601", "integer": true, "value": uart_inst, "writable": !offline, "preview": offline}),
                json!({"sdoId": 0x2602, "index": "0x2602", "integer": true, "value": base, "writable": !offline, "preview": offline}),
                json!({"sdoId": 0x2603, "index": "0x2603", "integer": true, "value": base + 1, "writable": !offline, "preview": offline}),
                json!({"sdoId": 0x2604, "index": "0x2604", "integer": true, "value": base + 2, "writable": !offline, "preview": offline}),
            ]
        };

        let mut offline_rows = make_rows(true, 0);
        order_entries(&mut offline_rows, &preview, &wb, "configure");
        layout_entries(&mut offline_rows, &wb, "configure", &code, visible);
        fn find(rows: &[Value], id: u64) -> Option<&Value> {
            rows.iter().find(|r| r["sdoId"] == id)
        }
        assert!(find(&offline_rows, 0x2403).is_some());
        assert!(find(&offline_rows, 0x2404).is_none());
        assert!(find(&offline_rows, 0x2405).is_none());
        for id in [
            0x2107, 0x2202, 0x2204, 0x2501, 0x2502, 0x2503, 0x2601, 0x2602, 0x2603, 0x2604,
        ] {
            assert!(find(&offline_rows, id).is_some(), "missing 0x{id:04X}");
        }
        assert!(
            find(&offline_rows, 0x2107)
                .unwrap()
                .get("projectSchema")
                .is_none()
        );
        assert!(
            find(&offline_rows, 0x2602)
                .unwrap()
                .get("projectSchema")
                .is_none()
        );
        assert!(find(&offline_rows, 0x2601).unwrap()["projectField"]["sdoEditOffline"] == true);
        assert!(!offline_rows.iter().any(|r| r["label"] == "端电压转换系数"));

        let mut live_uart4 = make_rows(false, 4);
        order_entries(&mut live_uart4, &preview, &wb, "configure");
        layout_entries(&mut live_uart4, &wb, "configure", &code, visible);
        assert!(find(&live_uart4, 0x2404).is_none());
        assert_eq!(
            find(&live_uart4, 0x2602).unwrap()["options"],
            json!({"112": "PC16"})
        );
        assert_eq!(
            find(&live_uart4, 0x2603).unwrap()["options"],
            json!({"113": "PC17"})
        );
        assert_eq!(
            find(&live_uart4, 0x2604).unwrap()["options"],
            json!({"114": "PC18"})
        );
    }
}
