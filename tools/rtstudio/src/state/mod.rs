mod actions;
mod components;
mod device;
mod jobs;
mod layout;
mod notifications;
mod parameters;
mod playback;
mod project;
mod samples;
mod scope;
pub mod sdo;
mod telemetry;
pub mod workflow;

mod position;
pub use jobs::JobProgress;
pub use layout::*;
pub use notifications::*;
pub use parameters::live_parameter;
pub(crate) use playback::{SCOPE_CLEAR_SHORTCUT_LABEL, collect_visible_scope_panels};
pub(crate) use position::PositionView;
pub use samples::*;
pub(crate) use scope::*;
pub use sdo::live_switch;
pub(crate) use telemetry::path_needs_fast_link;
pub use telemetry::with_tracked_data;

pub use crate::cli_client::{AppearanceMode, StudioPreferences};
use crate::{
    cli_client::{SharedOrchestrator, StartupProgress, StartupStage, ToolPathsConfig},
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
pub(crate) const REBUILD_NOTICE_KEY: &str = "project:rebuild";
pub(crate) const REBUILD_NOTICE: &str = "需要重新编译固件";

#[derive(Clone)]
pub struct StudioCtx {
    pub orch: SharedOrchestrator,
    pub app_owner: nsh_core::element::Owner,
    pub(crate) startup: Signal<StartupStage>,
    pub(crate) startup_progress: Signal<StartupProgress>,

    pub workbench: Signal<Rc<Value>>,
    pub design: Signal<Rc<crate::theme::live::Style>>,
    pub preview_design: Signal<Option<Rc<crate::theme::live::Style>>>,
    pub viewport_width: Signal<f32>,
    pub nav_collapsed: Signal<std::collections::BTreeSet<String>>,
    pub(crate) page_columns: Rc<std::cell::Cell<(f32, f32)>>,
    pub workbench_path: Signal<Option<PathBuf>>,
    pub active_workspace: Signal<String>,
    pub active_pages: Signal<BTreeMap<String, String>>,
    pub ui_state: Signal<Value>,
    pub appearance_pref: Signal<AppearanceMode>,
    pub developer_mode: Signal<bool>,
    pub show_developer_prompt: Signal<bool>,

    pub code_state: Signal<Rc<Value>>,
    pub(crate) rebuild_pending: Signal<bool>,
    pub(crate) firmware_changed: Signal<bool>,
    pub(crate) indexed_field: bool,
    pub link_full: Signal<Rc<Value>>,
    pub link_fast: Signal<Rc<Value>>,
    pub device_diagnostics: Signal<Rc<Value>>,
    pub scope_frame: Signal<Rc<Value>>,
    pub scope_buf: Rc<RefCell<ScopeSampleBuffer>>,
    pub scope_paints: Rc<std::cell::Cell<u64>>,
    pub(crate) panel_paints: Rc<RefCell<BTreeMap<&'static str, Rc<std::cell::Cell<u64>>>>>,
    pub scope_gen: Signal<u64>,
    pub scope_metadata: Signal<u64>,
    pub pdo_gen: Signal<u64>,
    pub scope_value_labels: Signal<bool>,
    pub(crate) position_view: Signal<PositionView>,
    pub(crate) pdo_drag: crate::renderer::pdo_drag::PdoDrag,
    pub(crate) scope_controls: Rc<RefCell<BTreeMap<String, ScopeControl>>>,
    pub(crate) floating_panels: Signal<BTreeMap<String, desktop::WindowRef>>,
    pub(crate) scope_spectra: Rc<RefCell<SpectrumViews>>,
    pub(crate) scope_groups: Rc<RefCell<BTreeMap<String, (Vec<u32>, bool)>>>,
    pub(crate) scope_selections: Rc<RefCell<BTreeMap<String, ScopeSelection>>>,
    pub active_scope_channels: Signal<Vec<String>>,
    pub scope_channels_rev: Signal<u64>,
    pub media_panel: Signal<String>,

    pub active_job: Signal<Option<String>>,
    pub pending_edits: Signal<usize>,
    pub connection_pending: Signal<bool>,
    pub sdo_pending: Signal<Option<String>>,
    pub connection_prompt: Signal<Option<Value>>,
    pub(crate) job_reply: Rc<RefCell<Option<std::sync::mpsc::Sender<Value>>>>,
    pub job_progress: Signal<Option<JobProgress>>,
    pub pdo_group: Signal<String>,
    pub pdo_collapsed: Signal<std::collections::BTreeSet<String>>,
    pub sdo_layer: Signal<String>,
    pub sdo_group: Signal<String>,
    pub sdo_collapsed: Signal<std::collections::BTreeSet<String>>,
    pub sdo_search: Signal<String>,
    pub table_search: Signal<String>,
    pub fault_expanded: Signal<std::collections::BTreeSet<String>>,
    pub show_exit_modal: Signal<bool>,
    pub show_tools_modal: Signal<bool>,
    pub show_components: Signal<bool>,
    pub show_updates: Signal<bool>,
    pub(crate) component_jobs: Signal<components::ComponentJobs>,
    pub(crate) guide: crate::shell::guide::Guide,

    pub dock_layouts: Signal<BTreeMap<String, DockAreaLayout>>,
    pub dock_ref: ComponentRef<DockArea>,

    pub notification_detail: Signal<Option<ToastItem>>,
    pub notifications: Signal<Vec<ToastItem>>,
    pub toast_manager: Rc<RefCell<ToastManager<u64, ()>>>,
    pub toast_contents: Signal<BTreeMap<u64, ToastItem>>,
    pub assistant_quota: Signal<String>,
    pub assistant_thinking: Signal<bool>,
    pub keyed_toast_ids: Rc<RefCell<BTreeMap<String, u64>>>,
    pub lingering_timeouts: Rc<RefCell<BTreeMap<u64, Duration>>>,
    pub visible_toasts: Signal<Vec<(u64, ToastTransitionStatus)>>,
    pub toast_stack_state: ToastStackState,
    pub next_toast_id: Rc<RefCell<u64>>,
    pub unread_count: Signal<u32>,
    pub screen_recording: Signal<crate::shell::capture::ScreenRecordingPhase>,
    pub(crate) active_recording: Rc<RefCell<Option<crate::shell::capture::ActiveRecording>>>,
    pub(crate) pending_captures: Signal<BTreeMap<u64, crate::shell::capture::PendingCapture>>,
    pub(crate) next_capture_id: Rc<RefCell<u64>>,
}

impl StudioCtx {
    pub fn responsive(&self) -> crate::theme::live::ResponsiveMetrics {
        let style = self
            .preview_design
            .get()
            .unwrap_or_else(|| self.design.get());
        style.layout.responsive(self.viewport_width.get())
    }

    pub(crate) fn is_booting(&self) -> bool {
        self.startup.get_untracked() != StartupStage::Ready
    }

    pub(crate) fn startup_label(&self) -> Option<&'static str> {
        match self.startup.get() {
            StartupStage::CheckingTools => Some("正在检查配套工具"),
            StartupStage::WaitingForCargo => Some("正在等待 Cargo 释放文件锁"),
            StartupStage::BuildingTools => Some("正在编译配套工具"),
            StartupStage::StartingServices => Some("正在启动配套服务"),
            StartupStage::LoadingProject => Some("正在加载工程"),
            StartupStage::Ready => None,
        }
    }

    pub fn has_blocking_modal(&self) -> bool {
        self.show_exit_modal.get_untracked()
            || self.show_tools_modal.get_untracked()
            || self.show_components.get_untracked()
            || self.show_updates.get_untracked()
            || self.show_developer_prompt.get_untracked()
            || self.notification_detail.get_untracked().is_some()
            || self.connection_prompt.get_untracked().is_some()
    }

    pub fn save_preferences(&self) {
        StudioPreferences {
            developer_mode: self.developer_mode.get_untracked(),
            appearance: self.appearance_pref.get_untracked(),
        }
        .save();
    }

    pub fn set_appearance_mode(&self, mode: AppearanceMode) {
        self.appearance_pref.set(mode);
        set_color_scheme(mode.resolve_now());
        self.save_preferences();
    }

    pub fn workspace_allowed(&self, ws_id: &str) -> bool {
        if self.developer_mode.get_untracked() {
            return true;
        }
        self.workbench.get_untracked()["workspaces"]
            .as_array()
            .and_then(|arr| arr.iter().find(|w| w["id"].as_str() == Some(ws_id)))
            .is_none_or(|w| w["developerOnly"] != true)
    }

    pub fn first_allowed_workspace(&self) -> String {
        let dev = self.developer_mode.get_untracked();
        self.workbench.get_untracked()["workspaces"]
            .as_array()
            .and_then(|arr| {
                arr.iter()
                    .find(|w| dev || w["developerOnly"] != true)
                    .or_else(|| arr.first())
            })
            .and_then(|w| w["id"].as_str())
            .unwrap_or("operate")
            .to_owned()
    }

    pub fn set_developer_mode(&self, enabled: bool) {
        self.show_developer_prompt.set(false);
        self.developer_mode.set(enabled);
        self.save_preferences();
        if !enabled {
            self.show_components.set(false);
            let active = self.active_workspace.get_untracked();
            if !self.workspace_allowed(&active) {
                self.active_workspace.set(self.first_allowed_workspace());
            }
        }
    }

    pub fn request_developer_mode(&self, enable: bool) {
        if enable == self.developer_mode.get_untracked() {
            return;
        }
        if enable {
            if crate::extension::current().developer_prompt.is_some() {
                self.show_developer_prompt.set(true);
            } else {
                self.set_developer_mode(true);
            }
        } else {
            if crate::extension::current()
                .before_exit_developer
                .is_some_and(|guard| !guard(self))
            {
                return;
            }
            self.set_developer_mode(false);
        }
    }

    pub fn toggle_developer_mode(&self) {
        self.request_developer_mode(!self.developer_mode.get_untracked());
    }

    pub fn has_unsaved_changes(&self) -> bool {
        self.code_state.get_untracked()["dirty"].as_bool() == Some(true)
            || self.pending_edits.get_untracked() > 0
    }

    pub fn spawn_task(&self, task: impl std::future::Future<Output = ()> + 'static) {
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
        if crate::shell::capture::stop_recording_before_quit(self) {
            return;
        }
        if let Some(path) = self.code_state.get_untracked()["projectPath"].as_str()
            && let Err(error) = crate::workbench::remember_project(
                &ToolPathsConfig::last_project_file(),
                Path::new(path),
            )
        {
            eprintln!("未能记录上次工程, {error}");
        }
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

impl StudioCtx {
    pub fn paint_counter(&self, name: &'static str) -> Rc<std::cell::Cell<u64>> {
        self.panel_paints
            .borrow_mut()
            .entry(name)
            .or_default()
            .clone()
    }

    pub fn focus_floating_panel(&self, panel_id: &str) -> bool {
        if let Some(win) = self.floating_panels.get_untracked().get(panel_id) {
            win.focus();
            true
        } else {
            false
        }
    }

    pub fn is_panel_floating(&self, panel_id: &str) -> bool {
        self.floating_panels
            .with(|open| open.contains_key(panel_id))
    }

    pub fn tracked_floating_panel_ids(&self) -> Vec<String> {
        self.floating_panels
            .with(|open| open.keys().cloned().collect())
    }

    pub fn pdo_drag_indicator(&self) -> AnyElement {
        self.pdo_drag.indicator()
    }
}
