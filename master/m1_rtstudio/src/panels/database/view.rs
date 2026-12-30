use super::{
    DatabaseState, PendingDelete,
    detail_views::{render_database_tab, verdict_label, verdict_tone},
    normalize_path_key,
    store::{
        DatabaseModel, ModelDocKind, ModelDocRecord, format_bytes, format_compact_count,
        preferred_docs_reveal_target,
    },
};
use crate::ui::{
    shell::capture,
    state::StudioCtx,
    theme::{icon_svg, pal},
    widgets::{
        BtnTone, action_btn, collapsible_sidebar_shell, compact_btn, editable_input, empty_state,
        empty_state_with_hint, kpi_tile, page_header_bar, page_header_title, search_filter_box,
        section_card, sidebar_rail_tooltip, sidebar_toggle_btn, status_badge,
        underline_tabs_bar_reactive,
    },
};
use nsh_base::{button, tab, tabs};
use nsh_core::{
    element::{FileDragEvent, FileDropEvent, MouseEvent, SubmitBehavior, element_ref, scroll},
    geometry::Axis,
    prelude::*,
};
use std::{path::Path, rc::Rc};

pub(super) fn render(ctx: &StudioCtx, state: DatabaseState) -> AnyElement {
    let c_modal = ctx.clone();
    let c_del_modal = ctx.clone();
    view()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .size_full()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .bg(pal::app_bg())
        .overflow_hidden()
        .child(render_header(ctx, state))
        .child(
            view()
                .flex()
                .flex_row()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(render_model_sidebar(ctx, state))
                .child(render_main_pane(ctx, state)),
        )
        .child(dynamic(move || {
            if state.cloud_modal_open.get() {
                render_cloud_modal(&c_modal, state)
            } else {
                view().into_element()
            }
        }))
        .child(dynamic(move || {
            if let Some(target) = state.pending_delete.get() {
                render_delete_confirm_modal(&c_del_modal, state, target)
            } else {
                view().into_element()
            }
        }))
        .into_element()
}

fn render_header(ctx: &StudioCtx, state: DatabaseState) -> AnyElement {
    let c_sync = ctx.clone();
    let c_acct = ctx.clone();
    page_header_bar()
        .justify_between()
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(sidebar_toggle_btn(ctx, "database", "型号栏"))
                .child(page_header_title("database", "数据库")),
        )
        .child(dynamic(move || {
            let st = state.sync_status.get();
            let busy = state.sync_busy.get();
            let pending = st.pending_total();
            let c_s = c_sync.clone();
            let c_a = c_acct.clone();
            let mut right = view().flex().flex_row().items_center().gap_1p5();
            if st.logged_in {
                let user_label = if st.username.is_empty() {
                    "已登录".to_owned()
                } else {
                    format!("@{}", st.username)
                };
                right = right.child(status_badge(&user_label, "info"));
                if pending > 0 {
                    right = right.child(status_badge(&format!("待传 {pending}"), "warning"));
                } else {
                    right = right.child(status_badge("已同步", "success"));
                }
                if st.remote_uncached_sessions > 0 {
                    right = right.child(status_badge(
                        &format!("云端波形 {}", st.remote_uncached_sessions),
                        "neutral",
                    ));
                }
                let sync_w = crate::ui::widgets::estimate_action_btn_width(
                    &["同步", "同步中..."],
                    true,
                    false,
                );
                right = right
                    .child(crate::ui::widgets::action_btn_fixed(
                        sync_w,
                        if busy { "同步中..." } else { "同步" },
                        Some("refresh"),
                        BtnTone::Subtle,
                        busy,
                        move || state.cloud_sync_now(&c_s),
                    ))
                    .child(action_btn(
                        "云端账户",
                        Some("link"),
                        BtnTone::Ghost,
                        false,
                        move || state.open_cloud_modal(&c_a),
                    ));
            } else {
                right = right.child(action_btn(
                    "云端登录",
                    Some("link"),
                    BtnTone::Outline,
                    false,
                    move || state.open_cloud_modal(&c_a),
                ));
            }
            right.into_element()
        }))
        .into_element()
}

fn render_cloud_field(label: &str, draft: Signal<String>, placeholder: &str) -> AnyElement {
    view()
        .flex()
        .flex_col()
        .w_full()
        .gap_1()
        .child(
            text(label.to_owned())
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal::TEXT_SECONDARY),
        )
        .child(
            editable_input(draft, element_ref())
                .w_full()
                .h(px(30.0))
                .px_2p5()
                .rounded(px(7.0))
                .bg(pal::field_bg())
                .border_1()
                .border_color(pal::FIELD_BORDER)
                .text_xs()
                .text_color(pal::TEXT_PRIMARY)
                .placeholder(placeholder),
        )
        .into_element()
}

fn render_cloud_modal(ctx: &StudioCtx, state: DatabaseState) -> AnyElement {
    let c_submit = ctx.clone();
    let c_sync = ctx.clone();
    let c_logout = ctx.clone();
    let st = state.sync_status.get();
    let busy = state.sync_busy.get();
    let err = state.cloud_error.get();
    let mode = state.cloud_auth_mode.get();
    let users = state.cloud_users.get();

    let header = view()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .w_full()
        .px_4()
        .py_3()
        .border_b_1()
        .border_color(pal::BORDER)
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(icon_svg("database", 15.0).text_color(pal::brand_ink()))
                .child(
                    text("云端同步账户")
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                ),
        )
        .child(
            button()
                .size(px(26.0))
                .rounded_md()
                .flex()
                .items_center()
                .justify_center()
                .cursor(Cursor::Pointer)
                .hover(|h| h.bg(pal::HOVER_SURFACE))
                .on_press(move || state.close_cloud_modal())
                .child(icon_svg("x", 14.0).text_color(pal::TEXT_MUTED)),
        );

    let body = if st.logged_in {
        let mut users_block = view().flex().flex_col().w_full().gap_1p5();
        if !users.is_empty() {
            users_block = users_block.child(
                text(format!("云端团队成员 ({})", users.len()))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::TEXT_SECONDARY),
            );
            let mut list = view()
                .flex()
                .flex_col()
                .w_full()
                .rounded_md()
                .border_1()
                .border_color(pal::BORDER)
                .overflow_hidden();
            for (idx, u) in users.iter().enumerate() {
                list = list.child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .w_full()
                        .px_2p5()
                        .py_1p5()
                        .when(idx % 2 == 1, |v| v.bg(pal::TABLE_ZEBRA))
                        .child(
                            text(format!("@{} ({})", u.username, u.display_name))
                                .text_xs()
                                .text_color(pal::TEXT_PRIMARY),
                        )
                        .child(
                            text(format!(
                                "{} 会话 · {} 资料 · {}",
                                u.uploaded_sessions, u.uploaded_docs, u.role
                            ))
                            .text_size(px(11.0))
                            .font_family(pal::FONT_MONO)
                            .text_color(pal::TEXT_MUTED),
                        ),
                );
            }
            users_block = users_block.child(list);
        }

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
                    .p_3()
                    .gap_1p5()
                    .rounded_md()
                    .bg(pal::card_subtle())
                    .border_1()
                    .border_color(pal::BORDER)
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                text(format!(
                                    "@{} ({})",
                                    st.username,
                                    if st.display_name.is_empty() {
                                        st.username.as_str()
                                    } else {
                                        st.display_name.as_str()
                                    }
                                ))
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::TEXT_PRIMARY),
                            )
                            .child(status_badge(
                                match st.user_role.as_str() {
                                    "admin" => "管理员",
                                    "member" => "成员",
                                    "viewer" | "readonly" => "只读",
                                    other => other,
                                },
                                "info",
                            )),
                    )
                    .child(
                        text(format!("服务器: {}", st.server_url))
                            .text_xs()
                            .font_family(pal::FONT_MONO)
                            .text_color(pal::TEXT_MUTED),
                    )
                    .child(
                        text(format!(
                            "待上传: {} 项 (资料 {} / 波形包 {} / 会话 {}) · 云端待按需拉取: {} 波形 / {} 资料",
                            st.pending_total(),
                            st.pending_docs + st.pending_blobs,
                            st.pending_block_bundles,
                            st.pending_sessions,
                            st.remote_uncached_sessions,
                            st.remote_uncached_docs
                        ))
                        .text_size(px(11.0))
                        .text_color(pal::TEXT_SECONDARY),
                    ),
            )
            .child(users_block)
            .child(
                view()
                    .min_h(px(18.0))
                    .flex()
                    .items_center()
                    .when(!err.is_empty(), |v| {
                        v.child(text(err.clone()).text_xs().text_color(pal::DANGER))
                    }),
            )
            .child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .pt_1()
                    .child(action_btn(
                        "退出登录",
                        Some("unlink"),
                        BtnTone::Ghost,
                        busy,
                        move || state.cloud_logout(&c_logout),
                    ))
                    .child(crate::ui::widgets::action_btn_fixed(
                        crate::ui::widgets::estimate_action_btn_width(
                            &["立即同步", "同步中..."],
                            true,
                            false,
                        ),
                        if busy { "同步中..." } else { "立即同步" },
                        Some("refresh"),
                        BtnTone::Primary,
                        busy,
                        move || state.cloud_sync_now(&c_sync),
                    )),
            )
            .into_element()
    } else {
        let is_reg = mode == "register";
        view()
            .flex()
            .flex_col()
            .w_full()
            .p_4()
            .gap_3()
            .child(crate::ui::widgets::choice_bar_reactive(
                move || state.cloud_auth_mode.get(),
                &[("login", "登录"), ("register", "注册新账户")],
                true,
                false,
                move |next| {
                    state.cloud_auth_mode.set(next);
                    state.cloud_error.set(String::new());
                },
            ))
            .child(render_cloud_field(
                "云端服务地址",
                state.cloud_url_draft,
                "http://your-server:8787",
            ))
            .child(render_cloud_field(
                "用户名",
                state.cloud_user_draft,
                "字母, 数字, 下划线 (2-64 位)",
            ))
            .child(render_cloud_field(
                "密码",
                state.cloud_pass_draft,
                "至少 6 位密码",
            ))
            .when(is_reg, |v| {
                v.child(render_cloud_field(
                    "显示名称 (可选)",
                    state.cloud_display_draft,
                    "例如 张三",
                ))
                .child(render_cloud_field(
                    "团队邀请码 (如服务端启用)",
                    state.cloud_invite_draft,
                    "未启用可留空",
                ))
            })
            .child(
                view()
                    .min_h(px(18.0))
                    .flex()
                    .items_center()
                    .when(!err.is_empty(), |v| {
                        v.child(text(err.clone()).text_xs().text_color(pal::DANGER))
                    }),
            )
            .child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .pt_1()
                    .child(action_btn(
                        "取消",
                        None,
                        BtnTone::Ghost,
                        false,
                        move || {
                            state.close_cloud_modal();
                        },
                    ))
                    .child(crate::ui::widgets::action_btn_fixed(
                        crate::ui::widgets::estimate_action_btn_width(
                            &["登录并同步", "注册并登录", "提交中..."],
                            true,
                            false,
                        ),
                        if busy {
                            "提交中..."
                        } else if is_reg {
                            "注册并登录"
                        } else {
                            "登录并同步"
                        },
                        Some("link"),
                        BtnTone::Primary,
                        busy,
                        move || state.cloud_submit_auth(&c_submit),
                    )),
            )
            .into_element()
    };

    view()
        .absolute()
        .inset_0()
        .flex()
        .items_start()
        .justify_center()
        .pt(px(96.0))
        .bg(AdaptiveColor::rgb(0x000000, 0x000000).opacity(0.45))
        .child(
            view()
                .flex()
                .flex_col()
                .w(px(460.0))
                .rounded(px(12.0))
                .bg(pal::card_bg())
                .border_1()
                .border_color(pal::control_border())
                .app_class("shadow-lg")
                .overflow_hidden()
                .child(header)
                .child(body),
        )
        .into_element()
}

