use super::ControlLink;
use rt_shared::gui::ControlField;
use serde_json::{Map, Value};
use std::{path::Path, process::Command};

fn scalar(value: &Value) -> String {
    match value {
        Value::String(s) => s.trim().into(),
        Value::Bool(b) => u8::from(*b).to_string(),
        _ => value.to_string(),
    }
}

fn read_value(item: &Value) -> Option<Value> {
    let value = &item["value"];
    if value.is_number() || value.is_boolean() {
        return Some(value.clone());
    }
    item.get("rawNumber")
        .filter(|v| v.is_number())
        .or_else(|| item.get("value").filter(|v| !v.is_null()))
        .cloned()
}

fn widget(entry: &Value) -> Option<Value> {
    if entry["writable"] == false || entry["readOnly"] == true {
        return None;
    }
    let key = entry["id"].as_str()?;
    let field = ControlField {
        key,
        label: entry["name"].as_str().unwrap_or(key),
        data_type: entry["type"].as_str().unwrap_or("f32"),
        min: entry["min"].as_f64(),
        max: entry["max"].as_f64(),
        group: entry["group"].as_str(),
        unit: entry["unit"].as_str(),
    };
    let mut widget = field.widget(std::iter::empty());
    widget["value"] = read_value(entry)?;
    Some(widget)
}

fn matches_key(entry: &Value, target: &str) -> bool {
    ["id", "name"]
        .into_iter()
        .filter_map(|field| entry[field].as_str())
        .any(|s| s.eq_ignore_ascii_case(target))
}

fn map_results(keys: &[(&str, &str)], entries: &[Value]) -> Map<String, Value> {
    keys.iter()
        .enumerate()
        .filter_map(|(idx, &(key, target))| {
            let item = entries
                .iter()
                .find(|e| matches_key(e, target) || matches_key(e, key))
                .or_else(|| {
                    let positional = entries.get(idx)?;
                    (entries.len() == keys.len()
                        && !keys
                            .iter()
                            .any(|(k, t)| matches_key(positional, k) || matches_key(positional, t)))
                    .then_some(positional)
                })?;
            Some((key.to_owned(), read_value(item)?))
        })
        .collect()
}

impl ControlLink {
    pub(super) fn has_profile(&self) -> bool {
        self.profile.is_some()
            || std::env::var_os("RTLINK_PROFILE").is_some()
            || Path::new("rtlink.profile.json").is_file()
    }

    fn has_target(&self) -> bool {
        if self.device.is_some() || self.interface.is_some() || self.has_profile() {
            return true;
        }
        let dir = std::env::temp_dir().join("rtlink").join("sessions");
        std::fs::read_dir(dir).is_ok_and(|list| {
            list.flatten().any(|entry| {
                let path = entry.path();
                path.extension().is_some_and(|ext| ext == "json")
                    && entry.file_name() != "gui-bridge.json"
            })
        })
    }

    fn execute(&self, args: &[&str]) -> Result<Value, String> {
        let mut command = Command::new("rtlink");
        command.args(args);
        for (flag, value) in [
            ("--transport", self.transport.as_deref()),
            ("--profile", self.profile.as_deref()),
            (
                "--elf",
                self.elf
                    .as_deref()
                    .filter(|_| args.first() != Some(&"mem-write")),
            ),
            ("--device", self.device.as_deref()),
            ("--probe", self.probe.as_deref()),
            ("--interface", self.interface.as_deref()),
        ] {
            if let Some(value) = value {
                command.args([flag, value]);
            }
        }
        if let Some(speed) = self.speed_khz {
            command.arg("--speed-khz").arg(speed.to_string());
        }
        if let Some(slave) = self.slave {
            command.arg("--slave").arg(slave.to_string());
        }
        let output = command
            .args(["--json", "--quiet"])
            .output()
            .map_err(|e| format!("无法启动 rtlink: {e}"))?;
        let result = serde_json::from_slice::<Value>(&output.stdout);
        if !output.status.success() || result.as_ref().is_ok_and(|doc| doc["ok"] == false) {
            if let Ok(doc) = &result
                && let Some(message) = doc["error"].as_str()
            {
                return Err(message.into());
            }
            let diagnostic = if output.stderr.is_empty() {
                &output.stdout
            } else {
                &output.stderr
            };
            return Err(format!(
                "rtlink {}: {}",
                output.status,
                String::from_utf8_lossy(diagnostic).trim()
            ));
        }
        result.map_err(|e| format!("无效的 rtlink 响应: {e}"))
    }

    pub fn fetch_controls(&self) -> Result<Vec<Value>, String> {
        if !self.has_profile() {
            return Ok(Vec::new());
        }
        let doc = self.execute(&["sdo", "list"])?;
        let entries = doc["sdo"].as_array().ok_or("未读取到 Profile 参数")?;
        Ok(entries.iter().filter_map(widget).collect())
    }

    pub fn read_items(&self, keys: &[String]) -> Result<Map<String, Value>, String> {
        let mut pairs = Vec::new();
        for key in keys.iter().map(|s| s.trim()) {
            let target = key.strip_prefix("mem:").unwrap_or(key).trim();
            if !target.is_empty() && !key.starts_with("udp:") && !pairs.contains(&(key, target)) {
                pairs.push((key, target));
            }
        }
        if pairs.is_empty() || !self.has_target() {
            return Ok(Map::new());
        }
        let mut args = vec!["sdo", "read"];
        for (_, target) in &pairs {
            args.extend(["--id", *target]);
        }
        match self.execute(&args) {
            Ok(doc) => Ok(map_results(
                &pairs,
                doc["sdo"].as_array().ok_or("缺少读取结果")?,
            )),
            Err(error) if pairs.len() == 1 => Err(error),
            Err(_) => {
                let mut result = Map::new();
                for (key, target) in pairs {
                    if let Ok(doc) = self.execute(&["sdo", "read", "--id", target])
                        && let Some(value) = read_value(&doc["sdo"][0])
                    {
                        result.insert(key.to_owned(), value);
                    }
                }
                Ok(result)
            }
        }
    }

    pub(super) fn write_memory(&self, spec: &str, value: &Value) -> Result<(), String> {
        let (addr, ty) = spec.split_once(':').unwrap_or((spec, "f32"));
        self.execute(&[
            "mem-write",
            "--address",
            addr,
            "--type",
            ty,
            "--value",
            &scalar(value),
        ])?;
        Ok(())
    }

    pub(super) fn write_parameter(&self, key: &str, value: &Value) -> Result<(), String> {
        self.execute(&["sdo", "write", "--set", &format!("{key}={}", scalar(value))])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn replies_with_missing_or_reordered_keys_do_not_shift_controls() {
        let keys = [("x", "x"), ("y", "y")];
        let reply = [
            json!({"id":"y","value":"3 V","rawNumber":3.}),
            json!({"id":"x","value":2.}),
        ];
        assert_eq!(map_results(&keys, &reply)["x"], 2.);
        assert_eq!(map_results(&keys, &reply)["y"], 3.);
        assert!(!map_results(&keys, &reply[..1]).contains_key("x"));
        assert!(widget(&json!({"id":"x","writable":false,"value":1.})).is_none());
    }
}
