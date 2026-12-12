use crate::{
    cli_client::{CliOrchestrator, SharedOrchestrator, ToolPathsConfig},
    data_bind::DataContext,
    renderer::render_workspace,
    state::{
        ScopeSampleBuffer, StudioCtx, ToastItem, collect_layout_panels, initial_workspace_states,
        layout_has_panel,
    },
    theme::{animated_tab_icon, icon_svg, pal, toast_kind_icon_and_color},
    widgets::{
        BtnTone, CommandSearchEntry, action_btn, command_search_box, status_badge,
        tabs_bar_reactive,
    },
    workbench::load_workbench,
};
use nsh_base::{
    Anchor, PopoverEvent, SwipeDirection, ToastManager, ToastMotion, ToastStackState, button,
    dock::{DockArea, DockAreaApi, PanelId},
    popover, tab, tabs, title_bar, toast, toast_stack,
};
use nsh_core::{
    desktop::{QuitRequestOptions, WindowAttributes, WindowPosition},
    element::{blocking, desktop, input, overlay, scroll},
    geometry::Axis,
    prelude::*,
};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    path::PathBuf,
    rc::Rc,
    sync::{Arc, Mutex},
    time::Duration,
};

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

struct BootPayload {
    code_state: Value,
    link_full: Value,
    scope_frame: Value,
}

