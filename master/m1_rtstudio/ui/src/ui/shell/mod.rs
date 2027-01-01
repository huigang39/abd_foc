mod automation;
pub mod capture;
mod dialogs;
pub mod guide;
mod navigation;
mod notifications;
mod remote_collab;
mod status;
mod titlebar;
mod toolbar;

pub use automation::detach_panel;
pub use automation::dispatch_local;
use automation::*;
use dialogs::*;
use navigation::*;
use notifications::*;
use remote_collab::*;
use status::*;
use titlebar::*;
use toolbar::*;

mod startup;
mod telemetry;
use crate::ui::{
    cli_client::{
        AppearanceMode, CliOrchestrator, SharedOrchestrator, StartupProgress, StartupStage,
        StudioPaths, StudioPreferences,
    },
    data_bind::DataContext,
    renderer::render_workspace,
    state::PendingUnsavedAction,
    state::{
        PianoKeyRouter, ScopeSampleBuffer, StudioCtx, ToastItem, collect_layout_panels,
        initial_workspace_states_for_mode, layout_has_panel,
    },
    theme::{animated_tab_icon, icon_svg, pal, toast_kind_icon_and_color},
    widgets::{
        BtnTone, CommandSearchEntry, action_btn, action_btn_fixed, choice_bar_reactive,
        command_search_box, compact_icon_btn, empty_state, estimate_action_btn_width,
    },
    workbench::{empty_workbench, load_startup_workbench},
};
use nsh_base::{
    Anchor, PopoverEvent, SwipeDirection, ToastManager, ToastMotion, ToastStackState, button,
    dock::{DockArea, DockAreaApi, PanelId},
    popover, tab, tabs, toast, toast_stack,
};
use nsh_core::{
    desktop::{QuitRequestOptions, WindowAttributes, WindowPosition},
    element::{blocking, desktop, overlay, scroll},
    geometry::Axis,
    prelude::*,
};
use serde_json::{Value, json};
use startup::{Startup, start_services};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    path::PathBuf,
    rc::Rc,
    sync::{Arc, Mutex},
    time::Duration,
};
use telemetry::start_telemetry;

#[derive(Clone, Default)]
pub struct LaunchConfig {
    pub initial_mode: Option<String>,
    pub initial_preset: Option<String>,
    pub initial_panel: Option<String>,
    pub initial_open_menu: Option<String>,
    pub workbench_path: Option<PathBuf>,
    pub project_path: Option<PathBuf>,
    pub profile_path: Option<PathBuf>,
    pub smoke_seconds: Option<f64>,
    pub orchestrator: Option<SharedOrchestrator>,
}

static LAUNCH_CONFIG: Mutex<Option<LaunchConfig>> = Mutex::new(None);

pub fn set_launch_config(config: LaunchConfig) {
    if let Ok(mut guard) = LAUNCH_CONFIG.lock() {
        *guard = Some(config);
    }
}