fn model_rail_code(name: &str) -> String {
    if let Some(seg) = name
        .split(['_', '-', ' '])
        .find(|s| !s.is_empty() && s.chars().any(|c| c.is_ascii_digit()))
    {
        return seg.chars().take(3).collect::<String>().to_ascii_uppercase();
    }
    let cjk: String = name.chars().filter(|c| !c.is_ascii()).take(2).collect();
    if !cjk.is_empty() {
        return cjk;
    }
    let alnum: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(3)
        .collect();
    if alnum.is_empty() {
        "DB".into()
    } else {
        alnum.to_ascii_uppercase()
    }
}

fn render_model_rail_item(
    state: DatabaseState,
    model: &DatabaseModel,
    is_active_project: bool,
) -> AnyElement {
    let name = model.name.clone();
    let name_sel = name.clone();
    let name_hov = name.clone();
    let name_txt = name.clone();
    let name_press = name.clone();
    let code = model_rail_code(&name);

    let mut sub_parts = Vec::new();
    if !model.actuator_name.is_empty() {
        sub_parts.push(model.actuator_name.clone());
    }
    if !model.board_model.is_empty() {
        sub_parts.push(model.board_model.clone());
    }
    sub_parts.push(format!("{} 台", model.units.len()));
    let tip_title = if is_active_project {
        format!("{name} (当前)")
    } else if model.is_external {
        format!("{name} (非工程)")
    } else {
        name
    };
    let tip_sub = Some(sub_parts.join(" · "));
    let assigned_cnt = model.assigned_unit_count();

    tab()
        .selected(move || state.selected_model.get().as_deref() == Some(name_sel.as_str()))
        .app_class("transition-transform duration-150 ease-out active:scale-[0.92]")
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .w_full()
        .h(px(36.0))
        .rounded(px(8.0))
        .cursor(Cursor::Pointer)
        .hover(move |h| {
            h.bg(move || {
                if state.selected_model.get().as_deref() == Some(name_hov.as_str()) {
                    pal::HOVER_CLEAR
                } else {
                    pal::HOVER_WHISPER
                }
            })
        })
        .tooltip(sidebar_rail_tooltip(tip_title, tip_sub))
        .on_press(move || state.select_model(name_press.clone()))
        .child(
            text(code)
                .text_size(px(10.5))
                .font_family(pal::FONT_MONO)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || {
                    if state.selected_model.get().as_deref() == Some(name_txt.as_str()) {
                        pal::brand_ink()
                    } else {
                        pal::TEXT_SECONDARY
                    }
                }),
        )
        .when(is_active_project || assigned_cnt > 0, |t| {
            let dot_col = if is_active_project {
                pal::ACCENT_BLUE
            } else {
                pal::SUCCESS
            };
            t.child(
                view()
                    .pointer_events(PointerEvents::None)
                    .absolute()
                    .top(px(4.5))
                    .right(px(5.0))
                    .size(px(5.5))
                    .rounded_full()
                    .bg(dot_col),
            )
        })
        .into_element()
}

fn render_model_sidebar(ctx: &StudioCtx, state: DatabaseState) -> AnyElement {
    let c_list = ctx.clone();
    let code_sig = ctx.code_state;
    let fast_sig = ctx.link_fast;
    let full_sig = ctx.link_full;
    let active_proj_memo = computed(move || {
        let code = code_sig.get();
        let has_path = code["projectPath"].as_str().is_some_and(|s| !s.is_empty());
        if has_path {
            code["projectName"].as_str().unwrap_or("").to_owned()
        } else {
            String::new()
        }
    });
    let live_root_memo = computed(move || {
        if fast_sig.get()["connected"] == true {
            full_sig.get()["deviceRoot"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(normalize_path_key)
        } else {
            None
        }
    });

    collapsible_sidebar_shell(
        ctx,
        "database",
        |c| c.responsive().sidebar_width,
        move |visually_collapsed| {
            view()
                .flex()
                .flex_col()
                .child(dynamic(move || {
                    if visually_collapsed.get() {
                        return view().into_element();
                    }
                    view()
                        .flex()
                        .flex_col()
                        .w_full()
                        .child(
                            view()
                                .flex()
                                .flex_col()
                                .w_full()
                                .px_2p5()
                                .py_2()
                                .border_b_1()
                                .border_color(pal::sidebar_border())
                                .child(search_filter_box(
                                    state.search,
                                    "搜索型号, 驱动板, 编号或 UID...",
                                    28.0,
                                    "database",
                                    None,
                                )),
                        )
                        .child(
                            view()
                                .flex()
                                .flex_col()
                                .w_full()
                                .px_2()
                                .pt_1()
                                .bg(pal::card_bg())
                                .child(underline_tabs_bar_reactive(
                                    move || state.model_filter.get(),
                                    &[("all", "全部型号"), ("with_units", "已有编号")],
                                    true,
                                    move |v| state.model_filter.set(v),
                                )),
                        )
                        .into_element()
                }))
                .child(
                    view()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .w_full()
                        .min_h(px(0.0))
                        .bg(pal::sidebar_bg())
                        .overflow_hidden()
                        .child(dynamic(move || {
                            let collapsed = visually_collapsed.get();
                            let models = state.models.get();
                            let filter = if collapsed {
                                "all".to_owned()
                            } else {
                                state.model_filter.get()
                            };
                            let query = if collapsed {
                                String::new()
                            } else {
                                state.search.get().trim().to_lowercase()
                            };
                            let active_proj = active_proj_memo.get();
                            let live_root = live_root_memo.get();

                            let visible: Vec<&DatabaseModel> = models
                                .iter()
                                .filter(|m| filter != "with_units" || !m.units.is_empty())
                                .filter(|m| model_matches_query(m, &query))
                                .collect();

                            if state.loading.get() && models.is_empty() {
                                if collapsed {
                                    return view()
                                        .flex()
                                        .flex_1()
                                        .size_full()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            icon_svg("loader-circle", 16.0)
                                                .text_color(pal::TEXT_FAINT)
                                                .when(!nsh_core::element::reduce_motion(), |s| {
                                                    s.animate_spin()
                                                }),
                                        )
                                        .into_element();
                                }
                                return empty_state("loader-circle", "正在扫描数据库...");
                            }

                            if visible.is_empty() {
                                if collapsed {
                                    return view()
                                        .flex()
                                        .flex_1()
                                        .size_full()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            icon_svg("database", 16.0).text_color(pal::TEXT_FAINT),
                                        )
                                        .into_element();
                                }
                                return empty_state(
                                    "database",
                                    if models.is_empty() {
                                        "暂无设备型号"
                                    } else {
                                        "没有匹配的设备型号"
                                    },
                                );
                            }

                            let mut list = view().flex().flex_col().w_full().gap_1();
                            for model in visible {
                                let is_active = (!model.is_external && model.name == active_proj)
                                    || live_root.as_deref()
                                        == Some(
                                            normalize_path_key(&model.units_root.to_string_lossy())
                                                .as_str(),
                                        );
                                list = list.child(if collapsed {
                                    render_model_rail_item(state, model, is_active)
                                } else {
                                    render_model_nav_item(&c_list, state, model, is_active)
                                });
                            }
                            scroll()
                                .flex_1()
                                .w_full()
                                .min_h(px(0.0))
                                .bg(pal::sidebar_bg())
                                .child(
                                    tabs()
                                        .orientation(Some(Axis::Vertical))
                                        .relative()
                                        .flex()
                                        .flex_col()
                                        .w_full()
                                        .when(collapsed, |t| t.p_1p5())
                                        .when(!collapsed, |t| t.p_2p5())
                                        .gap_1()
                                        .indicator_class(if collapsed {
                                            "inset-x-[6px] rounded-[8px] shadow-2xs"
                                        } else {
                                            "inset-x-[10px] rounded-[7px] shadow-2xs"
                                        })
                                        .indicator_style(|s| {
                                            s.bg(pal::brand_soft())
                                                .border_1()
                                                .border_color(pal::brand_border())
                                        })
                                        .child(list),
                                )
                                .into_element()
                        })),
                )
        },
    )
}