#[component]
pub fn StudioApp(_props: StudioAppProps, _cx: Scope<NoEvent>) -> impl IntoElement {
    let cfg = current_launch_config();
    let loaded_wb = load_workbench(
        cfg.workbench_path.as_deref(),
        cfg.project_path.as_deref(),
        cfg.profile_path.as_deref(),
    );

    let (init_ws, init_pages, init_dock_layouts) = initial_workspace_states(
        &loaded_wb.doc,
        cfg.initial_mode.as_deref(),
        cfg.initial_preset.as_deref(),
        cfg.initial_panel.as_deref(),
    );

    let init_ui_state = if loaded_wb.doc["uiState"].is_object() {
        loaded_wb.doc["uiState"].clone()
    } else {
        json!({})
    };

    let init_proj = loaded_wb.project_path.clone();
    let init_prof = loaded_wb.rtlink_profile_path.clone();
    let init_scope_prof = loaded_wb.rtscope_profile_path.clone();

    let (orch, init_code, init_link, init_scope, init_booting, pending_boot) =
        if let Some(provided) = cfg.orchestrator {
            let c = provided
                .call("rtcode", "project.state", json!({}))
                .unwrap_or(Value::Null);
            let l = provided
                .call("rtlink", "state.get", json!({}))
                .unwrap_or(Value::Null);
            let s = provided
                .call("rtscope", "scope.frame", json!({}))
                .unwrap_or(Value::Null);
            (provided, c, l, s, false, None)
        } else {
            let shared_orch = Arc::new(CliOrchestrator::empty());
            let slot: Arc<Mutex<Option<BootPayload>>> = Arc::new(Mutex::new(None));
            let bg_orch = Arc::clone(&shared_orch);
            let bg_slot = Arc::clone(&slot);

            std::thread::spawn(move || {
                let connected =
                    CliOrchestrator::start(init_proj.as_deref(), init_prof.as_deref());
                bg_orch.connect_from(connected);

                // Ensure companion profiles are always loaded even on bare `rtstudio` launch
                if init_prof.is_none()
                    && let Ok(prof) = bg_orch.call("rtcode", "project.profile", json!({}))
                {
                    let _ = bg_orch.call("rtlink", "profile.apply", json!({"profile": prof}));
                }
                if let Some(ref sp_path) = init_scope_prof {
                    let _ = bg_orch.call(
                        "rtscope",
                        "scope.load_profile",
                        json!({"path": sp_path.display().to_string()}),
                    );
                } else if let Ok(sprof) =
                    bg_orch.call("rtcode", "project.scope_profile", json!({}))
                {
                    let _ =
                        bg_orch.call("rtscope", "scope.apply_profile", json!({"profile": sprof}));
                }

                let code_state = bg_orch
                    .call("rtcode", "project.state", json!({}))
                    .unwrap_or(Value::Null);
                let link_full = bg_orch
                    .call("rtlink", "state.get", json!({}))
                    .unwrap_or(Value::Null);
                let scope_frame = bg_orch
                    .call("rtscope", "scope.frame", json!({}))
                    .unwrap_or(Value::Null);
                if let Ok(mut g) = bg_slot.lock() {
                    *g = Some(BootPayload {
                        code_state,
                        link_full,
                        scope_frame,
                    });
                }
            });

            (
                shared_orch,
                Value::Null,
                Value::Null,
                Value::Null,
                true,
                Some(slot),
            )
        };

    let win_title = loaded_wb.doc["window"]["title"]
        .as_str()
        .or_else(|| loaded_wb.doc["title"].as_str())
        .unwrap_or("rtstudio")
        .to_owned();
    let win_w = loaded_wb.doc["window"]["width"]
        .as_f64()
        .unwrap_or(1380.0) as f32;
    let win_h = loaded_wb.doc["window"]["height"]
        .as_f64()
        .unwrap_or(860.0) as f32;
    let min_w = loaded_wb.doc["window"]["minWidth"]
        .as_f64()
        .unwrap_or(1020.0) as f32;
    let min_h = loaded_wb.doc["window"]["minHeight"]
        .as_f64()
        .unwrap_or(660.0) as f32;

    let ctx = StudioCtx {
        orch: Arc::clone(&orch),
        booting: signal(init_booting),
        workbench: signal(loaded_wb.doc),
        workbench_path: signal(loaded_wb.workbench_path),
        active_workspace: signal(init_ws),
        active_pages: signal(init_pages),
        ui_state: signal(init_ui_state),
        appearance_pref: signal(Appearance::System),
        code_state: signal(init_code),
        link_full: signal(init_link.clone()),
        link_fast: signal(init_link),
        scope_frame: signal(init_scope),
        scope_buf: Rc::new(RefCell::new(ScopeSampleBuffer::default())),
        scope_gen: signal(0),
        scope_toggle_req: signal(None),
        active_scope_channels: signal(Vec::new()),
        active_job: signal(None),
        pdo_group: signal("全部".into()),
        pdo_collapsed: signal(std::collections::BTreeSet::new()),
        sdo_layer: signal("全部".into()),
        sdo_group: signal("全部".into()),
        sdo_collapsed: signal(std::collections::BTreeSet::new()),
        sdo_search: signal(String::new()),
        sdo_writable_only: signal(true),
        table_search: signal(String::new()),
        show_exit_modal: signal(false),
        show_tools_modal: signal(false),
        show_status_modal: signal(false),
        dock_layouts: signal(init_dock_layouts),
        dock_ref: component_ref::<DockArea>(),
        notifications: signal(Vec::<ToastItem>::new()),
        toast_manager: Rc::new(RefCell::new(ToastManager::new(ToastMotion::sonner()))),
        toast_contents: signal(BTreeMap::new()),
        keyed_toast_ids: Rc::new(RefCell::new(BTreeMap::new())),
        lingering_timeouts: Rc::new(RefCell::new(BTreeMap::new())),
        visible_toasts: signal(Vec::new()),
        toast_stack_state: ToastStackState::new(),
        next_toast_id: Rc::new(RefCell::new(0)),
        unread_count: signal(0),
    };

    // 50ms NSH `ToastManager` lifecycle ticker (pauses timeouts while hovered/expanded!)
    {
        let toast_tick_ctx = ctx.clone();
        let _ = set_interval(Duration::from_millis(50), move || {
            let paused = toast_tick_ctx.toast_stack_state.is_expanded();
            toast_tick_ctx.advance_toasts(paused);
        });
    }

    if matches!(
        cfg.initial_open_menu.as_deref(),
        Some("demo-toasts" | "demo-notifications")
    ) {
        let demo_ctx = ctx.clone();
        let open_pop = cfg.initial_open_menu.as_deref() == Some("demo-notifications");
        let _ = set_timeout(Duration::from_millis(700), move || {
            demo_ctx.push_toast("info", "已连接共享守护会话", "rtlink · J-Link JTAG 4 MHz");
            demo_ctx.push_toast(
                "warning",
                "母线电压接近上限阈值",
                "当前 53.6 V · 告警门限 54.0 V",
            );
            demo_ctx.push_toast("success", "工程与配套 JSON 已保存", "YITA_100P.rtcode.json");
            if open_pop {
                demo_ctx.unread_count.set(0);
            }
        });
    }

    {
        let save_ctx = ctx.clone();
        on_key("mod+s", move |_| {
            save_ctx.save_project(false);
        });
    }
    {
        let open_ctx = ctx.clone();
        on_key("mod+o", move |_| {
            open_ctx.open_project_dialog();
        });
    }

    if let Some(smoke_s) = cfg.smoke_seconds {
        let smoke_ctx = ctx.clone();
        let _ = set_timeout(Duration::from_secs_f64(smoke_s.max(0.2)), move || {
            smoke_ctx.shutdown_and_quit();
        });
    }

    // Live in-window UI automation endpoint (`%TEMP%/rtstudio/rtstudio-ui.json`) so external UI tests
    // drive `StudioCtx` signals, page navigation, inputs, builds, flashes, and controls visibly on the GUI thread.
    {
        type UiCmdItem = (Value, std::sync::mpsc::Sender<Value>);
        let (ui_tx, ui_rx) = std::sync::mpsc::channel::<UiCmdItem>();
        std::thread::spawn(move || {
            use std::io::{BufRead, BufReader, Write};
            let Ok(listener) = std::net::TcpListener::bind(("127.0.0.1", 0)) else {
                return;
            };
            if let Ok(addr) = listener.local_addr() {
                let dir = std::env::temp_dir().join("rtstudio");
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::fs::write(
                    dir.join("rtstudio-ui.json"),
                    serde_json::to_vec_pretty(&json!({
                        "tool": "rtstudio",
                        "port": addr.port(),
                        "pid": std::process::id()
                    }))
                    .unwrap_or_default(),
                );
            }
            for stream in listener.incoming().flatten() {
                let tx = ui_tx.clone();
                std::thread::spawn(move || {
                    let Ok(mut writer) = stream.try_clone() else {
                        return;
                    };
                    let reader = BufReader::new(stream);
                    for line in reader.lines().map_while(Result::ok) {
                        let t = line.trim();
                        if t.is_empty() {
                            continue;
                        }
                        let resp = match serde_json::from_str::<Value>(t) {
                            Ok(cmd) => {
                                let (rtx, rrx) = std::sync::mpsc::channel();
                                if tx.send((cmd, rtx)).is_ok() {
                                    rrx.recv_timeout(Duration::from_secs(5))
                                        .unwrap_or_else(|_| json!({"ok": false, "error": "ui thread timeout"}))
                                } else {
                                    json!({"ok": false, "error": "ui channel closed"})
                                }
                            }
                            Err(e) => json!({"ok": false, "error": e.to_string()}),
                        };
                        if let Ok(s) = serde_json::to_string(&resp)
                            && (writeln!(writer, "{s}").is_err() || writer.flush().is_err())
                        {
                            break;
                        }
                    }
                });
            }
        });

        let ui_auto_ctx = ctx.clone();
        let _ = set_interval(Duration::from_millis(30), move || {
            while let Ok((cmd, reply_tx)) = ui_rx.try_recv() {
                let kind = cmd["cmd"].as_str().unwrap_or("inspect");
                let out = match kind {
                    "action" => {
                        let val = cmd.get("value").cloned().unwrap_or(Value::Null);
                        let picked = cmd["picked"].as_str().map(str::to_owned);
                        ui_auto_ctx.execute_action(&cmd["spec"], val, picked);
                        json!({"ok": true})
                    }
                    "navigate" => {
                        let ws = cmd["workspace"].as_str();
                        if let Some(pg) = cmd["page"].as_str() {
                            ui_auto_ctx.navigate_page(ws, pg);
                        } else if let Some(w) = ws {
                            ui_auto_ctx.active_workspace.set(w.to_owned());
                        }
                        if let Some(panel) = cmd["panel"].as_str() {
                            ui_auto_ctx.focus_or_open_dock_panel(ws, panel);
                        }
                        json!({"ok": true})
                    }
                    "modal" => {
                        if let Some(v) = cmd["status"].as_bool() {
                            ui_auto_ctx.show_status_modal.set(v);
                        }
                        if let Some(v) = cmd["tools"].as_bool() {
                            ui_auto_ctx.show_tools_modal.set(v);
                        }
                        if let Some(g) = cmd["sdoGroup"].as_str() {
                            ui_auto_ctx.sdo_group.set(g.to_owned());
                        }
                        if let Some(l) = cmd["sdoLayer"].as_str() {
                            ui_auto_ctx.sdo_layer.set(l.to_owned());
                        }
                        if let Some(g) = cmd["pdoGroup"].as_str() {
                            ui_auto_ctx.pdo_group.set(g.to_owned());
                        }
                        json!({"ok": true})
                    }
                    _ => {
                        let code = ui_auto_ctx.code_state.get_untracked();
                        let lf = ui_auto_ctx.link_full.get_untracked();
                        let lfast = ui_auto_ctx.link_fast.get_untracked();
                        let sc = ui_auto_ctx.scope_frame.get_untracked();
                        let notifs: Vec<Value> = ui_auto_ctx
                            .notifications
                            .get_untracked()
                            .iter()
                            .take(10)
                            .map(|n| {
                                json!({
                                    "tone": n.tone,
                                    "title": n.title,
                                    "detail": n.detail
                                })
                            })
                            .collect();
                        let dock_panels: BTreeMap<String, Vec<String>> = ui_auto_ctx
                            .dock_layouts
                            .get_untracked()
                            .iter()
                            .map(|(k, l)| (k.clone(), collect_layout_panels(l)))
                            .collect();
                        let scope_rows = ui_auto_ctx.scope_buf.borrow().rows.len();
                        json!({
                            "ok": true,
                            "booting": ui_auto_ctx.booting.get_untracked(),
                            "activeWorkspace": ui_auto_ctx.active_workspace.get_untracked(),
                            "activePages": ui_auto_ctx.active_pages.get_untracked(),
                            "dockPanels": dock_panels,
                            "uiState": ui_auto_ctx.ui_state.get_untracked(),
                            "activeJob": ui_auto_ctx.active_job.get_untracked(),
                            "showStatusModal": ui_auto_ctx.show_status_modal.get_untracked(),
                            "notifications": notifs,
                            "projectName": code["projectName"],
                            "projectPath": code["projectPath"],
                            "dirty": code["dirty"],
                            "lastBuildStatus": code["lastBuildStatus"],
                            "validation": code["validation"],
                            "flashPlan": code["flashPlan"],
                            "linkConnected": lfast["connected"],
                            "linkEnabled": lfast["enabled"],
                            "actualSampleHz": lfast["actualSampleHz"],
                            "linkStatus": lfast["statusSummary"],
                            "linkConnection": lf["connection"],
                            "txpdoValues": lfast["txpdoValues"],
                            "rxpdoValues": lfast["rxpdoValues"],
                            "workflows": lfast["workflows"],
                            "diagnostics": lfast["diagnostics"],
                            "logs": lfast["logs"],
                            "scopeSampleRows": scope_rows,
                            "scopeChannelCount": sc["channels"].as_array().map_or(0, Vec::len),
                            "sdoCount": lf["sdoEntries"].as_array().map_or(0, Vec::len)
                        })
                    }
                };
                let _ = reply_tx.send(out);
            }
        });
    }

    // Dedicated 60 FPS (`16 ms`) incremental oscilloscope sample stream (`scope.poll_samples`)
    {
        let scope_ctx = ctx.clone();
        let scope_busy = Rc::new(RefCell::new(false));
        let _ = set_interval(Duration::from_millis(16), move || {
            if scope_ctx.booting.get_untracked() || *scope_busy.borrow() {
                return;
            }
            let cur_ws = scope_ctx.active_workspace.get_untracked();
            let in_dock_ws = scope_ctx.workbench.get_untracked()["workspaces"]
                .as_array()
                .and_then(|arr| arr.iter().find(|w| w["id"].as_str() == Some(&cur_ws)))
                .is_some_and(|w| w["kind"].as_str() == Some("dock_area"));
            if !in_dock_ws {
                return;
            }
            let since_seq = scope_ctx.scope_buf.borrow().seq;
            *scope_busy.borrow_mut() = true;
            let busy_flag = Rc::clone(&scope_busy);
            let bg_orch = Arc::clone(&scope_ctx.orch);
            let c = scope_ctx.clone();
            spawn(async move {
                let res = blocking(move || {
                    bg_orch.try_call_nonblocking(
                        "rtscope",
                        "scope.poll_samples",
                        json!({"sinceSeq": since_seq}),
                    )
                })
                .await;
                *busy_flag.borrow_mut() = false;
                if let Ok(Some(delta)) = res
                    && c.scope_buf.borrow_mut().ingest_delta(&delta)
                {
                    c.scope_gen.set(c.scope_gen.get_untracked().wrapping_add(1));
                }
            });
        });
    }

    // Background ~30 Hz telemetry & low-rate sparkline/stats sync loop
    {
        let poll_ctx = ctx.clone();
        let poll_busy = Rc::new(RefCell::new(false));
        let poll_tick = Rc::new(RefCell::new(0u32));
        let req_panel = cfg.initial_panel.clone();
        let _ = set_interval(Duration::from_millis(33), move || {
            if poll_ctx.booting.get_untracked() {
                if let Some(ref slot) = pending_boot
                    && let Ok(mut guard) = slot.try_lock()
                    && let Some(payload) = guard.take()
                {
                    poll_ctx.apply_rtcode_payload(payload.code_state);
                    poll_ctx.apply_rtlink_payload(payload.link_full, None);
                    poll_ctx.scope_frame.set(payload.scope_frame);
                    poll_ctx.booting.set(false);

                    if let Some(ref pid) = req_panel
                        && pid.starts_with("op::")
                    {
                        let p_owned = pid.clone();
                        let p_ctx = poll_ctx.clone();
                        let _ = set_timeout(Duration::from_millis(60), move || {
                            p_ctx.focus_or_open_dock_panel(None, &p_owned);
                        });
                    }
                }
                return;
            }

            if *poll_busy.borrow() {
                return;
            }
            let tick_n = {
                let mut t = poll_tick.borrow_mut();
                *t = t.wrapping_add(1);
                *t
            };
            let cur_ws = poll_ctx.active_workspace.get_untracked();
            let in_dock_ws = poll_ctx.workbench.get_untracked()["workspaces"]
                .as_array()
                .and_then(|arr| arr.iter().find(|w| w["id"].as_str() == Some(&cur_ws)))
                .is_some_and(|w| w["kind"].as_str() == Some("dock_area"));
            let prev_full_rev = poll_ctx.link_full.get_untracked()["fullRevision"]
                .as_u64()
                .unwrap_or(0);
            let poll_scope_summary = in_dock_ws && tick_n.is_multiple_of(5);

            *poll_busy.borrow_mut() = true;
            let busy_flag = Rc::clone(&poll_busy);
            let bg_orch = Arc::clone(&poll_ctx.orch);
            let c = poll_ctx.clone();

            spawn(async move {
                let res = blocking(move || {
                    let fast = bg_orch.try_call_nonblocking("rtlink", "state.fast", json!({}));
                    let need_full = fast
                        .as_ref()
                        .and_then(|f| f["fullRevision"].as_u64())
                        .is_some_and(|r| prev_full_rev == 0 || r != prev_full_rev);
                    let full = if need_full {
                        bg_orch.try_call_nonblocking("rtlink", "state.get", json!({}))
                    } else {
                        None
                    };
                    let scope = if poll_scope_summary {
                        bg_orch.try_call_nonblocking("rtscope", "scope.frame", json!({}))
                    } else {
                        None
                    };
                    (fast, full, scope)
                })
                .await;
                *busy_flag.borrow_mut() = false;
                if let Ok((fast, full, scope)) = res {
                    if let Some(fl) = full {
                        c.apply_rtlink_payload(fl, None);
                    } else if let Some(f) = fast
                        && c.link_fast.get_untracked() != f
                    {
                        c.link_fast.set(f);
                    }
                    if let Some(sc) = scope
                        && c.scope_frame.get_untracked() != sc
                    {
                        c.scope_frame.set(sc);
                    }
                }
            });
        });
    }

    let root_ctx = ctx.clone();
    let close_ctx = ctx.clone();
    let mut q_opts = QuitRequestOptions::default();
    q_opts.main_window_close = true;
    desktop::set_quit_request_options(q_opts);
    desktop::on_quit_request(move || {
        let dirty = close_ctx.code_state.get_untracked()["dirty"].as_bool() == Some(true);
        if dirty {
            desktop::cancel_quit_request();
            close_ctx.show_exit_modal.set(true);
        } else {
            close_ctx.shutdown_and_quit();
        }
    });

    let make_shell = move || {
        let rc = root_ctx.clone();
        dynamic(move || {
            if rc.booting.get() {
                return render_boot_splash();
            }
            render_workbench(&rc)
        })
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
            .attributes(attrs)
            .on_close_press(move |_| {
                let dirty = close_w.code_state.get_untracked()["dirty"].as_bool() == Some(true);
                if dirty {
                    close_w.show_exit_modal.set(true);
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

fn render_boot_splash() -> AnyElement {
    view()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .size_full()
        .gap_2()
        .bg(pal::APP_BG)
        .child(
            text("正在启动工作台…")
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_PRIMARY),
        )
        .into_element()
}

fn render_workbench(ctx: &StudioCtx) -> AnyElement {
    let c_top = ctx.clone();
    let c_rail = ctx.clone();
    let c_body = ctx.clone();
    let c_bar = ctx.clone();
    let c_toast = ctx.clone();
    let c_exit = ctx.clone();
    let c_tools = ctx.clone();
    let c_status = ctx.clone();

    view()
        .relative()
        .flex()
        .flex_col()
        .size_full()
        .font_family(pal::FONT_UI)
        .bg(pal::DOCK_CHROME_BG)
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
                                .child(dynamic(move || {
                                    let wb = c_body.workbench.get();
                                    let cur_id = c_body.active_workspace.get();
                                    let Some(ws_spec) = wb["workspaces"].as_array().and_then(|arr| {
                                        arr.iter()
                                            .find(|w| w["id"].as_str() == Some(&cur_id))
                                            .or_else(|| arr.first())
                                    }) else {
                                        return view().into_element();
                                    };
                                    render_workspace(&c_body, ws_spec)
                                })),
                        ),
                )
                .child(render_status_bar(&c_bar)),
        )
        .child(render_toast_overlay(&c_toast))
        .child(render_unsaved_exit_modal(&c_exit))
        .child(render_tools_settings_modal(&c_tools))
        .child(render_device_status_modal(&c_status))
        .into_element()
}

fn render_top_titlebar(ctx: &StudioCtx) -> AnyElement {
    let c_left = ctx.clone();
    let c_right = ctx.clone();

    title_bar()
        .w_full()
        .min_h(px(46.0))
        .h(px(46.0))
        .rounded_lg()
        .bg(pal::CARD_BG)
        .border_1()
        .border_color(pal::BORDER)
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .size_full()
                .px_3()
                .gap_3()
                .child(render_inline_menubar_and_title(&c_left))
                .child(render_right_toolbar_strip(&c_right)),
        )
        .into_element()
}

