use super::*;

pub(super) fn module_param_to_page(module_id: &str, param_key: &str) -> &'static str {
    if module_id == "hw-drivers" {
        if param_key.starts_with("gateDriver") {
            return "board";
        }
        return "actuator";
    }
    if let Some(p) = module_layout::page_for_module(module_id) {
        p.id
    } else {
        match module_id {
            "hw-platform" | "hw-peripherals" => "board",
            _ => "overview",
        }
    }
}

pub(super) fn is_mirrored_dual_encoder_output_key(key: &str) -> bool {
    matches!(
        key,
        "outputEncoderCapability"
            | "outputEncoderType"
            | "outputEncoderVendor"
            | "outputEncoderHallMode"
            | "outputEncoderInterface"
            | "outputEncoderResource"
            | "outputEncoderAngleDomain"
            | "outputEncoderTiming"
            | "outputEncoderRateHz"
            | "outputEncoderTimeoutUs"
            | "outputEncoderBitrate"
            | "hallCapability"
    )
}

pub(super) fn dual_encoder_mirror_target(pointer: &str) -> Option<&'static str> {
    let key = pointer.strip_prefix("/instances/hw-drivers/parameters/")?;
    match key {
        "encoderCapability" => Some("outputEncoderCapability"),
        "motorEncoderType" => Some("outputEncoderType"),
        "motorEncoderVendor" => Some("outputEncoderVendor"),
        "motorEncoderHallMode" => Some("outputEncoderHallMode"),
        "motorEncoderInterface" => Some("outputEncoderInterface"),
        "motorEncoderResource" => Some("outputEncoderResource"),
        "motorEncoderAngleDomain" => Some("outputEncoderAngleDomain"),
        "motorEncoderTiming" => Some("outputEncoderTiming"),
        "motorEncoderRateHz" => Some("outputEncoderRateHz"),
        "motorEncoderTimeoutUs" => Some("outputEncoderTimeoutUs"),
        "motorEncoderBitrate" => Some("outputEncoderBitrate"),
        _ => None,
    }
}

pub(super) fn dual_encoder_localized_label(mod_id: &str, key: &str, default_lbl: &str) -> String {
    if mod_id != "hw-drivers" {
        return default_lbl.to_owned();
    }
    match key {
        "encoderBits" => "内圈分辨率".into(),
        "outputEncoderBits" => "外圈分辨率".into(),
        "motorEncoderCountsPerRev" => "内圈每圈计数".into(),
        "outputEncoderCountsPerRev" => "外圈每圈计数".into(),
        "motorEncoderModel" => "内圈器件型号".into(),
        "outputEncoderModel" => "外圈器件型号".into(),
        "motorEncoderDirection" => "内圈方向处理".into(),
        "outputEncoderDirection" => "外圈方向处理".into(),
        _ => default_lbl.to_owned(),
    }
}

pub(super) fn sanitize_bound(v: Option<f64>) -> (Value, bool) {
    match v {
        Some(m) if m > 0.0 && m < 1e-9 => (json!(0.0), true),
        Some(m) if m.abs() < 1e-9 => (json!(0.0), false),
        Some(m) => (json!(m), false),
        None => (Value::Null, false),
    }
}

pub(super) fn localize_param_schema(
    mod_id: &str,
    key: &str,
    param: &Value,
    inst_params: &Value,
) -> Value {
    let cur_val = inst_params
        .get(key)
        .or_else(|| param.get("defaultValue"))
        .cloned()
        .unwrap_or(Value::Null);
    let (clean_min, exclusive_min) = sanitize_bound(param["min"].as_f64());
    let (clean_max, _) = sanitize_bound(param["max"].as_f64());
    let mut options = Vec::new();
    if let Some(arr) = param["options"].as_array() {
        for opt in arr {
            let raw_val = &opt["value"];
            let raw_lbl = configuration::label(&opt["label"]);
            if matches!(raw_val.as_str(), Some("unselected" | "unconfirmed"))
                || matches!(
                    raw_lbl,
                    "尚未确定" | "待确定" | "尚未确认" | "未确认" | "未选择" | "待选择" | "请选择"
                )
            {
                continue;
            }
            let (short_lbl, note) = split_label_and_note(raw_lbl);
            let mut opt_json = json!({
                "value": raw_val,
                "label": short_lbl,
                "note": note
            });
            if let Some(grp) = opt["group"].as_str().filter(|g| !g.is_empty()) {
                opt_json["group"] = json!(grp);
            }
            options.push(opt_json);
        }
    }
    let base_lbl = configuration::label(&param["label"]);
    let final_lbl = dual_encoder_localized_label(mod_id, key, base_lbl);
    let clean_cur_val = if matches!(cur_val.as_str(), Some("unselected" | "unconfirmed")) {
        if key.ends_with("Capability") {
            json!("absent")
        } else if mod_id == "app-communication" && key == "bus" {
            json!("canfd")
        } else {
            Value::Null
        }
    } else {
        cur_val
    };
    json!({
        "key": key,
        "pointer": format!("/instances/{mod_id}/parameters/{key}"),
        "label": final_lbl,
        "description": param["description"].as_str().unwrap_or(""),
        "type": param["type"].as_str().unwrap_or("number"),
        "unit": param["unit"].as_str().unwrap_or(""),
        "min": clean_min,
        "exclusiveMin": exclusive_min,
        "max": clean_max,
        "value": clean_cur_val,
        "options": options
    })
}

