use crate::{
    cli_client::{CliOrchestrator, SharedOrchestrator},
    svg_canvas::{render_chart_tab_svg, render_vector_canvas_svg},
};
use nsh_core::{element::{ImageSrc, input}, prelude::*};
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

#[derive(Clone, Debug, PartialEq)]
pub struct NotificationItem {
    pub tone: String,
    pub title: String,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PopupSelectState {
    pub provider: String,
    pub widget_id: String,
    pub is_multi: bool,
    pub current: Value,
    pub options: Vec<Value>,
}

#[derive(Clone, Default)]
pub struct LaunchConfig {
    pub initial_mode: Option<String>,
    pub project_path: Option<PathBuf>,
    pub profile_path: Option<PathBuf>,
    pub smoke_seconds: Option<f64>,
    pub orchestrator: Option<SharedOrchestrator>,
}

static LAUNCH_CONFIG: std::sync::RwLock<Option<LaunchConfig>> = std::sync::RwLock::new(None);

pub fn set_launch_config(cfg: LaunchConfig) {
    *LAUNCH_CONFIG.write().unwrap_or_else(|e| e.into_inner()) = Some(cfg);
}

fn current_launch_config() -> LaunchConfig {
    LAUNCH_CONFIG
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or_default()
}

#[derive(Debug, Clone, PartialEq, Props)]
pub struct StudioAppProps {}

#[derive(Clone)]
struct DispatchCtx {
    orch: SharedOrchestrator,
    booting: Signal<bool>,
    rtcode_snap: Signal<Value>,
    rtlink_snap: Signal<Value>,
    rtscope_snap: Signal<Value>,
    active_mode: Signal<String>,
    popup_select: Signal<Option<PopupSelectState>>,
    select_query: Signal<String>,
    open_upward_menu: Signal<Option<String>>,
    notifications: Signal<Vec<NotificationItem>>,
    notif_open: Signal<bool>,
    notif_height: Signal<f32>,
    show_exit_modal: Signal<bool>,
}

impl DispatchCtx {
    fn shutdown_and_quit(&self) {
        if let Ok(mut g) = self.orch.lock() {
            g.shutdown();
        }
        std::process::exit(0);
    }

    fn push_notification(&self, tone: &str, title: &str, detail: &str) {
        let mut list = self.notifications.get();
        list.insert(
            0,
            NotificationItem {
                tone: tone.to_owned(),
                title: title.to_owned(),
                detail: detail.to_owned(),
            },
        );
        if list.len() > 60 {
            list.truncate(60);
        }
        self.notifications.set(list);
    }

    fn send_event(&self, provider: &str, widget_id: &str, event: &str, value: Value) {
        let params = json!({
            "id": widget_id,
            "event": event,
            "value": value
        });
        let result = if let Ok(guard) = self.orch.lock() {
            guard.call(provider, "ui.event", params)
        } else {
            Err("后台连接忙".into())
        };

        match result {
            Ok(snap) => {
                let effect = snap.get("effect").cloned().unwrap_or(Value::Null);
                match provider {
                    "rtcode" => self.rtcode_snap.set(snap),
                    "rtlink" => self.rtlink_snap.set(snap),
                    "rtscope" => self.rtscope_snap.set(snap),
                    _ => {}
                }
                self.apply_effect(provider, &effect);
            }
            Err(err) => {
                self.push_notification("danger", "命令执行未完成", &err);
            }
        }
    }

