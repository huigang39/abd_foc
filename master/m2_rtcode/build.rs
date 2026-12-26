use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Catalog {
    name: String,
    messages: BTreeMap<String, String>,
}

fn catalog(path: &Path) -> Catalog {
    let value: Catalog = serde_json::from_slice(&fs::read(path).unwrap())
        .unwrap_or_else(|error| panic!("Invalid locale {}: {error}", path.display()));
    assert!(
        !value.name.trim().is_empty(),
        "Missing locale name: {}",
        path.display()
    );
    value
}

fn placeholders(text: &str) -> BTreeSet<&str> {
    text.split('{')
        .skip(1)
        .map(|part| part.split_once('}').expect("Unclosed locale placeholder").0)
        .collect()
}

fn check_keys(path: &Path, messages: &BTreeMap<String, String>) {
    if path.is_dir() {
        println!("cargo:rerun-if-changed={}", path.display());
        for entry in fs::read_dir(path).unwrap() {
            check_keys(&entry.unwrap().path(), messages);
        }
    } else if path.extension().is_some_and(|ext| ext == "rs") {
        println!("cargo:rerun-if-changed={}", path.display());
        let source = fs::read_to_string(path).unwrap();
        for (offset, _) in source.match_indices("tr!(") {
            if source[..offset]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_')
            {
                continue;
            }
            let call = &source[offset + 4..];
            if let Some(literal) = call.trim_start().strip_prefix('"') {
                let key = literal.split('"').next().unwrap();
                assert!(
                    messages.contains_key(key),
                    "Missing locale key {key} in {}",
                    path.display()
                );
            }
        }
    }
}

fn check_data_keys(value: &serde_json::Value, messages: &BTreeMap<String, String>) {
    match value {
        serde_json::Value::String(value) => {
            if let Some(key) = value.strip_prefix("$i18n:") {
                assert!(
                    messages.contains_key(key),
                    "Missing configuration locale key {key}"
                );
            }
        }
        serde_json::Value::Array(values) => {
            for value in values {
                check_data_keys(value, messages);
            }
        }
        serde_json::Value::Object(values) => {
            for value in values.values() {
                check_data_keys(value, messages);
            }
        }
        _ => {}
    }
}

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let root = manifest_dir.join("../..");
    let m2_catalog = manifest_dir.join("catalog");
    let shared_catalog = root.join("master/shared/catalog");
    let locales = root.join("master/shared/locales");
    let default = catalog(&locales.join("zh-CN.json"));
    let mut bundled = String::new();
    for (base, directory, constant) in [
        (&shared_catalog, "platforms", "PLATFORMS"),
        (&m2_catalog, "mcus", "MCUS"),
        (&m2_catalog, "boards", "BOARDS"),
        (&m2_catalog, "actuators", "ACTUATORS"),
    ] {
        let directory = base.join(directory);
        println!("cargo:rerun-if-changed={}", directory.display());
        let mut paths: Vec<_> = fs::read_dir(&directory)
            .unwrap()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
            .collect();
        paths.sort();
        bundled.push_str(&format!("pub const {constant}: &[&str] = &[\n"));
        for path in paths {
            println!("cargo:rerun-if-changed={}", path.display());
            let content = fs::read_to_string(&path).unwrap();
            let parsed = serde_json::from_str::<serde_json::Value>(&content)
                .expect("hardware definition JSON");
            check_data_keys(&parsed, &default.messages);
            bundled.push_str(&format!("{content:?},\n"));
        }
        bundled.push_str("];\n");
    }
    fs::write(
        PathBuf::from(env::var("OUT_DIR").unwrap()).join("hardware.rs"),
        bundled,
    )
    .unwrap();
    for path in [
        m2_catalog.join("project_options.json"),
        m2_catalog.join("templates/empty-project.json"),
    ] {
        println!("cargo:rerun-if-changed={}", path.display());
        let bytes =
            fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
        let value = serde_json::from_slice(&bytes).unwrap();
        check_data_keys(&value, &default.messages);
    }

    check_keys(&manifest_dir.join("src"), &default.messages);

    println!("cargo:rerun-if-changed={}", locales.display());
    let mut files: Vec<_> = fs::read_dir(&locales)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    files.sort();
    let mut output = String::from("pub const BUNDLED_LOCALES: &[(&str, &str)] = &[\n");
    for path in files {
        println!("cargo:rerun-if-changed={}", path.display());
        let translated = catalog(&path);
        for (key, value) in &translated.messages {
            let reference = default
                .messages
                .get(key)
                .unwrap_or_else(|| panic!("Unknown key {key} in {}", path.display()));
            assert_eq!(
                placeholders(value),
                placeholders(reference),
                "Placeholder mismatch for {key} in {}",
                path.display()
            );
        }
        let code = path.file_stem().unwrap().to_string_lossy();
        output.push_str(&format!(
            "({code:?}, include_str!({:?})),\n",
            path.canonicalize().unwrap()
        ));
    }
    output.push_str("];\n");
    fs::write(
        PathBuf::from(env::var("OUT_DIR").unwrap()).join("locales.rs"),
        output,
    )
    .unwrap();
}
