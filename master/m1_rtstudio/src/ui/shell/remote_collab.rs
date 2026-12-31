use super::*;
use crate::ui::widgets::{action_btn_flex, editable_input};
use nsh_core::element::{clipboard_text, element_ref, set_clipboard_text};

fn path_badge_label(kind: &str) -> &'static str {
    match kind {
        "direct" => "直连",
        "relay" => "中继",
        "ready" => "就绪",
        _ => "连接中",
    }
}

fn permission_label(perm: &str) -> &'static str {
    match perm {
        "readonly" => "只读",
        _ => "操控",
    }
}

fn short_ticket_preview(ticket: &str) -> String {
    let trimmed = ticket.trim();
    if trimmed.len() <= 30 {
        return trimmed.to_owned();
    }
    let head: String = trimmed.chars().take(16).collect();
    let tail: String = trimmed
        .chars()
        .rev()
        .take(10)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("{head}...{tail}")
}

fn copy_text_with_toast(ctx: StudioCtx, content: String, title: &'static str) {
    if content.trim().is_empty() {
        return;
    }
    ctx.clone().spawn_task(async move {
        if matches!(
            set_clipboard_text(content).await,
            nsh_core::element::ClipboardWrite::Failed
        ) {
            ctx.push_toast("warning", "复制失败", "");
        } else {
            ctx.push_toast("success", title, "");
        }
    });
}

fn start_hosting_flow(
    ctx: StudioCtx,
    permission: String,
    watchdog_enabled: bool,
    busy: Signal<bool>,
) {
    if busy.get_untracked() {
        return;
    }
    busy.set(true);
    let orch = Arc::clone(&ctx.orch);
    ctx.clone().spawn_task(async move {
        let res = blocking(move || {
            orch.call(
                "rtlink",
                "remote.host_start",
                json!({
                    "permission": permission,
                    "watchdogEnabled": watchdog_enabled,
                    "publishCloud": true,
                }),
            )
        })
        .await
        .unwrap_or_else(|_| Err("开启共享失败".into()));
        busy.set(false);
        match res {
            Ok(payload) => {
                let ticket = payload["remote"]["ticket"]
                    .as_str()
                    .unwrap_or("")
                    .to_owned();
                let short_code = payload["remote"]["cloudShortCode"]
                    .as_str()
                    .map(str::to_owned);
                ctx.apply_rtlink_payload(payload, None);
                if !ticket.is_empty() {
                    let copied = !matches!(
                        set_clipboard_text(ticket).await,
                        nsh_core::element::ClipboardWrite::Failed
                    );
                    let detail = match (copied, short_code) {
                        (true, Some(code)) => format!("连接码已复制 · 短码 {code}"),
                        (true, None) => "连接码已复制".into(),
                        (false, Some(code)) => format!("短码 {code}"),
                        (false, None) => String::new(),
                    };
                    ctx.push_toast("success", "已开启共享", detail);
                }
            }
            Err(err) => {
                ctx.push_toast("danger", "开启共享失败", err);
            }
        }
    });
}

fn join_remote_flow(ctx: StudioCtx, raw_code: String, busy: Signal<bool>) {
    let trimmed = raw_code.trim().to_owned();
    if trimmed.is_empty() {
        ctx.push_toast("warning", "请输入连接码", "");
        return;
    }
    if busy.get_untracked() {
        return;
    }
    busy.set(true);
    let orch = Arc::clone(&ctx.orch);
    ctx.clone().spawn_task(async move {
        let res = blocking(move || {
            orch.call(
                "rtlink",
                "remote.join",
                json!({
                    "ticket": trimmed,
                }),
            )
        })
        .await
        .unwrap_or_else(|_| Err("连接失败".into()));
        busy.set(false);
        match res {
            Ok(payload) => {
                let host = payload["remote"]["hostLabel"]
                    .as_str()
                    .unwrap_or("远端主机")
                    .to_owned();
                ctx.apply_rtlink_payload(payload, None);
                ctx.show_remote_collab.set(false);
                ctx.push_toast("success", "已连接", host);
            }
            Err(err) => {
                ctx.push_toast("danger", "连接失败", err);
            }
        }
    });
}

fn refresh_cloud_lobby(ctx: &StudioCtx, lobby_data: Signal<Value>, lobby_loading: Signal<bool>) {
    if lobby_loading.get_untracked() {
        return;
    }
    lobby_loading.set(true);
    let orch = Arc::clone(&ctx.orch);
    ctx.spawn_task(async move {
        let res = blocking(move || orch.call("rtlink", "remote.cloud_sessions", json!({})))
            .await
            .ok()
            .and_then(Result::ok);
        lobby_loading.set(false);
        if let Some(val) = res {
            lobby_data.set(val);
        }
    });
}

