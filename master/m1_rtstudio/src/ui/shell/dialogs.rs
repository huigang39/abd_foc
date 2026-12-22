use super::*;

pub(super) fn render_unsaved_exit_modal(ctx: &StudioCtx) -> AnyElement {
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
        let c_esc = c.clone();
        on_key_with(
            "escape",
            KeyOptions {
                when: nsh_core::keymap::When::Always,
                over_focused: nsh_core::keymap::OverFocused::Always,
                ..Default::default()
            },
            move |_| c_esc.show_exit_modal.set(false),
        );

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
                    .max_w(relative(0.92))
                    .overflow_hidden()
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
                        text(format!("是否保存\"{name}\"的修改?"))
                            .w_full()
                            .min_w(px(0.0))
                            .text_xs()
                            .text_color(pal::TEXT_SECONDARY),
                    )
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .justify_end()
                            .gap_2()
                            .child(action_btn(
                                "取消",
                                None,
                                BtnTone::Outline,
                                false,
                                move || {
                                    c_can.show_exit_modal.set(false);
                                },
                            ))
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

pub(super) fn render_updates_modal(ctx: &StudioCtx) -> AnyElement {
    let c = ctx.clone();
    let release_section = crate::ui::extension::current()
        .updates
        .map(|updates| (updates.modal_section)());
    dynamic(move || {
        if !c.show_updates.get() {
            return view().into_element();
        }
        let close = c.show_updates;
        on_key_with(
            "escape",
            KeyOptions {
                when: nsh_core::keymap::When::Always,
                over_focused: nsh_core::keymap::OverFocused::Always,
                ..Default::default()
            },
            move |_| close.set(false),
        );
        let header = view()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(
                text("软件更新")
                    .flex_1()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::TEXT_PRIMARY),
            )
            .child(action_btn(
                "关闭",
                None,
                BtnTone::Outline,
                false,
                move || close.set(false),
            ));
        let body = release_section
            .as_ref()
            .and_then(|render| render(&c))
            .unwrap_or_else(|| {
                view()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .px_3()
                    .py_2p5()
                    .rounded_md()
                    .bg(pal::card_subtle())
                    .child(
                        text(format!("ABD-FOC v{}", crate::ui::APP_VERSION))
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::TEXT_PRIMARY),
                    )
                    .child(
                        text("当前版本未启用软件自更新服务.")
                            .text_xs()
                            .text_color(pal::TEXT_SECONDARY),
                    )
                    .into_element()
            });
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
                    .w(px(620.))
                    .max_w(relative(0.94))
                    .p_4()
                    .gap_3()
                    .rounded_xl()
                    .bg(pal::POPOVER_BG)
                    .border_1()
                    .border_color(pal::BORDER_STRONG)
                    .child(header)
                    .child(body),
            )
            .into_element()
    })
    .into_element()
}

pub(super) fn render_components_modal(ctx: &StudioCtx) -> AnyElement {
    let c = ctx.clone();
    dynamic(move || {
        if !c.show_components.get() || !c.developer_mode.get() {
            return view().into_element();
        }
        let close = c.show_components;
        on_key_with(
            "escape",
            KeyOptions {
                when: nsh_core::keymap::When::Always,
                over_focused: nsh_core::keymap::OverFocused::Always,
                ..Default::default()
            },
            move |_| close.set(false),
        );
        let check = c.clone();
        let header = view()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(
                text("组件管理")
                    .flex_1()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::TEXT_PRIMARY),
            )
            .child(dynamic(move || {
                let check = check.clone();
                action_btn(
                    "检查组件更新",
                    Some("refresh"),
                    BtnTone::Outline,
                    check.active_job.get().is_some(),
                    move || check.call_rtcode("components.check", json!({}), None),
                )
            }))
            .child(action_btn(
                "关闭",
                None,
                BtnTone::Outline,
                false,
                move || close.set(false),
            ));
        let entries = crate::ui::renderer::render_block(
            &c,
            &json!({"kind":"component_updates", "itemsPath":"$code/components"}),
        );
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
                    .w(px(816.))
                    .max_w(relative(0.96))
                    .h(px(402.))
                    .max_h(relative(0.92))
                    .p_4()
                    .gap_3()
                    .rounded_xl()
                    .bg(pal::POPOVER_BG)
                    .border_1()
                    .border_color(pal::BORDER_STRONG)
                    .child(header)
                    .child(scroll().flex_1().min_h(px(0.)).child(entries)),
            )
            .into_element()
    })
    .into_element()
}

