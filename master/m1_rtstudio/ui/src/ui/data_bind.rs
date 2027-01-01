mod formula;

use crate::ui::format::format_smart_num;
use serde_json::Value;
use std::borrow::Cow;

pub struct DataContext<'a> {
    pub code: &'a Value,
    pub link_full: &'a Value,
    pub link_fast: &'a Value,
    pub scope: &'a Value,
    pub ui: &'a Value,
    pub aliases: &'a Value,
}

impl<'a> DataContext<'a> {
    pub fn expand_path(&self, raw: &str) -> String {
        self.expanded_path(raw).into_owned()
    }

    fn expanded_path<'p>(&self, raw: &'p str) -> Cow<'p, str> {
        let mut s = Cow::Borrowed(raw.trim());
        if let Some(alias_map) = self.aliases.as_object() {
            let mut first: Option<(&str, &str)> = None;
            let mut multi: Option<Vec<(&str, &str)>> = None;
            for (k, v) in alias_map {
                if let Some(vs) = v.as_str()
                    && s.contains(k.as_str())
                {
                    if let Some(ref mut vec) = multi {
                        vec.push((k.as_str(), vs));
                    } else if let Some(prev) = first {
                        multi = Some(vec![prev, (k.as_str(), vs)]);
                    } else {
                        first = Some((k.as_str(), vs));
                    }
                }
            }
            if let Some(mut pairs) = multi {
                pairs.sort_by_key(|a| std::cmp::Reverse(a.0.len()));
                for (k, v) in pairs {
                    if s.contains(k) {
                        s = Cow::Owned(s.replace(k, v));
                    }
                }
            } else if let Some((k, v)) = first {
                s = Cow::Owned(s.replace(k, v));
            }
        }
        for _ in 0..4 {
            let Some(open) = s.find('{') else {
                break;
            };
            let Some(rel_close) = s[open + 1..].find('}') else {
                break;
            };
            let close = open + 1 + rel_close;
            let inner = &s[open + 1..close];
            if inner.starts_with('{') {
                break;
            }
            let val = self.resolve_raw(inner);
            let rep = value_to_plain_str(val);
            s.to_mut().replace_range(open..=close, &rep);
        }
        s
    }

    pub fn resolve(&self, path: &str) -> Value {
        self.resolve_ref(path).clone()
    }

    pub fn resolve_ref(&self, path: &str) -> &'a Value {
        self.resolve_raw(&self.expanded_path(path))
    }

    pub fn rows(&self, path: &str) -> &'a [Value] {
        self.resolve_ref(path).as_array().map_or(&[], Vec::as_slice)
    }

    fn resolve_raw(&self, expanded: &str) -> &'a Value {
        let p = expanded.trim();
        if let Some(rest) = p.strip_prefix("$code") {
            json_ptr_get(self.code, rest)
        } else if let Some(id) = p.strip_prefix("$sdo/") {
            if self.link_full["connected"] != true
                || !matches!(
                    self.link_full["sdoSource"].as_str(),
                    Some("firmware" | "coe")
                )
            {
                return &Value::Null;
            }
            self.link_full["sdoEntries"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|entry| {
                    entry["id"] == id && entry["preview"] == false && entry["hidden"] != true
                })
                .map(|entry| &entry["value"])
                .unwrap_or(&Value::Null)
        } else if let Some(rest) = p.strip_prefix("$link") {
            let fast_val = json_ptr_get(self.link_fast, rest);
            if !fast_val.is_null() {
                fast_val
            } else {
                json_ptr_get(self.link_full, rest)
            }
        } else if let Some(rest) = p.strip_prefix("$scope") {
            json_ptr_get(self.scope, rest)
        } else if let Some(rest) = p.strip_prefix("$ui") {
            json_ptr_get(self.ui, rest)
        } else if p.starts_with('/') {
            json_ptr_get(&self.code["configuration"], p)
        } else {
            &Value::Null
        }
    }

    pub fn interpolate(&self, template: &str) -> String {
        if !template.contains("{{") {
            return template.to_owned();
        }
        let mut out = String::with_capacity(template.len() + 16);
        let mut rest = template;
        while let Some(start) = rest.find("{{") {
            out.push_str(&rest[..start]);
            let after_open = &rest[start + 2..];
            let Some(end) = after_open.find("}}") else {
                out.push_str(&rest[start..]);
                return out;
            };
            let token = after_open[..end].trim();
            let (path_part, fmt_opt) = match token.split_once(':') {
                Some((p, f)) => (p.trim(), Some(f.trim())),
                None => (token, None),
            };
            let expanded = self.expanded_path(path_part);
            if fmt_opt.is_none()
                && self
                    .aliases
                    .get(path_part)
                    .and_then(Value::as_str)
                    .is_some_and(|v| v.starts_with('/'))
            {
                out.push_str(&expanded);
            } else {
                let val = self.resolve_raw(&expanded);
                out.push_str(&format_interpolated_value(val, fmt_opt));
            }
            rest = &after_open[end + 2..];
        }
        out.push_str(rest);
        out
    }

    pub fn eval_formula(&self, expr: &str) -> Option<f64> {
        formula::eval_template(expr, |path_part| {
            let val = self.resolve_ref(path_part);
            val.as_f64()
                .or_else(|| val.as_i64().map(|i| i as f64))
                .or_else(|| val.as_u64().map(|u| u as f64))
                .unwrap_or(0.0)
        })
    }

    pub fn eval_when(&self, cond: &Value) -> bool {
        if cond.is_null() {
            return true;
        }
        if let Some(b) = cond.as_bool() {
            return b;
        }
        if let Some(all_arr) = cond["all"].as_array() {
            return all_arr.iter().all(|c| self.eval_when(c));
        }
        if let Some(any_arr) = cond["any"].as_array() {
            return any_arr.iter().any(|c| self.eval_when(c));
        }
        let Some(path) = cond["path"].as_str() else {
            return true;
        };
        let actual = self.resolve_ref(path);

        if let Some(expected) = cond.get("eq")
            && !values_match(actual, expected)
        {
            return false;
        }
        if let Some(unexpected) = cond.get("ne")
            && values_match(actual, unexpected)
        {
            return false;
        }
        if let Some(gt) = cond["gt"].as_f64() {
            let av = actual.as_f64().unwrap_or(0.0);
            if av.is_nan() || av <= gt {
                return false;
            }
        }
        if let Some(lt) = cond["lt"].as_f64() {
            let av = actual.as_f64().unwrap_or(0.0);
            if av.is_nan() || av >= lt {
                return false;
            }
        }
        if let Some(needle) = cond.get("contains") {
            let has = match actual {
                Value::Array(arr) => arr.iter().any(|x| values_match(x, needle)),
                Value::String(s) => needle.as_str().is_some_and(|n| s.contains(n)),
                _ => false,
            };
            if !has {
                return false;
            }
        }
        if let Some(need_not_empty) = cond["notEmpty"].as_bool() {
            let is_non_empty = match actual {
                Value::Null => false,
                Value::String(s) => !s.trim().is_empty(),
                Value::Array(a) => !a.is_empty(),
                Value::Object(o) => !o.is_empty(),
                Value::Bool(b) => *b,
                Value::Number(_) => true,
            };
            if is_non_empty != need_not_empty {
                return false;
            }
        }
        true
    }

    pub fn materialize_params(
        &self,
        template: &Value,
        current_value: &Value,
        picked_path: Option<&str>,
    ) -> Value {
        match template {
            Value::String(s) => {
                if s == "$value" {
                    current_value.clone()
                } else if s == "$picked" {
                    picked_path
                        .map(|p| Value::String(p.to_owned()))
                        .unwrap_or(Value::Null)
                } else if !s.contains("{{")
                    && (s.starts_with("$ui/")
                        || s.starts_with("$link/")
                        || s.starts_with("$code/")
                        || s.starts_with("$scope/"))
                {
                    self.resolve(s)
                } else if s.starts_with('$') && !s.contains("{{") {
                    Value::String(self.expand_path(s))
                } else {
                    let interp = self.interpolate(s);
                    Value::String(self.expand_path(&interp))
                }
            }
            Value::Array(arr) => Value::Array(
                arr.iter()
                    .map(|v| self.materialize_params(v, current_value, picked_path))
                    .collect(),
            ),
            Value::Object(map) => {
                let mut out = serde_json::Map::with_capacity(map.len());
                for (k, v) in map {
                    out.insert(
                        k.clone(),
                        self.materialize_params(v, current_value, picked_path),
                    );
                }
                Value::Object(out)
            }
            other => other.clone(),
        }
    }
}

