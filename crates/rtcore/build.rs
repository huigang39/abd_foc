use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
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
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let definitions = root.join("crates/rtcore/configuration");
    let mut bundled = String::new();
    for (directory, constant) in [
        ("platforms", "PLATFORMS"),
        ("mcus", "MCUS"),
        ("boards", "BOARDS"),
        ("actuators", "ACTUATORS"),
    ] {
        let directory = definitions.join(directory);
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
            let content = fs::read_to_string(&path).unwrap();
            serde_json::from_str::<serde_json::Value>(&content).expect("hardware definition JSON");
            bundled.push_str(&format!("{content:?},\n"));
        }
        bundled.push_str("];\n");
    }
    fs::write(
        PathBuf::from(env::var("OUT_DIR").unwrap()).join("hardware.rs"),
        bundled,
    )
    .unwrap();
    let locales = root.join("locales");
    let default = catalog(&locales.join("zh-CN.json"));
    for (_filename, path) in [
        (
            "catalog.json",
            root.join("crates/rtcore/configuration/catalog.json"),
        ),
        (
            "empty.json",
            root.join("crates/rtcore/configuration/empty.json"),
        ),
        (
            "project/NEO_75H_KW/NEO_75H_KW.json",
            root.join("project/NEO_75H_KW/NEO_75H_KW.json"),
        ),
    ] {
        println!("cargo:rerun-if-changed={}", path.display());
        let bytes =
            fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
        let value = serde_json::from_slice(&bytes).unwrap();
        check_data_keys(&value, &default.messages);
    }

    for path in [
        "src",
        "crates/rtcore/src",
        "crates/rtlink/src",
        "crates/rtflash/src",
        "crates/rtstore/src",
        "crates/rtscope/src",
        "crates/codeforge/src",
    ] {
        check_keys(&root.join(path), &default.messages);
    }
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