fn active_remote_role(fast: &Value) -> &'static str {
    let r = &fast["remote"];
    if r["active"] != true {
        return "off";
    }
    match r["role"].as_str() {
        Some("host") => "host",
        Some("guest") => "guest",
        _ => "off",
    }
}

pub(super) fn render_remote_collab_button(ctx: &StudioCtx) -> AnyElement {
    let open_sig = ctx.show_remote_collab;
    let c_trig = ctx.clone();
    let c_pop = ctx.clone();
    let c_open = ctx.clone();

    let remote_state = computed(move || {
        let fast = c_trig.link_fast.get();
        let role = active_remote_role(&fast);
        let peers = fast["remote"]["peerCount"].as_u64().unwrap_or(0);
        (role, peers)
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
                    c_open.connection_prompt.set(None);
                    c_open.show_connection_settings.set(false);
                }
                open_sig.set(*next);
            }
        })
        .trigger(dynamic(move || {
            let (role, peers) = remote_state.get();
            let active = role != "off";
            let tip = if role == "host" {
                if peers > 0 {
                    format!("远程控制 ({peers})")
                } else {
                    "远程控制 · 共享中".to_owned()
                }
            } else if role == "guest" {
                "远程控制 · 已连接".to_owned()
            } else {
                "远程控制".to_owned()
            };
            view()
                .test_id("topbar-remote-collab")
                .focusable(true)
                .role(AccessibilityRole::Button)
                .label("远程控制")
                .relative()
                .app_class("transition duration-150 ease-out active:scale-90")
                .flex()
                .items_center()
                .justify_center()
                .size(px(28.0))
                .rounded(px(7.0))
                .cursor(Cursor::Pointer)
                .bg(move || {
                    if open_sig.get() {
                        pal::HOVER_SURFACE
                    } else if active {
                        pal::brand_soft()
                    } else {
                        AdaptiveColor::TRANSPARENT
                    }
                })
                .when(active, |v| v.border_1().border_color(pal::brand_border()))
                .hover(|h| h.bg(pal::HOVER_SURFACE))
                .tooltip(
                    view()
                        .px_2()
                        .py_1()
                        .rounded(px(5.5))
                        .bg(pal::POPOVER_BG)
                        .border_1()
                        .border_color(pal::control_border())
                        .app_class(crate::ui::theme::TOOLTIP_CLASS)
                        .child(
                            text(tip)
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_PRIMARY),
                        )
                        .into_element(),
                )
                .child(icon_svg("repeat", 14.5).text_color(if active {
                    pal::brand_ink()
                } else {
                    pal::TEXT_SECONDARY
                }))
                .when(active, |v| {
                    let dot_color = if role == "host" {
                        pal::SUCCESS
                    } else {
                        pal::ACCENT_BLUE
                    };
                    v.child(
                        view()
                            .pointer_events(PointerEvents::None)
                            .when(!nsh_core::element::reduce_motion(), |d| {
                                d.app_class("animate-pulse")
                            })
                            .absolute()
                            .top(px(3.0))
                            .right(px(3.0))
                            .size(px(6.5))
                            .rounded_full()
                            .bg(dot_color),
                    )
                })
                .into_element()
        }))
        .child(render_remote_collab_popover(&c_pop))
        .into_element()
}

fn render_remote_collab_popover(ctx: &StudioCtx) -> AnyElement {
    let tab_mode = signal("host".to_owned());
    let draft_perm = signal("control".to_owned());
    let draft_watchdog = signal(true);
    let ticket_input = signal(String::new());
    let busy = signal(false);
    let lobby_data = signal(json!({"loggedIn": false, "sessions": []}));
    let lobby_loading = signal(false);
    let open_sig = ctx.show_remote_collab;
    let fast_sig = ctx.link_fast;
    let role_memo = computed(move || active_remote_role(&fast_sig.get()));
    let view_key = computed(move || (open_sig.get(), role_memo.get()));
    let c = ctx.clone();

    dynamic(move || {
        let (is_open, role) = view_key.get();
        if !is_open {
            return view().into_element();
        }
        let status_txt = match role {
            "host" => Some("共享中"),
            "guest" => Some("已连接"),
            _ => None,
        };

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
                    .gap_2()
                    .child(icon_svg("repeat", 15.0).text_color(pal::brand_ink()))
                    .child(
                        text("远程控制")
                            .text_size(px(13.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::TEXT_PRIMARY),
                    ),
            )
            .when_some(status_txt, |r, s| {
                r.child(
                    text(s)
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::brand_ink()),
                )
            });

        let body = match role {
            "host" => render_active_host_body(&c),
            "guest" => render_active_guest_body(&c),
            _ => render_idle_body(
                &c,
                tab_mode,
                draft_perm,
                draft_watchdog,
                ticket_input,
                busy,
                lobby_data,
                lobby_loading,
            ),
        };

        view()
            .app_class(crate::ui::widgets::SEARCH_POPUP_CLASS)
            .flex()
            .flex_col()
            .w(px(340.0))
            .rounded(px(10.0))
            .overflow_hidden()
            .bg(pal::POPOVER_BG)
            .border_1()
            .border_color(pal::control_border())
            .child(header)
            .child(scroll().w_full().max_h(px(420.0)).child(body))
            .into_element()
    })
    .into_element()
}

