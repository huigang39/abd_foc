use crate::{
    theme::*,
    widgets::{self as w, Tone},
};
use eframe::egui::{self, Color32, RectAlign, RichText, Sense};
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
}

impl Notifications {
    pub fn push(&mut self, level: EventLevel, message: impl Into<String>, now: f64) {
        let message = message.into();
        let duplicate = self.entries.iter().position(|entry| {
            entry.level == level && entry.message == message && now - entry.created <= 5.0
        });
        let (id, count) = match duplicate {
            Some(index) => {
                let entry = self.entries.remove(index).unwrap();
                (entry.id, entry.count.saturating_add(1))
            }
            None => {
                self.next_id += 1;
                (self.next_id, 1)
            }
        };
        self.entries.push_front(Notice {
            id,
            level,
            message,
            count,
            created: now,
            read: false,
        });
        self.entries.truncate(100);
    }

    pub fn unread_count(&self) -> usize {
        self.entries.iter().filter(|entry| !entry.read).count()
    }

    fn mark_all_read(&mut self) {
        for entry in &mut self.entries {
            entry.read = true;
        }
    }

    pub fn status_line(&mut self, ui: &mut egui::Ui, now: f64) {
        let latest = self.entries.front();
        let (text, color) = match latest {
            Some(latest) => (latest.message.clone(), level_color(ui.ctx(), latest.level)),
            None => (
                rtcore::tr!("notifications.empty").to_owned(),
                muted(ui.ctx()),
            ),
        };
        let text = rtcore::diagnostics::split(&text)
            .0
            .lines()
            .next()
            .unwrap_or("")
            .to_owned();
        let unread = self.unread_count();
        let label = if unread > 0 {
            format!("{text} · {unread} 条未读")
        } else {
            text
        };
        let response = ui.add(
            egui::Label::new(RichText::new(label).size(12.0).color(color))
                .truncate()
                .sense(Sense::click()),
        );
        let response = response.on_hover_text(rtcore::tr!("notifications.open_history"));
        egui::Popup::menu(&response)
            .align(RectAlign::TOP_END)
            .width(440.0)
            .frame(panel_frame(ui.ctx(), 12))
            .show(|ui| self.history(ui, now));
    }

    fn history(&mut self, ui: &mut egui::Ui, now: f64) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(rtcore::tr!("notifications.title"))
                    .font(heading_font(15.0))
                    .strong(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if w::small(ui, rtcore::tr!("notifications.clear"), Tone::Secondary).clicked() {
                    self.entries.clear();
                }
                if w::small(
                    ui,
                    rtcore::tr!("notifications.mark_all_read"),
                    Tone::Secondary,
                )
                .clicked()
                {
                    self.mark_all_read();
                }
            });
        });
        ui.add_space(6.0);
        w::segmented(
            ui,
            &mut self.filter,
            &[
                (Filter::All, rtcore::tr!("notifications.all")),
                (Filter::Unread, rtcore::tr!("notifications.unread")),
                (Filter::Errors, rtcore::tr!("notifications.errors")),
            ],
        );
        ui.add_space(8.0);
        let shown: Vec<Notice> = self
            .entries
            .iter()
            .filter(|entry| match self.filter {
                Filter::All => true,
                Filter::Unread => !entry.read,
                Filter::Errors => entry.level == EventLevel::Error,
            })
            .cloned()
            .collect();
        if shown.is_empty() {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                let title = if self.entries.is_empty() {
                    rtcore::tr!("notifications.empty")
                } else {
                    rtcore::tr!("notifications.no_matches")
                };
                ui.label(RichText::new(title).size(14.0));
            });
            ui.add_space(24.0);
            return;
        }
        egui::ScrollArea::vertical()
            .max_height(360.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for notice in &shown {
                    ui.push_id(notice.id, |ui| {
                        egui::Frame::new()
                            .fill(inset(ui.ctx()))
                            .corner_radius(RADIUS)
                            .inner_margin(egui::Margin::symmetric(10, 8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(level_title(notice.level))
                                            .size(12.0)
                                            .strong()
                                            .color(level_color(ui.ctx(), notice.level)),
                                    );
                                    if notice.count > 1 {
                                        ui.label(
                                            RichText::new(format!("×{}", notice.count))
                                                .size(12.0)
                                                .color(muted(ui.ctx())),
                                        );
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if w::small(
                                                ui,
                                                rtcore::tr!("common.copy"),
                                                Tone::Secondary,
                                            )
                                            .clicked()
                                            {
                                                ui.ctx().copy_text(notice.message.clone());
                                            }
                                            ui.label(
                                                RichText::new(age(now - notice.created))
                                                    .size(11.5)
                                                    .color(faint(ui.ctx())),
                                            );
                                        },
                                    );
                                });
                                let (summary, detail) = rtcore::diagnostics::split(&notice.message);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(summary)
                                            .size(13.0)
                                            .color(text_color(ui.ctx(), notice.read)),
                                    )
                                    .wrap()
                                    .selectable(true),
                                );
                                if let Some(detail) = detail {
                                    crate::widgets::Disclosure::new("技术详情").show(ui, |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(detail).monospace().size(11.5),
                                            )
                                            .wrap()
                                            .selectable(true),
                                        );
                                    });
                                }
                            });
                    });
                    ui.add_space(4.0);
                }
            });
    }
}

