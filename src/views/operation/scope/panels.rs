use crate::theme::*;
use eframe::egui::{self, Align2, FontId, Sense, Stroke, vec2};

pub(crate) fn empty_scope(ui: &mut egui::Ui, height: f32, message: &str, frequency: bool) {
    if frequency {
        let height = (height - ui.spacing().item_spacing.y).max(0.0);
        placeholder(ui, height * 0.55, &format!("时域 · {message}"));
        let message = if message == "暂无波形" {
            "暂无频谱"
        } else {
            message
        };
        placeholder(ui, height * 0.45, &format!("频域 · {message}"));
    } else {
        placeholder(ui, height, message);
    }
}

pub(super) fn placeholder(ui: &mut egui::Ui, height: f32, message: &str) {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, message));
    ui.painter().rect_filled(rect, CARD_RADIUS, inset(ui.ctx()));
    let grid = rect.shrink(SPACE_LG);
    let grid_stroke = Stroke::new(0.5_f32, border(ui.ctx()).gamma_multiply(0.55));
    for i in 1..10 {
        let x = egui::lerp(grid.x_range(), i as f32 / 10.0);
        ui.painter().line_segment(
            [egui::pos2(x, grid.top()), egui::pos2(x, grid.bottom())],
            grid_stroke,
        );
    }
    for i in 1..6 {
        let y = egui::lerp(grid.y_range(), i as f32 / 6.0);
        ui.painter().line_segment(
            [egui::pos2(grid.left(), y), egui::pos2(grid.right(), y)],
            grid_stroke,
        );
    }
    let galley = ui.painter().layout_no_wrap(
        message.to_owned(),
        FontId::proportional(BODY_SIZE),
        muted(ui.ctx()),
    );
    ui.painter().rect_filled(
        egui::Rect::from_center_size(rect.center(), galley.size() + vec2(32.0, 24.0)),
        RADIUS,
        inset(ui.ctx()),
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        message,
        FontId::proportional(BODY_SIZE),
        muted(ui.ctx()),
    );
}
