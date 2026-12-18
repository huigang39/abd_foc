//! A declarative extension is data, never an RPC, script or native host plugin.
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub fn identifier(s: &str) -> bool {
    s.len() <= 48
        && s.starts_with(|c: char| c.is_ascii_alphabetic())
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

pub fn valid_value(field: &Value, v: &Value) -> bool {
    match field["type"].as_str() {
        Some("boolean") => v.is_boolean(),
        Some("select") => {
            v.is_i64()
                && field["options"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|o| o["value"] == *v))
        }
        Some("integer" | "number") => v.as_f64().is_some_and(|n| {
            (field["type"] == "number" || n.fract() == 0.)
                && field["min"].as_f64().is_some_and(|min| n >= min)
                && field["max"].as_f64().is_some_and(|max| n <= max)
        }),
        _ => false,
    }
}

/// Validate the whole set before publishing it. Colliding names must never
/// shadow a built-in model or generate duplicate C macros.
pub fn validate(docs: &[Value], builtins: &[Value]) -> Result<(), String> {
    let mut ids = BTreeSet::new();
    let mut macros = BTreeSet::new();
    let mut wire_ids = BTreeSet::new();
    let mut models = BTreeSet::new();
    let mut devices = BTreeSet::new();
    for d in builtins {
        devices.insert(d["id"].as_str().unwrap_or("").to_ascii_lowercase());
        for a in d["aliases"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            models.insert(a.to_ascii_lowercase());
        }
    }
    for doc in docs {
        let id = doc["id"].as_str().unwrap_or("");
        if doc["schema"] != 1
            || !identifier(id)
            || !ids.insert(id.to_ascii_uppercase())
            || doc["title"].as_str().is_none_or(|t| t.trim().is_empty())
        {
            return Err(format!("扩展版本、名称或标识无效，或标识重复 {id}"));
        }
        let fields = doc["fields"]
            .as_array()
            .ok_or_else(|| format!("{id} 缺少 fields 数组"))?;
        if fields.len() > 128
            || (!fields.is_empty()
                && !identifier(&doc["page"].as_str().unwrap_or("").replace('-', "_")))
        {
            return Err(format!("{id} 的配置页或字段数量无效"));
        }
        for f in fields {
            let key = f["key"].as_str().unwrap_or("");
            if !identifier(key)
                || !macros.insert(macro_name(id, key))
                || f["label"].as_str().is_none_or(|s| s.trim().is_empty())
                || !valid_value(f, &f["default"])
                || (f["type"] == "select"
                    && f["options"].as_array().is_none_or(|opts| {
                        opts.iter()
                            .any(|o| !o["value"].is_i64() || !o["label"].is_string())
                    }))
            {
                return Err(format!("扩展 {id} 的字段 {key} 重复或定义无效"));
            }
        }
        if let Some(d) = doc.get("device") {
            let model = d["model"].as_str().unwrap_or("");
            let vendor = d["id"].as_str().unwrap_or("");
            let cat = d["category"].as_str().unwrap_or("");
            let wire = d["wireId"].as_u64().unwrap_or(0);
            let (min_wire, prefix) = match cat {
                "torque" => (5, "torqueSensor"),
                "encoder" => (3, "motorEncoder"),
                _ => return Err(format!("{id} 未知的传感器类型")),
            };
            if !identifier(vendor)
                || vendor != vendor.to_ascii_lowercase()
                || !devices.insert(vendor.to_owned())
                || !identifier(model)
                || !models.insert(model.to_ascii_lowercase())
                || !(min_wire..=255).contains(&wire)
                || !wire_ids.insert((cat, wire))
                || d["prefix"] != prefix
                || d["parameters"][format!("{prefix}Model")] != model
                || d["title"].as_str().is_none_or(|t| t.trim().is_empty())
                || !d["aliases"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|v| v == model))
                || !d["resources"].is_array()
            {
                return Err(format!("{id} 型号、设备描述或协议编号无效或重复"));
            }
        }
    }
    Ok(())
}

fn macro_name(id: &str, key: &str) -> String {
    format!("RT_EXT_{id}_{key}").to_ascii_uppercase()
}

pub fn cards(docs: &[Value], config: &Value) -> Value {
    let mut pages = json!({});
    for d in docs {
        let Some(page) = d["page"].as_str() else {
            continue;
        };
        let id = d["id"].as_str().unwrap();
        let mut fields = Vec::new();
        for f in d["fields"].as_array().into_iter().flatten() {
            let key = f["key"].as_str().unwrap();
            // Do not pass through actions, bindings or arbitrary paths from a manifest.
            let mut field = json!({"pointer":format!("/extensions/{id}/{key}"),
                "value":config["extensions"][id].get(key).unwrap_or(&f["default"])});
            for k in ["label", "key", "type", "unit", "min", "max", "options"] {
                if let Some(v) = f.get(k) {
                    field[k] = v.clone();
                }
            }
            fields.push(field);
        }
        if !fields.is_empty() {
            if pages[page].is_null() {
                pages[page] = json!([]);
            }
            pages[page]
                .as_array_mut()
                .unwrap()
                .push(json!({"title":d["title"],"fields":fields}));
        }
    }
    pages
}

pub fn header(docs: &[Value], project: &Value) -> Result<String, String> {
    let mut out = String::from("#pragma once\n/* Generated from catalog/extensions. */\n");
    for d in docs {
        let id = d["id"].as_str().unwrap();
        for f in d["fields"].as_array().into_iter().flatten() {
            let key = f["key"].as_str().unwrap();
            let value = project["extensions"][id].get(key).unwrap_or(&f["default"]);
            if !valid_value(f, value) {
                return Err(format!("扩展配置 {id}.{key} 类型或范围无效"));
            }
            let number = match value.as_bool() {
                Some(b) => u8::from(b).to_string(),
                None if f["type"] == "integer" => format!("{:.0}", value.as_f64().unwrap()),
                None => value.to_string(),
            };
            out.push_str(&format!("#define {} ({number})\n", macro_name(id, key)));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_algorithm_uses_the_same_definition_for_ui_and_c() {
        let mut doc = json!({"schema":1,"id":"notch","title":"陷波","page":"algo-filter",
            "fields":[{"key":"enable","label":"启用","type":"boolean","default":false,"op":"unsafe"},
                      {"key":"hz","label":"频率","type":"number","unit":"Hz","min":1,"max":200,"default":50}]});
        let docs = std::slice::from_ref(&doc);
        validate(docs, &[]).unwrap();
        let config = json!({"extensions":{"notch":{"hz":75}}});
        let ui = cards(docs, &config);
        let f = &ui["algo-filter"][0]["fields"];
        assert_eq!(f[1]["value"], 75);
        assert_eq!(f[1]["pointer"], "/extensions/notch/hz");
        assert!(f[0].get("op").is_none());
        let c = header(docs, &config).unwrap();
        assert!(c.contains("RT_EXT_NOTCH_HZ (75)") && c.contains("RT_EXT_NOTCH_ENABLE (0)"));
        assert!(header(docs, &json!({"extensions":{"notch":{"hz":500}}})).is_err());
        doc["fields"][1]["key"] = json!("ENABLE");
        assert!(validate(&[doc], &[]).is_err());
    }
}
