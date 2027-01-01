use super::{
    configuration::{items, localized},
    platforms::{self, Platform},
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock, RwLock,
        atomic::{AtomicBool, Ordering},
    },
};

mod bundled {
    include!(concat!(env!("OUT_DIR"), "/hardware.rs"));
}

struct CatalogCache {
    doc: Arc<Value>,
    modules: HashMap<String, Arc<Value>>,
    fields: HashMap<(String, String), Arc<Value>>,
    mcus: Vec<(String, Arc<Value>)>,
    children: HashMap<(String, String), Arc<Value>>,
    extensions: Arc<[Value]>,
    serialized_bytes: OnceLock<Arc<[u8]>>,
    null: Arc<Value>,
}

static CATALOG: RwLock<Option<Arc<CatalogCache>>> = RwLock::new(None);
static EMPTY_TEMPLATE: RwLock<Option<(PathBuf, &'static str, Arc<Value>)>> = RwLock::new(None);

static CLI_DIRECTORY: OnceLock<PathBuf> = OnceLock::new();
static EXPLICIT_CLI_ROOT: AtomicBool = AtomicBool::new(false);
static DISK_RELOAD: AtomicBool = AtomicBool::new(false);

fn prefer_embedded() -> bool {
    !DISK_RELOAD.load(Ordering::Acquire)
        && !EXPLICIT_CLI_ROOT.load(Ordering::Acquire)
        && std::env::var_os("RTCODE_CATALOG_DIR")
            .filter(|p| !p.is_empty())
            .is_none()
        && std::env::var_os("RTCODE_PLATFORMS_DIR")
            .filter(|p| !p.is_empty())
            .is_none()
}

pub(crate) fn set_cli_root(root: &Path) {
    let candidate = root.join("master/m2_rtcode/catalog");
    let dir = if candidate.is_dir() {
        candidate
    } else {
        root.join("catalog")
    };
    EXPLICIT_CLI_ROOT.store(true, Ordering::Release);
    let _ = CLI_DIRECTORY.set(dir);
}

pub(crate) fn directory() -> PathBuf {
    std::env::var_os("RTCODE_CATALOG_DIR")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(|| CLI_DIRECTORY.get().cloned())
        .unwrap_or_else(|| {
            let root = crate::paths::workspace_root();
            let m2 = root.join("master/m2_rtcode/catalog");
            if m2.is_dir() {
                m2
            } else {
                root.join("catalog")
            }
        })
}

pub(crate) fn shared_directory() -> PathBuf {
    if let Some(dir) = std::env::var_os("RTCODE_CATALOG_DIR")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        && dir.join("platforms").is_dir()
    {
        return dir;
    }
    let root = crate::paths::workspace_root();
    let shared = root.join("master/shared/catalog");
    if shared.is_dir() {
        return shared;
    }
    directory()
}

fn document(path: &str, embedded: &str) -> Value {
    if prefer_embedded() {
        return serde_json::from_str(embedded).expect("bundled catalog document");
    }
    fs::read(directory().join(path))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_else(|| serde_json::from_str(embedded).expect("bundled catalog document"))
}

fn entries<T: DeserializeOwned>(folder: &Path, embedded: &[&str]) -> Vec<T> {
    if prefer_embedded() && !embedded.is_empty() && folder.starts_with(directory()) {
        return embedded
            .iter()
            .map(|s| serde_json::from_str(s).expect("bundled catalog entry"))
            .collect();
    }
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
    if prefer_embedded() {
        return bundled::PLATFORMS
            .iter()
            .map(|s| serde_json::from_str(s).expect("bundled catalog entry"))
            .collect();
    }
    read_entries(
        &shared_directory().join("platforms"),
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

pub(crate) fn load_empty_template_arc() -> Arc<Value> {
    let dir = directory();
    let locale = crate::i18n::locale();
    if let Some((cached_dir, cached_locale, cached)) = EMPTY_TEMPLATE
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        && *cached_dir == dir
        && *cached_locale == locale
    {
        return Arc::clone(cached);
    }
    let fresh = Arc::new(localized(document(
        "templates/empty-project.json",
        include_str!("../../catalog/templates/empty-project.json"),
    )));
    *EMPTY_TEMPLATE.write().unwrap_or_else(|e| e.into_inner()) =
        Some((dir, locale, Arc::clone(&fresh)));
    fresh
}

pub(crate) fn load_empty_template() -> Value {
    (*load_empty_template_arc()).clone()
}

fn load_schema_document() -> Value {
    let mut catalog = document(
        "project_options.json",
        include_str!("../../catalog/project_options.json"),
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
    if !catalog["modelOptions"]["mcu"].is_array() {
        if !catalog["modelOptions"].is_object() {
            catalog["modelOptions"] = json!({});
        }
        catalog["modelOptions"]["mcu"] = json!([]);
    }
    for mcu in mcus {
        let model = mcu["mcu"]
            .as_str()
            .unwrap_or(mcu["prefix"].as_str().unwrap_or_default());
        if !items(&catalog["modelOptions"]["mcu"])
            .iter()
            .any(|o| o["value"] == model)
            && let Some(list) = catalog["modelOptions"]["mcu"].as_array_mut()
        {
            list.push(json!({"value": model, "label": model}));
        }
        if let Some(definitions) = catalog["mcus"].as_array_mut() {
            definitions.retain(|existing| existing["prefix"] != mcu["prefix"]);
            definitions.push(mcu);
        }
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
    let ext_dir = directory().join("extensions");
    let docs: Vec<Value> = if ext_dir.is_dir() {
        read_entries(&ext_dir, &[], |e| errors.push(e))
    } else {
        Vec::new()
    };
    if let Err(e) = rt_shared::model::extensions::validate(&docs, items(&catalog["devices"])) {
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

impl CatalogCache {
    fn build() -> Arc<Self> {
        let doc = load_schema_document();
        let mut modules = HashMap::new();
        let mut fields = HashMap::new();
        for m in items(&doc["modules"]) {
            if let Some(id) = m["id"].as_str() {
                modules.insert(id.to_owned(), Arc::new(m.clone()));
                for f in items(&m["params"]) {
                    if let Some(key) = f["key"].as_str() {
                        fields.insert((id.to_owned(), key.to_owned()), Arc::new(f.clone()));
                    }
                }
            }
        }
        let mcus = items(&doc["mcus"])
            .iter()
            .filter_map(|m| {
                let prefix = m["prefix"].as_str()?.to_owned();
                Some((prefix, Arc::new(m.clone())))
            })
            .collect();
        let mut children = HashMap::new();
        if let Some(map) = doc["children"].as_object() {
            for (mod_id, list) in map {
                for child in items(list) {
                    if let Some(cid) = child["id"].as_str() {
                        children.insert((mod_id.clone(), cid.to_owned()), Arc::new(child.clone()));
                    }
                }
            }
        }
        let extensions: Arc<[Value]> = items(&doc["extensions"]).to_vec().into();
        Arc::new(Self {
            doc: Arc::new(doc),
            modules,
            fields,
            mcus,
            children,
            extensions,
            serialized_bytes: OnceLock::new(),
            null: Arc::new(Value::Null),
        })
    }
}

fn cache() -> Arc<CatalogCache> {
    if let Some(cached) = CATALOG
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .cloned()
    {
        return cached;
    }
    let mut guard = CATALOG.write().unwrap_or_else(|e| e.into_inner());
    Arc::clone(guard.get_or_insert_with(CatalogCache::build))
}

pub fn extensions() -> Arc<[Value]> {
    Arc::clone(&cache().extensions)
}

pub fn external_device(category: &str, model: &str) -> Option<Arc<Value>> {
    cache()
        .extensions
        .iter()
        .filter_map(|d| d.get("device"))
        .find(|d| {
            d["category"] == category
                && (d["model"] == model
                    || d["id"] == model
                    || items(&d["aliases"]).iter().any(|a| a == model))
        })
        .map(|d| Arc::new(d.clone()))
}

pub fn catalog() -> Arc<Value> {
    Arc::clone(&cache().doc)
}

pub(crate) fn catalog_bytes() -> Arc<[u8]> {
    let c = cache();
    Arc::clone(c.serialized_bytes.get_or_init(|| {
        serde_json::to_vec(&*c.doc)
            .unwrap_or_default()
            .into_boxed_slice()
            .into()
    }))
}

pub(crate) fn module_by_id(id: &str) -> Arc<Value> {
    let c = cache();
    c.modules
        .get(id)
        .cloned()
        .unwrap_or_else(|| Arc::clone(&c.null))
}

pub(crate) fn field_by_key(module_id: &str, key: &str) -> Arc<Value> {
    let c = cache();
    c.fields
        .get(&(module_id.to_owned(), key.to_owned()))
        .cloned()
        .unwrap_or_else(|| Arc::clone(&c.null))
}

pub(crate) fn mcu_by_prefix(mcu: &str) -> Arc<Value> {
    let c = cache();
    let upper = mcu.to_uppercase();
    c.mcus
        .iter()
        .find(|(prefix, _)| upper.starts_with(prefix.as_str()))
        .map(|(_, val)| Arc::clone(val))
        .unwrap_or_else(|| Arc::clone(&c.null))
}

pub(crate) fn child_by_id(module_id: &str, kind: &str) -> Arc<Value> {
    let c = cache();
    c.children
        .get(&(module_id.to_owned(), kind.to_owned()))
        .cloned()
        .unwrap_or_else(|| Arc::clone(&c.null))
}

pub fn schema() -> Arc<Value> {
    catalog()
}

pub fn reload_workspace_schemas() {
    DISK_RELOAD.store(true, Ordering::Release);
    crate::platforms::reload();
    *EMPTY_TEMPLATE.write().unwrap_or_else(|e| e.into_inner()) = None;
    let next = CatalogCache::build();
    *CATALOG.write().unwrap_or_else(|e| e.into_inner()) = Some(next);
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
