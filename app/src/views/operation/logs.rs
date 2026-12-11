use crate::gui::{self, RichText};
use crate::{app::Workbench, theme::*};
use abd_core::*;
use std::collections::BTreeSet;

#[derive(Clone, Default)]
struct LogSelection {
    keys: BTreeSet<u64>,
    anchor: Option<u64>,
    dragging: bool,
    moved: bool,
}

impl LogSelection {
    fn select(&mut self, key: u64, order: &[u64], control: bool, shift: bool) {
        if shift
            && let Some((start, end)) = self
                .anchor
                .and_then(|anchor| order.iter().position(|item| *item == anchor))
                .zip(order.iter().position(|item| *item == key))
            {
                if !control {
                    self.keys.clear();
                }
                self.keys
                    .extend(order[start.min(end)..=start.max(end)].iter().copied());
                return;
            }
        if control {
            if !self.keys.remove(&key) {
                self.keys.insert(key);
            }
        } else {
            self.keys.clear();
            self.keys.insert(key);
        }
        self.anchor = Some(key);
    }
}

fn level_name(level: EventLevel) -> &'static str {
    match level {
        EventLevel::Error => "错误",
        EventLevel::Warning => "警告",
        EventLevel::Success => "完成",
        EventLevel::Info => "信息",
    }
}

