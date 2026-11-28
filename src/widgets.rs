use crate::theme::*;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Rect, Response, RichText, Sense, Shadow, Stroke,
    StrokeKind, Ui, vec2,
};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

const PAD_X: f32 = 12.0;

/// A full-width disclosure row, sharing the same keyboard and animation state
/// as other egui collapsible sections.
pub struct Disclosure {
    title: egui::WidgetText,
    salt: Option<egui::Id>,
    default_open: bool,
    open: Option<bool>,
}

impl Disclosure {
    pub fn new(title: impl Into<egui::WidgetText>) -> Self {
        Self {
            title: title.into(),
            salt: None,
            default_open: false,
            open: None,
        }
    }
    pub fn id_salt(mut self, salt: impl std::hash::Hash) -> Self {
        self.salt = Some(egui::Id::new(salt));
        self
    }
    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }
    pub fn open(mut self, open: Option<bool>) -> Self {
        self.open = open;
        self
    }
    pub fn show<R>(self, ui: &mut Ui, body: impl FnOnce(&mut Ui) -> R) {
        let id = ui.make_persistent_id(
            self.salt
                .unwrap_or_else(|| egui::Id::new(self.title.text())),
        );
        let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
            ui.ctx(),
            id,
            self.default_open,
        );
        if let Some(open) = self.open {
            state.set_open(open);
        }
        egui::Frame::new()
            .stroke(Stroke::new(1.0_f32, border(ui.ctx())))
            .corner_radius(6)
            .inner_margin(egui::Margin::ZERO)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                disclosure_row(ui, &mut state, self.title);
                state.show_body_unindented(ui, |ui| {
                    // Each nested disclosure owns both its border and its IDs.
                    ui.push_id(id.with("body"), |ui| {
                        egui::Frame::new()
                            .inner_margin(egui::Margin {
                                left: 12,
                                right: 12,
                                top: 8,
                                bottom: 10,
                            })
                            .show(ui, body)
                            .inner
                    })
                    .inner
                });
            });
    }
}

fn disclosure_row(
    ui: &mut Ui,
    state: &mut egui::collapsing_header::CollapsingState,
    title: egui::WidgetText,
) -> Response {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
    let response = ui.interact(rect, state.id(), Sense::click());
    if response.clicked() {
        state.toggle(ui);
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::CollapsingHeader,
            ui.is_enabled(),
            state.is_open(),
            title.text(),
        )
    });
    let hover = ui
        .ctx()
        .animate_bool_with_time(state.id().with("hover"), response.hovered(), 0.12);
    let open = state.openness(ui.ctx());
    let fill = mix_color(surface(ui.ctx()), accent(ui.ctx()), 0.035 + 0.055 * hover);
    ui.painter().rect_filled(rect, 6, fill);
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            6,
            Stroke::new(1.0_f32, accent(ui.ctx())),
            StrokeKind::Inside,
        );
    }
    let galley = title.into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        (rect.width() - 42.0).max(0.0),
        FontId::proportional(13.0),
    );
    ui.painter().galley(
        egui::pos2(rect.left() + 10.0, rect.center().y - galley.size().y * 0.5),
        galley,
        ui.visuals().text_color(),
    );
    let center = egui::pos2(rect.right() - 16.0, rect.center().y);
    let rotation = egui::emath::Rot2::from_angle(open * std::f32::consts::FRAC_PI_2);
    let points = [vec2(-2.5, -4.0), vec2(1.5, 0.0), vec2(-2.5, 4.0)].map(|p| center + rotation * p);
    ui.painter().add(egui::Shape::line(
        points.to_vec(),
        Stroke::new(1.5_f32, muted(ui.ctx())),
    ));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToolbarRegion {
    Controls,
    Actions,
}

