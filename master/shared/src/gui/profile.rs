use super::widgets::parse_json_scalar;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuiChannelSpec {
    pub name: String,
    #[serde(default)]
    pub unit: String,
}

pub struct ControlField<'a> {
    pub key: &'a str,
    pub label: &'a str,
    pub data_type: &'a str,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub group: Option<&'a str>,
    pub unit: Option<&'a str>,
}

impl ControlField<'_> {
    pub fn widget<'a>(&self, labels: impl Iterator<Item = (&'a str, &'a str)>) -> Value {
        let key = self.key;
        let label = self.label;
        let dtype = self.data_type.to_ascii_lowercase();
        let mut labels = labels.peekable();
        let integer = matches!(
            dtype.as_str(),
            "u8" | "i8" | "u16" | "i16" | "u32" | "i32" | "u64" | "i64"
        );
        let mut item = if dtype == "bool" {
            json!({"key":key,"label":label,"widget":"switch","off":false,"on":true})
        } else if labels.peek().is_some() {
            let mut options: Vec<_> = labels.collect();
            options.sort_by_key(|(k, _)| k.trim().parse::<i64>().unwrap_or(i64::MAX));
            let options: Vec<_> = options
                .into_iter()
                .map(|(k, v)| json!({"value":parse_json_scalar(k),"label":v}))
                .collect();
            json!({"key":key,"label":label,"widget":"select","options":options})
        } else if let (Some(lo), Some(hi)) = (self.min, self.max)
            && hi > lo
        {
            let step = if integer {
                1.0
            } else {
                ((hi - lo) / 200.).max(1e-4)
            };
            json!({"key":key,"label":label,"widget":"slider","min":lo,"max":hi,"step":step})
        } else {
            let mut item = json!({"key":key,"label":label,"widget":"number","step":if integer {1.0} else {0.1}});
            if let Some(lo) = self.min {
                item["min"] = json!(lo);
            }
            if let Some(hi) = self.max {
                item["max"] = json!(hi);
            }
            item
        };
        if let Some(group) = self.group {
            item["group"] = json!(group);
        }
        if let Some(unit) = self.unit {
            item["unit"] = json!(unit);
        }
        item
    }
}

pub fn extract_profile_controls_and_units(
    profile_doc: &Value,
) -> (Vec<Value>, Vec<GuiChannelSpec>) {
    let mut controls = Vec::new();
    let mut channels = Vec::new();
    let mut seen_ctrl = std::collections::HashSet::new();
    let mut seen_ch = std::collections::HashSet::new();

    if let Some(tx_arr) = profile_doc
        .get("pdo")
        .and_then(|p| p.get("txpdo"))
        .and_then(Value::as_array)
    {
        for entry in tx_arr {
            if let Some(key) = entry
                .get("id")
                .or_else(|| entry.get("name"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                && seen_ch.insert(key.to_owned())
            {
                let unit = entry
                    .get("unit")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_owned();
                channels.push(GuiChannelSpec {
                    name: key.to_owned(),
                    unit,
                });
            }
        }
    }

    let candidate_arrays = [
        profile_doc
            .get("pdo")
            .and_then(|p| p.get("rxpdo"))
            .and_then(Value::as_array),
        profile_doc.get("sdo").and_then(Value::as_array),
    ];
    for arr in candidate_arrays.into_iter().flatten() {
        for entry in arr {
            let writable = entry
                .get("writable")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            if !writable {
                continue;
            }
            let Some(key) = entry
                .get("id")
                .or_else(|| entry.get("name"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            if !seen_ctrl.insert(key.to_owned()) {
                continue;
            }
            let label = entry
                .get("label")
                .or_else(|| entry.get("name"))
                .and_then(Value::as_str)
                .unwrap_or(key);
            let group = entry.get("group").and_then(Value::as_str);
            let unit = entry.get("unit").and_then(Value::as_str);
            let field = ControlField {
                key,
                label,
                group,
                unit,
                data_type: entry["type"].as_str().unwrap_or("f32"),
                min: entry["min"].as_f64(),
                max: entry["max"].as_f64(),
            };
            let labels = entry
                .get("enumLabels")
                .or_else(|| entry.get("options"))
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .map(|(k, v)| (k.as_str(), v.as_str().unwrap_or(k)));
            controls.push(field.widget(labels));
            if let Some(u) = unit
                && seen_ch.insert(key.to_owned())
            {
                channels.push(GuiChannelSpec {
                    name: key.to_owned(),
                    unit: u.to_owned(),
                });
            }
        }
    }
    (controls, channels)
}