fn model_matches_query(model: &DatabaseModel, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    model.name.to_lowercase().contains(query)
        || model.actuator_name.to_lowercase().contains(query)
        || model.board_model.to_lowercase().contains(query)
        || model.mcu.to_lowercase().contains(query)
        || model.encoder_name.to_lowercase().contains(query)
        || model
            .torque_sensor
            .as_deref()
            .is_some_and(|s| s.to_lowercase().contains(query))
        || model.units.iter().any(|u| {
            u.sn.to_lowercase().contains(query)
                || u.label
                    .as_deref()
                    .is_some_and(|l| l.to_lowercase().contains(query))
                || u.mcu_uid
                    .as_deref()
                    .is_some_and(|uid| uid.to_lowercase().contains(query))
        })
        || model
            .docs
            .iter()
            .any(|d| d.file_name.to_lowercase().contains(query))
}

fn render_model_nav_item(
    ctx: &StudioCtx,
    state: DatabaseState,
    model: &DatabaseModel,
    is_active_project: bool,
) -> AnyElement {
    let name = model.name.clone();
    let name_sel = name.clone();
    let name_hov = name.clone();
    let name_txt = name.clone();
    let name_press = name.clone();
    let name_del = name.clone();
    let c_del = ctx.clone();

    let mut sub_parts = Vec::new();
    if !model.actuator_name.is_empty() {
        sub_parts.push(model.actuator_name.clone());
    }
    if !model.board_model.is_empty() {
        sub_parts.push(model.board_model.clone());
    }
    let sub_text = sub_parts.join(" · ");
    let unit_cnt = model.units.len();
    let assigned_cnt = model.assigned_unit_count();
    let is_external = model.is_external;
    let can_delete = is_external || unit_cnt > 0 || !model.docs.is_empty();
    let hovered = signal(false);
    let del_tip = if is_external {
        "删除此型号记录"
    } else {
        "清空数据库记录"
    };

    let count_pill = view()
        .flex_shrink_0()
        .px_2()
        .py_0p5()
        .rounded_full()
        .bg(if assigned_cnt > 0 {
            pal::brand_soft()
        } else if unit_cnt > 0 {
            pal::MUTED_BG
        } else {
            pal::HOVER_CLEAR
        })
        .border_1()
        .border_color(if assigned_cnt > 0 {
            pal::brand_border()
        } else {
            pal::BORDER
        })
        .child(
            text(if unit_cnt == 0 {
                "0".into()
            } else if assigned_cnt > 0 {
                format!("{assigned_cnt} 台")
            } else {
                format!("{unit_cnt} 项")
            })
            .app_class("tabular-nums")
            .whitespace_nowrap()
            .text_xs()
            .font_family(pal::FONT_MONO)
            .font_weight(FontWeight::MEDIUM)
            .text_color(if assigned_cnt > 0 {
                pal::brand_ink()
            } else {
                pal::TEXT_FAINT
            }),
        );

    let item_tab = tab()
        .selected(move || state.selected_model.get().as_deref() == Some(name_sel.as_str()))
        .flex()
        .flex_col()
        .w_full()
        .min_w(px(0.0))
        .px_2p5()
        .py_2()
        .gap_1()
        .rounded(px(7.0))
        .overflow_hidden()
        .cursor(Cursor::Pointer)
        .hover(move |h| {
            h.bg(move || {
                if state.selected_model.get().as_deref() == Some(name_hov.as_str()) {
                    pal::HOVER_CLEAR
                } else {
                    pal::HOVER_WHISPER
                }
            })
        })
        .on_press(move || state.select_model(name_press.clone()))
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .min_w(px(0.0))
                .gap_1p5()
                .child(
                    text(name)
                        .flex_1()
                        .min_w(px(0.0))
                        .truncate()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || {
                            if state.selected_model.get().as_deref() == Some(name_txt.as_str()) {
                                pal::brand_ink()
                            } else {
                                pal::TEXT_PRIMARY
                            }
                        }),
                )
                .child(
                    view()
                        .flex_shrink_0()
                        .opacity(move || {
                            if can_delete && hovered.get() {
                                0.0_f32
                            } else {
                                1.0_f32
                            }
                        })
                        .child(count_pill),
                ),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .w_full()
                .min_w(px(0.0))
                .gap_1()
                .when(is_active_project, |v| {
                    v.child(
                        view()
                            .flex_shrink_0()
                            .px_1p5()
                            .rounded_full()
                            .bg(pal::ACCENT_BLUE_SOFT)
                            .border_1()
                            .border_color(pal::ACCENT_BLUE_BORDER)
                            .child(
                                text("当前")
                                    .whitespace_nowrap()
                                    .text_size(px(10.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(pal::ACCENT_BLUE),
                            ),
                    )
                })
                .when(is_external, |v| {
                    v.child(
                        view()
                            .flex_shrink_0()
                            .px_1p5()
                            .rounded_full()
                            .bg(pal::MUTED_BG)
                            .border_1()
                            .border_color(pal::BORDER)
                            .child(
                                text("非工程")
                                    .whitespace_nowrap()
                                    .text_size(px(10.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(pal::TEXT_MUTED),
                            ),
                    )
                })
                .child(
                    text(if sub_text.is_empty() {
                        "—".into()
                    } else {
                        sub_text
                    })
                    .flex_1()
                    .min_w(px(0.0))
                    .truncate()
                    .text_xs()
                    .text_color(pal::TEXT_FAINT),
                ),
        );

    view()
        .relative()
        .w_full()
        .min_w(px(0.0))
        .on_mouse_enter(move |_: &MouseEvent| hovered.set(true))
        .on_mouse_leave(move |_: &MouseEvent| hovered.set(false))
        .child(item_tab)
        .when(can_delete, |w| {
            w.child(dynamic(move || {
                if !hovered.get() {
                    return view().into_element();
                }
                let c = c_del.clone();
                let target_model = name_del.clone();
                view()
                    .absolute()
                    .top(px(6.0))
                    .right(px(8.0))
                    .child(
                        button()
                            .accessibility_label(del_tip)
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(22.0))
                            .rounded(px(6.0))
                            .cursor(Cursor::Pointer)
                            .bg(pal::DANGER_SOFT)
                            .border_1()
                            .border_color(pal::DANGER_BORDER)
                            .hover(|h| h.opacity(0.85))
                            .tooltip(
                                view()
                                    .px_2()
                                    .py_1()
                                    .rounded(px(5.5))
                                    .bg(pal::POPOVER_BG)
                                    .border_1()
                                    .border_color(pal::control_border())
                                    .app_class("shadow-md")
                                    .child(
                                        text(del_tip)
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(pal::TEXT_PRIMARY),
                                    ),
                            )
                            .on_press(move || {
                                state.request_delete_model(&c, target_model.clone());
                            })
                            .child(icon_svg("trash", 12.0).text_color(pal::DANGER)),
                    )
                    .into_element()
            }))
        })
        .into_element()
}

fn render_main_pane(ctx: &StudioCtx, state: DatabaseState) -> AnyElement {
    let c = ctx.clone();
    let pane_w = signal(1280.0_f32);
    let route_memo = computed(move || {
        let sel_sn = state.selected_sn.get();
        let sel_model = state.selected_model.get();
        if let Some(sn) = sel_sn {
            return (sel_model, Some(sn));
        }
        let models = state.models.get();
        let eff_model = sel_model
            .filter(|name| models.iter().any(|m| m.name == *name))
            .or_else(|| models.first().map(|m| m.name.clone()));
        (eff_model, None)
    });
    view()
        .flex()
        .flex_col()
        .flex_1()
        .h_full()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .bg(pal::app_bg())
        .overflow_hidden()
        .on_layout(
            move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                let w = b.size.width.0.floor().max(0.0);
                if (w - pane_w.get_untracked()).abs() >= 4.0 {
                    pane_w.set(w);
                }
            },
        )
        .child(dynamic(move || match route_memo.get() {
            (model_name, Some(sn)) => {
                render_unit_detail_view(&c, state, model_name.unwrap_or_default(), sn)
            }
            (Some(model_name), None) => render_model_database_view(&c, state, model_name, pane_w),
            (None, None) => empty_state_with_hint(
                "database",
                "当前工作区未发现设备型号",
                "可在工程目录下创建或打开设备工程",
            ),
        }))
        .into_element()
}

