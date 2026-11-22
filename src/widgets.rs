use crate::theme::*;
use eframe::egui::{self, Color32, RichText, Ui, vec2};

pub fn card<R>(ui: &mut Ui, title: &str, subtitle: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    let response = ui.label(RichText::new(title).font(heading_font(18.0)));
    if !subtitle.is_empty() {
        response.on_hover_text(subtitle);
    }
    ui.separator();
    let result = ui.push_id(title, body).inner;
    ui.add_space(12.0);
    result
}

pub fn grid<R>(ui: &mut Ui, id: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    let label_width = (ui.available_width() * 0.42).clamp(90.0, 170.0);
    let input_width = (ui.available_width() - label_width - 12.0).clamp(70.0, 260.0);
    ui.push_id(id, |ui| {
        egui::Grid::new(id)
            .num_columns(2)
            .spacing([12.0, 4.0])
            .min_col_width(label_width)
            .max_col_width(label_width)
            .striped(true)
            .show(ui, |ui| {
                ui.data_mut(|d| d.insert_temp(ui.id().with("input-width"), input_width));
                body(ui)
            })
            .inner
    })
    .inner
}

pub fn removable_section(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash,
    title: &str,
    font_size: f32,
    remove: &mut bool,
    body: impl FnOnce(&mut Ui, bool),
) {
    let state = egui::collapsing_header::CollapsingState::load_with_default_open(
        ui.ctx(),
        ui.id().with(("removable-section", id)),
        true,
    );
    let mut removed = false;
    let header = state.show_header(ui, |ui| {
        ui.label(
            egui::RichText::new(title)
                .font(crate::theme::heading_font(font_size))
                .strong(),
        );
        if ui
            .small_button(rtcore::tr!("configuration.remove"))
            .clicked()
        {
            removed = true;
        }
    });
    *remove = removed;
    header.body(|ui| body(ui, removed));
}

pub fn close_button(ui: &mut Ui, label: &str) -> egui::Response {
    let response = ui.add_sized([32.0, 32.0], egui::Button::new("").frame(false));
    let painter = ui.painter();
    if response.hovered() {
        painter.circle_filled(response.rect.center(), 16.0, soft(ui.ctx()));
    }
    let center = response.rect.center();
    for sign in [-1.0, 1.0] {
        painter.line_segment(
            [
                center + vec2(-5.0, sign * -5.0),
                center + vec2(5.0, sign * 5.0),
            ],
            egui::Stroke::new(1.6_f32, muted(ui.ctx())),
        );
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    response.on_hover_text(label)
}

pub fn dialog(
    ctx: &egui::Context,
    id: impl std::hash::Hash,
    title: &str,
    width: f32,
    body: impl FnOnce(&mut Ui),
) -> bool {
    let id = egui::Id::new(id);
    let mut close = false;
    let response = egui::Modal::new(id)
        .frame(panel_frame(ctx, 6).corner_radius(6).shadow(egui::Shadow {
            offset: [0, 8],
            blur: 20,
            spread: 0,
            color: Color32::from_black_alpha(96),
        }))
        .backdrop_color(Color32::from_black_alpha(120))
        .show(ctx, |ui| {
            ui.set_width(width.min(ctx.content_rect().width() - 80.0));
            ui.set_max_height((ctx.content_rect().height() - 80.0).max(120.0));
            ui.horizontal(|ui| {
                ui.label(RichText::new(title).font(heading_font(18.0)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close = close_button(ui, rtcore::tr!("common.close")).clicked();
                });
            });
            ui.add_space(4.0);
            ui.separator();
            ui.add_space(8.0);
            egui::ScrollArea::vertical()
                .id_salt(id.with("content"))
                .max_height((ctx.content_rect().height() - 180.0).max(120.0))
                .auto_shrink([false, true])
                .show(ui, body);
        });
    close || response.should_close()
}

pub fn field<R>(ui: &mut Ui, label: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    let width = ui.data(|d| d.get_temp::<f32>(ui.id().with("input-width")));
    if let Some(width) = width {
        ui.label(label);
        let result = ui
            .allocate_ui_with_layout(
                vec2(width, CONTROL_HEIGHT),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| ui.push_id(label, body).inner,
            )
            .inner;
        ui.end_row();
        result
    } else {
        ui.horizontal(|ui| {
            ui.label(label);
            ui.push_id(label, body).inner
        })
        .inner
    }
}

pub fn text(ui: &mut Ui, label: &str, value: &mut String) {
    field(ui, label, |ui| {
        ui.add_sized(
            [ui.available_width(), CONTROL_HEIGHT],
            egui::TextEdit::singleline(value).margin(vec2(4.0, 2.0)),
        );
    });
}

pub fn value<T: egui::emath::Numeric>(
    ui: &mut Ui,
    value: &mut T,
    step: f64,
    unit: &str,
) -> egui::Response {
    ui.add_sized(
        [ui.available_width(), CONTROL_HEIGHT],
        egui::DragValue::new(value)
            .speed(step)
            .max_decimals(10)
            .suffix(if unit.is_empty() {
                String::new()
            } else {
                format!(" {unit}")
            }),
    )
}

pub fn integer(ui: &mut Ui, label: &str, value: &mut u32, unit: &str) {
    field(ui, label, |ui| self::value(ui, value, 1.0, unit));
}

pub fn readonly(ui: &mut Ui, label: &str, value: impl Into<String>) {
    field(ui, label, |ui| {
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), CONTROL_HEIGHT),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| ui.label(value.into()),
        );
    });
}