pub fn toolbar(ui: &mut Ui, min_width: f32, mut content: impl FnMut(&mut Ui, ToolbarRegion)) {
    let wide = ui.available_width() >= min_width;
    if !wide {
        ui.horizontal_wrapped(|ui| content(ui, ToolbarRegion::Controls));
    }
    ui.horizontal(|ui| {
        if wide {
            content(ui, ToolbarRegion::Controls);
        }
        ui.with_layout(
            egui::Layout::right_to_left(egui::Align::Center).with_main_wrap(true),
            |ui| content(ui, ToolbarRegion::Actions),
        );
    });
}

fn label_galley(ui: &Ui, text: &str, size: f32, color: Color32) -> Arc<egui::Galley> {
    ui.painter()
        .layout_no_wrap(text.to_owned(), FontId::proportional(size), color)
}

fn button_look(
    p: Palette,
    tone: Tone,
    enabled: bool,
    hovered: bool,
    pressed: bool,
    selected: bool,
) -> (Color32, Stroke, Color32) {
    if !enabled {
        return match tone {
            Tone::Primary | Tone::Secondary => (p.raised, Stroke::new(1.0_f32, p.border), p.faint),
            Tone::Ghost => (Color32::TRANSPARENT, Stroke::NONE, p.faint),
            Tone::Danger => (
                Color32::TRANSPARENT,
                Stroke::new(1.0_f32, p.border),
                p.faint,
            ),
        };
    }
    match tone {
        Tone::Primary => {
            let fill = if pressed {
                p.accent_press
            } else if hovered {
                p.accent_hot
            } else {
                p.accent
            };
            (fill, Stroke::NONE, Color32::WHITE)
        }
        Tone::Secondary if selected => (
            if pressed {
                p.accent_press
            } else if hovered {
                p.accent_hot
            } else {
                p.accent
            },
            Stroke::NONE,
            Color32::WHITE,
        ),
        Tone::Secondary => {
            let (fill, stroke) = if pressed {
                (p.raised_hot, Stroke::new(1.0_f32, p.accent))
            } else if hovered {
                (p.raised_hot, Stroke::new(1.0_f32, p.border_strong))
            } else {
                (p.raised, Stroke::new(1.0_f32, p.border))
            };
            (fill, stroke, p.text)
        }
        Tone::Ghost if selected => (p.accent, Stroke::NONE, Color32::WHITE),
        Tone::Ghost => {
            let fill = if pressed {
                p.raised_hot
            } else if hovered {
                p.raised
            } else {
                Color32::TRANSPARENT
            };
            (fill, Stroke::NONE, p.text)
        }
        Tone::Danger => {
            let fill = if pressed {
                tint(p.danger, 58)
            } else if hovered {
                tint(p.danger, 30)
            } else {
                Color32::TRANSPARENT
            };
            (fill, Stroke::new(1.0_f32, p.danger), p.danger)
        }
    }
}

fn mix_color(from: Color32, to: Color32, progress: f32) -> Color32 {
    (egui::Rgba::from(from) * (1.0 - progress) + egui::Rgba::from(to) * progress).into()
}

fn mix_look(
    from: (Color32, Stroke, Color32),
    to: (Color32, Stroke, Color32),
    t: f32,
) -> (Color32, Stroke, Color32) {
    (
        mix_color(from.0, to.0, t),
        Stroke::new(
            egui::lerp(from.1.width..=to.1.width, t),
            mix_color(from.1.color, to.1.color, t),
        ),
        mix_color(from.2, to.2, t),
    )
}