fn render_inline_menubar_and_title(ctx: &StudioCtx) -> AnyElement {
    let open_menu_id = signal(current_launch_config().initial_open_menu);
    let c_menus = ctx.clone();
    let c_title = ctx.clone();

    view()
        .flex()
        .flex_row()
        .items_center()
        .gap_2p5()
        .min_w(px(0.0))
        .window_drag(false)
        .child(dynamic(move || {
            let wb = c_menus.workbench.get();
            let topbar = &wb["topbar"];
            let menus = topbar["menus"].as_array().cloned().unwrap_or_default();
            let ws_proj_path = topbar["workspaceProjectsPath"]
                .as_str()
                .unwrap_or("$code/workspaceProjects")
                .to_owned();

            let mut menubar = view()
                .flex()
                .flex_row()
                .items_center()
                .gap_0p5()
                .window_drag(false);

            for menu_spec in menus {
                let mid = menu_spec["id"]
                    .as_str()
                    .or_else(|| menu_spec["title"].as_str())
                    .unwrap_or("menu")
                    .to_owned();
                let mtitle = menu_spec["title"].as_str().unwrap_or(&mid).to_owned();
                let mkind = menu_spec["kind"].as_str().unwrap_or("items").to_owned();
                let mitems = menu_spec["items"].as_array().cloned().unwrap_or_default();
                let inc_projects = menu_spec["includeWorkspaceProjects"]
                    .as_bool()
                    .unwrap_or(false);

                let mid_open = mid.clone();
                let mid_chg = mid.clone();
                let c_pop = c_menus.clone();
                let proj_path_cp = ws_proj_path.clone();

                menubar = menubar.child(
                    popover()
                        .open(move || open_menu_id.get().as_deref() == Some(mid_open.as_str()))
                        .placement(Placement::Bottom)
                        .align(Align::Start)
                        .offset(px(4.0))
                        .on_open_change(move |ev: &PopoverEvent| {
                            if let PopoverEvent::OpenChange(next, _) = ev {
                                if *next {
                                    open_menu_id.set(Some(mid_chg.clone()));
                                } else if open_menu_id.get_untracked().as_deref()
                                    == Some(mid_chg.as_str())
                                {
                                    open_menu_id.set(None);
                                }
                            }
                        })
                        .trigger(
                            view()
                                .focusable(true)
                                .role(AccessibilityRole::Button)
                                .flex()
                                .items_center()
                                .h(px(28.0))
                                .px_2p5()
                                .rounded_md()
                                .cursor(Cursor::Pointer)
                                .hover(|h| h.bg(pal::HOVER_SURFACE))
                                .child(
                                    text(mtitle)
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(pal::TEXT_PRIMARY),
                                ),
                        )
                        .child(if mkind == "window_menu" {
                            render_window_menu_popover(&c_pop, move || open_menu_id.set(None))
                        } else {
                            render_declarative_menu_popover_reactive(
                                &c_pop,
                                &mitems,
                                if inc_projects {
                                    Some(proj_path_cp)
                                } else {
                                    None
                                },
                                open_menu_id,
                            )
                        }),
                );
            }
            menubar.into_element()
        }))
        .child(view().w(px(1.0)).h(px(18.0)).bg(pal::BORDER))
        .child(dynamic(move || {
            let wb = c_title.workbench.get();
            let topbar = &wb["topbar"];
            let st = c_title.code_state.get();
            let lf = c_title.link_full.get_untracked();
            let lfast = c_title.link_fast.get_untracked();
            let sc = c_title.scope_frame.get_untracked();
            let ui = c_title.ui_state.get_untracked();
            let dc = DataContext {
                code: &st,
                link_full: &lf,
                link_fast: &lfast,
                scope: &sc,
                ui: &ui,
                aliases: &wb["aliases"],
            };
            let label_tpl = topbar["projectLabel"]
                .as_str()
                .unwrap_or("{{$code/projectName}}");
            let disp_title = dc.interpolate(label_tpl);
            let dirty = topbar["dirtyPath"]
                .as_str()
                .is_some_and(|p| dc.resolve(p).as_bool() == Some(true));
            let c_qsave = c_title.clone();

            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .window_drag(false)
                .child(
                    text(disp_title)
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .when(dirty, |r| {
                    r.child(action_btn(
                        "保存",
                        None,
                        BtnTone::Primary,
                        false,
                        move || c_qsave.save_project(false),
                    ))
                })
                .into_element()
        }))
        .into_element()
}

fn render_declarative_menu_popover_reactive(
    ctx: &StudioCtx,
    items: &[Value],
    ws_projects_path: Option<String>,
    open_sig: Signal<Option<String>>,
) -> AnyElement {
    let c = ctx.clone();
    let items_vec = items.to_vec();
    dynamic(move || {
        let st = c.code_state.get();
        let wb = c.workbench.get_untracked();
        let lf = c.link_full.get_untracked();
        let lfast = c.link_fast.get_untracked();
        let sc = c.scope_frame.get_untracked();
        let ui = c.ui_state.get_untracked();
        let dc = DataContext {
            code: &st,
            link_full: &lf,
            link_fast: &lfast,
            scope: &sc,
            ui: &ui,
            aliases: &wb["aliases"],
        };
        let ws_projects = ws_projects_path
            .as_deref()
            .and_then(|p| dc.resolve(p).as_array().cloned())
            .unwrap_or_default();
        render_declarative_menu_popover(&c, &items_vec, &ws_projects, open_sig)
    })
    .into_element()
}

fn render_declarative_menu_popover(
    ctx: &StudioCtx,
    items: &[Value],
    ws_projects: &[Value],
    open_sig: Signal<Option<String>>,
) -> AnyElement {
    let mut col = view()
        .flex()
        .flex_col()
        .w(px(228.0))
        .p_1p5()
        .gap_0p5()
        .rounded_lg()
        .bg(pal::POPOVER_BG)
        .border_1()
        .border_color(pal::BORDER_STRONG);

    for item in items {
        if item["separator"].as_bool() == Some(true) {
            col = col.child(view().h(px(1.0)).my_1().bg(pal::BORDER));
            continue;
        }
        if let Some(hdr) = item["heading"].as_str() {
            col = col.child(
                view().px_2p5().py_1().child(
                    text(hdr.to_owned())
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_FAINT),
                ),
            );
            continue;
        }
        let lbl = item["label"].as_str().unwrap_or("").to_owned();
        let sc = item["shortcut"].as_str().unwrap_or("").to_owned();
        let on_clk = item["onClick"].clone();
        let c_act = ctx.clone();
        col = col.child(menu_row(&lbl, &sc, false, move || {
            open_sig.set(None);
            c_act.execute_action(&on_clk, Value::Null, None);
        }));
    }

    if !ws_projects.is_empty() {
        col = col
            .child(view().h(px(1.0)).my_1().bg(pal::BORDER))
            .child(
                view().px_2p5().py_1().child(
                    text("工作区工程")
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_FAINT),
                ),
            );
        let cur_name = ctx.code_state.get_untracked()["projectName"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        let mut proj_list = view().flex().flex_col();
        for p in ws_projects {
            let stem = p["value"].as_str().unwrap_or("").to_owned();
            let note = p["note"].as_str().unwrap_or("").to_owned();
            let is_cur = stem == cur_name;
            let c_sw = ctx.clone();
            let s_cp = stem.clone();
            proj_list = proj_list.child(menu_row(&stem, &note, is_cur, move || {
                open_sig.set(None);
                c_sw.call_rtcode(
                    "project.mutate",
                    json!({"op": "open_workspace_project", "stem": s_cp}),
                    None,
                );
            }));
        }
        col = col.child(scroll().max_h(px(180.0)).child(proj_list));
    }

    col.into_element()
}

fn render_window_menu_popover(
    ctx: &StudioCtx,
    on_close: impl Fn() + Clone + 'static,
) -> AnyElement {
    let c = ctx.clone();
    dynamic(move || {
        let wb = c.workbench.get();
        let ws_id = c.active_workspace.get();
        let layouts = c.dock_layouts.get();
        let ws_spec = wb["workspaces"]
            .as_array()
            .and_then(|arr| arr.iter().find(|w| w["id"].as_str() == Some(&ws_id)));

        let mut col = view()
            .app_class("shadow-lg")
            .flex()
            .flex_col()
            .w(px(228.0))
            .p_1p5()
            .gap_0p5()
            .rounded_lg()
            .bg(pal::POPOVER_BG)
            .border_1()
            .border_color(pal::BORDER_STRONG);

        let is_dock = ws_spec.is_some_and(|w| w["kind"].as_str() == Some("dock_area"));
        if !is_dock {
            let target_dock_ws = wb["workspaces"]
                .as_array()
                .and_then(|arr| {
                    arr.iter()
                        .find(|w| w["kind"].as_str() == Some("dock_area"))
                })
                .and_then(|w| w["id"].as_str())
                .unwrap_or("operate")
                .to_owned();
            let c_go = c.clone();
            let cls = on_close.clone();
            col = col
                .child(
                    view().px_2p5().py_1p5().child(
                        text("配置视图为固定布局")
                            .text_xs()
                            .text_color(pal::TEXT_FAINT),
                    ),
                )
                .child(view().h(px(1.0)).my_1().bg(pal::BORDER))
                .child(menu_row("切换到运行视图", "", false, move || {
                    cls();
                    c_go.active_workspace.set(target_dock_ws.clone());
                }));
            return col.into_element();
        }

        let ws_spec = ws_spec.unwrap();
        let cur_layout = layouts.get(&ws_id);
        let panels = ws_spec["panels"].as_array().cloned().unwrap_or_default();
        let presets = ws_spec["presets"].as_array().cloned().unwrap_or_default();
        let area_ref = c.dock_ref.clone();

        if ws_id == "operate" {
            let c_new = c.clone();
            let cls_new = on_close.clone();
            col = col
                .child(menu_row("+ 新建示波器窗口", "", false, move || {
                    cls_new();
                    let _ = c_new.spawn_new_scope_panel();
                }))
                .child(view().h(px(1.0)).my_1().bg(pal::BORDER));
        }

        for p in panels {
            let pid = p["id"].as_str().unwrap_or("").to_owned();
            let ptitle = p["title"].as_str().unwrap_or(&pid).to_owned();
            let closable = p["closable"].as_bool().unwrap_or(true);
            let shown = cur_layout.is_some_and(|l| layout_has_panel(l, &pid));
            let c_op = c.clone();
            let area_t = area_ref.clone();
            let pid_click = pid;

            col = col.child(menu_row(
                &ptitle,
                if shown { "✓" } else { "" },
                shown,
                move || {
                    if shown && closable {
                        if let Some(api) = area_t.api::<DockAreaApi>() {
                            api.close_panel(PanelId::new(pid_click.clone()));
                        }
                    } else {
                        c_op.focus_or_open_dock_panel(None, &pid_click);
                    }
                },
            ));
        }

        if let Some(l) = cur_layout {
            for dyn_pid in collect_layout_panels(l) {
                if let Some(num_str) = dyn_pid.strip_prefix("op::scope:") {
                    let ptitle = format!("示波器 {num_str}");
                    let area_t = area_ref.clone();
                    let pid_click = dyn_pid;
                    col = col.child(menu_row(&ptitle, "✓", true, move || {
                        if let Some(api) = area_t.api::<DockAreaApi>() {
                            api.close_panel(PanelId::new(pid_click.clone()));
                        }
                    }));
                }
            }
        }

        if !presets.is_empty() {
            col = col.child(view().h(px(1.0)).my_1().bg(pal::BORDER));
            for pr in presets {
                let pr_id = pr["id"].as_str().unwrap_or("").to_owned();
                let pr_title = pr["title"].as_str().unwrap_or(&pr_id).to_owned();
                let c_pr = c.clone();
                let ws_cp = ws_id.clone();
                let cls = on_close.clone();
                col = col.child(menu_row(&pr_title, "", false, move || {
                    cls();
                    c_pr.apply_dock_preset(&ws_cp, &pr_id);
                }));
            }
        }

        col.into_element()
    })
    .into_element()
}

