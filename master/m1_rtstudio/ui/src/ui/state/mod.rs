mod actions;
mod components;
mod device;
mod jobs;
mod layout;
mod notifications;
mod parameters;
mod playback;
mod project;
mod remote_collab;
mod samples;
mod scope;
pub mod sdo;
mod telemetry;
pub mod workflow;

mod position;
mod units;
pub use jobs::JobProgress;
pub use layout::*;
pub use notifications::*;
pub use parameters::{live_parameter, live_parameter_extra};
pub use playback::{SCOPE_CLEAR_SHORTCUT_LABEL, collect_all_scope_panels};
pub use position::PositionView;
pub use samples::*;
pub use scope::*;
pub use sdo::live_switch;
pub use telemetry::with_tracked_data;
pub use telemetry::{path_needs_fast_link, template_needs_fast_link};
pub use units::DisplayUnits;

pub use crate::ui::cli_client::{AppearanceMode, StudioPreferences, WorkspaceViewState};
use crate::ui::{
    cli_client::{SharedOrchestrator, StartupProgress, StartupStage, StudioPaths},
    data_bind::DataContext,
    workbench::{build_dock_layout_from_json, load_workbench, sibling_workbench_for_project},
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
    collections::BTreeMap,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

pub type ScopeControl = Rc<dyn Fn(&Value) -> Result<Value, String>>;
pub const SIDEBAR_RAIL_WIDTH: f32 = 52.0;
pub const REBUILD_NOTICE_KEY: &str = "project:rebuild";
pub const REBUILD_NOTICE: &str = "需要重新编译固件";

pub type PanelPaintCounters = Rc<RefCell<BTreeMap<&'static str, Rc<std::cell::Cell<u64>>>>>;
pub type ScopeGroupMap = Rc<RefCell<BTreeMap<String, (Vec<u32>, bool)>>>;

pub type PianoKeyHandler = Rc<dyn Fn(&nsh_core::KeyEvent)>;

#[derive(Clone)]
pub struct PianoKeyRouter {
    pub active: Signal<bool>,
    down: Rc<RefCell<Option<PianoKeyHandler>>>,
    up: Rc<RefCell<Option<PianoKeyHandler>>>,
    release_all: Rc<RefCell<Option<Rc<dyn Fn()>>>>,
}

impl PianoKeyRouter {
    pub fn new() -> Self {
        Self {
            active: signal(false),
            down: Rc::new(RefCell::new(None)),
            up: Rc::new(RefCell::new(None)),
            release_all: Rc::new(RefCell::new(None)),
        }
    }

    pub fn install(
        &self,
        down: impl Fn(&nsh_core::KeyEvent) + 'static,
        up: impl Fn(&nsh_core::KeyEvent) + 'static,
        release_all: impl Fn() + 'static,
    ) {
        *self.down.borrow_mut() = Some(Rc::new(down));
        *self.up.borrow_mut() = Some(Rc::new(up));
        *self.release_all.borrow_mut() = Some(Rc::new(release_all));
        self.active.try_set(true);
    }

    pub fn clear(&self) {
        self.active.try_set(false);
        *self.down.borrow_mut() = None;
        *self.up.borrow_mut() = None;
        *self.release_all.borrow_mut() = None;
    }

    pub fn handle_down(&self, e: &nsh_core::KeyEvent) {
        let handler = self.down.borrow().clone();
        if let Some(h) = handler {
            h(e);
        }
    }

    pub fn handle_up(&self, e: &nsh_core::KeyEvent) {
        let handler = self.up.borrow().clone();
        if let Some(h) = handler {
            h(e);
        }
    }

    pub fn trigger_release_all(&self) {
        let handler = self.release_all.borrow().clone();
        if let Some(h) = handler {
            h();
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PendingUnsavedAction {
    Quit,
    OpenWorkspace(String),
    OpenPath(PathBuf),
    OpenDialog,
    NewProject,
}

#[derive(Clone)]
pub struct StudioCtx {
    pub orch: SharedOrchestrator,
    pub app_owner: nsh_core::element::Owner,
    pub headless: bool,
    pub startup: Signal<StartupStage>,
    pub startup_progress: Signal<StartupProgress>,

    pub workbench: Signal<Rc<Value>>,
    pub design: Signal<Rc<crate::ui::theme::live::Style>>,
    pub preview_design: Signal<Option<Rc<crate::ui::theme::live::Style>>>,
    pub viewport_width: Signal<f32>,
    pub nav_collapsed: Signal<std::collections::BTreeSet<String>>,
    pub page_columns: Rc<std::cell::Cell<(f32, f32)>>,
    pub workbench_path: Signal<Option<PathBuf>>,
    pub active_workspace: Signal<String>,
    pub active_pages: Signal<BTreeMap<String, String>>,
    pub ui_state: Signal<Rc<Value>>,
    pub appearance_pref: Signal<AppearanceMode>,
    pub display_units: Signal<DisplayUnits>,
    pub developer_mode: Signal<bool>,
    pub show_developer_prompt: Signal<bool>,

    pub code_state: Signal<Rc<Value>>,
    pub rebuild_pending: Signal<bool>,
    pub firmware_changed: Signal<bool>,
    pub indexed_field: bool,
    pub link_full: Signal<Rc<Value>>,
    pub link_fast: Signal<Rc<Value>>,
    pub device_diagnostics: Signal<Rc<Value>>,
    pub scope_frame: Signal<Rc<Value>>,
    pub scope_buf: Rc<RefCell<ScopeSampleBuffer>>,
    pub history_scopes: Rc<RefCell<BTreeMap<String, Rc<HistoryScopeData>>>>,
    pub history_scopes_rev: Signal<u64>,
    pub scope_paints: Rc<std::cell::Cell<u64>>,
    pub panel_paints: PanelPaintCounters,
    pub scope_gen: Signal<u64>,
    pub scope_metadata: Signal<u64>,
    pub pdo_gen: Signal<u64>,
    pub scope_value_labels: Signal<bool>,
    pub position_view: Signal<PositionView>,
    pub pdo_drag: crate::ui::renderer::pdo_drag::PdoDrag,
    pub scope_controls: Rc<RefCell<BTreeMap<String, ScopeControl>>>,
    pub floating_panels: Signal<BTreeMap<String, desktop::WindowRef>>,
    pub scope_spectra: Rc<RefCell<SpectrumViews>>,
    pub scope_groups: ScopeGroupMap,
    pub scope_selections: Rc<RefCell<BTreeMap<String, ScopeSelection>>>,
    pub scope_save_seq: Rc<std::cell::Cell<u64>>,
    pub active_scope_channels: Signal<Vec<String>>,
    pub scope_channels_rev: Signal<u64>,
    pub media_panel: Signal<String>,
    pub piano_keys: PianoKeyRouter,

    pub active_job: Signal<Option<String>>,
    pub pending_edits: Signal<usize>,
    pub deferred_project_edits:
        Rc<RefCell<std::collections::VecDeque<project::DeferredProjectEdit>>>,
    pub connection_pending: Signal<bool>,
    pub auto_discover_busy: Rc<std::cell::Cell<bool>>,
    pub auto_discover_pending: Rc<std::cell::Cell<bool>>,
    pub sdo_pending: Signal<Option<String>>,
    pub sdo_drafts: Signal<BTreeMap<String, Value>>,
    pub sdo_draft_reset_rev: Signal<u64>,
    pub connection_prompt: Signal<Option<Value>>,
    pub job_reply: Rc<RefCell<Option<std::sync::mpsc::Sender<Value>>>>,
    pub job_progress: Signal<Option<JobProgress>>,
    pub pdo_group: Signal<String>,
    pub pdo_collapsed: Signal<std::collections::BTreeSet<String>>,
    pub sdo_layer: Signal<String>,
    pub sdo_group: Signal<String>,
    pub sdo_search: Signal<String>,
    pub table_search: Signal<String>,
    pub fault_expanded: Signal<std::collections::BTreeSet<String>>,
    pub motion_input_mode: Signal<String>,
    pub motion_wave_channel: Signal<String>,
    pub pending_unsaved_action: Signal<Option<PendingUnsavedAction>>,
    pub show_connection_settings: Signal<bool>,
    pub show_remote_collab: Signal<bool>,
    pub show_components: Signal<bool>,
    pub show_updates: Signal<bool>,
    pub component_jobs: Signal<components::ComponentJobs>,
    pub guide: crate::ui::shell::guide::Guide,

    pub dock_layouts: Signal<BTreeMap<String, DockAreaLayout>>,
    pub dock_ref: ComponentRef<DockArea>,
    pub dock_zoomed: Signal<Option<String>>,

    pub notification_detail: Signal<Option<ToastItem>>,
    pub notifications: Signal<Vec<ToastItem>>,
    pub toast_manager: Rc<RefCell<ToastManager<u64, ()>>>,
    pub toast_contents: Signal<BTreeMap<u64, ToastItem>>,
    pub assistant_quota: Signal<String>,
    pub assistant_thinking: Signal<bool>,
    pub database_db_path: Signal<String>,
    pub keyed_toast_ids: Rc<RefCell<BTreeMap<String, u64>>>,
    pub lingering_timeouts: Rc<RefCell<BTreeMap<u64, Duration>>>,
    pub visible_toasts: Signal<Vec<(u64, ToastTransitionStatus)>>,
    pub toast_stack_state: ToastStackState,
    pub next_toast_id: Rc<RefCell<u64>>,
    pub unread_count: Signal<u32>,
    pub screen_recording: Signal<crate::ui::shell::capture::ScreenRecordingPhase>,
    pub active_recording: Rc<RefCell<Option<crate::ui::shell::capture::ActiveRecording>>>,
    pub pending_captures: Signal<BTreeMap<u64, crate::ui::shell::capture::PendingCapture>>,
    pub next_capture_id: Rc<RefCell<u64>>,
    pub remote_collab_sync: Rc<RefCell<remote_collab::RemoteCollabSyncState>>,
}

impl StudioCtx {
    pub fn new_headless(wb_doc: Value, developer_mode: bool) -> Self {
        let (init_ws, init_pages, init_dock_layouts) = initial_workspace_states_with_persistence(
            &wb_doc,
            None,
            None,
            None,
            developer_mode,
            false,
        );
        let init_ui_state = initial_ui_state(&wb_doc);
        let win_w = wb_doc["window"]["width"].as_f64().unwrap_or(1380.0) as f32;
        let workbench = signal(Rc::new(wb_doc));
        let developer_mode = signal(developer_mode);
        let ctx = Self {
            orch: Arc::new(crate::ui::cli_client::CliOrchestrator::empty()),
            app_owner: nsh_core::element::Owner::current(),
            headless: true,
            startup: signal(StartupStage::Ready),
            startup_progress: signal(StartupProgress::for_stage(StartupStage::Ready)),
            guide: crate::ui::shell::guide::Guide::new(workbench, developer_mode),
            workbench,
            design: signal(Rc::new(crate::ui::theme::live::Style::bundled())),
            preview_design: signal(None),
            viewport_width: signal((win_w - 66.0).max(960.0)),
            nav_collapsed: signal(std::collections::BTreeSet::new()),
            page_columns: Default::default(),
            workbench_path: signal(None),
            active_workspace: signal(init_ws),
            active_pages: signal(init_pages),
            ui_state: signal(Rc::new(init_ui_state)),
            appearance_pref: signal(AppearanceMode::Light),
            display_units: signal(DisplayUnits::default()),
            developer_mode,
            show_developer_prompt: signal(false),
            code_state: signal(Rc::new(Value::Null)),
            rebuild_pending: signal(false),
            firmware_changed: signal(false),
            indexed_field: false,
            link_full: signal(Rc::new(Value::Null)),
            link_fast: signal(Rc::new(Value::Null)),
            device_diagnostics: signal(Rc::new(Value::Null)),
            scope_frame: signal(Rc::new(Value::Null)),
            scope_buf: Rc::new(RefCell::new(ScopeSampleBuffer::new_live())),
            history_scopes: Default::default(),
            history_scopes_rev: signal(0),
            scope_paints: Rc::new(std::cell::Cell::new(0)),
            panel_paints: Default::default(),
            scope_gen: signal(0),
            scope_metadata: signal(0),
            pdo_gen: signal(0),
            scope_value_labels: signal(true),
            position_view: signal(PositionView::default()),
            pdo_drag: crate::ui::renderer::pdo_drag::PdoDrag::new(),
            scope_controls: Default::default(),
            floating_panels: nsh_core::element::signal_with(
                BTreeMap::new(),
                nsh_core::element::SignalEquals::Never,
            ),
            scope_spectra: Default::default(),
            scope_selections: Default::default(),
            scope_groups: Default::default(),
            scope_save_seq: Default::default(),
            active_scope_channels: signal(Vec::new()),
            scope_channels_rev: signal(0),
            media_panel: signal(String::new()),
            piano_keys: PianoKeyRouter::new(),
            active_job: signal(None),
            pending_edits: signal(0),
            deferred_project_edits: Default::default(),
            connection_pending: signal(false),
            auto_discover_busy: Default::default(),
            auto_discover_pending: Default::default(),
            sdo_pending: signal(None),
            sdo_drafts: signal(BTreeMap::new()),
            sdo_draft_reset_rev: signal(0),
            connection_prompt: signal(None),
            job_reply: Default::default(),
            job_progress: signal(None),
            pdo_group: signal("全部".into()),
            pdo_collapsed: signal(std::collections::BTreeSet::new()),
            sdo_layer: signal("全部".into()),
            sdo_group: signal("全部".into()),
            sdo_search: signal(String::new()),
            table_search: signal(String::new()),
            fault_expanded: signal(std::collections::BTreeSet::new()),
            motion_input_mode: signal("manual".into()),
            motion_wave_channel: signal("target".into()),
            pending_unsaved_action: signal(None),
            show_connection_settings: signal(false),
            show_remote_collab: signal(false),
            show_components: signal(false),
            show_updates: signal(false),
            component_jobs: signal(Default::default()),
            dock_layouts: signal(init_dock_layouts),
            dock_ref: component_ref::<DockArea>(),
            dock_zoomed: signal(None),
            notification_detail: signal(None),
            notifications: signal(Vec::<ToastItem>::new()),
            toast_manager: Rc::new(RefCell::new(ToastManager::new(
                nsh_base::ToastMotion::sonner(),
            ))),
            toast_contents: signal(BTreeMap::new()),
            assistant_quota: signal(String::new()),
            assistant_thinking: signal(false),
            database_db_path: signal(String::new()),
            keyed_toast_ids: Rc::new(RefCell::new(BTreeMap::new())),
            lingering_timeouts: Rc::new(RefCell::new(BTreeMap::new())),
            visible_toasts: signal(Vec::new()),
            toast_stack_state: ToastStackState::new(),
            next_toast_id: Rc::new(RefCell::new(0)),
            unread_count: signal(0),
            screen_recording: signal(crate::ui::shell::capture::ScreenRecordingPhase::Idle),
            active_recording: Rc::new(RefCell::new(None)),
            pending_captures: signal(BTreeMap::new()),
            next_capture_id: Rc::new(RefCell::new(0)),
            remote_collab_sync: Default::default(),
        };
        provide_context(ctx.clone());
        ctx
    }

    pub fn responsive(&self) -> crate::ui::theme::live::ResponsiveMetrics {
        let style = self
            .preview_design
            .get()
            .unwrap_or_else(|| self.design.get());
        style.layout.responsive(self.viewport_width.get())
    }

    pub fn sidebar_collapsed_key(area: &str) -> String {
        format!("sidebar:{area}")
    }

    pub fn is_sidebar_collapsed(&self, area: &str) -> bool {
        let key = Self::sidebar_collapsed_key(area);
        self.nav_collapsed.with(|set| set.contains(&key))
    }

    pub fn toggle_sidebar_collapsed(&self, area: &str) {
        let key = Self::sidebar_collapsed_key(area);
        let mut next = self.nav_collapsed.get_untracked();
        if !next.remove(&key) {
            next.insert(key);
        }
        self.nav_collapsed.set(next);
    }

    pub fn is_booting(&self) -> bool {
        self.startup.get_untracked() != StartupStage::Ready
    }

    pub fn startup_label(&self) -> Option<&'static str> {
        match self.startup.get() {
            StartupStage::StartingServices => Some("正在初始化引擎"),
            StartupStage::LoadingProject => Some("正在加载工程"),
            StartupStage::Ready => None,
        }
    }

    pub fn has_blocking_modal(&self) -> bool {
        self.pending_unsaved_action.get_untracked().is_some()
            || self.show_components.get_untracked()
            || self.show_updates.get_untracked()
            || self.show_developer_prompt.get_untracked()
            || self.notification_detail.get_untracked().is_some()
            || self.connection_prompt.get_untracked().is_some()
    }

    pub fn save_preferences(&self) {
        if self.headless {
            return;
        }
        StudioPreferences {
            developer_mode: self.developer_mode.get_untracked(),
            appearance: self.appearance_pref.get_untracked(),
            display_units: self.display_units.get_untracked(),
        }
        .save();
    }

    pub fn snapshot_view_state(&self) -> WorkspaceViewState {
        WorkspaceViewState {
            active_workspace: Some(self.active_workspace.get_untracked()),
            active_pages: self.active_pages.get_untracked(),
            nav_collapsed: self.nav_collapsed.get_untracked().into_iter().collect(),
            pdo_group: Some(self.pdo_group.get_untracked()),
            pdo_collapsed: self.pdo_collapsed.get_untracked().into_iter().collect(),
            sdo_layer: Some(self.sdo_layer.get_untracked()),
            sdo_group: Some(self.sdo_group.get_untracked()),
            fault_expanded: self.fault_expanded.get_untracked().into_iter().collect(),
            motion_input_mode: Some(self.motion_input_mode.get_untracked()),
            motion_wave_channel: Some(self.motion_wave_channel.get_untracked()),
        }
    }

    pub fn save_view_state(&self) {
        if self.headless {
            return;
        }
        let state = self.snapshot_view_state();
        let path = StudioPaths::view_state_file();
        self.spawn_task(async move {
            let _ = blocking(move || state.save_to(&path)).await;
        });
    }

    pub fn set_appearance_mode(&self, mode: AppearanceMode) {
        self.appearance_pref.set(mode);
        set_color_scheme(mode.resolve_now());
        self.save_preferences();
    }

    pub fn set_display_units(&self, units: DisplayUnits) {
        if self.display_units.get_untracked() == units {
            return;
        }
        self.display_units.set(units);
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
            if crate::ui::extension::current().developer_prompt.is_some() {
                self.show_developer_prompt.set(true);
            } else {
                self.set_developer_mode(true);
            }
        } else {
            if crate::ui::extension::current()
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
        if self.headless {
            return;
        }
        if crate::ui::shell::capture::stop_recording_before_quit(self) {
            return;
        }
        if let Some(path) = self.code_state.get_untracked()["projectPath"].as_str()
            && let Err(error) = crate::ui::workbench::remember_project(
                &StudioPaths::last_project_file(),
                Path::new(path),
            )
        {
            eprintln!("未能记录上次工程, {error}");
        }
        self.orch.shutdown();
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
