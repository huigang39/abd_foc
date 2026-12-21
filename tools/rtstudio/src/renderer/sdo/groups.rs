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
            let index = entry["index"].as_str().map(str::to_owned).or_else(|| {
                entry["parameterId"]
                    .as_u64()
                    .map(|id| format!("0x{id:04X}"))
            })?;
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
            let mut emit = |title: &str, kind: &str, field: &Value| {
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
                            row["group"] = json!(title);
                            if row["preview"] == true && field["sdoEditOffline"] == true {
                                row["projectField"] = field.clone();
                            }
                            rows.push(row);
                        }
                    }
                }
                if matched
                    || field["requiresSdo"] == true
                    || field["readonly"] == true
                    || (field["disabled"] == true && field["computed"] != true)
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
                        for item in items {
                            for key in ["codeHex", "displayName", "reason"] {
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
                let title = card["title"].as_str().unwrap_or(page_name);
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
                            emit(label, "projectSelection", field);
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
                                "projectSchema",
                                field,
                            );
                        }
                    }
                    if card["onlyGrouped"] != true {
                        for field in remaining {
                            emit(title, "projectSchema", field);
                        }
                    }
                    for sub in list(&module["children"])
                        .iter()
                        .filter(|s| s["compiled"] != false)
                    {
                        for field in list(&sub["fields"]).iter().filter(|f| shown(f)) {
                            emit(
                                sub["title"].as_str().unwrap_or(title),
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
                        match field["kind"].as_str() {
                            Some("dynamic_fields") => {
                                for row in project_schema_fields(code, field).filter(|f| shown(f)) {
                                    emit(title, "projectSchema", row);
                                }
                            }
                            Some("field") if block["kind"] == "param_table" => {
                                emit(title, "projectField", field);
                            }
                            Some("field" | "data_table") => emit(title, "projectBlock", field),
                            _ => {}
                        }
                    }
                }
            }
            for row in &mut device {
                if row["page"] == page_name && row["layer"] == layer {
                    rows.push(row.take());
                }
            }
        }
    }
    rows.extend(device.into_iter().filter(|row| !row.is_null()));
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
        .filter_map(|p| Some((p["parameterId"].as_u64()?, p)))
        .collect();
    for row in rows.iter_mut() {
        let Some(id) = row["parameterId"].as_u64() else {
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
    rows.sort_by_key(|row| row["parameterId"].as_u64().unwrap_or(u64::MAX));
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
    if entry["parameterId"].is_null()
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
        let wb: Value = serde_json::from_str(include_str!(
            "../../../../../catalog/templates/joint-module.rtstudio.json"
        ))
        .unwrap();
        let code = json!({"moduleCatalog":[
            {"id":"app-control", "params":[
                {"key":"positionKp","sdoIndex":"0x4520"},
                {"key":"torqueKt","sdoIndex":"0x4220"},
                {"key":"speedFeedbackMethod","label":"速度计算方式"},
                {"key":"speedFeedbackBandwidthHz","sdoIndex":"0x4110"}
            ]},
            {"id":"app-state", "params":[
                {"key":"time","label":"延时"},
                {"key":"cia402Modes","type":"multiselect","label":"CiA 402 模式"}
            ]},
            {"id":"algo-modulation", "params":[
                {"key":"method","label":"调制方式"},
                {"key":"dutyMin","label":"最小占空比","disabled":true,"computed":true},
                {"key":"dutyMax","sdoIndex":"0x5120"}
            ]}
        ]});
        let preview = json!([
            {"parameterId":0x4520,"moduleId":"app-control","group":"位置环"},
            {"parameterId":0x4220,"moduleId":"app-control","group":"力矩环"},
            {"parameterId":0x4110,"moduleId":"app-control","group":"速度源"},
            {"parameterId":0x5120,"moduleId":"algo-modulation","group":"调制器"}
        ]);
        let mut rows = vec![
            json!({"index":"0x5120","parameterId":0x5120,"label":"最大占空比"}),
            json!({"index":"0x4110","parameterId":0x4110,"label":"带宽","value":11.0,"writable":true,"preview":false}),
            json!({"index":"0x4220","parameterId":0x4220,"label":"Kt"}),
            json!({"index":"0x4520","parameterId":0x4520,"label":"Kp"}),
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
                "调制器",
                "调制器"
            ]
        );
        assert!(selected[0]["projectBlock"].is_object());
        assert!(selected[1]["index"].is_null());
        assert_eq!(selected[2]["value"], 11.0);
        assert!(is_live_entry(selected[2]));
        assert_eq!(selected[6]["projectSchema"]["disabled"], true);
        assert!(selected[6]["index"].is_null());
        assert_eq!(selected[7]["index"], "0x5120");
        let state: Vec<_> = rows.iter().filter(|r| module(r).1 == "状态机").collect();
        assert_eq!(heading(state[0]), "CiA 402 模式");
        assert!(state[0]["projectSelection"].is_object());
        assert_eq!(state[1]["label"], "延时");
    }

    #[test]
    fn current_divider_is_first_and_board_pwm_keeps_carrier_and_deadtime() {
        let wb: Value = serde_json::from_str(include_str!(
            "../../../../../catalog/templates/joint-module.rtstudio.json"
        ))
        .unwrap();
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
                "$code/v3/board/power/pwmHz",
                "$code/v3/board/power/deadtimeNs"
            ]
        );
        assert!(!rows.iter().any(|r| r["projectField"]["valuePath"]
            == "$code/configuration/instances/hw-peripherals/parameters/currentLoopDivider"));
    }

    #[test]
    fn inline_pins_follow_their_cards_and_stay_project_only() {
        let wb: Value = serde_json::from_str(include_str!(
            "../../../../../catalog/templates/joint-module.rtstudio.json"
        ))
        .unwrap();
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
        let wb: Value = serde_json::from_str(include_str!(
            "../../../../../catalog/templates/joint-module.rtstudio.json"
        ))
        .unwrap();
        let mut rows = vec![json!({"index":"0x1410"})];
        layout_entries(
            &mut rows,
            &wb,
            "configure",
            &json!({"sdoFieldIndices":{"$code/driverDevices/encoderBitrate":"0x1410"}}),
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
        assert!(paths.contains(&"$code/v3/board/power/adcBits"));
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
            rows.iter()
                .filter(|r| r["id"]
                    .as_str()
                    .is_some_and(|id| id.starts_with("project.")))
                .all(|r| r["index"].is_null() && !is_live_entry(r))
        );
    }

    #[test]
    fn indexed_torque_sensor_replaces_the_project_selector_in_sdo() {
        let wb: Value = serde_json::from_str(include_str!(
            "../../../../../catalog/templates/joint-module.rtstudio.json"
        ))
        .unwrap();
        let code = json!({"sdoFieldIndices":{"$code/driverDevices/torqueDeviceId":"0x1280"}});
        for preview in [true, false] {
            let mut rows =
                vec![json!({"index":"0x1280","label":"力矩传感器型号","preview":preview})];
            layout_entries(&mut rows, &wb, "configure", &code, |_| true);
            assert_eq!(rows.iter().filter(|r| r["index"] == "0x1280").count(), 1);
            assert!(!rows.iter().any(|r| r["projectField"]["valuePath"] == "$code/driverDevices/torqueDeviceId"));
        }
    }

    #[test]
    fn ntc_uses_one_indexed_project_dropdown_offline_and_device_values_online() {
        let wb: Value = serde_json::from_str(include_str!(
            "../../../../../catalog/templates/joint-module.rtstudio.json"
        ))
        .unwrap();
        let paths = [
            ("$act/motor/ntcModel", "0x11B0"),
            ("$code/boardNtcModel", "0x21A0"),
        ];
        let code = json!({"sdoFieldIndices": {
            "$act/motor/ntcModel": "0x11B0", "$code/boardNtcModel": "0x21A0"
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
    fn zero_readbacks_appear_once_under_calibration_with_their_original_indices() {
        let wb: Value = serde_json::from_str(include_str!(
            "../../../../../catalog/templates/joint-module.rtstudio.json"
        ))
        .unwrap();
        let code = json!({"sdoFieldIndices":{
            "$sdo/param.1240":"0x1240", "$sdo/param.1250":"0x1250",
            "$code/configuration/instances/hw-drivers/parameters/torqueSensorResidualMode":"0x1230"
        }});
        let preview = json!([
            {"parameterId":0x1230,"moduleId":"actuator","group":"力矩传感器"},
            {"parameterId":0x1240,"moduleId":"app-calibration","group":"力矩传感器标零","field":"$sdo/param.1240"},
            {"parameterId":0x1250,"moduleId":"app-calibration","group":"力矩传感器标零","field":"$sdo/param.1250"}
        ]);
        for offline in [false, true] {
            let mut rows = vec![
                json!({"parameterId":0x1230,"writable":!offline,"preview":offline,"value":2}),
                json!({"parameterId":0x1240,"writable":false,"preview":offline,"value":-0.41}),
                json!({"parameterId":0x1250,"writable":false,"preview":offline,"value":206.6}),
            ];
            order_entries(&mut rows, &preview, &wb, "configure");
            rows.retain(|row| visible_sdo_entry(row, offline));
            layout_entries(&mut rows, &wb, "configure", &code, |_| true);
            rows.retain(|row| row["parameterId"].is_number());
            assert_eq!(rows.len(), 3);
            assert_eq!(module(&rows[0]).1, "执行器");
            assert_eq!(heading(&rows[0]), "力矩传感器");
            for (row, id) in rows[1..].iter().zip([0x1240, 0x1250]) {
                assert_eq!(row["parameterId"], id);
                assert_eq!(heading(row), "力矩传感器标零");
                assert!(matches_filter(row, "算法", "校准", "标零"));
                assert!(!matches_filter(row, "全部", "执行器", ""));
                assert!(!is_live_entry(row));
            }
        }
    }

    #[test]
    fn live_calibration_values_are_visible_but_not_editable() {
        let preview = json!([
            {"parameterId":0x1230,"options":{"2":"动态滞回"}},
            {"parameterId":0x1240,"field":"$sdo/param.1240","value":0}
        ]);
        let mut rows = vec![
            json!({"parameterId":0x1230,"integer":true,"writable":true,"preview":false,"value":2.0}),
            json!({"parameterId":0x1240,"writable":false,"preview":false,"value":-0.12}),
            json!({"parameterId":0x1220,"writable":false,"preview":false}),
        ];
        order_entries(&mut rows, &preview, &Value::Null, "");
        assert!(!visible_sdo_entry(&rows[0], false));
        assert_eq!(rows[1]["options"]["2"], "动态滞回");
        assert_eq!(rows[1]["value"], 2);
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
            {"parameterId":0x1110,"moduleId":"motor","group":"电机参数","value":0.2},
            {"parameterId":0x1210,"moduleId":"motor","group":"力矩传感器"},
            {"parameterId":0x4210,"moduleId":"control","group":"力矩环"},
            {"parameterId":0x4220,"moduleId":"control","group":"力矩环"}
        ]);
        let mut rows = vec![
            json!({"parameterId":0x1210,"group":"力矩传感器"}),
            json!({"parameterId":0x4220,"label":"Kt"}),
            json!({"parameterId":0x1110,"group":"执行器","value":0.6,"writable":true}),
            json!({"parameterId":0x4210,"label":"分频系数"}),
            json!({"parameterId":0xff00,"group":"扩展参数"}),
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
        let wb: Value = serde_json::from_str(include_str!(
            "../../../../../catalog/templates/joint-module.rtstudio.json"
        ))
        .unwrap();
        let code = json!({
            "faultRows": [
                {"id": "fault-phase_loss", "codeHex": "0x2320", "displayName": "电机缺相"},
                {"id": "fault-motor_overtemperature", "codeHex": "0x4310", "displayName": "电机过温"}
            ],
            "faultThresholdCards": [
                {
                    "id": "fault-phase_loss",
                    "title": "电机缺相",
                    "fields": [
                        {"key": "durationMs", "label": "持续时间", "sdoIndex": "0xD510"},
                        {"key": "phaseMinSamples", "label": "最少采样点数"}
                    ]
                },
                {
                    "id": "fault-motor_overtemperature",
                    "title": "电机过温",
                    "fields": [
                        {"key": "warningC", "label": "预警温度", "sdoIndex": "0xD310"}
                    ]
                }
            ]
        });
        let preview = json!([
            {"parameterId": 0xD310, "moduleId": "app-fault", "group": "电机过温"},
            {"parameterId": 0xD510, "moduleId": "app-fault", "group": "缺相保护"}
        ]);
        let mut rows = vec![
            json!({"index": "0xD310", "parameterId": 0xD310, "label": "预警温度", "writable": true, "preview": false}),
            json!({"index": "0xD510", "parameterId": 0xD510, "label": "持续时间", "writable": true, "preview": false}),
        ];
        order_entries(&mut rows, &preview, &wb, "configure");
        layout_entries(&mut rows, &wb, "configure", &code, |_| true);
        let fault_rows: Vec<_> = rows.iter().filter(|r| module(r).1 == "故障").collect();
        assert_eq!(
            fault_rows.iter().map(|r| heading(r)).collect::<Vec<_>>(),
            ["可选故障", "故障表", "故障字"]
        );
        let inline = fault_rows[1]["inlineSdoEntries"].as_array().unwrap();
        assert_eq!(inline.len(), 2);
        assert_eq!(inline[0]["index"], "0xD510");
        assert_eq!(inline[0]["group"], "电机缺相");
        assert_eq!(inline[0]["faultId"], "fault-phase_loss");
        assert_eq!(inline[1]["index"], "0xD310");
        assert_eq!(inline[1]["group"], "电机过温");
        assert_eq!(inline[1]["faultId"], "fault-motor_overtemperature");
        assert!(matches_filter(fault_rows[1], "全部", "故障", "0xd310"));
        assert!(matches_filter(
            fault_rows[1],
            "全部",
            "故障",
            "最少采样点数"
        ));
        assert!(matches_filter(fault_rows[1], "全部", "电机过温", ""));
        assert!(!fault_rows.iter().any(|r| r["label"] == "最少采样点数"));
    }
}
