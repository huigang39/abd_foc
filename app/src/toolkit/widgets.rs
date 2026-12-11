use crate::toolkit::model::*;
use std::{fmt::Display, hash::Hash, ops::RangeInclusive, time::Duration};

pub struct Ui<'a> {
    pub(crate) state: &'a mut State,
    parent: Option<usize>,
    path: u64,
    counter: u64,
    disabled: bool,
    footer: Option<usize>,
}
impl<'a> Ui<'a> {
    pub(crate) fn root(state: &'a mut State) -> Self {
        Self {
            state,
            parent: None,
            path: 1,
            counter: 0,
            disabled: false,
            footer: None,
        }
    }
    fn add(&mut self, kind: Kind) -> usize {
        let id = hash((self.path, self.counter));
        self.counter += 1;
        let mut n = Node::new(id, kind);
        n.disabled = self.disabled;
        n.font_size = self.state.theme.font_size;
        let index = self.state.nodes.len();
        self.state.nodes.push(n);
        if let Some(parent) = self.parent {
            self.state.nodes[parent].children.push(index)
        } else {
            self.state.roots.push(index)
        }
        index
    }
    fn widget(&mut self, kind: Kind, text: impl Display) -> Widget<'_, 'a, 'static> {
        let i = self.add(kind);
        let text = text.to_string();
        self.state.nodes[i].text = text.clone();
        self.state.nodes[i].label = text;
        Widget {
            ui: self,
            index: i,
            binding: None,
            finished: false,
            decimals: 6,
            trim: false,
            range: None,
        }
    }
    pub fn theme(&self) -> Theme {
        self.state.theme
    }
    pub fn set_appearance(&mut self, appearance: Appearance) {
        self.state.appearance = appearance;
        self.state.theme = if appearance == Appearance::Dark
            || (appearance == Appearance::System && self.state.system_dark)
        {
            self.state.themes.1
        } else {
            self.state.themes.0
        };
    }
    pub fn waker(&self) -> Waker {
        self.state.waker.clone()
    }
    pub fn input(&self) -> &Input {
        &self.state.input
    }
    pub fn pointer(&self) -> Option<(f32, f32)> {
        self.state.input.pointer
    }
    pub fn elapsed(&self) -> Duration {
        self.state.start.elapsed()
    }
    pub fn window_size(&self) -> (f32, f32) {
        self.state.size
    }
    pub fn is_visible(&self) -> bool {
        self.parent
            .and_then(|i| self.state.visible.get(&self.state.nodes[i].id))
            .copied()
            .unwrap_or(true)
    }
    pub fn animate(&mut self, key: impl Hash, target: f32) -> f32 {
        self.state
            .animate(hash((self.path, key)), target, self.state.theme.motion)
    }
    pub fn available_width(&self) -> f32 {
        self.available(true)
    }
    pub fn available_height(&self) -> f32 {
        self.available(false)
    }
    fn available(&self, width: bool) -> f32 {
        let Some(index) = self.parent else {
            return if width {
                self.state.size.0
            } else {
                self.state.size.1
            };
        };
        let node = &self.state.nodes[index];
        let s = &node.style;
        let value = if width { s.width } else { s.height };
        let padding = if width {
            s.padding.left + s.padding.right
        } else {
            s.padding.top + s.padding.bottom
        };
        let old = self.state.rects.get(&node.id);
        let size = match value {
            Sizing::Fixed(v) => v,
            _ => old
                .map(|r| if width { r.w } else { r.h })
                .filter(|v| *v > 1.)
                .unwrap_or(if width {
                    self.state.size.0
                } else {
                    self.state.size.1
                }),
        };
        let max = if width { s.max_width } else { s.max_height };
        (max.map_or(size, |m| m.min(size)) - padding - s.border_width * 2.).max(0.)
    }
    pub fn layout_direction(&self) -> Direction {
        self.parent
            .map_or(Direction::Column, |p| self.state.nodes[p].style.direction)
    }
    pub fn key<R>(&mut self, key: impl Hash, f: impl FnOnce(&mut Ui<'a>) -> R) -> R {
        let old = (self.path, self.counter);
        self.path = hash((self.path, hash(key)));
        self.counter = 0;
        let result = f(self);
        (self.path, self.counter) = old;
        result
    }
    pub fn container(&mut self, style: Style) -> Container<'_, 'a> {
        let i = self.add(Kind::Container);
        self.state.nodes[i].style = style;
        Container { ui: self, index: i }
    }
    pub fn row(&mut self) -> Container<'_, 'a> {
        self.container(Style::row())
    }
    pub fn column(&mut self) -> Container<'_, 'a> {
        self.container(Style::column())
    }
    pub fn stack(&mut self) -> Container<'_, 'a> {
        self.container(Style {
            direction: Direction::Stack,
            ..Style::default()
        })
    }
    pub fn scroll(&mut self) -> Container<'_, 'a> {
        self.container(Style {
            scroll: true,
            ..Style::column().w_fill()
        })
    }
    pub fn scroll_x(&mut self) -> Container<'_, 'a> {
        self.container(Style {
            scroll_x: true,
            ..Style::row().w_fill()
        })
    }
    pub fn scroll_with_footer<R>(
        &mut self,
        footer_style: Style,
        f: impl FnOnce(&mut Ui<'_>) -> R,
    ) -> R {
        self.container(Style::column().fill().gap(10))
            .children(|ui| {
                let content = ui.add(Kind::Container);
                ui.state.nodes[content].style = Style {
                    scroll: true,
                    ..Style::column().fill().gap(10)
                };
                let footer = ui.add(Kind::Container);
                ui.state.nodes[footer].style = footer_style;
                let path = ui.state.nodes[content].id;
                let result = f(&mut Ui {
                    state: ui.state,
                    parent: Some(content),
                    path,
                    counter: 0,
                    disabled: ui.disabled,
                    footer: Some(footer),
                });
                if ui.state.nodes[footer].children.is_empty()
                    && let Some(parent) = ui.parent {
                        ui.state.nodes[parent]
                            .children
                            .retain(|&child| child != footer);
                    }
                result
            })
    }
    pub fn footer<R>(&mut self, f: impl FnOnce(&mut Ui<'_>) -> R) -> R {
        let parent = self.parent;
        if let Some(footer) = self.footer {
            self.parent = Some(footer);
        }
        let result = self.key("page-footer", f);
        self.parent = parent;
        result
    }
    pub fn grid_cols(&mut self, n: u32) -> Container<'_, 'a> {
        self.container(Style {
            direction: Direction::Grid,
            columns: n as usize,
            ..Style::default()
        })
    }
    pub fn grid(&mut self, min: impl Into<f64>) -> Container<'_, 'a> {
        let n = (self.available_width() / (min.into() as f32 + 8.))
            .floor()
            .max(1.) as u32;
        self.grid_cols(n)
    }
    pub fn spacer(&mut self) {
        let style = if self.layout_direction() == Direction::Row {
            Style::default().w_fill()
        } else {
            Style::default().h_fill()
        };
        self.container(style);
    }
    pub fn separator(&mut self) {
        let t = self.theme();
        self.container(Style::default().w_fill().h(1).bg(t.border));
    }
    pub fn text(&mut self, text: impl Display) -> Widget<'_, 'a, 'static> {
        self.widget(Kind::Text, text)
    }
    pub fn heading(&mut self, text: impl Display) -> Widget<'_, 'a, 'static> {
        let size = self.theme().font_size_heading;
        self.text(text).text_size(size).font_semibold()
    }
    pub fn icon(&mut self, icon: IconName) -> Widget<'_, 'a, 'static> {
        let mut w = self.widget(Kind::Icon, "");
        w.node().icon = Some(icon);
        w.size(16)
    }
    pub fn button(&mut self, text: impl Display) -> Widget<'_, 'a, 'static> {
        let h = self.theme().control_height;
        self.widget(Kind::Button, text).h(h)
    }
    pub fn menu_item(&mut self, text: impl Display) -> Widget<'_, 'a, 'static> {
        let h = self.theme().row_height;
        self.widget(Kind::MenuItem, text).h(h).w_fill()
    }
    pub fn menu_label(&mut self, text: impl Display) {
        self.text(text).muted().text_size(12).font_semibold();
    }
    pub fn menu_separator(&mut self) {
        self.separator();
    }
    pub fn sidebar_label(&mut self, text: impl Display) {
        self.text(text).muted().text_size(12).font_semibold();
    }
    pub fn checkbox<'v>(&mut self, value: &'v mut bool, text: impl Display) -> Widget<'_, 'a, 'v> {
        let selected = *value;
        let w = self.widget(Kind::Checkbox, text).h(24).selected(selected);
        w.bind(move |_, clicked, node, _, _| {
            let before = *value;
            if clicked {
                *value = !*value;
            }
            node.selected = *value;
            before != *value
        })
    }
    pub fn toggle<'v>(&mut self, value: &'v mut bool, text: impl Display) -> Widget<'_, 'a, 'v> {
        let selected = *value;
        self.widget(Kind::Switch, text)
            .h(28)
            .selected(selected)
            .bind(move |_, clicked, node, _, _| {
                let before = *value;
                if clicked {
                    *value = !*value;
                }
                node.selected = *value;
                before != *value
            })
    }
    pub fn radio<'v, T: PartialEq + Clone + 'v>(
        &mut self,
        value: &'v mut T,
        choice: T,
        text: impl Display,
    ) -> Widget<'_, 'a, 'v> {
        let selected = *value == choice;
        self.widget(Kind::Radio, text)
            .h(26)
            .selected(selected)
            .bind(move |_, clicked, node, _, _| {
                let changed = clicked && *value != choice;
                if clicked {
                    *value = choice.clone();
                }
                node.selected = *value == choice;
                changed
            })
    }
    pub fn sidebar_item<'v, T: PartialEq + Clone + 'v>(
        &mut self,
        value: &'v mut T,
        choice: T,
        text: impl Display,
    ) -> Widget<'_, 'a, 'v> {
        let selected = *value == choice;
        self.widget(Kind::Sidebar, text)
            .h(34)
            .w_fill()
            .selected(selected)
            .bind(move |_, clicked, node, _, _| {
                let changed = clicked && *value != choice;
                if clicked {
                    *value = choice.clone();
                }
                node.selected = *value == choice;
                changed
            })
    }
    pub fn text_input<'v>(&mut self, value: &'v mut String) -> Widget<'_, 'a, 'v> {
        let mut w = self.widget(Kind::Input, "").h(32).w(220);
        w.node().value = value.clone();
        w.bind(move |edit, _, node, _, _| {
            let before = value.clone();
            if let Some(edit) = edit {
                *value = edit.into();
            }
            node.value = value.clone();
            before != *value
        })
    }
    pub fn number_input<'v, T: Num>(
        &mut self,
        value: &'v mut T,
        range: RangeInclusive<T>,
    ) -> Widget<'_, 'a, 'v> {
        let mut w = self.widget(Kind::Input, "").h(32).w(120);
        w.node().mono = true;
        w.range = Some((range.start().to_f64(), range.end().to_f64()));
        w.bind(move |edit, _, node, decimals, range| {
            let before = *value;
            if let Some(v) = edit
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|v| v.is_finite())
            {
                let (min, max) = range.unwrap_or((-f64::MAX, f64::MAX));
                *value = T::from_f64(v.clamp(min, max));
            }
            node.value = format!("{:.*}", decimals, value.to_f64());
            if node.value.contains('.') {
                node.value = node
                    .value
                    .trim_end_matches('0')
                    .trim_end_matches('.')
                    .to_string();
            }
            before != *value
        })
    }
    pub fn slider<'v, T: Num>(
        &mut self,
        value: &'v mut T,
        range: RangeInclusive<T>,
    ) -> Widget<'_, 'a, 'v> {
        let mut widget = self.number_input(value, range);
        let range = widget.range;
        widget.node().kind = Kind::Slider;
        widget.node().range = range;
        widget.w(180)
    }
    pub fn value_slider<'v, T: Num>(
        &mut self,
        value: &'v mut T,
        range: RangeInclusive<T>,
        visual_range: RangeInclusive<f64>,
    ) -> Widget<'_, 'a, 'v> {
        let mut widget = self.number_input(value, range);
        let clamp = widget.range;
        let v_min = *visual_range.start();
        let v_max = (*visual_range.end()).max(v_min + 1e-9);
        widget.node().kind = Kind::ValueSlider;
        widget.node().range = clamp;
        widget.node().visual_range = Some((v_min, v_max));
        widget
    }
    pub fn tabs<T: Copy + PartialEq>(
        &mut self,
        value: &mut T,
        options: &[(T, &str)],
    ) -> Tabs<'_, 'a> {
        let mut indices = Vec::new();
        let before = *value;
        let theme = self.theme();
        let container = self.row().gap(3).p(3).rounded(6).bg(theme.muted);
        let parent = container.index;
        container.ui.state.nodes[parent].kind = Kind::TabList;
        container.children(|ui| {
            for (choice, label) in options {
                let mut w = ui
                    .button(label)
                    .small()
                    .selected(*value == *choice)
                    .variant(if *value == *choice {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Ghost
                    });
                w.node().kind = Kind::Tab;
                indices.push(w.index);
                if w.clicked() {
                    *value = *choice;
                }
            }
        });
        if let Some(index) = indices.iter().position(|&i| {
            self.state.events.focused == Some(self.state.nodes[i].id)
                || (self.state.events.focused == Some(self.state.nodes[parent].id)
                    && self.state.nodes[i].selected)
        }) {
            let next = if self.state.input.keys.remove(&Key::Right) {
                Some((index + 1) % options.len())
            } else if self.state.input.keys.remove(&Key::Left) {
                Some((index + options.len() - 1) % options.len())
            } else {
                None
            };
            if let Some(next) = next {
                *value = options[next].0;
                self.state.events.focused = Some(self.state.nodes[indices[next]].id);
            }
        }
        for (&i, (choice, _)) in indices.iter().zip(options) {
            let n = &mut self.state.nodes[i];
            n.selected = *value == *choice;
            n.variant = if n.selected {
                ButtonVariant::Primary
            } else {
                ButtonVariant::Ghost
            };
        }
        Tabs {
            ui: self,
            indices,
            changed: before != *value,
            parent,
        }
    }
    pub fn color_picker<'v>(&mut self, value: &'v mut Color) -> Widget<'_, 'a, 'v> {
        let text = format!(
            "#{:02X}{:02X}{:02X}",
            (value.r * 255.) as u8,
            (value.g * 255.) as u8,
            (value.b * 255.) as u8
        );
        let mut w = self.widget(Kind::Input, "").h(32).w(90);
        w.node().value = text;
        w.bind(move |edit, _, node, _, _| {
            let before = *value;
            if let Some(v) =
                edit.and_then(|s| u32::from_str_radix(s.trim_start_matches('#'), 16).ok())
            {
                *value = Color::hex(v);
            }
            node.value = format!(
                "#{:02X}{:02X}{:02X}",
                (value.r * 255.) as u8,
                (value.g * 255.) as u8,
                (value.b * 255.) as u8
            );
            before != *value
        })
    }
    pub fn canvas(&mut self, w: impl Into<Sizing>, h: impl Into<Sizing>) -> Canvas<'_, 'a> {
        let i = self.add(Kind::Canvas);
        self.state.nodes[i].style = Style::default().w(w).h(h);
        Canvas { ui: self, index: i }
    }
    pub fn request_repaint(&self) {
        self.state.waker.wake()
    }
    pub fn quit(&mut self) {
        self.state.quit = true
    }
    pub fn copy_text(&mut self, text: impl Display) {
        self.state.clipboard = Some(text.to_string());
    }
    pub fn set_fullscreen(&mut self, v: bool) {
        self.state.fullscreen = v;
    }
    pub fn set_cursor(&mut self, v: CursorIcon) {
        self.state.cursor = Some(v);
    }
    pub fn grab(&mut self, r: &Response) {
        if self.input().down && r.pressed() {
            self.state.grab = Some(r.id);
        }
    }
    pub fn grab_wheel(&mut self, response: &Response) {
        if let Some(node) = self.state.nodes.iter_mut().find(|n| n.id == response.id) {
            node.grab_wheel = true;
        }
    }
    pub fn key_pressed(&self, key: Key) -> bool {
        self.state.input.keys.contains(&key)
    }
    pub fn take_window_key(&mut self, key: Key) -> bool {
        let typing = self.state.typing;
        !typing
            && self.state.open_popups.is_empty()
            && self.state.dialogs.is_empty()
            && !self.state.input.repeated.contains(&key)
            && self.state.input.keys.remove(&key)
    }
    pub fn shortcut_pressed(&self, shortcut: Shortcut) -> bool {
        self.state.input.control && self.key_pressed(Key::Character(shortcut.key))
    }
    pub fn highlight(&mut self, r: &Response, c: Color) {
        if let Some(n) = self.state.nodes.iter_mut().find(|n| n.id == r.id) {
            n.color = Some(c);
        }
    }
    pub fn mark_invalid(&mut self, r: &Response) {
        let Some(root) = self.state.nodes.iter().position(|n| n.id == r.id) else {
            return;
        };
        let mut stack = vec![root];
        while let Some(idx) = stack.pop() {
            self.state.nodes[idx].invalid = true;
            let children = self.state.nodes[idx].children.clone();
            stack.extend(children);
        }
    }
    pub fn reveal(&mut self, r: &Response) {
        if let Some(id) = self
            .state
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.style.scroll)
            .filter(|(i, _)| contains_node(&self.state.nodes, *i, r.id))
            .map(|(_, n)| n.id)
            .next_back()
            && let Some(handle) = self.state.scrolls.get(&id) {
                let bounds = handle.bounds();
                let top = f32::from(bounds.origin.y);
                let bottom = top + f32::from(bounds.size.height);
                let delta = if r.rect.y < top {
                    top - r.rect.y
                } else if r.rect.y + r.rect.h > bottom {
                    bottom - r.rect.y - r.rect.h
                } else {
                    0.
                };
                if delta != 0. {
                    let mut offset = handle.offset();
                    offset.y += gpui::px(delta);
                    handle.set_offset(offset);
                    self.request_repaint();
                }
            }
    }
    pub fn tooltip(&mut self, r: &Response, text: impl Display) {
        if let Some(n) = self.state.nodes.iter_mut().find(|n| n.id == r.id) {
            n.tooltip = text.to_string();
        }
    }
    pub fn data_tooltip(
        &mut self,
        r: &Response,
        title: impl Display,
        values: Vec<(String, String, Color)>,
    ) {
        if let Some(n) = self.state.nodes.iter_mut().find(|n| n.id == r.id) {
            n.tooltip = title.to_string();
            n.tooltip_values = values;
        }
    }
    pub fn close_popover(&mut self) {
        self.state.open_popups.clear();
    }
    pub fn open_dialog(&mut self, id: impl Hash) {
        self.state.dialogs.insert(hash(id));
    }
    pub fn close_dialog(&mut self, id: impl Hash) {
        self.state.dialogs.remove(&hash(id));
    }
    pub fn is_dialog_open(&self, id: impl Hash) -> bool {
        self.state.dialogs.contains(&hash(id))
    }
    pub fn dialog(&mut self, id: impl Hash) -> Popup<'_, 'a> {
        let id = hash(id);
        let open = self.state.dialogs.contains(&id);
        Popup {
            ui: self,
            id,
            open,
            anchor: None,
            style: Style::column().w(500).p(20).gap(16),
            modal: true,
            close_on_click: false,
            upward: false,
            align: Align::Center,
            title: String::new(),
        }
    }
    pub fn popover(&mut self, r: &Response) -> Popup<'_, 'a> {
        self.popup(r, false)
    }
    pub fn dropdown_menu(&mut self, r: &Response) -> Popup<'_, 'a> {
        self.popup(r, true)
    }
    pub fn context_menu(&mut self, r: &Response) -> Popup<'_, 'a> {
        if r.hovered && self.input().secondary {
            let pos = self
                .input()
                .secondary_origin
                .or(self.input().pointer)
                .unwrap_or((r.rect.x, r.rect.y + r.rect.h));
            self.state.open_popups.clear();
            self.state.open_popups.insert(r.id);
            self.state.context_anchors.insert(r.id, pos);
        }
        let open = self.state.open_popups.contains(&r.id);
        let (ax, ay) = self
            .state
            .context_anchors
            .get(&r.id)
            .copied()
            .unwrap_or((r.rect.x, r.rect.y + r.rect.h));
        Popup {
            ui: self,
            id: r.id,
            open,
            anchor: Some(Rect::new(ax, ay - 4., 0., 0.)),
            style: Style::column().w(168).p(4).gap(2),
            modal: false,
            close_on_click: true,
            upward: false,
            align: Align::Start,
            title: String::new(),
        }
    }
    fn popup(&mut self, r: &Response, close_on_click: bool) -> Popup<'_, 'a> {
        if r.clicked
            && !self.state.open_popups.remove(&r.id) {
                if !self.parent.is_some_and(|p| self.state.nodes[p].popup) {
                    let nested = self
                        .state
                        .overlays
                        .iter()
                        .any(|&p| contains_node(&self.state.nodes, p, r.id));
                    if !nested {
                        self.state.open_popups.clear();
                    }
                }
                self.state.open_popups.insert(r.id);
            }
        let open = self.state.open_popups.contains(&r.id);
        Popup {
            ui: self,
            id: r.id,
            open,
            anchor: Some(r.rect),
            style: Style::column().w(256).p(4).gap(2),
            modal: false,
            close_on_click,
            upward: false,
            align: Align::Start,
            title: String::new(),
        }
    }
    pub fn overlay(&mut self, place: Place) -> Container<'_, 'a> {
        let c = self.container(Style::default());
        let id = c.index;
        c.ui.counter -= 1;
        c.ui.state.nodes[id].id = hash((c.ui.state.nodes[id].id, "overlay"));
        if let Some(p) = c.ui.parent {
            c.ui.state.nodes[p].children.retain(|i| *i != id)
        } else {
            c.ui.state.roots.retain(|i| *i != id)
        }
        c.ui.state.overlays.push(id);
        c.ui.state.nodes[id].overlay = Some(place);
        c
    }
    pub fn menu_bar(&mut self) -> Container<'_, 'a> {
        self.row().gap(2)
    }
    pub fn menu(&mut self, text: impl Display) -> Popup<'_, 'a> {
        let mut button = self.button(text).ghost();
        button.node().menu_bar = true;
        let r = button.response();
        self.dropdown_menu(&r)
    }
    pub fn collapsible(&mut self, title: impl Display) -> Disclosure<'_, 'a> {
        let id = hash((self.path, self.counter, "disclosure"));
        self.counter += 1;
        Disclosure {
            ui: self,
            id,
            title: title.to_string(),
            default: false,
            force: None,
            indent: 0.,
            font_size: 14.,
            compact: false,
        }
    }
    pub fn list(&mut self, count: usize) -> List<'_, 'a> {
        List {
            ui: self,
            count,
            row_height: 32.,
            height: 400.,
        }
    }
    pub fn select<'v, T: Clone + PartialEq>(
        &mut self,
        value: &'v mut T,
        choices: &'v [(T, String)],
    ) -> Select<'_, 'a, 'v, T> {
        Select {
            ui: self,
            value,
            choices,
            disabled: None,
            placeholder: "—",
            width: Sizing::Fill,
            search: true,
        }
    }
    pub fn combobox<'v, T: Clone + PartialEq>(
        &mut self,
        value: &'v mut T,
        choices: &'v [(T, String)],
    ) -> Select<'_, 'a, 'v, T> {
        Select {
            ui: self,
            value,
            choices,
            disabled: None,
            placeholder: "—",
            width: Sizing::Fill,
            search: true,
        }
    }
    pub fn resizable<'v>(&mut self, value: &'v mut f32) -> Resizable<'_, 'a, 'v> {
        Resizable {
            ui: self,
            value,
            vertical: false,
            min: 100.,
        }
    }
    pub fn vertical_resize_handle(&mut self, value: &mut f32, min: f32, max: f32) -> bool {
        let id = hash((self.path, self.counter, "v-resize-handle"));
        let max = max.max(min);
        let mut dragging = false;
        if let Some((origin, start)) = self.state.split_drag.get(&id).copied() {
            if self.state.input.down || self.state.input.released {
                dragging = true;
                if let Some(p) = self.pointer() {
                    *value = (start + (p.1 - origin.1)).clamp(min, max);
                }
                self.request_repaint();
            } else {
                self.state.split_drag.remove(&id);
            }
        }
        let r = self
            .canvas(Sizing::Fill, Sizing::Fixed(10.))
            .aria_label("向下拖拽调整高度")
            .cursor(CursorIcon::ResizeVertical)
            .paint(move |p| {
                let (w, h) = p.size();
                let active = dragging || p.response().hovered() || p.response().pressed();
                let color = if active {
                    p.theme().accent
                } else {
                    p.theme().border
                };
                if active {
                    p.rounded(Rect::new(0., 0., w, h), 4., color.alpha(0.10));
                }
                p.rounded(
                    Rect::new((w - 36.) * 0.5, (h - 3.5) * 0.5, 36., 3.5),
                    1.75,
                    color,
                );
            });
        if r.pressed()
            && self.input().pressed
            && let Some(p) = self.input().press_origin
        {
            self.state.split_drag.insert(id, (p, *value));
            self.grab(&r);
            dragging = true;
            if let Some(at) = self.pointer() {
                *value = (*value + (at.1 - p.1)).clamp(min, max);
            }
            self.request_repaint();
        }
        dragging
    }
}

