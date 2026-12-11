mod toast {
    #[derive(Clone)]
    pub(super) struct Toast {
        started: f64,
        updated: f64,
        remaining: f64,
        closing: Option<f64>,
        paused: bool,
    }

    impl Toast {
        pub(super) fn new(now: f64, duration: f64) -> Self {
            Self {
                started: now,
                updated: now,
                remaining: duration,
                closing: None,
                paused: false,
            }
        }

        pub(super) fn refresh(&mut self, now: f64, duration: f64) {
            if self.closing.is_some() {
                *self = Self::new(now, duration);
            } else {
                self.remaining = duration;
                self.updated = now;
            }
        }

        pub(super) fn dismiss(&mut self, now: f64) {
            self.closing.get_or_insert(now);
        }

        pub(super) fn pause(&mut self, paused: bool) {
            self.paused = paused;
        }

        pub(super) fn advance(&mut self, now: f64) -> Option<f32> {
            let elapsed = (now - self.updated).max(0.0);
            self.updated = now;
            if !self.paused && self.closing.is_none() {
                self.remaining -= elapsed;
                if self.remaining <= 0.0 {
                    self.dismiss(now + self.remaining);
                }
            }
            self.paused = false;
            let enter = |time: f64| ease((time - self.started) / 0.24);
            if let Some(closing) = self.closing {
                if now - closing >= 0.20 {
                    None
                } else {
                    Some(enter(closing) * (1.0 - ease((now - closing) / 0.20)))
                }
            } else {
                Some(enter(now))
            }
        }
    }

    fn ease(progress: f64) -> f32 {
        (1.0 - (1.0 - progress.clamp(0.0, 1.0)).powi(3)) as f32
    }
}


use crate::{
    gui::{self, Color32},
    theme::*,
    widgets as w,
};
use abd_core::EventLevel;
use std::collections::VecDeque;
#[derive(Clone)]
struct Notice {
    id: u64,
    level: EventLevel,
    message: String,
    count: u32,
    created: f64,
    read: bool,
    toast: toast::Toast,
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Filter {
    #[default]
    All,
    Unread,
    Errors,
}

#[derive(Default)]
pub struct Notifications {
    entries: VecDeque<Notice>,
    next_id: u64,
    filter: Filter,
    panel_height: Option<f32>,
}

impl Notifications {
    pub fn push(&mut self, level: EventLevel, message: impl Into<String>, now: f64) {
        let message = abd_core::diagnostics::ascii_punctuation(&message.into());
        let duplicate = self.entries.iter().position(|entry| {
            entry.level == level && entry.message == message && now - entry.created <= 5.0
        });
        let duration = match level {
            EventLevel::Error => 10.0,
            EventLevel::Warning => 7.0,
            _ => 4.0,
        };
        let (id, count, toast) = match duplicate {
            Some(index) => {
                let mut entry = self.entries.remove(index).unwrap();
                entry.toast.refresh(now, duration);
                (entry.id, entry.count.saturating_add(1), entry.toast)
            }
            None => {
                self.next_id += 1;
                (self.next_id, 1, toast::Toast::new(now, duration))
            }
        };
        self.entries.push_front(Notice {
            id,
            level,
            message,
            count,
            created: now,
            read: false,
            toast,
        });
        self.entries.truncate(100);
    }

    pub fn unread_count(&self) -> usize {
        self.entries.iter().filter(|entry| !entry.read).count()
    }