#[derive(Clone, PartialEq)]
struct ModelOverviewSpec {
    name: String,
    project_path: Option<std::path::PathBuf>,
    units_root: std::path::PathBuf,
    records_db_path: std::path::PathBuf,
    is_external: bool,
    actuator_name: String,
    reducer_ratio: Option<f64>,
    rated_output_torque_nm: Option<f64>,
    max_output_torque_nm: Option<f64>,
    board_model: String,
    rated_current_a: Option<f64>,
    max_current_a: Option<f64>,
    encoder_name: String,
    encoder_detail: String,
    torque_sensor: Option<String>,
    torque_sensor_range_nm: Option<f64>,
    unit_count: usize,
    assigned_unit_count: usize,
    doc_count: usize,
    total_sessions: u64,
    total_scope_samples: u64,
    total_bytes: u64,
}

fn render_model_database_view(
    ctx: &StudioCtx,
    state: DatabaseState,
    model_name: String,
    pane_w: Signal<f32>,
) -> AnyElement {
    let stacked_memo = computed(move || pane_w.get() < 980.0);
    let c_layout = ctx.clone();
    let m_layout = model_name;
    view()
        .flex()
        .flex_col()
        .flex_1()
        .size_full()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .bg(pal::app_bg())
        .overflow_hidden()
        .child(dynamic(move || {
            let stacked = stacked_memo.get();
            render_model_database_layout(&c_layout, state, m_layout.clone(), pane_w, stacked)
        }))
        .into_element()
}