fn render_activity_rail(ctx: &StudioCtx) -> AnyElement {
    let c = ctx.clone();

    // NSH Gallery `Tool palette` (`ToolbarDemo.tsx` -> `Palette()`):
    // Vertical tool track (`p-[3px]`, `gap-[2px]`, `rounded-[10px]`, `border-control`, `bg-card`, `shadow-2xs`),
    // persistent `tabs(Axis::Vertical)` so `finish.on` (`TOOL_ON_BG`) springs vertically between workspaces.
    view()
        .flex()
        .flex_col()
        .items_center()
        .justify_start()
        .w(px(38.0))
        .h_full()
        .p(px(3.0))
        .flex_shrink_0()
        .rounded(px(10.0))
        .bg(pal::CARD_BG)
        .border_1()
        .border_color(pal::CONTROL_BORDER)
        .app_class("shadow-2xs")
        .child(
            view()
                .flex()
                .flex_col()
                .items_center()
                .w_full()
                .gap(px(2.0))
                .child(dynamic(move || {
                    // Only rebuilds if the `.rtstudio.json` workbench definition itself is swapped!
                    let wb = c.workbench.get();
                    let workspaces = wb["workspaces"].as_array().cloned().unwrap_or_default();
                    let aliases = wb["aliases"].clone();

                    let mut palette_tabs = tabs()
                        .orientation(Some(Axis::Vertical))
                        .relative()
                        .flex()
                        .flex_col()
                        .items_center()
                        .w_full()
                        .gap(px(2.0))
                        .indicator_class("inset-x-0 rounded-[7px] shadow-2xs")
                        .indicator_style(|s| {
                            s.bg(pal::TOOL_ON_BG)
                                .border_1()
                                .border_color(pal::TOOL_ON_BORDER)
                        });

                    for ws in workspaces {
                        let ws_id = ws["id"].as_str().unwrap_or("").to_owned();
                        let ws_icon = ws["icon"].as_str().unwrap_or(&ws_id).to_owned();
                        let err_path = ws["errorCountPath"].as_str().map(str::to_owned);
                        let act_path = ws["activeDotPath"].as_str().map(str::to_owned);

                        let id_sel = ws_id.clone();
                        let id_hov = ws_id.clone();
                        let id_ico = ws_id.clone();
                        let id_sw = ws_id;
                        let ws_sig_sel = c.active_workspace;
                        let ws_sig_hov = c.active_workspace;
                        let ws_sig_ico = c.active_workspace;
                        let c_sw = c.clone();
                        let c_dot = c.clone();
                        let al_dot = aliases.clone();

                        palette_tabs = palette_tabs.child(
                            tab()
                                .selected(move || ws_sig_sel.get() == id_sel)
                                .app_class("transition-transform duration-150 ease-out active:scale-[0.90]")
                                .relative()
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(30.0))
                                .rounded(px(7.0))
                                .cursor(Cursor::Pointer)
                                .hover(|h| {
                                    h.bg(move || {
                                        if ws_sig_hov.get() == id_hov {
                                            pal::HOVER_CLEAR
                                        } else {
                                            pal::HOVER_WHISPER
                                        }
                                    })
                                })
                                .on_press(move || c_sw.active_workspace.set(id_sw.clone()))
                                .child(animated_tab_icon(&ws_icon, 16.0, move || {
                                    ws_sig_ico.get() == id_ico
                                }))
                                .when(err_path.is_some() || act_path.is_some(), |t| {
                                    t.child(dynamic(move || {
                                        let err_dot = err_path.as_deref().is_some_and(|p| {
                                            let code = c_dot.code_state.get();
                                            let fast = c_dot.link_fast.get_untracked();
                                            let lf = c_dot.link_full.get_untracked();
                                            let sc = c_dot.scope_frame.get_untracked();
                                            let ui = c_dot.ui_state.get_untracked();
                                            let dc = DataContext {
                                                code: &code,
                                                link_full: &lf,
                                                link_fast: &fast,
                                                scope: &sc,
                                                ui: &ui,
                                                aliases: &al_dot,
                                            };
                                            dc.resolve(p).as_u64().unwrap_or(0) > 0
                                        });
                                        let act_dot = act_path.as_deref().is_some_and(|p| {
                                            let fast = c_dot.link_fast.get();
                                            let code = c_dot.code_state.get_untracked();
                                            let lf = c_dot.link_full.get_untracked();
                                            let sc = c_dot.scope_frame.get_untracked();
                                            let ui = c_dot.ui_state.get_untracked();
                                            let dc = DataContext {
                                                code: &code,
                                                link_full: &lf,
                                                link_fast: &fast,
                                                scope: &sc,
                                                ui: &ui,
                                                aliases: &al_dot,
                                            };
                                            dc.resolve(p).as_bool() == Some(true)
                                        });
                                        if err_dot || act_dot {
                                            view()
                                                .pointer_events(PointerEvents::None)
                                                .absolute()
                                                .top(px(3.5))
                                                .right(px(3.5))
                                                .size(px(5.5))
                                                .rounded_full()
                                                .bg(if err_dot { pal::DANGER } else { pal::SUCCESS })
                                                .into_element()
                                        } else {
                                            view().into_element()
                                        }
                                    }))
                                }),
                        );
                    }

                    palette_tabs.into_element()
                })),
        )
        .into_element()
}