type Binding<'v> =
    Box<dyn FnMut(Option<&str>, bool, &mut Node, usize, Option<(f64, f64)>) -> bool + 'v>;
pub struct Widget<'u, 'a, 'v> {
    ui: &'u mut Ui<'a>,
    index: usize,
    binding: Option<Binding<'v>>,
    finished: bool,
    decimals: usize,
    trim: bool,
    range: Option<(f64, f64)>,
}
impl<'u, 'a, 'v> Widget<'u, 'a, 'v> {
    fn node(&mut self) -> &mut Node {
        &mut self.ui.state.nodes[self.index]
    }
    fn bind<'n>(
        self,
        binding: impl FnMut(Option<&str>, bool, &mut Node, usize, Option<(f64, f64)>) -> bool + 'n,
    ) -> Widget<'u, 'a, 'n>
    where
        'v: 'n,
    {
        let mut widget: Widget<'u, 'a, 'n> = self;
        widget.binding = Some(Box::new(binding));
        widget
    }
    fn complete(&mut self) -> Response {
        let id = self.ui.state.nodes[self.index].id;
        let mut r = self.ui.state.response(id);
        if self.finished {
            return r;
        }
        self.finished = true;
        let n = &mut self.ui.state.nodes[self.index];
        if n.disabled {
            r.clicked = false;
            r.pressed = false;
            r.changed = false;
        }
        if let Some(binding) = &mut self.binding {
            let edit = if n.disabled {
                None
            } else {
                self.ui.state.events.changed.get(&id).map(String::as_str)
            };
            r.changed = binding(edit, r.clicked, n, self.decimals, self.range);
        }
        if r.clicked
            && matches!(n.kind, Kind::Button | Kind::MenuItem)
            && self.ui.state.overlays.iter().any(|&p| {
                self.ui.state.nodes[p].close_on_click && contains_node(&self.ui.state.nodes, p, id)
            })
        {
            self.ui.state.open_popups.clear();
        }
        r
    }
    pub fn response(mut self) -> Response {
        self.complete()
    }
    pub fn clicked(self) -> bool {
        self.response().clicked()
    }
    pub fn changed(self) -> bool {
        self.response().changed()
    }
    pub fn border(mut self, width: f32, color: Color) -> Self {
        self.node().style.border_width = width;
        self.node().style.border_color = Some(color);
        self
    }
    pub fn indicator(mut self, value: bool) -> Self {
        self.node().indicator = value;
        self
    }
    pub fn option(mut self) -> Self {
        self.node().option = true;
        self
    }
    pub fn expanded(mut self, value: bool) -> Self {
        self.node().expanded = Some(value);
        self
    }
    pub fn selected(mut self, v: bool) -> Self {
        self.node().selected = v;
        self
    }
    pub fn disabled(mut self, v: bool) -> Self {
        let parent = self.ui.disabled;
        self.node().disabled = v || parent;
        self
    }
    pub fn invalid(mut self, v: bool) -> Self {
        self.node().invalid = v;
        self
    }
    pub fn variant(mut self, v: ButtonVariant) -> Self {
        self.node().variant = v;
        self
    }
    pub fn outline(self) -> Self {
        self.variant(ButtonVariant::Outline)
    }
    pub fn ghost(self) -> Self {
        self.variant(ButtonVariant::Ghost)
    }
    pub fn danger(self) -> Self {
        self.variant(ButtonVariant::Danger)
    }
    pub fn primary(self) -> Self {
        self.variant(ButtonVariant::Primary)
    }
    pub fn success(self) -> Self {
        self.variant(ButtonVariant::Success)
    }
    pub fn read_only(self) -> Self {
        self.disabled(true)
    }
    pub fn idle_text(mut self, text: impl Into<String>) -> Self {
        self.node().idle_text = Some(text.into());
        self
    }
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.node().description = text.into();
        self
    }
    pub fn px(mut self, v: impl Into<f64>) -> Self {
        let v = v.into() as f32;
        self.node().style.padding.left = v;
        self.node().style.padding.right = v;
        self
    }
    pub fn commit_on_enter(mut self) -> Self {
        self.node().commit_on_enter = true;
        self
    }
    pub fn large(self) -> Self {
        self.h(40)
    }
    pub fn icon_only(mut self) -> Self {
        self.node().text.clear();
        if matches!(self.node().kind, Kind::Sidebar) {
            self.w_fill()
        } else {
            self.w(28)
        }
    }
    pub fn navigation(mut self) -> Self {
        self.node().navigation = true;
        self.ghost()
    }
    pub fn small(self) -> Self {
        self.h(28).text_size(12)
    }
    pub fn align_start(mut self) -> Self {
        self.node().align_left = true;
        self
    }
    pub fn icon_trailing(mut self) -> Self {
        self.node().trailing_icon = true;
        self
    }
    pub fn icon(mut self, v: IconName) -> Self {
        self.node().icon = Some(v);
        self
    }
    pub fn text_color(mut self, c: Color) -> Self {
        self.node().color = Some(c);
        self
    }
    pub fn text_size(mut self, v: impl Into<f64>) -> Self {
        self.node().font_size = v.into() as f32;
        self
    }
    pub fn muted(self) -> Self {
        let c = self.ui.theme().muted_foreground;
        self.text_color(c)
    }
    pub fn font_semibold(mut self) -> Self {
        self.node().bold = true;
        self
    }
    pub fn mono(mut self) -> Self {
        self.node().mono = true;
        self
    }
    pub fn truncate(mut self) -> Self {
        self.node().truncate = true;
        self
    }
    pub fn hoverable(self) -> Self {
        self
    }
    pub fn focusable(self) -> Self {
        self
    }
    pub fn selectable(self) -> Self {
        self
    }
    pub fn decorative(self) -> Self {
        self
    }
    pub fn w(mut self, v: impl Into<Sizing>) -> Self {
        self.node().style.width = v.into();
        self
    }
    pub fn h(mut self, v: impl Into<Sizing>) -> Self {
        self.node().style.height = v.into();
        self
    }
    pub fn w_fill(self) -> Self {
        self.w(Sizing::Fill)
    }
    pub fn max_w(mut self, v: impl Into<f64>) -> Self {
        self.node().style.max_width = Some(v.into() as f32);
        self
    }
    pub fn no_shrink(mut self) -> Self {
        self.node().style.no_shrink = true;
        self
    }
    pub fn size(self, v: impl Into<f64>) -> Self {
        let v = v.into() as f32;
        self.w(v).h(v)
    }
    pub fn aria_label(mut self, v: impl Display) -> Self {
        self.node().label = v.to_string();
        self
    }
    pub fn tooltip(mut self, v: impl Display) -> Self {
        self.node().tooltip = v.to_string();
        self
    }
    pub fn placeholder(mut self, v: impl Display) -> Self {
        self.node().placeholder = v.to_string();
        self
    }
    pub fn password(mut self) -> Self {
        self.node().password = true;
        self
    }
    pub fn multiline(mut self, rows: u32) -> Self {
        self.node().rows = rows;
        self.h((rows as f32 * 22.).max(32.))
    }
    pub fn decimals(mut self, n: usize) -> Self {
        self.decimals = n;
        self.node().decimals = n;
        self
    }
    pub fn trim_zeros(mut self) -> Self {
        self.trim = true;
        self
    }
    pub fn steppers_hidden(self) -> Self {
        self
    }
    pub fn step<T: Num>(mut self, step: T) -> Self {
        self.node().step = step.to_f64();
        self
    }
    pub fn badge(mut self, v: impl Display) -> Self {
        self.node().value = v.to_string();
        self
    }
    pub fn when(self, v: bool, f: impl FnOnce(Self) -> Self) -> Self {
        if v { f(self) } else { self }
    }
}
impl Drop for Widget<'_, '_, '_> {
    fn drop(&mut self) {
        self.complete();
    }
}

