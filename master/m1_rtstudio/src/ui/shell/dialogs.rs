use super::*;

pub(super) fn render_unsaved_exit_modal(ctx: &StudioCtx) -> AnyElement {
    let c = ctx.clone();
    dynamic(move || {
        let Some(action) = c.pending_unsaved_action.get() else {
            return view().into_element();
        };
        let save_label = match &action {
            PendingUnsavedAction::Quit => "保存并退出",
            PendingUnsavedAction::NewProject => "保存并新建",
            PendingUnsavedAction::OpenDialog => "保存并打开",
            PendingUnsavedAction::OpenWorkspace(_) | PendingUnsavedAction::OpenPath(_) => {
                "保存并切换"
            }
        };
        let name = c.code_state.get()["projectName"]
            .as_str()
            .unwrap_or("当前工程")
            .to_owned();
        let c_sav = c.clone();
        let c_dsc = c.clone();
        let c_can = c.clone();
        let c_esc = c.clone();
        let action_dsc = action.clone();
        let action_sav = action;
        on_key_with(
            "escape",
            KeyOptions {
                when: nsh_core::keymap::When::Always,
                over_focused: nsh_core::keymap::OverFocused::Always,
                ..Default::default()
            },
            move |_| c_esc.pending_unsaved_action.set(None),
        );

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
                                    c_can.pending_unsaved_action.set(None);
                                },
                            ))
                            .child(action_btn(
                                "不保存",
                                None,
                                BtnTone::Danger,
                                false,
                                move || {
                                    c_dsc.pending_unsaved_action.set(None);
                                    c_dsc.run_unsaved_action(action_dsc.clone());
                                },
                            ))
                            .child(action_btn(
                                save_label,
                                None,
                                BtnTone::Primary,
                                false,
                                move || {
                                    c_sav.pending_unsaved_action.set(None);
                                    c_sav.save_project_then(Some(action_sav.clone()));
                                },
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
                        text("当前版本不支持软件更新")
                            .text_xs()
                            .text_color(pal::TEXT_SECONDARY),
                    )
                    .into_element()
            });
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