    pub fn toasts(ui: &mut gui::Ui, now: f64, centers: &mut [&mut Self]) {
        let mut visible = Vec::new();
        for (center, notifications) in centers.iter_mut().enumerate() {
            for notice in &mut notifications.entries {
                if notice.read {
                    notice.toast.dismiss(now);
                }
                if let Some(progress) = notice.toast.advance(now) {
                    visible.push((center, notice.id, notice.created, progress));
                }
            }
        }
        visible.sort_by(|a, b| b.2.total_cmp(&a.2).then_with(|| b.1.cmp(&a.1)));
        let (window_width, window_height) = ui.native.window_size();
        let width = 380.0_f32.min((window_width - 32.0).max(160.0));
        let capacity = ((window_height - 100.0) / 120.0).clamp(1.0, 3.0) as usize;
        for (slot, (center, id, _, progress)) in visible.into_iter().take(capacity).enumerate() {
            let notice = centers[center].entries.iter_mut().find(|n| n.id == id).unwrap();
            let color = level_color(ui.ctx(), notice.level);
            let theme = ui.native.theme();
            let ctx = ui.ctx().clone();
            ui.native.key(("notification-toast", center, id), |native| {
                let top = native.animate("top", 68.0 + slot as f32 * 120.0);
                let left = window_width - width - 16.0 + (1.0 - progress) * (width + 16.0);
                let (close, response) = native.overlay(crate::toolkit::Place::At(left, top))
                    .occlude()
                    .style(crate::toolkit::Style::column().w(width).h(112).p(12).gap(6)
                        .bg(theme.surface).border(1, gui::color(tint(color, 90))).rounded(10)
                        .overflow_hidden())
                    .children_with_response(|native| {
                        let mut ui = gui::Ui::new(native, ctx);
                        let mut close = false;
                        ui.horizontal(|ui| {
                            w::dot(ui, color);
                            ui.native.text(level_title(notice.level)).font_semibold()
                                .text_color(gui::color(color));
                            if notice.count > 1 {
                                ui.native.text(format!("×{}", notice.count)).text_size(12).muted();
                            }
                            ui.native.spacer();
                            close = ui.native.button("关闭提醒").icon(crate::toolkit::IconName::Close)
                                .icon_only().ghost().small().clicked();
                        });
                        let (summary, _) = abd_core::diagnostics::split(&notice.message);
                        ui.native.text(summary).w_fill().text_size(13);
                        close
                    });
                notice.toast.pause(response.hovered());
                if close {
                    notice.read = true;
                    notice.toast.dismiss(now);
                }
                if progress < 1.0 || close {
                    native.request_repaint();
                }
            });
        }
    }

    fn mark_all_read(&mut self) {
        for entry in &mut self.entries {
            entry.read = true;
        }
    }