fn render_right_toolbar_strip(ctx: &StudioCtx) -> AnyElement {
    let init_notif_open = matches!(
        current_launch_config().initial_open_menu.as_deref(),
        Some("notifications" | "demo-notifications")
    );
    let notif_pop = signal(init_notif_open);
    let cmd_search_sig = signal(String::new());
    let cmd_pop_open = signal(false);
    on_key_with("mod+k", KeyOptions::default(), move |_| {
        cmd_search_sig.set(String::new());
        cmd_pop_open.set(!cmd_pop_open.get_untracked());
    });
    let c_cmd_list = ctx.clone();
    let c_cmd_pick = ctx.clone();
    let c_conn = ctx.clone();
    let c_notif = ctx.clone();

    view()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .window_drag(false)
        .child(command_search_box(
            cmd_search_sig,
            "搜索命令或页面…",
            196.0,
            Some("Ctrl+K"),
            Some(cmd_pop_open),
            move || {
                let mut entries = Vec::new();
                let wb = c_cmd_list.workbench.get();
                if let Some(wss) = wb["workspaces"].as_array() {
                    for ws in wss {
                        let ws_id = ws["id"].as_str().unwrap_or("");
                        let ws_title = ws["title"].as_str().unwrap_or(ws_id);
                        if let Some(secs) = ws["sections"].as_array() {
                            for sec in secs {
                                let sec_t = sec["title"].as_str().unwrap_or(ws_title);
                                if let Some(pages) = sec["pages"].as_array() {
                                    for pg in pages {
                                        if let (Some(pid), Some(pt)) =
                                            (pg["id"].as_str(), pg["title"].as_str())
                                        {
                                            entries.push(CommandSearchEntry {
                                                id: format!("page:{ws_id}:{pid}"),
                                                label: pt.to_owned(),
                                                group: format!("{ws_title} · {sec_t}"),
                                                icon: Some("sliders"),
                                                hint: String::new(),
                                                keywords: vec![
                                                    pid.to_owned(),
                                                    sec_t.to_owned(),
                                                    ws_title.to_owned(),
                                                ],
                                                disabled: false,
                                                checked: false,
                                            });
                                        }
                                    }
                                }
                            }
                        }
                        if let Some(panels) = ws["panels"].as_array() {
                            for pn in panels {
                                if let (Some(pid), Some(pt)) =
                                    (pn["id"].as_str(), pn["title"].as_str())
                                {
                                    entries.push(CommandSearchEntry {
                                        id: format!("panel:{ws_id}:{pid}"),
                                        label: format!("打开面板 · {pt}"),
                                        group: "视图与面板".into(),
                                        icon: Some("window-panels"),
                                        hint: String::new(),
                                        keywords: vec![pid.to_owned(), pt.to_owned()],
                                        disabled: false,
                                        checked: false,
                                    });
                                }
                            }
                        }
                    }
                }
                entries.extend([
                    CommandSearchEntry {
                        id: "act:new_scope".into(),
                        label: "新建示波器窗口".into(),
                        group: "视图与面板".into(),
                        icon: Some("plus"),
                        hint: String::new(),
                        keywords: vec!["scope".into(), "oscilloscope".into(), "示波器".into()],
                        disabled: false,
                        checked: false,
                    },
                    CommandSearchEntry {
                        id: "act:save".into(),
                        label: "保存工程并生成固件配置".into(),
                        group: "工程与设备".into(),
                        icon: Some("save"),
                        hint: "Ctrl+S".into(),
                        keywords: vec!["save".into(), "project".into()],
                        disabled: false,
                        checked: false,
                    },
                    CommandSearchEntry {
                        id: "act:connect".into(),
                        label: "连接 / 断开关节".into(),
                        group: "工程与设备".into(),
                        icon: Some("connection"),
                        hint: String::new(),
                        keywords: vec!["jlink".into(), "connect".into()],
                        disabled: false,
                        checked: false,
                    },
                    CommandSearchEntry {
                        id: "act:theme_dark".into(),
                        label: "切换深色主题".into(),
                        group: "外观".into(),
                        icon: Some("moon"),
                        hint: String::new(),
                        keywords: vec!["dark".into(), "theme".into()],
                        disabled: false,
                        checked: c_cmd_list.appearance_pref.get() == Appearance::Dark,
                    },
                    CommandSearchEntry {
                        id: "act:theme_light".into(),
                        label: "切换浅色主题".into(),
                        group: "外观".into(),
                        icon: Some("sun"),
                        hint: String::new(),
                        keywords: vec!["light".into(), "theme".into()],
                        disabled: false,
                        checked: c_cmd_list.appearance_pref.get() == Appearance::Light,
                    },
                ]);
                entries
            },
            move |picked| {
                cmd_search_sig.set(String::new());
                if let Some(rest) = picked.strip_prefix("page:") {
                    if let Some((ws, pg)) = rest.split_once(':') {
                        c_cmd_pick.navigate_page(Some(ws), pg);
                    }
                } else if let Some(rest) = picked.strip_prefix("panel:") {
                    if let Some((ws, pn)) = rest.split_once(':') {
                        c_cmd_pick.focus_or_open_dock_panel(Some(ws), pn);
                    }
                } else {
                    match picked.as_str() {
                        "act:new_scope" => {
                            c_cmd_pick.execute_action(
                                &json!({"action": "new_scope_panel"}),
                                Value::Null,
                                None,
                            );
                        }
                        "act:save" => {
                            c_cmd_pick.execute_action(
                                &json!({"action": "project_save"}),
                                Value::Null,
                                None,
                            );
                        }
                        "act:connect" => {
                            c_cmd_pick.call_rtlink("conn.toggle", json!({}), None);
                        }
                        "act:theme_dark" => {
                            c_cmd_pick.appearance_pref.set(Appearance::Dark);
                            set_color_scheme(Appearance::Dark);
                        }
                        "act:theme_light" => {
                            c_cmd_pick.appearance_pref.set(Appearance::Light);
                            set_color_scheme(Appearance::Light);
                        }
                        _ => {}
                    }
                }
            },
        ))
        .child(dynamic(move || {
            // Rebuilds ONLY if `.rtstudio.json` workbench spec changes, keeping NSH `Tabs` mounted for smooth spring motion!
            let wb = c_conn.workbench.get();
            let topbar = wb["topbar"].clone();
            let aliases = wb["aliases"].clone();
            let conn_path = topbar["connectButton"]["connectedPath"]
                .as_str()
                .map(str::to_owned);

            let c_chk = c_conn.clone();
            let al_chk = aliases.clone();
            let cp_chk = conn_path.clone();
            let is_connected_memo = computed(move || {
                cp_chk.as_deref().is_some_and(|p| {
                    let fast = c_chk.link_fast.get();
                    let code = c_chk.code_state.get_untracked();
                    let lf = c_chk.link_full.get_untracked();
                    let sc = c_chk.scope_frame.get_untracked();
                    let ui = c_chk.ui_state.get_untracked();
                    let dc = DataContext {
                        code: &code,
                        link_full: &lf,
                        link_fast: &fast,
                        scope: &sc,
                        ui: &ui,
                        aliases: &al_chk,
                    };
                    dc.resolve(p).as_bool() == Some(true)
                })
            });

            let mut row = view().flex().flex_row().items_center().gap_1p5();

            if let Some(tr_spec) = topbar.get("transport").filter(|v| v.is_object()) {
                let val_path = tr_spec["valuePath"].as_str().unwrap_or("").to_owned();
                let opts = tr_spec["options"].as_array().cloned().unwrap_or_default();
                let pairs: Vec<(&str, &str)> = opts
                    .iter()
                    .filter_map(|o| Some((o["value"].as_str()?, o["label"].as_str()?)))
                    .collect();
                let on_chg = tr_spec["onChange"].clone();
                let c_cur = c_conn.clone();
                let al_cur = aliases.clone();
                let tr_memo = computed(move || {
                    let fast = c_cur.link_fast.get();
                    let code = c_cur.code_state.get_untracked();
                    let lf = c_cur.link_full.get_untracked();
                    let sc = c_cur.scope_frame.get_untracked();
                    let ui = c_cur.ui_state.get_untracked();
                    let dc = DataContext {
                        code: &code,
                        link_full: &lf,
                        link_fast: &fast,
                        scope: &sc,
                        ui: &ui,
                        aliases: &al_cur,
                    };
                    dc.resolve(&val_path)
                        .as_str()
                        .unwrap_or_default()
                        .to_owned()
                });
                let c_tr = c_conn.clone();
                row = row.child(tabs_bar_reactive(
                    move || tr_memo.get(),
                    &pairs,
                    false,
                    false,
                    move |next| {
                        if is_connected_memo.get_untracked() {
                            c_tr.push_toast(
                                "warning",
                                "请先断开设备连接",
                                "断开后可切换通信方式",
                            );
                        } else {
                            c_tr.execute_action(&on_chg, json!(next), None);
                        }
                    },
                ));
            }

            if let Some(cb_spec) = topbar.get("connectButton").filter(|v| v.is_object()).cloned() {
                let c_btn = c_conn.clone();
                row = row.child(dynamic(move || {
                    let connected = is_connected_memo.get();
                    let lbl = if connected {
                        cb_spec["disconnectLabel"].as_str().unwrap_or("断开")
                    } else {
                        cb_spec["connectLabel"].as_str().unwrap_or("连接")
                    };
                    let on_clk = cb_spec["onClick"].clone();
                    let c_tg = c_btn.clone();
                    action_btn(
                        lbl,
                        Some(if connected { "unlink" } else { "connection" }),
                        if connected {
                            BtnTone::Danger
                        } else {
                            BtnTone::Primary
                        },
                        false,
                        move || {
                            c_tg.execute_action(&on_clk, Value::Null, None);
                        },
                    )
                }));
            }

            if let Some(sb_spec) = topbar.get("settingsButton").filter(|v| v.is_object()) {
                let lbl = sb_spec["label"].as_str().unwrap_or("连接设置");
                let icon = sb_spec["icon"].as_str().unwrap_or("settings");
                let on_clk = sb_spec["onClick"].clone();
                let c_sb = c_conn.clone();
                row = row.child(action_btn(
                    lbl,
                    Some(icon),
                    BtnTone::Outline,
                    false,
                    move || {
                        c_sb.execute_action(&on_clk, Value::Null, None);
                    },
                ));
            }

            row.into_element()
        }))
        .child(view().w(px(1.0)).h(px(18.0)).bg(pal::BORDER))
        .child({
            let win_pop = signal(false);
            let c_win = c_notif.clone();
            popover()
                .open(move || win_pop.get())
                .placement(Placement::Bottom)
                .align(Align::End)
                .offset(px(6.0))
                .on_open_change(move |ev: &PopoverEvent| {
                    if let PopoverEvent::OpenChange(next, _) = ev {
                        win_pop.set(*next);
                    }
                })
                .trigger(
                    view()
                        .focusable(true)
                        .role(AccessibilityRole::Button)
                        .app_class("transition duration-150 ease-out active:scale-90")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(28.0))
                        .rounded(px(7.0))
                        .cursor(Cursor::Pointer)
                        .hover(|h| h.bg(pal::HOVER_SURFACE))
                        .child(icon_svg("window-panels", 15.0).text_color(pal::TEXT_SECONDARY)),
                )
                .child(render_window_menu_popover(&c_win, move || win_pop.set(false)))
        })
        .child({
            let unread_for_open = c_notif.unread_count;
            let unread_sig = c_notif.unread_count;
            popover()
                .open(move || notif_pop.get())
                .placement(Placement::Bottom)
                .align(Align::End)
                .offset(px(6.0))
                .on_open_change(move |ev: &PopoverEvent| {
                    if let PopoverEvent::OpenChange(next, _) = ev {
                        if *next {
                            unread_for_open.set(0);
                        }
                        notif_pop.set(*next);
                    }
                })
                .trigger(
                    view()
                        .focusable(true)
                        .role(AccessibilityRole::Button)
                        .app_class("transition duration-150 ease-out active:scale-90")
                        .relative()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(28.0))
                        .rounded(px(7.0))
                        .cursor(Cursor::Pointer)
                        .hover(|h| h.bg(pal::HOVER_SURFACE))
                        .child(icon_svg("bell", 14.5).text_color(pal::TEXT_SECONDARY))
                        .child(dynamic(move || {
                            let unread = unread_sig.get();
                            if unread > 0 {
                                let badge_txt = if unread > 9 {
                                    "9+".to_owned()
                                } else {
                                    unread.to_string()
                                };
                                view()
                                    .pointer_events(PointerEvents::None)
                                    .absolute()
                                    .top(px(1.0))
                                    .right(px(1.0))
                                    .min_w(px(14.5))
                                    .h(px(14.5))
                                    .px_1()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .bg(pal::PRIMARY)
                                    .border_1()
                                    .border_color(pal::PRIMARY_BORDER)
                                    .child(
                                        text(badge_txt)
                                            .app_class("tabular-nums")
                                            .text_size(px(9.5))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(pal::PRIMARY_FG),
                                    )
                                    .into_element()
                            } else {
                                view().into_element()
                            }
                        })),
                )
                .child(dynamic(move || {
                    // NSH Gallery `popoverLook` + `<Row first={i === 0}>` Notification Center
                    let list = c_notif.notifications.get();
                    let count = list.len();
                    let c_clr = c_notif.clone();

                    let header = view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .px_3p5()
                        .py_2p5()
                        .border_b_1()
                        .border_color(pal::BORDER)
                        .child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    text("通知")
                                        .text_size(px(13.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(pal::TEXT_PRIMARY),
                                )
                                .when(count > 0, |r| {
                                    r.child(
                                        view()
                                            .min_w(px(18.0))
                                            .h(px(16.0))
                                            .px(px(5.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .rounded_full()
                                            .bg(pal::CARD_SUBTLE)
                                            .border_1()
                                            .border_color(pal::BORDER)
                                            .child(
                                                text(count.to_string())
                                                    .app_class("tabular-nums")
                                                    .text_size(px(10.0))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(pal::TEXT_MUTED),
                                            ),
                                    )
                                }),
                        )
                        .when(count > 0, |r| {
                            r.child(
                                button()
                                    .app_class("transition duration-150 ease-out active:scale-95")
                                    .h(px(22.0))
                                    .px_2()
                                    .rounded(px(6.0))
                                    .flex()
                                    .items_center()
                                    .cursor(Cursor::Pointer)
                                    .hover(|h| h.bg(pal::HOVER_SURFACE))
                                    .on_press(move || {
                                        c_clr.clear_notifications();
                                        c_clr.dismiss_all_toasts();
                                    })
                                    .child(
                                        text("清空")
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(pal::TEXT_MUTED),
                                    ),
                            )
                        });

                    let body = if list.is_empty() {
                        view()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .py_7()
                            .px_4()
                            .gap_1p5()
                            .child(icon_svg("bell", 18.0).text_color(pal::TEXT_FAINT))
                            .child(
                                text("暂无通知")
                                    .text_size(px(12.5))
                                    .text_color(pal::TEXT_MUTED),
                            )
                            .into_element()
                    } else {
                        let mut rows = view().flex().flex_col().w_full();
                        for (idx, n) in list.iter().take(20).enumerate() {
                            let (ic_name, ic_col) = toast_kind_icon_and_color(&n.tone);
                            let nid = n.id;
                            let c_rm = c_notif.clone();
                            let age = n.age_label();

                            rows = rows.child(
                                view()
                                    .flex()
                                    .flex_row()
                                    .items_start()
                                    .gap_2p5()
                                    .px_3p5()
                                    .py_2p5()
                                    .when(idx > 0, |r| {
                                        r.border_t_1().border_color(pal::BORDER)
                                    })
                                    .hover(|h| h.bg(pal::CARD_SUBTLE))
                                    .child(
                                        view()
                                            .mt(px(1.5))
                                            .flex_shrink_0()
                                            .child(icon_svg(ic_name, 16.0).text_color(ic_col)),
                                    )
                                    .child(
                                        view()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
                                            .child(
                                                view()
                                                    .flex()
                                                    .flex_row()
                                                    .items_baseline()
                                                    .justify_between()
                                                    .gap_2()
                                                    .child(
                                                        text(n.title.clone())
                                                            .text_size(px(13.0))
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_color(pal::TEXT_PRIMARY),
                                                    )
                                                    .child(
                                                        text(age)
                                                            .app_class("tabular-nums")
                                                            .text_size(px(11.0))
                                                            .flex_shrink_0()
                                                            .text_color(pal::TEXT_FAINT),
                                                    ),
                                            )
                                            .when(!n.detail.is_empty(), |v| {
                                                v.child(
                                                    text(n.detail.clone())
                                                        .app_class("tabular-nums")
                                                        .text_size(px(12.0))
                                                        .text_color(pal::TEXT_MUTED),
                                                )
                                            }),
                                    )
                                    .child(
                                        button()
                                            .app_class(
                                                "transition duration-150 ease-out active:scale-90",
                                            )
                                            .size(px(22.0))
                                            .flex_shrink_0()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .rounded_full()
                                            .cursor(Cursor::Pointer)
                                            .hover(|h| h.bg(pal::HOVER_SURFACE))
                                            .on_press(move || c_rm.dismiss_notification(nid))
                                            .child(
                                                icon_svg("close", 12.5)
                                                    .text_color(pal::TEXT_MUTED),
                                            ),
                                    ),
                            );
                        }
                        scroll()
                            .w_full()
                            .max_h(px(320.0))
                            .child(rows)
                            .into_element()
                    };

                    view()
                        .w(px(344.0))
                        .rounded(px(10.0))
                        .overflow_hidden()
                        .bg(pal::POPOVER_BG)
                        .border_1()
                        .border_color(pal::CONTROL_BORDER)
                        .app_class("shadow-lg")
                        .child(header)
                        .child(body)
                        .into_element()
                }))
        })
        .into_element()
}

