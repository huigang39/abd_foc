mod catalog;
mod communication;
mod devices;
mod mutations;
mod normalize;
mod progress;
mod project;
mod snapshot;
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
mod rpc;
pub use rpc::{handle_rpc_request, run_stdio, run_tcp};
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
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

pub struct ServeState {
    pub root: PathBuf,
    pub project_path: Option<PathBuf>,
    pub wrapped: bool,
    pub raw_outer: Option<Value>,
    pub configuration: Value,
    pub saved_fingerprint: String,
    pub toolchains_cache: Vec<Value>,
    toolchains_pending: bool,
    pub last_build_status: Option<String>,
    pub last_profile_path: Option<PathBuf>,
    pub revision: u64,
}

impl ServeState {
    pub fn new(root: PathBuf, initial_project: Option<&Path>) -> Result<Self, String> {
        Self::initialize(root, initial_project, false)
    }

    fn initialize(
        root: PathBuf,
        initial_project: Option<&Path>,
        studio: bool,
    ) -> Result<Self, String> {
        let cached = if studio {
            toolchains::cached(&root)
        } else {
            Some(toolchains::discover(&root).unwrap_or_default())
        };
        let mut state = Self {
            root: root.clone(),
            project_path: None,
            wrapped: false,
            raw_outer: None,
            configuration: crate::Project::reference_new().configuration_document(),
            saved_fingerprint: String::new(),
            toolchains_pending: cached.is_none(),
            toolchains_cache: cached.unwrap_or_default(),
            last_build_status: None,
            last_profile_path: None,
            revision: 1,
        };
        if let Some(path) = initial_project {
            state.load_project(path, !studio)?;
        } else {
            let default_proj = paths::resolve_project_file(&root.join("projects/YITA_100P"));
            if default_proj.is_file() {
                state.load_project(&default_proj, !studio)?;
            } else {
                state.normalize_current();
                state.saved_fingerprint = state.current_fingerprint();
            }
        }
        Ok(state)
    }
}
