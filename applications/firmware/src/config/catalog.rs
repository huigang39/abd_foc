use super::{
    configuration::{items, localized},
    platforms::{self, Platform},
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    sync::{OnceLock, RwLock},
};

mod bundled {
    include!(concat!(env!("OUT_DIR"), "/hardware.rs"));
}

static CATALOG: RwLock<Option<&'static Value>> = RwLock::new(None);

static CLI_DIRECTORY: OnceLock<PathBuf> = OnceLock::new();

pub(crate) fn set_cli_root(root: &Path) {
    let _ = CLI_DIRECTORY.set(root.join("catalog"));
}

pub(crate) fn directory() -> PathBuf {
    std::env::var_os("ABD_FOC_CATALOG_DIR")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(|| CLI_DIRECTORY.get().cloned())
        .unwrap_or_else(|| crate::paths::workspace_root().join("catalog"))
}

fn document(path: &str, embedded: &str) -> Value {
    fs::read(directory().join(path))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_else(|| serde_json::from_str(embedded).expect("bundled catalog document"))
}

fn entries<T: DeserializeOwned>(folder: &Path, embedded: &[&str]) -> Vec<T> {
    read_entries(folder, embedded, |message| eprintln!("{message}"))
}

fn read_entries<T: DeserializeOwned>(
    folder: &Path,
    embedded: &[&str],
    mut report: impl FnMut(String),
) -> Vec<T> {
    let Ok(entries) = fs::read_dir(folder) else {
        return embedded
            .iter()
            .map(|s| serde_json::from_str(s).expect("bundled catalog entry"))
            .collect();
    };
    let mut paths = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        })
        .collect::<Vec<_>>();
    paths.sort();
    paths
        .into_iter()
        .filter_map(|path| {
            let bytes = fs::read(&path).map_err(|e| e.to_string());
            match bytes.and_then(|b| serde_json::from_slice(&b).map_err(|e| e.to_string())) {
                Ok(value) => Some(value),
                Err(error) => {
                    report(format!("{}: {error}", path.display()));
                    None
                }
            }
        })
        .collect()
}

pub(super) fn base_platforms(errors: &mut Vec<String>) -> Vec<Platform> {
    read_entries(
        &directory().join("platforms"),
        bundled::PLATFORMS,
        |error| errors.push(error),
    )
}

fn presets(folder: &str, embedded: &[&str]) -> Vec<Value> {
    let mut seen = BTreeSet::new();
    entries::<Value>(&directory().join(folder), embedded)
        .into_iter()
        .filter(|value| {
            value["id"]
                .as_str()
                .or_else(|| value.pointer("/asset/id").and_then(Value::as_str))
                .is_some_and(|id| !id.is_empty() && seen.insert(id.to_owned()))
        })
        .collect()
}

pub(super) fn base_boards() -> Vec<Value> {
    presets("boards", bundled::BOARDS)
}

pub(crate) fn load_empty_template() -> Value {
    localized(document(
        "templates/empty-project.json",
        include_str!("../../../../catalog/templates/empty-project.json"),
    ))
}

fn load_schema_document() -> Value {
    let mut catalog = document(
        "project_options.json",
        include_str!("../../../../catalog/project_options.json"),
    );
    crate::deployment::calibration_faults::add_presets(&mut catalog);
    let providers = platforms::registry();
    let mcus = entries::<Value>(&directory().join("mcus"), bundled::MCUS)
        .into_iter()
        .chain(
            providers
                .platforms
                .iter()
                .flat_map(|p| p.mcus.iter().cloned()),
        );
    if !catalog["mcus"].is_array() {
        catalog["mcus"] = json!([]);
    }
    for mcu in mcus {
        let model = mcu["mcu"]
            .as_str()
            .unwrap_or(mcu["prefix"].as_str().unwrap_or_default());
        if !items(&catalog["modelOptions"]["mcu"])
            .iter()
            .any(|o| o["value"] == model)
        {
            catalog["modelOptions"]["mcu"]
                .as_array_mut()
                .unwrap()
                .push(json!({"value": model, "label": model}));
        }
        let definitions = catalog["mcus"].as_array_mut().unwrap();
        definitions.retain(|existing| existing["prefix"] != mcu["prefix"]);
        definitions.push(mcu);
    }
    let mut board_presets = base_boards();
    for board in providers.platforms.iter().flat_map(|p| p.boards.iter()) {
        if !board_presets
            .iter()
            .any(|existing| existing["id"] == board["id"])
        {
            board_presets.push(board.clone());
        }
    }
    catalog["boardPresets"] = json!(board_presets);
    catalog["actuatorPresets"] = json!(presets("actuators", bundled::ACTUATORS));
    let mut errors = Vec::new();
    let docs: Vec<Value> = read_entries(&directory().join("extensions"), &[], |e| errors.push(e));
    if let Err(e) = actuator_model::extensions::validate(&docs, items(&catalog["devices"])) {
        errors.push(e);
    }
    if errors.is_empty() {
        if let Some(devices) = catalog["devices"].as_array_mut() {
            devices.extend(docs.iter().filter_map(|d| d.get("device")).cloned());
        }
        catalog["extensions"] = Value::Array(docs);
    } else {
        catalog["extensionError"] = errors.join("\n").into();
    }
    catalog
}

pub fn extensions() -> &'static [Value] {
    items(&catalog()["extensions"])
}

pub fn external_device(category: &str, model: &str) -> Option<&'static Value> {
    extensions()
        .iter()
        .filter_map(|d| d.get("device"))
        .find(|d| {
            d["category"] == category
                && (d["model"] == model
                    || d["id"] == model
                    || items(&d["aliases"]).iter().any(|a| a == model))
        })
}

pub fn catalog() -> &'static Value {
    if let Some(cached) = *CATALOG.read().unwrap() {
        return cached;
    }
    let mut guard = CATALOG.write().unwrap();
    *guard.get_or_insert_with(|| Box::leak(Box::new(load_schema_document())))
}

pub fn schema() -> &'static Value {
    catalog()
}

pub fn reload_workspace_schemas() {
    crate::platforms::reload();
    let next: &'static Value = Box::leak(Box::new(load_schema_document()));
    *CATALOG.write().unwrap() = Some(next);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_platform_records_the_file_and_field() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("broken.json"),
            r#"{"unsupportedField":true}"#,
        )
        .unwrap();
        let mut errors = Vec::new();
        let items = read_entries::<Platform>(dir.path(), &[], |error| errors.push(error));
        assert!(items.is_empty());
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("broken.json") && errors[0].contains("unsupportedField"));
    }

    #[test]
    fn hardware_folders_are_authoritative_and_ordered() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("boards");
        let fallback = &[r#"{"id":"embedded"}"#];
        assert_eq!(entries::<Value>(&folder, fallback)[0]["id"], "embedded");
        fs::create_dir(&folder).unwrap();
        assert!(entries::<Value>(&folder, fallback).is_empty());
        fs::write(folder.join("b.json"), r#"{"id":"b"}"#).unwrap();
        fs::write(folder.join("a.json"), r#"{"id":"a"}"#).unwrap();
        fs::write(folder.join("notes.txt"), "{}").unwrap();
        assert_eq!(
            entries::<Value>(&folder, fallback),
            vec![json!({"id":"a"}), json!({"id":"b"})]
        );
    }
}