fn path_tooltip(full_path: &str) -> View {
    view()
        .px_2()
        .py_1()
        .rounded(px(5.5))
        .bg(pal::POPOVER_BG)
        .border_1()
        .border_color(pal::control_border())
        .app_class("shadow-md")
        .child(
            text(full_path.to_owned())
                .text_xs()
                .text_color(pal::TEXT_PRIMARY),
        )
}

fn render_tool_row(
    tool: &'static str,
    bin: Option<PathBuf>,
    port: Option<u16>,
    draft: Signal<String>,
    on_blur: impl Fn() + 'static,
) -> View {
    let endpoint_txt = match (&bin, port) {
        (Some(_), Some(p)) => format!("127.0.0.1:{p}"),
        (Some(_), None) => "未连接".into(),
        (None, _) => "未检测到可执行文件".into(),
    };
    let bin_txt = bin.map(|b| b.display().to_string());
    view()
        .w_full()
        .min_w(px(0.0))
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap_1()
        .p_2p5()
        .rounded_md()
        .bg(pal::card_subtle())
        .border_1()
        .border_color(pal::BORDER)
        .child(
            view()
                .w_full()
                .min_w(px(0.0))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    text(tool.to_owned())
                        .flex_shrink_0()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .child(
                    text(endpoint_txt)
                        .min_w(px(0.0))
                        .truncate()
                        .app_class("tabular-nums")
                        .text_xs()
                        .text_color(pal::TEXT_FAINT),
                ),
        )
        .when_some(bin_txt, |card, path| {
            card.child(
                view()
                    .w_full()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .tooltip(path_tooltip(&path))
                    .child(
                        text(path)
                            .w_full()
                            .min_w(px(0.0))
                            .truncate()
                            .text_xs()
                            .text_color(pal::TEXT_FAINT),
                    ),
            )
        })
        .child(
            crate::ui::widgets::editable_input(draft, nsh_core::element::element_ref())
                .w_full()
                .h(px(26.0))
                .px_2()
                .rounded(px(4.0))
                .bg(pal::card_bg())
                .border_1()
                .border_color(pal::BORDER)
                .text_xs()
                .text_color(pal::TEXT_PRIMARY)
                .placeholder("自动发现")
                .on_blur(on_blur),
        )
}

fn render_tools_settings_card(
    close_btn: AnyElement,
    rows: [View; 3],
    config_path: String,
    reconnect_btn: AnyElement,
) -> View {
    let [r_code, r_link, r_scope] = rows;
    view()
        .flex()
        .flex_col()
        .w(px(560.0))
        .max_w(relative(0.92))
        .max_h(relative(0.92))
        .overflow_hidden()
        .p_4()
        .gap_3()
        .rounded_xl()
        .bg(pal::POPOVER_BG)
        .border_1()
        .border_color(pal::BORDER_STRONG)
        .child(
            view()
                .w_full()
                .min_w(px(0.0))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    text("服务设置")
                        .flex_1()
                        .min_w(px(0.0))
                        .truncate()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .child(view().flex_shrink_0().child(close_btn)),
        )
        .child(r_code)
        .child(r_link)
        .child(r_scope)
        .child(
            view()
                .w_full()
                .min_w(px(0.0))
                .flex()
                .flex_row()
                .justify_between()
                .items_center()
                .gap_3()
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .tooltip(path_tooltip(&config_path))
                        .child(
                            text(config_path)
                                .w_full()
                                .min_w(px(0.0))
                                .truncate()
                                .text_xs()
                                .text_color(pal::TEXT_FAINT),
                        ),
                )
                .child(view().flex_shrink_0().child(reconnect_btn)),
        )
}