fn json_ptr_get<'a>(doc: &'a Value, ptr: &str) -> &'a Value {
    if ptr.is_empty() || ptr == "/" {
        return doc;
    }
    if ptr.starts_with('/') {
        doc.pointer(ptr)
    } else {
        doc.pointer(&format!("/{ptr}"))
    }
    .unwrap_or(&Value::Null)
}

pub fn value_to_plain_str(val: &Value) -> String {
    match val {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n
            .as_i64()
            .map(|i| i.to_string())
            .or_else(|| n.as_u64().map(|u| u.to_string()))
            .or_else(|| n.as_f64().map(format_smart_num))
            .unwrap_or_default(),
        _ => val.to_string(),
    }
}

fn format_interpolated_value(val: &Value, fmt_opt: Option<&str>) -> String {
    if val.is_null() {
        return "-".into();
    }
    if let Some(fmt) = fmt_opt
        && let Some(num) = val.as_f64()
    {
        return match fmt {
            "smart" => format_smart_num(num),
            ".0" => format!("{num:.0}"),
            ".1" => format!("{num:.1}"),
            ".2" => format!("{num:.2}"),
            ".3" => format!("{num:.3}"),
            ".4" => format!("{num:.4}"),
            "hex4" => format!("0x{:04X}", num as u32),
            _ => format_smart_num(num),
        };
    }
    match val {
        Value::String(s) if s.is_empty() => "-".into(),
        Value::String(s) => s.clone(),
        Value::Number(n) => n
            .as_f64()
            .map(format_smart_num)
            .unwrap_or_else(|| "-".into()),
        Value::Bool(b) => b.to_string(),
        _ => val.to_string(),
    }
}