#[allow(clippy::too_many_arguments)]
fn render_idle_body(
    ctx: &StudioCtx,
    tab_mode: Signal<String>,
    draft_perm: Signal<String>,
    draft_watchdog: Signal<bool>,
    ticket_input: Signal<String>,
    busy: Signal<bool>,
    lobby_data: Signal<Value>,
    lobby_loading: Signal<bool>,
) -> AnyElement {
    let c_tab = ctx.clone();
    let c_body = ctx.clone();

    view()
        .flex()
        .flex_col()
        .w_full()
        .p_3()
        .gap_2p5()
        .child(choice_bar_reactive(
            move || tab_mode.get(),
            &[("host", "共享本机"), ("guest", "连接远端")],
            false,
            true,
            move |next| {
                tab_mode.set(next);
                if tab_mode.get_untracked() == "guest" {
                    refresh_cloud_lobby(&c_tab, lobby_data, lobby_loading);
                }
            },
        ))
        .child(dynamic(move || {
            if tab_mode.get() == "guest" {
                render_idle_guest_panel(&c_body, ticket_input, busy, lobby_data, lobby_loading)
            } else {
                render_idle_host_panel(&c_body, draft_perm, draft_watchdog, busy)
            }
        }))
        .into_element()
}

fn render_idle_host_panel(
    ctx: &StudioCtx,
    draft_perm: Signal<String>,
    draft_watchdog: Signal<bool>,
    busy: Signal<bool>,
) -> AnyElement {
    let c_start = ctx.clone();
    view()
        .flex()
        .flex_col()
        .w_full()
        .gap_2p5()
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    text("权限")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .child(choice_bar_reactive(
                    move || draft_perm.get(),
                    &[("control", "操控"), ("readonly", "只读")],
                    true,
                    false,
                    move |next| draft_perm.set(next),
                )),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    text("断线失能")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .child(choice_bar_reactive(
                    move || {
                        if draft_watchdog.get() {
                            "on".to_owned()
                        } else {
                            "off".to_owned()
                        }
                    },
                    &[("on", "开启"), ("off", "关闭")],
                    true,
                    false,
                    move |next| draft_watchdog.set(next == "on"),
                )),
        )
        .child(dynamic(move || {
            let is_busy = busy.get();
            let c_go = c_start.clone();
            action_btn_flex(
                if is_busy {
                    "开启中..."
                } else {
                    "开启共享"
                },
                Some(if is_busy { "loader-circle" } else { "link" }),
                BtnTone::Primary,
                is_busy,
                true,
                false,
                move || {
                    start_hosting_flow(
                        c_go.clone(),
                        draft_perm.get_untracked(),
                        draft_watchdog.get_untracked(),
                        busy,
                    );
                },
            )
        }))
        .into_element()
}

