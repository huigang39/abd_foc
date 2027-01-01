use super::*;
use std::time::Instant;

const BELL_DANGER_PERIOD_MS: u32 = 650;
const BELL_WARNING_PERIOD_MS: u32 = 950;
const BELL_DANGER_PEAK_RGB: u32 = 0xFF1A1A;
const BELL_WARNING_PEAK_RGB: u32 = 0xFFE000;

fn bell_lerp_rgb(start: u32, end: u32, amount: f32) -> u32 {
    let t = amount.clamp(0.0, 1.0);
    let ch = |shift: u32| {
        let a = ((start >> shift) & 255) as f32;
        let b = ((end >> shift) & 255) as f32;
        (a + (b - a) * t).round().clamp(0.0, 255.0) as u32
    };
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

fn notification_badge_tone(items: &[ToastItem]) -> &'static str {
    let mut has_warning = false;
    for item in items.iter().filter(|item| !item.resolved) {
        match item.tone.as_str() {
            "danger" | "error" => return "danger",
            "warning" | "warn" => has_warning = true,
            _ => {}
        }
    }
    if has_warning { "warning" } else { "primary" }
}

fn notification_bell_flash_tone(
    items: &[ToastItem],
    unread: u32,
    popover_open: bool,
) -> Option<&'static str> {
    if popover_open || unread == 0 {
        return None;
    }
    let mut has_warning = false;
    for item in items
        .iter()
        .take(unread as usize)
        .filter(|item| !item.resolved)
    {
        match item.tone.as_str() {
            "danger" | "error" => return Some("danger"),
            "warning" | "warn" => has_warning = true,
            _ => {}
        }
    }
    has_warning.then_some("warning")
}

fn bell_pulse_period(flash_tone: Option<&str>) -> u32 {
    match flash_tone {
        Some("danger") => BELL_DANGER_PERIOD_MS,
        Some("warning") => BELL_WARNING_PERIOD_MS,
        _ => 0,
    }
}

fn bell_intensity(seconds: f32, period_ms: u32) -> f32 {
    let wave = (1. + (std::f32::consts::TAU * seconds * 1000. / period_ms as f32).cos()) * 0.5;
    (wave * 1.4 - 0.2).clamp(0.0, 1.0)
}

fn bell_ring_angle(seconds: f32, period_ms: u32) -> f32 {
    let phase = (seconds * 1000. / period_ms as f32).fract();
    if phase < 0.5 {
        let t = phase / 0.5;
        (t * std::f32::consts::TAU * 2.0).sin() * (1.0 - t * 0.55) * 16.0
    } else {
        0.0
    }
}