fn values_match(a: &Value, b: &Value) -> bool {
    if a == b {
        return true;
    }
    match (a, b) {
        (Value::String(sa), Value::Number(nb)) => sa == &nb.to_string(),
        (Value::Number(na), Value::String(sb)) => &na.to_string() == sb,
        (Value::Number(na), Value::Number(nb)) => match (na.as_f64(), nb.as_f64()) {
            (Some(fa), Some(fb)) => (fa - fb).abs() < 1e-9,
            _ => false,
        },
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn table_paths_borrow_the_original_snapshot_and_prefer_non_null_fast_fields() {
        let code = json!({"configuration": {"x/y": [1, 2]}, "part": "x~1y"});
        let full = json!({"logs": [4], "workflows": [5]});
        let fast = json!({"logs": [6], "workflows": null});
        let dc = DataContext {
            code: &code,
            link_full: &full,
            link_fast: &fast,
            scope: &Value::Null,
            ui: &Value::Null,
            aliases: &json!({"$part": "/{$code/part}"}),
        };
        let from = |path, expected: &Value| {
            assert!(std::ptr::eq(&dc.rows(path)[0], &expected[0]));
            assert_eq!(dc.resolve(path), *expected);
        };
        from("$part", &code["configuration"]["x/y"]);
        from(" $link/logs ", &fast["logs"]);
        from("$link/workflows", &full["workflows"]);
        assert!(dc.rows("$link/unknown").is_empty());
        assert!(dc.rows("$code/part").is_empty());
        assert_eq!(dc.resolve_ref("$code/"), &code);
        assert!(matches!(dc.expanded_path(" $link/logs "), Cow::Borrowed(_)));
    }

    #[test]
    fn sdo_readback_requires_connected_firmware_and_a_live_value() {
        let mut link = json!({"connected":true,"sdoSource":"firmware","sdoEntries":[
            {"id":"sdo.E402","preview":false,"value":-0.13},
            {"id":"sdo.E403","preview":true,"value":0}
        ]});
        let read = |link: &Value, path| {
            let null = Value::Null;
            DataContext {
                code: &null,
                link_full: link,
                link_fast: &null,
                scope: &null,
                ui: &null,
                aliases: &null,
            }
            .resolve(path)
        };
        assert_eq!(read(&link, "$sdo/sdo.E402"), -0.13);
        assert!(read(&link, "$sdo/sdo.E403").is_null());
        assert!(read(&link, "$sdo/sdo.0000").is_null());
        link["sdoSource"] = json!("profile");
        assert!(read(&link, "$sdo/sdo.E402").is_null());
        link["sdoSource"] = json!("firmware");
        link["connected"] = json!(false);
        assert!(read(&link, "$sdo/sdo.E402").is_null());
    }

    #[test]
    fn resolves_aliases_templates_formulas_and_conditions() {
        let code = json!({
            "projectName": "DEMO",
            "activeActuatorIndex": 0,
            "configuration": {
                "catalog": {
                    "actuators": [
                        { "motor": { "polePairs": 14, "fluxWb": 0.006, "resistanceOhm": 0.1, "inductanceQH": 0.0001 } }
                    ]
                },
                "instances": {
                    "algo-control": { "parameters": { "controlLoops": ["velocity", "pd"] } }
                }
            }
        });
        let aliases = json!({
            "$act": "$code/configuration/catalog/actuators/{$code/activeActuatorIndex}",
            "$actPtr": "/catalog/actuators/{$code/activeActuatorIndex}"
        });
        let null = Value::Null;
        let ui = json!({ "tab": "power" });
        let dc = DataContext {
            code: &code,
            link_full: &null,
            link_fast: &null,
            scope: &null,
            ui: &ui,
            aliases: &aliases,
        };

        assert_eq!(dc.interpolate("{{$code/projectName}}"), "DEMO");
        assert_eq!(dc.interpolate("{{$actPtr}}"), "/catalog/actuators/0");
        assert_eq!(
            dc.interpolate("{{$actPtr}}/motor/ntcModel"),
            "/catalog/actuators/0/motor/ntcModel"
        );
        assert_eq!(
            dc.materialize_params(
                &json!({"op": "set_pointer", "pointer": "{{$actPtr}}/motor/ntcModel", "value": "$value"}),
                &json!("NCP15XV103J03RC"),
                None,
            ),
            json!({"op": "set_pointer", "pointer": "/catalog/actuators/0/motor/ntcModel", "value": "NCP15XV103J03RC"})
        );
        let kt = dc
            .eval_formula("1.5 * {{$act/motor/polePairs}} * {{$act/motor/fluxWb}}")
            .unwrap();
        assert!((kt - 0.126).abs() < 1e-6);

        assert!(dc.eval_when(&json!({"path": "$ui/tab", "eq": "power"})));
        assert!(dc.eval_when(&json!({
            "path": "$code/configuration/instances/algo-control/parameters/controlLoops",
            "contains": "pd"
        })));
        assert!(!dc.eval_when(&json!({
            "path": "$code/configuration/instances/algo-control/parameters/controlLoops",
            "contains": "torque"
        })));
    }
}