fn render_model_database_layout(
    ctx: &StudioCtx,
    state: DatabaseState,
    model_name: String,
    pane_w: Signal<f32>,
    stacked: bool,
) -> AnyElement {
    let code_sig = ctx.code_state;
    let link_sig = ctx.link_fast;
    let model_name_active = model_name.clone();
    let is_active_memo = computed(move || {
        let code = code_sig.get();
        code["projectPath"].as_str().is_some_and(|s| !s.is_empty())
            && code["projectName"].as_str() == Some(model_name_active.as_str())
    });
    let live_sn_memo = computed(move || {
        let fast = link_sig.get();
        if fast["connected"] == true {
            Some(fast["deviceSn"].as_str().unwrap_or("").to_owned())
        } else {
            None
        }
    });
    let live_session_dir_memo = computed(move || {
        let fast = link_sig.get();
        if fast["connected"] == true {
            fast["sessionDir"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(normalize_path_key)
        } else {
            None
        }
    });

    let m_ov = model_name.clone();
    let overview_memo = computed(move || {
        state
            .models
            .get()
            .iter()
            .find(|m| m.name == m_ov)
            .map(|m| ModelOverviewSpec {
                name: m.name.clone(),
                project_path: m.project_path.clone(),
                units_root: m.units_root.clone(),
                records_db_path: m.records_db_path.clone(),
                is_external: m.is_external,
                actuator_name: m.actuator_name.clone(),
                reducer_ratio: m.reducer_ratio,
                rated_output_torque_nm: m.rated_output_torque_nm,
                max_output_torque_nm: m.max_output_torque_nm,
                board_model: m.board_model.clone(),
                rated_current_a: m.rated_current_a,
                max_current_a: m.max_current_a,
                encoder_name: m.encoder_name.clone(),
                encoder_detail: m.encoder_detail.clone(),
                torque_sensor: m.torque_sensor.clone(),
                torque_sensor_range_nm: m.torque_sensor_range_nm,
                unit_count: m.units.len(),
                assigned_unit_count: m.assigned_unit_count(),
                doc_count: m.docs.len(),
                total_sessions: m.units.iter().map(|u| u.session_count).sum(),
                total_scope_samples: m.units.iter().map(|u| u.scope_sample_count).sum(),
                total_bytes: m.units.iter().map(|u| u.total_bytes).sum(),
            })
    });

    let m_keys = model_name.clone();
    let unit_keys_memo = computed(move || {
        state
            .models
            .get()
            .iter()
            .find(|m| m.name == m_keys)
            .map(|m| {
                m.units
                    .iter()
                    .map(|u| {
                        (
                            u.sn.clone(),
                            u.is_unassigned,
                            normalize_path_key(&u.dir.to_string_lossy()),
                        )
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    });

    let c_open = ctx.clone();
    let c_add = ctx.clone();
    let c_add_sub = ctx.clone();
    let c_grid = ctx.clone();
    let m_grid = model_name.clone();
    let m_docs = model_name.clone();

    let header_actions = dynamic(move || {
        let is_active = is_active_memo.get();
        let Some(ov) = overview_memo.get() else {
            return view().into_element();
        };
        let c = c_open.clone();
        let c_del = c_open.clone();
        let del_name = ov.name.clone();
        let has_records = ov.unit_count > 0 || ov.doc_count > 0;
        match ov.project_path {
            Some(p) => view()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .when(is_active, |v| v.child(status_badge("当前打开工程", "info")))
                .when(!is_active, |v| {
                    v.child(action_btn(
                        "打开此工程",
                        Some("folder"),
                        BtnTone::Primary,
                        false,
                        move || state.open_model_project(&c, p.clone()),
                    ))
                })
                .when(has_records, |v| {
                    v.child(action_btn(
                        "清空记录",
                        Some("trash"),
                        BtnTone::Danger,
                        false,
                        move || state.request_delete_model(&c_del, del_name.clone()),
                    ))
                })
                .into_element(),
            None => {
                let reveal_target = if ov.units_root.is_dir() {
                    ov.units_root.clone()
                } else {
                    preferred_docs_reveal_target(&ov.records_db_path)
                };
                let btn_label = if ov.units_root.is_dir() {
                    "打开目录"
                } else {
                    "数据库"
                };
                let btn_icon = if ov.units_root.is_dir() {
                    "folder"
                } else {
                    "database"
                };
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(status_badge("非工程连接", "neutral"))
                    .child(action_btn(
                        btn_label,
                        Some(btn_icon),
                        BtnTone::Outline,
                        false,
                        move || capture::reveal_file(&reveal_target),
                    ))
                    .child(action_btn(
                        "删除型号",
                        Some("trash"),
                        BtnTone::Danger,
                        false,
                        move || state.request_delete_model(&c_del, del_name.clone()),
                    ))
                    .into_element()
            }
        }
    })
    .into_element();

    let overview_body = dynamic(move || {
        let Some(model) = overview_memo.get() else {
            return empty_state("database", "未找到该型号配置");
        };
        if model.is_external {
            let folder_name = model
                .units_root
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&model.name);
            let unassigned = model.unit_count.saturating_sub(model.assigned_unit_count);
            let unit_sub = (unassigned > 0).then(|| format!("含 {unassigned} 项未填 SN"));
            let board_sub = (!model.board_model.is_empty()).then(|| model.board_model.clone());
            let record_sub = Some(format!(
                "{} 点示波器 · {}",
                format_compact_count(model.total_scope_samples),
                format_bytes(model.total_bytes)
            ));
            return view()
                .flex()
                .flex_col()
                .w_full()
                .gap_2p5()
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .w_full()
                        .gap_2p5()
                        .child(kpi_tile(
                            "设备类型",
                            if model.actuator_name.is_empty() {
                                "非工程连接设备".into()
                            } else {
                                model.actuator_name
                            },
                            "",
                            board_sub,
                        ))
                        .child(kpi_tile(
                            "记录位置",
                            format!("devices/{folder_name}"),
                            "",
                            Some("工作区独立设备目录".into()),
                        ))
                        .child(kpi_tile(
                            "已入库编号",
                            format!("{} 台", model.assigned_unit_count),
                            "",
                            unit_sub,
                        ))
                        .child(kpi_tile(
                            "累计会话",
                            model.total_sessions.to_string(),
                            "",
                            record_sub,
                        )),
                )
                .into_element();
        }
        let mut actuator_parts = Vec::new();
        if let Some(ratio) = model.reducer_ratio {
            actuator_parts.push(format!("减速比 {}:1", format_trim_f64(ratio)));
        }
        match (model.rated_output_torque_nm, model.max_output_torque_nm) {
            (Some(r), Some(m)) => actuator_parts.push(format!(
                "额定/峰值 {} / {} N·m",
                format_trim_f64(r),
                format_trim_f64(m)
            )),
            (Some(r), None) => actuator_parts.push(format!("额定 {} N·m", format_trim_f64(r))),
            _ => {}
        }
        let actuator_sub = (!actuator_parts.is_empty()).then(|| actuator_parts.join(" · "));

        let board_sub = match (model.rated_current_a, model.max_current_a) {
            (Some(r), Some(m)) => Some(format!(
                "额定/峰值 {} / {} A",
                format_trim_f64(r),
                format_trim_f64(m)
            )),
            (Some(r), None) => Some(format!("额定 {} A", format_trim_f64(r))),
            _ => None,
        };
        let encoder_sub = (!model.encoder_detail.is_empty()).then(|| model.encoder_detail.clone());
        let sensor_txt = model.torque_sensor.clone().unwrap_or_else(|| "无".into());
        let sensor_sub = model
            .torque_sensor_range_nm
            .map(|r| format!("量程 {} N·m", format_trim_f64(r)));

        view()
            .flex()
            .flex_col()
            .w_full()
            .gap_2p5()
            .child(
                view()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .w_full()
                    .gap_2p5()
                    .child(kpi_tile(
                        "执行器",
                        if model.actuator_name.is_empty() {
                            "—".into()
                        } else {
                            model.actuator_name
                        },
                        "",
                        actuator_sub,
                    ))
                    .child(kpi_tile(
                        "驱动板",
                        if model.board_model.is_empty() {
                            "—".into()
                        } else {
                            model.board_model
                        },
                        "",
                        board_sub,
                    ))
                    .child(kpi_tile("编码器", model.encoder_name, "", encoder_sub))
                    .child(kpi_tile("力矩传感器", sensor_txt, "", sensor_sub)),
            )
            .into_element()
    })
    .into_element();

    let add_unit_bar = view()
        .flex()
        .flex_row()
        .items_center()
        .gap_1p5()
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .w(px(190.0))
                .h(px(28.0))
                .px_2()
                .rounded(px(7.0))
                .bg(pal::field_bg())
                .border_1()
                .border_color(pal::FIELD_BORDER)
                .child(
                    editable_input(state.new_sn_draft, element_ref())
                        .flex_1()
                        .min_w(px(0.0))
                        .text_xs()
                        .text_color(pal::TEXT_PRIMARY)
                        .bg(AdaptiveColor::TRANSPARENT)
                        .placeholder("输入新编号 (如 5 / SN-01)")
                        .submit_behavior(SubmitBehavior::Submit)
                        .on_submit(move |_: &str| state.add_unit_from_draft(&c_add_sub)),
                ),
        )
        .child(action_btn(
            "新增编号",
            Some("plus"),
            BtnTone::Outline,
            false,
            move || state.add_unit_from_draft(&c_add),
        ))
        .into_element();

    let units_body = dynamic(move || {
        let keys = unit_keys_memo.get();
        if keys.is_empty() {
            return empty_state("database", "该型号下暂无已入库编号");
        }
        let mut grid = view().flex().flex_row().flex_wrap().w_full().gap_3();
        for (unit_sn, unit_unassigned, unit_dir_key) in keys {
            let sn_live = unit_sn.clone();
            let is_live = computed(move || {
                if let Some(session_dir) = live_session_dir_memo.get() {
                    return session_dir == unit_dir_key;
                }
                if !is_active_memo.get() {
                    return false;
                }
                match live_sn_memo.get() {
                    Some(sn) => {
                        (unit_unassigned && sn.is_empty()) || (!unit_unassigned && sn == sn_live)
                    }
                    None => false,
                }
            });
            grid = grid.child(render_unit_card(
                &c_grid,
                state,
                &m_grid,
                unit_sn,
                unit_unassigned,
                is_live,
            ));
        }
        grid.into_element()
    })
    .into_element();

    let units_card = view()
        .flex()
        .flex_col()
        .w_full()
        .rounded(px(12.0))
        .bg(pal::card_bg())
        .border_1()
        .border_color(pal::control_border())
        .app_class("shadow-2xs")
        .overflow_hidden()
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_3()
                .px_3p5()
                .py_2()
                .bg(pal::card_bg())
                .border_b_1()
                .border_color(pal::BORDER)
                .child(
                    text(move || format!("样品 ({})", unit_keys_memo.get().len()))
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .child(add_unit_bar),
        )
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .p_3()
                .gap_2p5()
                .child(units_body),
        );

    let overview_card = section_card("型号", "", Some(header_actions), overview_body);
    let docs_card = render_model_docs_card(ctx, state, m_docs, stacked);

    if stacked {
        scroll()
            .flex_1()
            .size_full()
            .bg(pal::app_bg())
            .child(
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .p_4()
                    .gap_3()
                    .child(overview_card)
                    .child(units_card)
                    .child(docs_card),
            )
            .into_element()
    } else {
        view()
            .flex()
            .flex_row()
            .flex_1()
            .size_full()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .overflow_hidden()
            .child(
                view()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .size_full()
                    .max_w(px(1680.0))
                    .min_w(px(0.0))
                    .min_h(px(0.0))
                    .p_4()
                    .gap_3()
                    .overflow_hidden()
                    .child(
                        scroll()
                            .flex_1()
                            .h_full()
                            .min_w(px(0.0))
                            .min_h(px(0.0))
                            .child(
                                view()
                                    .flex()
                                    .flex_col()
                                    .w_full()
                                    .gap_3()
                                    .child(overview_card)
                                    .child(units_card),
                            ),
                    )
                    .child(
                        view()
                            .flex()
                            .flex_col()
                            .h_full()
                            .min_h(px(0.0))
                            .flex_shrink_0()
                            .w(move || px((pane_w.get() * 0.27).clamp(320.0, 420.0).round()))
                            .overflow_hidden()
                            .child(docs_card),
                    ),
            )
            .into_element()
    }
}

fn render_model_docs_card(
    ctx: &StudioCtx,
    state: DatabaseState,
    model_name: String,
    stacked: bool,
) -> AnyElement {
    let m_memo = model_name.clone();
    let docs_memo = computed(move || {
        state
            .models
            .get()
            .iter()
            .find(|m| m.name == m_memo)
            .map(|m| Rc::new((m.records_db_path.clone(), m.docs.clone())))
    });
    let drag_active = signal(false);

    let c_drop = ctx.clone();
    let m_drop = model_name.clone();
    let c_up_btn = ctx.clone();
    let m_up_btn = model_name.clone();
    let c_up_zone = ctx.clone();
    let m_up_zone = model_name.clone();
    let c_list = ctx.clone();
    let m_list = model_name.clone();

    let header = view()
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .gap_2()
        .px_3p5()
        .py_2()
        .bg(pal::card_bg())
        .border_b_1()
        .border_color(pal::BORDER)
        .child(
            text(move || {
                let count = docs_memo.get().map_or(0, |d| d.1.len());
                format!("资料 ({count})")
            })
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(pal::TEXT_PRIMARY),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(action_btn(
                    "上传",
                    Some("upload"),
                    BtnTone::Outline,
                    false,
                    move || {
                        if let Some(data) = docs_memo.get_untracked() {
                            state.upload_model_docs_dialog(
                                &c_up_btn,
                                m_up_btn.clone(),
                                data.0.clone(),
                            );
                        }
                    },
                ))
                .child(action_btn(
                    "数据库",
                    Some("database"),
                    BtnTone::Ghost,
                    false,
                    move || {
                        if let Some(data) = docs_memo.get_untracked() {
                            let open_target = preferred_docs_reveal_target(&data.0);
                            capture::reveal_file(&open_target);
                        }
                    },
                )),
        );

    let drop_zone = button()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .w_full()
        .px_3()
        .py_3p5()
        .gap_1p5()
        .rounded(px(9.0))
        .cursor(Cursor::Pointer)
        .border_1()
        .border_dashed()
        .bg(move || {
            if drag_active.get() {
                pal::brand_soft()
            } else {
                pal::card_subtle()
            }
        })
        .border_color(move || {
            if drag_active.get() {
                pal::brand_border()
            } else {
                pal::BORDER_STRONG
            }
        })
        .app_class("transition-colors duration-150 ease-out")
        .hover(|h| h.bg(pal::HOVER_SURFACE).border_color(pal::brand_border()))
        .on_press(move || {
            if let Some(data) = docs_memo.get_untracked() {
                state.upload_model_docs_dialog(&c_up_zone, m_up_zone.clone(), data.0.clone());
            }
        })
        .child(
            view()
                .size(px(30.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(move || {
                    if drag_active.get() {
                        pal::card_bg()
                    } else {
                        pal::brand_soft()
                    }
                })
                .border_1()
                .border_color(pal::brand_border())
                .child(icon_svg("upload", 14.0).text_color(pal::brand_ink())),
        )
        .child(
            text(move || {
                if drag_active.get() {
                    "松开鼠标上传资料"
                } else {
                    "拖拽文件到此处上传"
                }
            })
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(move || {
                if drag_active.get() {
                    pal::brand_ink()
                } else {
                    pal::TEXT_PRIMARY
                }
            }),
        )
        .child(
            text("支持手册, PDF, 图纸, 表格, 图片等 · 点击选择")
                .text_size(px(11.0))
                .text_color(pal::TEXT_FAINT),
        );

    let list_body = dynamic(move || {
        let Some(data) = docs_memo.get() else {
            return empty_state_with_hint(
                "file-text",
                "暂无资料",
                "可保存产品手册, 接线图, 尺寸图或 BOM 表",
            );
        };
        let (docs_db_path, docs) = data.as_ref();
        if docs.is_empty() {
            return empty_state_with_hint(
                "file-text",
                "暂无资料",
                "可保存产品手册, 接线图, 尺寸图或 BOM 表",
            );
        }
        let total_bytes: u64 = docs.iter().map(|d| d.bytes).sum();
        let mut rows = view().flex().flex_col().w_full().gap_1p5();
        for doc in docs {
            rows = rows.child(render_model_doc_row(
                &c_list,
                state,
                &m_list,
                docs_db_path,
                doc,
            ));
        }
        let summary_row = view()
            .flex()
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .w_full()
            .child(
                text(format!(
                    "共 {} 份 · {}",
                    docs.len(),
                    format_bytes(total_bytes)
                ))
                .app_class("tabular-nums")
                .text_size(px(11.0))
                .text_color(pal::TEXT_FAINT),
            );

        if stacked {
            view()
                .flex()
                .flex_col()
                .w_full()
                .gap_2()
                .child(summary_row)
                .child(rows)
                .into_element()
        } else {
            view()
                .flex()
                .flex_col()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .gap_2()
                .overflow_hidden()
                .child(summary_row)
                .child(scroll().flex_1().w_full().min_h(px(0.0)).child(rows))
                .into_element()
        }
    });

    view()
        .flex()
        .flex_col()
        .w_full()
        .when(!stacked, |v| v.flex_1().h_full().min_h(px(0.0)))
        .rounded(px(12.0))
        .bg(pal::card_bg())
        .border_1()
        .border_color(move || {
            if drag_active.get() {
                pal::brand_border()
            } else {
                pal::control_border()
            }
        })
        .app_class("shadow-2xs transition-colors duration-150 ease-out")
        .overflow_hidden()
        .on_file_drag_enter(move |_: &FileDragEvent| drag_active.set(true))
        .on_file_drag_leave(move |_: &()| drag_active.set(false))
        .on_file_drop(move |e: &FileDropEvent| {
            drag_active.set(false);
            if let Some(data) = docs_memo.get_untracked() {
                state.drop_model_docs(&c_drop, m_drop.clone(), data.0.clone(), e);
            }
        })
        .child(header)
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .when(!stacked, |v| v.flex_1().min_h(px(0.0)).overflow_hidden())
                .p_3()
                .gap_2p5()
                .child(drop_zone)
                .child(list_body),
        )
        .into_element()
}

fn doc_kind_visual(
    kind: ModelDocKind,
) -> (
    &'static str,
    pal::AdaptiveColorAlias,
    pal::AdaptiveColorAlias,
    pal::AdaptiveColorAlias,
) {
    match kind {
        ModelDocKind::Pdf => (
            "file-text",
            pal::DANGER_SOFT,
            pal::DANGER_BORDER,
            pal::DANGER,
        ),
        ModelDocKind::Image => (
            "image",
            pal::ACCENT_BLUE_SOFT,
            pal::ACCENT_BLUE_BORDER,
            pal::ACCENT_BLUE,
        ),
        ModelDocKind::Spreadsheet => (
            "table",
            pal::SUCCESS_SOFT,
            pal::SUCCESS_BORDER,
            pal::SUCCESS,
        ),
        ModelDocKind::Document | ModelDocKind::Presentation => (
            "file-text",
            pal::ACCENT_BLUE_SOFT,
            pal::ACCENT_BLUE_BORDER,
            pal::ACCENT_BLUE,
        ),
        ModelDocKind::Archive => (
            "archive",
            pal::WARNING_SOFT,
            pal::WARNING_BORDER,
            pal::WARNING,
        ),
        ModelDocKind::Cad => (
            "layers",
            pal::brand_soft(),
            pal::brand_border(),
            pal::brand_ink(),
        ),
        ModelDocKind::Text | ModelDocKind::Other => {
            ("file", pal::MUTED_BG, pal::BORDER, pal::TEXT_SECONDARY)
        }
    }
}

fn render_model_doc_row(
    ctx: &StudioCtx,
    state: DatabaseState,
    model_name: &str,
    docs_db_path: &Path,
    doc: &ModelDocRecord,
) -> AnyElement {
    let (icon_name, bg_c, bd_c, fg_c) = doc_kind_visual(doc.kind);
    let c_open_row = ctx.clone();
    let db_open_row = docs_db_path.to_path_buf();
    let open_doc_row = doc.clone();
    let c_open_btn = ctx.clone();
    let db_open_btn = docs_db_path.to_path_buf();
    let open_doc_btn = doc.clone();
    let c_export = ctx.clone();
    let db_export = docs_db_path.to_path_buf();
    let export_doc = doc.clone();
    let del_name = doc.file_name.clone();
    let del_model = model_name.to_owned();
    let del_db = docs_db_path.to_path_buf();
    let c_del = ctx.clone();
    let ext_label = if doc.ext.is_empty() {
        "FILE".to_owned()
    } else {
        doc.ext.to_ascii_uppercase()
    };
    let mut meta_parts = vec![
        ext_label,
        format_bytes(doc.bytes),
        doc.formatted_time.clone(),
    ];
    if doc.shared_ref_count > 1 {
        meta_parts.push(format!("{} 个型号共用", doc.shared_ref_count));
    }
    if !doc.blob_cached {
        meta_parts.push("云端".into());
    }
    if let Some(uploader) = doc.uploaded_by.as_deref().filter(|s| !s.is_empty()) {
        meta_parts.push(format!("@{uploader}"));
    }
    let meta_text = meta_parts.join(" · ");
    let del_tip = if doc.shared_ref_count > 1 {
        "取消引用"
    } else {
        "删除"
    };
    let tip_name = doc.file_name.clone();

    view()
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .gap_1p5()
        .px_2()
        .py_1p5()
        .rounded(px(8.0))
        .bg(pal::card_subtle())
        .border_1()
        .border_color(pal::BORDER)
        .hover(|h| h.bg(pal::HOVER_SURFACE).border_color(pal::BORDER_STRONG))
        .child(
            button()
                .flex()
                .flex_row()
                .items_center()
                .flex_1()
                .min_w(px(0.0))
                .gap_2()
                .cursor(Cursor::Pointer)
                .tooltip(
                    view()
                        .px_2()
                        .py_1()
                        .rounded(px(5.5))
                        .bg(pal::POPOVER_BG)
                        .border_1()
                        .border_color(pal::control_border())
                        .app_class("shadow-md")
                        .child(
                            text(tip_name)
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_PRIMARY),
                        ),
                )
                .on_press(move || {
                    state.open_model_doc(&c_open_row, db_open_row.clone(), open_doc_row.clone());
                })
                .child(
                    view()
                        .size(px(30.0))
                        .flex_shrink_0()
                        .rounded(px(7.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(bg_c)
                        .border_1()
                        .border_color(bd_c)
                        .child(icon_svg(icon_name, 14.0).text_color(fg_c)),
                )
                .child(
                    view()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap_0p5()
                        .child(
                            text(doc.file_name.clone())
                                .w_full()
                                .truncate()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_PRIMARY),
                        )
                        .child(
                            text(meta_text)
                                .w_full()
                                .truncate()
                                .app_class("tabular-nums")
                                .text_size(px(11.0))
                                .text_color(pal::TEXT_FAINT),
                        ),
                ),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .flex_shrink_0()
                .items_center()
                .gap_1()
                .child(compact_btn("查看", false, move || {
                    state.open_model_doc(&c_open_btn, db_open_btn.clone(), open_doc_btn.clone());
                }))
                .child(
                    button()
                        .accessibility_label("导出文件")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(26.0))
                        .rounded(px(6.0))
                        .cursor(Cursor::Pointer)
                        .bg(pal::card_bg())
                        .border_1()
                        .border_color(pal::BORDER)
                        .hover(|h| h.bg(pal::HOVER_SURFACE).border_color(pal::BORDER_STRONG))
                        .tooltip(
                            view()
                                .px_2()
                                .py_1()
                                .rounded(px(5.5))
                                .bg(pal::POPOVER_BG)
                                .border_1()
                                .border_color(pal::control_border())
                                .app_class("shadow-md")
                                .child(
                                    text("导出文件")
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(pal::TEXT_PRIMARY),
                                ),
                        )
                        .on_press(move || {
                            state.export_model_doc_dialog(
                                &c_export,
                                db_export.clone(),
                                export_doc.clone(),
                            );
                        })
                        .child(icon_svg("download", 13.0).text_color(pal::TEXT_SECONDARY)),
                )
                .child(
                    button()
                        .accessibility_label("删除")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(26.0))
                        .rounded(px(6.0))
                        .cursor(Cursor::Pointer)
                        .bg(pal::DANGER_SOFT)
                        .border_1()
                        .border_color(pal::DANGER_BORDER)
                        .hover(|h| h.opacity(0.85))
                        .tooltip(
                            view()
                                .px_2()
                                .py_1()
                                .rounded(px(5.5))
                                .bg(pal::POPOVER_BG)
                                .border_1()
                                .border_color(pal::control_border())
                                .app_class("shadow-md")
                                .child(
                                    text(del_tip)
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(pal::TEXT_PRIMARY),
                                ),
                        )
                        .on_press(move || {
                            state.delete_model_doc_file(
                                &c_del,
                                del_db.clone(),
                                del_model.clone(),
                                del_name.clone(),
                            );
                        })
                        .child(icon_svg("trash", 13.0).text_color(pal::DANGER)),
                ),
        )
        .into_element()
}

