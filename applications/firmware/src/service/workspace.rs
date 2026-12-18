//! Project picker. Re-read files so a same-size edit, rename or partial write
//! is visible on the next snapshot, but parse only new or changed documents.
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    fs,
    path::PathBuf,
};

#[derive(Default)]
pub(super) struct ProjectList(RefCell<BTreeMap<PathBuf, Entry>>);

struct Entry {
    bytes: Vec<u8>,
    mcu: String,
}

impl ProjectList {
    pub(super) fn list(&self, directories: &[PathBuf]) -> Vec<Value> {
        let mut cache = self.0.borrow_mut();
        let mut previous = std::mem::take(&mut *cache);
        let mut files = BTreeSet::new();
        for directory in directories {
            let Ok(entries) = fs::read_dir(directory) else { continue };
            for entry in entries.flatten() {
                let p = entry.path();
                let Some(name) = p.file_name().and_then(|s| s.to_str()) else { continue };
                let (stem, file) = if let Some(stem) = name.strip_suffix(".rtcode.json") {
                    (stem, p.clone())
                } else if p.is_dir() {
                    (name, p.join(format!("{name}.rtcode.json")))
                } else { continue };
                if file.is_file() {
                    files.insert((stem.to_owned(), file.canonicalize().unwrap_or(file)));
                }
            }
        }
        let mut rows = Vec::new();
        // Bound retained file contents even for a workspace with large calibration tables.
        let mut budget = 8 * 1024 * 1024;
        for (name, path) in files {
            let Ok(bytes) = fs::read(&path) else { continue };
            let mcu = match previous.remove(&path) {
                Some(entry) if entry.bytes == bytes => entry.mcu,
                _ => {
                    let Ok(doc) = serde_json::from_slice::<Value>(&bytes) else {
                        continue;
                    };
                    if !crate::project_v3::is_v3(&doc) {
                        continue;
                    }
                    doc["board"]["mcu"].as_str().unwrap_or("").to_owned()
                }
            };
            rows.push(json!({"value": name, "path": path.to_string_lossy().trim_start_matches(r"\\?\"), "label": name, "note": mcu}));
            if bytes.len() <= budget {
                budget -= bytes.len();
                cache.insert(path, Entry { bytes, mcu });
            }
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refresh_detects_edits_corruption_and_removal_without_restarting() {
        let root = tempfile::tempdir().unwrap();
        let workspace = root.path();
        let projects = ProjectList::default();
        let write = |name: &str, mcu: &str| {
            let dir = workspace.join(name);
            fs::create_dir_all(&dir).unwrap();
            let path = dir.join(format!("{name}.rtcode.json"));
            let doc = json!({"schema":crate::project_v3::SCHEMA_V3,"schemaVersion":3,
                "board":{"mcu":mcu},"firmware":{},"actuator":{}});
            fs::write(&path, doc.to_string()).unwrap();
            path
        };
        let b = write("b", "B");
        let a = write("a", "A");
        let dirs = [workspace.to_owned(), workspace.to_owned()];
        let original = projects.list(&dirs);
        assert_eq!(original.len(), 2);
        assert_eq!(original[0]["note"], "A");
        assert_eq!(original, projects.list(&dirs));
        write("a", "Z");
        assert_eq!(projects.list(&dirs)[0]["note"], "Z");
        fs::write(a, "{").unwrap();
        fs::remove_file(b).unwrap();
        assert!(projects.list(&dirs).is_empty());
        assert!(projects.0.borrow().is_empty());
        fs::rename(write("c", "C"), workspace.join("flat.rtcode.json")).unwrap();
        assert_eq!(projects.list(&dirs)[0]["label"], "flat");
    }
}
