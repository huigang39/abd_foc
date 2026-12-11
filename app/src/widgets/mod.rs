use crate::gui::{self, Color32, Id, Response, RichText, Ui};
use crate::theme::*;
use std::hash::Hash;
mod outline;
pub use outline::{
    begin_outline, outline, outline_children, outline_entry, outline_group, outline_menu,
    outline_targeted, rotate_outline,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Primary,
    Secondary,
    Ghost,
    Danger,
}
fn variant(tone: Tone) -> crate::toolkit::ButtonVariant {
    match tone {
        Tone::Primary => crate::toolkit::ButtonVariant::Primary,
        Tone::Secondary => crate::toolkit::ButtonVariant::Outline,
        Tone::Ghost => crate::toolkit::ButtonVariant::Ghost,
        Tone::Danger => crate::toolkit::ButtonVariant::Danger,
    }
}
pub fn button(ui: &mut Ui, label: &str, tone: Tone) -> Response {
    let mut b = gui::Button::new(label);
    b.variant = variant(tone);
    ui.add(b)
}
pub fn action(ui: &mut Ui, icon: crate::toolkit::IconName, label: &str, tone: Tone) -> Response {
    let mut b = gui::Button::new(label).icon(icon);
    b.variant = variant(tone);
    ui.add(b)
}
pub fn icon_action(
    ui: &mut Ui,
    icon: crate::toolkit::IconName,
    label: &str,
    tone: Tone,
) -> Response {
    Response::new(
        ui.native
            .button(label)
            .icon(icon)
            .icon_only()
            .size(CONTROL_HEIGHT)
            .variant(variant(tone))
            .tooltip(label)
            .response(),
        ui.ctx(),
    )
}
pub fn icon_menu(
    ui: &mut Ui,
    icon: crate::toolkit::IconName,
    label: &str,
    body: impl FnOnce(&mut Ui),
) {
    let response = icon_action(ui, icon, label, Tone::Ghost);
    popup(ui, &response, body);
}
pub fn action_menu(
    ui: &mut Ui,
    icon: crate::toolkit::IconName,
    label: &str,
    tone: Tone,
    body: impl FnOnce(&mut Ui),
) {
    let r = action(ui, icon, label, tone);
    popup(ui, &r, body);
}
pub fn small(ui: &mut Ui, label: &str, tone: Tone) -> Response {
    let mut b = gui::Button::new(label);
    b.variant = variant(tone);
    b.small = true;
    ui.add(b)
}
pub fn small_no_shrink(ui: &mut Ui, label: &str, tone: Tone) -> Response {
    let mut b = gui::Button::new(label);
    b.variant = variant(tone);
    b.small = true;
    b.no_shrink = true;
    ui.add(b)
}
pub fn block(ui: &mut Ui, label: &str, tone: Tone) -> Response {
    let mut b = gui::Button::new(label);
    b.variant = variant(tone);
    b.full = true;
    ui.add(b)
}
pub fn primary(ui: &mut Ui, label: &str) -> Response {
    button(ui, label, Tone::Primary)
}
pub fn secondary(ui: &mut Ui, label: &str) -> Response {
    button(ui, label, Tone::Secondary)
}
pub fn danger(ui: &mut Ui, label: &str) -> Response {
    button(ui, label, Tone::Danger)
}
pub fn add_button(ui: &mut Ui, label: &str) -> Response {
    add_button_enabled(ui, label, true)
}
pub fn add_button_enabled(ui: &mut Ui, label: &str, enabled: bool) -> Response {
    ui.footer(|ui| {
        let id = ui.id().with(("add", label));
        let response = ui.native.key(id, |native| {
            native
                .button(label)
                .icon(crate::toolkit::IconName::Plus)
                .primary()
                .disabled(!enabled)
                .response()
        });
        Response::new(response, ui.ctx())
    })
}
pub fn add_menu_enabled(
    ui: &mut Ui,
    label: &str,
    enabled: bool,
    body: impl FnOnce(&mut Ui),
) -> Response {
    let r = add_button_enabled(ui, label, enabled);
    if enabled {
        popup_upward(ui, &r, body);
    }
    r
}
pub fn menu(ui: &mut Ui, label: &str, tone: Tone, body: impl FnOnce(&mut Ui)) -> Response {
    let r = button(ui, label, tone);
    popup(ui, &r, body);
    r
}
pub fn popover(ui: &mut Ui, r: &Response, width: f32, body: impl FnOnce(&mut Ui)) {
    let ctx = ui.ctx().clone();
    let id = ui.id().with(r.id);
    let width = width.min((ui.native.window_size().0 - 24.0).max(0.0));
    ui.native
        .popover(&r.native)
        .w(width)
        .align(crate::toolkit::Align::End)
        .children(|native| body(&mut Ui { native, ctx, id }));
}
fn popup(ui: &mut Ui, r: &Response, body: impl FnOnce(&mut Ui)) {
    let ctx = ui.ctx().clone();
    let id = ui.id().with(r.id);
    let max_height = (ui.native.window_size().1 - 96.0).clamp(140.0, 340.0);
    ui.native
        .dropdown_menu(&r.native)
        .w(272)
        .children(|native| {
            native
                .scroll()
                .w_fill()
                .max_h(max_height)
                .gap(2)
                .children(|native| body(&mut Ui { native, ctx, id }));
        });
}
fn popup_upward(ui: &mut Ui, r: &Response, body: impl FnOnce(&mut Ui)) {
    let ctx = ui.ctx().clone();
    let id = ui.id().with(r.id);
    let max_height = (r.native.rect().y - 28.0)
        .max(180.0)
        .min((ui.native.window_size().1 - 96.0).clamp(160.0, 360.0));
    ui.native
        .dropdown_menu(&r.native)
        .w(264)
        .align(crate::toolkit::Align::End)
        .upward()
        .children(|native| {
            native
                .scroll()
                .w_fill()
                .max_h(max_height)
                .gap(2)
                .children(|native| body(&mut Ui { native, ctx, id }));
        });
}
pub fn menu_choice(ui: &mut Ui, label: &str, enabled: bool) -> Response {
    Response::new(
        ui.native.menu_item(label).disabled(!enabled).response(),
        ui.ctx(),
    )
}
pub fn menu_item(ui: &mut Ui, label: &str, enabled: bool) -> bool {
    menu_choice(ui, label, enabled).clicked()
}
pub fn remove_button(ui: &mut Ui, label: &str) -> Response {
    Response::new(
        ui.native
            .button(label)
            .icon(crate::toolkit::IconName::Trash)
            .danger()
            .small()
            .response(),
        ui.ctx(),
    )
}
pub fn combo(id: impl Hash) -> gui::ComboBox {
    gui::ComboBox::from_id_salt(id)
}
pub fn input<T>(widget: T) -> T {
    widget
}