fn paint_button(
    ui: &mut Ui,
    label: &str,
    tone: Tone,
    height: f32,
    size: f32,
    selected: bool,
    block: bool,
) -> Response {
    let enabled = ui.is_enabled();
    let p = palette(ui.ctx());
    let text_width = label_galley(ui, label, size, Color32::WHITE).size().x;
    let width = if block {
        ui.available_width()
    } else {
        text_width + 2.0 * PAD_X
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let hover_t = ui
        .ctx()
        .animate_bool_with_time(response.id.with("hover"), hovered, 0.12);
    let press_t = ui
        .ctx()
        .animate_bool_with_time(response.id.with("press"), pressed, 0.07);
    let select_t = ui
        .ctx()
        .animate_bool_with_time(response.id.with("selected"), selected, 0.16);
    let rest = button_look(p, tone, enabled, false, false, false);
    let hover = button_look(p, tone, enabled, true, false, false);
    let press = button_look(p, tone, enabled, true, true, false);
    let active = button_look(p, tone, enabled, hovered, pressed, true);
    let (fill, stroke, color) = mix_look(
        mix_look(mix_look(rest, hover, hover_t), press, press_t),
        active,
        select_t,
    );
    let painted = rect.shrink(0.6 * press_t);
    ui.painter().rect(
        painted,
        CornerRadius::same(RADIUS),
        fill,
        stroke,
        StrokeKind::Inside,
    );
    let galley = label_galley(ui, label, size, color);
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, color);
    if enabled && response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            RADIUS + 2,
            Stroke::new(1.5_f32, p.accent_text),
            StrokeKind::Outside,
        );
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    response
}

pub fn button(ui: &mut Ui, label: &str, tone: Tone) -> Response {
    paint_button(ui, label, tone, CONTROL_HEIGHT, BODY_SIZE, false, false)
}

pub fn small(ui: &mut Ui, label: &str, tone: Tone) -> Response {
    paint_button(ui, label, tone, COMPACT_HEIGHT, SMALL_SIZE, false, false)
}

pub fn block(ui: &mut Ui, label: &str, tone: Tone) -> Response {
    paint_button(ui, label, tone, CONTROL_HEIGHT, BODY_SIZE, false, true)
}

pub fn primary(ui: &mut Ui, label: &str) -> Response {
    button(ui, label, Tone::Primary)
}

pub fn secondary(ui: &mut Ui, label: &str) -> Response {
    button(ui, label, Tone::Secondary)
}

pub fn toggle(ui: &mut Ui, label: &str, selected: bool) -> Response {
    paint_button(
        ui,
        label,
        Tone::Secondary,
        CONTROL_HEIGHT,
        13.0,
        selected,
        false,
    )
}

pub fn menu(ui: &mut Ui, label: &str, tone: Tone, body: impl FnOnce(&mut Ui)) {
    let response = button(ui, label, tone);
    egui::Popup::menu(&response).width(220.0).show(body);
}

pub fn menu_item(ui: &mut Ui, label: &str, enabled: bool) -> bool {
    let p = palette(ui.ctx());
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), CONTROL_HEIGHT), sense);
    if enabled && response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), p.raised_hot);
    }
    let color = if enabled { p.text } else { p.faint };
    ui.painter().text(
        rect.left_center() + vec2(8.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.0),
        color,
    );
    let clicked = enabled && response.clicked();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    if clicked {
        ui.close();
    }
    clicked
}

pub fn adaptive_segmented<T: Copy + PartialEq>(
    ui: &mut Ui,
    id: &str,
    current: &mut T,
    options: &[(T, &str)],
) -> bool {
    let width = options
        .iter()
        .map(|(_, label)| {
            label_galley(ui, label, 13.0, Color32::WHITE).size().x + 2.0 * PAD_X + 2.0
        })
        .sum::<f32>()
        + 2.0;
    if ui.available_width() >= width {
        return segmented(ui, current, options);
    }
    let selected = options
        .iter()
        .find(|(value, _)| value == current)
        .map(|(_, label)| *label)
        .unwrap_or("");
    let mut changed = false;
    egui::ComboBox::from_id_salt(id)
        .width(ui.available_width().clamp(60.0, 140.0))
        .selected_text(selected)
        .show_ui(ui, |ui| {
            for (value, label) in options {
                changed |= ui.selectable_value(current, *value, *label).changed();
            }
        });
    changed
}

