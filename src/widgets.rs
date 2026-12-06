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
fn variant(tone: Tone) -> rtui::ButtonVariant {
    match tone {
        Tone::Primary => rtui::ButtonVariant::Primary,
        Tone::Secondary => rtui::ButtonVariant::Outline,
        Tone::Ghost => rtui::ButtonVariant::Ghost,
        Tone::Danger => rtui::ButtonVariant::Danger,
    }
}
pub fn button(ui: &mut Ui, label: &str, tone: Tone) -> Response {
    let mut b = gui::Button::new(label);
    b.variant = variant(tone);
    ui.add(b)
}
pub fn action(ui: &mut Ui, icon: rtui::IconName, label: &str, tone: Tone) -> Response {
    let mut b = gui::Button::new(label).icon(icon);
    b.variant = variant(tone);
    ui.add(b)
}
pub fn icon_action(ui: &mut Ui, icon: rtui::IconName, label: &str, tone: Tone) -> Response {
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
pub fn icon_menu(ui: &mut Ui, icon: rtui::IconName, label: &str, body: impl FnOnce(&mut Ui)) {
    let response = icon_action(ui, icon, label, Tone::Ghost);
    popup(ui, &response, body);
}
pub fn action_menu(
    ui: &mut Ui,
    icon: rtui::IconName,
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
pub fn add_button(ui: &mut Ui, label: &str) -> Response {
    ui.footer(|ui| {
        let id = ui.id().with(("add", label));
        let response = ui.native.key(id, |native| {
            native.button(label).icon(rtui::IconName::Plus).primary().response()
        });
        Response::new(response, ui.ctx())
    })
}
pub fn add_menu(ui: &mut Ui, label: &str, body: impl FnOnce(&mut Ui)) -> Response {
    let r = add_button(ui, label);
    popup(ui, &r, body);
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
        .align(rtui::Align::End)
        .children(|native| body(&mut Ui { native, ctx, id }));
}
fn popup(ui: &mut Ui, r: &Response, body: impl FnOnce(&mut Ui)) {
    let ctx = ui.ctx().clone();
    let id = ui.id().with(r.id);
    let max_height = (ui.native.window_size().1 - 48.0).max(100.0);
    ui.native
        .dropdown_menu(&r.native)
        .w(256)
        .children(|native| {
            native
                .scroll()
                .w_fill()
                .max_h(max_height)
                .gap(0)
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
            .icon(rtui::IconName::Trash)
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
pub(crate) fn field_label(ui: &Ui) -> Option<rtui::Response> {
    ui.data(|d| d.get_temp::<rtui::Response>(Id::new("field-label")))
}
pub fn field_modified<R>(
    ui: &mut Ui,
    label: &str,
    modified: bool,
    body: impl FnOnce(&mut Ui) -> R,
) -> R {
    let stacked = ui.available_width() < 400.0;
    let style = if stacked {
        rtui::Style::column().gap(6)
    } else {
        rtui::Style::row().gap(12).items_center()
    };
    ui.container(style.w_fill(), false, |ui| {
        let color = if modified {
            ui.native.theme().accent
        } else {
            ui.native.theme().muted_foreground
        };
        let label_response = {
            let text = ui.native.text(label).text_size(13).text_color(color);
            if !stacked {
                text.w(132).response()
            } else {
                text.response()
            }
        };
        let previous = field_label(ui);
        ui.data_mut(|d| d.insert_temp(Id::new("field-label"), label_response));
        let result = ui
            .container(
                rtui::Style::column().w_fill().max_w(520).gap(8),
                false,
                |ui| ui.push_id(label, body).inner,
            )
            .inner;
        ui.data_mut(|d| {
            d.remove::<rtui::Response>(Id::new("field-label"));
            if let Some(previous) = previous {
                d.insert_temp(Id::new("field-label"), previous);
            }
        });
        result
    })
    .inner
}
pub fn text(ui: &mut Ui, label: &str, value: &mut String) {
    field(ui, label, |ui| {
        ui.native.text_input(value).w_fill();
    });
}
pub fn value<T: rtui::Num>(ui: &mut Ui, value: &mut T, step: f64, unit: &str) -> Response {
    ui.horizontal(|ui| {
        let response = ui.add(gui::DragValue::new(value).speed(step).max_decimals(10));
        if !unit.is_empty() {
            ui.native.text(unit).muted().w(65);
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
            ui.native.text_input(&mut value.into()).read_only().w_fill().aria_label(label);
            if !unit.is_empty() {
                ui.native.text(unit).muted().w(76);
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
        rtui::Style::row()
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
    icon: rtui::IconName,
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
            rtui::Style::column()
                .w_fill()
                .p(16)
                .gap(14)
                .bg(theme.surface)
                .border(1, theme.border)
                .rounded(8),
        )
        .children(|native| {
            let ui = &mut Ui { native, ctx, id };
            let stacked = ui.available_width() < 520.0;
            let header = if stacked {
                rtui::Style::column()
            } else {
                rtui::Style::row().items_center()
            };
            ui.container(header.w_fill().gap(8), false, |ui| {
                ui.container(rtui::Style::column().w_fill(), false, |ui| {
                    let r = ui.heading(title);
                    if !help.is_empty() {
                        ui.tooltip(&r, help);
                    }
                });
                ui.container(rtui::Style::row().gap(8).items_center().flex_wrap(), false, actions);
            });
            body(ui)
        })
}
pub fn note(ui: &mut Ui, text: &str, c: Color32) {
    ui.container(
        rtui::Style::column()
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
        let id = ui.id().with(("disclosure", self.id));
        let ctx = ui.ctx().clone();
        ui.native.key(id, |native| {
            native
                .collapsible(self.title.text)
                .default_open(self.default_open)
                .open(self.force)
                .body_indent(self.indent)
                .text_size(self.title.size.unwrap_or(14.0))
                .children(|native| body(&mut Ui { native, ctx, id }));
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
    let anchor = outline_entry(ui, &id, title);
    let id = Id::new(id);
    let key = ui.id().with(("remove-section", id));
    let targeted = outline_targeted(ui, anchor);
    let removed = std::cell::Cell::new(false);
    let t = ui.native.theme();
    ui.container(
        rtui::Style::column()
            .w_fill()
            .p(14)
            .gap(10)
            .bg(t.surface)
            .border(1, t.border)
            .rounded(8),
        false,
        |ui| {
            let ctx = ui.ctx().clone();
            ui.native.key(key, |native| {
                native
                    .collapsible(title)
                    .default_open(true)
                    .open(targeted.then_some(true))
                    .body_indent(0.0)
                    .text_size(font_size)
                    .children_with_actions(
                        |native| {
                            removed.set(
                                native
                                    .button("移除")
                                    .icon(rtui::IconName::Trash)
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
        },
    );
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
        .icon(rtui::IconName::Info)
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
            rtui::Style::row()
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
            ui.container(rtui::Style::column().w_fill().gap(16), false, body);
        });
    false
}

pub fn close_dialog(ui: &mut Ui, key: impl Hash) {
    let id = Id::new(key);
    ui.native.close_dialog(id);
    ui.data_mut(|d| d.remove::<bool>(id.with("dialog-open")));
}
