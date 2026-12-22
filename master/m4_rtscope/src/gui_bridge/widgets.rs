use rt_shared::gui::normalize_controls_json;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuiControlOption {
    pub value: Value,
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuiControlWidgetKind {
    Switch,
    Slider,
    Select,
    Number,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuiControlSpec {
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub unit: Option<String>,
    pub kind: GuiControlWidgetKind,
    #[serde(default)]
    pub value: Option<Value>,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub step: Option<f64>,
    #[serde(default = "default_off_val")]
    pub off: Value,
    #[serde(default = "default_on_val")]
    pub on: Value,
    #[serde(default)]
    pub options: Vec<GuiControlOption>,
}

fn default_off_val() -> Value {
    json!(false)
}

fn default_on_val() -> Value {
    json!(true)
}

impl GuiControlSpec {
    pub fn from_json(v: &Value) -> Option<Self> {
        let key = v
            .get("key")
            .or_else(|| v.get("id"))
            .and_then(Value::as_str)?
            .trim();
        if key.is_empty() {
            return None;
        }
        let label = v
            .get("label")
            .or_else(|| v.get("name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(key);
        let kind_raw = v
            .get("widget")
            .or_else(|| v.get("kind"))
            .or_else(|| v.get("type"))
            .and_then(Value::as_str)
            .unwrap_or("number")
            .to_ascii_lowercase();
        let kind = match kind_raw.as_str() {
            "switch" | "bool" | "toggle" => GuiControlWidgetKind::Switch,
            "slider" | "range" => GuiControlWidgetKind::Slider,
            "select" | "enum" => GuiControlWidgetKind::Select,
            _ => GuiControlWidgetKind::Number,
        };
        let mut options = Vec::new();
        if let Some(arr) = v.get("options").and_then(Value::as_array) {
            for item in arr {
                if let Some(val) = item.get("value") {
                    let lbl = item
                        .get("label")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                        .unwrap_or_else(|| value_to_short_text(val));
                    options.push(GuiControlOption {
                        value: val.clone(),
                        label: lbl,
                    });
                }
            }
        }
        Some(Self {
            key: key.to_owned(),
            label: label.to_owned(),
            group: v
                .get("group")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            unit: v
                .get("unit")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            kind,
            value: v.get("value").cloned().filter(|x| !x.is_null()),
            min: v
                .get("min")
                .and_then(Value::as_f64)
                .filter(|x| x.is_finite()),
            max: v
                .get("max")
                .and_then(Value::as_f64)
                .filter(|x| x.is_finite()),
            step: v
                .get("step")
                .and_then(Value::as_f64)
                .filter(|x| x.is_finite() && *x > 0.0),
            off: v.get("off").cloned().unwrap_or_else(|| json!(false)),
            on: v.get("on").cloned().unwrap_or_else(|| json!(true)),
            options,
        })
    }
}

pub fn value_to_short_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        _ => v.to_string(),
    }
}

pub(super) fn parse_control_list(v: &Value) -> Vec<GuiControlSpec> {
    if let Ok(norm) = normalize_controls_json(v) {
        norm.iter().filter_map(GuiControlSpec::from_json).collect()
    } else if let Some(arr) = v.as_array() {
        arr.iter().filter_map(GuiControlSpec::from_json).collect()
    } else {
        Vec::new()
    }
}