pub(super) fn localize_child_field(
    mod_id: &str,
    child_idx: usize,
    key: &str,
    field: &Value,
    child_params: &Value,
) -> Value {
    let cur_val = child_params
        .get(key)
        .or_else(|| field.get("defaultValue"))
        .cloned()
        .unwrap_or(Value::Null);
    let (clean_min, exclusive_min) = sanitize_bound(field["min"].as_f64());
    let (clean_max, _) = sanitize_bound(field["max"].as_f64());
    json!({
        "key": key,
        "pointer": format!("/instances/{mod_id}/parameters/children/{child_idx}/parameters/{key}"),
        "label": configuration::label(&field["label"]),
        "type": field["type"].as_str().unwrap_or("number"),
        "unit": field["unit"].as_str().unwrap_or(""),
        "min": clean_min,
        "exclusiveMin": exclusive_min,
        "max": clean_max,
        "value": cur_val
    })
}

pub(super) fn localize_core_fields(mcu_def: &Value) -> Value {
    let mut map = serde_json::Map::new();
    if let Some(cores) = mcu_def["cores"].as_array() {
        let single = cores.len() <= 1;
        for core in cores {
            let cid = core["id"].as_str().unwrap_or("cpu0");
            let core_title = configuration::label(&core["label"]);
            let mut items = Vec::new();
            if let Some(fields) = mcu_def["coreFields"][cid].as_array() {
                for f in fields {
                    let key = f["key"].as_str().unwrap_or("");
                    let raw_lbl = configuration::label(&f["label"]);
                    let lbl = if single && raw_lbl.contains("主频") {
                        "内核主频".to_owned()
                    } else if single {
                        raw_lbl.replace("RISC-V ", "")
                    } else if raw_lbl.starts_with(core_title) {
                        raw_lbl.to_owned()
                    } else {
                        format!("{core_title} {raw_lbl}")
                    };
                    let (clean_min, _) = sanitize_bound(f["min"].as_f64());
                    let (clean_max, _) = sanitize_bound(f["max"].as_f64());
                    items.push(json!({
                        "key": key,
                        "pointer": format!("/instances/hw-platform/parameters/coreConfigs/{cid}/{key}"),
                        "label": lbl,
                        "type": f["type"].as_str().unwrap_or("number"),
                        "unit": f["unit"].as_str().unwrap_or(""),
                        "min": clean_min,
                        "max": clean_max
                    }));
                }
            }
            map.insert(cid.to_owned(), Value::Array(items));
        }
    }
    Value::Object(map)
}

pub(super) fn canonical_neo_board_id(id: &str) -> &str {
    if !id.starts_with("neo_") {
        return id;
    }
    for suffix in ["_kw", "_ld", "_smh", "_xh"] {
        if let Some(stem) = id.strip_suffix(suffix) {
            return stem;
        }
    }
    id
}

pub(super) fn canonical_neo_board_name(name: &str) -> &str {
    if !name.starts_with("NEO_") {
        return name;
    }
    for suffix in ["_KW", "_LD", "_SMH", "_XH"] {
        if let Some(stem) = name.strip_suffix(suffix) {
            return stem;
        }
    }
    name
}