fn render_status_bar(ctx: &StudioCtx) -> AnyElement {
    let c = ctx.clone();
    dynamic(move || {
        let wb = c.workbench.get();
        let cur_ws = c.active_workspace.get();
        let job = c.active_job.get();
        let code = c.code_state.get();
        let fast = c.link_fast.get();
        let lf = c.link_full.get();
        let sc = c.scope_frame.get_untracked();
        let ui = c.ui_state.get_untracked();
        let dc = DataContext {
            code: &code,
            link_full: &lf,
            link_fast: &fast,
            scope: &sc,
            ui: &ui,
            aliases: &wb["aliases"],
        };

        let sb = &wb["statusBar"];
        let is_dock_ws = wb["workspaces"]
            .as_array()
            .and_then(|arr| arr.iter().find(|w| w["id"].as_str() == Some(&cur_ws)))
            .is_some_and(|w| w["kind"].as_str() == Some("dock_area"));

        let running_wf = fast["workflows"]
            .as_array()
            .and_then(|arr| arr.iter().find(|w| w["phase"].as_str() == Some("running")));

        let mut jump_page: Option<String> = None;
        let mut right_badge = String::new();

        // Tone: "neutral" | "accent" | "success" | "warning" | "danger"
        let (tone, head, summary) = if let Some(job_title) = job {
            let proj = dc
                .resolve(sb["projectNamePath"].as_str().unwrap_or("$code/projectName"))
                .as_str()
                .unwrap_or("")
                .to_owned();
            ("accent", job_title, proj)
        } else if let Some(wf) = running_wf {
            let wf_title = wf["title"].as_str().unwrap_or("进行中").to_owned();
            let pct = wf["progressPct"].as_u64().unwrap_or(0);
            right_badge = format!("{pct}%");
            ("success", wf_title, "进行中".to_owned())
        } else if !is_dock_ws {
            let errs = dc
                .resolve(
                    sb["errorsPath"]
                        .as_str()
                        .unwrap_or("$code/validation/totalErrors"),
                )
                .as_u64()
                .unwrap_or(0);
            let warns = dc
                .resolve(
                    sb["warningsPath"]
                        .as_str()
                        .unwrap_or("$code/validation/totalWarnings"),
                )
                .as_u64()
                .unwrap_or(0);
            let dirty = dc
                .resolve(sb["dirtyPath"].as_str().unwrap_or("$code/dirty"))
                .as_bool()
                == Some(true);
            let proj = dc
                .resolve(sb["projectNamePath"].as_str().unwrap_or("$code/projectName"))
                .as_str()
                .unwrap_or("")
                .to_owned();
            let mcu = dc
                .resolve(sb["mcuPath"].as_str().unwrap_or("$code/v3/board/mcu"))
                .as_str()
                .unwrap_or("")
                .to_owned();

            let mut parts: Vec<String> = Vec::new();
            let (t, h) = if errs > 0 {
                let first_err = dc
                    .resolve("$code/validation/firstErrorMessage")
                    .as_str()
                    .unwrap_or("")
                    .trim()
                    .to_owned();
                let err_pg = dc
                    .resolve("$code/validation/firstErrorPage")
                    .as_str()
                    .unwrap_or("overview")
                    .to_owned();
                jump_page = Some(err_pg);
                if !first_err.is_empty() {
                    if errs > 1 {
                        parts.push(format!("{first_err} (共 {errs} 项)"));
                    } else {
                        parts.push(first_err);
                    }
                } else {
                    parts.push(format!("{errs} 项需要修正"));
                }
                ("danger", "配置错误".to_owned())
            } else if warns > 0 {
                let first_w = dc
                    .resolve("$code/validation/firstWarningMessage")
                    .as_str()
                    .unwrap_or("")
                    .trim()
                    .to_owned();
                let warn_pg = dc
                    .resolve("$code/validation/firstWarningPage")
                    .as_str()
                    .unwrap_or("overview")
                    .to_owned();
                jump_page = Some(warn_pg);
                if !first_w.is_empty() {
                    parts.push(first_w);
                }
                ("warning", "配置警告".to_owned())
            } else if dirty {
                ("accent", "未保存".to_owned())
            } else {
                ("neutral", "就绪".to_owned())
            };

            if dirty && h != "未保存" {
                parts.push("未保存".into());
            }
            if !proj.is_empty() {
                parts.push(proj);
            }
            if !mcu.is_empty() {
                parts.push(mcu);
            }
            if let Some(last_bld) = dc.resolve("$code/lastBuildStatus").as_str()
                && !last_bld.is_empty()
                && errs == 0
            {
                parts.push(last_bld.to_owned());
            }
            (t, h, parts.join(" · "))
        } else {
            let st_sum = dc.resolve(
                sb["runtimeStatusPath"]
                    .as_str()
                    .unwrap_or("$link/statusSummary"),
            );
            let short_lbl = st_sum["shortLabel"]
                .as_str()
                .or_else(|| st_sum["label"].as_str())
                .unwrap_or("未连接")
                .to_owned();
            let raw_tone = st_sum["tone"].as_str().unwrap_or("neutral");
            let bar_tone = match raw_tone {
                "danger" => "danger",
                "warning" => "warning",
                "success" => "success",
                "info" => "accent",
                _ => "neutral",
            };
            let conn_sum = dc
                .resolve(
                    sb["connectionSummaryPath"]
                        .as_str()
                        .unwrap_or("$link/connectionSummary"),
                )
                .as_str()
                .unwrap_or("")
                .to_owned();
            let mut parts = Vec::new();
            if raw_tone == "danger"
                && let Some(full_lbl) = st_sum["label"].as_str()
                && full_lbl != short_lbl
            {
                parts.push(full_lbl.to_owned());
            }
            if !conn_sum.is_empty() {
                parts.push(conn_sum);
            }
            if dc.resolve("$code/dirty").as_bool() == Some(true) {
                parts.push("工程未保存".into());
            }
            let actual_hz = dc
                .resolve("$link/actualSampleHz")
                .as_f64()
                .unwrap_or(0.0);
            if dc.resolve("$link/connected").as_bool() == Some(true) {
                right_badge = if actual_hz >= 1000.0 {
                    format!("{:.2} KHz", actual_hz / 1000.0)
                } else {
                    format!("{:.0} Hz", actual_hz.max(0.0))
                };
            }
            (bar_tone, short_lbl, parts.join(" · "))
        };

        let (bg_c, border_c, head_c, sub_c) = match tone {
            "danger" => (
                AdaptiveColor::rgb(0xDC2626, 0xB91C1C),
                AdaptiveColor::rgb(0xB91C1C, 0xEF4444),
                AdaptiveColor::rgb(0xFFFFFF, 0xFFFFFF),
                AdaptiveColor::rgb(0xFEE2E2, 0xFECACA),
            ),
            "warning" => (
                AdaptiveColor::rgb(0xF59E0B, 0xB45309),
                AdaptiveColor::rgb(0xD97706, 0xF59E0B),
                AdaptiveColor::rgb(0x1C1917, 0xFFFBEB),
                AdaptiveColor::rgb(0x292524, 0xFEF3C7),
            ),
            "success" => (
                AdaptiveColor::rgb(0x16A34A, 0x15803D),
                AdaptiveColor::rgb(0x15803D, 0x22C55E),
                AdaptiveColor::rgb(0xFFFFFF, 0xFFFFFF),
                AdaptiveColor::rgb(0xDCFCE7, 0xDCFCE7),
            ),
            "accent" => (
                pal::PRIMARY,
                pal::PRIMARY_BORDER,
                pal::PRIMARY_FG,
                pal::PRIMARY_FG,
            ),
            _ => (
                pal::CARD_BG,
                pal::CONTROL_BORDER,
                pal::TEXT_SECONDARY,
                pal::TEXT_MUTED,
            ),
        };

        let c_jump = c.clone();
        let ws_for_jump = cur_ws.clone();
        let left_head = if let Some(dest) = jump_page {
            button()
                .flex()
                .flex_row()
                .items_center()
                .cursor(Cursor::Pointer)
                .on_press(move || {
                    c_jump.navigate_page(Some(&ws_for_jump), &dest);
                })
                .child(
                    text(format!("● {head}"))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(head_c),
                )
                .into_element()
        } else {
            text(format!("● {head}"))
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(head_c)
                .into_element()
        };

        view()
            .app_class("shadow-2xs transition-colors duration-150 ease-out")
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .h(px(28.0))
            .px_3()
            .gap_2p5()
            .flex_shrink_0()
            .rounded(px(10.0))
            .bg(bg_c)
            .border_1()
            .border_color(border_c)
            .overflow_hidden()
            .child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2p5()
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .child(left_head)
                    .when(!summary.is_empty(), |r| {
                        r.child(
                            text(summary)
                                .text_xs()
                                .text_color(sub_c)
                                .flex_1(),
                        )
                    }),
            )
            .when(!right_badge.is_empty(), |r| {
                r.child(
                    text(right_badge)
                        .text_xs()
                        .font_family(pal::FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(head_c),
                )
            })
            .into_element()
    })
    .into_element()
}

