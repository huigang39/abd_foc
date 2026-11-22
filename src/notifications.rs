use crate::{theme::*, widgets as w};
use eframe::egui::{self, Color32, RichText, vec2};
use rtcore::EventLevel;
use std::collections::VecDeque;

#[derive(Clone)]
struct Notice {
    id: u64,
    level: EventLevel,
    message: String,
    count: u32,
    created: f64,
    read: bool,
    toast: bool,
    remaining: Option<f64>,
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
    pub open: bool,
    filter: Filter,
    detail: Option<Notice>,
    last_frame: Option<f64>,
}

impl Notifications {
    pub fn push(&mut self, level: EventLevel, message: impl Into<String>, now: f64, toast: bool) {
        let message = message.into();
        let duplicate = self.entries.iter().position(|entry| {
            entry.level == level && entry.message == message && now - entry.created <= 5.0
        });
        let (id, count) = if let Some(index) = duplicate {
            let entry = self.entries.remove(index).unwrap();
            (entry.id, entry.count.saturating_add(1))
        } else {
            self.next_id += 1;
            (self.next_id, 1)
        };
        self.entries.push_front(Notice {
            id,
            level,
            message,
            count,
            created: now,
            read: !toast,
            toast,
            remaining: match level {
                EventLevel::Error => None,
                EventLevel::Warning => Some(8.0),
                EventLevel::Info | EventLevel::Success => Some(4.0),
            },
        });
        self.entries.truncate(100);
    }

    pub fn unread_count(&self) -> usize {
        self.entries.iter().filter(|entry| !entry.read).count()
    }

    pub fn has_unread_error(&self) -> bool {
        self.entries
            .iter()
            .any(|entry| !entry.read && entry.level == EventLevel::Error)
    }

    pub fn toggle(&mut self) {
        self.open = !self.open;
        if self.open {
            for entry in &mut self.entries {
                entry.toast = false;
            }
        }
    }

    fn mark_all_read(&mut self) {
        for entry in &mut self.entries {
            entry.read = true;
            entry.toast = false;
        }
    }

