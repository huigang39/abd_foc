mod feedback;
mod logs;
mod reference;
mod scope;
mod tools;

use crate::{app::Workbench, navigation::OperationPanel, theme::*, widgets as w};
use eframe::egui::{self, RichText, vec2};
use rtcore::DeviceState;

impl Workbench {
    pub fn operation_view(&mut self, ctx: &egui::Context) {
        egui::SidePanel::right("operation-directory")
            .resizable(false)
            .default_width(SIDEBAR_WIDTH)
            .min_width(SIDEBAR_WIDTH)
            .show(ctx, |ui| {
                ui.vertical_centered_justified(|ui| {
                    ui.add_space(4.0);
                    ui.label(RichText::new(rtcore::tr!("app.title")).size(32.0).strong());
                    ui.add_space(4.0);
                    ui.label(RichText::new(self.snapshot.state.label()).color(
                        if self.snapshot.state == DeviceState::Fault {
                            error(ui.ctx())
                        } else {
                            muted(ui.ctx())
                        },
                    ));
                });
                ui.add_space(4.0);
                ui.separator();
                let scroll_height = (ui.available_height() - 44.0).max(120.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), scroll_height),
                    egui::Layout::top_down_justified(egui::Align::LEFT),
                    |ui| {
                        egui::ScrollArea::vertical()
                            .auto_shrink(false)
                            .max_height(scroll_height)
                            .show(ui, |ui| {
                                ui.with_layout(
                                    egui::Layout::top_down_justified(egui::Align::LEFT),
                                    |ui| {
                                        ui.vertical_centered(|ui| {
                                            ui.label(
                                                RichText::new(rtcore::tr!("nav.operation"))
                                                    .font(crate::theme::heading_font(14.0))
                                                    .strong(),
                                            );
                                        });
                                        let mut open_states = [
                                            self.control_window_open,
                                            self.scope_window_open,
                                            self.feedback_window_open,
                                            self.operation_logs_open,
                                        ];
                                        let labels = [
                                            rtcore::tr!("operation.control"),
                                            rtcore::tr!("scope.title"),
                                            rtcore::tr!("operation.feedback"),
                                            rtcore::tr!("operation.logs"),
                                        ];
                                        let mut solo = None;
                                        for (index, (open, label)) in
                                            open_states.iter_mut().zip(labels).enumerate()
                                        {
                                            let response = ui.toggle_value(open, label);
                                            if response.secondary_clicked() {
                                                solo = Some(index);
                                            }
                                        }
                                        if let Some(index) = solo {
                                            open_states = [false, false, false, false];
                                            open_states[index] = true;
                                        }
                                        [
                                            self.control_window_open,
                                            self.scope_window_open,
                                            self.feedback_window_open,
                                            self.operation_logs_open,
                                        ] = open_states;
                                        ui.separator();
                                        ui.label(rtlink::capabilities()[self.adapter_index].name);
                                        if let Some(fault) = &self.snapshot.fault {
                                            ui.label(RichText::new(fault).color(error(ui.ctx())));
                                        }
                                        for panel in [
                                            OperationPanel::Connection,
                                            OperationPanel::Calibration,
                                            OperationPanel::Zero,
                                            OperationPanel::Variables,
                                            OperationPanel::Recording,
                                        ] {
                                            let active = self.operation_panel == Some(panel);
                                            if ui.selectable_label(active, panel.title()).clicked()
                                            {
                                                self.operation_panel =
                                                    if active { None } else { Some(panel) };
                                            }
                                        }
                                        ui.separator();
                                        ui.add_space(4.0);
                                    },
                                );
                            });
                    },
                );
                ui.separator();
                ui.horizontal(|ui| {
                    let half = (ui.available_width() - 8.0) / 2.0;
                    if ui
                        .add_sized(
                            [half, 24.0],
                            egui::Button::new(
                                RichText::new(rtcore::tr!("layout.reset")).size(12.0),
                            ),
                        )
                        .clicked()
                    {
                        self.reset_layout(ctx);
                    }
                    let unread = self.notifications.unread_count();
                    let label = if unread == 0 {
                        rtcore::tr!("notifications.title").to_owned()
                    } else {
                        format!("{} ({unread})", rtcore::tr!("notifications.title"))
                    };
                    let response = ui.add_sized(
                        [half, 24.0],
                        egui::Button::new(RichText::new(label).size(12.0).color(
                            if self.notifications.has_unread_error() {
                                error(ui.ctx())
                            } else {
                                muted(ui.ctx())
                            },
                        )),
                    );
                    self.notification_anchor = response.rect;
                    if response.clicked() {
                        self.notifications.toggle();
                    }
                });
            });
        let canvas = egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(bg(ctx)))
            .show(ctx, |ui| ui.max_rect())
            .inner;
        let visibility = [
            self.control_window_open,
            self.scope_window_open,
            self.feedback_window_open,
            self.operation_logs_open,
        ];
        let ids = [
            egui::Id::new("control"),
            egui::Id::new("scope"),
            egui::Id::new("feedback"),
            egui::Id::new("logs"),
        ];
        let visible_ids: Vec<_> = ids
            .iter()
            .zip(visibility)
            .filter_map(|(id, visible)| visible.then_some(*id))
            .collect();
        let reflow = w::layout_changed(
            ctx,
            egui::Id::new("operation-layout"),
            canvas,
            &visible_ids,
            self.layout_generation,
        );
        let rects = operation_rects(canvas.shrink(8.0), visibility);
        let placement = |index| w::WindowPlacement {
            bounds: canvas,
            rect: rects[index],
            reflow,
        };
        if visibility[0] {
            let mut open = self.control_window_open;
            w::workspace_window(
                ctx,
                ids[0],
                rtcore::tr!("operation.control"),
                &mut open,
                placement(0),
                |ui| self.operation_reference(ui),
            );
            self.control_window_open = open;
        }
        if visibility[1] {
            let mut open = self.scope_window_open;
            w::workspace_window(
                ctx,
                ids[1],
                rtcore::tr!("scope.title"),
                &mut open,
                placement(1),
                |ui| self.operation_scope(ui, ctx),
            );
            self.scope_window_open = open;
        }
        if visibility[2] {
            let mut open = self.feedback_window_open;
            w::workspace_window(
                ctx,
                ids[2],
                rtcore::tr!("operation.feedback"),
                &mut open,
                placement(2),
                |ui| self.operation_feedback(ui),
            );
            self.feedback_window_open = open;
        }
        if visibility[3] {
            let mut open = self.operation_logs_open;
            w::workspace_window(
                ctx,
                ids[3],
                rtcore::tr!("operation.logs"),
                &mut open,
                placement(3),
                |ui| self.operation_logs(ui),
            );
            self.operation_logs_open = open;
        }
    }
}