fn render_idle_guest_panel(
    ctx: &StudioCtx,
    ticket_input: Signal<String>,
    busy: Signal<bool>,
    lobby_data: Signal<Value>,
    lobby_loading: Signal<bool>,
) -> AnyElement {
    let field_ref = element_ref();
    let c_enter = ctx.clone();
    let c_paste = ctx.clone();
    let c_join = ctx.clone();
    let c_refresh = ctx.clone();
    let c_rooms = ctx.clone();

    view()
        .flex()
        .flex_col()
        .w_full()
        .gap_2p5()
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5()
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .flex_1()
                        .min_w(px(0.0))
                        .h(px(30.0))
                        .pl_2p5()
                        .pr_1()
                        .gap_1()
                        .rounded(px(7.0))
                        .bg(pal::field_bg())
                        .border_1()
                        .border_color(pal::FIELD_BORDER)
                        .child(
                            editable_input(ticket_input, field_ref)
                                .flex_1()
                                .min_w(px(0.0))
                                .bg(AdaptiveColor::TRANSPARENT)
                                .font_family(pal::FONT_MONO)
                                .text_xs()
                                .text_color(pal::TEXT_PRIMARY)
                                .placeholder("连接码 / 短码")
                                .on_submit(move |val: &str| {
                                    join_remote_flow(c_enter.clone(), val.to_owned(), busy);
                                }),
                        )
                        .child(compact_icon_btn("copy", "粘贴", false, move || {
                            let c_in = c_paste.clone();
                            c_paste.spawn_task(async move {
                                let clip = clipboard_text().await;
                                if !clip.trim().is_empty() {
                                    ticket_input.set(clip.trim().to_owned());
                                } else {
                                    c_in.push_toast("warning", "剪贴板为空", "");
                                }
                            });
                        })),
                )
                .child(dynamic(move || {
                    let is_busy = busy.get();
                    let c_j = c_join.clone();
                    action_btn(
                        if is_busy { "连接中..." } else { "连接" },
                        Some(if is_busy {
                            "loader-circle"
                        } else {
                            "arrow-right"
                        }),
                        BtnTone::Primary,
                        is_busy,
                        move || {
                            let cur = ticket_input.get_untracked();
                            if !cur.trim().is_empty() {
                                join_remote_flow(c_j.clone(), cur, busy);
                            } else {
                                let ctx_in = c_j.clone();
                                c_j.spawn_task(async move {
                                    let clip = clipboard_text().await;
                                    if clip.trim().is_empty() {
                                        ctx_in.push_toast("warning", "请输入连接码", "");
                                    } else {
                                        ticket_input.set(clip.trim().to_owned());
                                        join_remote_flow(ctx_in, clip, busy);
                                    }
                                });
                            }
                        },
                    )
                })),
        )
        .child(dynamic(move || {
            let data = lobby_data.get();
            let logged_in = data["loggedIn"] == true;
            let sessions = data["sessions"].as_array().cloned().unwrap_or_default();
            if !logged_in {
                let c_db = c_rooms.clone();
                return view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .pt_1p5()
                    .border_t_1()
                    .border_color(pal::BORDER)
                    .child(text("在线主机").text_xs().text_color(pal::TEXT_MUTED))
                    .child(action_btn(
                        "登录",
                        Some("database"),
                        BtnTone::Outline,
                        false,
                        move || {
                            c_db.show_remote_collab.set(false);
                            c_db.active_workspace.set("database".into());
                        },
                    ))
                    .into_element();
            }

            let loading = lobby_loading.get();
            let c_rf = c_refresh.clone();
            let mut sec = view()
                .flex()
                .flex_col()
                .gap_1p5()
                .pt_1p5()
                .border_t_1()
                .border_color(pal::BORDER)
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            text("在线主机")
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_SECONDARY),
                        )
                        .child(compact_icon_btn(
                            if loading { "loader-circle" } else { "refresh" },
                            "刷新",
                            loading,
                            move || refresh_cloud_lobby(&c_rf, lobby_data, lobby_loading),
                        )),
                );

            if sessions.is_empty() {
                return sec
                    .child(crate::ui::widgets::empty_state_compact(
                        "monitor",
                        "暂无在线主机",
                    ))
                    .into_element();
            }

            for item in sessions {
                let code = item["displayCode"]
                    .as_str()
                    .or_else(|| item["shortCode"].as_str())
                    .unwrap_or("")
                    .to_owned();
                let host_lbl = item["hostLabel"].as_str().unwrap_or("远端主机").to_owned();
                let perm = permission_label(item["permission"].as_str().unwrap_or("control"));
                let c_pick = c_rooms.clone();
                let join_code = code.clone();
                sec = sec.child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .px_2p5()
                        .py_1p5()
                        .rounded_md()
                        .bg(pal::card_subtle())
                        .border_1()
                        .border_color(pal::BORDER)
                        .child(
                            text(format!("{host_lbl} · {code} · {perm}"))
                                .flex_1()
                                .min_w(px(0.0))
                                .truncate()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_PRIMARY),
                        )
                        .child(action_btn(
                            "连接",
                            Some("arrow-right"),
                            BtnTone::Primary,
                            busy.get(),
                            move || {
                                ticket_input.set(join_code.clone());
                                join_remote_flow(c_pick.clone(), join_code.clone(), busy);
                            },
                        )),
                );
            }
            sec.into_element()
        }))
        .into_element()
}

