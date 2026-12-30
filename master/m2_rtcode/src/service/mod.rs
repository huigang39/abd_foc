mod catalog;
mod changes;
mod communication;
mod devices;
mod environment;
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
mod values;
use values::*;
mod actions;
pub use actions::{RtcodeEngine, run_shm_worker};
#[cfg(test)]
mod tests;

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