fn operation_rects(bounds: egui::Rect, visible: [bool; 4]) -> [egui::Rect; 4] {
    let mut rects = [bounds; 4];
    let mut main = bounds;
    if visible[3] && visible[..3].iter().any(|open| *open) {
        let height = (bounds.height() * 0.23).clamp(140.0, 220.0);
        rects[3].min.y = bounds.bottom() - height;
        main.max.y = rects[3].top() - 8.0;
    }
    let side: Vec<_> = [0, 2].into_iter().filter(|index| visible[*index]).collect();
    if visible[1] && !side.is_empty() {
        let width = (main.width() * 0.3).clamp(280.0, 360.0);
        let left =
            egui::Rect::from_min_max(main.min, egui::pos2(main.left() + width, main.bottom()));
        rects[1] = egui::Rect::from_min_max(egui::pos2(left.right() + 8.0, main.top()), main.max);
        let height = (left.height() - 8.0 * (side.len() - 1) as f32) / side.len() as f32;
        for (row, index) in side.into_iter().enumerate() {
            rects[index] = egui::Rect::from_min_size(
                left.min + vec2(0.0, row as f32 * (height + 8.0)),
                vec2(width, height),
            );
        }
    } else if visible[1] {
        rects[1] = main;
    } else {
        for (index, rect) in side.iter().zip(w::tiled_rects(main, side.len())) {
            rects[*index] = rect;
        }
    }
    rects
}