pub(super) fn neo_board_variants() -> Vec<(String, String, Value)> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    let cat = configuration::catalog();
    for item in configuration::items(&cat["actuatorPresets"]) {
        let asset = item.get("asset").unwrap_or(item);
        if !asset["boardConfig"].is_object() {
            continue;
        }
        let Some(raw_id) = asset["id"].as_str().filter(|id| id.starts_with("neo_")) else {
            continue;
        };
        let id = canonical_neo_board_id(raw_id);
        if seen.insert(id.to_owned()) {
            let name = canonical_neo_board_name(asset["name"].as_str().unwrap_or(raw_id));
            out.push((id.to_owned(), name.to_owned(), asset.clone()));
        }
    }
    out
}

pub(super) fn selected_board_preset(board: &Value) -> Value {
    let raw_id = board["id"].as_str().unwrap_or_default();
    let id = canonical_neo_board_id(raw_id);
    if id != "neo"
        && (neo_board_variants().iter().any(|(vid, _, _)| vid == id)
            || configuration::items(&configuration::catalog()["boardPresets"])
                .iter()
                .any(|b| b["id"] == id))
    {
        json!(id)
    } else {
        json!("driver-0")
    }
}

fn board_preset_note(mcu: &str, gate_driver: &str) -> String {
    let gate = match gate_driver {
        "discrete" => "分立驱动",
        "" | "unselected" => return mcu.to_owned(),
        model => model,
    };
    format!("{mcu} · {gate}")
}

pub(super) fn build_board_preset_list() -> Vec<Value> {
    let mut out = vec![json!({"value": "driver-0", "label": "自定义", "note": ""})];
    for board in configuration::items(&configuration::catalog()["boardPresets"]) {
        let Some(id) = board["id"].as_str() else {
            continue;
        };
        let driver = &board["driver"];
        let mcu = driver["mcu"].as_str().unwrap_or_default();
        let gate = driver["hardware"]["hw-drivers"]["gateDriverModel"]
            .as_str()
            .unwrap_or_default();
        if id == "neo" {
            out.extend(neo_board_variants().into_iter().map(|(vid, vname, asset)| {
                let model = asset["boardConfig"]["gateDriver"].as_str().unwrap_or(gate);
                json!({
                    "value": vid, "label": vname, "mcu": mcu,
                    "note": board_preset_note(mcu, model)
                })
            }));
        } else {
            out.push(json!({
                "value": id, "label": board["name"].as_str().unwrap_or(id), "mcu": mcu,
                "note": board_preset_note(mcu, gate)
            }));
        }
    }
    out
}

pub(super) fn build_actuator_preset_list() -> Vec<Value> {
    let mut out = vec![json!({"value": "actuator-0", "label": "自定义"})];
    out.extend(
        configuration::items(&configuration::catalog()["actuatorPresets"])
            .iter()
            .filter_map(|item| {
                let asset = if item["asset"].is_object() {
                    &item["asset"]
                } else {
                    item
                };
                let id = asset["id"].as_str()?;
                let name = asset["name"].as_str().unwrap_or(id);
                Some(json!({"value": id, "label": name}))
            }),
    );
    out
}

pub(super) fn available_mcu_options() -> Vec<Value> {
    let mut opts = Vec::new();
    for v in configuration::items(&configuration::catalog()["mcus"]) {
        if let Some(mcu) = v["mcu"].as_str()
            && platforms::for_mcu(mcu).is_some()
        {
            let vendor = v["vendor"].as_str().unwrap_or("");
            opts.push(json!({"value": mcu, "label": mcu, "note": vendor}));
        }
    }
    opts
}

