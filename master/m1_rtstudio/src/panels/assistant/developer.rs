use super::*;
use crate::ui::{
    theme::pal,
    widgets::{BtnTone, action_btn, editable_input},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use nsh_core::element::element_ref;
use ring::pbkdf2::{self, PBKDF2_HMAC_SHA256};
use std::num::NonZeroU32;

pub(super) struct PendingTask {
    pub intent: slash::Intent,
    pub draft: String,
}

const ITERATIONS: NonZeroU32 = NonZeroU32::new(600_000).unwrap();
fn verify(password: &str, verifier: Option<&str>) -> bool {
    let Some(bytes) = verifier
        .and_then(|v| STANDARD.decode(v).ok())
        .filter(|v| v.len() == 48)
    else {
        return false;
    };
    let (salt, expected) = bytes.split_at(16);
    !password.is_empty()
        && password.len() <= 1024
        && pbkdf2::verify(
            PBKDF2_HMAC_SHA256,
            ITERATIONS,
            salt,
            password.as_bytes(),
            expected,
        )
        .is_ok()
}

pub(crate) fn before_exit(ctx: &StudioCtx) -> bool {
    let Some(chat) = ctx.app_owner.run(use_context::<Chat>) else {
        return true;
    };
    if chat.busy.get_untracked() {
        ctx.push_toast(
            "warning",
            "请等待 AI 助手当前操作完成",
            "完成后可退出开发者模式",
        );
        return false;
    }
    if chat.review.get_untracked().is_some() {
        ctx.active_workspace.set("assistant".into());
        chat.tab.set(Tab::Changes);
        ctx.push_toast(
            "warning",
            "有待审阅的源码变更",
            "请先处理变更再退出开发者模式",
        );
        return false;
    }
    chat.reset();
    chat.draft.set(String::new());
    true
}

fn close_prompt(ctx: &StudioCtx) {
    ctx.show_developer_prompt.set(false);
    if let Some(chat) = ctx.app_owner.run(use_context::<Chat>) {
        chat.pending_task.set(None);
    }
}

pub(crate) fn modal(ctx: &StudioCtx) -> AnyElement {
    let c = ctx.clone();
    dynamic(move || {
        if !c.show_developer_prompt.get() {
            return view().into_element();
        }
        let value = signal(String::new());
        let field = element_ref();
        let checking = signal(false);
        let error = signal(None::<&'static str>);
        let c_esc = c.clone();
        on_key_with(
            "escape",
            KeyOptions {
                when: nsh_core::keymap::When::Always,
                over_focused: nsh_core::keymap::OverFocused::Always,
                ..Default::default()
            },
            move |_| close_prompt(&c_esc),
        );
        let c_sub = c.clone();
        let submit = move || {
            let chat = c_sub.app_owner.run(use_context::<Chat>);
            let chat_busy = chat.is_some_and(|ch| ch.busy.get_untracked());
            if checking.get_untracked() || chat_busy || value.with_untracked(String::is_empty) {
                return;
            }
            let password = value.get_untracked();
            value.set(String::new());
            checking.set(true);
            error.set(None);
            let ctx_done = c_sub.clone();
            spawn(async move {
                let verifier = option_env!("RTSTUDIO_DEVELOPER_VERIFIER");
                let result = blocking(move || verify(&password, verifier)).await;
                if !ctx_done.show_developer_prompt.get_untracked() {
                    return;
                }
                checking.set(false);
                if !matches!(result, Ok(true)) {
                    error.set(Some(if verifier.is_none() {
                        "当前构建未内置开发者校验文件 (developer.verifier)"
                    } else {
                        "密码不正确, 请重新输入"
                    }));
                    field.focus();
                    return;
                }
                if let Some(chat) = ctx_done.app_owner.run(use_context::<Chat>) {
                    if chat.busy.get_untracked() || chat.review.get_untracked().is_some() {
                        close_prompt(&ctx_done);
                        return;
                    }
                    let pending = chat.pending_task.get_untracked();
                    chat.reset();
                    ctx_done.set_developer_mode(true);
                    if let Some(task) = pending {
                        chat.intent.set(Some(task.intent));
                        chat.draft.set(task.draft.clone());
                        chat.tab.set(Tab::Chat);
                    }
                } else {
                    ctx_done.set_developer_mode(true);
                }
            });
        };
        let enter = submit.clone();
        let c_cancel = c.clone();
        let c_dis = c.clone();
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
                    .w(px(360.0))
                    .max_w(relative(0.92))
                    .overflow_hidden()
                    .gap_3()
                    .p_4()
                    .bg(pal::POPOVER_BG)
                    .border_1()
                    .border_color(pal::BORDER_STRONG)
                    .rounded_xl()
                    .child(
                        text("进入开发者模式")
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::TEXT_PRIMARY),
                    )
                    .child(
                        editable_input(value, field)
                            .masked(true)
                            .auto_focus(true)
                            .placeholder("开发者密码")
                            .w_full()
                            .h(px(34.))
                            .px_3()
                            .rounded_md()
                            .bg(pal::card_bg())
                            .border_1()
                            .border_color(pal::control_border())
                            .text_xs()
                            .text_color(pal::TEXT_PRIMARY)
                            .on_submit(move |_: &str| enter()),
                    )
                    .child(
                        view()
                            .min_h(px(18.0))
                            .flex()
                            .items_center()
                            .child(dynamic(move || {
                                if let Some(msg) = error.get() {
                                    text(msg).text_xs().text_color(pal::DANGER).into_element()
                                } else {
                                    view().into_element()
                                }
                            })),
                    )
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_end()
                            .gap_2()
                            .child(action_btn(
                                "取消",
                                None,
                                BtnTone::Outline,
                                false,
                                move || close_prompt(&c_cancel),
                            ))
                            .child({
                                let enter_w = crate::ui::widgets::estimate_action_btn_width(
                                    &["进入", "验证中..."],
                                    false,
                                    false,
                                );
                                dynamic(move || {
                                    let confirm = submit.clone();
                                    let chat_busy = c_dis
                                        .app_owner
                                        .run(use_context::<Chat>)
                                        .is_some_and(|ch| ch.busy.get());
                                    crate::ui::widgets::action_btn_fixed(
                                        enter_w,
                                        if checking.get() {
                                            "验证中..."
                                        } else {
                                            "进入"
                                        },
                                        None,
                                        BtnTone::Primary,
                                        checking.get() || chat_busy || value.with(String::is_empty),
                                        confirm,
                                    )
                                })
                            }),
                    ),
            )
            .into_element()
    })
    .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn verifier_is_required_and_matches_only_the_exact_input() {
        assert!(!verify("test", None));
        assert!(!verify("test", Some("invalid")));
        let mut data = [0u8; 48];
        let (salt, digest) = data.split_at_mut(16);
        pbkdf2::derive(PBKDF2_HMAC_SHA256, ITERATIONS, salt, b"test", digest);
        let encoded = STANDARD.encode(data);
        assert!(verify("test", Some(&encoded)));
        assert!(!verify("test ", Some(&encoded)));
        assert!(!verify("", Some(&encoded)));
    }
}