fn current_launch_config() -> LaunchConfig {
    LAUNCH_CONFIG
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .unwrap_or_default()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
pub struct StudioAppProps {}

#[component]
pub fn StudioApp(_props: StudioAppProps, _cx: Scope<NoEvent>) -> impl IntoElement {
    let cfg = current_launch_config();
    let selection = load_startup_workbench(
        cfg.workbench_path.as_deref(),
        cfg.project_path.as_deref(),
        cfg.profile_path.as_deref(),
        &StudioPaths::last_project_file(),
    );
    let (loaded_wb, restore_error) = match selection {
        Ok(wb) => (wb, None),
        Err(reason) => (empty_workbench(), Some(reason)),
    };

    let prefs = StudioPreferences::load();
    set_color_scheme(prefs.appearance.resolve_now());

    let (init_ws, init_pages, init_dock_layouts) = initial_workspace_states_for_mode(
        &loaded_wb.doc,
        cfg.initial_mode.as_deref(),
        cfg.initial_preset.as_deref(),
        cfg.initial_panel.as_deref(),
        prefs.developer_mode,
    );

    let init_ui_state = crate::ui::state::initial_ui_state(&loaded_wb.doc);

    let provided = cfg.orchestrator.is_some();
    let orch = cfg
        .orchestrator
        .unwrap_or_else(|| Arc::new(CliOrchestrator::empty()));
    let startup = Startup {
        provided,
        project: loaded_wb.project_path,
        profile: loaded_wb.rtlink_profile_path,
        scope_profile: loaded_wb.rtscope_profile_path,
        panel: cfg.initial_panel,
    };

    let win_title = loaded_wb.doc["window"]["title"]
        .as_str()
        .or_else(|| loaded_wb.doc["title"].as_str())
        .unwrap_or("ABD-FOC")
        .to_owned();
    let win_w = loaded_wb.doc["window"]["width"].as_f64().unwrap_or(1380.0) as f32;
    let win_h = loaded_wb.doc["window"]["height"].as_f64().unwrap_or(860.0) as f32;
    let min_w = loaded_wb.doc["window"]["minWidth"]
        .as_f64()
        .unwrap_or(1020.0) as f32;
    let min_h = loaded_wb.doc["window"]["minHeight"]
        .as_f64()
        .unwrap_or(660.0) as f32;

    let (show_value_labels, position_view, scope_selections, scope_groups) =
        StudioCtx::load_scope_settings();
    let view_state = crate::ui::cli_client::WorkspaceViewState::load();
    let init_nav_collapsed: std::collections::BTreeSet<String> =
        view_state.nav_collapsed.iter().cloned().collect();
    let init_pdo_group = view_state
        .pdo_group
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("全部")
        .to_owned();
    let init_pdo_collapsed: std::collections::BTreeSet<String> =
        view_state.pdo_collapsed.iter().cloned().collect();
    let init_sdo_layer = view_state
        .sdo_layer
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("全部")
        .to_owned();
    let init_sdo_group = view_state
        .sdo_group
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("全部")
        .to_owned();
    let init_fault_expanded: std::collections::BTreeSet<String> =
        view_state.fault_expanded.iter().cloned().collect();
    let init_motion_input_mode = match view_state.motion_input_mode.as_deref() {
        Some("waveform") => "waveform",
        Some("trajectory") => "trajectory",
        _ => "manual",
    }
    .to_owned();
    let init_motion_wave_channel = match view_state.motion_wave_channel.as_deref() {
        Some("velocityFf") => "velocityFf",
        Some("torqueFf") => "torqueFf",
        _ => "target",
    }
    .to_owned();
    let workbench = signal(Rc::new(loaded_wb.doc));
    let developer_mode = signal(prefs.developer_mode);
    let initial_stage = if provided {
        StartupStage::LoadingProject
    } else {
        StartupStage::StartingServices
    };
    let initial_design = Rc::new(crate::ui::theme::live::Style::load_initial(
        loaded_wb.workbench_path.as_deref(),
    ));
    crate::ui::theme::live::install(initial_design.clone());
    let ctx = StudioCtx {
        orch: Arc::clone(&orch),
        app_owner: nsh_core::element::Owner::current(),
        headless: false,
        startup: signal(initial_stage),
        startup_progress: signal(StartupProgress::for_stage(initial_stage)),
        guide: guide::Guide::new(workbench, developer_mode),
        workbench,
        design: signal(initial_design),
        preview_design: signal(None),
        viewport_width: signal((win_w - 66.0).max(960.0)),
        nav_collapsed: signal(init_nav_collapsed),
        page_columns: Default::default(),
        workbench_path: signal(loaded_wb.workbench_path),
        active_workspace: signal(init_ws),
        active_pages: signal(init_pages),
        ui_state: signal(Rc::new(init_ui_state)),
        appearance_pref: signal(prefs.appearance),
        display_units: signal(prefs.display_units),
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
        scope_value_labels: signal(show_value_labels),
        position_view: signal(position_view),
        pdo_drag: crate::ui::renderer::pdo_drag::PdoDrag::new(),
        scope_controls: Default::default(),
        floating_panels: nsh_core::element::signal_with(
            BTreeMap::new(),
            nsh_core::element::SignalEquals::Never,
        ),
        scope_spectra: Default::default(),
        scope_selections: Rc::new(RefCell::new(scope_selections)),
        scope_groups: Rc::new(RefCell::new(scope_groups)),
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
        connection_prompt: signal(
            matches!(
                cfg.initial_open_menu.as_deref(),
                Some("connect-device" | "connection-prompt")
            )
            .then(|| json!({ "params": {} })),
        ),
        job_reply: Default::default(),
        job_progress: signal(None),
        pdo_group: signal(init_pdo_group),
        pdo_collapsed: signal(init_pdo_collapsed),
        sdo_layer: signal(init_sdo_layer),
        sdo_group: signal(init_sdo_group),
        sdo_search: signal(String::new()),
        table_search: signal(String::new()),
        fault_expanded: signal(init_fault_expanded),
        motion_input_mode: signal(init_motion_input_mode),
        motion_wave_channel: signal(init_motion_wave_channel),
        pending_unsaved_action: signal(None),
        show_connection_settings: signal(matches!(
            cfg.initial_open_menu.as_deref(),
            Some("connection-settings" | "connection")
        )),
        show_remote_collab: signal(matches!(
            cfg.initial_open_menu.as_deref(),
            Some("remote-collab" | "remote")
        )),
        show_components: signal(false),
        show_updates: signal(false),
        component_jobs: signal(Default::default()),
        dock_layouts: signal(init_dock_layouts),
        dock_ref: component_ref::<DockArea>(),
        dock_zoomed: signal(None),
        notification_detail: signal(None),
        notifications: signal(Vec::<ToastItem>::new()),
        toast_manager: Rc::new(RefCell::new(ToastManager::new(ToastMotion::sonner()))),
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
        screen_recording: signal(capture::ScreenRecordingPhase::Idle),
        active_recording: Rc::new(RefCell::new(None)),
        pending_captures: signal(BTreeMap::new()),
        next_capture_id: Rc::new(RefCell::new(0)),
        remote_collab_sync: Default::default(),
    };
    provide_context(ctx.clone());

    ctx.bind_workflow_scopes();
    ctx.bind_remote_collab();
    (crate::ui::extension::current().bind)(&ctx);
    {
        let c_save = ctx.clone();
        let active_workspace = ctx.active_workspace;
        let active_pages = ctx.active_pages;
        let nav_collapsed = ctx.nav_collapsed;
        let pdo_group = ctx.pdo_group;
        let pdo_collapsed = ctx.pdo_collapsed;
        let sdo_layer = ctx.sdo_layer;
        let sdo_group = ctx.sdo_group;
        let fault_expanded = ctx.fault_expanded;
        let motion_input_mode = ctx.motion_input_mode;
        let motion_wave_channel = ctx.motion_wave_channel;
        let last_saved = Rc::new(RefCell::new(ctx.snapshot_view_state()));
        effect(move || {
            let current = crate::ui::cli_client::WorkspaceViewState {
                active_workspace: Some(active_workspace.get()),
                active_pages: active_pages.get(),
                nav_collapsed: nav_collapsed.get().into_iter().collect(),
                pdo_group: Some(pdo_group.get()),
                pdo_collapsed: pdo_collapsed.get().into_iter().collect(),
                sdo_layer: Some(sdo_layer.get()),
                sdo_group: Some(sdo_group.get()),
                fault_expanded: fault_expanded.get().into_iter().collect(),
                motion_input_mode: Some(motion_input_mode.get()),
                motion_wave_channel: Some(motion_wave_channel.get()),
            };
            let mut prev = last_saved.borrow_mut();
            if *prev != current {
                *prev = current;
                c_save.save_view_state();
            }
        });
    }
    let full = ctx.link_full;
    let fast_sdo = ctx.link_fast;
    let reader = ctx.clone();
    let pending = computed(move || {
        let state = full.get();
        fast_sdo.get()["connected"] == true
            && state["connected"] == true
            && state["sdoSource"] == "pending"
    });
    effect(move || {
        if pending.get() {
            reader.call_rtlink("sdo.read", json!({}), None);
        }
    });
    {
        let scope_sync = ctx.clone();
        let active_chs = ctx.active_scope_channels;
        let channels_rev = ctx.scope_channels_rev;
        let meta_rev = ctx.scope_metadata;
        let dock_layouts = ctx.dock_layouts;
        let floating = ctx.floating_panels;
        let fast_sig = ctx.link_fast;
        let scope_channels_memo = computed(move || {
            let _ = channels_rev.get();
            let _ = meta_rev.get();
            let mut out = Vec::new();
            for ch in active_chs.get() {
                if !out.contains(&ch) {
                    out.push(ch);
                }
            }
            let layouts = dock_layouts.get();
            let mut panels = Vec::new();
            for layout in layouts.values() {
                crate::ui::state::collect_all_scope_panels(layout, &mut panels);
            }
            floating.with(|open| {
                for id in open.keys() {
                    if id.starts_with("op::scope")
                        && !crate::ui::state::is_history_scope_id(id)
                        && !panels.contains(id)
                    {
                        panels.push(id.clone());
                    }
                }
            });
            let selections = scope_sync.scope_selections.borrow();
            let mut any_panel_configured = false;
            for panel in &panels {
                let sub_prefix = format!("{panel}::sub");
                for (id, sel) in selections.iter() {
                    if id == panel || id.starts_with(&sub_prefix) {
                        any_panel_configured = true;
                        for ch in &sel.channels {
                            if !sel.hidden.contains(ch) && !out.contains(ch) {
                                out.push(ch.clone());
                            }
                        }
                    }
                }
            }
            if !panels.is_empty() && !any_panel_configured && out.is_empty() {
                for ch in &scope_sync.scope_buf.borrow().default_visible {
                    if !out.contains(ch) {
                        out.push(ch.clone());
                    }
                }
            }
            out
        });
        let sync_ctx = ctx.clone();
        let connected_memo = computed(move || fast_sig.get()["connected"] == true);
        let last_synced = Rc::new(RefCell::new(None::<(bool, Vec<String>)>));
        effect(move || {
            let connected = connected_memo.get();
            let channels = scope_channels_memo.get();
            let key = (connected, channels.clone());
            if last_synced.borrow().as_ref() == Some(&key) {
                return;
            }
            *last_synced.borrow_mut() = Some(key);
            if !connected && channels.is_empty() {
                return;
            }
            let orch = Arc::clone(&sync_ctx.orch);
            sync_ctx.spawn_task(async move {
                let _ = nsh_core::element::blocking(move || {
                    let _ = orch.call(
                        "rtlink",
                        "scope.set_channels",
                        json!({ "channels": channels }),
                    );
                })
                .await;
            });
        });
    }
    if let Some(reason) = restore_error {
        ctx.push_toast("warning", "上次工程无法打开, 请重新选择工程", reason);
    }
    {
        let toast_tick_ctx = ctx.clone();
        set_interval(Duration::from_millis(50), move || {
            let paused = toast_tick_ctx.toast_stack_state.is_expanded();
            toast_tick_ctx.advance_toasts(paused);
        });
    }
    {
        let c_disc = ctx.clone();
        let open_sig = ctx.show_connection_settings;
        let prompt_sig = ctx.connection_prompt;
        let was_open = Rc::new(std::cell::Cell::new(false));
        let had_prompt = Rc::new(std::cell::Cell::new(false));
        effect(move || {
            let now_open = open_sig.get();
            let now_prompt = prompt_sig.get().is_some();
            let opened = now_open && !was_open.get();
            let prompted = now_prompt && !had_prompt.get();
            was_open.set(now_open);
            had_prompt.set(now_prompt);
            if opened || prompted {
                c_disc.trigger_auto_discover(None);
            }
        });
    }
    {
        let c_build = ctx.clone();
        let ws_sig = ctx.active_workspace;
        let pages_sig = ctx.active_pages;
        let was_build = Rc::new(std::cell::Cell::new(false));
        effect(move || {
            let ws = ws_sig.get();
            let on_build = pages_sig.get().get(&ws).map(String::as_str) == Some("build");
            if on_build && !was_build.get() {
                c_build.trigger_auto_discover(Some("probes"));
            }
            was_build.set(on_build);
        });
    }
    {
        let poll_ctx = ctx.clone();
        set_interval(Duration::from_millis(2500), move || {
            if poll_ctx.show_connection_settings.get_untracked()
                && !poll_ctx.connection_pending.get_untracked()
                && poll_ctx.link_fast.get_untracked()["connected"] != true
            {
                poll_ctx.trigger_auto_discover_poll();
            }
        });
    }
    {
        let appearance_sig = ctx.appearance_pref;
        let last_scheduled = Rc::new(std::cell::Cell::new(None::<Appearance>));
        set_interval(Duration::from_secs(30), move || {
            if appearance_sig.get_untracked() == AppearanceMode::Schedule {
                let target = AppearanceMode::Schedule.resolve_now();
                if last_scheduled.get() != Some(target) {
                    last_scheduled.set(Some(target));
                    set_color_scheme(target);
                }
            } else {
                last_scheduled.set(None);
            }
        });
    }

    if matches!(
        cfg.initial_open_menu.as_deref(),
        Some("demo-toasts" | "demo-notifications")
    ) {
        let demo_ctx = ctx.clone();
        let open_pop = cfg.initial_open_menu.as_deref() == Some("demo-notifications");
        set_timeout(Duration::from_millis(700), move || {
            demo_ctx.push_toast("info", "rtlink 通信服务已就绪", "J-Link · JTAG · 4 MHz");
            demo_ctx.push_toast(
                "warning",
                "母线电压接近过压阈值",
                "当前 53.6 V · 过压阈值 54.0 V",
            );
            let code = demo_ctx.code_state.get_untracked();
            let file = code["projectPath"]
                .as_str()
                .map(std::path::Path::new)
                .and_then(|path| path.file_name())
                .and_then(|name| name.to_str())
                .unwrap_or("当前工程");
            demo_ctx.push_toast("success", "工程与配套 JSON 已保存", file);
            if open_pop {
                demo_ctx.unread_count.set(0);
            }
        });
    }

    {
        let save_ctx = ctx.clone();
        on_key("mod+s", move |_| {
            if !save_ctx.has_blocking_modal() && save_ctx.developer_mode.get_untracked() {
                save_ctx.save_project(false);
            }
        });
    }
    {
        let open_ctx = ctx.clone();
        on_key("mod+o", move |_| {
            if !open_ctx.has_blocking_modal() && open_ctx.developer_mode.get_untracked() {
                open_ctx.open_project_dialog();
            }
        });
    }

    if let Some(smoke_s) = cfg.smoke_seconds {
        let smoke_ctx = ctx.clone();
        set_timeout(Duration::from_secs_f64(smoke_s.max(0.2)), move || {
            smoke_ctx.shutdown_and_quit();
        });
    }

    {
        let life_ctx = ctx.clone();
        effect(move || {
            if nsh_core::element::lifecycle() != nsh_core::platform::Lifecycle::Active {
                life_ctx.piano_keys.trigger_release_all();
            }
        });
    }

    ctx.bind_playback_key();
    capture::start_recording_ticker(&ctx);
    start_automation(&ctx);
    start_services(ctx.clone(), startup);
    start_telemetry(&ctx);

    let root_ctx = ctx.clone();
    let close_ctx = ctx.clone();
    let mut q_opts = QuitRequestOptions::default();
    q_opts.main_window_close = true;
    desktop::set_quit_request_options(q_opts);
    desktop::on_quit_request(move || {
        if close_ctx.active_job.get_untracked().is_some() {
            desktop::cancel_quit_request();
            close_ctx.push_toast("warning", "请等待当前任务完成后再退出", "");
        } else if close_ctx.has_unsaved_changes() {
            desktop::cancel_quit_request();
            close_ctx
                .pending_unsaved_action
                .set(Some(PendingUnsavedAction::Quit));
        } else {
            close_ctx.shutdown_and_quit();
        }
    });

    let make_shell = move || {
        let root = root_ctx.clone();
        root.bind_scope_clear_key();
        let c_cap = root.clone();
        let c_kdown = root.clone();
        let c_kup = root.clone();
        view()
            .size_full()
            .capture_keys(move || {
                if c_cap.piano_keys.active.get() && !c_cap.has_blocking_modal() {
                    nsh_core::KeyCapture::All
                } else {
                    nsh_core::KeyCapture::None
                }
            })
            .on_key_down(move |e: &nsh_core::KeyEvent| {
                if c_kdown.piano_keys.active.get_untracked()
                    && !c_kdown.has_blocking_modal()
                    && e.default_prevented
                {
                    c_kdown.piano_keys.handle_down(e);
                }
            })
            .on_key_up(move |e: &nsh_core::KeyEvent| {
                if c_kup.piano_keys.active.get_untracked() {
                    c_kup.piano_keys.handle_up(e);
                }
            })
            .child(dynamic(move || {
                let style = root
                    .preview_design
                    .get()
                    .unwrap_or_else(|| root.design.get());
                crate::ui::theme::live::install(style);
                nsh_core::element::untracked(|| render_workbench(&root))
            }))
            .into_element()
    };

    if is_desktop() && idiom() != nsh_core::platform::Idiom::Terminal {
        let mut tb = nsh_core::desktop::TitleBarOptions::default();
        tb.style = nsh_core::desktop::TitleBarStyle::Hidden;
        if cfg!(windows) {
            tb.height = Some(px(62.0));
            tb.controls_offset = Some(Point::new(px(9.0), px(9.0)));
        } else if cfg!(target_os = "macos") {
            tb.height = Some(px(54.0));
            tb.controls_offset = Some(Point::new(px(20.0), px(23.0)));
        } else {
            tb.height = Some(px(48.0));
        }

        let mut attrs = WindowAttributes::default();
        attrs.title_bar = Some(tb);
        attrs.min_size = Some(Some(Size::new(px(min_w), px(min_h))));
        attrs.close_on_press = Some(false);
        let close_w = ctx;
        desktop::window()
            .id("main")
            .title(&win_title)
            .default_size(Size::new(px(win_w), px(win_h)))
            .default_position(WindowPosition::Center)
            .restore_bounds(true)
            .attributes(attrs)
            .on_close_press(move |_| {
                if close_w.active_job.get_untracked().is_some() {
                    close_w.push_toast("warning", "请等待当前任务完成后再退出", "");
                } else if close_w.has_unsaved_changes() {
                    close_w
                        .pending_unsaved_action
                        .set(Some(PendingUnsavedAction::Quit));
                } else {
                    close_w.shutdown_and_quit();
                }
            })
            .content(make_shell)
            .into_element()
    } else {
        make_shell().into_element()
    }
}

pub fn render_workbench(ctx: &StudioCtx) -> AnyElement {
    let c_top = ctx.clone();
    let c_rail = ctx.clone();
    let c_body = ctx.clone();
    let c_bar = ctx.clone();
    let c_toast = ctx.clone();
    let c_exit = ctx.clone();
    let c_tools = ctx.clone();

    view()
        .relative()
        .flex()
        .flex_col()
        .size_full()
        .font_family(pal::FONT_UI)
        .bg(pal::dock_chrome_bg())
        .text_color(pal::TEXT_PRIMARY)
        .child(
            view()
                .flex()
                .flex_col()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .pt_2()
                .px_2()
                .pb_1p5()
                .gap_2()
                .overflow_hidden()
                .child(render_top_titlebar(&c_top))
                .child(render_remote_collab_banner(&c_top))
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_1()
                        .w_full()
                        .min_h(px(0.0))
                        .gap_2()
                        .overflow_hidden()
                        .child(render_activity_rail(&c_rail))
                        .child(
                            view()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .h_full()
                                .min_w(px(0.0))
                                .min_h(px(0.0))
                                .overflow_hidden()
                                .on_layout({
                                    let viewport_width = c_body.viewport_width;
                                    move |b: &nsh_core::geometry::Bounds<
                                        nsh_core::geometry::Points,
                                    >| {
                                        let w = b.size.width.0.floor().max(640.0);
                                        if (w - viewport_width.get_untracked()).abs() >= 4.0 {
                                            viewport_width.set(w);
                                        }
                                    }
                                })
                                .child(dynamic(move || {
                                    let wb = c_body.workbench.get();
                                    let dev_mode = c_body.developer_mode.get();
                                    let cur_id = c_body.active_workspace.get();
                                    let Some(ws_spec) =
                                        wb["workspaces"].as_array().and_then(|arr| {
                                            arr.iter()
                                                .find(|w| {
                                                    w["id"].as_str() == Some(&cur_id)
                                                        && (dev_mode || w["developerOnly"] != true)
                                                })
                                                .or_else(|| {
                                                    arr.iter().find(|w| {
                                                        dev_mode || w["developerOnly"] != true
                                                    })
                                                })
                                                .or_else(|| arr.first())
                                        })
                                    else {
                                        return empty_state("overview", "当前暂无可用工作区");
                                    };
                                    view()
                                        .key(cur_id)
                                        .app_class(crate::ui::theme::PAGE_ENTER_CLASS)
                                        .flex()
                                        .flex_col()
                                        .flex_1()
                                        .size_full()
                                        .min_w(px(0.0))
                                        .min_h(px(0.0))
                                        .child(nsh_core::element::untracked(|| {
                                            render_workspace(&c_body, ws_spec)
                                        }))
                                        .into_element()
                                })),
                        ),
                )
                .child(render_status_bar(&c_bar)),
        )
        .child(guide::render(ctx))
        .child(match crate::ui::extension::current().task_prompt {
            Some(render) => render(ctx),
            None => view().into_element(),
        })
        .child(render_components_modal(&c_tools))
        .child(render_updates_modal(&c_tools))
        .child(render_toast_overlay(&c_toast))
        .child(match crate::ui::extension::current().developer_prompt {
            Some(render) => render(ctx),
            None => view().into_element(),
        })
        .child(render_unsaved_exit_modal(&c_exit))
        .child(render_notification_detail(&c_toast))
        .into_element()
}