pub fn segmented<T: Copy + PartialEq>(ui: &mut Ui, current: &mut T, options: &[(T, &str)]) -> bool {
    let p = palette(ui.ctx());
    let enabled = ui.is_enabled();
    let widths: Vec<f32> = options
        .iter()
        .map(|(_, label)| label_galley(ui, label, 13.0, Color32::WHITE).size().x + 2.0 * PAD_X)
        .collect();
    let total = widths.iter().sum::<f32>() + 4.0 + 2.0 * options.len().saturating_sub(1) as f32;
    let (outer, outer_response) =
        ui.allocate_exact_size(vec2(total, CONTROL_HEIGHT), Sense::hover());
    let group_id = outer_response.id.with("segmented");
    ui.painter().rect_filled(outer, RADIUS + 2, p.inset);
    let mut changed = false;
    let mut x = outer.left() + 2.0;
    let mut buttons = Vec::new();
    for (index, ((value, label), width)) in options.iter().zip(widths).enumerate() {
        let rect = Rect::from_min_size(
            egui::pos2(x, outer.top() + 2.0),
            vec2(width, CONTROL_HEIGHT - 4.0),
        );
        let response = ui.interact(rect, group_id.with(index), Sense::click());
        if response.clicked() && *current != *value && enabled {
            *current = *value;
            changed = true;
        }
        buttons.push((*value, *label, rect, response));
        x += width + 2.0;
    }
    for (value, _, rect, response) in &buttons {
        let t = ui.ctx().animate_bool_with_time(
            response.id.with("hover"),
            enabled && response.hovered() && *value != *current,
            0.12,
        );
        ui.painter().rect_filled(
            *rect,
            RADIUS,
            mix_color(Color32::TRANSPARENT, p.raised_hot, t),
        );
    }
    if let Some((_, _, selected, _)) = buttons.iter().find(|(value, _, _, _)| *value == *current) {
        ui.painter().rect(
            *selected,
            RADIUS,
            if enabled { p.accent } else { p.accent_soft },
            Stroke::NONE,
            StrokeKind::Inside,
        );
    }
    for (value, label, rect, response) in buttons {
        let selected = *current == value;
        let color = if selected {
            if enabled {
                Color32::WHITE
            } else {
                p.accent_text
            }
        } else if !enabled {
            p.faint
        } else if response.hovered() {
            p.text
        } else {
            p.muted
        };
        if response.has_focus() && enabled {
            ui.painter().rect_stroke(
                rect,
                RADIUS,
                Stroke::new(1.5_f32, p.accent_text),
                StrokeKind::Inside,
            );
        }
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, enabled, selected, label)
        });
        let galley = label_galley(ui, label, 13.0, color);
        ui.painter()
            .galley(rect.center() - galley.size() * 0.5, galley, color);
    }
    changed
}

pub fn pill(ui: &mut Ui, text: &str, color: Color32) {
    let galley = label_galley(ui, text, 12.0, color);
    let size = galley.size() + vec2(14.0, 6.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(127), tint(color, 36));
    ui.painter()
        .galley(rect.min + vec2(7.0, 3.0), galley, color);
}

pub fn dot(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, color);
}

pub fn nav_item(ui: &mut Ui, label: &str, selected: bool, badge: usize) -> bool {
    let p = palette(ui.ctx());
    let height = CONTROL_HEIGHT + SPACE_XS;
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    if selected {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS), p.accent_soft);
    } else if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS), p.raised);
    }
    let color = if selected { p.accent_text } else { p.text };
    let text_clip = Rect::from_min_max(
        rect.min + vec2(12.0, 0.0),
        rect.max - vec2(if badge > 0 { 42.0 } else { 10.0 }, 0.0),
    );
    ui.painter()
        .with_clip_rect(text_clip.intersect(ui.clip_rect()))
        .text(
            rect.left_center() + vec2(14.0, 0.0),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(13.0),
            color,
        );
    if badge > 0 {
        let galley = label_galley(ui, &badge.to_string(), SMALL_SIZE, p.danger);
        let size = galley.size() + vec2(10.0, 2.0);
        let pill = Rect::from_center_size(
            egui::pos2(rect.right() - 12.0 - size.x * 0.5, rect.center().y),
            size,
        );
        ui.painter()
            .rect_filled(pill, CornerRadius::same(RADIUS), tint(p.danger, 24));
        ui.painter()
            .galley(pill.center() - galley.size() * 0.5, galley, p.danger);
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, label)
    });
    response.on_hover_text(label).clicked()
}