fn render_active_host_body(ctx: &StudioCtx) -> AnyElement {
    let fast_sig = ctx.link_fast;
    let ticket_memo = computed(move || {
        fast_sig.get()["remote"]["ticket"]
            .as_str()
            .unwrap_or("")
            .to_owned()
    });
    let short_code_memo = computed(move || {
        let fast = fast_sig.get();
        let r = &fast["remote"];
        if r["cloudPublished"] == true {
            r["cloudShortCode"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        } else {
            None
        }
    });
    let remote_perm = computed(move || {
        fast_sig.get()["remote"]["permission"]
            .as_str()
            .unwrap_or("control")
            .to_owned()
    });
    let perm_ui = signal(remote_perm.get_untracked());
    effect(move || perm_ui.set(remote_perm.get()));

    let remote_wd = computed(move || {
        fast_sig.get()["remote"]["watchdogEnabled"]
            .as_bool()
            .unwrap_or(true)
    });
    let wd_ui = signal(remote_wd.get_untracked());
    effect(move || wd_ui.set(remote_wd.get()));

    let peers_memo = computed(move || {
        fast_sig.get()["remote"]["peers"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    });

    let c_copy_ticket = ctx.clone();
    let c_copy_short = ctx.clone();
    let c_perm = ctx.clone();
    let c_wd = ctx.clone();
    let c_takeover = ctx.clone();
    let c_stop = ctx.clone();

    view()
        .flex()
        .flex_col()
        .w_full()
        .p_3()
        .gap_2p5()
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .px_2p5()
                .py_1p5()
                .rounded_md()
                .bg(pal::card_subtle())
                .border_1()
                .border_color(pal::brand_border())
                .child(
                    text(move || SharedString::from(short_ticket_preview(&ticket_memo.get())))
                        .flex_1()
                        .min_w(px(0.0))
                        .truncate()
                        .font_family(pal::FONT_MONO)
                        .text_xs()
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(dynamic(move || {
                    let t = ticket_memo.get();
                    let c_cp = c_copy_ticket.clone();
                    action_btn(
                        "复制",
                        Some("copy"),
                        BtnTone::Primary,
                        t.is_empty(),
                        move || {
                            copy_text_with_toast(c_cp.clone(), t.clone(), "已复制连接码");
                        },
                    )
                })),
        )
        .child(dynamic(move || {
            let Some(code) = short_code_memo.get() else {
                return view().into_element();
            };
            let c_cp = c_copy_short.clone();
            let code_cp = code.clone();
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .px_2p5()
                .py_1p5()
                .rounded_md()
                .bg(pal::card_subtle())
                .border_1()
                .border_color(pal::BORDER)
                .child(
                    text(format!("短码 {code}"))
                        .font_family(pal::FONT_MONO)
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(pal::brand_ink()),
                )
                .child(action_btn(
                    "复制",
                    Some("copy"),
                    BtnTone::Outline,
                    false,
                    move || {
                        copy_text_with_toast(c_cp.clone(), code_cp.clone(), "已复制短码");
                    },
                ))
                .into_element()
        }))
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    text("权限")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .child(choice_bar_reactive(
                    move || perm_ui.get(),
                    &[("control", "操控"), ("readonly", "只读")],
                    true,
                    false,
                    move |next| {
                        if next != perm_ui.get_untracked() {
                            perm_ui.set(next.clone());
                            c_perm.call_rtlink(
                                "remote.set_options",
                                json!({ "permission": next }),
                                None,
                            );
                        }
                    },
                )),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    text("断线失能")
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .child(choice_bar_reactive(
                    move || {
                        if wd_ui.get() {
                            "on".to_owned()
                        } else {
                            "off".to_owned()
                        }
                    },
                    &[("on", "开启"), ("off", "关闭")],
                    true,
                    false,
                    move |next| {
                        let want = next == "on";
                        if want != wd_ui.get_untracked() {
                            wd_ui.set(want);
                            c_wd.call_rtlink(
                                "remote.set_options",
                                json!({ "watchdogEnabled": want }),
                                None,
                            );
                        }
                    },
                )),
        )
        .child(dynamic(move || {
            let peers = peers_memo.get();
            if peers.is_empty() {
                return view().into_element();
            }
            let mut peers_box = view().flex().flex_col().gap_1().child(
                text(format!("已连接 ({})", peers.len()))
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(pal::TEXT_SECONDARY),
            );
            for p in peers {
                let lbl = p["label"].as_str().unwrap_or("远端设备").to_owned();
                let p_kind = path_badge_label(p["pathKind"].as_str().unwrap_or("probing"));
                let rtt = p["rttMs"]
                    .as_f64()
                    .map(|ms| format!(" · {ms:.1} ms"))
                    .unwrap_or_default();
                peers_box = peers_box.child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .px_2p5()
                        .py_1p5()
                        .rounded_md()
                        .bg(pal::card_subtle())
                        .border_1()
                        .border_color(pal::BORDER)
                        .child(
                            text(lbl)
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_PRIMARY),
                        )
                        .child(
                            text(format!("{p_kind}{rtt}"))
                                .font_family(pal::FONT_MONO)
                                .text_size(px(11.0))
                                .text_color(pal::SUCCESS),
                        ),
                );
            }
            peers_box.into_element()
        }))
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .pt_0p5()
                .child(action_btn_flex(
                    "收回并失能",
                    Some("power-off"),
                    BtnTone::Danger,
                    false,
                    true,
                    false,
                    move || {
                        c_takeover.call_rtlink(
                            "remote.takeover_stop",
                            json!({}),
                            Some("已收回控制并失能"),
                        );
                    },
                ))
                .child(action_btn(
                    "停止",
                    Some("unlink"),
                    BtnTone::Outline,
                    false,
                    move || {
                        c_stop.call_rtlink("remote.host_stop", json!({}), Some("已停止共享"));
                    },
                )),
        )
        .into_element()
}