pub struct Container<'u, 'a> {
    ui: &'u mut Ui<'a>,
    index: usize,
}
macro_rules! container_style {($($method:ident),*)=>{$(pub fn $method(self,v:impl Into<f64>)->Self {let s=self.ui.state.nodes[self.index].style.clone();self.ui.state.nodes[self.index].style=s.$method(v);self})*};}
impl<'u, 'a> Container<'u, 'a> {
    pub fn interactive(self) -> Self {
        self.ui.state.nodes[self.index].interactive = true;
        self
    }
    container_style!(
        min_w, min_h, max_w, max_h, gap, gap_x, gap_y, p, px, py, pl, pr, pt, pb, rounded
    );
    pub fn style(self, style: Style) -> Self {
        self.ui.state.nodes[self.index].style = style;
        self
    }
    pub fn overflow_hidden(self) -> Self {
        self.ui.state.nodes[self.index].style.clip = true;
        self
    }
    pub fn w(self, v: impl Into<Sizing>) -> Self {
        self.ui.state.nodes[self.index].style.width = v.into();
        self
    }
    pub fn h(self, v: impl Into<Sizing>) -> Self {
        self.ui.state.nodes[self.index].style.height = v.into();
        self
    }
    pub fn w_fill(self) -> Self {
        self.w(Sizing::Fill)
    }
    pub fn h_fill(self) -> Self {
        self.h(Sizing::Fill)
    }
    pub fn fill(self) -> Self {
        self.w_fill().h_fill()
    }
    pub fn size(self, w: f32, h: f32) -> Self {
        self.w(w).h(h)
    }
    pub fn items_center(self) -> Self {
        self.ui.state.nodes[self.index].style.align = Align::Center;
        self
    }
    pub fn items_start(self) -> Self {
        self.ui.state.nodes[self.index].style.align = Align::Start;
        self
    }
    pub fn justify_end(self) -> Self {
        self.ui.state.nodes[self.index].style.justify = Align::End;
        self
    }
    pub fn justify_center(self) -> Self {
        self.ui.state.nodes[self.index].style.justify = Align::Center;
        self
    }
    pub fn bg(self, c: Color) -> Self {
        self.ui.state.nodes[self.index].style.background = Some(c);
        self
    }
    pub fn border(self, v: impl Into<f64>, c: Color) -> Self {
        let s = &mut self.ui.state.nodes[self.index].style;
        s.border_width = v.into() as f32;
        s.border_color = Some(c);
        self
    }
    pub fn disabled(self, v: bool) -> Self {
        self.ui.state.nodes[self.index].disabled = v || self.ui.disabled;
        self
    }
    pub fn follow_end(self, v: bool) -> Self {
        self.ui.state.nodes[self.index].follow = v;
        self
    }
    pub fn occlude(self) -> Self {
        self.ui.state.nodes[self.index].occlude = true;
        self
    }
    pub fn inline(self) -> Self {
        self
    }
    pub fn children<R>(self, f: impl FnOnce(&mut Ui<'_>) -> R) -> R {
        self.children_with_response(f).0
    }
    pub fn virtualized_children<R>(
        self,
        key: impl Hash,
        f: impl FnOnce(&mut Ui<'_>) -> R,
    ) -> (Option<R>, Response) {
        let id = self.ui.state.nodes[self.index].id;
        let signature = hash((
            key,
            self.ui.available_width().to_bits(),
            self.ui.state.size.0.to_bits(),
            self.ui.state.size.1.to_bits(),
        ));
        let unchanged = self.ui.state.virtual_keys.insert(id, signature) == Some(signature);
        let response = self.ui.state.response(id);
        let input = &self.ui.state.input;
        if unchanged
            && self.ui.state.nodes[self.index].style.height == Sizing::Fit
            && self.ui.state.visible.get(&id) == Some(&false)
            && response.rect.h > 0.0
            && !input.down
            && !input.released
            && !input.secondary_down
            && !input.secondary_released
            && !self.ui.state.popup_ancestors.contains(&id)
        {
            self.ui.state.nodes[self.index].style.height = Sizing::Fixed(response.rect.h);
            return (None, response);
        }
        let (result, response) = self.children_with_response(f);
        (Some(result), response)
    }
    pub fn children_with_response<R>(self, f: impl FnOnce(&mut Ui<'_>) -> R) -> (R, Response) {
        let node = &self.ui.state.nodes[self.index];
        let id = node.id;
        let disabled = node.disabled;
        let result = f(&mut Ui {
            state: self.ui.state,
            parent: Some(self.index),
            path: id,
            counter: 0,
            disabled,
            footer: self.ui.footer,
        });
        (result, self.ui.state.response(id))
    }
}
pub struct Tabs<'u, 'a> {
    ui: &'u mut Ui<'a>,
    indices: Vec<usize>,
    parent: usize,
    changed: bool,
}
impl Tabs<'_, '_> {
    pub fn fill(self) -> Self {
        self.ui.state.nodes[self.parent].style.width = Sizing::Fill;
        for &index in &self.indices {
            self.ui.state.nodes[index].style.width = Sizing::Fill;
        }
        self
    }
    pub fn navigation(self) -> Self {
        self.ui.state.nodes[self.parent].style = Style::row().gap(4).h(40).items_center();
        for &index in &self.indices {
            let node = &mut self.ui.state.nodes[index];
            node.navigation = true;
            node.variant = ButtonVariant::Ghost;
            node.style.height = Sizing::Fixed(40.);
            node.style.width = Sizing::Fit;
            node.style.min_width = 80.;
            node.font_size = 14.;
        }
        self
    }
    pub fn changed(self) -> bool {
        self.changed
    }
    pub fn icons(self, icons: &[IconName]) -> Self {
        for (&index, &icon) in self.indices.iter().zip(icons) {
            self.ui.state.nodes[index].icon = Some(icon);
        }
        self
    }
    pub fn response(self) -> Response {
        let mut r = self.ui.state.response(self.ui.state.nodes[self.parent].id);
        r.changed = self.changed;
        r
    }
}
pub struct Popup<'u, 'a> {
    ui: &'u mut Ui<'a>,
    id: u64,
    open: bool,
    anchor: Option<Rect>,
    style: Style,
    modal: bool,
    close_on_click: bool,
    upward: bool,
    align: Align,
    title: String,
}
impl Popup<'_, '_> {
    pub fn w(mut self, v: impl Into<Sizing>) -> Self {
        self.style.width = v.into();
        self
    }
    pub fn align(mut self, v: Align) -> Self {
        self.align = v;
        self
    }
    pub fn upward(mut self) -> Self {
        self.upward = true;
        self
    }
    pub fn p(mut self, v: impl Into<f64>) -> Self {
        self.style = self.style.p(v);
        self
    }
    pub fn gap(mut self, v: impl Into<f64>) -> Self {
        self.style = self.style.gap(v);
        self
    }
    pub fn title(mut self, v: impl Display) -> Self {
        self.title = v.to_string();
        self
    }
    pub fn children<R>(self, f: impl FnOnce(&mut Ui<'_>) -> R) -> Option<R> {
        if !self.open {
            return None;
        }
        let width = match self.style.width {
            Sizing::Fixed(w) => w,
            _ => 256.,
        }
        .min(self.ui.state.size.0 - 24.);
        let place = if self.modal {
            Place::Center
        } else {
            let a = self.anchor.unwrap_or_default();
            let x = if self.align == Align::End {
                a.x + a.w - width
            } else {
                a.x
            }
            .max(12.)
            .min((self.ui.state.size.0 - width - 12.).max(12.));
            if self.upward {
                Place::Above(x, a.y)
            } else {
                Place::At(
                    x,
                    (a.y + a.h + 6.)
                        .max(12.)
                        .min((self.ui.state.size.1 - 96.).max(12.)),
                )
            }
        };
        let theme = self.ui.theme();
        let c = self.ui.overlay(place).style(
            self.style
                .w(width)
                .bg(theme.surface)
                .border(1, theme.border)
                .rounded(8),
        );
        let n = &mut c.ui.state.nodes[c.index];
        n.id = hash(("popup", self.id));
        n.popup = true;
        n.modal = self.modal;
        n.close_on_click = self.close_on_click;
        Some(c.children(|ui| {
            if !self.title.is_empty() {
                ui.heading(self.title);
            }
            f(ui)
        }))
    }
}
pub struct Disclosure<'u, 'a> {
    ui: &'u mut Ui<'a>,
    id: u64,
    title: String,
    default: bool,
    force: Option<bool>,
    indent: f32,
    font_size: f32,
    compact: bool,
}
impl Disclosure<'_, '_> {
    pub fn default_open(mut self, v: bool) -> Self {
        self.default = v;
        self
    }
    pub fn open(mut self, v: Option<bool>) -> Self {
        self.force = v;
        self
    }
    pub fn body_indent(mut self, v: f32) -> Self {
        self.indent = v;
        self
    }
    pub fn text_size(mut self, v: f32) -> Self {
        self.font_size = v;
        self
    }
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }
    pub fn children<R>(self, f: impl FnOnce(&mut Ui<'_>) -> R) -> Option<R> {
        self.children_with_actions(|_| {}, f)
    }
    pub fn children_with_actions<R>(
        self,
        actions: impl FnOnce(&mut Ui<'_>),
        body: impl FnOnce(&mut Ui<'_>) -> R,
    ) -> Option<R> {
        let mut open = self.force.unwrap_or_else(|| {
            *self
                .ui
                .state
                .expanded
                .get(&self.id)
                .unwrap_or(&self.default)
        });
        self.ui.key(self.id, |ui| {
            ui.column()
                .w_fill()
                .gap(if self.compact { 2 } else { 10 })
                .children(|ui| {
                    ui.row().w_fill().items_center().gap(8).children(|ui| {
                        let header = ui
                            .button(&self.title)
                            .icon(IconName::ChevronDown)
                            .expanded(open)
                            .ghost()
                            .aria_label(&self.title)
                            .align_start()
                            .w_fill()
                            .h(if self.compact { 28 } else { 32 })
                            .text_size(self.font_size)
                            .font_semibold()
                            .response();
                        if header.clicked() {
                            open = !open;
                        }
                        if self.force == Some(true) {
                            ui.reveal(&header);
                        }
                        actions(ui);
                    });
                    ui.state.expanded.insert(self.id, open);
                    let now = ui.state.now;
                    let target = if open { 1. } else { 0. };
                    let duration = ui.theme().motion.max(0.);
                    let motion = ui.state.motions.entry(self.id).or_insert(Motion {
                        from: target,
                        target,
                        at: now,
                        used: now,
                    });
                    motion.used = now;
                    let progress = if duration > 0. {
                        now.saturating_duration_since(motion.at).as_secs_f32() / duration
                    } else {
                        1.
                    };
                    let t = progress.min(1.);
                    let current =
                        motion.from + (motion.target - motion.from) * (t * t * (3. - 2. * t));
                    if motion.target != target {
                        *motion = Motion {
                            from: current,
                            target,
                            at: now,
                            used: now,
                        };
                    }
                    let moving = (current - target).abs() > 0.001 && duration > 0.;
                    if moving {
                        ui.state.animating = true;
                        ui.request_repaint();
                    }
                    let current = if moving { current } else { target };
                    if open || current > 0.001 {
                        let c = ui.column().w_fill().pl(self.indent).gap(if self.compact {
                            2
                        } else {
                            8
                        });
                        c.ui.state.nodes[c.index].reveal = current;
                        Some(c.children(body))
                    } else {
                        None
                    }
                })
        })
    }
}
pub struct List<'u, 'a> {
    ui: &'u mut Ui<'a>,
    count: usize,
    row_height: f32,
    height: f32,
}
impl List<'_, '_> {
    pub fn row_height(mut self, v: impl Into<f64>) -> Self {
        self.row_height = v.into() as f32;
        self
    }
    pub fn h(mut self, v: impl Into<f64>) -> Self {
        self.height = v.into() as f32;
        self
    }
    pub fn show(self, mut f: impl FnMut(&mut Ui<'_>, usize)) {
        let key = hash((self.ui.path, self.ui.counter));
        let offset = self
            .ui
            .state
            .scrolls
            .get(&key)
            .map_or(0., |h| (-f32::from(h.offset().y)).max(0.));
        let offset = offset.min((self.count as f32 * self.row_height - self.height).max(0.));
        let first = ((offset / self.row_height) as usize).min(self.count);
        let end = (first + (self.height / self.row_height).ceil() as usize + 2).min(self.count);
        let mut rows = (first..end).collect::<Vec<_>>();
        if self.ui.state.popup_ancestors.contains(&key) {
            for index in (0..first).chain(end..self.count) {
                let row = hash((hash((key, hash(index))), 0_u64));
                if self.ui.state.popup_ancestors.contains(&row) {
                    rows.push(index);
                }
            }
            rows.sort_unstable();
        }
        self.ui.scroll().h(self.height).gap(0).children(|ui| {
            let mut next = 0;
            for i in rows {
                if i > next {
                    ui.column().h((i - next) as f32 * self.row_height);
                }
                ui.key(i, |ui| {
                    ui.column()
                        .w_fill()
                        .h(self.row_height)
                        .children(|ui| f(ui, i))
                });
                next = i + 1;
            }
            if self.count > next {
                ui.column().h((self.count - next) as f32 * self.row_height);
            }
        });
    }
}
pub trait Num: Copy + PartialEq {
    fn to_f64(self) -> f64;
    fn from_f64(v: f64) -> Self;
}
macro_rules! numbers {($($t:ty),*)=>{$(impl Num for $t {fn to_f64(self)->f64{self as f64}fn from_f64(v:f64)->Self{v as Self}})*};}
numbers!(f32, f64, u8, u16, u32, u64, usize, i8, i16, i32, i64, isize);

pub struct Select<'u, 'a, 'v, T> {
    ui: &'u mut Ui<'a>,
    value: &'v mut T,
    choices: &'v [(T, String)],
    disabled: Option<&'v [bool]>,
    placeholder: &'v str,
    width: Sizing,
    search: bool,
}
impl<'v, T: Clone + PartialEq> Select<'_, '_, 'v, T> {
    pub fn w(mut self, width: impl Into<Sizing>) -> Self {
        self.width = width.into();
        self
    }
    pub fn w_fill(mut self) -> Self {
        self.width = Sizing::Fill;
        self
    }
    pub fn disabled_choices(mut self, disabled: &'v [bool]) -> Self {
        self.disabled = Some(disabled);
        self
    }
    pub fn placeholder(mut self, placeholder: &'v str) -> Self {
        self.placeholder = placeholder;
        self
    }
    pub fn response(self) -> Response {
        let label = self
            .choices
            .iter()
            .find(|(v, _)| v == self.value)
            .map_or(self.placeholder, |(_, s)| s.as_str());
        let (btn_text, btn_desc) = split_code_and_note(label).unwrap_or((label, ""));
        let mut r = self
            .ui
            .button(btn_text)
            .when(!btn_desc.is_empty(), |b| b.description(btn_desc))
            .icon(IconName::ChevronDown)
            .icon_trailing()
            .align_start()
            .truncate()
            .when(label.chars().count() > 8, |b| b.tooltip(label))
            .w(self.width)
            .response();
        let old = self.value.clone();
        let id = r.id;
        let content_w = self
            .choices
            .iter()
            .map(|(_, label)| {
                let extra = if split_code_and_note(label).is_some() {
                    24.0
                } else {
                    0.0
                };
                label
                    .chars()
                    .map(|ch| if ch.is_ascii() { 9.0 } else { 15.0 })
                    .sum::<f32>()
                    + 52.0
                    + extra
            })
            .fold(180.0_f32, f32::max);
        let (win_w, win_h) = self.ui.window_size();
        let max_w = (win_w - 32.0).max(200.0);
        let width = r.rect.w.max(content_w).min(max_w);
        let max_list_h = (win_h - 104.0).clamp(140.0, 320.0);
        let popup = self
            .ui
            .dropdown_menu(&r)
            .w(width)
            .p(6)
            .gap(if self.search { 8 } else { 2 });
        popup.children(|ui| {
            let mut query = ui.state.searches.get(&id).cloned().unwrap_or_default();
            if self.search {
                ui.text_input(&mut query).placeholder("搜索...").w_fill();
                ui.state.searches.insert(id, query.clone());
            }
            let filter = query.trim().to_lowercase();
            ui.scroll().w_fill().max_h(max_list_h).gap(2).children(|ui| {
                let mut matched = 0usize;
                for (idx, (value, label)) in self.choices.iter().enumerate() {
                    if !filter.is_empty() && !label.to_lowercase().contains(&filter) {
                        continue;
                    }
                    matched += 1;
                    let is_disabled = self
                        .disabled
                        .and_then(|d| d.get(idx))
                        .copied()
                        .unwrap_or(false);
                    let (item_text, item_desc) =
                        split_code_and_note(label).unwrap_or((label.as_str(), ""));
                    if ui
                        .menu_item(item_text)
                        .when(!item_desc.is_empty(), |m| m.description(item_desc))
                        .selected(value == self.value)
                        .disabled(is_disabled)
                        .clicked()
                        && !is_disabled
                    {
                        *self.value = value.clone();
                        ui.close_popover();
                    }
                }
                if matched == 0 {
                    ui.container(Style::row().w_fill().px(10).py(6))
                        .children(|ui| {
                            ui.text("无匹配项").muted().text_size(12);
                        });
                }
            });
        });
        r.changed = *self.value != old;
        r
    }
}
pub(crate) fn split_code_and_note(text: &str) -> Option<(&str, &str)> {
    let (left, right) = text.split_once(" · ")?;
    let left = left.trim();
    let right = right.trim();
    if left.is_empty()
        || right.is_empty()
        || right.contains(" · ")
        || !left.chars().all(|c| c.is_ascii())
        || right.chars().all(|c| c.is_ascii())
    {
        return None;
    }
    Some((left, right))
}
pub struct Resizable<'u, 'a, 'v> {
    ui: &'u mut Ui<'a>,
    value: &'v mut f32,
    vertical: bool,
    min: f32,
}
pub struct SplitSecond<'u, 'a> {
    ui: &'u mut Ui<'a>,
    root: usize,
}
impl<'u, 'a> Resizable<'u, 'a, '_> {
    pub fn min(mut self, v: impl Into<f64>) -> Self {
        self.min = v.into() as f32;
        self
    }
    pub fn vertical(mut self) -> Self {
        self.vertical = true;
        self
    }
    pub fn first<R>(self, body: impl FnOnce(&mut Ui<'_>) -> R) -> SplitSecond<'u, 'a> {
        let vertical = self.vertical;
        let id = hash((self.ui.path, self.ui.counter, "split"));
        let extent = if vertical {
            self.ui.available_height()
        } else {
            self.ui.available_width()
        };
        if let Some((origin, start)) = self.ui.state.split_drag.get(&id).copied() {
            if self.ui.state.input.down || self.ui.state.input.released {
                if let Some(p) = self.ui.pointer() {
                    *self.value = (start
                        + if vertical {
                            p.1 - origin.1
                        } else {
                            p.0 - origin.0
                        })
                    .clamp(self.min, (extent - self.min - 8.).max(self.min));
                }
            } else {
                self.ui.state.split_drag.remove(&id);
            }
        }
        let style = if vertical {
            Style::column()
        } else {
            Style::row()
        };
        let root = self.ui.add(Kind::Container);
        self.ui.state.nodes[root].style = style.fill();
        let parent = self.ui.parent;
        let path = self.ui.path;
        let counter = self.ui.counter;
        self.ui.parent = Some(root);
        self.ui.path = hash((id, "children"));
        self.ui.counter = 0;
        let first = if vertical {
            Style::column().w_fill().h(*self.value)
        } else {
            Style::column().w(*self.value).h_fill()
        };
        self.ui.container(first.overflow_hidden()).children(body);
        let (w, h) = if vertical {
            (Sizing::Fill, Sizing::Fixed(8.))
        } else {
            (Sizing::Fixed(8.), Sizing::Fill)
        };
        let r = self
            .ui
            .canvas(w, h)
            .aria_label(if vertical {
                "调整面板高度"
            } else {
                "调整面板宽度"
            })
            .cursor(if vertical {
                CursorIcon::ResizeVertical
            } else {
                CursorIcon::ResizeHorizontal
            })
            .paint(|p| {
                let (w, h) = p.size();
                let active = p.response().hovered() || p.response().pressed();
                let color = if active {
                    p.theme().accent
                } else {
                    p.theme().border
                };
                if active {
                    p.rounded(Rect::new(0., 0., w, h), 3., color.alpha(0.08));
                }
                if vertical {
                    p.rounded(
                        Rect::new((w - 28.) * 0.5, (h - 3.) * 0.5, 28., 3.),
                        1.5,
                        color,
                    );
                } else {
                    p.rounded(
                        Rect::new((w - 3.) * 0.5, (h - 28.) * 0.5, 3., 28.),
                        1.5,
                        color,
                    );
                }
            });
        if r.pressed() && self.ui.input().pressed
            && let Some(p) = self.ui.input().press_origin {
                self.ui.state.split_drag.insert(id, (p, *self.value));
                self.ui.grab(&r);
                if let Some(at) = self.ui.pointer() {
                    *self.value = (*self.value + if vertical { at.1 - p.1 } else { at.0 - p.0 })
                        .clamp(self.min, (extent - self.min - 8.).max(self.min));
                    self.ui.request_repaint();
                }
            }
        self.ui.parent = parent;
        self.ui.path = path;
        self.ui.counter = counter;
        SplitSecond { ui: self.ui, root }
    }
}
impl SplitSecond<'_, '_> {
    pub fn second<R>(self, body: impl FnOnce(&mut Ui<'_>) -> R) -> R {
        let parent = self.ui.parent;
        let path = self.ui.path;
        let counter = self.ui.counter;
        self.ui.parent = Some(self.root);
        self.ui.path = hash((self.ui.state.nodes[self.root].id, "second"));
        self.ui.counter = 0;
        let result = self
            .ui
            .container(Style::column().fill().overflow_hidden())
            .children(body);
        self.ui.parent = parent;
        self.ui.path = path;
        self.ui.counter = counter;
        result
    }
}

pub struct Canvas<'u, 'a> {
    ui: &'u mut Ui<'a>,
    index: usize,
}
impl Canvas<'_, '_> {
    pub fn cursor(self, cursor: CursorIcon) -> Self {
        self.ui.state.nodes[self.index].cursor = Some(cursor);
        self
    }
    pub fn aria_label(self, v: impl Display) -> Self {
        self.ui.state.nodes[self.index].label = v.to_string();
        self
    }
    pub fn aria_value(self, v: impl Display) -> Self {
        self.ui.state.nodes[self.index].value = v.to_string();
        self
    }
    pub fn focusable(self) -> Self {
        self
    }
    pub fn paint(self, f: impl FnOnce(&mut crate::toolkit::Painter<'_>)) -> Response {
        let n = &self.ui.state.nodes[self.index];
        let mut response = self.ui.state.response(n.id);
        if response.rect.w < 1. {
            response.rect.w = match n.style.width {
                Sizing::Fixed(v) => v,
                _ => self.ui.available_width(),
            };
        }
        if response.rect.h < 1. {
            response.rect.h = match n.style.height {
                Sizing::Fixed(v) => v,
                _ => self.ui.available_height(),
            };
        }
        let theme = self.ui.theme();
        let mut commands = Vec::new();
        f(&mut crate::toolkit::Painter {
            commands: &mut commands,
            response,
            theme,
            visible: self.ui.state.visible.get(&n.id).copied().unwrap_or(true),
        });
        self.ui.state.nodes[self.index].commands = commands.into();
        response
    }
}

fn contains_node(nodes: &[Node], index: usize, id: u64) -> bool {
    nodes[index].id == id
        || nodes[index]
            .children
            .iter()
            .any(|&i| contains_node(nodes, i, id))
}