pub fn card<R>(ui: &mut Ui, title: &str, help: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    let anchor = outline_entry(ui, title, title);
    let frame = egui::Frame::new()
        .fill(surface(ui.ctx()))
        .stroke(Stroke::new(1.0_f32, border(ui.ctx())))
        .corner_radius(CornerRadius::same(CARD_RADIUS))
        .inner_margin(egui::Margin::same(SPACE_LG as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let heading = ui.label(
                RichText::new(title)
                    .size(14.0)
                    .strong()
                    .color(ink(ui.ctx())),
            );
            if !help.is_empty() {
                heading.on_hover_text(help);
            }
            ui.add_space(SPACE_MD);
            body(ui)
        });
    scroll_if_targeted(ui, anchor, frame.response.rect);
    frame.inner
}

pub fn page_header(ui: &mut Ui, title: &str, description: &str) {
    let heading = ui.label(
        RichText::new(title)
            .size(HEADING_SIZE)
            .strong()
            .color(ink(ui.ctx())),
    );
    if !description.is_empty() {
        heading.on_hover_text(description);
    }
}

pub fn note(ui: &mut Ui, label: &str, color: Color32) {
    egui::Frame::new()
        .fill(tint(color, 18))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(label).size(13.0).color(color));
        });
}

pub fn grid<R>(ui: &mut Ui, id: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    let label_width = (ui.available_width() * 0.28).clamp(100.0, 180.0);
    let input_width = (ui.available_width() - label_width - SPACE_MD).clamp(80.0, 320.0);
    ui.push_id(id, |ui| {
        egui::Grid::new(id)
            .num_columns(2)
            .spacing([SPACE_MD, SPACE_SM])
            .min_row_height(CONTROL_HEIGHT)
            .min_col_width(label_width)
            .max_col_width(label_width)
            .show(ui, |ui| {
                ui.data_mut(|d| d.insert_temp(ui.id().with("input-width"), input_width));
                body(ui)
            })
            .inner
    })
    .inner
}

pub fn close_button(ui: &mut Ui, label: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    let p = palette(ui.ctx());
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS), p.raised_hot);
    }
    let c = rect.center();
    let stroke = Stroke::new(1.5_f32, p.muted);
    ui.painter()
        .line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], stroke);
    ui.painter()
        .line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], stroke);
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
        .frame(panel_frame(ctx, 16).corner_radius(10).shadow(Shadow {
            offset: [0, 10],
            blur: 30,
            spread: 0,
            color: Color32::from_black_alpha(120),
        }))
        .backdrop_color(Color32::from_black_alpha(140))
        .show(ctx, |ui| {
            ui.set_width(width.min(ctx.content_rect().width() - 80.0));
            ui.set_max_height((ctx.content_rect().height() - 80.0).max(120.0));
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(title)
                        .font(heading_font(16.0))
                        .strong()
                        .color(ink(ui.ctx())),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close = close_button(ui, rtcore::tr!("common.close")).clicked();
                });
            });
            ui.add_space(SPACE_SM);
            ui.separator();
            ui.add_space(SPACE_MD);
            egui::ScrollArea::vertical()
                .id_salt(id.with("content"))
                .max_height((ctx.content_rect().height() - 200.0).max(120.0))
                .auto_shrink([false, true])
                .show(ui, body);
        });
    close || response.should_close()
}

pub fn field<R>(ui: &mut Ui, label: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    let width = ui.data(|d| d.get_temp::<f32>(ui.id().with("input-width")));
    if let Some(width) = width {
        ui.label(RichText::new(label).color(muted(ui.ctx())));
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
            ui.label(RichText::new(label).color(muted(ui.ctx())));
            ui.push_id(label, body).inner
        })
        .inner
    }
}

