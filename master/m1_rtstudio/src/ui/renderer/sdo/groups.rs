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

use rt_shared::divider_options_and_notes;

fn sdo_numeric_value(rows: &[Value], metadata: &HashMap<u64, &Value>, id: u64) -> Option<f64> {
    rows.iter()
        .find(|row| row["sdoId"].as_u64() == Some(id))
        .and_then(|row| row["value"].as_f64())
        .or_else(|| metadata.get(&id).and_then(|row| row["value"].as_f64()))
        .filter(|v| v.is_finite())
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
    let pwm_hz = sdo_numeric_value(rows, &metadata, 0x2401)
        .filter(|&v| v > 0.0)
        .map(|khz| khz * 1000.0);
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
    let drv8353_active = sdo_numeric_value(rows, &metadata, 0x2501) == Some(1.0);
    for row in rows.iter_mut() {
        let Some(id) = row["sdoId"].as_u64() else {
            continue;
        };
        if matches!(id, 0x2502..=0x2508) && !drv8353_active {
            row["sdoHidden"] = json!(true);
        }
        if matches!(id, 0x3101 | 0x4201 | 0x4301 | 0x4401 | 0x4501) {
            let (upstream_hz, min_out_hz) = match id {
                0x3101 => (pwm_hz, 1000.0),
                0x4201 => (ctrl_hz, 1.0),
                0x4301 | 0x4401 => (torque_hz, 1.0),
                0x4501 => (velocity_hz, 1.0),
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
                "$code/project/board/power/deadtimeNs"
            ]
        );
        assert!(!rows.iter().any(|r| r["projectField"]["valuePath"]
            == "$code/configuration/instances/hw-peripherals/parameters/currentLoopDivider"));
    }

    #[test]
    fn board_hardware_specs_and_pin_table_stay_project_only_outside_sdo() {
        let wb: Value = crate::ui::workbench::load_repo_workbench();
        let board = list(&wb["workspaces"])
            .iter()
            .flat_map(|w| list(&w["pages"]))
            .find(|p| p["id"] == "board")
            .unwrap();
        for title in ["硬件规格", "引脚分配"] {
            let card = list(&board["blocks"])
                .iter()
                .find(|b| b["title"] == title)
                .unwrap_or_else(|| panic!("missing board card {title}"));
            assert_eq!(card["projectOnly"], true);
        }
        let code = json!({
            "peripheralRows": [
                {"name": "三相PWM", "instance": "HRTIM1", "pinsText": "A1: PC6"}
            ],
            "pinFields": [
                {"group": "current", "label": "U 相电流 ADC1", "key": "ADC1/INP0"}
            ]
        });
        let mut rows = Vec::new();
        layout_entries(&mut rows, &wb, "configure", &code, |_| true);
        assert!(
            !rows
                .iter()
                .any(|row| row["projectSchema"]["key"].is_string())
        );
        assert!(
            !rows
                .iter()
                .any(|row| row["projectBlock"]["rowsPath"] == "$code/peripheralRows")
        );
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
        ] {
            let f = fields.iter().find(|f| f["valuePath"] == path).unwrap();
            assert_eq!(f["projectOnly"], true);
            assert_ne!(
                f["requiresSdo"], true,
                "{path} must be visible without a device"
            );
            assert_eq!(f["onChange"]["params"]["op"], op);
        }
        assert!(
            !fields
                .iter()
                .any(|f| f["valuePath"] == "$code/configuration/target/mcu")
        );
        let hw_spec = list(&board["blocks"])
            .iter()
            .find(|b| b["title"] == "硬件规格")
            .unwrap();
        let mcu_field = list(&hw_spec["children"][0]["children"])
            .iter()
            .find(|f| f["valuePath"] == "$code/configuration/target/mcu")
            .unwrap();
        assert_eq!(mcu_field["projectOnly"], true);
        assert_eq!(mcu_field["readonly"], true);
        assert!(paths.contains(&"$act/motor/ntcModel"));
        assert!(paths.contains(&"$code/boardNtcModel"));
        assert!(paths.contains(&"$code/driverDevices/encoderDeviceId"));
        assert!(paths.contains(&"$code/driverDevices/torqueDeviceId"));
        assert!(paths.contains(&"$code/driverDevices/torqueBitrate"));
        assert!(!paths.contains(&"$code/driverDevices/encoderBitrate"));
        assert!(!paths.contains(&"$code/actuatorSensors"));
        assert!(!paths.contains(&"$code/project/board/power/adcBits"));
        assert!(!paths.contains(&"$code/project/board/power/busVoltageV"));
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
            !rows.iter().any(|row| heading(row) == "硬件规格"
                || heading(row) == "引脚分配"
                || row["label"] == "外部晶振频率"
                || row["label"] == "微秒计时器"
                || row["label"] == "ADC 有效位数"
                || row["label"] == "母线标称电压"),
            "read-only hardware specs and pin tables should not appear in SDO"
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
    fn indexed_board_gate_and_interface_fields_edit_offline_and_use_device_values_online() {
        let wb: Value = crate::ui::workbench::load_repo_workbench();
        let code = json!({
            "driverDevices": {"gateDeviceId": "drv8353"},
            "sdoFieldIndices": {
                "$code/driverDevices/gateDeviceId": "0x2501",
                "$code/configuration/instances/hw-drivers/parameters/gateDriverSourceHighMa": "0x2502",
                "$code/configuration/instances/hw-drivers/parameters/gateDriverSinkHighMa": "0x2503",
                "$code/configuration/instances/hw-drivers/parameters/gateDriverSourceLowMa": "0x2504",
                "$code/configuration/instances/hw-drivers/parameters/gateDriverSinkLowMa": "0x2505",
                "$code/configuration/instances/hw-drivers/parameters/gateDriverDeadtimeNs": "0x2506",
                "$code/configuration/instances/hw-drivers/parameters/gateDriverVdsMv": "0x2507",
                "$code/configuration/instances/hw-drivers/parameters/gateDriverDeglitchUs": "0x2508",
                "$code/driverDevices/encoderInterfaceValue": "0x2601"
            }
        });
        let indices = [
            "0x2501", "0x2502", "0x2503", "0x2504", "0x2505", "0x2506", "0x2507", "0x2508",
            "0x2601",
        ];
        for offline in [true, false] {
            let mut rows = indices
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
            for index in indices {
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
    fn live_divider_notes_follow_live_sdo_values() {
        let wb: Value = crate::ui::workbench::load_repo_workbench();
        let preview = json!([
            {"sdoId": 0x2401, "moduleId": "board", "group": "PWM", "label": "PWM 载波频率", "unit": "kHz", "value": 20.0},
            {"sdoId": 0x2501, "moduleId": "board", "group": "栅极驱动器", "label": "驱动方案", "options": {"0": "分立驱动", "1": "DRV8353"}},
            {"sdoId": 0x3101, "moduleId": "algo-current", "group": "电流环", "label": "PWM 分频系数"},
            {"sdoId": 0x4201, "moduleId": "algo-control", "group": "力矩环", "label": "控制任务分频系数"},
            {"sdoId": 0x4401, "moduleId": "algo-control", "group": "速度环", "label": "力矩环分频系数"},
            {"sdoId": 0x4501, "moduleId": "algo-control", "group": "位置环", "label": "速度环分频系数"},
            {"sdoId": 0xA303, "moduleId": "app-scheduler", "group": "调度任务频率", "label": "控制环", "value": 1000.0}
        ]);
        let code = json!({
            "sdoFieldIndices": {
                "$code/project/board/power/pwmHz": "0x2401",
                "$code/driverDevices/gateDeviceId": "0x2501"
            }
        });
        let mut live_rows = vec![
            json!({"sdoId": 0x2401, "index": "0x2401", "value": 25.0, "writable": true, "preview": false}),
            json!({"sdoId": 0x2501, "index": "0x2501", "integer": true, "value": 0, "writable": true, "preview": false}),
            json!({"sdoId": 0x3101, "index": "0x3101", "integer": true, "value": 1, "max": 65536.0, "writable": true, "preview": false}),
            json!({"sdoId": 0x4201, "index": "0x4201", "integer": true, "value": 2, "max": 65535.0, "writable": true, "preview": false}),
            json!({"sdoId": 0x4401, "index": "0x4401", "integer": true, "value": 2, "max": 65535.0, "writable": true, "preview": false}),
            json!({"sdoId": 0x4501, "index": "0x4501", "integer": true, "value": 1, "max": 65535.0, "writable": true, "preview": false}),
            json!({"sdoId": 0xA303, "index": "0xA303", "value": 1000.0, "writable": true, "preview": false}),
        ];

        order_entries(&mut live_rows, &preview, &wb, "configure");
        layout_entries(&mut live_rows, &wb, "configure", &code, |_| true);
        fn find(rows: &[Value], id: u64) -> Option<&Value> {
            rows.iter().find(|r| r["sdoId"] == id)
        }
        assert_eq!(
            find(&live_rows, 0x3101).unwrap()["optionNotes"]["1"],
            "25 kHz"
        );
        assert_eq!(
            find(&live_rows, 0x4201).unwrap()["optionNotes"]["1"],
            "1 kHz"
        );
        assert_eq!(
            find(&live_rows, 0x4201).unwrap()["optionNotes"]["2"],
            "500 Hz"
        );
        assert_eq!(
            find(&live_rows, 0x4401).unwrap()["optionNotes"]["1"],
            "500 Hz"
        );
        assert_eq!(
            find(&live_rows, 0x4501).unwrap()["optionNotes"]["1"],
            "250 Hz"
        );
    }

    #[test]
    fn yita_board_sdo_hides_terminal_voltage_and_tracks_live_uart() {
        let wb: Value = crate::ui::workbench::load_repo_workbench();
        let preview = json!([
            {"sdoId": 0x2201, "moduleId": "board", "group": "电压采样", "label": "母线电压转换系数"},
            {"sdoId": 0x2501, "moduleId": "board", "group": "栅极驱动器", "label": "驱动方案", "options": {"0": "分立驱动"}},
            {"sdoId": 0x2601, "moduleId": "board", "group": "编码器", "label": "通信接口", "options": {"0": "UART0", "4": "UART4"}}
        ]);
        let code = json!({
            "hasTerminalVoltage": false,
            "driverDevices": {"hasEncoder": true, "hasTorque": false, "hasGateBus": false, "gateDeviceId": "discrete"},
            "sdoFieldIndices": {
                "$code/project/board/power/busVoltageScaleV": "0x2201",
                "$code/driverDevices/gateDeviceId": "0x2501",
                "$code/driverDevices/encoderInterfaceValue": "0x2601"
            }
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
            vec![
                json!({"sdoId": 0x2201, "index": "0x2201", "value": 25.0, "writable": !offline, "preview": offline}),
                json!({"sdoId": 0x2501, "index": "0x2501", "integer": true, "value": 0, "writable": !offline, "preview": offline}),
                json!({"sdoId": 0x2601, "index": "0x2601", "integer": true, "value": uart_inst, "writable": !offline, "preview": offline}),
            ]
        };

        let mut offline_rows = make_rows(true, 0);
        order_entries(&mut offline_rows, &preview, &wb, "configure");
        layout_entries(&mut offline_rows, &wb, "configure", &code, visible);
        fn find(rows: &[Value], id: u64) -> Option<&Value> {
            rows.iter().find(|r| r["sdoId"] == id)
        }
        for id in [0x2201, 0x2501, 0x2601] {
            assert!(find(&offline_rows, id).is_some(), "missing 0x{id:04X}");
        }
        assert!(find(&offline_rows, 0x2601).unwrap()["projectField"]["sdoEditOffline"] == true);
        assert!(!offline_rows.iter().any(|r| r["label"] == "端电压转换系数"));

        let mut live_uart4 = make_rows(false, 4);
        order_entries(&mut live_uart4, &preview, &wb, "configure");
        layout_entries(&mut live_uart4, &wb, "configure", &code, visible);
        assert_eq!(find(&live_uart4, 0x2601).unwrap()["value"], 4);
        assert_eq!(
            find(&live_uart4, 0x2601).unwrap()["options"],
            json!({"0": "UART0", "4": "UART4"})
        );
    }
}