    fn apply_effect(&self, source_provider: &str, effect: &Value) {
        if effect.is_null() {
            return;
        }
        if effect["quit"].as_bool() == Some(true) {
            self.shutdown_and_quit();
        }
        if let Some(nav) = effect.get("navigate").filter(|v| v.is_object()) {
            if let Some(m) = nav["mode"].as_str() {
                self.active_mode.set(m.to_owned());
            }
            if let Some(pane) = nav["pane"].as_str() {
                let target_pane = if pane == "connection" {
                    "operate-connection".to_owned()
                } else {
                    pane.to_owned()
                };
                self.send_event("rtlink", &format!("pane:{target_pane}"), "click", Value::Null);
            }
        }
        if let Some(prof_path) = effect["loadProfile"].as_str() {
            if let Ok(guard) = self.orch.lock()
                && let Ok(link_snap) =
                    guard.call("rtlink", "profile.load", json!({"path": prof_path}))
            {
                self.rtlink_snap.set(link_snap);
            }
        }
        if let Some(tab_id) = effect["focusScopeTab"].as_str() {
            if let Ok(guard) = self.orch.lock()
                && let Ok(scope_snap) = guard.call("rtscope", "ui.snapshot", json!({}))
            {
                let _ = tab_id;
                self.rtscope_snap.set(scope_snap);
            }
        }
        if let Some(n) = effect.get("notify").filter(|v| v.is_object()) {
            self.push_notification(
                n["tone"].as_str().unwrap_or("info"),
                n["title"].as_str().unwrap_or("通知"),
                n["detail"].as_str().unwrap_or(""),
            );
        }
        if let Some(dlg) = effect.get("fileDialog").filter(|v| v.is_object()) {
            let kind = dlg["kind"].as_str().unwrap_or("open_file");
            let title = dlg["title"].as_str().unwrap_or("选择路径");
            let reply_id = dlg["replyEventId"].as_str().unwrap_or("");
            let chosen = if kind == "pick_folder" {
                rfd::FileDialog::new().set_title(title).pick_folder()
            } else {
                let mut fd = rfd::FileDialog::new().set_title(title);
                if let Some(filters) = dlg["filters"].as_array() {
                    for f in filters {
                        if let Some(pair) = f.as_array()
                            && pair.len() == 2
                            && let Some(name) = pair[0].as_str()
                            && let Some(exts) = pair[1].as_array()
                        {
                            let ext_strs: Vec<&str> =
                                exts.iter().filter_map(Value::as_str).collect();
                            fd = fd.add_filter(name, &ext_strs);
                        }
                    }
                }
                fd.pick_file()
            };
            if let Some(path) = chosen
                && !reply_id.is_empty()
            {
                self.send_event(
                    source_provider,
                    reply_id,
                    "change",
                    json!(path.display().to_string()),
                );
            }
        }
    }
}

struct AsyncBootPayload {
    code_snap: Value,
    link_snap: Value,
    scope_snap: Value,
    has_code: bool,
    has_operate: bool,
}

#[component]
pub fn StudioApp(_props: StudioAppProps, _cx: Scope<NoEvent>) -> impl IntoElement {
    let cfg = current_launch_config();
    let explicit_initial_mode = cfg.initial_mode.clone();

    let (orch, init_code, init_link, init_scope, init_booting, default_mode, pending_boot) =
        if let Some(provided_orch) = cfg.orchestrator {
            let (c, l, s, hc, ho) = {
                let g = provided_orch.lock().unwrap();
                let c = g.call("rtcode", "ui.snapshot", json!({})).unwrap_or(Value::Null);
                let l = g.call("rtlink", "ui.snapshot", json!({})).unwrap_or(Value::Null);
                let s = g.call("rtscope", "ui.snapshot", json!({})).unwrap_or(Value::Null);
                let hc = g.discovered.rtcode_port.is_some();
                let ho =
                    g.discovered.rtlink_port.is_some() || g.discovered.rtscope_port.is_some();
                (c, l, s, hc, ho)
            };
            let mode = explicit_initial_mode.clone().unwrap_or_else(|| {
                if hc {
                    "configure".into()
                } else if ho {
                    "operate".into()
                } else {
                    "settings".into()
                }
            });
            (provided_orch, c, l, s, false, mode, None)
        } else {
            let shared_orch = Arc::new(Mutex::new(CliOrchestrator::empty()));
            let slot: Arc<Mutex<Option<AsyncBootPayload>>> = Arc::new(Mutex::new(None));
            let bg_orch = Arc::clone(&shared_orch);
            let bg_slot = Arc::clone(&slot);
            let proj = cfg.project_path.clone();
            let prof = cfg.profile_path.clone();
            std::thread::spawn(move || {
                let ready = CliOrchestrator::start(proj.as_deref(), prof.as_deref());
                let c = ready.call("rtcode", "ui.snapshot", json!({})).unwrap_or(Value::Null);
                let l = ready.call("rtlink", "ui.snapshot", json!({})).unwrap_or(Value::Null);
                let s = ready
                    .call("rtscope", "ui.snapshot", json!({}))
                    .unwrap_or(Value::Null);
                let hc = ready.discovered.rtcode_port.is_some();
                let ho = ready.discovered.rtlink_port.is_some()
                    || ready.discovered.rtscope_port.is_some();
                if let Ok(mut g) = bg_orch.lock() {
                    *g = ready;
                }
                if let Ok(mut ps) = bg_slot.lock() {
                    *ps = Some(AsyncBootPayload {
                        code_snap: c,
                        link_snap: l,
                        scope_snap: s,
                        has_code: hc,
                        has_operate: ho,
                    });
                }
            });
            let mode = explicit_initial_mode
                .clone()
                .unwrap_or_else(|| "configure".into());
            (
                shared_orch,
                Value::Null,
                Value::Null,
                Value::Null,
                true,
                mode,
                Some(slot),
            )
        };

    let booting = signal(init_booting);
    let rtcode_snap = signal(init_code);
    let rtlink_snap = signal(init_link);
    let rtscope_snap = signal(init_scope);
    let active_mode = signal(default_mode);
    let popup_select: Signal<Option<PopupSelectState>> = signal(None);
    let select_query = signal(String::new());
    let open_upward_menu: Signal<Option<String>> = signal(None);
    let notifications: Signal<Vec<NotificationItem>> = signal(Vec::new());
    let notif_open = signal(false);
    let notif_height = signal(220.0_f32);
    let show_exit_modal = signal(false);

    let dcx = DispatchCtx {
        orch: Arc::clone(&orch),
        booting,
        rtcode_snap,
        rtlink_snap,
        rtscope_snap,
        active_mode,
        popup_select,
        select_query,
        open_upward_menu,
        notifications,
        notif_open,
        notif_height,
        show_exit_modal,
    };

    if let Some(smoke_s) = cfg.smoke_seconds {
        let smoke_ctx = dcx.clone();
        let _ = set_timeout(Duration::from_secs_f64(smoke_s.max(0.2)), move || {
            smoke_ctx.shutdown_and_quit();
        });
    }

    // Apply initial async CLI connection payload + periodic live refresh of operate snapshots
    let poll_orch = Arc::clone(&orch);
    let _ = set_interval(Duration::from_millis(80), move || {
        if booting.get()
            && let Some(ref slot) = pending_boot
            && let Ok(mut guard) = slot.lock()
            && let Some(payload) = guard.take()
        {
            rtcode_snap.set(payload.code_snap);
            rtlink_snap.set(payload.link_snap);
            rtscope_snap.set(payload.scope_snap);
            if explicit_initial_mode.is_none() {
                let resolved_mode = if payload.has_code {
                    "configure"
                } else if payload.has_operate {
                    "operate"
                } else {
                    "settings"
                };
                active_mode.set(resolved_mode.to_owned());
            }
            booting.set(false);
            return;
        }
        if !booting.get()
            && active_mode.get() == "operate"
            && let Ok(g) = poll_orch.lock()
        {
            if let Ok(l) = g.call("rtlink", "ui.snapshot", json!({})) {
                rtlink_snap.set(l);
            }
            if let Ok(s) = g.call("rtscope", "ui.snapshot", json!({})) {
                rtscope_snap.set(s);
            }
        }
    });

    let shell_ctx = dcx.clone();
    let make_shell = move || {
        let top_ctx = shell_ctx.clone();
        let body_ctx = shell_ctx.clone();
        let status_ctx = shell_ctx.clone();
        let popup_ctx = shell_ctx.clone();
        let notif_ctx = shell_ctx.clone();
        let exit_ctx = shell_ctx.clone();

        view()
            .flex()
            .flex_col()
            .w_full()
            .h_full()
            .bg(rgb(0xF1F5F9))
            .text_color(rgb(0x0F172A))
            .child(dynamic(move || render_top_bar(&top_ctx)))
            .child(
                view()
                    .flex()
                    .flex_1()
                    .w_full()
                    .overflow_hidden()
                    .child(dynamic(move || render_mode_body(&body_ctx))),
            )
            .child(dynamic(move || render_status_bar(&status_ctx)))
            .child(dynamic(move || render_select_overlay(&popup_ctx)))
            .child(dynamic(move || render_notification_drawer(&notif_ctx)))
            .child(dynamic(move || render_unsaved_exit_overlay(&exit_ctx)))
    };

    if os().is_desktop() && idiom() != nsh_core::platform::Idiom::Terminal {
        let mut attrs = nsh_core::desktop::WindowAttributes::default();
        attrs.min_size = Some(Some(Size::new(px(1020.0), px(660.0))));
        attrs.close_on_press = Some(false);
        let close_ctx = dcx;
        nsh_core::element::desktop::window()
            .id("main")
            .title("rtstudio")
            .default_size(Size::new(px(1360.0), px(860.0)))
            .default_position(nsh_core::desktop::WindowPosition::Center)
            .attributes(attrs)
            .on_close_press(move |_| {
                if close_ctx.rtcode_snap.get()["dirty"].as_bool() == Some(true) {
                    close_ctx.show_exit_modal.set(true);
                } else {
                    close_ctx.shutdown_and_quit();
                }
            })
            .content(make_shell)
            .into_element()
    } else {
        make_shell().into_element()
    }
}

fn render_top_bar(ctx: &DispatchCtx) -> AnyElement {
    let mode = ctx.active_mode.get();
    let code_snap = ctx.rtcode_snap.get();
    let link_snap = ctx.rtlink_snap.get();

    let has_code = !code_snap.is_null();
    let has_operate = !link_snap.is_null() || !ctx.rtscope_snap.get().is_null();

    let title_str = if !code_snap.is_null() {
        code_snap["windowTitle"]
            .as_str()
            .unwrap_or("rtstudio")
            .to_owned()
    } else {
        "rtstudio".to_owned()
    };
    let dirty = code_snap["dirty"].as_bool() == Some(true);

    let mut mode_tabs = Vec::new();
    if has_code {
        mode_tabs.push(("configure", "配置"));
        mode_tabs.push(("simulate", "仿真"));
    }
    if has_operate {
        mode_tabs.push(("operate", "运行"));
    }
    mode_tabs.push(("settings", "工具链与壳设置"));

    let mut left_group = view().flex().flex_row().items_center().gap_2();
    for (mid, mlabel) in mode_tabs {
        let selected = mode == mid;
        let c = ctx.clone();
        let target = mid.to_owned();
        left_group = left_group.child(
            view()
                .px_3()
                .py_1p5()
                .rounded_md()
                .cursor(Cursor::Pointer)
                .bg(if selected {
                    rgb(0x6366F1)
                } else {
                    rgb(0xF8FAFC)
                })
                .border_1()
                .border_color(if selected {
                    rgb(0x6366F1)
                } else {
                    rgb(0xE2E8F0)
                })
                .on_press(move |_: &()| {
                    c.active_mode.set(target.clone());
                    if target == "configure" || target == "simulate" {
                        c.send_event("rtcode", &format!("mode:{target}"), "click", Value::Null);
                    }
                })
                .child(
                    text(mlabel.to_owned())
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if selected {
                            rgb(0xFFFFFF)
                        } else {
                            rgb(0x334155)
                        }),
                ),
        );
    }

    // Bold & enlarged project title spaced comfortably away from left mode buttons!
    let title_display = if dirty {
        format!("{title_str} *")
    } else {
        title_str
    };
    left_group = left_group.child(
        view().pl_5().child(
            text(title_display)
                .text_lg()
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(0x0F172A)),
        ),
    );

    // Right toolbar actions from active provider + Notification Center + Exit check
    let mut right_group = view().flex().flex_row().items_center().gap_2();
    let (toolbar_provider, actions_val) = if mode == "operate" {
        ("rtlink", &link_snap["toolbar"]["actions"])
    } else {
        ("rtcode", &code_snap["toolbar"]["actions"])
    };
    if let Some(actions) = actions_val.as_array() {
        for act in actions {
            right_group = right_group.child(render_widget(ctx, toolbar_provider, act));
        }
    }

    let notif_cnt = ctx.notifications.get().len();
    let c_notif = ctx.clone();
    right_group = right_group.child(
        view()
            .px_3()
            .py_1p5()
            .rounded_md()
            .bg(rgb(0xF8FAFC))
            .border_1()
            .border_color(rgb(0xCBD5E1))
            .cursor(Cursor::Pointer)
            .on_press(move |_: &()| {
                let open = c_notif.notif_open.get();
                c_notif.notif_open.set(!open);
            })
            .child(
                text(if notif_cnt > 0 {
                    format!("通知 ({notif_cnt})")
                } else {
                    "通知".into()
                })
                .text_sm()
                .text_color(rgb(0x334155)),
            ),
    );

    let c_quit = ctx.clone();
    right_group = right_group.child(
        view()
            .px_2p5()
            .py_1p5()
            .rounded_md()
            .bg(rgb(0xFFFFFF))
            .border_1()
            .border_color(rgb(0xE2E8F0))
            .cursor(Cursor::Pointer)
            .on_press(move |_: &()| {
                if c_quit.rtcode_snap.get()["dirty"].as_bool() == Some(true) {
                    c_quit.show_exit_modal.set(true);
                } else {
                    c_quit.shutdown_and_quit();
                }
            })
            .child(text("退出").text_sm().text_color(rgb(0x475569))),
    );

    view()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .w_full()
        .px_4()
        .py_2p5()
        .bg(rgb(0xFFFFFF))
        .border_b_1()
        .border_color(rgb(0xE2E8F0))
        .child(left_group)
        .child(right_group)
        .into_element()
}