pub fn text(ui: &mut Ui, label: &str, value: &mut String) {
    field(ui, label, |ui| {
        ui.add_sized(
            [ui.available_width(), CONTROL_HEIGHT],
            egui::TextEdit::singleline(value)
                .margin(vec2(10.0, 7.0))
                .vertical_align(egui::Align::Center),
        );
    });
}

pub fn value<T: egui::emath::Numeric>(
    ui: &mut Ui,
    value: &mut T,
    step: f64,
    unit: &str,
) -> Response {
    ui.horizontal(|ui| {
        let unit_width = if unit.is_empty() {
            0.0
        } else {
            label_galley(ui, unit, SMALL_SIZE, muted(ui.ctx()))
                .size()
                .x
                .max(28.0)
                + SPACE_SM
        };
        let response = ui.add_sized(
            [
                (ui.available_width() - unit_width).max(40.0),
                CONTROL_HEIGHT,
            ],
            egui::DragValue::new(value).speed(step).max_decimals(10),
        );
        if !unit.is_empty() {
            ui.label(RichText::new(unit).size(SMALL_SIZE).color(muted(ui.ctx())));
        }
        response
    })
    .inner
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

pub fn combo(id: impl std::hash::Hash) -> egui::ComboBox {
    egui::ComboBox::from_id_salt(id)
}

pub fn jlink_probe(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    selected: &mut Option<u32>,
    probes: &[u32],
) -> bool {
    let mut changed = false;
    combo(id)
        .width(210.0_f32.min(ui.available_width()))
        .selected_text(
            selected
                .map(|serial| format!("J-Link · {serial}"))
                .unwrap_or_else(|| "选择 J-Link".into()),
        )
        .show_ui(ui, |ui| {
            for serial in probes {
                changed |= ui
                    .selectable_value(selected, Some(*serial), format!("J-Link · {serial}"))
                    .changed();
            }
        });
    changed
}

pub fn removable_section(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    title: &str,
    font_size: f32,
    remove: &mut bool,
    body: impl FnOnce(&mut Ui, bool),
) {
    let anchor = outline_entry(ui, &id, title);
    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
        ui.ctx(),
        ui.id().with(("removable-section", id)),
        true,
    );
    if outline_targeted(ui, anchor) {
        state.set_open(true);
    }
    let mut removed = false;
    let header = ui.horizontal(|ui| {
        let width = (ui.available_width() - 64.0).max(60.0);
        ui.allocate_ui_with_layout(
            vec2(width, 34.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                disclosure_row(
                    ui,
                    &mut state,
                    RichText::new(title)
                        .font(heading_font(font_size))
                        .strong()
                        .into(),
                );
            },
        );
        if small(ui, rtcore::tr!("configuration.remove"), Tone::Danger).clicked() {
            removed = true;
        }
    });
    *remove = removed;
    let body_id = state.id().with("body");
    state.show_body_unindented(ui, |ui| {
        ui.push_id(body_id, |ui| {
            ui.add_space(SPACE_SM);
            body(ui, removed);
        });
    });
    scroll_if_targeted(ui, anchor, header.response.rect);
}

#[derive(Clone, Default)]
struct Outline {
    scope: Option<egui::Id>,
    active: Option<egui::Id>,
    active_distance: Option<f32>,
    current: Vec<(egui::Id, String)>,
    previous: Vec<(egui::Id, String)>,
    target: Option<egui::Id>,
}

fn outline_store() -> egui::Id {
    egui::Id::new("config-outline")
}

pub fn rotate_outline(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        let outline = d.get_temp_mut_or_default::<Outline>(outline_store());
        outline.previous = std::mem::take(&mut outline.current);
        outline.active = None;
        outline.active_distance = None;
        if outline
            .target
            .is_some_and(|target| !outline.previous.iter().any(|(id, _)| *id == target))
        {
            outline.target = None;
        }
    });
}