pub fn grid<R>(ui: &mut Ui, id: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    ui.push_id(id, body).inner
}
pub fn field<R>(ui: &mut Ui, label: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    field_modified(ui, label, false, body)
}
pub(crate) fn field_label(ui: &Ui) -> Option<crate::toolkit::Response> {
    ui.data(|d| d.get_temp::<crate::toolkit::Response>(Id::new("field-label")))
}
pub fn field_modified<R>(
    ui: &mut Ui,
    label: &str,
    modified: bool,
    body: impl FnOnce(&mut Ui) -> R,
) -> R {
    let avail = ui.available_width();
    let stacked = avail < 340.0;
    let label_width = if avail < 430.0 {
        112.0
    } else if avail < 460.0 {
        136.0
    } else {
        168.0
    };
    let style = if stacked {
        crate::toolkit::Style::column().gap(6)
    } else {
        crate::toolkit::Style::row()
            .min_h(CONTROL_HEIGHT)
            .gap(12)
            .items_center()
    };
    ui.container(style.w_fill(), false, |ui| {
        let theme = ui.native.theme();
        let color = if modified {
            theme.accent
        } else {
            theme.foreground.alpha(0.84)
        };
        let label_response = {
            let text = ui
                .native
                .text(label)
                .text_size(13)
                .text_color(color)
                .when(modified, |t| t.font_semibold())
                .truncate();
            let response = if !stacked {
                text.w(label_width).response()
            } else {
                text.w_fill().response()
            };
            if label.chars().count() > 9 {
                ui.native.tooltip(&response, label);
            }
            response
        };
        let previous = field_label(ui);
        ui.data_mut(|d| d.insert_temp(Id::new("field-label"), label_response));
        let result = ui
            .container(
                crate::toolkit::Style::column().w_fill().min_w(0).gap(8),
                false,
                |ui| ui.push_id(label, body).inner,
            )
            .inner;
        ui.data_mut(|d| {
            d.remove::<crate::toolkit::Response>(Id::new("field-label"));
            if let Some(previous) = previous {
                d.insert_temp(Id::new("field-label"), previous);
            }
        });
        result
    })
    .inner
}
pub const FORM_INPUT_WIDTH: f32 = 184.0;
pub const FORM_SELECT_WIDTH: f32 = 312.0;
pub fn text(ui: &mut Ui, label: &str, value: &mut String) {
    field(ui, label, |ui| {
        ui.native.text_input(value).w_fill().max_w(FORM_SELECT_WIDTH);
    });
}
pub fn unit_text_px(text: &str) -> f32 {
    text.chars()
        .map(|ch| if ch.is_ascii() { 9.6 } else { 15.0 })
        .sum()
}