fn render_mode_body(ctx: &DispatchCtx) -> AnyElement {
    if ctx.booting.get() {
        return view()
            .flex()
            .flex_col()
            .w_full()
            .p_6()
            .child(
                view()
                    .flex()
                    .flex_col()
                    .p_5()
                    .gap_2()
                    .rounded_lg()
                    .bg(rgb(0xFFFFFF))
                    .border_1()
                    .border_color(rgb(0xE2E8F0))
                    .child(
                        text("正在连接外部 CLI 引擎...")
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(
                        text("正在探测并连接 rtcode / rtlink / rtscope 本地服务")
                            .text_xs()
                            .text_color(rgb(0x64748B)),
                    ),
            )
            .into_element();
    }
    let mode = ctx.active_mode.get();
    match mode.as_str() {
        "configure" => {
            let snap = ctx.rtcode_snap.get();
            if let Some(modes) = snap["modes"].as_array()
                && let Some(cfg_mode) = modes.iter().find(|m| m["id"].as_str() == Some("configure"))
            {
                return render_nav_detail_layout(ctx, "rtcode", cfg_mode);
            }
            render_missing_provider_card(ctx, "rtcode")
        }
        "simulate" => {
            let snap = ctx.rtcode_snap.get();
            if let Some(modes) = snap["modes"].as_array()
                && let Some(sim_mode) = modes.iter().find(|m| m["id"].as_str() == Some("simulate"))
            {
                return render_single_dock_layout(ctx, "rtcode", &sim_mode["dock"]);
            }
            render_missing_provider_card(ctx, "rtcode")
        }
        "operate" => render_operate_split_dock(ctx),
        _ => render_settings_view(ctx),
    }
}

fn render_nav_detail_layout(ctx: &DispatchCtx, provider: &str, mode_doc: &Value) -> AnyElement {
    let nav = &mode_doc["navTree"];
    let active_id = nav["activeId"].as_str().unwrap_or("");
    let mut nav_col = view()
        .flex()
        .flex_col()
        .w(px(210.0))
        .h_full()
        .p_3()
        .gap_1p5()
        .bg(rgb(0xFFFFFF))
        .border_r_1()
        .border_color(rgb(0xE2E8F0));

    if let Some(items) = nav["items"].as_array() {
        for item in items {
            let page_id = item["pageId"].as_str().unwrap_or("");
            let ev_id = item["id"].as_str().unwrap_or("").to_owned();
            let title = item["title"].as_str().unwrap_or("").to_owned();
            let badge = item["badge"].as_u64().unwrap_or(0);
            let selected = page_id == active_id;
            let c = ctx.clone();
            let prov = provider.to_owned();

            let mut row = view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .px_3()
                .py_2()
                .rounded_md()
                .cursor(Cursor::Pointer)
                .bg(if selected {
                    rgb(0xEEF2FF)
                } else {
                    rgb(0xFFFFFF)
                })
                .on_press(move |_: &()| {
                    c.open_upward_menu.set(None);
                    c.send_event(&prov, &ev_id, "click", Value::Null);
                })
                .child(
                    text(title)
                        .text_sm()
                        .font_weight(if selected {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if selected {
                            rgb(0x4F46E5)
                        } else {
                            rgb(0x334155)
                        }),
                );

            if badge > 0 {
                row = row.child(
                    view()
                        .px_1p5()
                        .py_0p5()
                        .rounded_full()
                        .bg(rgb(0xFEE2E2))
                        .child(
                            text(badge.to_string())
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(0xDC2626)),
                        ),
                );
            }
            nav_col = nav_col.child(row);
        }
    }

    let mut cards_stack = view().flex().flex_col().w_full().p_4().gap_3();
    if let Some(cards) = mode_doc["content"].as_array() {
        for card in cards {
            cards_stack = cards_stack.child(render_widget(ctx, provider, card));
        }
    }

    view()
        .flex()
        .flex_row()
        .w_full()
        .h_full()
        .child(nav_col)
        .child(scroll().flex_1().h_full().child(cards_stack))
        .into_element()
}

fn render_single_dock_layout(ctx: &DispatchCtx, provider: &str, dock: &Value) -> AnyElement {
    let mut stack = view().flex().flex_col().w_full().p_4().gap_3();
    if let Some(panes) = dock["panes"].as_array() {
        for pane in panes {
            let p_title = pane["title"].as_str().unwrap_or("面板");
            let mut inner = view().flex().flex_col().w_full().gap_2();
            if let Some(children) = pane["children"].as_array() {
                for ch in children {
                    inner = inner.child(render_widget(ctx, provider, ch));
                }
            }
            stack = stack.child(
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .p_3()
                    .gap_2()
                    .rounded_lg()
                    .bg(rgb(0xFFFFFF))
                    .border_1()
                    .border_color(rgb(0xE2E8F0))
                    .child(
                        text(p_title.to_owned())
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(0x0F172A)),
                    )
                    .child(inner),
            );
        }
    }
    scroll().w_full().h_full().child(stack).into_element()
}

fn render_operate_split_dock(ctx: &DispatchCtx) -> AnyElement {
    let link_snap = ctx.rtlink_snap.get();
    let scope_snap = ctx.rtscope_snap.get();

    // Left panel: rtlink dock tabs + active pane cards
    let active_pane = link_snap["activePane"]
        .as_str()
        .unwrap_or("operate-control");
    let panes = link_snap["dock"]["panes"]
        .as_array()
        .cloned()
        .unwrap_or_default();

    let mut pane_tabs = view()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_1p5()
        .px_3()
        .py_2()
        .bg(rgb(0xFFFFFF))
        .border_b_1()
        .border_color(rgb(0xE2E8F0));

    for pane in &panes {
        let pid = pane["id"].as_str().unwrap_or("").to_owned();
        let ptitle = pane["title"].as_str().unwrap_or(&pid).to_owned();
        let selected = pid == active_pane;
        let c = ctx.clone();
        pane_tabs = pane_tabs.child(
            view()
                .px_2p5()
                .py_1()
                .rounded_md()
                .cursor(Cursor::Pointer)
                .bg(if selected {
                    rgb(0xEEF2FF)
                } else {
                    rgb(0xF8FAFC)
                })
                .border_1()
                .border_color(if selected {
                    rgb(0x6366F1)
                } else {
                    rgb(0xE2E8F0)
                })
                .on_press(move |_: &()| {
                    c.send_event("rtlink", &format!("pane:{pid}"), "click", Value::Null);
                })
                .child(
                    text(ptitle)
                        .text_xs()
                        .font_weight(if selected {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if selected {
                            rgb(0x4F46E5)
                        } else {
                            rgb(0x475569)
                        }),
                ),
        );
    }

    let mut left_cards = view().flex().flex_col().w_full().p_3().gap_3();
    if let Some(cur_pane) = panes.iter().find(|p| p["id"].as_str() == Some(active_pane))
        && let Some(children) = cur_pane["children"].as_array()
    {
        for ch in children {
            left_cards = left_cards.child(render_widget(ctx, "rtlink", ch));
        }
    }

    let left_dock = view()
        .flex()
        .flex_col()
        .w(px(500.0))
        .h_full()
        .border_r_1()
        .border_color(rgb(0xE2E8F0))
        .child(pane_tabs)
        .child(scroll().flex_1().w_full().child(left_cards));

    // Right panel: rtscope multi-tab chart_canvas + live statistics table
    let mut right_stack = view().flex().flex_col().w_full().p_3().gap_3();
    if !scope_snap.is_null() {
        right_stack = right_stack
            .child(render_widget(ctx, "rtscope", &scope_snap["chart"]))
            .child(render_widget(ctx, "rtscope", &scope_snap["statsCard"]));
    } else {
        right_stack = right_stack.child(render_missing_provider_card(ctx, "rtscope"));
    }

    view()
        .flex()
        .flex_row()
        .w_full()
        .h_full()
        .child(left_dock)
        .child(scroll().flex_1().h_full().child(right_stack))
        .into_element()
}

fn render_widget(ctx: &DispatchCtx, provider: &str, node: &Value) -> AnyElement {
    let kind = node["kind"].as_str().unwrap_or("");
    match kind {
        "card" | "disclosure" => render_card(ctx, provider, node),
        "field_grid" => render_field_grid(ctx, provider, node),
        "text_input" | "number_input" => render_input_box(ctx, provider, node),
        "select" => render_select_trigger(ctx, provider, node, false),
        "multi_select" => render_select_trigger(ctx, provider, node, true),
        "switch" => render_switch(ctx, provider, node),
        "slider" => render_slider(ctx, provider, node),
        "segmented" => render_segmented(ctx, provider, node),
        "button" => render_button(ctx, provider, node),
        "action_row" => {
            let mut row = view().flex().flex_row().flex_wrap().items_center().gap_2();
            if let Some(acts) = node["actions"].as_array() {
                for a in acts {
                    row = row.child(render_widget(ctx, provider, a));
                }
            }
            row.into_element()
        }
        "upward_menu" => render_upward_menu(ctx, provider, node),
        "badge" => {
            let txt = node["text"].as_str().unwrap_or("").to_owned();
            let (bg_c, fg_c) = match node["tone"].as_str().unwrap_or("info") {
                "success" => (0xDCFCE7, 0x15803D),
                "danger" => (0xFEE2E2, 0xB91C1C),
                "warning" => (0xFEF3C7, 0xB45309),
                _ => (0xEEF2FF, 0x4338CA),
            };
            view()
                .px_2p5()
                .py_1()
                .rounded_md()
                .bg(rgb(bg_c))
                .child(
                    text(txt)
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(fg_c)),
                )
                .into_element()
        }
        "notice" => {
            let txt = node["text"].as_str().unwrap_or("").to_owned();
            let is_err = node["tone"].as_str() == Some("danger");
            view()
                .w_full()
                .px_3()
                .py_2()
                .rounded_md()
                .bg(if is_err { rgb(0xFEF2F2) } else { rgb(0xF8FAFC) })
                .border_1()
                .border_color(if is_err { rgb(0xFECACA) } else { rgb(0xE2E8F0) })
                .child(
                    text(txt)
                        .text_xs()
                        .text_color(if is_err { rgb(0xB91C1C) } else { rgb(0x475569) }),
                )
                .into_element()
        }
        "virtual_table" => render_virtual_table(ctx, provider, node),
        "chart_canvas" => render_chart_canvas(ctx, provider, node),
        "vector_canvas" => {
            let svg_str = render_vector_canvas_svg(node);
            let h = node["height"].as_f64().unwrap_or(164.0) as f32;
            view()
                .w_full()
                .h(px(h))
                .child(svg(ImageSrc::svg_markup(&svg_str)).w_full().h_full())
                .into_element()
        }
        _ => view().into_element(),
    }
}

