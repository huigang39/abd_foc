use crate::ui::{
    state::StudioCtx,
    theme::pal,
    widgets::{BtnTone, action_btn, dropdown_select, readonly_dropdown},
};
use nsh_core::{
    element::{blocking, pick_paths, timer},
    file_dialog::{FileFilter, OpenDialog},
    prelude::*,
};
use rt_shared::updates::{Phase, Progress, Store};
use serde_json::json;
use std::time::Duration;

#[derive(Clone, PartialEq)]
enum Action {
    Check,
    Pause(bool),
    Select(String),
    Cancel,
    Import,
}

fn progress_label(action: Option<&Action>, progress: Option<Progress>) -> (String, Option<f32>) {
    let title = match action {
        Some(Action::Pause(true)) => "正在暂停自动更新",
        Some(Action::Pause(false)) => "正在开启自动更新",
        Some(Action::Cancel) => "正在取消切换",
        Some(Action::Select(_)) => "正在切换版本",
        Some(Action::Import) => "正在离线更新",
        _ if progress.as_ref().is_some_and(|p| p.version.is_some()) => "正在准备更新",
        _ => "正在检查新版",
    };
    let mut label = title.to_owned();
    if let Some(v) = progress.as_ref().and_then(|p| p.version.as_ref()) {
        label.push_str(&format!(" · v{v}"));
    } else if let Some(Action::Select(v)) = action {
        label.push_str(&format!(" · v{v}"));
    }
    let Some(progress) = progress else {
        return (label, None);
    };
    let mut fraction = None;
    let stage = match progress.phase {
        Phase::Manifest if matches!(action, Some(Action::Import)) => "校验版本清单".into(),
        Phase::Manifest => "获取版本清单".into(),
        Phase::VerifyLocal => "校验本机文件".into(),
        Phase::VerifyArchive => "校验更新包".into(),
        Phase::Schedule => "保存切换设置".into(),
        Phase::Download { received, total } => {
            let mib = 1024. * 1024.;
            fraction = Some(received as f32 / total.max(1) as f32);
            format!(
                "下载中 {:.1} / {:.1} MiB ({}%)",
                received as f64 / mib,
                total as f64 / mib,
                received * 100 / total.max(1)
            )
        }
        Phase::Extract { done, total } => {
            fraction = Some(done as f32 / total.max(1) as f32);
            format!("解压并校验 {done} / {total}")
        }
    };
    label.push_str(&format!(" · {stage}"));
    if progress.elapsed_secs > 0 {
        label.push_str(&format!(" · 已用 {} 秒", progress.elapsed_secs));
    }
    (label, fraction)
}

#[derive(Clone, Copy)]
pub(super) struct Actions {
    busy: Signal<Option<Action>>,
    failure: Signal<Option<String>>,
    selected: Signal<Option<String>>,
}
impl Actions {
    pub(super) fn new() -> Self {
        Self {
            busy: signal(None),
            failure: signal(None),
            selected: signal(None),
        }
    }
}

pub fn modal_section() -> crate::ui::extension::ModalSectionFn {
    let actions = Actions::new();
    Box::new(move |ctx| {
        Some(match Store::installed() {
            Some(site) => render(ctx, site, actions),
            None => render_uninstalled(),
        })
    })
}

fn render_uninstalled() -> AnyElement {
    view()
        .flex()
        .flex_col()
        .gap_2()
        .px_3()
        .py_2p5()
        .rounded_md()
        .bg(pal::card_subtle())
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
                        .child(
                            text("ABD-FOC")
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_sm()
                                .text_color(pal::TEXT_PRIMARY),
                        )
                        .child(
                            text(format!("v{}", crate::ui::APP_VERSION))
                                .text_xs()
                                .font_family(pal::FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::brand_ink()),
                        ),
                )
                .child(text("本地版本").text_xs().text_color(pal::TEXT_MUTED)),
        )
        .child(
            text("安装正式版后可使用在线更新与版本切换")
                .text_xs()
                .text_color(pal::TEXT_SECONDARY),
        )
        .into_element()
}