pub fn begin_outline(ctx: &egui::Context, scope: impl std::hash::Hash) {
    let scope = egui::Id::new(scope);
    ctx.data_mut(|d| {
        let outline = d.get_temp_mut_or_default::<Outline>(outline_store());
        if outline.scope != Some(scope) {
            *outline = Outline {
                scope: Some(scope),
                ..Default::default()
            };
        }
    });
}

pub fn outline_targeted(ui: &Ui, anchor: egui::Id) -> bool {
    ui.ctx().data(|d| {
        d.get_temp::<Outline>(outline_store())
            .is_some_and(|o| o.target == Some(anchor))
    })
}

pub fn outline_entry(ui: &Ui, key: impl std::hash::Hash, title: &str) -> egui::Id {
    let anchor = ui.id().with(("outline", key));
    if !title.is_empty() {
        ui.ctx().data_mut(|d| {
            d.get_temp_mut_or_default::<Outline>(outline_store())
                .current
                .push((anchor, title.to_owned()));
        });
    }
    anchor
}

pub fn scroll_if_targeted(ui: &Ui, anchor: egui::Id, rect: Rect) {
    let targeted = ui.ctx().data_mut(|d| {
        let outline = d.get_temp_mut_or_default::<Outline>(outline_store());
        let distance = ui.clip_rect().top() + 20.0 - rect.top();
        let score = if distance >= 0.0 {
            distance
        } else {
            1_000_000.0 - distance
        };
        if outline
            .active_distance
            .is_none_or(|previous| score < previous)
        {
            outline.active = Some(anchor);
            outline.active_distance = Some(score);
        }
        if outline.target == Some(anchor) {
            outline.target = None;
            true
        } else {
            false
        }
    });
    if targeted {
        ui.scroll_to_rect(rect, Some(egui::Align::TOP));
    }
}

pub fn outline(ui: &mut Ui) {
    let outline = ui
        .ctx()
        .data(|d| d.get_temp::<Outline>(outline_store()))
        .unwrap_or_default();
    let active = outline.target.or(outline.active);
    let entries = if outline.current.is_empty() {
        outline.previous
    } else {
        outline.current
    };
    if entries.is_empty() {
        ui.label(
            RichText::new(rtcore::tr!("outline.empty"))
                .size(SMALL_SIZE)
                .color(muted(ui.ctx())),
        );
        return;
    }
    for (anchor, title) in entries {
        if outline_item(ui, anchor, &title, active == Some(anchor)) {
            ui.ctx().data_mut(|d| {
                d.get_temp_mut_or_default::<Outline>(outline_store()).target = Some(anchor);
            });
            ui.ctx().request_repaint();
        }
    }
}