pub(super) fn render_right_toolbar_strip(
    ctx: &StudioCtx,
    compact_search: Signal<bool>,
    compact: Signal<TopbarCompact>,
) -> AnyElement {
    let init_notif_open = matches!(
        current_launch_config().initial_open_menu.as_deref(),
        Some("notifications" | "demo-notifications")
    );
    let notif_pop = signal(init_notif_open);
    let cmd_search_sig = signal(String::new());
    let cmd_pop_open = signal(false);
    let c_mod_k = ctx.clone();
    on_key_with("mod+k", KeyOptions::default(), move |_| {
        c_mod_k.connection_prompt.set(None);
        if c_mod_k.has_blocking_modal() {
            return;
        }
        c_mod_k.show_connection_settings.set(false);
        c_mod_k.show_remote_collab.set(false);
        cmd_search_sig.set(String::new());
        cmd_pop_open.set(!cmd_pop_open.get_untracked());
    });
    let c_cmd_list = ctx.clone();
    let c_cmd_pick = ctx.clone();
    let c_conn = ctx.clone();
    let c_notif = ctx.clone();
    let kbd_search = if cfg!(target_os = "macos") {
        "⌘K"
    } else {
        "Ctrl+K"
    };
    let kbd_save = if cfg!(target_os = "macos") {
        "⌘S"
    } else {
        "Ctrl+S"
    };

    view()
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .gap_2()
        .window_drag(false)
        .child(command_search_box(
            cmd_search_sig,
            "搜索命令或页面...",
            196.0,
            Some(kbd_search),
            Some(cmd_pop_open),
            Some(compact_search),
            Some("command_palette"),
            false,
            move || {
                let mut entries = Vec::new();
                let wb = c_cmd_list.workbench.get();
                let dev_mode = c_cmd_list.developer_mode.get();
                if let Some(wss) = wb["workspaces"].as_array() {
                    for ws in wss {
                        if !dev_mode && ws["developerOnly"] == true {
                            continue;
                        }
                        let ws_id = ws["id"].as_str().unwrap_or("");
                        let ws_title = ws["title"].as_str().unwrap_or(ws_id);
                        if ws["kind"] == "single_page" {
                            entries.push(CommandSearchEntry {
                                id: format!("workspace:{ws_id}"),
                                label: ws_title.to_owned(),
                                group: "视图与面板".into(),
                                icon: Some("window-panels"),
                                hint: String::new(),
                                keywords: vec![ws_id.to_owned(), ws_title.to_owned()],
                                disabled: false,
                                checked: c_cmd_list.active_workspace.get() == ws_id,
                            });
                        }
                        if let Some(groups) = ws["groups"].as_array() {
                            let pages = ws["pages"].as_array();
                            for grp in groups {
                                let grp_t = grp["title"].as_str().unwrap_or("");
                                let group_name = if grp_t.is_empty() {
                                    ws_title.to_owned()
                                } else {
                                    format!("{ws_title} · {grp_t}")
                                };
                                for item in grp["items"].as_array().into_iter().flatten() {
                                    let Some(pid) = item["id"].as_str() else {
                                        continue;
                                    };
                                    let page_title = item["title"]
                                        .as_str()
                                        .or_else(|| {
                                            pages
                                                .and_then(|list| {
                                                    list.iter().find(|p| p["id"] == pid)
                                                })
                                                .and_then(|p| p["title"].as_str())
                                        })
                                        .unwrap_or(pid);
                                    entries.push(CommandSearchEntry {
                                        id: format!("page:{ws_id}:{pid}"),
                                        label: page_title.to_owned(),
                                        group: group_name.clone(),
                                        icon: Some("configure"),
                                        hint: String::new(),
                                        keywords: vec![
                                            pid.to_owned(),
                                            grp_t.to_owned(),
                                            ws_title.to_owned(),
                                        ],
                                        disabled: false,
                                        checked: c_cmd_list.active_workspace.get() == ws_id
                                            && c_cmd_list
                                                .active_pages
                                                .get()
                                                .get(ws_id)
                                                .is_some_and(|p| p == pid),
                                    });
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
                        id: "act:clear_scope".into(),
                        label: "清空波形".into(),
                        group: "视图与面板".into(),
                        icon: Some("trash"),
                        hint: crate::ui::state::SCOPE_CLEAR_SHORTCUT_LABEL.into(),
                        keywords: vec![
                            "clear".into(),
                            "scope".into(),
                            "waveform".into(),
                            "清空".into(),
                            "波形".into(),
                        ],
                        disabled: c_cmd_list.clearable_scope().is_none(),
                        checked: false,
                    },
                    CommandSearchEntry {
                        id: "act:clear_logs".into(),
                        label: "清空日志".into(),
                        group: "视图与面板".into(),
                        icon: Some("trash"),
                        hint: String::new(),
                        keywords: vec!["clear".into(), "logs".into()],
                        disabled: false,
                        checked: false,
                    },
                ]);
                if dev_mode {
                    entries.push(CommandSearchEntry {
                        id: "act:save".into(),
                        label: "保存工程并生成固件配置".into(),
                        group: "工程与设备".into(),
                        icon: Some("save"),
                        hint: kbd_save.into(),
                        keywords: vec!["save".into(), "project".into()],
                        disabled: false,
                        checked: false,
                    });
                    entries.push(CommandSearchEntry {
                        id: "act:open_components".into(),
                        label: "组件管理".into(),
                        group: "设置".into(),
                        icon: Some("download"),
                        hint: String::new(),
                        keywords: vec!["components".into(), "sdk".into(), "组件".into()],
                        disabled: false,
                        checked: false,
                    });
                }
                let appearance = c_cmd_list.appearance_pref.get();
                entries.extend([
                    CommandSearchEntry {
                        id: "act:open_updates".into(),
                        label: "软件更新".into(),
                        group: "帮助".into(),
                        icon: Some("refresh"),
                        hint: String::new(),
                        keywords: vec!["update".into(), "release".into(), "更新".into()],
                        disabled: false,
                        checked: false,
                    },
                    CommandSearchEntry {
                        id: "act:connect".into(),
                        label: "连接 / 断开设备".into(),
                        group: "工程与设备".into(),
                        icon: Some("connection"),
                        hint: String::new(),
                        keywords: vec!["debugger".into(), "connect".into()],
                        disabled: false,
                        checked: false,
                    },
                    CommandSearchEntry {
                        id: "act:connection_settings".into(),
                        label: "打开连接设置".into(),
                        group: "工程与设备".into(),
                        icon: Some("settings"),
                        hint: String::new(),
                        keywords: vec![
                            "connection".into(),
                            "settings".into(),
                            "debugger".into(),
                            "ethernet".into(),
                            "ethercat".into(),
                            "can".into(),
                            "canopen".into(),
                            "serial".into(),
                            "ota".into(),
                            "连接设置".into(),
                            "连接".into(),
                        ],
                        disabled: false,
                        checked: c_cmd_list.show_connection_settings.get(),
                    },
                    CommandSearchEntry {
                        id: "act:remote_collab".into(),
                        label: "远程控制".into(),
                        group: "工程与设备".into(),
                        icon: Some("repeat"),
                        hint: String::new(),
                        keywords: vec![
                            "remote".into(),
                            "control".into(),
                            "p2p".into(),
                            "ticket".into(),
                            "rtcloud".into(),
                            "远程".into(),
                            "远程控制".into(),
                            "连接码".into(),
                        ],
                        disabled: false,
                        checked: c_cmd_list.show_remote_collab.get(),
                    },
                    CommandSearchEntry {
                        id: "act:toggle_developer_mode".into(),
                        label: if dev_mode {
                            "退出开发者模式".into()
                        } else {
                            "开启开发者模式".into()
                        },
                        group: "设置".into(),
                        icon: Some("settings"),
                        hint: if dev_mode {
                            "已开启"
                        } else {
                            "用户模式"
                        }
                        .into(),
                        keywords: vec![
                            "developer".into(),
                            "dev".into(),
                            "开发者".into(),
                            "工程".into(),
                        ],
                        disabled: false,
                        checked: dev_mode,
                    },
                    CommandSearchEntry {
                        id: "act:screenshot".into(),
                        label: "窗口截屏".into(),
                        group: "视图与面板".into(),
                        icon: Some("camera"),
                        hint: String::new(),
                        keywords: vec![
                            "screenshot".into(),
                            "capture".into(),
                            "png".into(),
                            "截屏".into(),
                            "截图".into(),
                        ],
                        disabled: false,
                        checked: false,
                    },
                    CommandSearchEntry {
                        id: "act:record".into(),
                        label: if c_cmd_list.screen_recording.get().is_recording() {
                            "停止录屏".into()
                        } else {
                            "开始录屏".into()
                        },
                        group: "视图与面板".into(),
                        icon: Some("video"),
                        hint: String::new(),
                        keywords: vec![
                            "record".into(),
                            "video".into(),
                            "mp4".into(),
                            "录屏".into(),
                            "录像".into(),
                        ],
                        disabled: c_cmd_list.screen_recording.get().is_saving(),
                        checked: c_cmd_list.screen_recording.get().is_recording(),
                    },
                    CommandSearchEntry {
                        id: "act:theme_system".into(),
                        label: "主题跟随系统".into(),
                        group: "外观".into(),
                        icon: Some("settings"),
                        hint: String::new(),
                        keywords: vec!["system".into(), "auto".into(), "theme".into()],
                        disabled: false,
                        checked: appearance == AppearanceMode::System,
                    },
                    CommandSearchEntry {
                        id: "act:theme_schedule".into(),
                        label: "主题跟随时间".into(),
                        group: "外观".into(),
                        icon: Some("clock"),
                        hint: "07:00-19:00".into(),
                        keywords: vec![
                            "schedule".into(),
                            "time".into(),
                            "auto".into(),
                            "theme".into(),
                            "时间".into(),
                        ],
                        disabled: false,
                        checked: appearance == AppearanceMode::Schedule,
                    },
                    CommandSearchEntry {
                        id: "act:theme_dark".into(),
                        label: "切换深色主题".into(),
                        group: "外观".into(),
                        icon: Some("moon"),
                        hint: String::new(),
                        keywords: vec!["dark".into(), "theme".into()],
                        disabled: false,
                        checked: appearance == AppearanceMode::Dark,
                    },
                    CommandSearchEntry {
                        id: "act:theme_light".into(),
                        label: "切换浅色主题".into(),
                        group: "外观".into(),
                        icon: Some("sun"),
                        hint: String::new(),
                        keywords: vec!["light".into(), "theme".into()],
                        disabled: false,
                        checked: appearance == AppearanceMode::Light,
                    },
                ]);
                entries
            },
            move |picked| {
                cmd_search_sig.set(String::new());
                if let Some(ws) = picked.strip_prefix("workspace:") {
                    if c_cmd_pick.workspace_allowed(ws) {
                        c_cmd_pick.active_workspace.set(ws.to_owned());
                    }
                } else if let Some(rest) = picked.strip_prefix("page:") {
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
                        "act:clear_scope" => {
                            if let Some(panel) = c_cmd_pick.clearable_scope_untracked() {
                                c_cmd_pick.clear_scope_panel(&panel);
                            }
                        }
                        "act:clear_logs" => c_cmd_pick.call_rtlink("logs.clear", json!({}), None),
                        "act:save" => {
                            c_cmd_pick.execute_action(
                                &json!({"action": "project_save"}),
                                Value::Null,
                                None,
                            );
                        }
                        "act:connect" => {
                            c_cmd_pick.call_rtlink("device.toggle", json!({}), None);
                        }
                        "act:connection_settings" => {
                            c_cmd_pick.connection_prompt.set(None);
                            c_cmd_pick.show_remote_collab.set(false);
                            c_cmd_pick.show_connection_settings.set(true);
                        }
                        "act:remote_collab" => {
                            c_cmd_pick.connection_prompt.set(None);
                            c_cmd_pick.show_connection_settings.set(false);
                            c_cmd_pick.show_remote_collab.set(true);
                        }
                        "act:toggle_developer_mode" => {
                            c_cmd_pick.toggle_developer_mode();
                        }
                        "act:open_components" => {
                            if c_cmd_pick.developer_mode.get_untracked() {
                                c_cmd_pick.show_components.set(true);
                            }
                        }
                        "act:open_updates" => {
                            c_cmd_pick.show_updates.set(true);
                        }
                        "act:screenshot" => {
                            capture::take_screenshot(&c_cmd_pick);
                        }
                        "act:record" => {
                            capture::toggle_recording(&c_cmd_pick);
                        }
                        "act:theme_system" => {
                            c_cmd_pick.set_appearance_mode(AppearanceMode::System);
                        }
                        "act:theme_schedule" => {
                            c_cmd_pick.set_appearance_mode(AppearanceMode::Schedule);
                        }
                        "act:theme_dark" => {
                            c_cmd_pick.set_appearance_mode(AppearanceMode::Dark);
                        }
                        "act:theme_light" => {
                            c_cmd_pick.set_appearance_mode(AppearanceMode::Light);
                        }
                        _ => {}
                    }
                }
            },
        ))
        .child(dynamic(move || {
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
                let tr_dropdown = computed(move || compact.get().transport_dropdown);
                let c_tr = c_conn.clone();
                row = row.child(dynamic(move || {
                    if tr_dropdown.get() {
                        let cur = Value::String(tr_memo.get());
                        let c_dd = c_tr.clone();
                        let act_dd = on_chg.clone();
                        view()
                            .w(px(104.0))
                            .flex_shrink_0()
                            .child(crate::ui::widgets::dropdown_select_plain_with_commit(
                                &cur,
                                &opts,
                                "-",
                                104.0,
                                false,
                                move |next| {
                                    if is_connected_memo.get_untracked() {
                                        c_dd.push_toast(
                                            "warning",
                                            "请先断开设备连接",
                                            "断开后可切换通信方式",
                                        );
                                    } else {
                                        c_dd.execute_action(&act_dd, next, None);
                                    }
                                },
                            ))
                            .into_element()
                    } else {
                        let pairs: Vec<(&str, &str)> = opts
                            .iter()
                            .filter_map(|o| Some((o["value"].as_str()?, o["label"].as_str()?)))
                            .collect();
                        let c_bar = c_tr.clone();
                        let act_bar = on_chg.clone();
                        choice_bar_reactive(
                            move || tr_memo.get(),
                            &pairs,
                            false,
                            false,
                            move |next| {
                                if is_connected_memo.get_untracked() {
                                    c_bar.push_toast(
                                        "warning",
                                        "请先断开设备连接",
                                        "断开后可切换通信方式",
                                    );
                                } else {
                                    c_bar.execute_action(&act_bar, json!(next), None);
                                }
                            },
                        )
                    }
                }));
            }

            if let Some(cb_spec) = topbar
                .get("connectButton")
                .filter(|v| v.is_object())
                .cloned()
            {
                let c_btn = c_conn.clone();
                let connect_lbl = cb_spec["connectLabel"].as_str().unwrap_or("连接").to_owned();
                let disconnect_lbl = cb_spec["disconnectLabel"]
                    .as_str()
                    .unwrap_or("断开")
                    .to_owned();
                let btn_w = estimate_action_btn_width(
                    &[&connect_lbl, &disconnect_lbl, "正在连接...", "正在断开..."],
                    true,
                    false,
                );
                let build_connect_btn =
                    move |c_btn: StudioCtx,
                          cb_spec: Value,
                          connect_lbl: String,
                          disconnect_lbl: String| {
                        dynamic(move || {
                            let connected = is_connected_memo.get();
                            let busy = c_btn.connection_pending.get();
                            let lbl = if busy {
                                if connected {
                                    "正在断开..."
                                } else {
                                    "正在连接..."
                                }
                            } else if connected {
                                disconnect_lbl.as_str()
                            } else {
                                connect_lbl.as_str()
                            };
                            let on_clk = cb_spec["onClick"].clone();
                            let c_tg = c_btn.clone();
                            action_btn_fixed(
                                btn_w,
                                lbl,
                                Some(if busy {
                                    "loader-circle"
                                } else if connected {
                                    "unlink"
                                } else {
                                    "connection"
                                }),
                                if connected {
                                    BtnTone::Danger
                                } else {
                                    BtnTone::Primary
                                },
                                busy,
                                move || {
                                    if !connected
                                        && c_tg.connection_prompt.get_untracked().is_some()
                                    {
                                        c_tg.connection_prompt.set(None);
                                    } else {
                                        c_tg.execute_action(&on_clk, Value::Null, None);
                                    }
                                },
                            )
                        })
                    };
                if let Some(render_prompt) = crate::ui::extension::current().connection_prompt {
                    let prompt_sig = c_conn.connection_prompt;
                    let c_pop_chg = c_conn.clone();
                    let c_pop_body = c_conn.clone();
                    row = row.child(
                        popover()
                            .open(move || {
                                !is_connected_memo.get() && prompt_sig.get().is_some()
                            })
                            .placement(Placement::Bottom)
                            .align(Align::End)
                            .offset(px(6.0))
                            .margin(px(12.0))
                            .on_open_change(move |ev: &PopoverEvent| {
                                if let PopoverEvent::OpenChange(next, reason) = ev
                                    && !*next
                                    && *reason != nsh_base::OpenChangeReason::TriggerPress
                                {
                                    if *reason == nsh_base::OpenChangeReason::Cancel
                                        && c_pop_chg.step_back_connection_records()
                                    {
                                        return;
                                    }
                                    c_pop_chg.connection_prompt.set(None);
                                }
                            })
                            .trigger(build_connect_btn(
                                c_btn,
                                cb_spec,
                                connect_lbl,
                                disconnect_lbl,
                            ))
                            .child(render_prompt(&c_pop_body)),
                    );
                } else {
                    row = row.child(build_connect_btn(
                        c_btn,
                        cb_spec,
                        connect_lbl,
                        disconnect_lbl,
                    ));
                }
            }

            if let Some(sb_spec) = topbar.get("settingsButton").filter(|v| v.is_object()) {
                let lbl = sb_spec["label"].as_str().unwrap_or("连接设置").to_owned();
                let icon = sb_spec["icon"].as_str().unwrap_or("settings").to_owned();
                let settings_icon_only = computed(move || compact.get().settings_icon);
                if let Some(pop_spec) = sb_spec.get("popover").filter(|v| v.is_object()).cloned() {
                    let open_sig = c_conn.show_connection_settings;
                    let c_sb = c_conn.clone();
                    let c_pop = c_conn.clone();
                    let c_marker = c_conn.clone();
                    row = row.child(dynamic(move || {
                        let icon_only = settings_icon_only.get();
                        let c_sb_in = c_sb.clone();
                        let c_pop_in = c_pop.clone();
                        let pop_in = pop_spec.clone();
                        let trigger = view()
                            .focusable(true)
                            .role(AccessibilityRole::Button)
                            .label(lbl.clone())
                            .relative()
                            .app_class(
                                "shadow-2xs transition duration-150 ease-out active:scale-[0.97]",
                            )
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_center()
                            .flex_shrink_0()
                            .h(px(28.0))
                            .when(icon_only, |v| {
                                v.w(px(28.0)).tooltip(topbar_tooltip(&lbl))
                            })
                            .when(!icon_only, |v| v.px_2p5().gap_1p5())
                            .rounded(px(7.0))
                            .cursor(Cursor::Pointer)
                            .bg(move || {
                                if open_sig.get() {
                                    pal::HOVER_SURFACE
                                } else {
                                    pal::RAISED_BG
                                }
                            })
                            .border_1()
                            .border_color(move || {
                                if open_sig.get() {
                                    pal::brand_ink()
                                } else {
                                    pal::control_border()
                                }
                            })
                            .hover(|h| h.bg(pal::HOVER_SURFACE))
                            .when_some(c_marker.guide.marker("settings"), View::child)
                            .child(
                                icon_svg(&icon, 13.5)
                                    .flex_shrink_0()
                                    .text_color(pal::TEXT_PRIMARY),
                            )
                            .when(!icon_only, |v| {
                                v.child(
                                    text(lbl.clone())
                                        .text_xs()
                                        .whitespace_nowrap()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(pal::TEXT_PRIMARY),
                                )
                                .child(
                                    view()
                                        .app_class("transition-transform ease-spring-[520,34]")
                                        .rotate(move || {
                                            if open_sig.get() {
                                                deg(180.0)
                                            } else {
                                                deg(0.0)
                                            }
                                        })
                                        .child(
                                            icon_svg("chevron-down", 12.0)
                                                .text_color(pal::TEXT_MUTED),
                                        ),
                                )
                            });
                        popover()
                            .open(move || open_sig.get())
                            .placement(Placement::Bottom)
                            .align(Align::End)
                            .offset(px(6.0))
                            .margin(px(12.0))
                            .on_open_change(move |ev: &PopoverEvent| {
                                if let PopoverEvent::OpenChange(next, _) = ev {
                                    if *next {
                                        c_sb_in.connection_prompt.set(None);
                                        c_sb_in.show_remote_collab.set(false);
                                    }
                                    open_sig.set(*next);
                                    if *next {
                                        c_sb_in.hit_connection_settings_guide();
                                    }
                                }
                            })
                            .trigger(trigger)
                            .child(crate::ui::renderer::render_connection_settings_popover(
                                &c_pop_in, &pop_in,
                            ))
                            .into_element()
                    }));
                } else {
                    let on_clk = sb_spec["onClick"].clone();
                    let c_sb = c_conn.clone();
                    let c_guide = c_conn.clone();
                    row = row.child(dynamic(move || {
                        let icon_only = settings_icon_only.get();
                        let c_act = c_sb.clone();
                        let clk = on_clk.clone();
                        let inner = if icon_only {
                            button()
                                .accessibility_label(lbl.clone())
                                .app_class(
                                    "shadow-2xs transition duration-150 ease-out active:scale-[0.97]",
                                )
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(28.0))
                                .rounded(px(7.0))
                                .cursor(Cursor::Pointer)
                                .bg(pal::RAISED_BG)
                                .border_1()
                                .border_color(pal::control_border())
                                .hover(|h| h.bg(pal::HOVER_SURFACE))
                                .tooltip(topbar_tooltip(&lbl))
                                .on_press(move || {
                                    c_act.execute_action(&clk, Value::Null, None);
                                    c_act.guide.hit("settings");
                                })
                                .child(icon_svg(&icon, 13.5).text_color(pal::TEXT_PRIMARY))
                                .into_element()
                        } else {
                            action_btn(
                                &lbl,
                                Some(&icon),
                                BtnTone::Outline,
                                false,
                                move || {
                                    c_act.execute_action(&clk, Value::Null, None);
                                    c_act.guide.hit("settings");
                                },
                            )
                        };
                        view()
                            .flex_shrink_0()
                            .when_some(c_guide.guide.anchor("settings"), |v, anchor| {
                                v.element_ref(&anchor)
                            })
                            .child(inner)
                            .into_element()
                    }));
                }
            }

            row.into_element()
        }))
        .child(view().w(px(1.0)).h(px(18.0)).bg(pal::BORDER))
        .child(render_remote_collab_button(&c_notif))
        .child(render_capture_buttons(&c_notif))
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
                .child(render_window_menu_popover(&c_win, move || {
                    win_pop.set(false)
                }))
        })
        .child({
            let unread_for_open = c_notif.unread_count;
            let unread_sig = c_notif.unread_count;
            let notif_list_sig = c_notif.notifications;
            let bell_flash = computed(move || {
                let open = notif_pop.get();
                let unread = unread_sig.get();
                notif_list_sig.with(|items| notification_bell_flash_tone(items, unread, open))
            });
            let bell_period_ms = signal(0_u32);
            let bell_pulse = signal(1.0_f32);
            let bell_angle = signal(0.0_f32);
            effect(move || {
                let next_period = if nsh_core::element::reduce_motion() {
                    0
                } else {
                    bell_pulse_period(bell_flash.get())
                };
                if bell_period_ms.get_untracked() != next_period {
                    bell_period_ms.set(next_period);
                }
            });
            effect(move || {
                let period = bell_period_ms.get();
                bell_pulse.set(1.0);
                bell_angle.set(0.0);
                if period == 0 {
                    return;
                }
                let started = Instant::now();
                spawn(async move {
                    loop {
                        nsh_core::element::next_frame().await;
                        if bell_period_ms.get_untracked() != period {
                            break;
                        }
                        let secs = started.elapsed().as_secs_f32();
                        bell_pulse.set(bell_intensity(secs, period));
                        bell_angle.set(bell_ring_angle(secs, period));
                    }
                });
            });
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
                        .test_id("topbar-notification-bell")
                        .focusable(true)
                        .role(AccessibilityRole::Button)
                        .app_class("group transition-transform ease-spring-[520,30] hover:scale-105 active:scale-90")
                        .relative()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(28.0))
                        .rounded(px(7.0))
                        .cursor(Cursor::Pointer)
                        .bg(move || match bell_flash.get() {
                            Some("danger") => AdaptiveColor::rgb(
                                BELL_DANGER_PEAK_RGB,
                                BELL_DANGER_PEAK_RGB,
                            )
                            .opacity(bell_pulse.get()),
                            Some("warning") => AdaptiveColor::rgb(
                                BELL_WARNING_PEAK_RGB,
                                BELL_WARNING_PEAK_RGB,
                            )
                            .opacity(bell_pulse.get()),
                            _ if notif_pop.get() => pal::HOVER_SURFACE,
                            _ => AdaptiveColor::TRANSPARENT,
                        })
                        .hover(move |h| {
                            h.bg(move || match bell_flash.get() {
                                Some("danger") => AdaptiveColor::rgb(
                                    BELL_DANGER_PEAK_RGB,
                                    BELL_DANGER_PEAK_RGB,
                                ),
                                Some("warning") => AdaptiveColor::rgb(
                                    BELL_WARNING_PEAK_RGB,
                                    BELL_WARNING_PEAK_RGB,
                                ),
                                _ => pal::HOVER_SURFACE,
                            })
                        })
                        .child(
                            view()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rotate(move || deg(bell_angle.get()))
                                .child(
                                    icon_svg("bell", 15.0)
                                        .app_class(
                                            "transition-transform ease-spring-[540,30] group-hover:scale-110",
                                        )
                                        .text_color(move || match bell_flash.get() {
                                            Some("danger") => {
                                                let p = bell_pulse.get();
                                                AdaptiveColor::rgb(
                                                    bell_lerp_rgb(0xE61010, 0xFFFFFF, p),
                                                    bell_lerp_rgb(0xFF4D4D, 0xFFFFFF, p),
                                                )
                                            }
                                            Some("warning") => {
                                                let p = bell_pulse.get();
                                                AdaptiveColor::rgb(
                                                    bell_lerp_rgb(0xC88A00, 0x101319, p),
                                                    bell_lerp_rgb(0xFFD400, 0x101319, p),
                                                )
                                            }
                                            _ => pal::TEXT_SECONDARY,
                                        }),
                                ),
                        )
                        .child(dynamic(move || {
                            let unread = unread_sig.get();
                            let severity =
                                notif_list_sig.with(|items| notification_badge_tone(items));
                            let active_flash = bell_flash.get();
                            let badge_tone = active_flash.unwrap_or(severity);
                            let (bg_c, border_c, fg_c) = match badge_tone {
                                "danger" => (
                                    pal::DANGER,
                                    if active_flash.is_some() {
                                        pal::card_bg()
                                    } else {
                                        pal::DANGER
                                    },
                                    AdaptiveColor::rgb(0xFFFFFF, 0xFFFFFF),
                                ),
                                "warning" => (
                                    pal::WARNING_BADGE,
                                    if active_flash.is_some() {
                                        pal::card_bg()
                                    } else {
                                        pal::WARNING_BADGE_BORDER
                                    },
                                    AdaptiveColor::rgb(0x101319, 0x101319),
                                ),
                                _ => (pal::primary(), pal::primary_border(), pal::primary_fg()),
                            };
                            if unread > 0 {
                                let badge_txt = if unread > 9 {
                                    "9+".to_owned()
                                } else {
                                    unread.to_string()
                                };
                                view()
                                    .pointer_events(PointerEvents::None)
                                    .app_class(
                                        "transition-transform ease-spring-[580,30] starting:scale-75 shadow-2xs",
                                    )
                                    .absolute()
                                    .top(px(-2.5))
                                    .right(px(-2.5))
                                    .min_w(px(14.5))
                                    .h(px(14.5))
                                    .px_1()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .bg(bg_c)
                                    .border_1()
                                    .border_color(border_c)
                                    .child(
                                        text(badge_txt)
                                            .app_class("tabular-nums")
                                            .text_size(px(9.5))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(fg_c),
                                    )
                                    .into_element()
                            } else if matches!(severity, "danger" | "warning") {
                                let dot_c = if severity == "danger" {
                                    pal::DANGER
                                } else {
                                    pal::WARNING_BADGE
                                };
                                view()
                                    .pointer_events(PointerEvents::None)
                                    .absolute()
                                    .top(px(3.5))
                                    .right(px(3.5))
                                    .size(px(7.0))
                                    .rounded_full()
                                    .bg(dot_c)
                                    .into_element()
                            } else {
                                view().into_element()
                            }
                        })),
                )
                .child({
                    let copied_id: Signal<Option<u64>> = signal(None);
                    let last_click: Rc<RefCell<Option<(u64, Instant)>>> =
                        Rc::new(RefCell::new(None));
                    dynamic(move || {
                    let list = c_notif.notifications.get();
                    let copied_now = copied_id.get();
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
                                            .bg(pal::card_subtle())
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
                            r.child(compact_icon_btn("trash", "清空通知", false, move || {
                                c_clr.clear_notifications();
                                c_clr.dismiss_non_loading_toasts();
                            }))
                        });

                    let body = if list.is_empty() {
                        crate::ui::widgets::empty_state_compact("bell", "暂无通知")
                    } else {
                        let mut rows = view().flex().flex_col().w_full();
                        for (idx, n) in list.iter().enumerate() {
                            let (ic_name, raw_col) = toast_kind_icon_and_color(&n.tone);
                            let ic_col = if n.resolved { pal::TEXT_MUTED } else { raw_col };
                            let is_resolved = n.resolved;
                            let nid = n.id;
                            let is_copied = copied_now == Some(nid);
                            let c_rm = c_notif.clone();
                            let age = n.age_label();
                            let n_copy = n.clone();
                            let click_ref = Rc::clone(&last_click);

                            rows = rows.child(
                                view()
                                    .app_class("transition-colors duration-150 ease-out")
                                    .flex()
                                    .flex_row()
                                    .items_start()
                                    .gap_2p5()
                                    .px_3p5()
                                    .py_2p5()
                                    .cursor(Cursor::Pointer)
                                    .on_press(move |e: &PressEvent| {
                                        let now = Instant::now();
                                        let double = {
                                            let prev = click_ref.borrow();
                                            let same = prev.as_ref().is_none_or(|(i, _)| *i == nid);
                                            (e.clicks >= 2 && same)
                                                || prev.as_ref().is_some_and(|(i, at)| {
                                                    *i == nid
                                                        && now.duration_since(*at)
                                                            <= Duration::from_millis(400)
                                                })
                                        };
                                        if double {
                                            *click_ref.borrow_mut() = None;
                                            super::notifications::copy_notification_item(
                                                &n_copy, copied_id,
                                            );
                                        } else {
                                            *click_ref.borrow_mut() = Some((nid, now));
                                        }
                                    })
                                    .when(is_resolved, |r| r.opacity(0.75))
                                    .when(idx > 0, |r| r.border_t_1().border_color(pal::BORDER))
                                    .hover(|h| h.bg(pal::card_subtle()))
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
                                                    .items_center()
                                                    .justify_between()
                                                    .gap_2()
                                                    .child(
                                                        text(n.title.clone())
                                                            .flex_1()
                                                            .min_w(px(0.))
                                                            .truncate()
                                                            .text_size(px(13.0))
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_color(if is_resolved {
                                                                pal::TEXT_SECONDARY
                                                            } else {
                                                                pal::TEXT_PRIMARY
                                                            }),
                                                    )
                                                    .when(is_resolved, |hdr| {
                                                        hdr.child(crate::ui::widgets::status_badge(
                                                            "已解决",
                                                            "neutral",
                                                        ))
                                                    })
                                                    .child(
                                                        text(if is_copied {
                                                            "已复制".to_owned()
                                                        } else {
                                                            age
                                                        })
                                                        .app_class("tabular-nums")
                                                        .text_size(px(11.0))
                                                        .when(is_copied, |t| {
                                                            t.font_weight(FontWeight::SEMIBOLD)
                                                        })
                                                        .flex_shrink_0()
                                                        .text_color(if is_copied {
                                                            pal::SUCCESS
                                                        } else {
                                                            pal::TEXT_FAINT
                                                        }),
                                                    ),
                                            )
                                            .when(!n.detail.is_empty(), |v| {
                                                v.child(
                                                    text(n.summary())
                                                        .w_full()
                                                        .truncate()
                                                        .app_class("tabular-nums")
                                                        .text_size(px(12.0))
                                                        .text_color(pal::TEXT_MUTED),
                                                )
                                            })
                                            .child(render_capture_or_detail_actions(
                                                &c_notif,
                                                n,
                                                Some(notif_pop),
                                            )),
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
                                                icon_svg("close", 12.5).text_color(pal::TEXT_MUTED),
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
                        .border_color(pal::control_border())
                        .app_class(crate::ui::theme::POPOVER_CLASS)
                        .child(header)
                        .child(body)
                        .into_element()
                    })
                })
        })
        .into_element()
}