fn render_active_guest_body(ctx: &StudioCtx) -> AnyElement {
    let fast_sig = ctx.link_fast;
    let host_memo = computed(move || {
        fast_sig.get()["remote"]["hostLabel"]
            .as_str()
            .unwrap_or("远端主机")
            .to_owned()
    });
    let meta_memo = computed(move || {
        let fast = fast_sig.get();
        let r = &fast["remote"];
        let perm = permission_label(r["permission"].as_str().unwrap_or("control"));
        let path_lbl = path_badge_label(r["pathKind"].as_str().unwrap_or("probing"));
        let rtt_lbl = r["rttMs"]
            .as_f64()
            .map(|ms| format!(" · {ms:.1} ms"))
            .unwrap_or_default();
        format!("{path_lbl}{rtt_lbl} · {perm}")
    });
    let can_ctrl_memo = computed(move || {
        fast_sig.get()["remote"]["permission"]
            .as_str()
            .unwrap_or("control")
            == "control"
    });

    let c_dis = ctx.clone();
    let c_leave = ctx.clone();

    view()
        .flex()
        .flex_col()
        .w_full()
        .p_3()
        .gap_2p5()
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .px_2p5()
                .py_2()
                .rounded_md()
                .bg(pal::card_subtle())
                .border_1()
                .border_color(pal::brand_border())
                .child(
                    text(move || SharedString::from(host_memo.get()))
                        .truncate()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .child(
                    text(move || SharedString::from(meta_memo.get()))
                        .font_family(pal::FONT_MONO)
                        .text_size(px(11.0))
                        .text_color(pal::TEXT_SECONDARY),
                ),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(dynamic(move || {
                    let can_ctrl = can_ctrl_memo.get();
                    let c_d = c_dis.clone();
                    action_btn_flex(
                        "紧急失能",
                        Some("power-off"),
                        BtnTone::Outline,
                        !can_ctrl,
                        true,
                        false,
                        move || {
                            c_d.call_rtlink("device.disable", json!({}), Some("已下发失能"));
                        },
                    )
                }))
                .child(action_btn_flex(
                    "断开",
                    Some("unlink"),
                    BtnTone::Danger,
                    false,
                    true,
                    false,
                    move || {
                        c_leave.show_remote_collab.set(false);
                        c_leave.call_rtlink("remote.leave", json!({}), Some("已断开"));
                    },
                )),
        )
        .into_element()
}