pub fn control_text_width(text: &str) -> f32 {
    unit_text_px(text) + 58.0
}

pub fn unit_combo_width(units: &[(&str, f64)]) -> f32 {
    let max_text = units
        .iter()
        .map(|(name, _)| unit_text_px(name))
        .fold(0.0_f32, f32::max);
    (max_text + 44.0).clamp(84.0, 164.0)
}

pub fn value<T: crate::toolkit::Num>(
    ui: &mut Ui,
    value: &mut T,
    step: f64,
    unit: &str,
) -> Response {
    ui.horizontal(|ui| {
        let response = ui.add_sized(
            [FORM_INPUT_WIDTH, CONTROL_HEIGHT],
            gui::DragValue::new(value).speed(step).max_decimals(10),
        );
        if !unit.is_empty() {
            let width = (unit_text_px(unit) + 10.0).max(56.0);
            ui.native.text(unit).text_size(12).muted().w(width);
        }
        response
    })
    .inner
}
pub fn integer(ui: &mut Ui, label: &str, value: &mut u32, unit: &str) {
    field(ui, label, |ui| self::value(ui, value, 1.0, unit));
}
pub fn readonly_unit(ui: &mut Ui, label: &str, value: impl Into<String>, unit: &str) {
    field(ui, label, |ui| {
        ui.horizontal(|ui| {
            ui.native
                .text_input(&mut value.into())
                .read_only()
                .w(FORM_INPUT_WIDTH)
                .aria_label(label);
            if !unit.is_empty() {
                ui.native.text(unit).text_size(12).muted();
            }
        });
    });
}
pub fn jlink_probe(ui: &mut Ui, id: impl Hash, selected: &mut Option<u32>, probes: &[u32]) -> bool {
    let before = *selected;
    combo(id)
        .selected_text(
            selected
                .map(|v| format!("J-Link · {v}"))
                .unwrap_or_else(|| "选择 J-Link".into()),
        )
        .show_ui(ui, |ui| {
            for serial in probes {
                ui.selectable_value(selected, Some(*serial), format!("J-Link · {serial}"));
            }
        });
    *selected != before
}
pub fn segmented<T: Copy + PartialEq>(ui: &mut Ui, current: &mut T, options: &[(T, &str)]) -> bool {
    ui.native.tabs(current, options).changed()
}
pub fn segmented_fill<T: Copy + PartialEq>(
    ui: &mut Ui,
    current: &mut T,
    options: &[(T, &str)],
) -> bool {
    ui.native.tabs(current, options).fill().changed()
}
pub fn adaptive_segmented<T: Copy + PartialEq>(
    ui: &mut Ui,
    id: &str,
    current: &mut T,
    options: &[(T, &str)],
) -> bool {
    if ui.available_width()
        > options
            .iter()
            .map(|(_, s)| s.chars().count() as f32 * 12.0 + 24.0)
            .sum::<f32>()
    {
        return segmented(ui, current, options);
    }
    let before = *current;
    let selected = options
        .iter()
        .find(|(v, _)| v == current)
        .map_or("", |(_, s)| *s);
    combo(id).selected_text(selected).show_ui(ui, |ui| {
        for (v, s) in options {
            ui.selectable_value(current, *v, *s);
        }
    });
    *current != before
}
pub fn pill(ui: &mut Ui, text: &str, color: Color32) {
    ui.container(
        crate::toolkit::Style::row()
            .px(8)
            .py(2)
            .rounded(12)
            .bg(gui::color(tint(color, 24))),
        false,
        |ui| {
            ui.colored_label(color, text);
        },
    );
}
pub fn dot(ui: &mut Ui, color: Color32) {
    ui.colored_label(color, "●");
}
pub fn left_button(ui: &mut Ui, label: &str, tone: Tone) -> Response {
    let mut b = gui::Button::new(label);
    b.variant = variant(tone);
    b.left = true;
    ui.add(b)
}
pub fn nav_item(
    ui: &mut Ui,
    label: &str,
    selected: bool,
    badge: usize,
    icon: crate::toolkit::IconName,
) -> Response {
    let mut current = selected;
    let response = ui
        .native
        .sidebar_item(&mut current, true, label)
        .h(30)
        .text_size(13)
        .icon(icon)
        .when(badge > 0, |item| item.badge(badge))
        .response();
    Response::new(response, ui.ctx())
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToolbarRegion {
    Controls,
    Actions,
}
pub fn toolbar(ui: &mut Ui, min_width: f32, mut body: impl FnMut(&mut Ui, ToolbarRegion)) {
    if ui.available_width() < min_width {
        ui.horizontal_wrapped(|ui| body(ui, ToolbarRegion::Controls));
        ui.horizontal_actions(|ui| body(ui, ToolbarRegion::Actions));
    } else {
        ui.horizontal_wrapped(|ui| {
            body(ui, ToolbarRegion::Controls);
            ui.native.spacer();
            body(ui, ToolbarRegion::Actions);
        });
    }
}
pub fn card<R>(ui: &mut Ui, title: &str, help: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    card_with_actions(ui, title, help, |_| {}, body)
}
pub fn card_with_actions<R>(
    ui: &mut Ui,
    title: &str,
    help: &str,
    actions: impl FnOnce(&mut Ui),
    body: impl FnOnce(&mut Ui) -> R,
) -> R {
    let ctx = ui.ctx().clone();
    let id = ui.id();
    let theme = ui.native.theme();
    ui.native
        .container(
            crate::toolkit::Style::column()
                .w_fill()
                .p(14)
                .gap(10)
                .bg(theme.surface)
                .border(1, theme.border)
                .rounded(8),
        )
        .children(|native| {
            let ui = &mut Ui { native, ctx, id };
            let stacked = ui.available_width() < 520.0;
            let header = if stacked {
                crate::toolkit::Style::column()
            } else {
                crate::toolkit::Style::row().items_center()
            };
            ui.container(header.w_fill().gap(10), false, |ui| {
                ui.container(crate::toolkit::Style::column().w_fill(), false, |ui| {
                    let r = ui.heading(title);
                    if !help.is_empty() {
                        ui.tooltip(&r, help);
                    }
                });
                ui.container(
                    crate::toolkit::Style::row()
                        .gap(8)
                        .items_center()
                        .justify_end()
                        .flex_wrap(),
                    false,
                    actions,
                );
            });
            body(ui)
        })
}
pub fn note(ui: &mut Ui, text: &str, c: Color32) {
    ui.container(
        crate::toolkit::Style::column()
            .w_fill()
            .p(12)
            .rounded(6)
            .bg(gui::color(tint(c, 18))),
        false,
        |ui| {
            ui.native
                .text(text)
                .w_fill()
                .text_color(gui::color(c))
                .selectable();
        },
    );
}

pub struct Disclosure {
    title: RichText,
    id: Id,
    default_open: bool,
    force: Option<bool>,
    indent: f32,
}
impl Disclosure {
    pub fn new(title: impl Into<RichText>) -> Self {
        let title = title.into();
        let id = Id::new(&title.text);
        Self {
            title,
            id,
            default_open: false,
            force: None,
            indent: 0.0,
        }
    }
    pub fn id_salt(mut self, id: impl Hash) -> Self {
        self.id = Id::new(id);
        self
    }
    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }
    pub fn open(mut self, open: Option<bool>) -> Self {
        self.force = open;
        self
    }
    pub fn body_indent(mut self, indent: f32) -> Self {
        self.indent = indent;
        self
    }
    pub fn show<R>(self, ui: &mut Ui, body: impl FnOnce(&mut Ui) -> R) {
        self.show_with_actions(ui, |_| {}, body);
    }
    pub fn show_with_actions<R>(
        self,
        ui: &mut Ui,
        actions: impl FnOnce(&mut Ui),
        body: impl FnOnce(&mut Ui) -> R,
    ) {
        let id = ui.id().with(("disclosure", self.id));
        let ctx = ui.ctx().clone();
        let ctx_actions = ctx.clone();
        ui.native.key(id, |native| {
            native
                .collapsible(self.title.text)
                .default_open(self.default_open)
                .open(self.force)
                .body_indent(self.indent)
                .text_size(self.title.size.unwrap_or(14.0))
                .children_with_actions(
                    |native| {
                        actions(&mut Ui {
                            native,
                            ctx: ctx_actions,
                            id,
                        });
                    },
                    |native| body(&mut Ui { native, ctx, id }),
                );
        });
    }
}
pub fn removable_section(
    ui: &mut Ui,
    id: impl Hash,
    title: &str,
    font_size: f32,
    remove: &mut bool,
    body: impl FnOnce(&mut Ui, bool),
) {
    removable_section_with_actions(ui, id, title, font_size, false, remove, |_| {}, body);
}
pub fn removable_section_sized(
    ui: &mut Ui,
    id: impl Hash,
    title: &str,
    font_size: f32,
    fill_height: bool,
    remove: &mut bool,
    body: impl FnOnce(&mut Ui, bool),
) {
    removable_section_with_actions(ui, id, title, font_size, fill_height, remove, |_| {}, body);
}
pub fn removable_section_with_actions(
    ui: &mut Ui,
    id: impl Hash,
    title: &str,
    font_size: f32,
    fill_height: bool,
    remove: &mut bool,
    actions: impl FnOnce(&mut Ui),
    body: impl FnOnce(&mut Ui, bool),
) {
    let anchor = outline_entry(ui, &id, title);
    let id = Id::new(id);
    let key = ui.id().with(("remove-section", id));
    let targeted = outline_targeted(ui, anchor);
    let removed = std::cell::Cell::new(false);
    let t = ui.native.theme();
    let mut card_style = crate::toolkit::Style::column()
        .w_fill()
        .p(14)
        .gap(10)
        .bg(t.surface)
        .border(1, t.border)
        .rounded(8);
    if fill_height {
        card_style = card_style.h_fill();
    }
    ui.container(card_style, false, |ui| {
        let ctx = ui.ctx().clone();
        let ctx_actions = ctx.clone();
        ui.native.key(key, |native| {
            native
                .collapsible(title)
                .default_open(true)
                .open(targeted.then_some(true))
                .body_indent(0.0)
                .text_size(font_size)
                .children_with_actions(
                    |native| {
                        actions(&mut Ui {
                            native,
                            ctx: ctx_actions,
                            id: key,
                        });
                        removed.set(
                            native
                                .button("移除")
                                .icon(crate::toolkit::IconName::Trash)
                                .danger()
                                .small()
                                .clicked(),
                        );
                    },
                    |native| {
                        let ui = &mut Ui {
                            native,
                            ctx,
                            id: key,
                        };
                        outline_children(ui, anchor, |ui| body(ui, removed.get()));
                    },
                );
        });
    });
    *remove = removed.get();
}
pub(crate) fn search(
    ui: &mut Ui,
    id: impl Hash,
    search: &mut crate::search::Search,
    hint: &str,
) -> Response {
    ui.push_id(id, |ui| {
        let response = ui.add(gui::TextEdit::singleline(&mut search.query.text).hint_text(hint));
        ui.horizontal(|ui| {
            ui.checkbox(&mut search.query.case_sensitive, "Aa");
            ui.checkbox(&mut search.query.whole_word, "全词");
            ui.checkbox(&mut search.query.regex, "正则");
        });
        search.prepare();
        if let Some(error) = search.error() {
            ui.colored_label(crate::theme::error(ui.ctx()), error);
        }
        response
    })
    .inner
}
pub(crate) fn info(ui: &mut Ui, text: &str) {
    ui.native
        .button("说明")
        .icon(crate::toolkit::IconName::Info)
        .icon_only()
        .ghost()
        .small()
        .tooltip(text);
}