fn render_card(ctx: &DispatchCtx, provider: &str, node: &Value) -> AnyElement {
    let title = node["title"].as_str().unwrap_or("").to_owned();
    let subtitle = node["subtitle"].as_str().unwrap_or("").to_owned();
    let collapsed = node["collapsed"].as_bool() == Some(true);
    let border_col = if node["tone"].as_str() == Some("danger") {
        0xFCA5A5
    } else {
        0xE2E8F0
    };

    let mut header_left = view().flex().flex_row().items_center().gap_2();
    header_left = header_left.child(
        text(title)
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(0x0F172A)),
    );
    if !subtitle.is_empty() {
        header_left = header_left.child(text(subtitle).text_xs().text_color(rgb(0x64748B)));
    }

    let mut header_right = view().flex().flex_row().items_center().gap_2();
    if let Some(acts) = node["headerActions"].as_array() {
        for a in acts {
            header_right = header_right.child(render_widget(ctx, provider, a));
        }
    }

    let mut card = view()
        .flex()
        .flex_col()
        .w_full()
        .p_4()
        .gap_3()
        .rounded_lg()
        .bg(rgb(0xFFFFFF))
        .border_1()
        .border_color(rgb(border_col))
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .child(header_left)
                .child(header_right),
        );

    if !collapsed
        && let Some(children) = node["children"].as_array()
        && !children.is_empty()
    {
        let mut body = view().flex().flex_col().w_full().gap_3();
        for ch in children {
            body = body.child(render_widget(ctx, provider, ch));
        }
        card = card.child(body);
    }

    card.into_element()
}

fn render_field_grid(ctx: &DispatchCtx, provider: &str, node: &Value) -> AnyElement {
    let cols = node["columns"].as_u64().unwrap_or(1).max(1) as usize;
    let rows = node["rows"].as_array().cloned().unwrap_or_default();

    let mut grid = view().flex().flex_col().w_full().gap_2p5();
    for chunk in rows.chunks(cols) {
        let mut line = view().flex().flex_row().items_start().w_full().gap_4();
        for item in chunk {
            let lbl = item["label"].as_str().unwrap_or("").to_owned();
            let err = item["error"].as_str().map(str::to_owned);
            let mut ctrl_row = view().flex().flex_row().items_center().flex_1().gap_2();
            ctrl_row = ctrl_row.child(render_widget(ctx, provider, &item["control"]));
            if item["trailingAction"].is_object() {
                ctrl_row = ctrl_row.child(render_widget(ctx, provider, &item["trailingAction"]));
            }

            let mut cell = view()
                .flex()
                .flex_col()
                .flex_1()
                .gap_1()
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .w_full()
                        .gap_3()
                        .child(
                            view().w(px(132.0)).child(
                                text(lbl)
                                    .text_sm()
                                    .text_color(rgb(0x475569)),
                            ),
                        )
                        .child(ctrl_row),
                );
            if let Some(e) = err {
                cell = cell.child(
                    view().pl(px(144.0)).child(
                        text(e)
                            .text_xs()
                            .text_color(rgb(0xDC2626)),
                    ),
                );
            }
            line = line.child(cell);
        }
        grid = grid.child(line);
    }
    grid.into_element()
}

fn render_input_box(ctx: &DispatchCtx, provider: &str, node: &Value) -> AnyElement {
    let wid = node["id"].as_str().unwrap_or("").to_owned();
    let unit = node["unit"].as_str().unwrap_or("").to_owned();
    let placeholder = node["placeholder"].as_str().unwrap_or("").to_owned();
    let readonly = node["readonly"].as_bool() == Some(true);
    let max_w = node["maxWidth"].as_f64().unwrap_or(220.0) as f32;

    let val_str = match &node["value"] {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
    };

    let mut row = view().flex().flex_row().items_center().gap_1p5();
    if readonly {
        row = row.child(
            view()
                .w(px(max_w))
                .px_2p5()
                .py_1p5()
                .rounded_md()
                .bg(rgb(0xF8FAFC))
                .border_1()
                .border_color(rgb(0xE2E8F0))
                .child(text(val_str).text_sm().text_color(rgb(0x475569))),
        );
    } else {
        let c_sub = ctx.clone();
        let prov_sub = provider.to_owned();
        let wid_sub = wid.clone();
        let is_live_search = wid.ends_with(".search");

        let mut inp = input()
            .w(px(max_w))
            .px_2p5()
            .py_1p5()
            .rounded_md()
            .bg(rgb(0xFFFFFF))
            .border_1()
            .border_color(rgb(0xCBD5E1))
            .text_sm()
            .text_color(rgb(0x0F172A))
            .default_value(val_str)
            .placeholder(placeholder)
            .on_submit(move |txt: &str| {
                c_sub.send_event(&prov_sub, &wid_sub, "change", json!(txt));
            });

        if is_live_search {
            let c_chg = ctx.clone();
            let prov_chg = provider.to_owned();
            let wid_chg = wid;
            inp = inp.on_change(move |txt: &str| {
                c_chg.send_event(&prov_chg, &wid_chg, "change", json!(txt));
            });
        }
        row = row.child(inp);
    }

    if !unit.is_empty() {
        row = row.child(text(unit).text_xs().text_color(rgb(0x64748B)));
    }
    row.into_element()
}

fn render_select_trigger(
    ctx: &DispatchCtx,
    provider: &str,
    node: &Value,
    is_multi: bool,
) -> AnyElement {
    let wid = node["id"].as_str().unwrap_or("").to_owned();
    let max_w = node["maxWidth"].as_f64().unwrap_or(260.0) as f32;
    let options = node["options"].as_array().cloned().unwrap_or_default();
    let cur = if is_multi {
        node.get("values").cloned().unwrap_or_else(|| json!([]))
    } else {
        node.get("value").cloned().unwrap_or(Value::Null)
    };

    let display_text = if is_multi {
        let vals = cur.as_array().cloned().unwrap_or_default();
        if vals.is_empty() {
            "-".to_owned()
        } else {
            let labels: Vec<String> = vals
                .iter()
                .map(|v| {
                    options
                        .iter()
                        .find(|o| &o["value"] == v)
                        .and_then(|o| o["label"].as_str())
                        .unwrap_or_else(|| v.as_str().unwrap_or("?"))
                        .to_owned()
                })
                .collect();
            labels.join(", ")
        }
    } else if cur.is_null() || cur.as_str() == Some("") || cur.as_str() == Some("unselected") {
        "-".to_owned()
    } else {
        options
            .iter()
            .find(|o| o["value"] == cur)
            .and_then(|o| o["label"].as_str())
            .map(str::to_owned)
            .unwrap_or_else(|| match &cur {
                Value::String(s) if !s.is_empty() => s.clone(),
                Value::Number(n) => n.to_string(),
                _ => "-".to_owned(),
            })
    };

    let c = ctx.clone();
    let prov = provider.to_owned();
    view()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .w(px(max_w))
        .px_3()
        .py_1p5()
        .rounded_md()
        .bg(rgb(0xFFFFFF))
        .border_1()
        .border_color(rgb(0xCBD5E1))
        .cursor(Cursor::Pointer)
        .on_press(move |_: &()| {
            c.select_query.set(String::new());
            c.popup_select.set(Some(PopupSelectState {
                provider: prov.clone(),
                widget_id: wid.clone(),
                is_multi,
                current: cur.clone(),
                options: options.clone(),
            }));
        })
        .child(text(display_text).text_sm().text_color(rgb(0x0F172A)))
        .child(text("▾").text_xs().text_color(rgb(0x64748B)))
        .into_element()
}

