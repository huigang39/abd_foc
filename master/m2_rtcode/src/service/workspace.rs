use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    fs,
    path::PathBuf,
    time::{Duration, SystemTime},
};

#[derive(Default)]
pub(super) struct ProjectList(RefCell<BTreeMap<PathBuf, Entry>>);

struct Entry {
    len: u64,
    modified: Option<SystemTime>,
    bytes: Vec<u8>,
    mcu: String,
}

impl ProjectList {
    pub(super) fn list(&self, directories: &[PathBuf]) -> Vec<Value> {
        let mut cache = self.0.borrow_mut();
        let mut previous = std::mem::take(&mut *cache);
        let mut files = BTreeSet::new();
        for directory in directories {
            let Ok(entries) = fs::read_dir(directory) else {
                continue;
            };
            for entry in entries.flatten() {
                let p = entry.path();
                let Some(name) = p.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                let (stem, file) = if let Some(stem) = name.strip_suffix(".rtcode.json") {
                    (stem, p.clone())
                } else if p.is_dir() {
                    (name, p.join(format!("{name}.rtcode.json")))
                } else {
                    continue;
                };
                if file.is_file() {
                    files.insert((stem.to_owned(), file.canonicalize().unwrap_or(file)));
                }
            }
        }
        let now = SystemTime::now();
        let safe_cutoff = now.checked_sub(Duration::from_secs(2));
        let mut rows = Vec::new();
        let mut budget = 8 * 1024 * 1024;
        for (name, path) in files {
            let Ok(meta) = fs::metadata(&path) else {
                continue;
            };
            let len = meta.len();
            let modified = meta.modified().ok();
            let prev = previous.remove(&path);
            let stat_clean = prev.as_ref().is_some_and(|e| {
                e.len == len
                    && e.modified == modified
                    && modified
                        .zip(safe_cutoff)
                        .is_some_and(|(m, cutoff)| m < cutoff)
            });
            let (entry_out, mcu) = if stat_clean {
                let entry = prev.unwrap();
                let mcu = entry.mcu.clone();
                (entry, mcu)
            } else {
                let Ok(bytes) = fs::read(&path) else { continue };
                let mcu = match prev {
                    Some(entry) if entry.bytes == bytes => entry.mcu,
                    _ => {
                        let Ok(doc) = serde_json::from_slice::<Value>(&bytes) else {
                            continue;
                        };
                        if !crate::project_schema::is_v1(&doc) {
                            continue;
                        }
                        doc["board"]["mcu"].as_str().unwrap_or("").to_owned()
                    }
                };
                let entry = Entry {
                    len,
                    modified,
                    bytes,
                    mcu: mcu.clone(),
                };
                (entry, mcu)
            };
            rows.push(json!({"value": name, "path": path.to_string_lossy().trim_start_matches(r"\\?\"), "label": name, "note": mcu}));
            if entry_out.bytes.len() <= budget {
                budget -= entry_out.bytes.len();
                cache.insert(path, entry_out);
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
            let doc = json!({"schema":crate::project_schema::SCHEMA_V1,"schemaVersion":1,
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