pub(super) fn build_flash_sector_options(mcu_def: &Value) -> Vec<Value> {
    let mut opts = Vec::new();
    if let Some(banks) = mcu_def["memory"]["layout"]["banks"].as_array() {
        let multi_bank = banks.len() > 1;
        for bank in banks {
            let bank_id = bank["id"].as_str().unwrap_or("flash");
            let bank_name = configuration::label(&bank["name"]);
            let base_addr = bank["baseAddress"].as_u64().unwrap_or(0);
            if let Some(sectors) = bank["sectors"].as_array() {
                for (idx, sec) in sectors.iter().enumerate() {
                    let sid = sec["id"].as_str().unwrap_or("");
                    let sz_kib = sec["sizeKiB"]
                        .as_f64()
                        .or_else(|| sec["sizeBytes"].as_f64().map(|b| b / 1024.0))
                        .unwrap_or(4.0);
                    let addr_str = sec["address"]
                        .as_u64()
                        .or_else(|| {
                            sec["offsetKiB"]
                                .as_u64()
                                .map(|off| base_addr.saturating_add(off * 1024))
                        })
                        .filter(|a| *a > 0)
                        .map(|a| format!("0x{a:08X}"))
                        .unwrap_or_default();
                    let label = if multi_bank {
                        format!("{bank_name} · 扇区 {idx}")
                    } else {
                        format!("扇区 {idx}")
                    };
                    let note = if addr_str.is_empty() {
                        format!("{sz_kib:.0} KB")
                    } else {
                        format!("{addr_str} · {sz_kib:.0} KB")
                    };
                    opts.push(json!({
                        "value": format!("{bank_id}:{sid}"),
                        "label": label,
                        "hideNoteInTrigger": true,
                        "note": note
                    }));
                }
            }
        }
    }
    opts
}

pub(super) fn build_peripheral_rows(v3_board: &Value) -> Vec<Value> {
    v3_board["peripherals"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| {
            let pins_txt = p["pins"]
                .as_object()
                .map(|m| {
                    m.iter()
                        .map(|(k, v)| format!("{k}: {}", v.as_str().unwrap_or("-")))
                        .collect::<Vec<_>>()
                        .join(" · ")
                })
                .unwrap_or_else(|| "-".into());
            let settings_txt = p["settings"]
                .as_object()
                .map(|m| {
                    m.iter()
                        .map(|(k, v)| {
                            let val = v
                                .as_str()
                                .map(str::to_owned)
                                .unwrap_or_else(|| v.to_string());
                            format!("{k}={val}")
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default();
            json!({
                "id": p["id"],
                "kind": p["kind"],
                "preset": p["preset"],
                "name": p["name"].as_str().unwrap_or("-"),
                "instance": p["instance"].as_str().unwrap_or("-"),
                "pinsText": pins_txt,
                "settingsText": settings_txt
            })
        })
        .collect()
}

pub(super) fn build_clock_field_list(config: &Value, core_fields: &Value) -> Vec<Value> {
    let hw_plat = &config["instances"]["hw-platform"]["parameters"];
    let mut out = vec![json!({
        "key": "oscillatorHz",
        "label": "外部晶振频率",
        "type": "number",
        "unit": "Hz",
        "min": 1_000_000.0,
        "max": Value::Null,
        "value": hw_plat["oscillatorHz"],
        "op": "set_pointer",
        "pointer": "/instances/hw-platform/parameters/oscillatorHz"
    })];
    if let Some(obj) = core_fields.as_object() {
        for (cid, arr_val) in obj {
            if let Some(arr) = arr_val.as_array() {
                for f in arr {
                    let key = f["key"].as_str().unwrap_or("");
                    if f["type"].as_str() != Some("number") {
                        continue;
                    }
                    let cur_val = &hw_plat["coreConfigs"][cid][key];
                    if !cur_val.is_null() {
                        out.push(json!({
                            "key": key,
                            "label": f["label"],
                            "type": "number",
                            "unit": f["unit"],
                            "min": f["min"],
                            "max": f["max"],
                            "value": cur_val,
                            "op": "set_pointer",
                            "pointer": f["pointer"]
                        }));
                    }
                }
            }
        }
    }
    if crate::neo_pins::supported(config) {
        use crate::generator::stm32_board;
        let key = "microsecondTimer";
        let mut timer = localize_param_schema(
            "hw-platform",
            key,
            &configuration::field("hw-platform", key),
            hw_plat,
        );
        if !matches!(timer["value"].as_str(), Some("TIM2" | "TIM5")) {
            timer["value"] = json!(stm32_board::default_microsecond_timer(config));
        }
        for option in timer["options"].as_array_mut().into_iter().flatten() {
            if stm32_board::microsecond_timer(config, &option["value"]).is_err() {
                option["disabled"] = json!(true);
                option["note"] = json!("已占用");
            }
        }
        out.push(timer);
    }
    out
}

pub(super) fn split_label_and_note(raw: &str) -> (String, String) {
    for sep in [" · ", " - ", " — "] {
        if let Some((left, right)) = raw.split_once(sep) {
            return (left.trim().to_owned(), right.trim().to_owned());
        }
    }
    (raw.to_owned(), String::new())
}