    fn open_detail(&mut self, id: u64) {
        if let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) {
            entry.read = true;
            entry.toast = false;
            self.detail = Some(entry.clone());
        }
        self.open = false;
    }

    fn tick_toast(&mut self, id: u64, elapsed: f64, paused: bool) {
        if paused {
            return;
        }
        if let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id)
            && let Some(remaining) = &mut entry.remaining
        {
            *remaining = (*remaining - elapsed).max(0.0);
            if *remaining == 0.0 {
                entry.toast = false;
            }
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, anchor: egui::Rect, blocked: bool, now: f64) {
        let elapsed = self
            .last_frame
            .replace(now)
            .map_or(0.0, |last| (now - last).max(0.0));
        if blocked {
            self.open = false;
            return;
        }
        if self.open {
            self.history(ctx, anchor, now);
        }
        if let Some(notice) = self.detail.clone() {
            let close = w::dialog(
                ctx,
                "notification-detail",
                rtcore::tr!("notifications.detail_title"),
                520.0,
                |ui| {
                    notice_heading(ui, &notice, now);
                    ui.add_space(8.0);
                    message_label(ui, notice.message.clone());
                    ui.add_space(12.0);
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button(rtcore::tr!("common.copy")).clicked() {
                            ctx.copy_text(notice.message.clone());
                        }
                    });
                },
            );
            if close {
                self.detail = None;
            }
        } else if !self.open {
            self.toasts(ctx, elapsed);
        }
    }

    fn history(&mut self, ctx: &egui::Context, anchor: egui::Rect, now: f64) {
        let mut open = self.open;
        let mut close = false;
        let mut detail = None;
        egui::Popup::new(
            egui::Id::new("notification-history"),
            ctx.clone(),
            anchor,
            egui::LayerId::background(),
        )
        .open_bool(&mut open)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .align(egui::RectAlign::BOTTOM_END)
        .gap(12.0)
        .width(432.0)
        .frame(panel_frame(ctx, 16))
        .show(|ui| {
            ui.set_width(400.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(rtcore::tr!("notifications.title")).font(heading_font(18.0)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close = w::close_button(ui, rtcore::tr!("common.close")).clicked();
                });
            });
            ui.label(
                RichText::new(rtcore::tr!(
                    "notifications.unread_count",
                    count = self.unread_count()
                ))
                .color(muted(ui.ctx())),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                for (filter, label) in [
                    (Filter::All, rtcore::tr!("notifications.all")),
                    (Filter::Unread, rtcore::tr!("notifications.unread")),
                    (Filter::Errors, rtcore::tr!("notifications.errors")),
                ] {
                    ui.selectable_value(&mut self.filter, filter, label);
                }
            });
            ui.separator();
            let entries: Vec<_> = self
                .entries
                .iter()
                .filter(|entry| match self.filter {
                    Filter::All => true,
                    Filter::Unread => !entry.read,
                    Filter::Errors => entry.level == EventLevel::Error,
                })
                .cloned()
                .collect();
            egui::ScrollArea::vertical()
                .id_salt("notification-history-list")
                .max_height((ctx.content_rect().height() - 340.0).clamp(160.0, 420.0))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    if entries.is_empty() {
                        ui.allocate_ui_with_layout(
                            vec2(ui.available_width(), 160.0),
                            egui::Layout::top_down(egui::Align::Center),
                            |ui| {
                                ui.add_space(44.0);
                                ui.label(
                                    RichText::new(if self.entries.is_empty() {
                                        rtcore::tr!("notifications.empty")
                                    } else {
                                        rtcore::tr!("notifications.no_matches")
                                    })
                                    .font(heading_font(18.0)),
                                );
                                if self.entries.is_empty() {
                                    ui.label(
                                        RichText::new(rtcore::tr!("notifications.empty_hint"))
                                            .color(muted(ui.ctx())),
                                    );
                                }
                            },
                        );
                    }
                    for entry in &entries {
                        ui.push_id(entry.id, |ui| {
                            egui::Frame::new()
                                .fill(if entry.read {
                                    surface(ui.ctx())
                                } else {
                                    inset(ui.ctx())
                                })
                                .stroke(egui::Stroke::new(
                                    1.0_f32,
                                    if entry.read {
                                        Color32::TRANSPARENT
                                    } else {
                                        border(ui.ctx())
                                    },
                                ))
                                .corner_radius(6)
                                .inner_margin(12)
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    notice_heading(ui, entry, now);
                                    message_label(ui, preview(&entry.message));
                                    ui.horizontal(|ui| {
                                        if ui.link(rtcore::tr!("notifications.details")).clicked() {
                                            detail = Some(entry.id);
                                        }
                                        if !entry.read
                                            && ui
                                                .link(rtcore::tr!("notifications.mark_read"))
                                                .clicked()
                                            && let Some(stored) = self
                                                .entries
                                                .iter_mut()
                                                .find(|stored| stored.id == entry.id)
                                        {
                                            stored.read = true;
                                        }
                                    });
                                });
                        });
                    }
                });
            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        self.unread_count() > 0,
                        egui::Button::new(rtcore::tr!("notifications.mark_all_read")),
                    )
                    .clicked()
                {
                    self.mark_all_read();
                }
                if ui
                    .add_enabled(
                        !self.entries.is_empty(),
                        egui::Button::new(rtcore::tr!("notifications.clear")),
                    )
                    .clicked()
                {
                    self.entries.clear();
                }
            });
        });
        self.open = open && !close;
        if let Some(id) = detail {
            self.open_detail(id);
        }
    }

    fn toasts(&mut self, ctx: &egui::Context, elapsed: f64) {
        let active: Vec<_> = self
            .entries
            .iter()
            .filter(|entry| entry.toast)
            .take(3)
            .cloned()
            .collect();
        if active.is_empty() {
            return;
        }
        let mut dismiss = Vec::new();
        let mut detail = None;
        let mut hovered = Vec::new();
        egui::Area::new(egui::Id::new("notification-toasts"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_BOTTOM, vec2(-page_padding(ctx), -24.0))
            .movable(false)
            .show(ctx, |ui| {
                ui.set_width(400.0);
                ui.spacing_mut().item_spacing.y = 10.0;
                for entry in &active {
                    ui.push_id(entry.id, |ui| {
                        let card = panel_frame(ui.ctx(), 14).show(ui, |ui| {
                            ui.set_width(370.0);
                            ui.horizontal(|ui| {
                                level_icon(ui, entry.level);
                                ui.label(
                                    RichText::new(level_title(entry.level))
                                        .font(heading_font(13.0)),
                                );
                                if entry.count > 1 {
                                    ui.label(format!("×{}", entry.count));
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if w::close_button(ui, rtcore::tr!("notifications.close"))
                                            .clicked()
                                        {
                                            dismiss.push(entry.id);
                                        }
                                    },
                                );
                            });
                            message_label(ui, preview(&entry.message));
                            if ui.link(rtcore::tr!("notifications.details")).clicked() {
                                detail = Some(entry.id);
                            }
                        });
                        if ctx
                            .pointer_hover_pos()
                            .is_some_and(|point| card.response.rect.contains(point))
                        {
                            hovered.push(entry.id);
                        }
                    });
                }
            });
        for entry in &active {
            self.tick_toast(
                entry.id,
                elapsed,
                hovered.contains(&entry.id) || !ctx.input(|input| input.focused),
            );
        }
        for id in dismiss {
            if let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) {
                entry.toast = false;
            }
        }
        if let Some(id) = detail {
            self.open_detail(id);
        }
    }
}