fn render_unit_card(
    ctx: &StudioCtx,
    state: DatabaseState,
    model_name: &str,
    unit_sn: String,
    unit_unassigned: bool,
    is_live: Memo<bool>,
) -> AnyElement {
    let c_open = ctx.clone();
    let m_open = model_name.to_owned();
    let sn_open = unit_sn.clone();
    let c_del = ctx.clone();
    let m_del = model_name.to_owned();
    let sn_del = unit_sn.clone();
    let m_memo = model_name.to_owned();
    let sn_memo = unit_sn.clone();
    let sn_fallback = unit_sn;
    let unit_memo = computed(move || {
        state
            .models
            .get()
            .iter()
            .find(|m| m.name == m_memo)
            .and_then(|m| m.units.iter().find(|u| u.sn == sn_memo))
            .cloned()
    });

    let card_btn = button()
        .flex()
        .flex_col()
        .w_full()
        .p_3p5()
        .gap_2p5()
        .rounded(px(12.0))
        .cursor(Cursor::Pointer)
        .bg(pal::card_bg())
        .border_1()
        .border_color(move || {
            if is_live.get() {
                pal::brand_border()
            } else {
                pal::control_border()
            }
        })
        .app_class("shadow-2xs transition-colors duration-150 ease-out")
        .hover(|h| h.bg(pal::card_subtle()).border_color(pal::primary_border()))
        .on_press(move || state.open_unit(&c_open, m_open.clone(), sn_open.clone()))
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .min_w(px(0.0))
                .pr(px(30.0))
                .gap_2()
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .flex_1()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .gap_2()
                        .child(icon_svg("cpu", 15.0).flex_shrink_0().text_color(
                            if unit_unassigned {
                                pal::TEXT_MUTED
                            } else {
                                pal::brand_ink()
                            },
                        ))
                        .child(
                            text(move || {
                                let title = unit_memo
                                    .get()
                                    .map(|u| {
                                        rt_shared::device_sn::format_sample_title(
                                            &u.sn,
                                            u.label.as_deref(),
                                            u.mcu_uid.as_deref(),
                                        )
                                    })
                                    .unwrap_or_else(|| {
                                        rt_shared::device_sn::format_sample_title(
                                            &sn_fallback,
                                            None,
                                            None,
                                        )
                                    });
                                SharedString::from(title)
                            })
                            .flex_1()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .truncate()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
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
                            if let Some(u) = unit_memo.get()
                                && let Some(uid) = u.mcu_uid.as_deref()
                                && rt_shared::device_sn::distinct_label(
                                    u.label.as_deref(),
                                    Some(uid),
                                )
                                .is_some()
                            {
                                text(rt_shared::device_sn::format_uid_badge(uid, 16))
                                    .app_class("tabular-nums")
                                    .whitespace_nowrap()
                                    .text_xs()
                                    .font_family(pal::FONT_MONO)
                                    .text_color(pal::TEXT_FAINT)
                                    .into_element()
                            } else {
                                view().into_element()
                            }
                        }))
                        .child(dynamic(move || {
                            if is_live.get() {
                                status_badge("在线", "success")
                            } else {
                                view().into_element()
                            }
                        }))
                        .child(icon_svg("chevron-right", 14.0).text_color(pal::TEXT_FAINT)),
                ),
        )
        .child(dynamic(move || {
            let Some(unit) = unit_memo.get() else {
                return view().into_element();
            };
            let test_badge = match &unit.latest_test_verdict {
                Some(v) => status_badge(
                    format!("验收 {} ({})", verdict_label(v), unit.latest_test_summary),
                    verdict_tone(v),
                ),
                None => status_badge("暂无验收报告", "neutral"),
            };
            view()
                .flex()
                .flex_col()
                .w_full()
                .gap_2p5()
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .child(test_badge)
                        .when(unit.calibration_count > 0, |v| {
                            v.child(status_badge(
                                format!("{} 次校准", unit.calibration_count),
                                "info",
                            ))
                        })
                        .when(unit.error_event_count > 0, |v| {
                            v.child(status_badge(
                                format!("{} 条故障", unit.error_event_count),
                                "warning",
                            ))
                        }),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .w_full()
                        .gap_x_4()
                        .gap_y_1()
                        .child(mini_stat("会话", unit.session_count.to_string()))
                        .child(mini_stat("参数", unit.param_snapshot_count.to_string()))
                        .child(mini_stat("数据库", unit.db_file_count.to_string()))
                        .child(mini_stat(
                            "示波器",
                            format_compact_count(unit.scope_sample_count),
                        ))
                        .child(mini_stat("报告", unit.test_report_count.to_string()))
                        .child(mini_stat(
                            "截屏录屏",
                            (unit.screenshot_count + unit.recording_count).to_string(),
                        ))
                        .when(unit.backup_count > 0, |v| {
                            v.child(mini_stat("备份", unit.backup_count.to_string()))
                        }),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .w_full()
                        .pt_2()
                        .border_t_1()
                        .border_color(pal::BORDER)
                        .child(
                            text(if unit.last_activity.is_empty() {
                                "暂无活动时间".into()
                            } else {
                                format!("最近更新 {}", unit.last_activity)
                            })
                            .app_class("tabular-nums")
                            .text_xs()
                            .text_color(pal::TEXT_FAINT),
                        )
                        .child(
                            text(format_bytes(unit.total_bytes))
                                .app_class("tabular-nums")
                                .text_xs()
                                .font_family(pal::FONT_MONO)
                                .text_color(pal::TEXT_MUTED),
                        ),
                )
                .into_element()
        }));

    view()
        .relative()
        .w(px(340.0))
        .min_w(px(280.0))
        .flex_grow(1.0)
        .child(card_btn)
        .child(
            view().absolute().top(px(11.0)).right(px(12.0)).child(
                button()
                    .accessibility_label("删除样品")
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(26.0))
                    .rounded(px(6.0))
                    .cursor(Cursor::Pointer)
                    .bg(pal::DANGER_SOFT)
                    .border_1()
                    .border_color(pal::DANGER_BORDER)
                    .hover(|h| h.opacity(0.85))
                    .tooltip(
                        view()
                            .px_2()
                            .py_1()
                            .rounded(px(5.5))
                            .bg(pal::POPOVER_BG)
                            .border_1()
                            .border_color(pal::control_border())
                            .app_class("shadow-md")
                            .child(
                                text("删除样品")
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(pal::TEXT_PRIMARY),
                            ),
                    )
                    .on_press(move || {
                        state.request_delete_unit(&c_del, m_del.clone(), sn_del.clone());
                    })
                    .child(icon_svg("trash", 13.0).text_color(pal::DANGER)),
            ),
        )
        .into_element()
}