fn topbar_tooltip(label: &str) -> AnyElement {
    view()
        .px_2()
        .py_1()
        .rounded(px(5.5))
        .bg(pal::POPOVER_BG)
        .border_1()
        .border_color(pal::control_border())
        .app_class(crate::ui::theme::TOOLTIP_CLASS)
        .child(
            text(label.to_owned())
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal::TEXT_PRIMARY),
        )
        .into_element()
}

fn render_capture_buttons(ctx: &StudioCtx) -> AnyElement {
    let c_shot = ctx.clone();
    let c_rec = ctx.clone();
    let rec_sig = ctx.screen_recording;

    view()
        .flex()
        .flex_row()
        .items_center()
        .gap_1()
        .child(
            button()
                .accessibility_label("截屏")
                .app_class("transition duration-150 ease-out active:scale-90")
                .flex()
                .items_center()
                .justify_center()
                .size(px(28.0))
                .rounded(px(7.0))
                .cursor(Cursor::Pointer)
                .hover(|h| h.bg(pal::HOVER_SURFACE))
                .tooltip(topbar_tooltip("截屏 (默认复制到剪贴板, 可确认存入数据库)"))
                .on_press(move || capture::take_screenshot(&c_shot))
                .child(icon_svg("camera", 15.0).text_color(pal::TEXT_SECONDARY)),
        )
        .child(dynamic(move || {
            let phase = rec_sig.get();
            let c_toggle = c_rec.clone();
            match phase {
                capture::ScreenRecordingPhase::Idle => button()
                    .accessibility_label("录屏")
                    .app_class("transition duration-150 ease-out active:scale-90")
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(28.0))
                    .rounded(px(7.0))
                    .cursor(Cursor::Pointer)
                    .hover(|h| h.bg(pal::HOVER_SURFACE))
                    .tooltip(topbar_tooltip("录屏 (默认复制到剪贴板, 可确认存入数据库)"))
                    .on_press(move || capture::toggle_recording(&c_toggle))
                    .child(icon_svg("video", 15.0).text_color(pal::TEXT_SECONDARY))
                    .into_element(),
                capture::ScreenRecordingPhase::Recording { elapsed_secs, .. } => {
                    let elapsed = capture::format_elapsed(elapsed_secs);
                    button()
                        .accessibility_label("停止录屏")
                        .selected(true)
                        .app_class("transition duration-150 ease-out active:scale-90")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(28.0))
                        .rounded(px(7.0))
                        .bg(pal::DANGER_SOFT)
                        .border_1()
                        .border_color(pal::DANGER_BORDER)
                        .cursor(Cursor::Pointer)
                        .hover(|h| h.bg(pal::DANGER_SOFT))
                        .tooltip(topbar_tooltip(&format!(
                            "正在录屏 {elapsed} · 点击停止并保存"
                        )))
                        .on_press(move || capture::toggle_recording(&c_toggle))
                        .child(
                            view()
                                .when(!nsh_core::element::reduce_motion(), |v| {
                                    v.app_class("animate-pulse")
                                })
                                .size(px(9.0))
                                .rounded(px(2.0))
                                .bg(pal::DANGER),
                        )
                        .into_element()
                }
                capture::ScreenRecordingPhase::Saving => button()
                    .accessibility_label("正在保存录屏")
                    .disabled(true)
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(28.0))
                    .rounded(px(7.0))
                    .bg(pal::MUTED_BG)
                    .border_1()
                    .border_color(pal::BORDER)
                    .opacity(0.65)
                    .tooltip(topbar_tooltip("正在保存录屏..."))
                    .child(
                        view()
                            .size(px(14.5))
                            .flex()
                            .items_center()
                            .justify_center()
                            .app_class("animate-spin")
                            .child(icon_svg("loader-circle", 14.5).text_color(pal::TEXT_MUTED)),
                    )
                    .into_element(),
            }
        }))
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{
        ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId, PressEvent,
        element::Root,
    };

    type ToolbarStepFn = Box<dyn FnOnce(&StudioCtx)>;
    thread_local! {
        static TOOLBAR_STEP: std::cell::RefCell<Option<ToolbarStepFn>> =
            const { std::cell::RefCell::new(None) };
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct ToolbarStabilityProps {}

    #[component]
    fn ToolbarStabilityFixture(
        _props: ToolbarStabilityProps,
        _cx: Scope<NoEvent>,
    ) -> impl IntoElement {
        let workbench = json!({
            "aliases": {},
            "topbar": {
                "transport": {
                    "valuePath": "$link/transport",
                    "options": [
                        {"value": "debugger", "label": "调试器"},
                        {"value": "ethernet", "label": "以太网"},
                        {"value": "can", "label": "CAN"},
                        {"value": "serial", "label": "串口"}
                    ],
                    "onChange": {}
                },
                "connectButton": {
                    "connectedPath": "$link/connected",
                    "connectLabel": "连接设备",
                    "disconnectLabel": "断开设备",
                    "onClick": {}
                },
                "settingsButton": {
                    "label": "连接设置",
                    "icon": "settings"
                }
            },
            "workspaces": []
        });
        let ctx = StudioCtx::new_headless(workbench, false);
        ctx.link_fast.set(Rc::new(
            json!({"transport": "debugger", "connected": false}),
        ));
        let compact_search = signal(false);
        let compact = signal(TopbarCompact::default());
        let c_driver = ctx.clone();
        view()
            .flex()
            .flex_row()
            .items_center()
            .justify_end()
            .w_full()
            .h(px(46.0))
            .px_3()
            .child(view().test_id("topbar-driver").on_press(move || {
                if let Some(f) = TOOLBAR_STEP.with(|slot| slot.borrow_mut().take()) {
                    f(&c_driver);
                }
            }))
            .child(render_right_toolbar_strip(&ctx, compact_search, compact))
    }

    #[test]
    fn connection_toolbar_buttons_stay_pinned_across_connect_and_recording_states() {
        let mut core = Core::new(ApproxTextEngine, Size::new(px(1400.0), px(80.0)));
        core.mount_root(&Root::new::<ToolbarStabilityFixture>(
            ToolbarStabilityProps::default,
        ));
        let mut items = core.commit().expect("initial toolbar mount").items;
        let driver = items
            .iter()
            .find_map(|item| match item {
                MountItem::ViewProps { id, props }
                    if props.test_id.as_deref() == Some("topbar-driver") =>
                {
                    Some(*id)
                }
                _ => None,
            })
            .expect("driver node");

        let find_text_pos =
            |core: &Core<ApproxTextEngine>, items: &[MountItem], needle: &str| -> (f32, f32) {
                let id = items
                    .iter()
                    .rev()
                    .find_map(|item| match item {
                        MountItem::Text { id, text, .. }
                            if text.text.as_str() == needle && core.measure(*id).is_some() =>
                        {
                            Some(*id)
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("missing text {needle:?}"));
                let b = core.measure(id).unwrap();
                (b.page.x.0, b.page.y.0)
            };

        let find_button_box = |core: &Core<ApproxTextEngine>,
                               items: &[MountItem],
                               needle: &str|
         -> (f32, f32, f32, f32) {
            let text_id = items
                .iter()
                .rev()
                .find_map(|item| match item {
                    MountItem::Text { id, text, .. }
                        if text.text.as_str() == needle && core.measure(*id).is_some() =>
                    {
                        Some(*id)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing button text {needle:?}"));
            let mut cur = text_id;
            for _ in 0..2 {
                cur = items
                    .iter()
                    .rev()
                    .find_map(|item| match item {
                        MountItem::Insert {
                            parent: p, child, ..
                        } if *child == cur => Some(*p),
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("missing button ancestor for {needle:?}"));
            }
            let b = core.measure(cur).unwrap();
            (
                b.page.x.0,
                b.page.y.0,
                b.frame.size.width.0,
                b.frame.size.height.0,
            )
        };

        let run_step = |core: &mut Core<ApproxTextEngine>,
                        driver: NodeId,
                        items: &mut Vec<MountItem>,
                        f: ToolbarStepFn| {
            TOOLBAR_STEP.with(|slot| *slot.borrow_mut() = Some(f));
            assert!(core.component_event(
                driver,
                EventKind::Press,
                &EventPayload::Press(PressEvent::default()),
            ));
            if let Some(batch) = core.commit() {
                items.extend(batch.items);
            }
        };

        let snapshot = |core: &Core<ApproxTextEngine>, items: &[MountItem], conn_label: &str| {
            (
                find_text_pos(core, items, "调试器"),
                find_text_pos(core, items, "以太网"),
                find_text_pos(core, items, "CAN"),
                find_text_pos(core, items, "串口"),
                find_button_box(core, items, conn_label),
                find_text_pos(core, items, "连接设置"),
            )
        };

        let assert_pinned = |phase: &str,
                             base: (
            (f32, f32),
            (f32, f32),
            (f32, f32),
            (f32, f32),
            (f32, f32, f32, f32),
            (f32, f32),
        ),
                             cur: (
            (f32, f32),
            (f32, f32),
            (f32, f32),
            (f32, f32),
            (f32, f32, f32, f32),
            (f32, f32),
        )| {
            let eq2 =
                |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 0.5 && (a.1 - b.1).abs() < 0.5;
            let eq4 = |a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)| {
                (a.0 - b.0).abs() < 0.5
                    && (a.1 - b.1).abs() < 0.5
                    && (a.2 - b.2).abs() < 0.5
                    && (a.3 - b.3).abs() < 0.5
            };
            assert!(
                eq2(base.0, cur.0)
                    && eq2(base.1, cur.1)
                    && eq2(base.2, cur.2)
                    && eq2(base.3, cur.3)
                    && eq4(base.4, cur.4)
                    && eq2(base.5, cur.5),
                "{phase}: toolbar shifted from {base:?} to {cur:?}"
            );
        };

        let base = snapshot(&core, &items, "连接设备");

        run_step(
            &mut core,
            driver,
            &mut items,
            Box::new(|ctx| {
                ctx.connection_pending.set(true);
            }),
        );
        assert_pinned("connecting", base, snapshot(&core, &items, "正在连接..."));

        run_step(
            &mut core,
            driver,
            &mut items,
            Box::new(|ctx| {
                ctx.link_fast
                    .set(Rc::new(json!({"transport": "debugger", "connected": true})));
                ctx.connection_pending.set(false);
            }),
        );
        assert_pinned("connected", base, snapshot(&core, &items, "断开设备"));

        run_step(
            &mut core,
            driver,
            &mut items,
            Box::new(|ctx| {
                ctx.connection_pending.set(true);
            }),
        );
        assert_pinned(
            "disconnecting",
            base,
            snapshot(&core, &items, "正在断开..."),
        );

        run_step(
            &mut core,
            driver,
            &mut items,
            Box::new(|ctx| {
                ctx.connection_pending.set(false);
                ctx.screen_recording
                    .set(capture::ScreenRecordingPhase::Recording {
                        started_at: std::time::Instant::now(),
                        elapsed_secs: 75,
                        path: std::path::PathBuf::from("capture.mp4"),
                    });
            }),
        );
        assert_pinned("recording", base, snapshot(&core, &items, "断开设备"));

        run_step(
            &mut core,
            driver,
            &mut items,
            Box::new(|ctx| {
                ctx.screen_recording
                    .set(capture::ScreenRecordingPhase::Saving);
            }),
        );
        assert_pinned(
            "saving_recording",
            base,
            snapshot(&core, &items, "断开设备"),
        );

        run_step(
            &mut core,
            driver,
            &mut items,
            Box::new(|ctx| {
                ctx.push_toast("warning", "请先保存当前工程", "");
            }),
        );
        assert_pinned(
            "bell_flashing_warning",
            base,
            snapshot(&core, &items, "断开设备"),
        );

        run_step(
            &mut core,
            driver,
            &mut items,
            Box::new(|ctx| {
                ctx.push_toast("danger", "连接设备失败", "未检测到调试器");
            }),
        );
        assert_pinned(
            "bell_flashing_danger",
            base,
            snapshot(&core, &items, "断开设备"),
        );
    }

    #[test]
    fn notification_badge_tone_prioritizes_error_then_warning_then_primary() {
        let mk = |id: u64, tone: &str| ToastItem {
            id,
            key: None,
            tone: tone.into(),
            resolved: false,
            title: String::new(),
            detail: String::new(),
            progress: None,
            created_at: std::time::Instant::now(),
        };
        assert_eq!(notification_badge_tone(&[]), "primary");
        assert_eq!(
            notification_badge_tone(&[mk(1, "info"), mk(2, "success")]),
            "primary"
        );
        assert_eq!(
            notification_badge_tone(&[mk(1, "info"), mk(2, "warning")]),
            "warning"
        );
        assert_eq!(
            notification_badge_tone(&[mk(1, "warning"), mk(2, "danger")]),
            "danger"
        );
        assert_eq!(notification_badge_tone(&[mk(1, "error")]), "danger");
    }

    #[test]
    fn notification_bell_flashes_for_unread_host_warnings_and_errors_until_read_or_resolved() {
        let mk = |id: u64, tone: &str, resolved: bool| ToastItem {
            id,
            key: None,
            tone: tone.into(),
            resolved,
            title: String::new(),
            detail: String::new(),
            progress: None,
            created_at: std::time::Instant::now(),
        };
        assert_eq!(notification_bell_flash_tone(&[], 0, false), None);
        assert_eq!(bell_pulse_period(None), 0);

        let info_only = [mk(1, "info", false), mk(2, "success", false)];
        assert_eq!(notification_bell_flash_tone(&info_only, 2, false), None);

        let unread_warn = [mk(3, "warning", false), mk(1, "info", false)];
        assert_eq!(
            notification_bell_flash_tone(&unread_warn, 1, false),
            Some("warning")
        );
        assert_eq!(
            bell_pulse_period(notification_bell_flash_tone(&unread_warn, 1, false)),
            BELL_WARNING_PERIOD_MS
        );
        assert_eq!(notification_bell_flash_tone(&unread_warn, 1, true), None);
        assert_eq!(notification_bell_flash_tone(&unread_warn, 0, false), None);

        let unread_err_and_warn = [mk(4, "warning", false), mk(3, "danger", false)];
        assert_eq!(
            notification_bell_flash_tone(&unread_err_and_warn, 2, false),
            Some("danger")
        );
        assert_eq!(
            bell_pulse_period(notification_bell_flash_tone(&unread_err_and_warn, 2, false)),
            BELL_DANGER_PERIOD_MS
        );

        let new_info_after_read_err = [mk(5, "success", false), mk(3, "danger", false)];
        assert_eq!(
            notification_bell_flash_tone(&new_info_after_read_err, 1, false),
            None
        );

        let resolved_err = [mk(6, "danger", true)];
        assert_eq!(notification_bell_flash_tone(&resolved_err, 1, false), None);
        assert_eq!(bell_intensity(0.0, BELL_DANGER_PERIOD_MS), 1.0);
        assert_eq!(
            bell_intensity(BELL_DANGER_PERIOD_MS as f32 / 2000.0, BELL_DANGER_PERIOD_MS),
            0.0
        );
        assert_eq!(bell_lerp_rgb(0xFF4D4D, 0xFFFFFF, 1.0), 0xFFFFFF);
        assert!(
            bell_ring_angle(
                BELL_DANGER_PERIOD_MS as f32 * 0.0000625,
                BELL_DANGER_PERIOD_MS
            ) > 14.0
        );
        assert_eq!(
            bell_ring_angle(
                BELL_DANGER_PERIOD_MS as f32 * 0.00075,
                BELL_DANGER_PERIOD_MS
            ),
            0.0
        );

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct BellCtxProbeProps {}

        #[component]
        fn BellCtxProbe(_props: BellCtxProbeProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let ctx = StudioCtx::new_headless(json!({"workspaces": []}), false);
            ctx.notify_input_warning("输入超出范围", "最大 10");
            assert_eq!(ctx.unread_count.get_untracked(), 1);
            ctx.notify_input_warning("输入超出范围", "最大 20");
            assert_eq!(ctx.unread_count.get_untracked(), 1);
            assert_eq!(
                ctx.notifications.with(|items| {
                    notification_bell_flash_tone(items, ctx.unread_count.get_untracked(), false)
                }),
                Some("warning")
            );
            ctx.clear_input_warning();
            assert_eq!(
                ctx.notifications.with(|items| {
                    notification_bell_flash_tone(items, ctx.unread_count.get_untracked(), false)
                }),
                None
            );
            view()
        }

        let mut core = Core::new(ApproxTextEngine, Size::new(px(120.0), px(40.0)));
        core.mount_root(&Root::new::<BellCtxProbe>(BellCtxProbeProps::default));
        let _ = core.commit();
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct ConnectPopoverToolbarProps {}

    #[component]
    fn ConnectPopoverToolbarFixture(
        _props: ConnectPopoverToolbarProps,
        _cx: Scope<NoEvent>,
    ) -> impl IntoElement {
        let doc = crate::ui::workbench::load_repo_workbench();
        let ctx = StudioCtx::new_headless(doc, true);
        ctx.link_fast.set(Rc::new(
            json!({"transport": "debugger", "connected": false}),
        ));
        ctx.link_full.set(Rc::new(json!({
            "transport": "debugger",
            "connected": false,
            "connection": {
                "debuggerProbe": "609021416",
                "probes": [
                    {"value": "609021416", "label": "J-Link Pro · 609021416", "note": "USB"}
                ],
                "debuggerDevice": "STM32H745II",
                "debuggerInterface": "swd",
                "debuggerMode": "hss",
                "debuggerSpeedKhz": 4000,
                "sampleHz": 1000
            }
        })));
        let compact_search = signal(false);
        let compact = signal(TopbarCompact::default());
        let c_driver = ctx.clone();
        view()
            .flex()
            .flex_row()
            .items_center()
            .justify_end()
            .w_full()
            .h(px(46.0))
            .px_3()
            .child(view().test_id("connect-pop-driver").on_press(move || {
                if let Some(f) = TOOLBAR_STEP.with(|slot| slot.borrow_mut().take()) {
                    f(&c_driver);
                }
            }))
            .child(render_right_toolbar_strip(&ctx, compact_search, compact))
    }

    #[test]
    fn connect_button_toggles_anchored_popover_and_excludes_connection_settings() {
        crate::install();
        let mut core = Core::new(ApproxTextEngine, Size::new(px(1400.0), px(720.0)));
        core.mount_root(&Root::new::<ConnectPopoverToolbarFixture>(
            ConnectPopoverToolbarProps::default,
        ));
        let mut all_items = core.commit().expect("initial toolbar mount").items;

        let driver = all_items
            .iter()
            .find_map(|item| match item {
                MountItem::ViewProps { id, props }
                    if props.test_id.as_deref() == Some("connect-pop-driver") =>
                {
                    Some(*id)
                }
                _ => None,
            })
            .expect("driver");

        let find_pressable =
            |core: &Core<ApproxTextEngine>, items: &[MountItem], needle: &str| -> NodeId {
                let text_id = items
                    .iter()
                    .find_map(|item| match item {
                        MountItem::Text { id, text, .. }
                            if text.text.as_str() == needle && core.measure(*id).is_some() =>
                        {
                            Some(*id)
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("missing text {needle:?}"));
                let mut cur = text_id;
                loop {
                    if core.listens(cur, EventKind::Press) {
                        return cur;
                    }
                    cur = items
                        .iter()
                        .rev()
                        .find_map(|item| match item {
                            MountItem::Insert {
                                parent: p, child, ..
                            } if *child == cur => Some(*p),
                            _ => None,
                        })
                        .unwrap_or_else(|| panic!("missing pressable ancestor for {needle:?}"));
                }
            };

        let run_step =
            |core: &mut Core<ApproxTextEngine>, items: &mut Vec<MountItem>, f: ToolbarStepFn| {
                TOOLBAR_STEP.with(|slot| *slot.borrow_mut() = Some(f));
                assert!(core.component_event(
                    driver,
                    EventKind::Press,
                    &EventPayload::Press(PressEvent::default()),
                ));
                if let Some(batch) = core.commit() {
                    items.extend(batch.items);
                }
            };

        let connect_btn = find_pressable(&core, &all_items, "连接设备");
        let settings_btn = find_pressable(&core, &all_items, "连接设置");

        assert!(core.component_event(
            connect_btn,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default()),
        ));
        let opened_batch = core.commit().expect("connect popover opened");
        all_items.extend(opened_batch.items.iter().cloned());

        let prompt_open = Rc::new(std::cell::Cell::new(false));
        let chk = Rc::clone(&prompt_open);
        run_step(
            &mut core,
            &mut all_items,
            Box::new(move |ctx| chk.set(ctx.connection_prompt.get_untracked().is_some())),
        );
        assert!(
            prompt_open.get(),
            "clicking connect button should open popover"
        );
        assert!(
            opened_batch.items.iter().any(
                |item| matches!(item, MountItem::Text { text, .. } if text.text.as_str() == "编号标记 (选填)")
            ),
            "connect popover form should be mounted"
        );

        assert!(core.component_event(
            connect_btn,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default()),
        ));
        if let Some(batch) = core.commit() {
            all_items.extend(batch.items);
        }
        let prompt_closed = Rc::new(std::cell::Cell::new(false));
        let chk = Rc::clone(&prompt_closed);
        run_step(
            &mut core,
            &mut all_items,
            Box::new(move |ctx| chk.set(ctx.connection_prompt.get_untracked().is_none())),
        );
        assert!(
            prompt_closed.get(),
            "clicking connect button again should toggle popover closed"
        );

        assert!(core.component_event(
            connect_btn,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default()),
        ));
        if let Some(batch) = core.commit() {
            all_items.extend(batch.items);
        }
        assert!(core.component_event(
            settings_btn,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default()),
        ));
        if let Some(batch) = core.commit() {
            all_items.extend(batch.items);
        }
        let state_pair = Rc::new(std::cell::Cell::new((true, false)));
        let chk = Rc::clone(&state_pair);
        run_step(
            &mut core,
            &mut all_items,
            Box::new(move |ctx| {
                chk.set((
                    ctx.connection_prompt.get_untracked().is_some(),
                    ctx.show_connection_settings.get_untracked(),
                ));
            }),
        );
        assert_eq!(
            state_pair.get(),
            (false, true),
            "opening connection settings should close connect device popover"
        );

        assert!(core.component_event(
            connect_btn,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default()),
        ));
        if let Some(batch) = core.commit() {
            all_items.extend(batch.items);
        }
        let state_pair2 = Rc::new(std::cell::Cell::new((false, true)));
        let chk = Rc::clone(&state_pair2);
        run_step(
            &mut core,
            &mut all_items,
            Box::new(move |ctx| {
                chk.set((
                    ctx.connection_prompt.get_untracked().is_some(),
                    ctx.show_connection_settings.get_untracked(),
                ));
            }),
        );
        assert_eq!(
            state_pair2.get(),
            (true, false),
            "opening connect device popover should close connection settings"
        );

        let stepped = Rc::new(std::cell::Cell::new((false, true)));
        let chk = Rc::clone(&stepped);
        run_step(
            &mut core,
            &mut all_items,
            Box::new(move |ctx| {
                ctx.connection_prompt.set(Some(json!({
                    "recordsDb": "demo.sqlite3",
                    "records": { "sessions": [], "calibrations": [] }
                })));
                let first = ctx.step_back_connection_records();
                let second = ctx.step_back_connection_records();
                chk.set((first, second));
            }),
        );
        assert_eq!(
            stepped.get(),
            (true, false),
            "step_back_connection_records should unwind records view once"
        );
    }
}