fn preview(message: &str) -> String {
    let mut text: String = message.chars().take(100).collect();
    if message.chars().count() > 100 {
        text.push('…');
    }
    text
}

fn message_label(ui: &mut egui::Ui, message: String) {
    let mut job = egui::text::LayoutJob::simple(
        message,
        egui::FontId::proportional(13.0),
        muted(ui.ctx()),
        ui.available_width(),
    );
    job.wrap.break_anywhere = true;
    ui.add(egui::Label::new(job).selectable(true));
}

fn level_title(level: EventLevel) -> &'static str {
    match level {
        EventLevel::Info => rtcore::tr!("notifications.info"),
        EventLevel::Success => rtcore::tr!("notifications.success"),
        EventLevel::Warning => rtcore::tr!("notifications.warning"),
        EventLevel::Error => rtcore::tr!("notifications.error"),
    }
}

fn level_icon(ui: &mut egui::Ui, level: EventLevel) {
    let color = match level {
        EventLevel::Info => accent(ui.ctx()),
        EventLevel::Success => accent(ui.ctx()),
        EventLevel::Warning => warn(ui.ctx()),
        EventLevel::Error => error(ui.ctx()),
    };
    let (rect, _) = ui.allocate_exact_size(vec2(24.0, 24.0), egui::Sense::hover());
    ui.painter().circle_filled(
        rect.center(),
        12.0,
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 26),
    );
    if level == EventLevel::Success {
        let c = rect.center();
        ui.painter().add(egui::Shape::line(
            vec![
                c + vec2(-5.0, 0.0),
                c + vec2(-1.0, 4.0),
                c + vec2(6.0, -4.0),
            ],
            egui::Stroke::new(1.8_f32, color),
        ));
    } else {
        let text = match level {
            EventLevel::Info => "i",
            EventLevel::Error => "×",
            _ => "!",
        };
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            text,
            egui::FontId::proportional(18.0),
            color,
        );
    }
}

fn notice_heading(ui: &mut egui::Ui, notice: &Notice, now: f64) {
    ui.horizontal(|ui| {
        level_icon(ui, notice.level);
        ui.label(RichText::new(level_title(notice.level)).font(heading_font(13.0)));
        if notice.count > 1 {
            ui.label(format!("×{}", notice.count));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let seconds = (now - notice.created).max(0.0) as u64;
            let age = if seconds < 10 {
                rtcore::tr!("notifications.just_now").to_owned()
            } else if seconds < 60 {
                rtcore::tr!("notifications.seconds_ago", seconds = seconds)
            } else {
                rtcore::tr!("notifications.minutes_ago", minutes = seconds / 60)
            };
            ui.label(RichText::new(age).color(muted(ui.ctx())));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_messages_group_without_losing_unread_state() {
        let mut center = Notifications::default();
        center.push(EventLevel::Error, "failure", 0.0, true);
        center.mark_all_read();
        center.push(EventLevel::Error, "failure", 2.0, true);
        assert_eq!(center.entries.len(), 1);
        assert_eq!(center.entries[0].count, 2);
        assert_eq!(center.unread_count(), 1);
        assert!(center.has_unread_error());
    }

    #[test]
    fn hover_pauses_expiry_and_errors_require_dismissal() {
        let mut center = Notifications::default();
        center.push(EventLevel::Success, "saved", 0.0, true);
        let id = center.entries[0].id;
        center.tick_toast(id, 10.0, true);
        assert!(center.entries[0].toast);
        center.tick_toast(id, 4.0, false);
        assert!(!center.entries[0].toast);
        center.push(EventLevel::Error, "failure", 1.0, true);
        center.tick_toast(center.entries[0].id, 60.0, false);
        assert!(center.entries[0].toast);
        center.open_detail(center.entries[0].id);
        assert!(!center.entries[0].toast);
        assert!(center.entries[0].read);
    }

    #[test]
    fn history_is_bounded_and_reading_clears_badges() {
        let mut center = Notifications::default();
        for index in 0..120 {
            center.push(EventLevel::Info, index.to_string(), index as f64, true);
        }
        assert_eq!(center.entries.len(), 100);
        assert_eq!(center.entries[0].message, "119");
        center.mark_all_read();
        assert_eq!(center.unread_count(), 0);
        assert!(center.entries.iter().all(|entry| !entry.toast));
    }
}
