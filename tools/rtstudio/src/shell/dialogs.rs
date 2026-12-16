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

pub(super) fn render_components_modal(ctx: &StudioCtx) -> AnyElement {
    let c = ctx.clone();
    dynamic(move || {
        if !c.show_components.get() { return view().into_element(); }
        let close = c.show_components;
        let busy = c.active_job.get();
        let check = c.clone();
        let mut toolbar = view().flex().flex_row().items_center().gap_2();
        for (kind, label) in [("file", "导入 ZIP"), ("folder", "导入目录")] {
            let picker = c.clone();
            let action = json!({
                "action":"pick_path", "kind":kind, "title":"选择源码库、平台 SDK 或 EtherCAT SSC",
                "extensions":["zip"],
                "then":{"action":"rpc","service":"rtcode","method":"components.import","params":{"path":"$picked"}}
            });
            toolbar = toolbar.child(action_btn(label, None, BtnTone::Outline, busy.is_some(), move || {
                picker.execute_action(&action, Value::Null, None);
            }));
        }
        toolbar = toolbar.child(action_btn("检查更新", Some("refresh"), BtnTone::Primary, busy.is_some(),
            move || check.call_rtcode("components.check", json!({}), None)));
        let hint = busy.unwrap_or_else(||"组件供本机当前用户的所有工程使用。导入平台 SDK 后即可打开该平台的工程。".to_owned());
        let header = view().flex().flex_row().items_center().justify_between()
            .child(text("组件管理").text_sm().font_weight(FontWeight::SEMIBOLD).text_color(pal::TEXT_PRIMARY))
            .child(action_btn("关闭", None, BtnTone::Outline, false, move || close.set(false)));
        let entries = crate::renderer::render_block(&c, &json!({"kind":"component_updates", "itemsPath":"$code/components"}));
        view().absolute().inset_0().flex().items_center().justify_center()
            .bg(AdaptiveColor::rgb(0x000000,0x000000).opacity(0.45))
            .child(view().flex().flex_col().w(px(680.)).h(px(500.)).p_4().gap_3()
                .rounded_xl().bg(pal::POPOVER_BG).border_1().border_color(pal::BORDER_STRONG)
                .child(header).child(toolbar)
                .child(text(hint).text_xs().text_color(pal::TEXT_SECONDARY))
                .child(scroll().flex_1().min_h(px(0.)).child(entries)))
            .into_element()
    }).into_element()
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
                    crate::widgets::editable_input(draft, nsh_core::element::element_ref())
                        .w_full()
                        .h(px(26.0))
                        .px_2()
                        .rounded(px(4.0))
                        .bg(pal::CARD_BG)
                        .border_1()
                        .border_color(pal::BORDER)
                        .text_xs()
                        .text_color(pal::TEXT_PRIMARY)
                        .placeholder("留空自动从 ~/.cargo/bin 或 PATH 发现")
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
                                text("服务设置")
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(pal::TEXT_PRIMARY),
                            )
                            .child(action_btn(
                                "关闭",
                                None,
                                BtnTone::Outline,
                                false,
                                move || {
                                    c_cls.show_tools_modal.set(false);
                                },
                            )),
                    )
                    .child(mk_row(
                        "rtcode",
                        disc.rtcode_bin,
                        disc.rtcode_port,
                        cfg.rtcode,
                    ))
                    .child(mk_row(
                        "rtlink",
                        disc.rtlink_bin,
                        disc.rtlink_port,
                        cfg.rtlink,
                    ))
                    .child(mk_row(
                        "rtscope",
                        disc.rtscope_bin,
                        disc.rtscope_port,
                        cfg.rtscope,
                    ))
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
                                            orch.reconnect()?;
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
                                            Ok::<_, String>((cs, ls, ss))
                                        })
                                        .await;
                                        match res {
                                            Ok(Ok((cs, ls, ss))) => {
                                                ctx_r.apply_rtcode_payload(cs);
                                                ctx_r.apply_rtlink_payload(ls, None);
                                                ctx_r.reset_scope();
                                                ctx_r.scope_frame.set(Rc::new(ss));
                                            }
                                            Ok(Err(error)) => ctx_r.push_toast(
                                                "danger",
                                                "配套工具检查失败",
                                                error,
                                            ),
                                            Err(_) => ctx_r.push_toast(
                                                "danger",
                                                "重连服务失败",
                                                "请检查工具路径",
                                            ),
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