fn render_switch(ctx: &DispatchCtx, provider: &str, node: &Value) -> AnyElement {
    let wid = node["id"].as_str().unwrap_or("").to_owned();
    let checked = node["checked"]
        .as_bool()
        .or_else(|| node["value"].as_bool())
        .unwrap_or(false);
    let c = ctx.clone();
    let prov = provider.to_owned();

    // Clean pill toggle without redundant "启用" label
    view()
        .flex()
        .flex_row()
        .items_center()
        .w(px(38.0))
        .h(px(21.0))
        .px_0p5()
        .rounded_full()
        .cursor(Cursor::Pointer)
        .bg(if checked {
            rgb(0x6366F1)
        } else {
            rgb(0xCBD5E1)
        })
        .justify_between()
        .on_press(move |_: &()| {
            c.send_event(&prov, &wid, "change", json!(!checked));
        })
        .child(view().w(px(if checked { 16.0 } else { 0.0 })).h(px(1.0)))
        .child(
            view()
                .w(px(17.0))
                .h(px(17.0))
                .rounded_full()
                .bg(rgb(0xFFFFFF)),
        )
        .into_element()
}

fn render_slider(ctx: &DispatchCtx, provider: &str, node: &Value) -> AnyElement {
    let wid = node["id"].as_str().unwrap_or("").to_owned();
    let min = node["min"].as_f64().unwrap_or(-10.0);
    let max = node["max"].as_f64().unwrap_or(10.0);
    let step = node["step"].as_f64().unwrap_or(0.1).max(0.001);
    let cur = node["value"].as_f64().unwrap_or(0.0);

    let c_dec = ctx.clone();
    let p_dec = provider.to_owned();
    let w_dec = wid.clone();

    let c_zero = ctx.clone();
    let p_zero = provider.to_owned();
    let w_zero = wid.clone();

    let c_inc = ctx.clone();
    let p_inc = provider.to_owned();
    let w_inc = wid.clone();

    let c_inp = ctx.clone();
    let p_inp = provider.to_owned();

    view()
        .flex()
        .flex_row()
        .items_center()
        .gap_1p5()
        .child(
            view()
                .px_2()
                .py_1()
                .rounded_md()
                .bg(rgb(0xF8FAFC))
                .border_1()
                .border_color(rgb(0xCBD5E1))
                .cursor(Cursor::Pointer)
                .on_press(move |_: &()| {
                    let next = (cur - step * 5.0).clamp(min, max);
                    c_dec.send_event(&p_dec, &w_dec, "change", json!(next));
                })
                .child(text("-").text_sm()),
        )
        .child(
            input()
                .w(px(96.0))
                .px_2()
                .py_1()
                .rounded_md()
                .bg(rgb(0xFFFFFF))
                .border_1()
                .border_color(rgb(0xCBD5E1))
                .text_sm()
                .default_value(format!("{cur:.3}"))
                .on_submit(move |txt: &str| {
                    if let Ok(v) = txt.trim().parse::<f64>() {
                        c_inp.send_event(&p_inp, &wid, "change", json!(v.clamp(min, max)));
                    }
                }),
        )
        .child(
            view()
                .px_2()
                .py_1()
                .rounded_md()
                .bg(rgb(0xF8FAFC))
                .border_1()
                .border_color(rgb(0xCBD5E1))
                .cursor(Cursor::Pointer)
                .on_press(move |_: &()| {
                    let next = (cur + step * 5.0).clamp(min, max);
                    c_inc.send_event(&p_inc, &w_inc, "change", json!(next));
                })
                .child(text("+").text_sm()),
        )
        .child(
            view()
                .px_2()
                .py_1()
                .rounded_md()
                .bg(rgb(0xF8FAFC))
                .border_1()
                .border_color(rgb(0xE2E8F0))
                .cursor(Cursor::Pointer)
                .on_press(move |_: &()| {
                    c_zero.send_event(&p_zero, &w_zero, "change", json!(0.0));
                })
                .child(text("归零").text_xs().text_color(rgb(0x64748B))),
        )
        .into_element()
}

fn render_segmented(ctx: &DispatchCtx, provider: &str, node: &Value) -> AnyElement {
    let wid = node["id"].as_str().unwrap_or("").to_owned();
    let cur = &node["value"];
    let mut group = view()
        .flex()
        .flex_row()
        .items_center()
        .p_0p5()
        .gap_0p5()
        .rounded_md()
        .bg(rgb(0xF1F5F9))
        .border_1()
        .border_color(rgb(0xE2E8F0));

    if let Some(opts) = node["options"].as_array() {
        for opt in opts {
            let val = opt["value"].clone();
            let lbl = opt["label"].as_str().unwrap_or("").to_owned();
            let selected = &val == cur;
            let c = ctx.clone();
            let prov = provider.to_owned();
            let w = wid.clone();
            group = group.child(
                view()
                    .px_2p5()
                    .py_1()
                    .rounded_sm()
                    .cursor(Cursor::Pointer)
                    .bg(if selected {
                        rgb(0xFFFFFF)
                    } else {
                        rgb(0xF1F5F9)
                    })
                    .on_press(move |_: &()| {
                        c.send_event(&prov, &w, "change", val.clone());
                    })
                    .child(
                        text(lbl)
                            .text_xs()
                            .font_weight(if selected {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if selected {
                                rgb(0x0F172A)
                            } else {
                                rgb(0x64748B)
                            }),
                    ),
            );
        }
    }
    group.into_element()
}

fn render_button(ctx: &DispatchCtx, provider: &str, node: &Value) -> AnyElement {
    let wid = node["id"].as_str().unwrap_or("").to_owned();
    let label = node["label"].as_str().unwrap_or("").to_owned();
    let disabled = node["disabled"].as_bool() == Some(true);
    let tone = node["tone"].as_str().unwrap_or("outline");

    let (bg_c, border_c, fg_c) = if disabled {
        (0xF1F5F9, 0xE2E8F0, 0x94A3B8)
    } else {
        match tone {
            "primary" => (0x6366F1, 0x6366F1, 0xFFFFFF),
            "danger" => (0xDC2626, 0xDC2626, 0xFFFFFF),
            "ghost" => (0xF8FAFC, 0xF1F5F9, 0x334155),
            _ => (0xFFFFFF, 0xCBD5E1, 0x0F172A),
        }
    };

    let c = ctx.clone();
    let prov = provider.to_owned();
    let mut btn = view()
        .px_3()
        .py_1p5()
        .rounded_md()
        .bg(rgb(bg_c))
        .border_1()
        .border_color(rgb(border_c))
        .child(
            text(label)
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(fg_c)),
        );

    if !disabled {
        btn = btn.cursor(Cursor::Pointer).on_press(move |_: &()| {
            c.send_event(&prov, &wid, "click", Value::Null);
        });
    }
    btn.into_element()
}