fn render(ctx: &StudioCtx, store: Store, actions: Actions) -> AnyElement {
    let Actions {
        busy,
        failure,
        selected,
    } = actions;
    let panel = nsh_core::element::Owner::current();
    let progress = signal(store.progress());
    let running = signal(progress.get_untracked().is_some());
    let status = signal(store.status());
    let online = signal(None);
    let index = store.clone();
    let load_versions = move || {
        let index = index.clone();
        online.set(None);
        spawn(async move {
            online.set(Some(
                blocking(move || index.online_versions())
                    .await
                    .unwrap_or_else(|_| Err("无法获取版本列表".into())),
            ));
        });
    };
    load_versions();
    let refresh = store.clone();
    let c = ctx.clone();
    let shown = ctx.show_updates;
    spawn(async move {
        while shown.get_untracked() {
            let active = running.get_untracked() || busy.get_untracked().is_some();
            timer(Duration::from_millis(if active { 200 } else { 500 })).await;
            if !shown.get_untracked() {
                break;
            }
            let snapshot = refresh.progress();
            let in_progress = snapshot.is_some();
            if snapshot != progress.get_untracked() && !progress.try_set(snapshot) {
                break;
            }
            if in_progress != running.get_untracked() && !running.try_set(in_progress) {
                break;
            }
            if !in_progress {
                let next = refresh.status();
                if status.get_untracked() != next && !status.try_set(next) {
                    break;
                }
            }
        }
    });
    dynamic(move || {
        let state = match status.get() {
            Ok(s) => s,
            Err(e) => return text(e).text_sm().text_color(pal::DANGER).into_element(),
        };
        let working = busy.get().is_some() || running.get();
        let remote = online.get();
        let local = store.local_versions();
        let mut versions = local.clone();
        if let Some(Ok(index)) = &remote {
            versions.extend(index.iter().cloned());
        }
        versions.insert(state.active.clone());
        versions.extend(state.pending.iter().cloned());
        let choices = versions
            .iter()
            .rev()
            .map(|v| {
                let note = if v == &state.active {
                    "当前"
                } else if state.pending.as_ref() == Some(v) {
                    "待切换"
                } else if !v.pre.is_empty() {
                    "预发布"
                } else if local.contains(v) {
                    "本机"
                } else {
                    "在线"
                };
                json!({"value":v,"label":format!("v{v}"),"note":note})
            })
            .collect::<Vec<_>>();
        let target = selected
            .get()
            .unwrap_or_else(|| state.pending.as_ref().unwrap_or(&state.active).to_string());
        let choice = json!(target);
        let picker = if working || state.trial {
            readonly_dropdown(&choice, &choices, "选择版本", 172.)
        } else {
            dropdown_select(&choice, &choices, "选择版本", 172., move |v| {
                failure.set(None);
                selected.set(v.as_str().map(str::to_owned));
            })
        };
        let button = |title: &str, op: Action, primary: bool| {
            let site = store.clone();
            let owner = c.clone();
            let reload = load_versions.clone();
            action_btn(
                title,
                None,
                if primary {
                    BtnTone::Primary
                } else {
                    BtnTone::Outline
                },
                working || state.trial,
                move || {
                    if busy.get_untracked().is_some() || running.get_untracked() {
                        return;
                    }
                    failure.set(None);
                    busy.set(Some(op.clone()));
                    let op = op.clone();
                    if matches!(op, Action::Check) {
                        panel.run(&reload);
                    }
                    let site = site.clone();
                    let update = site.clone();
                    let owner = owner.clone();
                    owner.clone().spawn_task(async move {
                        let path = if matches!(op, Action::Import) {
                            let dialog = OpenDialog::files()
                                .title("选择签名清单和同目录更新包")
                                .filter(FileFilter::new("app-update.json", ["json"]));
                            match pick_paths(dialog).await {
                                Ok(Some(paths)) if !paths.is_empty() => Some(paths[0].clone()),
                                _ => {
                                    busy.set(None);
                                    return;
                                }
                            }
                        } else {
                            None
                        };
                        let r = blocking(move || match op {
                            Action::Check => site.check(false),
                            Action::Pause(value) => site.pause(value),
                            Action::Select(tag) => site.stage_tag(&tag).map(|_| ()),
                            Action::Cancel => site.cancel(),
                            Action::Import => site.import(path.as_ref().unwrap()).map(|_| ()),
                        })
                        .await;
                        if let Err(e) = r.unwrap_or_else(|_| Err("版本服务未响应".into())) {
                            failure.set(Some(e.clone()));
                            owner.push_toast("warning", "版本操作未完成", e);
                        } else {
                            selected.set(None);
                        }
                        if panel.is_live() {
                            let next = update.progress();
                            running.set(next.is_some());
                            progress.set(next);
                            status.set(update.status());
                        }
                        busy.set(None);
                    });
                },
            )
        };
        let mut bar = view()
            .flex()
            .flex_row()
            .items_center()
            .flex_wrap()
            .gap_2()
            .child(
                text("ABD-FOC")
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_sm()
                    .text_color(pal::TEXT_PRIMARY),
            )
            .child(view().w(px(172.)).child(picker))
            .child(view().flex_1())
            .child(button(
                if state.paused {
                    "开启自动更新"
                } else {
                    "暂停自动更新"
                },
                Action::Pause(!state.paused),
                false,
            ));
        let switching = target != state.active.to_string()
            && state
                .pending
                .as_ref()
                .is_none_or(|v| v.to_string() != target);
        bar = bar.child(button("离线更新", Action::Import, false));
        if switching {
            bar = bar.child(button("切换版本", Action::Select(target.clone()), true));
        } else if state.pending.is_some() {
            bar = bar.child(button("取消切换", Action::Cancel, false));
        } else {
            bar = bar.child(button("检查新版", Action::Check, true));
        }
        let error = failure.get();
        let msg = if let Some(error) = &error {
            error.clone()
        } else if switching {
            format!("下次启动切换至 v{target}")
        } else if state.pending.is_some() {
            format!("当前 v{}, {}", state.active, state.notice)
        } else if remote.is_none() {
            "正在获取可用版本...".into()
        } else if matches!(remote, Some(Err(_))) {
            "仅显示本机版本".into()
        } else if !state.notice.is_empty() {
            state.notice
        } else if state.paused {
            "自动更新已暂停".into()
        } else {
            String::new()
        };
        let footer = view()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .h(px(20.0))
            .child(if working {
                dynamic(move || {
                    let (label, fraction) = progress_label(busy.get().as_ref(), progress.get());
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .w_full()
                        .gap_3()
                        .child(
                            text(label)
                                .app_class("tabular-nums")
                                .flex_shrink_0()
                                .text_xs()
                                .text_color(pal::TEXT_SECONDARY),
                        )
                        .when_some(fraction, |row, f| {
                            row.child(
                                view()
                                    .flex_1()
                                    .h(px(4.))
                                    .rounded(px(2.))
                                    .overflow_hidden()
                                    .bg(pal::TRACK_BG)
                                    .child(
                                        view()
                                            .h(px(4.))
                                            .w(relative(f.clamp(0., 1.)))
                                            .bg(pal::primary()),
                                    ),
                            )
                        })
                })
                .into_element()
            } else if !msg.is_empty() {
                text(msg)
                    .min_w(px(0.0))
                    .truncate()
                    .text_xs()
                    .text_color(if error.is_some() {
                        pal::DANGER
                    } else {
                        pal::TEXT_SECONDARY
                    })
                    .into_element()
            } else {
                view().into_element()
            });
        view()
            .flex()
            .flex_col()
            .gap_2()
            .px_3()
            .py_2()
            .rounded_md()
            .bg(pal::card_subtle())
            .child(bar)
            .child(footer)
            .into_element()
    })
    .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_matches_the_action_and_does_not_estimate_downloads() {
        let action = Action::Select("0.2.6".into());
        let label = |phase| {
            progress_label(
                Some(&action),
                Some(Progress {
                    version: Some("0.2.6".parse().unwrap()),
                    phase,
                    elapsed_secs: 3,
                }),
            )
        };
        assert_eq!(
            progress_label(Some(&action), None).0,
            "正在切换版本 · v0.2.6"
        );
        let (name, fraction) = label(Phase::Download {
            received: 3 << 20,
            total: 8 << 20,
        });
        assert_eq!(
            name,
            "正在切换版本 · v0.2.6 · 下载中 3.0 / 8.0 MiB (37%) · 已用 3 秒"
        );
        assert_eq!(fraction, Some(0.375));
        assert_eq!(label(Phase::VerifyArchive).1, None);
        assert_eq!(label(Phase::Extract { done: 2, total: 4 }).1, Some(0.5));
        assert!(label(Phase::VerifyLocal).0.contains("校验本机文件"));
        for op in [
            Action::Check,
            Action::Import,
            Action::Cancel,
            Action::Pause(true),
            Action::Pause(false),
        ] {
            assert!(
                !progress_label(Some(&op), None)
                    .0
                    .starts_with("正在切换版本")
            );
        }
    }
}
