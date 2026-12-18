//! The password is local to this view and never becomes a chat draft, RPC or history item.
use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use nsh_core::element::element_ref;
use ring::pbkdf2::{self, PBKDF2_HMAC_SHA256};
use rtstudio_ui::{
    theme::pal,
    widgets::{BtnTone, action_btn, editable_input},
};
use std::num::NonZeroU32;

pub(super) enum Request {
    Switch,
    Task(slash::Intent, String),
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

pub(super) fn prompt(chat: Chat, request: Rc<Request>) -> AnyElement {
    let value = signal(String::new());
    let field = element_ref();
    let checking = signal(false);
    let error = signal(false);
    let submit = move || {
        if checking.get_untracked()
            || chat.busy.get_untracked()
            || value.with_untracked(String::is_empty)
        {
            return;
        }
        let password = value.get_untracked();
        value.set(String::new());
        checking.set(true);
        error.set(false);
        let request = request.clone();
        spawn(async move {
            let result =
                blocking(move || verify(&password, option_env!("RTSTUDIO_DEVELOPER_VERIFIER")))
                    .await;
            if !chat
                .unlock
                .with_untracked(|r| r.as_ref().is_some_and(|p| Rc::ptr_eq(p, &request)))
            {
                return;
            }
            checking.set(false);
            if !matches!(result, Ok(true)) {
                error.set(true);
                field.focus();
                return;
            }
            if chat.busy.get_untracked() || chat.review.get_untracked().is_some() {
                chat.unlock.set(None);
                return;
            }
            chat.reset();
            chat.dev.set(true);
            if let Request::Task(intent, draft) = request.as_ref() {
                chat.intent.set(Some(*intent));
                chat.draft.set(draft.clone());
            }
        });
    };
    let enter = submit.clone();
    view()
        .flex()
        .flex_1()
        .items_center()
        .justify_center()
        .p_4()
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .max_w(px(350.))
                .gap_3()
                .p_5()
                .bg(pal::card_bg())
                .border_1()
                .border_color(pal::BORDER)
                .rounded_xl()
                .child(
                    text("进入开发者模式")
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .child(
                    text("请输入发布方提供的密码")
                        .text_sm()
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(
                    editable_input(value, field)
                        .masked(true)
                        .auto_focus(true)
                        .placeholder("开发者密码")
                        .w_full()
                        .h(px(36.))
                        .px_3()
                        .rounded_md()
                        .border_1()
                        .border_color(pal::control_border())
                        .text_color(pal::TEXT_PRIMARY)
                        .on_submit(move |_: &str| enter()),
                )
                .child(dynamic(move || {
                    if error.get() {
                        text("密码不正确，请重新输入")
                            .text_xs()
                            .text_color(pal::DANGER)
                            .into_element()
                    } else {
                        view().into_element()
                    }
                }))
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(view().flex_1())
                        .child(action_btn(
                            "取消",
                            None,
                            BtnTone::Outline,
                            false,
                            move || chat.unlock.set(None),
                        ))
                        .child(dynamic(move || {
                            let confirm = submit.clone();
                            action_btn(
                                if checking.get() {
                                    "验证中…"
                                } else {
                                    "进入"
                                },
                                None,
                                BtnTone::Primary,
                                checking.get() || chat.busy.get() || value.with(String::is_empty),
                                confirm,
                            )
                        })),
                ),
        )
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
