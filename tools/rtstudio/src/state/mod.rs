mod actions;
pub(crate) mod calibration;
mod device;
mod jobs;
mod layout;
mod notifications;
mod project;
mod samples;
mod scope;

pub use jobs::JobProgress;
pub use layout::*;
pub use notifications::*;
pub use samples::*;
pub(crate) use scope::*;

use crate::{
    cli_client::{SharedOrchestrator, ToolPathsConfig},
    data_bind::DataContext,
    workbench::{build_dock_layout_from_json, load_workbench, sibling_rtstudio_for_project},
};
use nsh_base::{
    ToastManager, ToastOptions, ToastStackState, ToastTransitionStatus,
    dock::{
        DockArea, DockAreaApi, DockAreaLayout, DockAreaState, DockNode, DockPlacement, PanelId,
        PanelKeys,
    },
};
use nsh_core::{
    element::{blocking, desktop, pick_paths},
    file_dialog::{FileFilter, OpenDialog},
    prelude::*,
    time::now as nsh_now,
};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

pub(crate) type ScopeControl = Rc<dyn Fn(&Value) -> Result<Value, String>>;

#[derive(Clone)]
pub struct StudioCtx {
    pub orch: SharedOrchestrator,
    pub app_owner: nsh_core::element::Owner,
    pub booting: Signal<bool>,

    pub workbench: Signal<Rc<Value>>,
    pub workbench_path: Signal<Option<PathBuf>>,
    pub active_workspace: Signal<String>,
    pub active_pages: Signal<BTreeMap<String, String>>,
    pub ui_state: Signal<Value>,
    pub appearance_pref: Signal<Appearance>,

    pub code_state: Signal<Rc<Value>>,
    pub link_full: Signal<Rc<Value>>,
    pub link_fast: Signal<Rc<Value>>,
    pub scope_frame: Signal<Rc<Value>>,
    pub scope_buf: Rc<RefCell<ScopeSampleBuffer>>,
    pub scope_paints: Rc<std::cell::Cell<u64>>,
    pub scope_gen: Signal<u64>,
    pub scope_metadata: Signal<u64>,
    pub pdo_gen: Signal<u64>,
    pub scope_value_labels: Signal<bool>,
    pub(crate) scope_controls: Rc<RefCell<BTreeMap<String, ScopeControl>>>,
    pub(crate) scope_selections: Rc<RefCell<BTreeMap<String, ScopeSelection>>>,
    pub active_scope_channels: Signal<Vec<String>>,
    pub media_panel: Signal<String>,

    pub active_job: Signal<Option<String>>,
    pub connection_pending: Signal<bool>,
    pub(crate) job_reply: Rc<RefCell<Option<std::sync::mpsc::Sender<Value>>>>,
    pub job_progress: Signal<Option<JobProgress>>,
    pub pdo_group: Signal<String>,
    pub pdo_collapsed: Signal<std::collections::BTreeSet<String>>,
    pub sdo_layer: Signal<String>,
    pub sdo_group: Signal<String>,
    pub sdo_collapsed: Signal<std::collections::BTreeSet<String>>,
    pub sdo_search: Signal<String>,
    pub table_search: Signal<String>,
    pub show_exit_modal: Signal<bool>,
    pub show_tools_modal: Signal<bool>,

    pub dock_layouts: Signal<BTreeMap<String, DockAreaLayout>>,
    pub dock_ref: ComponentRef<DockArea>,

    pub notification_detail: Signal<Option<ToastItem>>,
    pub notifications: Signal<Vec<ToastItem>>,
    pub toast_manager: Rc<RefCell<ToastManager<u64, ()>>>,
    pub toast_contents: Signal<BTreeMap<u64, ToastItem>>,
    pub keyed_toast_ids: Rc<RefCell<BTreeMap<String, u64>>>,
    pub lingering_timeouts: Rc<RefCell<BTreeMap<u64, Duration>>>,
    pub visible_toasts: Signal<Vec<(u64, ToastTransitionStatus)>>,
    pub toast_stack_state: ToastStackState,
    pub next_toast_id: Rc<RefCell<u64>>,
    pub unread_count: Signal<u32>,
}

impl StudioCtx {
    pub(crate) fn spawn_task(&self, task: impl std::future::Future<Output = ()> + 'static) {
        self.app_owner.run(|| {
            spawn(task);
        });
    }

    pub fn with_data_untracked<R>(&self, f: impl FnOnce(&DataContext<'_>) -> R) -> R {
        let wb = self.workbench.get_untracked();
        let code = self.code_state.get_untracked();
        let lf = self.link_full.get_untracked();
        let lfast = self.link_fast.get_untracked();
        let sc = self.scope_frame.get_untracked();
        let ui = self.ui_state.get_untracked();
        let dc = DataContext {
            code: &code,
            link_full: &lf,
            link_fast: &lfast,
            scope: &sc,
            ui: &ui,
            aliases: &wb["aliases"],
        };
        f(&dc)
    }

    pub fn shutdown_and_quit(&self) {
        self.orch.shutdown();
        let info = std::env::temp_dir().join("rtstudio/rtstudio-ui.json");
        if let Ok(bytes) = std::fs::read(&info)
            && let Ok(current) = serde_json::from_slice::<Value>(&bytes)
            && current["pid"] == std::process::id()
        {
            let _ = std::fs::remove_file(info);
        }
        desktop::quit();
    }
}