fn text_color(ctx: &egui::Context, read: bool) -> Color32 {
    if read { muted(ctx) } else { ink(ctx) }
}

fn level_color(ctx: &egui::Context, level: EventLevel) -> Color32 {
    match level {
        EventLevel::Info => accent(ctx),
        EventLevel::Success => success(ctx),
        EventLevel::Warning => warn(ctx),
        EventLevel::Error => error(ctx),
    }
}

fn level_title(level: EventLevel) -> &'static str {
    match level {
        EventLevel::Info => rtcore::tr!("notifications.info"),
        EventLevel::Success => rtcore::tr!("notifications.success"),
        EventLevel::Warning => rtcore::tr!("notifications.warning"),
        EventLevel::Error => rtcore::tr!("notifications.error"),
    }
}

fn age(seconds: f64) -> String {
    let seconds = seconds.max(0.0) as u64;
    if seconds < 10 {
        rtcore::tr!("notifications.just_now").to_owned()
    } else if seconds < 60 {
        rtcore::tr!("notifications.seconds_ago", seconds = seconds)
    } else {
        rtcore::tr!("notifications.minutes_ago", minutes = seconds / 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_messages_group_without_losing_unread_state() {
        let mut center = Notifications::default();
        center.push(EventLevel::Error, "failure", 0.0);
        center.mark_all_read();
        center.push(EventLevel::Error, "failure", 2.0);
        assert_eq!(center.entries.len(), 1);
        assert_eq!(center.entries[0].count, 2);
        assert_eq!(center.unread_count(), 1);
        assert_eq!(center.entries[0].level, EventLevel::Error);
    }

    #[test]
    fn history_is_bounded_and_marking_read_clears_badges() {
        let mut center = Notifications::default();
        for index in 0..120 {
            center.push(EventLevel::Info, index.to_string(), index as f64);
        }
        assert_eq!(center.entries.len(), 100);
        assert_eq!(center.entries[0].message, "119");
        center.mark_all_read();
        assert_eq!(center.unread_count(), 0);
    }

    #[test]
    fn successful_retry_replaces_status_without_erasing_error_history() {
        let mut center = Notifications::default();
        center.push(EventLevel::Error, "Flash failed", 0.0);
        center.push(EventLevel::Success, "Flash verified", 1.0);
        let ctx = egui::Context::default();
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| center.status_line(ui, 2.0));
        });
        let texts: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| {
                if let egui::Shape::Text(text) = &shape.shape {
                    Some(text.galley.text())
                } else {
                    None
                }
            })
            .collect();
        assert!(texts.iter().any(|text| text.contains("Flash verified")));
        assert!(!texts.iter().any(|text| text.contains("Flash failed")));
        assert_eq!(center.entries[1].level, EventLevel::Error);
        assert_eq!(center.unread_count(), 2);
        assert_eq!(center.entries[1].message, "Flash failed");
    }
}