fn render_upward_menu(ctx: &DispatchCtx, provider: &str, node: &Value) -> AnyElement {
    let wid = node["id"].as_str().unwrap_or("").to_owned();
    let label = node["label"].as_str().unwrap_or("+ 添加").to_owned();
    let items = node["items"].as_array().cloned().unwrap_or_default();
    let disabled = node["disabled"].as_bool() == Some(true) || items.is_empty();
    let is_open = !disabled && ctx.open_upward_menu.get().as_deref() == Some(wid.as_str());

    let mut wrapper = view().flex().flex_col().items_start().gap_1p5();

    // Upward-expanding options panel rendered ABOVE the trigger button!
    if is_open {
        let mut menu_box = view()
            .flex()
            .flex_col()
            .p_1p5()
            .gap_1()
            .rounded_lg()
            .bg(rgb(0xFFFFFF))
            .border_1()
            .border_color(rgb(0xCBD5E1));
        for item in &items {
            let item_id = item["id"].as_str().unwrap_or("").to_owned();
            let item_lbl = item["label"].as_str().unwrap_or("").to_owned();
            let c = ctx.clone();
            let prov = provider.to_owned();
            menu_box = menu_box.child(
                view()
                    .px_3()
                    .py_1p5()
                    .rounded_md()
                    .bg(rgb(0xF8FAFC))
                    .cursor(Cursor::Pointer)
                    .on_press(move |_: &()| {
                        c.open_upward_menu.set(None);
                        c.send_event(&prov, &item_id, "click", Value::Null);
                    })
                    .child(text(item_lbl).text_sm().text_color(rgb(0x0F172A))),
            );
        }
        wrapper = wrapper.child(menu_box);
    }

    let c_trig = ctx.clone();
    let wid_trig = wid;
    let mut trig = view()
        .px_3p5()
        .py_1p5()
        .rounded_md()
        .bg(if disabled {
            rgb(0xF1F5F9)
        } else {
            rgb(0xFFFFFF)
        })
        .border_1()
        .border_color(if disabled {
            rgb(0xE2E8F0)
        } else {
            rgb(0xCBD5E1)
        })
        .child(
            text(label)
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(if disabled {
                    rgb(0x94A3B8)
                } else {
                    rgb(0x0F172A)
                }),
        );

    if !disabled {
        trig = trig.cursor(Cursor::Pointer).on_press(move |_: &()| {
            let cur = c_trig.open_upward_menu.get();
            if cur.as_deref() == Some(wid_trig.as_str()) {
                c_trig.open_upward_menu.set(None);
            } else {
                c_trig.open_upward_menu.set(Some(wid_trig.clone()));
            }
        });
    }

    wrapper.child(trig).into_element()
}

fn render_virtual_table(ctx: &DispatchCtx, provider: &str, node: &Value) -> AnyElement {
    let cols = node["columns"].as_array().cloned().unwrap_or_default();
    let rows = node["rows"].as_array().cloned().unwrap_or_default();

    let mut header = view()
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .px_2p5()
        .py_1p5()
        .bg(rgb(0xF8FAFC))
        .border_b_1()
        .border_color(rgb(0xE2E8F0));

    for col in &cols {
        let w = col["width"].as_f64().unwrap_or(110.0) as f32;
        let t = col["title"].as_str().unwrap_or("").to_owned();
        header = header.child(
            view().w(px(w)).pr_2().child(
                text(t)
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(0x64748B)),
            ),
        );
    }

    let mut body = view().flex().flex_col().w_full();
    if rows.is_empty() {
        body = body.child(
            view()
                .w_full()
                .p_4()
                .child(text("暂无数据记录").text_xs().text_color(rgb(0x94A3B8))),
        );
    } else {
        for r in rows.iter().take(120) {
            let edit_col = r["editableColumn"].as_u64().map(|u| u as usize);
            let edit_ev = r["editEventId"].as_str().unwrap_or("").to_owned();
            let mut row_el = view()
                .flex()
                .flex_row()
                .items_center()
                .w_full()
                .px_2p5()
                .py_1p5()
                .border_b_1()
                .border_color(rgb(0xF1F5F9));

            if let Some(cells) = r["cells"].as_array() {
                for (ci, cell_val) in cells.iter().enumerate() {
                    let w = cols
                        .get(ci)
                        .and_then(|c| c["width"].as_f64())
                        .unwrap_or(110.0) as f32;
                    let cell_txt = cell_val.as_str().unwrap_or("").to_owned();
                    if edit_col == Some(ci) && !edit_ev.is_empty() {
                        let c = ctx.clone();
                        let prov = provider.to_owned();
                        let ev = edit_ev.clone();
                        row_el = row_el.child(
                            view().w(px(w)).pr_2().child(
                                input()
                                    .w_full()
                                    .px_1p5()
                                    .py_0p5()
                                    .rounded_sm()
                                    .bg(rgb(0xFFFFFF))
                                    .border_1()
                                    .border_color(rgb(0xCBD5E1))
                                    .text_xs()
                                    .default_value(cell_txt)
                                    .on_submit(move |txt: &str| {
                                        c.send_event(&prov, &ev, "change", json!(txt));
                                    }),
                            ),
                        );
                    } else {
                        row_el = row_el.child(
                            view().w(px(w)).pr_2().child(
                                text(cell_txt)
                                    .text_xs()
                                    .text_color(rgb(0x1E293B)),
                            ),
                        );
                    }
                }
            }
            body = body.child(row_el);
        }
    }

    view()
        .flex()
        .flex_col()
        .w_full()
        .rounded_md()
        .border_1()
        .border_color(rgb(0xE2E8F0))
        .overflow_hidden()
        .child(header)
        .child(body)
        .into_element()
}

fn render_chart_canvas(ctx: &DispatchCtx, provider: &str, node: &Value) -> AnyElement {
    let active_tab_id = node["activeTab"].as_str().unwrap_or("");
    let tabs = node["tabs"].as_array().cloned().unwrap_or_default();

    let mut tab_bar = view()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .w_full()
        .gap_2();

    let mut tab_pills = view().flex().flex_row().flex_wrap().items_center().gap_1p5();
    for t in &tabs {
        let tid = t["id"].as_str().unwrap_or("").to_owned();
        let ttitle = t["title"].as_str().unwrap_or(&tid).to_owned();
        let removable = t["removable"].as_bool() == Some(true);
        let selected = tid == active_tab_id;
        let c = ctx.clone();
        let prov = provider.to_owned();
        let tid_click = tid.clone();

        let mut pill = view()
            .flex()
            .flex_row()
            .items_center()
            .gap_1p5()
            .px_2p5()
            .py_1()
            .rounded_md()
            .cursor(Cursor::Pointer)
            .bg(if selected {
                rgb(0x6366F1)
            } else {
                rgb(0xF8FAFC)
            })
            .border_1()
            .border_color(if selected {
                rgb(0x6366F1)
            } else {
                rgb(0xCBD5E1)
            })
            .on_press(move |_: &()| {
                c.send_event(&prov, &format!("scope.tab:{tid_click}"), "click", Value::Null);
            })
            .child(
                text(ttitle)
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if selected {
                        rgb(0xFFFFFF)
                    } else {
                        rgb(0x334155)
                    }),
            );

        if removable {
            let c_close = ctx.clone();
            let prov_close = provider.to_owned();
            let tid_close = tid;
            pill = pill.child(
                view()
                    .px_1()
                    .on_press(move |_: &()| {
                        c_close.send_event(
                            &prov_close,
                            &format!("scope.close_tab:{tid_close}"),
                            "click",
                            Value::Null,
                        );
                    })
                    .child(
                        text("×").text_xs().text_color(if selected {
                            rgb(0xE0E7FF)
                        } else {
                            rgb(0x64748B)
                        }),
                    ),
            );
        }
        tab_pills = tab_pills.child(pill);
    }

    let mut tool_btns = view().flex().flex_row().items_center().gap_1p5();
    if let Some(acts) = node["toolbarActions"].as_array() {
        for a in acts {
            tool_btns = tool_btns.child(render_widget(ctx, provider, a));
        }
    }
    tab_bar = tab_bar.child(tab_pills).child(tool_btns);

    let active_tab = tabs
        .iter()
        .find(|t| t["id"].as_str() == Some(active_tab_id))
        .or_else(|| tabs.first())
        .cloned()
        .unwrap_or_else(|| json!({}));

    let svg_markup = render_chart_tab_svg(&active_tab, 760.0, 320.0);

    view()
        .flex()
        .flex_col()
        .w_full()
        .p_3()
        .gap_2p5()
        .rounded_lg()
        .bg(rgb(0xFFFFFF))
        .border_1()
        .border_color(rgb(0xE2E8F0))
        .child(tab_bar)
        .child(
            view()
                .w_full()
                .h(px(320.0))
                .child(svg(ImageSrc::svg_markup(&svg_markup)).w_full().h_full()),
        )
        .into_element()
}