pub fn dialog(
    ui: &mut Ui,
    key: impl Hash,
    title: &str,
    width: f32,
    body: impl FnOnce(&mut Ui),
) -> bool {
    let id = Id::new(key);
    let mut close = false;
    let dismissed = dialog_frame(ui, id, title, width, |ui| {
        body(ui);
        ui.separator();
        ui.horizontal_actions(|ui| {
            close = secondary(ui, "关闭").clicked();
        });
    });
    if close {
        ui.native.close_dialog(id);
        ui.data_mut(|d| d.remove::<bool>(id.with("dialog-open")));
    }
    close || dismissed
}

pub fn dialog_with_actions(
    ui: &mut Ui,
    key: impl Hash,
    title: &str,
    width: f32,
    body: impl FnOnce(&mut Ui),
    actions: impl FnOnce(&mut Ui),
) -> bool {
    dialog_frame(ui, Id::new(key), title, width, |ui| {
        body(ui);
        ui.separator();
        ui.container(
            crate::toolkit::Style::row()
                .w_fill()
                .gap(8)
                .items_center()
                .justify_end(),
            false,
            actions,
        );
    })
}

fn dialog_frame(ui: &mut Ui, id: Id, title: &str, width: f32, body: impl FnOnce(&mut Ui)) -> bool {
    let state = id.with("dialog-open");
    let was_open = ui.data(|d| d.get_temp::<bool>(state)).unwrap_or(false);
    if was_open && !ui.native.is_dialog_open(id) {
        ui.data_mut(|d| d.remove::<bool>(state));
        return true;
    }
    if !was_open {
        ui.native.open_dialog(id);
        ui.data_mut(|d| d.insert_temp(state, true));
    }
    let ctx = ui.ctx().clone();
    ui.native
        .dialog(id)
        .title(title)
        .w(width)
        .children(|native| {
            let mut ui = Ui { native, ctx, id };
            ui.container(
                crate::toolkit::Style::column().w_fill().gap(16),
                false,
                body,
            );
        });
    false
}

pub fn close_dialog(ui: &mut Ui, key: impl Hash) {
    let id = Id::new(key);
    ui.native.close_dialog(id);
    ui.data_mut(|d| d.remove::<bool>(id.with("dialog-open")));
}
