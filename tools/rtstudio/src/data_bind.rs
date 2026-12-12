use crate::format::format_smart_num;
use serde_json::{Value, json};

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
        let mut s = raw.trim().to_owned();
        if let Some(alias_map) = self.aliases.as_object() {
            // Sort longer alias keys first so `$actPtr` expands before `$act`
            let mut pairs: Vec<(&str, &str)> = alias_map
                .iter()
                .filter_map(|(k, v)| v.as_str().map(|vs| (k.as_str(), vs)))
                .collect();
            pairs.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
            for (k, v) in pairs {
                if s.contains(k) {
                    s = s.replace(k, v);
                }
            }
        }
        // Resolve inline `{path}` index placeholders (e.g. `{$code/activeActuatorIndex}`)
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
            let rep = value_to_plain_str(&val);
            s.replace_range(open..=close, &rep);
        }
        s
    }

    pub fn resolve(&self, path: &str) -> Value {
        let expanded = self.expand_path(path);
        self.resolve_raw(&expanded)
    }

    fn resolve_raw(&self, expanded: &str) -> Value {
        let p = expanded.trim();
        if let Some(rest) = p.strip_prefix("$code") {
            json_ptr_get(self.code, rest)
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
            Value::Null
        }
    }

    /// Interpolates `{{path}}` and `{{path:fmt}}` (`:smart`, `:.0`, `:.1`, `:.2`, `:.3`, `:.4`, `:hex4`).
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
            let val = self.resolve(path_part);
            out.push_str(&format_interpolated_value(&val, fmt_opt));
            rest = &after_open[end + 2..];
        }
        out.push_str(rest);
        out
    }

    /// Evaluates arithmetic formulas with `{{path}}` numeric variables, `+`, `-`, `*`, `/`,
    /// parentheses, `min(a, b)`, `max(a, b)`, and `abs(x)`.
    pub fn eval_formula(&self, expr: &str) -> Option<f64> {
        let mut substituted = String::with_capacity(expr.len() + 16);
        let mut rest = expr;
        while let Some(start) = rest.find("{{") {
            substituted.push_str(&rest[..start]);
            let after_open = &rest[start + 2..];
            let end = after_open.find("}}")?;
            let path_part = after_open[..end].trim();
            let val = self.resolve(path_part);
            let num = val
                .as_f64()
                .or_else(|| val.as_i64().map(|i| i as f64))
                .or_else(|| val.as_u64().map(|u| u as f64))
                .unwrap_or(0.0);
            substituted.push_str(&format!("({num})"));
            rest = &after_open[end + 2..];
        }
        substituted.push_str(rest);
        FormulaParser::new(&substituted)
            .parse_expr()
            .filter(|v| v.is_finite())
    }

    /// Evaluates declarative `when` visibility conditions in `.rtstudio.json`.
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
        let actual = self.resolve(path);

        if let Some(expected) = cond.get("eq")
            && !values_match(&actual, expected)
        {
            return false;
        }
        if let Some(unexpected) = cond.get("ne")
            && values_match(&actual, unexcepted_ref(unexpected))
        {
            return false;
        }
        if let Some(gt) = cond["gt"].as_f64() {
            let av = actual.as_f64().unwrap_or(0.0);
            if !(av > gt) {
                return false;
            }
        }
        if let Some(lt) = cond["lt"].as_f64() {
            let av = actual.as_f64().unwrap_or(0.0);
            if !(av < lt) {
                return false;
            }
        }
        if let Some(needle) = cond.get("contains") {
            let has = match &actual {
                Value::Array(arr) => arr.iter().any(|x| values_match(x, needle)),
                Value::String(s) => needle.as_str().is_some_and(|n| s.contains(n)),
                _ => false,
            };
            if !has {
                return false;
            }
        }
        if let Some(need_not_empty) = cond["notEmpty"].as_bool() {
            let is_non_empty = match &actual {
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

    /// Recursively substitutes `"$value"`, `"$picked"`, and `"{{...}}"` inside action JSON payloads.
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

fn unexcepted_ref(v: &Value) -> &Value {
    v
}

fn json_ptr_get(doc: &Value, ptr: &str) -> Value {
    if ptr.is_empty() || ptr == "/" {
        return doc.clone();
    }
    let normalized = if ptr.starts_with('/') {
        ptr.to_owned()
    } else {
        format!("/{ptr}")
    };
    doc.pointer(&normalized).cloned().unwrap_or(Value::Null)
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
    if let Some(fmt) = fmt_opt {
        if let Some(num) = val.as_f64() {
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
    }
    match val {
        Value::String(s) if s.is_empty() => "-".into(),
        Value::String(s) => s.clone(),
        Value::Number(n) => n.as_f64().map(format_smart_num).unwrap_or_else(|| "-".into()),
        Value::Bool(b) => b.to_string(),
        _ => json!(val).to_string(),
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

struct FormulaParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> FormulaParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn parse_expr(&mut self) -> Option<f64> {
        let mut v = self.parse_term()?;
        loop {
            self.skip_ws();
            if self.pos >= self.bytes.len() {
                break;
            }
            match self.bytes[self.pos] {
                b'+' => {
                    self.pos += 1;
                    v += self.parse_term()?;
                }
                b'-' => {
                    self.pos += 1;
                    v -= self.parse_term()?;
                }
                _ => break,
            }
        }
        Some(v)
    }

    fn parse_term(&mut self) -> Option<f64> {
        let mut v = self.parse_factor()?;
        loop {
            self.skip_ws();
            if self.pos >= self.bytes.len() {
                break;
            }
            match self.bytes[self.pos] {
                b'*' => {
                    self.pos += 1;
                    v *= self.parse_factor()?;
                }
                b'/' => {
                    self.pos += 1;
                    let denom = self.parse_factor()?;
                    if denom.abs() < 1e-18 {
                        return Some(0.0);
                    }
                    v /= denom;
                }
                _ => break,
            }
        }
        Some(v)
    }

    fn parse_factor(&mut self) -> Option<f64> {
        self.skip_ws();
        if self.pos >= self.bytes.len() {
            return None;
        }
        match self.bytes[self.pos] {
            b'+' => {
                self.pos += 1;
                self.parse_factor()
            }
            b'-' => {
                self.pos += 1;
                self.parse_factor().map(|v| -v)
            }
            b'(' => {
                self.pos += 1;
                let v = self.parse_expr()?;
                self.skip_ws();
                if self.pos < self.bytes.len() && self.bytes[self.pos] == b')' {
                    self.pos += 1;
                }
                Some(v)
            }
            c if c.is_ascii_alphabetic() => {
                let start = self.pos;
                while self.pos < self.bytes.len()
                    && (self.bytes[self.pos].is_ascii_alphanumeric()
                        || self.bytes[self.pos] == b'_')
                {
                    self.pos += 1;
                }
                let ident = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
                if ident.eq_ignore_ascii_case("pi") {
                    return Some(std::f64::consts::PI);
                }
                self.skip_ws();
                if self.pos < self.bytes.len() && self.bytes[self.pos] == b'(' {
                    self.pos += 1;
                    let a = self.parse_expr()?;
                    self.skip_ws();
                    let b = if self.pos < self.bytes.len() && self.bytes[self.pos] == b',' {
                        self.pos += 1;
                        Some(self.parse_expr()?)
                    } else {
                        None
                    };
                    self.skip_ws();
                    if self.pos < self.bytes.len() && self.bytes[self.pos] == b')' {
                        self.pos += 1;
                    }
                    match ident {
                        "min" => Some(a.min(b.unwrap_or(a))),
                        "max" => Some(a.max(b.unwrap_or(a))),
                        "abs" => Some(a.abs()),
                        _ => None,
                    }
                } else {
                    None
                }
            }
            _ => {
                let start = self.pos;
                while self.pos < self.bytes.len()
                    && (self.bytes[self.pos].is_ascii_digit()
                        || matches!(self.bytes[self.pos], b'.' | b'e' | b'E' | b'+' | b'-'))
                {
                    if matches!(self.bytes[self.pos], b'+' | b'-')
                        && self.pos > start
                        && !matches!(self.bytes[self.pos - 1], b'e' | b'E')
                    {
                        break;
                    }
                    self.pos += 1;
                }
                let s = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
                s.parse::<f64>().ok()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
                    "app-control": { "parameters": { "controlLoops": ["speed", "pd"] } }
                }
            }
        });
        let aliases = json!({
            "$act": "$code/configuration/catalog/actuators/{$code/activeActuatorIndex}"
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
        let kt = dc
            .eval_formula("1.5 * {{$act/motor/polePairs}} * {{$act/motor/fluxWb}}")
            .unwrap();
        assert!((kt - 0.126).abs() < 1e-6);

        assert!(dc.eval_when(&json!({"path": "$ui/tab", "eq": "power"})));
        assert!(dc.eval_when(&json!({
            "path": "$code/configuration/instances/app-control/parameters/controlLoops",
            "contains": "pd"
        })));
        assert!(!dc.eval_when(&json!({
            "path": "$code/configuration/instances/app-control/parameters/controlLoops",
            "contains": "torque"
        })));
    }
}
