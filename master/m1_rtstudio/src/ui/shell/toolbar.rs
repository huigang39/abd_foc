use super::*;

pub(super) fn render_right_toolbar_strip(
    ctx: &StudioCtx,
    compact_search: Signal<bool>,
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
        if c_mod_k.has_blocking_modal() {
            return;
        }
        c_mod_k.show_connection_settings.set(false);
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
                        keywords: vec!["jlink".into(), "connect".into()],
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
                            "jlink".into(),
                            "ethercat".into(),
                            "canfd".into(),
                            "serial".into(),
                            "连接设置".into(),
                            "连接".into(),
                        ],
                        disabled: false,
                        checked: c_cmd_list.show_connection_settings.get(),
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
                            c_cmd_pick.show_connection_settings.set(true);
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
                row = row.child(choice_bar_reactive(
                    move || tr_memo.get(),
                    &pairs,
                    false,
                    false,
                    move |next| {
                        if is_connected_memo.get_untracked() {
                            c_tr.push_toast("warning", "请先断开设备连接", "断开后可切换通信方式");
                        } else {
                            c_tr.execute_action(&on_chg, json!(next), None);
                        }
                    },
                ));
            }

            if let Some(cb_spec) = topbar
                .get("connectButton")
                .filter(|v| v.is_object())
                .cloned()
            {
                let c_btn = c_conn.clone();
                row = row.child(dynamic(move || {
                    let connected = is_connected_memo.get();
                    let busy = c_btn.connection_pending.get();
                    let lbl = if busy {
                        if connected {
                            "正在断开..."
                        } else {
                            "正在连接..."
                        }
                    } else if connected {
                        cb_spec["disconnectLabel"].as_str().unwrap_or("断开")
                    } else {
                        cb_spec["connectLabel"].as_str().unwrap_or("连接")
                    };
                    let on_clk = cb_spec["onClick"].clone();
                    let c_tg = c_btn.clone();
                    action_btn(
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
                            c_tg.execute_action(&on_clk, Value::Null, None);
                        },
                    )
                }));
            }

            if let Some(sb_spec) = topbar.get("settingsButton").filter(|v| v.is_object()) {
                let lbl = sb_spec["label"].as_str().unwrap_or("连接设置");
                let icon = sb_spec["icon"].as_str().unwrap_or("settings");
                if let Some(pop_spec) = sb_spec.get("popover").filter(|v| v.is_object()).cloned() {
                    let open_sig = c_conn.show_connection_settings;
                    let c_sb = c_conn.clone();
                    let c_pop = c_conn.clone();
                    row = row.child(
                        popover()
                            .open(move || open_sig.get())
                            .placement(Placement::Bottom)
                            .align(Align::End)
                            .offset(px(6.0))
                            .margin(px(12.0))
                            .on_open_change(move |ev: &PopoverEvent| {
                                if let PopoverEvent::OpenChange(next, _) = ev {
                                    open_sig.set(*next);
                                    if *next {
                                        c_sb.hit_connection_settings_guide();
                                    }
                                }
                            })
                            .trigger(
                                view()
                                    .focusable(true)
                                    .role(AccessibilityRole::Button)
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
                                    .px_2p5()
                                    .gap_1p5()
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
                                    .when_some(c_conn.guide.marker("settings"), View::child)
                                    .child(
                                        icon_svg(icon, 13.5)
                                            .flex_shrink_0()
                                            .text_color(pal::TEXT_PRIMARY),
                                    )
                                    .child(
                                        text(lbl.to_owned())
                                            .text_xs()
                                            .whitespace_nowrap()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(pal::TEXT_PRIMARY),
                                    )
                                    .child(
                                        view()
                                            .app_class(
                                                "transition-transform duration-150 ease-out",
                                            )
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
                                    ),
                            )
                            .child(crate::ui::renderer::render_connection_settings_popover(
                                &c_pop, &pop_spec,
                            )),
                    );
                } else {
                    let on_clk = sb_spec["onClick"].clone();
                    let c_sb = c_conn.clone();
                    row = row.child(
                        view()
                            .flex_shrink_0()
                            .when_some(c_conn.guide.anchor("settings"), |v, anchor| {
                                v.element_ref(&anchor)
                            })
                            .child(action_btn(
                                lbl,
                                Some(icon),
                                BtnTone::Outline,
                                false,
                                move || {
                                    c_sb.execute_action(&on_clk, Value::Null, None);
                                    c_sb.guide.hit("settings");
                                },
                            )),
                    );
                }
            }

            row.into_element()
        }))
        .child(view().w(px(1.0)).h(px(18.0)).bg(pal::BORDER))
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
                                    .bg(pal::primary())
                                    .border_1()
                                    .border_color(pal::primary_border())
                                    .child(
                                        text(badge_txt)
                                            .app_class("tabular-nums")
                                            .text_size(px(9.5))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(pal::primary_fg()),
                                    )
                                    .into_element()
                            } else {
                                view().into_element()
                            }
                        })),
                )
                .child(dynamic(move || {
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
                                        c_clr.dismiss_non_loading_toasts();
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
                                                    .items_baseline()
                                                    .justify_between()
                                                    .gap_2()
                                                    .child(
                                                        text(n.title.clone())
                                                            .flex_1()
                                                            .min_w(px(0.))
                                                            .truncate()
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
                        .app_class("shadow-lg")
                        .child(header)
                        .child(body)
                        .into_element()
                }))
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
        .app_class("shadow-md")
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
                        .app_class("transition duration-150 ease-out active:scale-95")
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_center()
                        .gap_1p5()
                        .h(px(28.0))
                        .px_2()
                        .rounded(px(7.0))
                        .bg(pal::DANGER_SOFT)
                        .border_1()
                        .border_color(pal::DANGER_BORDER)
                        .cursor(Cursor::Pointer)
                        .hover(|h| h.bg(pal::DANGER_SOFT))
                        .tooltip(topbar_tooltip("点击停止录屏并保存"))
                        .on_press(move || capture::toggle_recording(&c_toggle))
                        .child(view().size(px(7.0)).rounded_full().bg(pal::DANGER))
                        .child(
                            text(elapsed)
                                .app_class("tabular-nums")
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::DANGER),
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