fn copy_logs(logs: &[(&str, &RuntimeEvent)], keys: Option<&BTreeSet<u64>>) -> String {
    logs.iter()
        .filter(|(source, entry)| {
            keys.is_none_or(|keys| {
                keys.contains(&crate::toolkit::hash((source, entry.sequence, entry.timestamp)))
            })
        })
        .map(|(source, entry)| {
            let timestamp: chrono::DateTime<chrono::Local> = entry.timestamp.into();
            format!(
                "{}  {}  {}  {}",
                timestamp.format("%Y-%m-%d %H:%M:%S%.3f"),
                source,
                level_name(entry.level),
                abd_core::diagnostics::ascii_punctuation(&entry.message)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

impl Workbench {
    pub(super) fn log_panel(&mut self, ui: &mut gui::Ui) {
        let mut logs: Vec<_> = self
            .runtime
            .snapshot
            .logs
            .iter()
            .map(|e| ("设备", e))
            .collect();
        logs.extend(
            self.runtime
                .archived_logs
                .iter()
                .map(|(source, event)| (source.as_str(), event)),
        );
        logs.extend(self.runtime.ethercat.logs.iter().map(|e| ("链路", e)));
        logs.extend(self.runtime.gui_bridge.logs.iter().map(|e| ("rtlink", e)));
        let state_id = gui::Id::new("log-selection");
        if logs.is_empty() {
            ui.ctx()
                .data_mut(|data| data.remove::<LogSelection>(state_id));
            super::empty_state(ui, "无日志");
            return;
        }
        logs.sort_by_key(|(_, entry)| entry.timestamp);
        let order: Vec<_> = logs
            .iter()
            .map(|(source, entry)| crate::toolkit::hash((source, entry.sequence, entry.timestamp)))
            .collect();
        let mut selection = ui
            .ctx()
            .data(|data| data.get_temp::<LogSelection>(state_id))
            .unwrap_or_default();
        let present: BTreeSet<_> = order.iter().copied().collect();
        selection.keys.retain(|key| present.contains(key));
        let input = ui.native.input().clone();
        if !input.down && !input.released {
            selection.dragging = false;
        }
        let mut focused = false;
        gui::ScrollArea::vertical()
            .id_salt("operation-event-log")
            .spacing(2.0)
            .stick_to_bottom(selection.keys.is_empty())
            .show(ui, |ui| {
                let mut day = None;
                for ((source, entry), key) in logs.iter().zip(order.iter().copied()) {
                    let timestamp: chrono::DateTime<chrono::Local> = entry.timestamp.into();
                    if day != Some(timestamp.date_naive()) {
                        day = Some(timestamp.date_naive());
                        let theme = ui.native.theme();
                        ui.container(crate::toolkit::Style::row().w_fill().px(8).py(5).gap(12).items_center(), false, |ui| {
                            ui.native.text(timestamp.format("%Y-%m-%d").to_string()).mono().text_size(12).muted();
                            ui.native.container(crate::toolkit::Style::column().w_fill().h(1).bg(theme.border.alpha(0.6)));
                        });
                    }
                    ui.virtualized(
                        crate::toolkit::Style::column().w_fill(),
                        (key, selection.keys.contains(&key)),
                        |ui| {
                            let color = match entry.level {
                                EventLevel::Error => error(ui.ctx()),
                                EventLevel::Warning => warn(ui.ctx()),
                                EventLevel::Success => success(ui.ctx()),
                                EventLevel::Info => ink(ui.ctx()),
                            };
                            let theme = ui.native.theme();
                            let compact = ui.available_width() < 640.0;
                            let mut style = if compact { crate::toolkit::Style::column().gap(6) } else { crate::toolkit::Style::row().gap(12) }
                                .w_fill().px(8).py(6).rounded(6);
                            if selection.keys.contains(&key) {
                                style = style.bg(theme.accent.alpha(0.12));
                            } else if matches!(entry.level, EventLevel::Error | EventLevel::Warning) {
                                style = style.bg(gui::color(color).alpha(0.045));
                            }
                            let ctx = ui.ctx().clone();
                            let id = ui.id().with(key);
                            let (_, response) = ui.native.key(key, |native| {
                                native
                                    .container(style)
                                    .interactive()
                                    .children_with_response(|native| {
                                        let mut ui = gui::Ui { native, ctx, id };
                                        ui.container(crate::toolkit::Style::row().w(216).h(24).gap(12).items_center(), false, |ui| {
                                            ui.native.text(timestamp.format("%H:%M:%S%.3f").to_string())
                                                .mono().text_size(12).muted().w(100);
                                            ui.native.text(*source).text_size(12).muted().w(48).truncate();
                                            ui.container(crate::toolkit::Style::row().w(44).h(22).justify_center().items_center()
                                                .bg(gui::color(color).alpha(0.1)).rounded(5), false, |ui| {
                                                    ui.native.text(level_name(entry.level)).text_size(11)
                                                        .text_color(gui::color(color)).font_semibold();
                                                });
                                        });
                                        let normalized =
                                            abd_core::diagnostics::ascii_punctuation(&entry.message);
                                        let (summary, detail) =
                                            abd_core::diagnostics::split(&normalized);
                                        ui.vertical(|ui| {
                                            ui.add(
                                                gui::Label::new(
                                                    RichText::new(summary)
                                                        .size(BODY_SIZE)
                                                        .color(if matches!(entry.level, EventLevel::Error | EventLevel::Warning) { color } else { ink(ui.ctx()) }),
                                                )
                                                .wrap(),
                                            );
                                            if let Some(detail) = detail {
                                                crate::widgets::Disclosure::new("详情")
                                                    .id_salt(key)
                                                    .show(ui, |ui| {
                                                        ui.add(gui::Label::new(detail).wrap());
                                                    });
                                            }
                                        });
                                    })
                            });
                            focused |= response.focused();
                            if response.pressed() && input.pressed {
                                selection.select(key, &order, input.control, input.shift);
                                selection.dragging = true;
                                selection.moved = false;
                            }
                            if selection.dragging
                                && input.down
                                && input.pointer.is_some_and(|(x, y)| {
                                    let rect = response.rect();
                                    x >= rect.x
                                        && x <= rect.x + rect.w
                                        && y >= rect.y
                                        && y <= rect.y + rect.h
                                })
                                && selection.anchor != Some(key)
                            {
                                selection.select(key, &order, input.control, true);
                                selection.moved = true;
                            }
                            if response.clicked() && !selection.dragging && !selection.moved {
                                selection.select(key, &order, input.control, input.shift);
                            }
                            if response.hovered()
                                && input.secondary
                                && !selection.keys.contains(&key)
                            {
                                selection.select(key, &order, false, false);
                            }
                            ui.native.context_menu(&response).children(|native| {
                                let selected = copy_logs(&logs, Some(&selection.keys));
                                if native
                                    .menu_item("复制")
                                    .disabled(selected.is_empty())
                                    .response()
                                    .clicked()
                                {
                                    native.copy_text(&selected);
                                }
                                if native.menu_item("全部复制").response().clicked() {
                                    native.copy_text(copy_logs(&logs, None));
                                }
                            });
                        },
                    );
                }
            });
        if focused {
            if input.keys.contains(&crate::toolkit::Key::Escape) {
                selection = LogSelection::default();
            }
            if input.control && input.keys.contains(&crate::toolkit::Key::Character('a')) {
                selection.keys = present;
            }
            if input.control && input.keys.contains(&crate::toolkit::Key::Character('c')) {
                ui.ctx().copy_text(copy_logs(&logs, Some(&selection.keys)));
            }
        }
        if input.released {
            selection.dragging = false;
            selection.moved = false;
        }
        ui.ctx()
            .data_mut(|data| data.insert_temp(state_id, selection));
    }
}