fn mini_stat(label: &str, value: String) -> AnyElement {
    view()
        .flex()
        .flex_row()
        .items_center()
        .gap_1()
        .child(
            text(label.to_owned())
                .text_xs()
                .line_height(px(16.0))
                .text_color(pal::TEXT_FAINT),
        )
        .child(
            text(value)
                .app_class("tabular-nums")
                .text_xs()
                .line_height(px(16.0))
                .font_family(pal::FONT_MONO)
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal::TEXT_PRIMARY),
        )
        .into_element()
}

fn render_unit_detail_view(
    ctx: &StudioCtx,
    state: DatabaseState,
    model_name: String,
    sn: String,
) -> AnyElement {
    let c_body = ctx.clone();
    let c_del = ctx.clone();
    let m_del = model_name.clone();
    let sn_del = sn.clone();
    let m_hdr = model_name.clone();
    let sn_hdr = sn.clone();
    let header_title = computed(move || {
        if let Some(d) = state
            .detail
            .get()
            .filter(|d| d.model_name == m_hdr && d.sn == sn_hdr)
        {
            let title = rt_shared::device_sn::format_sample_title(
                &d.sn,
                d.label.as_deref(),
                d.mcu_uid.as_deref(),
            );
            return (format!("{m_hdr} / {title}"), d.mcu_uid.clone());
        }
        if let Some(u) = state
            .models
            .get()
            .iter()
            .find(|m| m.name == m_hdr)
            .and_then(|m| m.units.iter().find(|u| u.sn == sn_hdr))
        {
            let title = rt_shared::device_sn::format_sample_title(
                &u.sn,
                u.label.as_deref(),
                u.mcu_uid.as_deref(),
            );
            return (format!("{m_hdr} / {title}"), u.mcu_uid.clone());
        }
        let title = rt_shared::device_sn::format_sample_title(&sn_hdr, None, None);
        let uid = rt_shared::device_sn::is_uid_key(&sn_hdr).then(|| sn_hdr.clone());
        (format!("{m_hdr} / {title}"), uid)
    });
    let header_meta = computed(move || {
        state
            .detail
            .get()
            .map(|d| (d.total_bytes, d.last_activity.clone()))
    });
    let has_detail = computed(move || state.detail.get().is_some());
    let show_loading = computed(move || state.detail_loading.get() && !has_detail.get());

    view()
        .flex()
        .flex_col()
        .flex_1()
        .size_full()
        .min_h(px(0.0))
        .overflow_hidden()
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .px_4()
                .py_3()
                .bg(pal::card_bg())
                .border_b_1()
                .border_color(pal::BORDER)
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .w_full()
                        .gap_2()
                        .child(
                            view()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(
                                    text(move || SharedString::from(header_title.get().0))
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(pal::TEXT_PRIMARY),
                                )
                                .child(dynamic(move || match header_title.get().1 {
                                    Some(uid) => {
                                        text(rt_shared::device_sn::format_uid_badge(&uid, 32))
                                            .app_class("tabular-nums")
                                            .text_xs()
                                            .font_family(pal::FONT_MONO)
                                            .text_color(pal::TEXT_FAINT)
                                            .into_element()
                                    }
                                    None => view().into_element(),
                                })),
                        )
                        .child(dynamic(move || {
                            let Some((total_bytes, last_activity)) = header_meta.get() else {
                                return view().into_element();
                            };
                            text(format!(
                                "{} · 最近更新 {}",
                                format_bytes(total_bytes),
                                if last_activity.is_empty() {
                                    "—"
                                } else {
                                    &last_activity
                                }
                            ))
                            .app_class("tabular-nums")
                            .text_xs()
                            .text_color(pal::TEXT_MUTED)
                            .into_element()
                        })),
                ),
        )
        .child(
            view()
                .flex()
                .flex_col()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .bg(pal::app_bg())
                .overflow_hidden()
                .child(dynamic(move || {
                    if show_loading.get() {
                        return empty_state(
                            "loader-circle",
                            "正在读取设备测试数据与 SQLite 数据库...",
                        );
                    }
                    if !has_detail.get() {
                        return empty_state("database", "未能加载该编号数据");
                    }
                    render_detail_body(&c_body, state)
                })),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .flex_shrink_0()
                .w_full()
                .px_4()
                .py_2p5()
                .bg(pal::card_bg())
                .border_t_1()
                .border_color(pal::BORDER)
                .child(action_btn(
                    "返回",
                    Some("guide-left"),
                    BtnTone::Outline,
                    false,
                    move || state.back_to_model(),
                ))
                .child(action_btn(
                    "删除样品",
                    Some("trash"),
                    BtnTone::Danger,
                    false,
                    move || state.request_delete_unit(&c_del, m_del.clone(), sn_del.clone()),
                )),
        )
        .into_element()
}