    pub fn bell(&mut self, ui: &mut gui::Ui, now: f64) {
        let count = self.unread_count();
        let trigger = gui::Response::new(
            ui.native
                .button("通知中心")
                .icon(crate::toolkit::IconName::Bell)
                .icon_only()
                .ghost()
                .size(32)
                .indicator(count > 0)
                .tooltip(if count > 0 {
                    format!("通知 ({count} 条未读)")
                } else {
                    "通知".into()
                })
                .response(),
            ui.ctx(),
        );
        let max_height = (ui.native.window_size().1 - 245.).max(150.);
        if trigger.clicked() {
            for notice in &mut self.entries {
                notice.toast.dismiss(now);
            }
        }
        w::popover(ui, &trigger, 420., |ui| self.panel(ui, now, max_height));
    }
    fn panel(&mut self, ui: &mut gui::Ui, now: f64, max_height: f32) {
        let mut list_height = self.panel_height.unwrap_or(220.).clamp(130., max_height);
        ui.container(crate::toolkit::Style::column().w_fill().p(6).gap(10), false, |ui| {
            ui.horizontal(|ui| {
                ui.native.icon(crate::toolkit::IconName::Bell);
                ui.native.text("通知中心").font_semibold();
                let count = self.unread_count();
                if count > 0 {
                    w::pill(ui, &count.to_string(), accent(ui.ctx()));
                }
                ui.native.spacer();
                if ui
                    .native
                    .button("关闭通知")
                    .icon(crate::toolkit::IconName::Close)
                    .icon_only()
                    .small()
                    .ghost()
                    .tooltip("关闭")
                    .clicked()
                {
                    ui.close();
                }
            });
            w::segmented_fill(
                ui,
                &mut self.filter,
                &[
                    (Filter::All, "全部"),
                    (Filter::Unread, "未读"),
                    (Filter::Errors, "错误"),
                ],
            );
            ui.separator();
            let visible = |notice: &Notice| {
                self.filter == Filter::All
                    || self.filter == Filter::Unread && !notice.read
                    || self.filter == Filter::Errors && notice.level == EventLevel::Error
            };
            if !self.entries.iter().any(visible) {
                ui.container(
                    crate::toolkit::Style::column()
                        .w_fill()
                        .h(list_height)
                        .gap(10)
                        .items_center()
                        .justify_center(),
                    false,
                    |ui| {
                        ui.native.icon(crate::toolkit::IconName::Bell).size(28).muted();
                        ui.weak(match self.filter {
                            Filter::All => "暂无通知",
                            Filter::Unread => "没有未读通知",
                            Filter::Errors => "没有错误通知",
                        });
                    },
                );
            } else {
                let ctx = ui.ctx().clone();
                let list_id = ui.id().with("notifications");
                ui.native.key(list_id, |native| {
                    native
                        .scroll()
                        .w_fill()
                        .h(list_height)
                        .gap(8)
                        .children(|native| {
                            let ui = &mut gui::Ui {
                                native,
                                ctx,
                                id: list_id,
                            };
                            for notice in &mut self.entries {
                                if self.filter == Filter::Unread && notice.read
                                    || self.filter == Filter::Errors && notice.level != EventLevel::Error
                                {
                                    continue;
                                }
                                ui.push_id(notice.id, |ui| {
                                    let color = level_color(ui.ctx(), notice.level);
                                    let theme = ui.native.theme();
                                    ui.container(
                                        crate::toolkit::Style::column().w_fill().p(10).gap(8).rounded(6).bg(
                                            if notice.read {
                                                theme.surface
                                            } else {
                                                theme.muted
                                            },
                                        ),
                                        false,
                                        |ui| {
                                            ui.horizontal(|ui| {
                                                ui.colored_label(color, level_title(notice.level));
                                                if !notice.read {
                                                    w::dot(ui, accent(ui.ctx()));
                                                }
                                                ui.native.spacer();
                                                ui.weak(if notice.count > 1 {
                                                    format!(
                                                        "{}, {} 次",
                                                        age(now - notice.created),
                                                        notice.count
                                                    )
                                                } else {
                                                    age(now - notice.created)
                                                });
                                            });
                                            let (summary, detail) =
                                                abd_core::diagnostics::split(&notice.message);
                                            ui.native
                                                .text(summary)
                                                .w_fill()
                                                .font_semibold()
                                                .selectable();
                                            if let Some(detail) = detail {
                                                w::Disclosure::new("详情")
                                                    .id_salt(("notice-detail", notice.id))
                                                    .show(ui, |ui| {
                                                        ui.native.text(detail).w_fill().selectable();
                                                    });
                                            }
                                            ui.horizontal_actions(|ui| {
                                                if ui
                                                    .native
                                                    .button("复制")
                                                    .icon(crate::toolkit::IconName::Copy)
                                                    .icon_only()
                                                    .ghost()
                                                    .small()
                                                    .tooltip("复制通知")
                                                    .clicked()
                                                {
                                                    ui.native.copy_text(&notice.message);
                                                }
                                                if ui
                                                    .native
                                                    .button("标为已读")
                                                    .icon(crate::toolkit::IconName::CheckCheck)
                                                    .icon_only()
                                                    .ghost()
                                                    .small()
                                                    .tooltip("标为已读")
                                                    .disabled(notice.read)
                                                    .clicked()
                                                {
                                                    notice.read = true;
                                                }
                                            });
                                        },
                                    );
                                });
                            }
                        });
                });
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .native
                    .button("清空")
                    .icon(crate::toolkit::IconName::Trash)
                    .danger()
                    .small()
                    .disabled(self.entries.is_empty())
                    .clicked()
                {
                    self.entries.clear();
                }
                ui.native.spacer();
                if ui
                    .native
                    .button("全部已读")
                    .icon(crate::toolkit::IconName::CheckCheck)
                    .ghost()
                    .small()
                    .disabled(self.unread_count() == 0)
                    .clicked()
                {
                    self.mark_all_read();
                }
            });
            if ui.native.vertical_resize_handle(&mut list_height, 130., max_height) {
                self.panel_height = Some(list_height);
            }
        });
    }
}
fn level_color(ctx: &gui::Context, level: EventLevel) -> Color32 {
    match level {
        EventLevel::Info => accent(ctx),
        EventLevel::Success => success(ctx),
        EventLevel::Warning => warn(ctx),
        EventLevel::Error => error(ctx),
    }
}

fn level_title(level: EventLevel) -> &'static str {
    match level {
        EventLevel::Info => abd_core::tr!("notifications.info"),
        EventLevel::Success => abd_core::tr!("notifications.success"),
        EventLevel::Warning => abd_core::tr!("notifications.warning"),
        EventLevel::Error => abd_core::tr!("notifications.error"),
    }
}

fn age(seconds: f64) -> String {
    let seconds = seconds.max(0.0) as u64;
    if seconds < 10 {
        abd_core::tr!("notifications.just_now").to_owned()
    } else if seconds < 60 {
        abd_core::tr!("notifications.seconds_ago", seconds = seconds)
    } else {
        abd_core::tr!("notifications.minutes_ago", minutes = seconds / 60)
    }
}