fn menu_row(
    label: &str,
    shortcut: &str,
    selected: bool,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    let lbl = label.to_owned();
    let sc = shortcut.to_owned();
    button()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .w_full()
        .px_2p5()
        .py_1p5()
        .rounded(px(5.0))
        .cursor(Cursor::Pointer)
        .bg(if selected {
            pal::SIDEBAR_ACTIVE
        } else {
            AdaptiveColor::TRANSPARENT
        })
        .hover(|h| h.bg(pal::HOVER_SURFACE))
        .on_press(on_click)
        .child(
            text(lbl)
                .text_xs()
                .font_weight(if selected {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(pal::TEXT_PRIMARY),
        )
        .when(!sc.is_empty(), |r| {
            r.child(text(sc).text_xs().text_color(pal::TEXT_FAINT))
        })
        .into_element()
}

/// Official NSH Gallery `<Toaster />` (`examples/gallery/toast.tsx` + `toastLook` in `ui.tsx`):
/// Built directly on `nsh_base::{toast_stack, toast, Anchor::BottomRight, SwipeDirection::Right}`:
/// - Stacked Sonner-style 3D peeking layers (`collapsed_peek: 14px`, `collapsed_scale_step: 0.05`)
/// - Hovering spreads the stack with springs and pauses auto-dismiss timers
/// - Swiping right or pressing `×` / `Escape` dismisses with smooth 200ms shrink/slide motion
/// - In-place reactive updates (`toast_contents`) morph `"loading"` jobs into `"success"` / `"danger"`!
fn render_toast_overlay(ctx: &StudioCtx) -> AnyElement {
    let visible_sig = ctx.visible_toasts;
    let contents_sig = ctx.toast_contents;
    let stack_state = ctx.toast_stack_state;
    let c_cancel = ctx.clone();
    let c_each = ctx.clone();

    overlay()
        .pointer_events(PointerEvents::BoxNone)
        .left_0()
        .right_0()
        .bottom_0()
        .px_4()
        .pt_4()
        .pb(px(38.0))
        .flex()
        .flex_col()
        .items_end()
        .child(
            toast_stack()
                .placement(Anchor::BottomRight)
                .state(stack_state)
                .w(px(340.0))
                .on_cancel(move || c_cancel.dismiss_newest_toast())
                .child(each(
                    visible_sig,
                    |(id, _)| *id,
                    move |entry_sig, _| {
                        let c_swipe = c_each.clone();
                        let c_x = c_each.clone();

                        toast()
                            .transition_status(move || entry_sig.get().1)
                            .accessibility_label(move || {
                                let id = entry_sig.get().0;
                                contents_sig.get().get(&id).map(|it| {
                                    if it.detail.is_empty() {
                                        SharedString::from(it.title.clone())
                                    } else {
                                        SharedString::from(format!("{}. {}", it.title, it.detail))
                                    }
                                })
                            })
                            .swipe_direction(Some(SwipeDirection::Right))
                            .app_class("transition-all duration-200 ease-out shadow-lg")
                            .starting_class("opacity-0 translate-y-4")
                            .ending_class("opacity-0 scale-95")
                            .swiping_class("transition-none")
                            .on_dismiss_request(move || {
                                c_swipe.dismiss_toast(entry_sig.get_untracked().0);
                            })
                            // Exact `toastLook()` desktop geometry & surface (`10px` radius, `12×14` padding, `12px` gap, `raised` fill + `border`)
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_3()
                            .py_3()
                            .px_3p5()
                            .rounded(px(10.0))
                            .bg(pal::RAISED_BG)
                            .border_1()
                            .border_color(pal::CONTROL_BORDER)
                            .child(dynamic(move || {
                                let id = entry_sig.get().0;
                                let Some(it) = contents_sig.get().get(&id).cloned() else {
                                    return view().into_element();
                                };
                                let (ic_name, ic_col) = toast_kind_icon_and_color(&it.tone);
                                let is_loading = it.tone == "loading";
                                let c_close = c_x.clone();

                                view()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .w_full()
                                    .gap_3()
                                    // Leading 18px `<KindIcon />`
                                    .child(
                                        view()
                                            .size(px(18.0))
                                            .flex_shrink_0()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .when(is_loading, |v| v.app_class("animate-spin"))
                                            .child(icon_svg(ic_name, 18.0).text_color(ic_col)),
                                    )
                                    // Center `toastTitle` (14px semibold) + `toastText` (13px muted tabular-nums) + optional 4px progress bar
                                    .child(
                                        view()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
                                            .child(
                                                text(it.title)
                                                    .text_size(px(13.5))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(pal::TEXT_PRIMARY),
                                            )
                                            .when(!it.detail.is_empty(), |v| {
                                                v.child(
                                                    text(it.detail)
                                                        .app_class("tabular-nums")
                                                        .text_size(px(12.5))
                                                        .text_color(pal::TEXT_MUTED),
                                                )
                                            })
                                            .when(it.progress.is_some(), |v| {
                                                let pct =
                                                    (it.progress.unwrap_or(0.0).clamp(0.0, 1.0)
                                                        * 100.0)
                                                        as f32;
                                                v.child(
                                                    view()
                                                        .h(px(4.0))
                                                        .mt_1p5()
                                                        .w_full()
                                                        .rounded(px(2.0))
                                                        .overflow_hidden()
                                                        .bg(pal::TRACK_BG)
                                                        .child(
                                                            view()
                                                                .h(px(4.0))
                                                                .w(relative(pct / 100.0))
                                                                .rounded(px(2.0))
                                                                .bg(if it.tone == "success" {
                                                                    pal::SUCCESS
                                                                } else {
                                                                    pal::PRIMARY
                                                                }),
                                                        ),
                                                )
                                            }),
                                    )
                                    // Trailing `toastCloseLook()` (`24×24` circle, bare until hovered, `active:scale-90`)
                                    .child(
                                        button()
                                            .app_class(
                                                "transition duration-150 ease-out active:scale-90",
                                            )
                                            .size(px(24.0))
                                            .flex_shrink_0()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .rounded_full()
                                            .cursor(Cursor::Pointer)
                                            .hover(|h| h.bg(pal::HOVER_SURFACE))
                                            .on_press(move || c_close.dismiss_toast(id))
                                            .child(
                                                icon_svg("close", 13.5)
                                                    .text_color(pal::TEXT_MUTED),
                                            ),
                                    )
                                    .into_element()
                            }))
                    },
                )),
        )
        .into_element()
}

fn render_unsaved_exit_modal(ctx: &StudioCtx) -> AnyElement {
    let c = ctx.clone();
    dynamic(move || {
        if !c.show_exit_modal.get() {
            return view().into_element();
        }
        let name = c.code_state.get()["projectName"]
            .as_str()
            .unwrap_or("当前工程")
            .to_owned();
        let c_sav = c.clone();
        let c_dsc = c.clone();
        let c_can = c.clone();

        view()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(AdaptiveColor::rgb(0x000000, 0x000000).opacity(0.45))
            .child(
                view()
                    .flex()
                    .flex_col()
                    .w(px(380.0))
                    .p_4()
                    .gap_3()
                    .rounded_xl()
                    .bg(pal::POPOVER_BG)
                    .border_1()
                    .border_color(pal::BORDER_STRONG)
                    .child(
                        text("工程尚未保存")
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::TEXT_PRIMARY),
                    )
                    .child(
                        text(format!("是否保存「{name}」的修改？"))
                            .text_xs()
                            .text_color(pal::TEXT_SECONDARY),
                    )
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .justify_end()
                            .gap_2()
                            .child(action_btn("取消", None, BtnTone::Outline, false, move || {
                                c_can.show_exit_modal.set(false);
                            }))
                            .child(action_btn(
                                "不保存",
                                None,
                                BtnTone::Danger,
                                false,
                                move || c_dsc.shutdown_and_quit(),
                            ))
                            .child(action_btn(
                                "保存并退出",
                                None,
                                BtnTone::Primary,
                                false,
                                move || c_sav.save_project(true),
                            )),
                    ),
            )
            .into_element()
    })
    .into_element()
}

fn render_tools_settings_modal(ctx: &StudioCtx) -> AnyElement {
    let c = ctx.clone();
    let rev = signal(0u32);
    dynamic(move || {
        let _ = rev.get();
        if !c.show_tools_modal.get() {
            return view().into_element();
        }
        let disc = c.orch.discovered();
        let cfg = c.orch.config();
        let c_cls = c.clone();
        let c_rec = c.clone();

        let mk_row = |tool: &'static str,
                      bin: Option<PathBuf>,
                      port: Option<u16>,
                      custom: Option<String>| {
            let draft = signal(custom.unwrap_or_default());
            let orch_sv = Arc::clone(&c.orch);
            let status_txt = match (bin, port) {
                (Some(b), Some(p)) => format!("127.0.0.1:{p} · {}", b.display()),
                (Some(b), None) => format!("未连接 · {}", b.display()),
                _ => "未检测到可执行文件".into(),
            };
            view()
                .flex()
                .flex_col()
                .gap_1()
                .p_2p5()
                .rounded_md()
                .bg(pal::CARD_SUBTLE)
                .border_1()
                .border_color(pal::BORDER)
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            text(tool.to_owned())
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::TEXT_PRIMARY),
                        )
                        .child(text(status_txt).text_xs().text_color(pal::TEXT_FAINT)),
                )
                .child(
                    input()
                        .w_full()
                        .h(px(26.0))
                        .px_2()
                        .rounded(px(4.0))
                        .bg(pal::CARD_BG)
                        .border_1()
                        .border_color(pal::BORDER)
                        .text_xs()
                        .text_color(pal::TEXT_PRIMARY)
                        .value(move || draft.get())
                        .placeholder("留空自动从 ~/.cargo/bin 或 PATH 发现")
                        .on_change(move |s: &str| draft.set(s.to_owned()))
                        .on_blur(move || {
                            let v = draft.get_untracked();
                            let opt = (!v.trim().is_empty()).then(|| v.trim().to_owned());
                            let _ = orch_sv.set_tool_path(tool, opt);
                        }),
                )
        };

        view()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(AdaptiveColor::rgb(0x000000, 0x000000).opacity(0.45))
            .child(
                view()
                    .flex()
                    .flex_col()
                    .w(px(500.0))
                    .p_4()
                    .gap_3()
                    .rounded_xl()
                    .bg(pal::POPOVER_BG)
                    .border_1()
                    .border_color(pal::BORDER_STRONG)
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                text("CLI 服务设置")
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(pal::TEXT_PRIMARY),
                            )
                            .child(action_btn("关闭", None, BtnTone::Outline, false, move || {
                                c_cls.show_tools_modal.set(false);
                            })),
                    )
                    .child(mk_row("rtcode", disc.rtcode_bin, disc.rtcode_port, cfg.rtcode))
                    .child(mk_row("rtlink", disc.rtlink_bin, disc.rtlink_port, cfg.rtlink))
                    .child(mk_row("rtscope", disc.rtscope_bin, disc.rtscope_port, cfg.rtscope))
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .justify_between()
                            .items_center()
                            .child(
                                text(ToolPathsConfig::config_file().display().to_string())
                                    .text_xs()
                                    .text_color(pal::TEXT_FAINT),
                            )
                            .child(action_btn(
                                "重连服务",
                                Some("refresh"),
                                BtnTone::Primary,
                                false,
                                move || {
                                    let ctx_r = c_rec.clone();
                                    let orch = Arc::clone(&ctx_r.orch);
                                    spawn(async move {
                                        let res = blocking(move || {
                                            orch.reconnect();
                                            if let Ok(prof) =
                                                orch.call("rtcode", "project.profile", json!({}))
                                            {
                                                let _ = orch.call(
                                                    "rtlink",
                                                    "profile.apply",
                                                    json!({"profile": prof}),
                                                );
                                            }
                                            if let Ok(sprof) = orch.call(
                                                "rtcode",
                                                "project.scope_profile",
                                                json!({}),
                                            ) {
                                                let _ = orch.call(
                                                    "rtscope",
                                                    "scope.apply_profile",
                                                    json!({"profile": sprof}),
                                                );
                                            }
                                            let cs = orch
                                                .call("rtcode", "project.state", json!({}))
                                                .unwrap_or(Value::Null);
                                            let ls = orch
                                                .call("rtlink", "state.get", json!({}))
                                                .unwrap_or(Value::Null);
                                            let ss = orch
                                                .call("rtscope", "scope.frame", json!({}))
                                                .unwrap_or(Value::Null);
                                            (cs, ls, ss)
                                        })
                                        .await;
                                        if let Ok((cs, ls, ss)) = res {
                                            ctx_r.apply_rtcode_payload(cs);
                                            ctx_r.apply_rtlink_payload(ls, None);
                                            ctx_r.scope_frame.set(ss);
                                        }
                                        rev.set(rev.get_untracked() + 1);
                                    });
                                },
                            )),
                    ),
            )
            .into_element()
    })
    .into_element()
}

