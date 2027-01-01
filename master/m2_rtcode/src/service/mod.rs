mod catalog;
mod changes;
mod communication;
mod devices;
mod import;
mod mutations;
mod normalize;
mod project;
mod snapshot;
mod updates;
mod workspace;
use devices::*;
mod fields;
use fields::*;
mod flash;
use flash::*;
mod features;
use features::*;
mod schedule;
use schedule::*;
mod actions;
pub use actions::{RtcodeEngine, run_shm_worker};
#[cfg(test)]
mod tests;

mod environment {
    use std::path::Path;

    #[derive(Default)]
    pub(super) struct LibraryCheck;

    impl LibraryCheck {
        pub(super) fn clear(&mut self) {
            crate::generator::foc_library::Library::clear_cache();
        }

        pub(super) fn error(&self, root: &Path) -> Option<String> {
            match crate::generator::foc_library::Library::open(root) {
                Ok(lib) => lib.verify_files_exist().err(),
                Err(err) => Some(err),
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn manifest_presence_does_not_imply_a_valid_source_library() {
            let root = tempfile::tempdir().unwrap();
            let mut check = LibraryCheck;
            let path = root.path().join("library.json");
            std::fs::write(&path, "{}").unwrap();
            let first = check.error(root.path()).unwrap();
            std::fs::write(&path, "{").unwrap();
            assert_ne!(first, check.error(root.path()).unwrap());
            check.clear();
            let valid = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../slave");
            assert_eq!(check.error(&valid), None);
            assert!(check.error(root.path()).is_some());
        }

        #[test]
        fn deleting_referenced_source_file_invalidates_cached_library_check() {
            let dir = tempfile::tempdir().unwrap();
            let src_dir = dir.path().join("s1_boot");
            std::fs::create_dir_all(&src_dir).unwrap();
            let src_file = src_dir.join("boot_hash.c");
            std::fs::write(&src_file, "int boot_hash(void) { return 0; }\n").unwrap();
            let manifest = serde_json::json!({
                "id": "abd-foc",
                "version": "1.0.0",
                "files": [{
                    "moduleId": "bootloader",
                    "layer": "boot",
                    "feature": "bootloader",
                    "path": "s1_boot/boot_hash.c"
                }],
                "composition": {}
            });
            std::fs::write(dir.path().join("library.json"), manifest.to_string()).unwrap();
            let check = LibraryCheck;
            assert_eq!(check.error(dir.path()), None);
            std::fs::remove_file(&src_file).unwrap();
            assert!(check.error(dir.path()).is_some());
        }
    }
}

pub(super) fn set_json_pointer(root: &mut Value, pointer: &str, new_val: Value) {
    let trimmed = pointer.trim_start_matches('/');
    if trimmed.is_empty() {
        return;
    }
    let parts: Vec<&str> = trimmed.split('/').collect();
    let mut cur = root;
    for (idx, seg) in parts.iter().enumerate() {
        let is_last = idx + 1 == parts.len();
        if cur.is_array() {
            let Ok(i) = seg.parse::<usize>() else {
                return;
            };
            let arr = cur.as_array_mut().unwrap();
            if i >= arr.len() {
                return;
            }
            if is_last {
                arr[i] = coerce_like(&arr[i], new_val);
                return;
            }
            cur = &mut arr[i];
        } else {
            if !cur.is_object() {
                *cur = json!({});
            }
            let obj = cur.as_object_mut().unwrap();
            if is_last {
                let next = match obj.get(*seg) {
                    Some(existing) => coerce_like(existing, new_val),
                    None => coerce_like(&Value::Null, new_val),
                };
                obj.insert((*seg).to_owned(), next);
                return;
            }
            cur = obj.entry((*seg).to_owned()).or_insert_with(|| json!({}));
        }
    }
}

pub(super) fn coerce_like(existing: &Value, incoming: Value) -> Value {
    if existing.is_number()
        && let Some(s) = incoming.as_str()
    {
        let cleaned = rt_shared::strip_number_separators(s);
        if (existing.is_i64() || existing.is_u64())
            && let Ok(i) = cleaned.parse::<i64>()
        {
            return json!(i);
        }
        if let Ok(f) = cleaned.parse::<f64>() {
            if f.is_finite() && f.fract() == 0.0 && f.abs() <= 9_007_199_254_740_991.0 {
                return json!(f as i64);
            }
            return json!(f);
        }
    }
    if incoming.is_f64()
        && let Some(f) = incoming.as_f64()
        && f.is_finite()
        && f.fract() == 0.0
        && f.abs() <= 9_007_199_254_740_991.0
    {
        return json!(f as i64);
    }
    incoming
}

use crate::{
    config_validation::{self, Severity},
    configuration, deployment, firmware_policy, model_validation, module_layout, paths, platforms,
    rtlink_profile, toolchains,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

pub struct ProjectService {
    pub root: PathBuf,
    pub project_path: Option<PathBuf>,
    pub configuration: Value,
    pub(super) saved_configuration: Value,
    pub saved_fingerprint: String,
    build_baseline: Value,
    build_baseline_fingerprint: String,
    pub toolchains_cache: Vec<Value>,
    toolchains_pending: bool,
    library_check: environment::LibraryCheck,
    updates: updates::Updates,
    workspace_projects: workspace::ProjectList,
    sdo_preview_cache: std::cell::RefCell<Option<(String, Value)>>,
    pub last_build_status: Option<String>,
    pub revision: u64,
}

impl ProjectService {
    pub fn new(root: PathBuf, initial_project: Option<&Path>) -> Result<Self, String> {
        Self::initialize(root, initial_project, false)
    }

    fn initialize(
        root: PathBuf,
        initial_project: Option<&Path>,
        studio: bool,
    ) -> Result<Self, String> {
        paths::seed_bundled_projects(&root);
        let cached = if studio {
            toolchains::cached(&root)
        } else {
            toolchains::cached(&root)
                .or_else(|| Some(toolchains::discover(&root).unwrap_or_default()))
        };
        let mut state = Self {
            root: root.clone(),
            project_path: None,
            configuration: crate::Project::reference_new().configuration_document(),
            saved_configuration: Value::Null,
            saved_fingerprint: String::new(),
            build_baseline: Value::Null,
            build_baseline_fingerprint: String::new(),
            toolchains_pending: cached.is_none(),
            library_check: Default::default(),
            updates: updates::Updates::new(&root),
            workspace_projects: Default::default(),
            sdo_preview_cache: Default::default(),
            toolchains_cache: cached.unwrap_or_default(),
            last_build_status: None,
            revision: 1,
        };
        if let Some(path) = initial_project {
            state.load_project_inner(path, !studio, false)?;
        } else {
            let defaults = crate::project_schema::build_default_faults(&state.configuration);
            state.configuration["design"]["faults"] = Value::Array(defaults);
            state.normalize_current();
            state.start_tracking();
        }
        Ok(state)
    }
}
