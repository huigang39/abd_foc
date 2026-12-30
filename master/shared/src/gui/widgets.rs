use serde_json::{Value, json};

fn is_widget_kind(token: &str) -> bool {
    matches!(
        token.to_ascii_lowercase().as_str(),
        "switch"
            | "bool"
            | "toggle"
            | "slider"
            | "range"
            | "select"
            | "enum"
            | "number"
            | "num"
            | "step"
            | "input"
    )
}

pub fn parse_widget_spec(spec: &str) -> Result<Value, String> {
    let raw_parts: Vec<&str> = spec.split(':').map(str::trim).collect();
    if raw_parts.len() < 2 || raw_parts[0].is_empty() {
        return Err(format!(
            "无效的 --widget \"{spec}\". 格式示例: g_enable:switch:使能 | g_kp:slider:0:2:0.05:增益 | mode:select:0=关,1=开:模式"
        ));
    }
    let split_idx = raw_parts
        .iter()
        .enumerate()
        .skip(1)
        .find_map(|(i, tok)| is_widget_kind(tok).then_some(i))
        .unwrap_or(1);
    let key = raw_parts[..split_idx].join(":");
    let rest = &raw_parts[split_idx..];
    let kind = rest
        .first()
        .copied()
        .unwrap_or("number")
        .to_ascii_lowercase();
    match kind.as_str() {
        "switch" | "bool" | "toggle" => {
            let (off_val, on_val, label) = if rest.len() >= 3 && rest[1].contains(',') {
                let (a, b) = rest[1].split_once(',').unwrap_or(("0", "1"));
                (
                    parse_json_scalar(a),
                    parse_json_scalar(b),
                    rest[2..].join(":"),
                )
            } else {
                (
                    json!(false),
                    json!(true),
                    if rest.len() >= 2 {
                        rest[1..].join(":")
                    } else {
                        key.clone()
                    },
                )
            };
            Ok(json!({
                "key": key,
                "label": if label.is_empty() { key.clone() } else { label },
                "widget": "switch",
                "off": off_val,
                "on": on_val
            }))
        }
        "slider" | "range" => {
            if rest.len() < 3 {
                return Err(format!(
                    "slider 控件\"{spec}\"需要提供 min 和 max, 例如 g_kp:slider:0:2:0.05:增益"
                ));
            }
            let min = crate::strip_number_separators(rest[1])
                .parse::<f64>()
                .map_err(|_| format!("slider 最小值\"{}\"无效", rest[1]))?;
            let max = crate::strip_number_separators(rest[2])
                .parse::<f64>()
                .map_err(|_| format!("slider 最大值\"{}\"无效", rest[2]))?;
            let (step, label) = if rest.len() >= 4 {
                if let Ok(st) = crate::strip_number_separators(rest[3]).parse::<f64>() {
                    (
                        st,
                        if rest.len() >= 5 {
                            rest[4..].join(":")
                        } else {
                            key.clone()
                        },
                    )
                } else {
                    (((max - min).abs() / 100.0).max(0.001), rest[3..].join(":"))
                }
            } else {
                (((max - min).abs() / 100.0).max(0.001), key.clone())
            };
            Ok(json!({
                "key": key,
                "label": if label.is_empty() { key.clone() } else { label },
                "widget": "slider",
                "min": min,
                "max": max,
                "step": step
            }))
        }
        "select" | "enum" => {
            if rest.len() < 2 || rest[1].is_empty() {
                return Err(format!(
                    "select 控件\"{spec}\"需要枚举项, 例如 mode:select:0=关,1=开:模式"
                ));
            }
            let mut options = Vec::new();
            for pair in rest[1].split([',', '|']) {
                let pair = pair.trim();
                if pair.is_empty() {
                    continue;
                }
                let (v, l) = pair.split_once('=').unwrap_or((pair, pair));
                options.push(json!({
                    "value": parse_json_scalar(v.trim()),
                    "label": l.trim()
                }));
            }
            let label = if rest.len() >= 3 {
                rest[2..].join(":")
            } else {
                key.clone()
            };
            Ok(json!({
                "key": key,
                "label": if label.is_empty() { key.clone() } else { label },
                "widget": "select",
                "options": options
            }))
        }
        "number" | "num" | "step" | "input" => {
            let (step, label) = if rest.len() >= 2 {
                if let Ok(st) = crate::strip_number_separators(rest[1]).parse::<f64>() {
                    (
                        st,
                        if rest.len() >= 3 {
                            rest[2..].join(":")
                        } else {
                            key.clone()
                        },
                    )
                } else {
                    (0.1, rest[1..].join(":"))
                }
            } else {
                (0.1, key.clone())
            };
            Ok(json!({
                "key": key,
                "label": if label.is_empty() { key.clone() } else { label },
                "widget": "number",
                "step": step
            }))
        }
        other => Err(format!(
            "未知控件类型\"{other}\"(支持: switch, slider, select, number)"
        )),
    }
}