pub fn tag(ui: &mut Ui, label: &str, color: Color32) {
    ui.label(RichText::new(label).color(color));
}

pub fn primary(ui: &mut Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).color(Color32::WHITE))
            .fill(SELECTED)
            .min_size(vec2(0.0, CONTROL_HEIGHT)),
    )
}

pub fn note(ui: &mut Ui, label: &str, color: Color32) {
    egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(
            color.r(),
            color.g(),
            color.b(),
            18,
        ))
        .corner_radius(6)
        .inner_margin(6)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(RichText::new(label).size(13.0).color(color));
        });
}

pub fn combo(id: impl std::hash::Hash) -> egui::ComboBox {
    egui::ComboBox::from_id_salt(id)
}

#[derive(Clone, Copy)]
pub struct WindowPlacement {
    pub bounds: egui::Rect,
    pub rect: egui::Rect,
    pub reflow: bool,
}

pub fn layout_changed(
    ctx: &egui::Context,
    id: egui::Id,
    bounds: egui::Rect,
    windows: &[egui::Id],
    revision: u64,
) -> bool {
    let signature = egui::Id::new((
        bounds.min.x.to_bits(),
        bounds.min.y.to_bits(),
        bounds.max.x.to_bits(),
        bounds.max.y.to_bits(),
        windows,
        revision,
    ));
    let reflow = ctx.data_mut(|data| {
        let previous = data.get_temp::<(egui::Id, u8)>(id);
        let remaining = match previous {
            Some((previous, remaining)) if previous == signature => remaining,
            _ => 2,
        };
        data.insert_temp(id, (signature, remaining.saturating_sub(1)));
        remaining > 0
    });
    if reflow {
        ctx.request_repaint();
    }
    reflow
}

pub fn tiled_rects(bounds: egui::Rect, count: usize) -> Vec<egui::Rect> {
    if count == 0 {
        return Vec::new();
    }
    let max_columns = (bounds.width() / 300.0).floor().max(1.0) as usize;
    let columns = if count <= 3 {
        count
    } else {
        (count as f32).sqrt().ceil() as usize
    }
    .min(max_columns);
    let rows = count.div_ceil(columns);
    let height = (bounds.height() - 8.0 * (rows - 1) as f32) / rows as f32;
    (0..count)
        .map(|index| {
            let row = index / columns;
            let column = index % columns;
            let cells = columns.min(count - row * columns);
            let width = (bounds.width() - 8.0 * (cells - 1) as f32) / cells as f32;
            egui::Rect::from_min_size(
                bounds.min + vec2(column as f32 * (width + 8.0), row as f32 * (height + 8.0)),
                vec2(width, height),
            )
        })
        .collect()
}

pub fn workspace_window(
    ctx: &egui::Context,
    id: egui::Id,
    title: &str,
    open: &mut bool,
    placement: WindowPlacement,
    body: impl FnOnce(&mut Ui),
) {
    let style = ctx.style();
    let frame = egui::Frame::window(&style);
    let heading_height =
        ctx.fonts_mut(|fonts| fonts.row_height(&egui::TextStyle::Heading.resolve(&style)));
    let chrome = frame.total_margin().sum()
        + vec2(
            0.0,
            heading_height.max(style.spacing.interact_size.y)
                + frame.inner_margin.sum().y
                + frame.stroke.width,
        );
    let size = (placement.rect.size() - chrome).max(vec2(96.0, 32.0));
    let mut window = egui::Window::new(title)
        .id(id)
        .open(open)
        .default_pos(placement.rect.min)
        .default_size(size)
        .max_size(placement.bounds.size() - chrome)
        .constrain_to(placement.bounds)
        .scroll([true, true]);
    if placement.reflow {
        window = window.current_pos(placement.rect.min).fixed_size(size);
    }
    window.show(ctx, body);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_grid_controls_have_independent_stable_ids() {
        let ctx = egui::Context::default();
        let render = |groups: &[&str]| {
            let mut ids = Vec::new();
            let _ = ctx.run(Default::default(), |ctx| {
                ids.clear();
                egui::CentralPanel::default().show(ctx, |ui| {
                    for group in groups {
                        grid(ui, group, |ui| {
                            field(ui, "ADC", |ui| {
                                let response = combo("adc-instance")
                                    .selected_text("ADC1")
                                    .show_ui(ui, |_| {});
                                ids.push(response.response.id);
                            });
                        });
                    }
                });
            });
            ids
        };
        let first = render(&["current-0", "current-1", "current-2"]);
        assert_eq!(
            first.iter().collect::<std::collections::HashSet<_>>().len(),
            3
        );
        let reordered = render(&["current-2", "voltage", "current-0", "current-1"]);
        assert_eq!(first[0], reordered[2]);
        assert_eq!(first[1], reordered[3]);
        assert_eq!(first[2], reordered[0]);
        assert!(!first.contains(&reordered[1]));
    }
}