/// Overlay searchable dropdown: extends freely above root view without scroll clipping,
/// spaces search input comfortably from options, and right-aligns Chinese `note` without `·`!
fn render_select_overlay(ctx: &DispatchCtx) -> AnyElement {
    let Some(popup) = ctx.popup_select.get() else {
        return view().into_element();
    };
    let query = ctx.select_query.get().trim().to_ascii_lowercase();

    let c_dismiss = ctx.clone();
    let c_search = ctx.clone();

    let mut list_stack = view().flex().flex_col().w_full().gap_1();
    for opt in &popup.options {
        let val = opt["value"].clone();
        let lbl = opt["label"].as_str().unwrap_or("").to_owned();
        let note = opt["note"].as_str().unwrap_or("").to_owned();

        if !query.is_empty()
            && !lbl.to_ascii_lowercase().contains(&query)
            && !note.to_ascii_lowercase().contains(&query)
        {
            continue;
        }

        let is_selected = if popup.is_multi {
            popup
                .current
                .as_array()
                .is_some_and(|arr| arr.contains(&val))
        } else {
            popup.current == val
        };

        let c_pick = ctx.clone();
        let prov = popup.provider.clone();
        let wid = popup.widget_id.clone();
        let is_multi = popup.is_multi;
        let cur_copy = popup.current.clone();
        let opts_copy = popup.options.clone();

        let left_text = if is_multi {
            format!(
                "{}  {}",
                if is_selected { "[✓]" } else { "[ ]" },
                lbl
            )
        } else {
            lbl
        };

        let mut row = view()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .px_3()
            .py_2()
            .rounded_md()
            .cursor(Cursor::Pointer)
            .bg(if is_selected {
                rgb(0xEEF2FF)
            } else {
                rgb(0xFFFFFF)
            })
            .on_press(move |_: &()| {
                if is_multi {
                    let mut arr = cur_copy.as_array().cloned().unwrap_or_default();
                    if let Some(pos) = arr.iter().position(|x| x == &val) {
                        arr.remove(pos);
                    } else {
                        arr.push(val.clone());
                    }
                    let next_val = Value::Array(arr);
                    c_pick.send_event(&prov, &wid, "change", next_val.clone());
                    c_pick.popup_select.set(Some(PopupSelectState {
                        provider: prov.clone(),
                        widget_id: wid.clone(),
                        is_multi: true,
                        current: next_val,
                        options: opts_copy.clone(),
                    }));
                } else {
                    c_pick.popup_select.set(None);
                    c_pick.send_event(&prov, &wid, "change", val.clone());
                }
            })
            .child(
                text(left_text)
                    .text_sm()
                    .font_weight(if is_selected {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(if is_selected {
                        rgb(0x4F46E5)
                    } else {
                        rgb(0x0F172A)
                    }),
            );

        // Right-aligned Chinese note without any `·` separator!
        if !note.is_empty() {
            row = row.child(
                text(note)
                    .text_xs()
                    .text_color(if is_selected {
                        rgb(0x6366F1)
                    } else {
                        rgb(0x64748B)
                    }),
            );
        }
        list_stack = list_stack.child(row);
    }

    let c_close_btn = ctx.clone();
    overlay()
        .child(
            view()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x0F172A55))
                .on_press(move |_: &()| {
                    c_dismiss.popup_select.set(None);
                })
                .child(
                    view()
                        .flex()
                        .flex_col()
                        .w(px(420.0))
                        .max_h(px(440.0))
                        .p_3p5()
                        .gap_3() // Comfortable gap between search input and first option!
                        .rounded_xl()
                        .bg(rgb(0xFFFFFF))
                        .border_1()
                        .border_color(rgb(0xCBD5E1))
                        .on_press(|_: &()| {})
                        .child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(
                                    input()
                                        .flex_1()
                                        .px_3()
                                        .py_1p5()
                                        .rounded_md()
                                        .bg(rgb(0xF8FAFC))
                                        .border_1()
                                        .border_color(rgb(0xCBD5E1))
                                        .text_sm()
                                        .auto_focus(true)
                                        .placeholder("搜索选项...")
                                        .on_change(move |txt: &str| {
                                            c_search.select_query.set(txt.to_owned());
                                        }),
                                )
                                .child(
                                    view()
                                        .px_2p5()
                                        .py_1p5()
                                        .rounded_md()
                                        .bg(rgb(0xF1F5F9))
                                        .cursor(Cursor::Pointer)
                                        .on_press(move |_: &()| {
                                            c_close_btn.popup_select.set(None);
                                        })
                                        .child(text("完成").text_xs().text_color(rgb(0x334155))),
                                ),
                        )
                        .child(scroll().flex_1().w_full().child(list_stack)),
                ),
        )
        .into_element()
}

/// Smoothly downward-stretchable Notification Center drawer!
fn render_notification_drawer(ctx: &DispatchCtx) -> AnyElement {
    if !ctx.notif_open.get() {
        return view().into_element();
    }
    let items = ctx.notifications.get();
    let cur_h = ctx.notif_height.get();

    let c_clear = ctx.clone();
    let c_close = ctx.clone();
    let c_shrink = ctx.clone();
    let c_grow = ctx.clone();

    let mut list = view().flex().flex_col().w_full().p_3().gap_2();
    if items.is_empty() {
        list = list.child(text("暂无通知消息").text_xs().text_color(rgb(0x94A3B8)));
    } else {
        for n in &items {
            let border_c = match n.tone.as_str() {
                "danger" => 0xFCA5A5,
                "success" => 0x86EFAC,
                _ => 0xE2E8F0,
            };
            list = list.child(
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .p_2p5()
                    .gap_1()
                    .rounded_md()
                    .bg(rgb(0xF8FAFC))
                    .border_1()
                    .border_color(rgb(border_c))
                    .child(
                        text(n.title.clone())
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(0x0F172A)),
                    )
                    .child(text(n.detail.clone()).text_xs().text_color(rgb(0x475569))),
            );
        }
    }

    overlay()
        .child(
            view()
                .absolute()
                .top(px(52.0))
                .right(px(16.0))
                .flex()
                .flex_col()
                .w(px(360.0))
                .h(px(cur_h))
                .rounded_xl()
                .bg(rgb(0xFFFFFF))
                .border_1()
                .border_color(rgb(0xCBD5E1))
                .overflow_hidden()
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .px_3()
                        .py_2()
                        .bg(rgb(0xF8FAFC))
                        .border_b_1()
                        .border_color(rgb(0xE2E8F0))
                        .child(
                            text("通知中心")
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD),
                        )
                        .child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(
                                    view()
                                        .px_2()
                                        .py_0p5()
                                        .rounded_sm()
                                        .bg(rgb(0xFFFFFF))
                                        .border_1()
                                        .border_color(rgb(0xE2E8F0))
                                        .cursor(Cursor::Pointer)
                                        .on_press(move |_: &()| {
                                            c_clear.notifications.set(Vec::new());
                                        })
                                        .child(text("清空").text_xs()),
                                )
                                .child(
                                    view()
                                        .px_2()
                                        .py_0p5()
                                        .rounded_sm()
                                        .bg(rgb(0xFFFFFF))
                                        .border_1()
                                        .border_color(rgb(0xE2E8F0))
                                        .cursor(Cursor::Pointer)
                                        .on_press(move |_: &()| {
                                            c_close.notif_open.set(false);
                                        })
                                        .child(text("收起").text_xs()),
                                ),
                        ),
                )
                .child(scroll().flex_1().w_full().child(list))
                .child(
                    // Bottom stretch bar: fast zero-lag height expansion / contraction
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .px_3()
                        .py_1p5()
                        .bg(rgb(0xF8FAFC))
                        .border_t_1()
                        .border_color(rgb(0xE2E8F0))
                        .child(
                            view()
                                .px_2()
                                .py_0p5()
                                .cursor(Cursor::Pointer)
                                .on_press(move |_: &()| {
                                    c_shrink
                                        .notif_height
                                        .set((c_shrink.notif_height.get() - 90.0).max(160.0));
                                })
                                .child(text("▲ 收短").text_xs().text_color(rgb(0x64748B))),
                        )
                        .child(
                            view()
                                .px_2()
                                .py_0p5()
                                .cursor(Cursor::Pointer)
                                .on_press(move |_: &()| {
                                    c_grow
                                        .notif_height
                                        .set((c_grow.notif_height.get() + 110.0).min(580.0));
                                })
                                .child(text("▼ 向下拉伸放大").text_xs().text_color(rgb(0x4F46E5))),
                        ),
                ),
        )
        .into_element()
}

/// Unsaved changes exit confirmation modal with primary `保存并退出`, red `不保存`, and `取消`!
fn render_unsaved_exit_overlay(ctx: &DispatchCtx) -> AnyElement {
    if !ctx.show_exit_modal.get() {
        return view().into_element();
    }
    let modal_doc = &ctx.rtcode_snap.get()["unsavedExitModal"];
    let title = modal_doc["title"]
        .as_str()
        .unwrap_or("未保存的修改")
        .to_owned();
    let msg = modal_doc["message"]
        .as_str()
        .unwrap_or("当前存在未保存的修改，退出前是否保存？")
        .to_owned();

    let c_save = ctx.clone();
    let c_discard = ctx.clone();
    let c_cancel = ctx.clone();

    overlay()
        .child(
            view()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x0F172A66))
                .child(
                    view()
                        .flex()
                        .flex_col()
                        .w(px(400.0))
                        .p_5()
                        .gap_4()
                        .rounded_xl()
                        .bg(rgb(0xFFFFFF))
                        .border_1()
                        .border_color(rgb(0xCBD5E1))
                        .child(
                            text(title)
                                .text_lg()
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(0x0F172A)),
                        )
                        .child(text(msg).text_sm().text_color(rgb(0x475569)))
                        .child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_end()
                                .gap_2()
                                .child(
                                    view()
                                        .px_3()
                                        .py_1p5()
                                        .rounded_md()
                                        .bg(rgb(0xFFFFFF))
                                        .border_1()
                                        .border_color(rgb(0xCBD5E1))
                                        .cursor(Cursor::Pointer)
                                        .on_press(move |_: &()| {
                                            c_cancel.show_exit_modal.set(false);
                                        })
                                        .child(text("取消").text_sm()),
                                )
                                .child(
                                    view()
                                        .px_3()
                                        .py_1p5()
                                        .rounded_md()
                                        .bg(rgb(0xDC2626))
                                        .cursor(Cursor::Pointer)
                                        .on_press(move |_: &()| {
                                            c_discard.shutdown_and_quit();
                                        })
                                        .child(
                                            text("不保存")
                                                .text_sm()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(0xFFFFFF)),
                                        ),
                                )
                                .child(
                                    view()
                                        .px_3p5()
                                        .py_1p5()
                                        .rounded_md()
                                        .bg(rgb(0x6366F1))
                                        .cursor(Cursor::Pointer)
                                        .on_press(move |_: &()| {
                                            c_save.send_event(
                                                "rtcode",
                                                "exit.save_and_quit",
                                                "click",
                                                Value::Null,
                                            );
                                        })
                                        .child(
                                            text("保存并退出")
                                                .text_sm()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(0xFFFFFF)),
                                        ),
                                ),
                        ),
                ),
        )
        .into_element()
}