fn render_device_status_modal(ctx: &StudioCtx) -> AnyElement {
    let c = ctx.clone();
    dynamic(move || {
        if !c.show_status_modal.get() {
            return view().into_element();
        }
        // Keep the modal frame, header, `清除故障` button, and `关闭` button 100% stable across 30 Hz `link_fast` updates
        // so mouse clicks are NEVER interrupted by DOM re-mounts!
        let c_title = c.clone();
        let title_memo = computed(move || {
            let fast = c_title.link_fast.get();
            let full = c_title.link_full.get();
            let diag = if fast.get("diagnostics").is_some_and(Value::is_object) {
                &fast["diagnostics"]
            } else {
                &full["diagnostics"]
            };
            diag["modalTitle"]
                .as_str()
                .unwrap_or("状态")
                .to_owned()
        });
        let c_body = c.clone();
        let diag_body_memo = computed(move || {
            let fast = c_body.link_fast.get();
            let full = c_body.link_full.get();
            let diag = if fast.get("diagnostics").is_some_and(Value::is_object) {
                &fast["diagnostics"]
            } else {
                &full["diagnostics"]
            };
            let alert_txt = diag["alert"].as_str().unwrap_or("").trim().to_owned();
            let cards = diag["cards"].as_array().cloned().unwrap_or_default();
            (alert_txt, cards)
        });

        let c_cls = c.clone();
        let c_backdrop = c.clone();
        let c_clear = c.clone();
        let c_conn = c.clone();
        let conn_memo = computed(move || {
            c_conn.link_fast.get()["connected"].as_bool() == Some(true)
        });

        view()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(AdaptiveColor::rgb(0x000000, 0x000000).opacity(0.45))
            .on_press(move || c_backdrop.show_status_modal.set(false))
            .child(
                view()
                    .flex()
                    .flex_col()
                    .w(px(620.0))
                    .max_h(px(560.0))
                    .p_4()
                    .gap_3()
                    .rounded_xl()
                    .bg(pal::POPOVER_BG)
                    .border_1()
                    .border_color(pal::BORDER_STRONG)
                    .on_press(|| {})
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                text(move || title_memo.get())
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(pal::TEXT_PRIMARY),
                            )
                            .child(
                                view()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .child(dynamic(move || {
                                        let is_conn = conn_memo.get();
                                        let cc = c_clear.clone();
                                        action_btn(
                                            "清除故障",
                                            Some("refresh"),
                                            BtnTone::Outline,
                                            !is_conn,
                                            move || {
                                                cc.call_rtlink(
                                                    "conn.clear_fault",
                                                    json!({}),
                                                    Some("已发送清除故障指令"),
                                                );
                                            },
                                        )
                                    }))
                                    .child(action_btn(
                                        "关闭",
                                        Some("close"),
                                        BtnTone::Outline,
                                        false,
                                        move || c_cls.show_status_modal.set(false),
                                    )),
                            ),
                    )
                    .child(
                        scroll()
                            .w_full()
                            .max_h(px(480.0))
                            .child(dynamic(move || {
                                let (alert_txt, cards) = diag_body_memo.get();
                                let mut body_col = view().flex().flex_col().w_full().gap_2p5().pr_1();

                                if !alert_txt.is_empty() {
                                    body_col = body_col.child(
                                        view()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap_2()
                                            .p_2p5()
                                            .rounded_lg()
                                            .bg(pal::DANGER_SOFT)
                                            .border_1()
                                            .border_color(pal::DANGER_BORDER)
                                            .child(
                                                icon_svg("triangle-alert", 14.0)
                                                    .text_color(pal::DANGER),
                                            )
                                            .child(
                                                text(alert_txt)
                                                    .text_xs()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(pal::DANGER),
                                            ),
                                    );
                                }

                                for card in cards {
                                    let title = card["title"].as_str().unwrap_or("").to_owned();
                                    let meta = card["meta"].as_str().unwrap_or("").to_owned();
                                    let c_badge_lbl =
                                        card["badgeLabel"].as_str().unwrap_or("").to_owned();
                                    let c_badge_tone =
                                        card["badgeTone"].as_str().unwrap_or("neutral");
                                    let metrics =
                                        card["metrics"].as_array().cloned().unwrap_or_default();
                                    let items =
                                        card["items"].as_array().cloned().unwrap_or_default();
                                    let empty_txt =
                                        card["emptyText"].as_str().unwrap_or("").to_owned();
                                    let footer_lbl =
                                        card["footerLabel"].as_str().unwrap_or("").to_owned();
                                    let footer_txt =
                                        card["footerText"].as_str().unwrap_or("").to_owned();
                                    let footer_tone =
                                        card["footerTone"].as_str().unwrap_or("neutral");

                                    let card_border = match c_badge_tone {
                                        "danger" => pal::DANGER_BORDER,
                                        "warning" => pal::WARNING_BORDER,
                                        _ => pal::BORDER,
                                    };

                                    let mut card_el = view()
                                        .flex()
                                        .flex_col()
                                        .w_full()
                                        .p_3()
                                        .gap_2p5()
                                        .rounded_lg()
                                        .bg(pal::CARD_BG)
                                        .border_1()
                                        .border_color(card_border)
                                        .child(
                                            view()
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .justify_between()
                                                .gap_2()
                                                .child(
                                                    view()
                                                        .flex()
                                                        .flex_row()
                                                        .items_center()
                                                        .gap_2()
                                                        .child(
                                                            text(title)
                                                                .text_xs()
                                                                .font_weight(FontWeight::SEMIBOLD)
                                                                .text_color(pal::TEXT_PRIMARY),
                                                        )
                                                        .when(!meta.is_empty(), |r| {
                                                            r.child(
                                                                text(meta)
                                                                    .font_family(pal::FONT_MONO)
                                                                    .text_xs()
                                                                    .text_color(pal::TEXT_FAINT),
                                                            )
                                                        }),
                                                )
                                                .when(!c_badge_lbl.is_empty(), |r| {
                                                    r.child(status_badge(c_badge_lbl, c_badge_tone))
                                                }),
                                        );

                                    if !metrics.is_empty() {
                                        for chunk in metrics.chunks(3) {
                                            let mut row = view().flex().flex_row().w_full().gap_2();
                                            for m in chunk {
                                                let m_lbl =
                                                    m["label"].as_str().unwrap_or("").to_owned();
                                                let m_val =
                                                    m["value"].as_str().unwrap_or("-").to_owned();
                                                let prob = m["problem"].as_bool() == Some(true);
                                                row = row.child(
                                                    view()
                                                        .flex()
                                                        .flex_col()
                                                        .flex_1()
                                                        .min_w(px(0.0))
                                                        .p_2p5()
                                                        .gap_1()
                                                        .rounded_md()
                                                        .bg(if prob {
                                                            pal::DANGER_SOFT
                                                        } else {
                                                            pal::CARD_SUBTLE
                                                        })
                                                        .border_1()
                                                        .border_color(if prob {
                                                            pal::DANGER_BORDER
                                                        } else {
                                                            pal::BORDER
                                                        })
                                                        .child(
                                                            text(m_lbl)
                                                                .text_xs()
                                                                .text_color(pal::TEXT_MUTED),
                                                        )
                                                        .child(
                                                            text(m_val)
                                                                .font_family(pal::FONT_MONO)
                                                                .text_sm()
                                                                .font_weight(FontWeight::SEMIBOLD)
                                                                .text_color(if prob {
                                                                    pal::DANGER
                                                                } else {
                                                                    pal::TEXT_PRIMARY
                                                                }),
                                                        ),
                                                );
                                            }
                                            card_el = card_el.child(row);
                                        }
                                    }

                                    if !items.is_empty() {
                                        let mut list_col =
                                            view().flex().flex_col().w_full().gap_1p5();
                                        for it in items {
                                            let it_txt =
                                                it["text"].as_str().unwrap_or("").to_owned();
                                            let it_tone = it["tone"].as_str().unwrap_or("danger");
                                            let dot_c = if it_tone == "warning" {
                                                pal::WARNING
                                            } else {
                                                pal::DANGER
                                            };
                                            list_col = list_col.child(
                                                view()
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .gap_2()
                                                    .child(
                                                        view()
                                                            .size(px(6.0))
                                                            .rounded_full()
                                                            .bg(dot_c),
                                                    )
                                                    .child(
                                                        text(it_txt)
                                                            .text_xs()
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(pal::TEXT_PRIMARY),
                                                    ),
                                            );
                                        }
                                        card_el = card_el.child(list_col);
                                    } else if !empty_txt.is_empty() && metrics.is_empty() {
                                        card_el = card_el.child(
                                            text(empty_txt).text_xs().text_color(pal::TEXT_FAINT),
                                        );
                                    }

                                    if !footer_lbl.is_empty() && !footer_txt.is_empty() {
                                        let ft_color = match footer_tone {
                                            "danger" => pal::DANGER,
                                            "warning" => pal::WARNING,
                                            "success" => pal::SUCCESS,
                                            _ => pal::TEXT_SECONDARY,
                                        };
                                        card_el = card_el.child(
                                            view()
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .justify_between()
                                                .pt_1p5()
                                                .border_t_1()
                                                .border_color(pal::BORDER)
                                                .child(
                                                    text(footer_lbl)
                                                        .text_xs()
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .text_color(pal::TEXT_MUTED),
                                                )
                                                .child(
                                                    text(footer_txt)
                                                        .text_xs()
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .text_color(ft_color),
                                                ),
                                        );
                                    }

                                    body_col = body_col.child(card_el);
                                }

                                body_col.into_element()
                            })),
                    ),
            )
            .into_element()
    })
    .into_element()
}