fn outline_item(ui: &mut Ui, anchor: egui::Id, title: &str, selected: bool) -> bool {
    let p = palette(ui.ctx());
    let galley = ui.painter().layout(
        title.to_owned(),
        FontId::proportional(SMALL_SIZE),
        Color32::PLACEHOLDER,
        (ui.available_width() - 2.0 * PAD_X).max(20.0),
    );
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), galley.size().y + 14.0),
        Sense::click(),
    );
    let amount = ui
        .ctx()
        .animate_bool_with_time(anchor.with("outline-selected"), selected, 0.16);
    let fill = mix_color(
        if response.hovered() {
            p.raised_hot
        } else {
            Color32::TRANSPARENT
        },
        p.accent_soft,
        amount,
    );
    ui.painter().rect_filled(rect, RADIUS, fill);
    if selected {
        ui.painter().rect_filled(
            Rect::from_min_size(
                rect.left_top() + vec2(0.0, 5.0),
                vec2(2.0, rect.height() - 10.0),
            ),
            1,
            p.accent,
        );
    }
    let color = mix_color(p.muted, p.accent_text, amount);
    ui.painter()
        .galley(rect.left_top() + vec2(PAD_X, 7.0), galley, color);
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            RADIUS,
            Stroke::new(1.0_f32, p.accent),
            StrokeKind::Inside,
        );
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, title)
    });
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_disclosures_keep_child_ids_independent_and_stable() {
        for removable in [false, true] {
            let ctx = egui::Context::default();
            let render = |groups: &[&str]| {
                let mut ids = Vec::new();
                let _ = ctx.run(Default::default(), |ctx| {
                    ids.clear();
                    egui::CentralPanel::default().show(ctx, |ui| {
                        for group in groups {
                            let mut body = |ui: &mut Ui| {
                                grid(ui, "fields", |ui| {
                                    let input = field(ui, "Value", |ui| {
                                        ui.add(
                                            egui::TextEdit::singleline(&mut String::from("1000"))
                                                .id(ui.make_persistent_id("value")),
                                        )
                                    });
                                    let choice = field(ui, "Unit", |ui| {
                                        combo("unit").selected_text("Hz").show_ui(ui, |_| {})
                                    });
                                    ids.push([input.id, choice.response.id]);
                                });
                            };
                            if removable {
                                removable_section(
                                    ui,
                                    group,
                                    "Repeated title",
                                    14.0,
                                    &mut false,
                                    |ui, _| body(ui),
                                );
                            } else {
                                Disclosure::new("Repeated title")
                                    .id_salt(group)
                                    .default_open(true)
                                    .show(ui, body);
                            }
                        }
                    });
                });
                ids
            };
            let first = render(&["first", "second", "third"]);
            assert_eq!(first.len(), 3);
            assert_eq!(
                first
                    .iter()
                    .flatten()
                    .collect::<std::collections::HashSet<_>>()
                    .len(),
                6,
                "Sections share child IDs (removable={removable})"
            );
            let reordered = render(&["third", "inserted", "first", "second"]);
            assert_eq!(first[0], reordered[2]);
            assert_eq!(first[1], reordered[3]);
            assert_eq!(first[2], reordered[0]);
            assert!(!first.contains(&reordered[1]));
            assert_eq!(render(&["second", "third"]), first[1..]);
        }
    }

    #[test]
    fn outline_click_survives_until_the_next_content_frame_and_page_changes_clear_it() {
        let ctx = egui::Context::default();
        let anchor = egui::Id::new("section");
        begin_outline(&ctx, "driver");
        ctx.data_mut(|d| {
            let outline = d.get_temp_mut_or_default::<Outline>(outline_store());
            outline.current.push((anchor, "时钟".into()));
            outline.target = Some(anchor);
        });
        rotate_outline(&ctx);
        begin_outline(&ctx, "driver");
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                assert!(outline_targeted(ui, anchor));
                scroll_if_targeted(ui, anchor, ui.available_rect_before_wrap());
                assert!(!outline_targeted(ui, anchor));
            });
        });
        ctx.data_mut(|d| {
            d.get_temp_mut_or_default::<Outline>(outline_store()).target = Some(anchor)
        });
        begin_outline(&ctx, "actuator");
        let outline = ctx
            .data(|d| d.get_temp::<Outline>(outline_store()))
            .unwrap();
        assert!(outline.target.is_none());
        assert!(outline.current.is_empty() && outline.previous.is_empty());
    }

    #[test]
    fn toolbar_actions_align_right_and_move_below_controls_in_narrow_panels() {
        for width in [300.0, 720.0] {
            let ctx = egui::Context::default();
            let mut controls = Rect::NOTHING;
            let mut actions = Rect::NOTHING;
            let mut bounds = Rect::NOTHING;
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 400.0))),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        bounds = ui.available_rect_before_wrap();
                        toolbar(ui, 520.0, |ui, region| {
                            let response =
                                ui.add_sized(vec2(180.0, 28.0), egui::Button::new("Group"));
                            match region {
                                ToolbarRegion::Controls => controls = response.rect,
                                ToolbarRegion::Actions => actions = response.rect,
                            }
                        });
                    });
                },
            );
            assert!((actions.right() - bounds.right()).abs() < 1.0);
            assert!(!actions.intersects(controls));
            if width < 520.0 {
                assert!(actions.top() >= controls.bottom());
            } else {
                assert!((actions.center().y - controls.center().y).abs() < 1.0);
            }
        }
    }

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