pub(super) fn render_remote_collab_banner(ctx: &StudioCtx) -> AnyElement {
    let fast_sig = ctx.link_fast;
    let role_memo = computed(move || active_remote_role(&fast_sig.get()));
    let c = ctx.clone();

    dynamic(move || match role_memo.get() {
        "host" => {
            let summary_memo = computed(move || {
                let fast = fast_sig.get();
                let r = &fast["remote"];
                let peers = r["peerCount"].as_u64().unwrap_or(0);
                let short_note = r["cloudShortCode"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(|code| format!(" · {code}"))
                    .unwrap_or_default();
                let rtt_note = r["rttMs"]
                    .as_f64()
                    .map(|ms| format!(" · {ms:.1} ms"))
                    .unwrap_or_default();
                if peers > 0 {
                    format!("远程控制 ({peers}){short_note}{rtt_note}")
                } else {
                    format!("远程控制 · 等待连接{short_note}")
                }
            });
            let ticket_memo = computed(move || {
                fast_sig.get()["remote"]["ticket"]
                    .as_str()
                    .unwrap_or("")
                    .to_owned()
            });
            let remote_perm = computed(move || {
                fast_sig.get()["remote"]["permission"]
                    .as_str()
                    .unwrap_or("control")
                    .to_owned()
            });
            let perm_ui = signal(remote_perm.get_untracked());
            effect(move || perm_ui.set(remote_perm.get()));

            let c_copy = c.clone();
            let c_perm = c.clone();
            let c_take = c.clone();
            let c_end = c.clone();

            view()
                .test_id("remote-collab-banner")
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .flex_shrink_0()
                .w_full()
                .min_h(px(34.0))
                .px_3()
                .py_1()
                .gap_2()
                .rounded_lg()
                .bg(pal::brand_soft())
                .border_1()
                .border_color(pal::brand_border())
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .min_w(px(0.0))
                        .gap_2()
                        .child(icon_svg("repeat", 13.5).text_color(pal::brand_ink()))
                        .child(
                            text(move || SharedString::from(summary_memo.get()))
                                .min_w(px(0.0))
                                .truncate()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_PRIMARY),
                        ),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .flex_shrink_0()
                        .gap_1p5()
                        .child(choice_bar_reactive(
                            move || perm_ui.get(),
                            &[("control", "操控"), ("readonly", "只读")],
                            true,
                            false,
                            move |next| {
                                if next != perm_ui.get_untracked() {
                                    perm_ui.set(next.clone());
                                    c_perm.call_rtlink(
                                        "remote.set_options",
                                        json!({ "permission": next }),
                                        None,
                                    );
                                }
                            },
                        ))
                        .child(dynamic(move || {
                            let ticket = ticket_memo.get();
                            let c_cp = c_copy.clone();
                            action_btn_flex(
                                "复制连接码",
                                Some("copy"),
                                BtnTone::Outline,
                                ticket.is_empty(),
                                false,
                                true,
                                move || {
                                    copy_text_with_toast(
                                        c_cp.clone(),
                                        ticket.clone(),
                                        "已复制连接码",
                                    );
                                },
                            )
                        }))
                        .child(action_btn_flex(
                            "收回并失能",
                            Some("power-off"),
                            BtnTone::Danger,
                            false,
                            false,
                            true,
                            move || {
                                c_take.call_rtlink(
                                    "remote.takeover_stop",
                                    json!({}),
                                    Some("已收回控制并失能"),
                                );
                            },
                        ))
                        .child(action_btn_flex(
                            "停止",
                            Some("unlink"),
                            BtnTone::Outline,
                            false,
                            false,
                            true,
                            move || {
                                c_end.call_rtlink(
                                    "remote.host_stop",
                                    json!({}),
                                    Some("已停止共享"),
                                );
                            },
                        )),
                )
                .into_element()
        }
        "guest" => {
            let summary_memo = computed(move || {
                let fast = fast_sig.get();
                let r = &fast["remote"];
                let host_lbl = r["hostLabel"].as_str().unwrap_or("远端主机");
                let perm_lbl = permission_label(r["permission"].as_str().unwrap_or("control"));
                let path_lbl = path_badge_label(r["pathKind"].as_str().unwrap_or("probing"));
                let rtt_lbl = r["rttMs"]
                    .as_f64()
                    .map(|ms| format!(" · {ms:.1} ms"))
                    .unwrap_or_default();
                format!("远程控制 · {host_lbl} · {path_lbl}{rtt_lbl} · {perm_lbl}")
            });
            let can_ctrl_memo = computed(move || {
                fast_sig.get()["remote"]["permission"]
                    .as_str()
                    .unwrap_or("control")
                    == "control"
            });
            let c_stop_motor = c.clone();
            let c_leave = c.clone();

            view()
                .test_id("remote-collab-banner")
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .flex_shrink_0()
                .w_full()
                .min_h(px(34.0))
                .px_3()
                .py_1()
                .gap_2()
                .rounded_lg()
                .bg(pal::brand_soft())
                .border_1()
                .border_color(pal::brand_border())
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .min_w(px(0.0))
                        .gap_2()
                        .child(icon_svg("repeat", 13.5).text_color(pal::brand_ink()))
                        .child(
                            text(move || SharedString::from(summary_memo.get()))
                                .min_w(px(0.0))
                                .truncate()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_PRIMARY),
                        ),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .flex_shrink_0()
                        .gap_1p5()
                        .child(dynamic(move || {
                            if !can_ctrl_memo.get() {
                                return view().into_element();
                            }
                            let c_sm = c_stop_motor.clone();
                            action_btn_flex(
                                "紧急失能",
                                Some("power-off"),
                                BtnTone::Outline,
                                false,
                                false,
                                true,
                                move || {
                                    c_sm.call_rtlink(
                                        "device.disable",
                                        json!({}),
                                        Some("已下发失能"),
                                    );
                                },
                            )
                        }))
                        .child(action_btn_flex(
                            "断开",
                            Some("unlink"),
                            BtnTone::Danger,
                            false,
                            false,
                            true,
                            move || {
                                c_leave.call_rtlink("remote.leave", json!({}), Some("已断开"));
                            },
                        )),
                )
                .into_element()
        }
        _ => view().into_element(),
    })
    .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{
        ApproxTextEngine, Core, EventKind, EventPayload, MountItem, PressEvent, element::Root,
    };

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct RemoteCollabBannerTestProps {}

    #[test]
    fn remote_collab_banner_and_popover_keep_tabs_mounted_across_permission_updates() {
        crate::install();

        #[component]
        fn RemoteCollabBannerTest(
            _props: RemoteCollabBannerTestProps,
            _cx: Scope<NoEvent>,
        ) -> impl IntoElement {
            let doc = crate::ui::workbench::load_repo_workbench();
            let ctx = StudioCtx::new_headless(doc, true);
            ctx.show_remote_collab.set(true);
            ctx.link_fast.set(Rc::new(json!({
                "connected": true,
                "remote": {
                    "role": "host",
                    "active": true,
                    "permission": "control",
                    "watchdogEnabled": true,
                    "ticket": "rtlink1:eJyrVkrLzClJLSpWsoqOrQUAJusF6Q",
                    "peerCount": 1,
                    "peers": [
                        {"id": "peer01", "label": "远端工程师B", "rttMs": 8.4, "pathKind": "direct"}
                    ],
                    "relayOnline": true,
                    "directAddrs": ["192.168.1.10:19000"],
                    "cloudPublished": true,
                    "cloudShortCode": "628-419",
                    "cloudUsername": "alice"
                }
            })));
            let step_ctx = ctx.clone();
            view()
                .flex()
                .flex_col()
                .w(px(1200.0))
                .h(px(720.0))
                .child(view().test_id("step-driver").on_press(move || {
                    step_ctx.link_fast.set(Rc::new(json!({
                        "connected": true,
                        "remote": {
                            "role": "host",
                            "active": true,
                            "permission": "readonly",
                            "watchdogEnabled": false,
                            "ticket": "rtlink1:eJyrVkrLzClJLSpWsoqOrQUAJusF6Q",
                            "peerCount": 1,
                            "peers": [
                                {"id": "peer01", "label": "远端工程师B", "rttMs": 9.1, "pathKind": "direct"}
                            ],
                            "relayOnline": true,
                            "directAddrs": ["192.168.1.10:19000"],
                            "cloudPublished": true,
                            "cloudShortCode": "628-419",
                            "cloudUsername": "alice"
                        }
                    })));
                }))
                .child(render_remote_collab_button(&ctx))
                .child(render_remote_collab_banner(&ctx))
                .child(render_remote_collab_popover(&ctx))
        }

        let mut core = Core::new(ApproxTextEngine, Size::new(px(1200.0), px(720.0)));
        core.mount_root(&Root::new::<RemoteCollabBannerTest>(
            RemoteCollabBannerTestProps::default,
        ));
        let batch = core.commit().expect("initial mount");
        let driver_id = batch
            .items
            .iter()
            .find_map(|item| match item {
                MountItem::ViewProps { id, props }
                    if props.test_id.as_deref() == Some("step-driver") =>
                {
                    Some(*id)
                }
                _ => None,
            })
            .expect("step-driver");
        let texts: Vec<String> = batch
            .items
            .into_iter()
            .filter_map(|item| match item {
                MountItem::Text { text, .. } => Some(text.text.to_string()),
                _ => None,
            })
            .collect();
        assert!(texts.iter().any(|t| t == "远程控制"), "{texts:?}");
        assert!(texts.iter().any(|t| t.contains("628-419")), "{texts:?}");
        assert!(texts.iter().any(|t| t.contains("远端工程师B")), "{texts:?}");
        assert!(texts.iter().any(|t| t == "操控"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "只读"), "{texts:?}");

        core.component_event(
            driver_id,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default()),
        );
        let update_batch = core.commit().expect("permission update commit");
        assert!(
            !update_batch
                .items
                .iter()
                .any(|item| matches!(item, MountItem::Create { .. })),
            "permission and telemetry updates must not recreate view nodes (preserves spring transition)"
        );
    }
}
