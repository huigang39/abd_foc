use super::*;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Column {
    pub id: String,
    pub label: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::daemon) struct Descriptor {
    pub(super) name: String,
    pub(super) title: String,
    pub(super) columns: Vec<Column>,
    pub(super) scatter: bool,
}

fn archive<'a>(wf: &'a Value, variant: Option<&str>) -> Option<&'a Value> {
    variant
        .and_then(|id| wf["variants"].as_array()?.iter().find(|v| v["id"] == id))
        .and_then(|variant| variant.get("archive"))
        .or_else(|| wf.get("archive"))
}

fn label(profile: &DeviceProfile, id: &str) -> String {
    let pdo = &profile.pdo;
    let Some(entry) = pdo
        .txpdo
        .iter()
        .chain(&pdo.rxpdo)
        .chain(&pdo.host_commands)
        .find(|entry| entry.key() == id)
    else {
        return id.to_owned();
    };
    let name = entry.display_name();
    match entry.unit.as_deref().filter(|s| !s.trim().is_empty()) {
        Some(unit) => format!("{name} ({unit})"),
        None => name.to_owned(),
    }
}

impl Descriptor {
    pub(super) fn resolve(
        profile: &DeviceProfile,
        wf: &Value,
        variant: Option<&str>,
    ) -> Option<Self> {
        let id = wf["id"].as_str()?;
        let spec = archive(wf, variant)?;
        let mut columns = Vec::new();
        for raw in spec["channels"]
            .as_array()?
            .iter()
            .filter_map(Value::as_str)
        {
            let key = raw.strip_prefix("txpdo.").unwrap_or(raw);
            if !key.is_empty() && !columns.iter().any(|c: &Column| c.id == key) {
                columns.push(Column {
                    id: key.to_owned(),
                    label: label(profile, key),
                });
            }
        }
        (!columns.is_empty()).then(|| Self {
            name: spec["name"].as_str().unwrap_or(id).to_owned(),
            title: spec["title"]
                .as_str()
                .or_else(|| wf["title"].as_str())
                .unwrap_or(id)
                .to_owned(),
            scatter: spec["scatter"] == true && columns.len() >= 2,
            columns,
        })
    }

    pub(super) fn folder_name(&self) -> String {
        let name: String = self
            .name
            .chars()
            .take(80)
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        if name.trim_matches('_').is_empty() {
            "curve".to_owned()
        } else {
            name
        }
    }
}