fn render_delete_confirm_modal(
    ctx: &StudioCtx,
    state: DatabaseState,
    target: PendingDelete,
) -> AnyElement {
    on_key_with(
        "escape",
        KeyOptions {
            when: nsh_core::keymap::When::Always,
            over_focused: nsh_core::keymap::OverFocused::Always,
            ..Default::default()
        },
        move |_| state.cancel_pending_delete(),
    );

    let (title, desc, confirm_label) = match target {
        PendingDelete::Model {
            model_name,
            is_external,
            unit_count,
            doc_count,
            ..
        } => {
            if is_external {
                (
                    "删除非工程型号记录",
                    format!(
                        "确定删除 \"{model_name}\" 吗? 将清除该型号下的 {unit_count} 个样品, {doc_count} 份资料及本地设备记录目录."
                    ),
                    "删除型号",
                )
            } else {
                (
                    "清空型号数据库记录",
                    format!(
                        "确定清空 \"{model_name}\" 的全部数据库记录吗? 将清除 {unit_count} 个样品, {doc_count} 份资料及本地测试文件, 工程配置文件 (.rtcode.json) 不会被删除."
                    ),
                    "清空记录",
                )
            }
        }
        PendingDelete::Unit {
            model_name,
            display_title,
            ..
        } => (
            "删除样品记录",
            format!(
                "确定从 \"{model_name}\" 中删除样品 \"{display_title}\" 吗? 该样品的会话日志, 示波器波形, 测试报告与截屏录屏将被一并清除."
            ),
            "删除样品",
        ),
        PendingDelete::TestReport {
            model_name,
            sn,
            file_name,
            ..
        } => (
            "删除测试报告",
            format!("确定删除 \"{model_name} / {sn}\" 下的测试报告 \"{file_name}\" 吗?"),
            "删除报告",
        ),
        PendingDelete::Session {
            model_name,
            sn,
            session_id,
            started_at,
            ..
        } => {
            let msg = if started_at.is_empty() {
                format!(
                    "确定删除 \"{model_name} / {sn}\" 的会话 #{session_id} 及其关联事件, 快照与录波数据吗?"
                )
            } else {
                format!(
                    "确定删除 \"{model_name} / {sn}\" 的会话 #{session_id} ({started_at}) 及其关联事件, 快照与录波数据吗?"
                )
            };
            ("删除连接会话", msg, "删除会话")
        }
    };

    let c_confirm = ctx.clone();
    let busy = state.busy_action.get();

    view()
        .app_class(crate::ui::theme::MODAL_BACKDROP_CLASS)
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(AdaptiveColor::rgb(0x000000, 0x000000).opacity(0.45))
        .child(
            view()
                .app_class(crate::ui::theme::MODAL_CARD_CLASS)
                .flex()
                .flex_col()
                .w(px(420.0))
                .max_w(relative(0.92))
                .overflow_hidden()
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
                        .gap_2()
                        .child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(icon_svg("trash", 15.0).text_color(pal::DANGER))
                                .child(
                                    text(title)
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(pal::TEXT_PRIMARY),
                                ),
                        )
                        .child(
                            button()
                                .size(px(26.0))
                                .rounded_md()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor(Cursor::Pointer)
                                .hover(|h| h.bg(pal::HOVER_SURFACE))
                                .on_press(move || state.cancel_pending_delete())
                                .child(icon_svg("x", 14.0).text_color(pal::TEXT_MUTED)),
                        ),
                )
                .child(
                    text(desc)
                        .w_full()
                        .min_w(px(0.0))
                        .text_xs()
                        .line_height(px(18.0))
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap_2()
                        .pt_1()
                        .child(action_btn(
                            "取消",
                            None,
                            BtnTone::Outline,
                            busy,
                            move || state.cancel_pending_delete(),
                        ))
                        .child(action_btn(
                            confirm_label,
                            Some("trash"),
                            BtnTone::Danger,
                            busy,
                            move || state.confirm_pending_delete(&c_confirm),
                        )),
                ),
        )
        .into_element()
}

fn render_detail_body(ctx: &StudioCtx, state: DatabaseState) -> AnyElement {
    view()
        .flex()
        .flex_col()
        .flex_1()
        .size_full()
        .min_h(px(0.0))
        .max_w(px(1680.0))
        .p_4()
        .overflow_hidden()
        .child(render_database_tab(ctx, state))
        .into_element()
}

fn format_trim_f64(v: f64) -> String {
    let raw = format!("{v:.2}");
    raw.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[cfg(test)]
mod tests {
    use super::super::store::{DatabaseModel, DatabaseUnitSummary};
    use super::*;
    use nsh_core::{ApproxTextEngine, Core, MountItem, Size, element::Root};
    use std::path::PathBuf;

    #[derive(Debug, Clone, PartialEq, Eq, Props)]
    struct UnitCardTestProps {
        label: Option<String>,
        live: bool,
    }

    #[test]
    fn unit_card_header_deduplicates_uid_label_and_never_overlaps_uid_badge() {
        crate::install();

        #[component]
        fn UnitCardHarness(props: UnitCardTestProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let doc = crate::ui::workbench::load_repo_workbench();
            let ctx = StudioCtx::new_headless(doc, true);
            super::super::bind(&ctx);
            let state = DatabaseState::get(&ctx);
            let uid = "200037001651333532333638".to_owned();
            state.models.set(Rc::new(vec![DatabaseModel {
                name: "FSANeo".into(),
                project_path: None,
                project_dir: PathBuf::new(),
                units_root: PathBuf::new(),
                is_external: false,
                actuator_name: String::new(),
                mcu: String::new(),
                board_model: String::new(),
                rated_current_a: None,
                max_current_a: None,
                reducer_ratio: None,
                rated_output_torque_nm: None,
                max_output_torque_nm: None,
                encoder_name: String::new(),
                encoder_detail: String::new(),
                torque_sensor: None,
                torque_sensor_range_nm: None,
                units: vec![DatabaseUnitSummary {
                    sn: uid.clone(),
                    mcu_uid: Some(uid.clone()),
                    label: props.label.clone(),
                    is_unassigned: false,
                    dir: PathBuf::new(),
                    session_count: 17,
                    event_count: 0,
                    error_event_count: 18,
                    param_snapshot_count: 23,
                    calibration_count: 7,
                    db_file_count: 1,
                    scope_block_count: 0,
                    scope_sample_count: 50_810_000,
                    test_report_count: 0,
                    latest_test_verdict: None,
                    latest_test_summary: String::new(),
                    backup_count: 0,
                    screenshot_count: 0,
                    recording_count: 0,
                    total_bytes: 1_782_000_000,
                    last_activity: "2026-12-29 18:34:52".into(),
                }],
                docs: Vec::new(),
                records_db_path: PathBuf::new(),
            }]));
            let live = props.live;
            let live_memo = computed(move || live);
            render_unit_card(&ctx, state, "FSANeo", uid, false, live_memo)
        }

        {
            let mut core = Core::new(ApproxTextEngine, Size::new(px(340.0), px(220.0)));
            let root = Root::new::<UnitCardHarness>(|| UnitCardTestProps {
                label: Some("200037001651333532333638".into()),
                live: false,
            });
            core.mount_root(&root);
            let batch = core.commit().expect("card mounted");
            let texts: Vec<String> = batch
                .items
                .iter()
                .filter_map(|item| match item {
                    MountItem::Text { text, .. } => Some(text.text.to_string()),
                    _ => None,
                })
                .collect();
            assert!(
                !texts.iter().any(|t| t.starts_with("编号 ")),
                "UID should not render as 编号: {texts:?}"
            );
            assert_eq!(
                texts
                    .iter()
                    .filter(|t| t.as_str() == "UID 20003700..32333638")
                    .count(),
                1,
                "UID should render once: {texts:?}"
            );
        }

        {
            let mut core = Core::new(ApproxTextEngine, Size::new(px(340.0), px(220.0)));
            let root = Root::new::<UnitCardHarness>(|| UnitCardTestProps {
                label: Some("20261229-高低温老化耐久测试长名称样机-A001".into()),
                live: true,
            });
            core.mount_root(&root);
            let batch = core.commit().expect("card mounted");
            let mut title_id = None;
            let mut uid_id = None;
            for item in &batch.items {
                if let MountItem::Text { id, text, .. } = item {
                    let s = text.text.to_string();
                    if s.starts_with("编号 ") {
                        title_id = Some(*id);
                    } else if s == "UID 20003700..32333638" {
                        uid_id = Some(*id);
                    }
                }
            }
            let title_m = core.measure(title_id.expect("title mounted")).unwrap();
            let uid_m = core.measure(uid_id.expect("uid badge mounted")).unwrap();
            assert!(
                title_m.page.x.0 + title_m.frame.size.width.0 <= uid_m.page.x.0 + 0.5,
                "title ({title_m:?}) overlapped uid badge ({uid_m:?})"
            );
        }
    }
}