pub(super) fn parse_json_scalar(raw: &str) -> Value {
    let t = raw.trim();
    if t.eq_ignore_ascii_case("true") {
        return json!(true);
    }
    if t.eq_ignore_ascii_case("false") {
        return json!(false);
    }
    let cleaned = crate::strip_number_separators(t);
    if let Ok(n) = cleaned.parse::<i64>() {
        return json!(n);
    }
    if let Ok(f) = cleaned.parse::<f64>()
        && f.is_finite()
    {
        return json!(f);
    }
    json!(t)
}

pub fn normalize_controls_json(doc: &Value) -> Result<Vec<Value>, String> {
    let arr = doc
        .as_array()
        .or_else(|| doc.get("controls").and_then(Value::as_array))
        .ok_or("controls 须为 JSON 数组或包含 controls 数组的对象")?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        if let Some(spec) = item.as_str() {
            out.push(parse_widget_spec(spec)?);
            continue;
        }
        let Some(obj) = item.as_object() else {
            return Err("控件项须为对象或字符串描述".into());
        };
        let key = obj
            .get("key")
            .or_else(|| obj.get("id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or("控件项缺少 key 字段")?;
        let label = obj
            .get("label")
            .or_else(|| obj.get("name"))
            .and_then(Value::as_str)
            .unwrap_or(key);
        let raw_widget = obj
            .get("widget")
            .or_else(|| obj.get("type"))
            .and_then(Value::as_str)
            .unwrap_or("number")
            .to_ascii_lowercase();
        let widget = match raw_widget.as_str() {
            "switch" | "bool" | "toggle" => "switch",
            "slider" | "range" => "slider",
            "select" | "enum" => "select",
            _ => "number",
        };
        let mut norm = json!({
            "key": key,
            "label": label,
            "widget": widget,
        });
        for field in ["value", "on", "off", "group", "unit"] {
            if let Some(value) = obj.get(field) {
                norm[field] = value.clone();
            }
        }
        for field in ["min", "max", "step"] {
            if let Some(value) = obj.get(field).and_then(Value::as_f64) {
                norm[field] = json!(value);
            }
        }
        if let Some(opts) = obj.get("options") {
            let mut list = Vec::new();
            if let Some(o_arr) = opts.as_array() {
                for entry in o_arr {
                    if let Some(s) = entry.as_str() {
                        let (v, l) = s.split_once('=').unwrap_or((s, s));
                        list.push(json!({"value": parse_json_scalar(v), "label": l.trim()}));
                    } else if entry.is_object() {
                        list.push(json!({
                            "value": entry.get("value").cloned().unwrap_or(Value::Null),
                            "label": entry.get("label").and_then(Value::as_str).unwrap_or("")
                        }));
                    }
                }
            } else if let Some(o_map) = opts.as_object() {
                for (k, v) in o_map {
                    list.push(json!({
                        "value": parse_json_scalar(k),
                        "label": v.as_str().unwrap_or(k)
                    }));
                }
            }
            norm["options"] = json!(list);
        }
        out.push(norm);
    }
    Ok(out)
}