pub(super) fn render_tools_settings_modal(ctx: &StudioCtx) -> AnyElement {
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
        let c_esc = c.clone();
        let c_rec = c.clone();
        let reconnecting = signal(false);
        on_key_with(
            "escape",
            KeyOptions {
                when: nsh_core::keymap::When::Always,
                over_focused: nsh_core::keymap::OverFocused::Always,
                ..Default::default()
            },
            move |_| c_esc.show_tools_modal.set(false),
        );
        let draft_rtcode = signal(cfg.rtcode.unwrap_or_default());
        let draft_rtlink = signal(cfg.rtlink.unwrap_or_default());
        let draft_rtscope = signal(cfg.rtscope.unwrap_or_default());

        let mk_row =
            |tool: &'static str, bin: Option<PathBuf>, port: Option<u16>, draft: Signal<String>| {
                let c_err = c.clone();
                let orch_sv = Arc::clone(&c.orch);
                render_tool_row(tool, bin, port, draft, move || {
                    let v = draft.get_untracked();
                    let opt = (!v.trim().is_empty()).then(|| v.trim().to_owned());
                    if let Err(err) = orch_sv.set_tool_path(tool, opt) {
                        c_err.push_toast("danger", "保存工具路径失败", err);
                    }
                })
            };

        let close_btn = action_btn("关闭", None, BtnTone::Outline, false, move || {
            c_cls.show_tools_modal.set(false);
        });
        let reconnect_btn = dynamic(move || {
            let c_rec = c_rec.clone();
            let disabled =
                reconnecting.get() || c_rec.is_booting() || c_rec.active_job.get().is_some();
            action_btn(
                if reconnecting.get() {
                    "重连中..."
                } else {
                    "重连服务"
                },
                Some("refresh"),
                BtnTone::Primary,
                disabled,
                move || {
                    for (tool, sig) in [
                        ("rtcode", draft_rtcode),
                        ("rtlink", draft_rtlink),
                        ("rtscope", draft_rtscope),
                    ] {
                        let v = sig.get_untracked();
                        let opt = (!v.trim().is_empty()).then(|| v.trim().to_owned());
                        if let Err(err) = c_rec.orch.set_tool_path(tool, opt) {
                            c_rec.push_toast("danger", "保存工具路径失败", err);
                            return;
                        }
                    }
                    reconnecting.set(true);
                    let ctx_r = c_rec.clone();
                    let orch = Arc::clone(&ctx_r.orch);
                    spawn(async move {
                        let res = blocking(move || {
                            orch.reconnect()?;
                            if let Ok(prof) = orch.call("rtcode", "project.profile", json!({})) {
                                let _ = orch.call(
                                    "rtlink",
                                    "device.load_description",
                                    json!({"profile": prof}),
                                );
                            }
                            if let Ok(sprof) =
                                orch.call("rtcode", "project.scope_profile", json!({}))
                            {
                                let _ = orch.call(
                                    "rtscope",
                                    "scope.configure",
                                    json!({"action": "apply_profile", "profile": sprof}),
                                );
                            }
                            let cs = orch
                                .call("rtcode", "project.state", json!({}))
                                .unwrap_or(Value::Null);
                            let ls = orch
                                .call("rtlink", "device.query", json!({}))
                                .unwrap_or(Value::Null);
                            let ss = orch
                                .call("rtscope", "scope.read", json!({}))
                                .unwrap_or(Value::Null);
                            Ok::<_, String>((cs, ls, ss))
                        })
                        .await;
                        reconnecting.set(false);
                        match res {
                            Ok(Ok((cs, ls, ss))) => {
                                ctx_r.apply_rtcode_payload(cs);
                                ctx_r.apply_rtlink_payload(ls, None);
                                ctx_r.reset_scope();
                                ctx_r.scope_frame.set(Rc::new(ss));
                            }
                            Ok(Err(error)) => ctx_r.push_toast("danger", "配套工具检查失败", error),
                            Err(_) => ctx_r.push_toast("danger", "重连服务失败", "请检查工具路径"),
                        }
                        rev.set(rev.get_untracked() + 1);
                    });
                },
            )
        })
        .into_element();

        view()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(AdaptiveColor::rgb(0x000000, 0x000000).opacity(0.45))
            .child(render_tools_settings_card(
                close_btn,
                [
                    mk_row("rtcode", disc.rtcode_bin, disc.rtcode_port, draft_rtcode),
                    mk_row("rtlink", disc.rtlink_bin, disc.rtlink_port, draft_rtlink),
                    mk_row(
                        "rtscope",
                        disc.rtscope_bin,
                        disc.rtscope_port,
                        draft_rtscope,
                    ),
                ],
                ToolPathsConfig::config_file().display().to_string(),
                reconnect_btn,
            ))
            .into_element()
    })
    .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{ApproxTextEngine, Core, MountItem, element::Root};

    const LONG_RTCODE: &str =
        r"D:\GitSpace\Private\abd_foc\target\rtstudio-tools\debug\session-Yazlqa\rtcode.exe";
    const LONG_RTLINK: &str =
        r"D:\GitSpace\Private\abd_foc\target\rtstudio-tools\debug\session-Yazlqa\rtlink.exe";
    const LONG_RTSCOPE: &str =
        r"D:\GitSpace\Private\abd_foc\target\rtstudio-tools\debug\session-Yazlqa\rtscope.exe";
    const LONG_CONFIG: &str =
        r"C:\Users\very_long_username_for_testing_overflow\AppData\Local\rtstudio\tools.json";

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct ToolsModalTestProps {}

    #[component]
    fn ToolsModalTest(_props: ToolsModalTestProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        let d1 = signal(String::new());
        let d2 = signal(String::new());
        let d3 = signal(String::new());
        view()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(render_tools_settings_card(
                action_btn("关闭", None, BtnTone::Outline, false, || {}),
                [
                    render_tool_row(
                        "rtcode",
                        Some(PathBuf::from(LONG_RTCODE)),
                        Some(6694),
                        d1,
                        || {},
                    ),
                    render_tool_row(
                        "rtlink",
                        Some(PathBuf::from(LONG_RTLINK)),
                        Some(6696),
                        d2,
                        || {},
                    ),
                    render_tool_row(
                        "rtscope",
                        Some(PathBuf::from(LONG_RTSCOPE)),
                        Some(6695),
                        d3,
                        || {},
                    ),
                ],
                LONG_CONFIG.to_owned(),
                action_btn("重连服务", Some("refresh"), BtnTone::Primary, false, || {}),
            ))
    }

    #[test]
    fn tools_settings_long_paths_stay_inside_modal() {
        for viewport_w in [900.0_f32, 500.0, 420.0] {
            let expected_modal_w = 560.0_f32.min(viewport_w * 0.92);
            let modal_left = (viewport_w - expected_modal_w) * 0.5;
            let modal_right = modal_left + expected_modal_w;

            let mut core = Core::new(ApproxTextEngine, Size::new(px(viewport_w), px(640.0)));
            core.mount_root(&Root::new::<ToolsModalTest>(ToolsModalTestProps::default));
            let mount = core.commit().unwrap();

            let mut found_paths = 0usize;
            let mut found_config = false;
            let mut rtcode_right = None;
            let mut port_left = None;
            let mut config_right = None;
            let mut reconnect_left = None;

            for item in &mount.items {
                let MountItem::Text { id, text, .. } = item else {
                    continue;
                };
                let bounds = core.measure(*id).unwrap();
                let left = bounds.page.x.0;
                let right = left + bounds.frame.size.width.0;
                assert!(
                    left >= modal_left - 0.5 && right <= modal_right + 0.5,
                    "text {:?} overflowed modal [{modal_left}, {modal_right}] at viewport {viewport_w}: [{left}, {right}]",
                    text.text.as_str()
                );
                match text.text.as_str() {
                    "rtcode" => rtcode_right = Some(right),
                    "127.0.0.1:6694" => port_left = Some(left),
                    LONG_RTCODE | LONG_RTLINK | LONG_RTSCOPE => found_paths += 1,
                    LONG_CONFIG => {
                        found_config = true;
                        config_right = Some(right);
                    }
                    "重连服务" => reconnect_left = Some(left),
                    _ => {}
                }
            }

            assert_eq!(found_paths, 3, "expected all 3 tool binary paths");
            assert!(found_config, "expected config file path");
            assert!(
                rtcode_right.unwrap() < port_left.unwrap(),
                "rtcode label overlapped endpoint at viewport {viewport_w}"
            );
            assert!(
                config_right.unwrap() < reconnect_left.unwrap(),
                "config path overlapped reconnect button at viewport {viewport_w}"
            );
        }
    }
}