/// Bottom status bar: solid theme color (`#6366F1`) whenever `dirty` / `tone == "unsaved"`!
fn render_status_bar(ctx: &DispatchCtx) -> AnyElement {
    let mode = ctx.active_mode.get();
    let code_snap = ctx.rtcode_snap.get();
    let link_snap = ctx.rtlink_snap.get();

    let dirty = code_snap["dirty"].as_bool() == Some(true);
    let sb = if mode == "operate" && !dirty {
        &link_snap["statusBar"]
    } else {
        &code_snap["statusBar"]
    };

    let tone = if dirty {
        "unsaved"
    } else {
        sb["tone"].as_str().unwrap_or("idle")
    };
    let head = if dirty {
        "修改未保存"
    } else {
        sb["head"].as_str().unwrap_or("就绪")
    };
    let summary = sb["summary"].as_str().unwrap_or("rtstudio · rtui/v1");

    let (bg_c, fg_c, border_c) = match tone {
        "unsaved" => (0x6366F1, 0xFFFFFF, 0x4F46E5),
        "connected" => (0x059669, 0xFFFFFF, 0x047857),
        "error" => (0xDC2626, 0xFFFFFF, 0xB91C1C),
        _ => (0xFFFFFF, 0x475569, 0xE2E8F0),
    };

    view()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .w_full()
        .px_4()
        .py_1p5()
        .bg(rgb(bg_c))
        .border_t_1()
        .border_color(rgb(border_c))
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .child(
                    text(head.to_owned())
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(fg_c)),
                )
                .child(text(summary.to_owned()).text_xs().text_color(rgb(fg_c))),
        )
        .child(
            text("Native Shell (NSH) · rtui/v1")
                .text_xs()
                .text_color(rgb(fg_c)),
        )
        .into_element()
}

fn render_missing_provider_card(ctx: &DispatchCtx, tool: &str) -> AnyElement {
    let c = ctx.clone();
    view()
        .flex()
        .flex_col()
        .w_full()
        .p_6()
        .gap_3()
        .child(
            view()
                .flex()
                .flex_col()
                .p_5()
                .gap_3()
                .rounded_lg()
                .bg(rgb(0xFFFFFF))
                .border_1()
                .border_color(rgb(0xE2E8F0))
                .child(
                    text(format!("未检测到外部 CLI 工具: {tool}"))
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(
                    text("您可以在「工具链与壳设置」中指定可执行文件路径，或将其放入系统 PATH。")
                        .text_xs()
                        .text_color(rgb(0x64748B)),
                )
                .child(
                    view()
                        .px_3()
                        .py_1p5()
                        .w(px(140.0))
                        .rounded_md()
                        .bg(rgb(0x6366F1))
                        .cursor(Cursor::Pointer)
                        .on_press(move |_: &()| {
                            c.active_mode.set("settings".into());
                        })
                        .child(
                            text("前往设置路径")
                                .text_xs()
                                .text_color(rgb(0xFFFFFF)),
                        ),
                ),
        )
        .into_element()
}

fn render_settings_view(ctx: &DispatchCtx) -> AnyElement {
    let (disc, cfg) = {
        let g = ctx.orch.lock().unwrap();
        (g.discovered.clone(), g.config.clone())
    };

    let mk_tool_row = |tool_name: &'static str,
                       detected: Option<PathBuf>,
                       port: Option<u16>,
                       configured: Option<String>| {
        let status = match (&detected, port) {
            (Some(p), Some(pt)) => format!("已连接 127.0.0.1:{pt} ({})", p.display()),
            (Some(p), None) => format!("已发现文件 ({})", p.display()),
            (None, _) => "未发现 (使用默认探测)".into(),
        };
        let c_pick = ctx.clone();
        view()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .py_2()
            .border_b_1()
            .border_color(rgb(0xF1F5F9))
            .child(
                view()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(
                        text(tool_name.to_owned())
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(text(status).text_xs().text_color(rgb(0x64748B)))
                    .child(
                        text(format!(
                            "自定义路径: {}",
                            configured.unwrap_or_else(|| "自动探测".into())
                        ))
                        .text_xs()
                        .text_color(rgb(0x94A3B8)),
                    ),
            )
            .child(
                view()
                    .px_3()
                    .py_1p5()
                    .rounded_md()
                    .bg(rgb(0xFFFFFF))
                    .border_1()
                    .border_color(rgb(0xCBD5E1))
                    .cursor(Cursor::Pointer)
                    .on_press(move |_: &()| {
                        if let Some(chosen) = rfd::FileDialog::new()
                            .set_title(format!("选择 {tool_name} 可执行文件"))
                            .pick_file()
                        {
                            if let Ok(mut g) = c_pick.orch.lock() {
                                let p_str = Some(chosen.display().to_string());
                                match tool_name {
                                    "rtcode" => g.config.rtcode = p_str,
                                    "rtlink" => g.config.rtlink = p_str,
                                    "rtscope" => g.config.rtscope = p_str,
                                    _ => {}
                                }
                                let _ = g.config.save();
                                g.reconnect();
                                if let Ok(s) = g.call("rtcode", "ui.snapshot", json!({})) {
                                    c_pick.rtcode_snap.set(s);
                                }
                                if let Ok(s) = g.call("rtlink", "ui.snapshot", json!({})) {
                                    c_pick.rtlink_snap.set(s);
                                }
                                if let Ok(s) = g.call("rtscope", "ui.snapshot", json!({})) {
                                    c_pick.rtscope_snap.set(s);
                                }
                            }
                        }
                    })
                    .child(text("指定可执行文件...").text_xs()),
            )
    };

    let c_reconn = ctx.clone();
    scroll()
        .w_full()
        .h_full()
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .p_4()
                .gap_3()
                .child(
                    view()
                        .flex()
                        .flex_col()
                        .w_full()
                        .p_4()
                        .gap_3()
                        .rounded_lg()
                        .bg(rgb(0xFFFFFF))
                        .border_1()
                        .border_color(rgb(0xE2E8F0))
                        .child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    text("外部独立 CLI 引擎连接管理")
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD),
                                )
                                .child(
                                    view()
                                        .px_3()
                                        .py_1p5()
                                        .rounded_md()
                                        .bg(rgb(0x6366F1))
                                        .cursor(Cursor::Pointer)
                                        .on_press(move |_: &()| {
                                            if let Ok(mut g) = c_reconn.orch.lock() {
                                                g.reconnect();
                                                if let Ok(s) =
                                                    g.call("rtcode", "ui.snapshot", json!({}))
                                                {
                                                    c_reconn.rtcode_snap.set(s);
                                                }
                                                if let Ok(s) =
                                                    g.call("rtlink", "ui.snapshot", json!({}))
                                                {
                                                    c_reconn.rtlink_snap.set(s);
                                                }
                                                if let Ok(s) =
                                                    g.call("rtscope", "ui.snapshot", json!({}))
                                                {
                                                    c_reconn.rtscope_snap.set(s);
                                                }
                                            }
                                        })
                                        .child(
                                            text("重新探测并连接")
                                                .text_xs()
                                                .text_color(rgb(0xFFFFFF)),
                                        ),
                                ),
                        )
                        .child(mk_tool_row(
                            "rtcode",
                            disc.rtcode_bin,
                            disc.rtcode_port,
                            cfg.rtcode,
                        ))
                        .child(mk_tool_row(
                            "rtlink",
                            disc.rtlink_bin,
                            disc.rtlink_port,
                            cfg.rtlink,
                        ))
                        .child(mk_tool_row(
                            "rtscope",
                            disc.rtscope_bin,
                            disc.rtscope_port,
                            cfg.rtscope,
                        )),
                ),
        )
        .into_element()
}
