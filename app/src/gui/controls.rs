use super::{Color32, Context, Data, Id, Rect, Vec2, pos2, vec2};
use std::{fmt::Display, hash::Hash};

pub fn color(c: Color32) -> crate::toolkit::Color {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    crate::toolkit::Color::hex(((r as u32) << 16) | ((g as u32) << 8) | b as u32)
        .alpha(a as f32 / 255.0)
}
pub fn rect(r: crate::toolkit::Rect) -> Rect {
    Rect::from_min_size(pos2(r.x, r.y), vec2(r.w, r.h))
}

#[derive(Clone, Default)]
pub struct RichText {
    pub text: String,
    pub color: Option<Color32>,
    pub size: Option<f32>,
    pub strong: bool,
    pub mono: bool,
}
impl RichText {
    pub fn new(text: impl Display) -> Self {
        Self {
            text: text.to_string(),
            ..Default::default()
        }
    }
    pub fn color(mut self, color: Color32) -> Self {
        self.color = Some(color);
        self
    }
    pub fn size(mut self, size: f32) -> Self {
        self.size = Some(size);
        self
    }
    pub fn strong(mut self) -> Self {
        self.strong = true;
        self
    }
    pub fn monospace(mut self) -> Self {
        self.mono = true;
        self
    }
    pub fn font(mut self, font: FontId) -> Self {
        self.size = Some(font.size);
        self.mono = font.mono;
        self
    }
}
impl From<&str> for RichText {
    fn from(s: &str) -> Self {
        Self::new(s)
    }
}
impl From<String> for RichText {
    fn from(s: String) -> Self {
        Self::new(s)
    }
}
impl From<std::borrow::Cow<'_, str>> for RichText {
    fn from(s: std::borrow::Cow<'_, str>) -> Self {
        Self::new(s)
    }
}
impl From<&String> for RichText {
    fn from(s: &String) -> Self {
        Self::new(s)
    }
}
#[derive(Clone, Copy)]
pub struct FontId {
    pub size: f32,
    pub mono: bool,
}
impl FontId {
    pub fn proportional(size: f32) -> Self {
        Self { size, mono: false }
    }
}

pub struct Response {
    pub native: crate::toolkit::Response,
    pub rect: Rect,
    pub id: Id,
    changed: bool,
    ctx: Context,
}
impl Response {
    pub fn new(native: crate::toolkit::Response, ctx: &Context) -> Self {
        Self {
            ctx: ctx.clone(),
            rect: rect(native.rect()),
            id: Id::new(native.id()),
            changed: native.changed(),
            native,
        }
    }
    pub fn clicked(&self) -> bool {
        self.native.clicked()
    }
    pub fn changed(&self) -> bool {
        self.changed
    }
    pub fn mark_changed(&mut self) {
        self.changed = true;
    }
    pub fn hovered(&self) -> bool {
        self.native.hovered()
    }
    pub fn has_focus(&self) -> bool {
        self.native.focused()
    }
    pub fn on_hover_text(self, text: impl Display) -> Self {
        self.ctx.tooltip(self.native, text.to_string());
        self
    }
    pub fn on_disabled_hover_text(self, text: impl Display) -> Self {
        self.on_hover_text(text)
    }
    pub fn double_clicked(&self) -> bool {
        self.native.double_clicked()
    }
}
pub struct InnerResponse<R> {
    pub inner: R,
    pub response: Response,
}

pub struct Ui<'u, 'a> {
    pub native: &'u mut crate::toolkit::Ui<'a>,
    pub(crate) ctx: Context,
    pub(crate) id: Id,
}
impl<'u, 'a> Ui<'u, 'a> {
    pub fn new(native: &'u mut crate::toolkit::Ui<'a>, ctx: Context) -> Self {
        Self {
            native,
            ctx,
            id: Id::new("root"),
        }
    }
    pub fn ctx(&self) -> &Context {
        &self.ctx
    }
    pub fn id(&self) -> Id {
        self.id
    }
    pub fn data<R>(&self, f: impl FnOnce(&Data) -> R) -> R {
        self.ctx.data(f)
    }
    pub fn data_mut<R>(&self, f: impl FnOnce(&mut Data) -> R) -> R {
        self.ctx.data_mut(f)
    }
    pub fn available_height(&mut self) -> f32 {
        self.native.available_height()
    }
    pub fn available_width(&mut self) -> f32 {
        self.native.available_width()
    }
    pub fn label(&mut self, text: impl Into<RichText>) -> Response {
        self.add(Label::new(text))
    }
    pub fn heading(&mut self, text: impl Display) -> Response {
        Response::new(self.native.heading(text).hoverable().response(), &self.ctx)
    }
    pub fn weak(&mut self, text: impl Display) -> Response {
        Response::new(self.native.text(text).muted().response(), &self.ctx)
    }
    pub fn monospace(&mut self, text: impl Display) -> Response {
        Response::new(self.native.text(text).mono().response(), &self.ctx)
    }
    pub fn colored_label(&mut self, c: Color32, text: impl Display) -> Response {
        self.label(RichText::new(text).color(c))
    }
    pub fn selectable_label(&mut self, selected: bool, text: impl Into<RichText>) -> Response {
        let rich = text.into();
        if !self.combo_accepts(&rich.text) {
            return Response::new(crate::toolkit::Response::default(), &self.ctx);
        }
        self.add(Button::new(rich).selected(selected))
    }
    pub fn button(&mut self, text: impl Into<RichText>) -> Response {
        self.add(Button::new(text))
    }
    pub fn checkbox(&mut self, value: &mut bool, label: impl Display) -> Response {
        Response::new(self.native.toggle(value, label).response(), &self.ctx)
    }
    pub fn combo_accepts(&self, label_text: &str) -> bool {
        let est = label_text
            .chars()
            .map(|ch| if ch.is_ascii() { 9.0 } else { 15.0 })
            .sum::<f32>()
            + 52.0;
        let state_key = Id::new("active-combo-scope");
        if let Some((popup_id, filter, mut max_w, mut count)) =
            self.ctx.data(|d| d.get_temp::<(Id, String, f32, usize)>(state_key))
        {
            if est > max_w {
                max_w = est;
            }
            let accepted = filter.is_empty() || label_text.to_lowercase().contains(&filter);
            if accepted {
                count += 1;
            }
            self.ctx
                .data_mut(|d| d.insert_temp(state_key, (popup_id, filter, max_w, count)));
            return accepted;
        }
        true
    }
    pub fn selectable_value<T: PartialEq>(
        &mut self,
        value: &mut T,
        choice: T,
        label: impl Into<RichText>,
    ) -> Response {
        let selected = *value == choice;
        let text = label.into();
        if !self.combo_accepts(&text.text) {
            return Response::new(crate::toolkit::Response::default(), &self.ctx);
        }
        let mut r = Response::new(
            self.native
                .menu_item(text.text)
                .selected(selected)
                .response(),
            &self.ctx,
        );
        if r.clicked() && !selected {
            *value = choice;
            r.mark_changed();
        }
        r
    }
    pub fn add<W: Widget>(&mut self, widget: W) -> Response {
        widget.show(self, None, true)
    }
    pub fn add_enabled<W: Widget>(&mut self, enabled: bool, widget: W) -> Response {
        widget.show(self, None, enabled)
    }
    pub fn add_sized<W: Widget>(&mut self, size: impl Into<Vec2>, widget: W) -> Response {
        widget.show(self, Some(size.into().x), true)
    }
    pub fn push_id<R>(
        &mut self,
        key: impl Hash,
        f: impl FnOnce(&mut Ui<'_, '_>) -> R,
    ) -> InnerResponse<R> {
        let ctx = self.ctx.clone();
        let id = self.id.with(key);
        let (inner, response) = self.native.key(id, |native| {
            native
                .column()
                .w_fill()
                .gap(8)
                .children_with_response(|native| f(&mut Ui { native, ctx, id }))
        });
        InnerResponse {
            inner,
            response: Response::new(response, &self.ctx),
        }
    }
    pub fn horizontal<R>(&mut self, f: impl FnOnce(&mut Ui<'_, '_>) -> R) -> InnerResponse<R> {
        self.container(
            crate::toolkit::Style::row().w_fill().gap(8).items_center(),
            false,
            f,
        )
    }
    pub fn horizontal_actions<R>(
        &mut self,
        f: impl FnOnce(&mut Ui<'_, '_>) -> R,
    ) -> InnerResponse<R> {
        self.container(
            crate::toolkit::Style::row()
                .w_fill()
                .gap(8)
                .items_center()
                .justify_end()
                .flex_wrap(),
            false,
            f,
        )
    }
    pub fn horizontal_top<R>(&mut self, f: impl FnOnce(&mut Ui<'_, '_>) -> R) -> InnerResponse<R> {
        self.container(
            crate::toolkit::Style::row().w_fill().gap(8).items_start(),
            false,
            f,
        )
    }
    pub fn horizontal_wrapped<R>(
        &mut self,
        f: impl FnOnce(&mut Ui<'_, '_>) -> R,
    ) -> InnerResponse<R> {
        self.container(
            crate::toolkit::Style::row()
                .w_fill()
                .gap(8)
                .flex_wrap()
                .items_center(),
            false,
            f,
        )
    }
    pub fn vertical<R>(&mut self, f: impl FnOnce(&mut Ui<'_, '_>) -> R) -> InnerResponse<R> {
        self.container(crate::toolkit::Style::column().w_fill().gap(8), false, f)
    }
    pub fn add_enabled_ui<R>(
        &mut self,
        enabled: bool,
        f: impl FnOnce(&mut Ui<'_, '_>) -> R,
    ) -> InnerResponse<R> {
        let style = if self.native.layout_direction() == crate::toolkit::Direction::Row {
            crate::toolkit::Style::row().items_center()
        } else {
            crate::toolkit::Style::column().w_fill()
        };
        self.container(style.gap(8), !enabled, f)
    }
    pub fn container<R>(
        &mut self,
        style: crate::toolkit::Style,
        disabled: bool,
        f: impl FnOnce(&mut Ui<'_, '_>) -> R,
    ) -> InnerResponse<R> {
        let ctx = self.ctx.clone();
        let id = self.id;
        let (inner, response) = self
            .native
            .container(style)
            .disabled(disabled)
            .children_with_response(|native| f(&mut Ui { native, ctx, id }));
        InnerResponse {
            inner,
            response: Response::new(response, &self.ctx),
        }
    }
    pub fn scroll<R>(
        &mut self,
        id: impl Hash,
        height: Option<f32>,
        f: impl FnOnce(&mut Ui<'_, '_>) -> R,
    ) -> R {
        self.scroll_spaced(id, height, 10.0, f)
    }
    pub fn virtualized<R>(
        &mut self,
        style: crate::toolkit::Style,
        key: impl Hash,
        f: impl FnOnce(&mut Ui<'_, '_>) -> R,
    ) -> InnerResponse<Option<R>> {
        let ctx = self.ctx.clone();
        let id = self.id;
        let (inner, response) = self
            .native
            .container(style)
            .virtualized_children(key, |native| f(&mut Ui { native, ctx, id }));
        InnerResponse {
            inner,
            response: Response::new(response, &self.ctx),
        }
    }
    pub fn scroll_spaced<R>(
        &mut self,
        id: impl Hash,
        height: Option<f32>,
        gap: f32,
        f: impl FnOnce(&mut Ui<'_, '_>) -> R,
    ) -> R {
        let ctx = self.ctx.clone();
        let id = self.id.with(id);
        self.native.key(id, |native| {
            let scroll = native.scroll().w_fill().gap(gap);
            let scroll = if let Some(height) = height {
                scroll.max_h(height)
            } else {
                scroll.h_fill()
            };
            scroll.children(|native| f(&mut Ui { native, ctx, id }))
        })
    }
    pub fn scroll_x<R>(&mut self, id: impl Hash, f: impl FnOnce(&mut Ui<'_, '_>) -> R) -> R {
        let ctx = self.ctx.clone();
        let id = self.id.with(id);
        self.native.key(id, |native| {
            native
                .scroll_x()
                .w_fill()
                .children(|native| f(&mut Ui { native, ctx, id }))
        })
    }
    pub fn add_space(&mut self, height: f32) {
        self.native.column().h(height.max(0.0));
    }
    pub fn scroll_with_footer<R>(
        &mut self,
        id: impl Hash,
        f: impl FnOnce(&mut Ui<'_, '_>) -> R,
    ) -> R {
        let ctx = self.ctx.clone();
        let id = self.id.with(id);
        let theme = self.native.theme();
        let style = crate::toolkit::Style::row()
            .w_fill()
            .p(10)
            .gap(8)
            .items_center()
            .justify_end()
            .flex_wrap()
            .bg(theme.surface)
            .border(1., theme.border)
            .rounded(8);
        self.native.key(id, |native| {
            native.scroll_with_footer(style, |native| f(&mut Ui { native, ctx, id }))
        })
    }
    pub fn footer<R>(&mut self, f: impl FnOnce(&mut Ui<'_, '_>) -> R) -> R {
        let ctx = self.ctx.clone();
        let id = self.id;
        self.native.footer(|native| f(&mut Ui { native, ctx, id }))
    }
    pub fn separator(&mut self) {
        self.native.separator();
    }
    pub fn close(&mut self) {
        self.native.close_popover();
    }
    pub fn spinner(&mut self) {
        self.native.text("处理中...").muted();
    }
    pub fn tooltip(&mut self, response: &Response, text: impl Display) {
        self.native.tooltip(&response.native, text);
    }
}

pub trait Widget {
    fn show(self, ui: &mut Ui<'_, '_>, width: Option<f32>, enabled: bool) -> Response;
}

#[derive(Default)]
pub enum PopupCloseBehavior {
    #[default]
    CloseOnClick,
    CloseOnClickOutside,
}
pub struct ComboBox {
    id: Id,
    text: String,
    description: Option<String>,
    width: Option<f32>,
    popup_width: Option<f32>,
    keep_open: bool,
}
impl ComboBox {
    pub fn from_id_salt(id: impl Hash) -> Self {
        Self {
            id: Id::new(id),
            text: String::new(),
            description: None,
            width: None,
            popup_width: None,
            keep_open: false,
        }
    }
    pub fn selected_text(mut self, text: impl Into<RichText>) -> Self {
        self.text = text.into().text;
        self
    }
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }
    pub fn popup_width(mut self, width: f32) -> Self {
        self.popup_width = Some(width);
        self
    }
    pub fn selected_description(mut self, text: impl Into<String>) -> Self {
        self.description = Some(text.into());
        self
    }
    pub fn close_behavior(mut self, behavior: PopupCloseBehavior) -> Self {
        self.keep_open = matches!(behavior, PopupCloseBehavior::CloseOnClickOutside);
        self
    }
    pub fn show_ui<R>(
        self,
        ui: &mut Ui<'_, '_>,
        f: impl FnOnce(&mut Ui<'_, '_>) -> R,
    ) -> InnerResponse<Option<R>> {
        let ctx = ui.ctx.clone();
        let id = ui.id.with(self.id);
        let avail_w = ui.available_width();
        let desc_px = self
            .description
            .as_deref()
            .filter(|d| !d.is_empty())
            .map_or(0.0, |d| crate::widgets::unit_text_px(d) + 12.0);
        let min_text_w = crate::widgets::unit_text_px(&self.text) + desc_px + 50.0;
        let resolved_width = self.width.map(|w| {
            let limit = avail_w.max(w);
            w.max(min_text_w).min(limit)
        });
        let outer = resolved_width.unwrap_or(avail_w);
        let padding = if outer <= 112.0 { 8 } else { 12 };
        let h = ui.native.theme().control_height;
        let cached_w_key = Id::new(("combo-measured-w", id));
        let cached_w = ctx.data(|d| d.get_temp::<f32>(cached_w_key)).unwrap_or(0.0);
        let (inner, response) = ui.native.key(id, |native| {
            let width = resolved_width.map_or(crate::toolkit::Sizing::FILL, Into::into);
            let title = self.text;
            let full_tip = match &self.description {
                Some(desc) if !desc.is_empty() => format!("{title} · {desc}"),
                _ => title.clone(),
            };
            let response = native
                .stack()
                .w(width)
                .h(h)
                .overflow_hidden()
                .children(|native| {
                    let response = native
                        .button("")
                        .aria_label(&title)
                        .outline()
                        .w_fill()
                        .h(h)
                        .when(full_tip.chars().count() > 6, |b| b.tooltip(&full_tip))
                        .response();
                    native
                        .row()
                        .fill()
                        .px(padding)
                        .gap(6)
                        .items_center()
                        .overflow_hidden()
                        .children(|native| {
                            native.text(&title).w_fill().truncate();
                            if let Some(description) = self.description {
                                native.text(description).muted().text_size(12).truncate();
                            }
                            native.icon(crate::toolkit::IconName::ChevronDown).size(14);
                        });
                    response
                });
            let (win_w, win_h) = native.window_size();
            let max_popup_w = (win_w - 32.0).max(200.0);
            let popup_w = self
                .popup_width
                .unwrap_or(0.0)
                .max(cached_w)
                .max(response.rect().w)
                .max(200.0)
                .min(max_popup_w);
            let max_list_h = (win_h - 104.0).clamp(140.0, 320.0);
            let search_id = response.id;
            let render_popup_body = |native: &mut crate::toolkit::Ui<'_>| {
                let mut query = native.state.searches.get(&search_id).cloned().unwrap_or_default();
                native.text_input(&mut query).placeholder("搜索...").w_fill();
                native.state.searches.insert(search_id, query.clone());
                let filter = query.trim().to_lowercase();
                let state_key = Id::new("active-combo-scope");
                let prev_scope = ctx.data(|d| d.get_temp::<(Id, String, f32, usize)>(state_key));
                ctx.data_mut(|d| {
                    d.insert_temp(state_key, (id, filter.clone(), cached_w, 0usize));
                });
                let mut out = None;
                native
                    .scroll()
                    .w_fill()
                    .max_h(max_list_h)
                    .gap(2)
                    .children(|native| {
                        out = Some(f(&mut Ui {
                            native,
                            ctx: ctx.clone(),
                            id,
                        }));
                        let (_, _, measured_w, matched_count) = ctx
                            .data(|d| d.get_temp::<(Id, String, f32, usize)>(state_key))
                            .unwrap_or((id, String::new(), 0.0, 1));
                        if measured_w > cached_w + 1.0 {
                            ctx.data_mut(|d| d.insert_temp(cached_w_key, measured_w));
                        }
                        if !filter.is_empty() && matched_count == 0 {
                            native
                                .container(crate::toolkit::Style::row().w_fill().px(10).py(6))
                                .children(|native| {
                                    native.text("无匹配项").muted().text_size(12);
                                });
                        }
                    });
                ctx.data_mut(|d| {
                    d.remove::<(Id, String, f32, usize)>(state_key);
                    if let Some(prev) = prev_scope {
                        d.insert_temp(state_key, prev);
                    }
                });
                out.unwrap()
            };
            let inner = if self.keep_open {
                native
                    .popover(&response)
                    .w(popup_w)
                    .p(6)
                    .gap(8)
                    .children(render_popup_body)
            } else {
                native
                    .dropdown_menu(&response)
                    .w(popup_w)
                    .p(6)
                    .gap(8)
                    .children(render_popup_body)
            };
            (inner, response)
        });
        InnerResponse {
            inner,
            response: Response::new(response, &ui.ctx),
        }
    }
}
pub struct Label {
    text: RichText,
    truncate: bool,
}
impl Label {
    pub fn new(text: impl Into<RichText>) -> Self {
        Self {
            text: text.into(),
            truncate: false,
        }
    }
    pub fn truncate(mut self) -> Self {
        self.truncate = true;
        self
    }
    pub fn wrap(mut self) -> Self {
        self.truncate = false;
        self
    }
}
impl Widget for Label {
    fn show(self, ui: &mut Ui<'_, '_>, width: Option<f32>, enabled: bool) -> Response {
        let text = self.text;
        let mut item = ui.native.text(text.text).hoverable().disabled(!enabled);
        if let Some(width) = width {
            item = item.w(width);
        }
        if let Some(c) = text.color {
            item = item.text_color(color(c));
        }
        if let Some(size) = text.size {
            item = item.text_size(size);
        }
        if text.strong {
            item = item.font_semibold();
        }
        if text.mono {
            item = item.mono();
        }
        if self.truncate {
            item = item.truncate();
        }
        Response::new(item.response(), &ui.ctx)
    }
}
pub struct Button {
    text: RichText,
    icon: Option<crate::toolkit::IconName>,
    pub variant: crate::toolkit::ButtonVariant,
    pub full: bool,
    pub small: bool,
    pub left: bool,
    pub no_shrink: bool,
}
impl Button {
    pub fn new(text: impl Into<RichText>) -> Self {
        Self {
            text: text.into(),
            icon: None,
            variant: crate::toolkit::ButtonVariant::Outline,
            full: false,
            small: false,
            left: false,
            no_shrink: false,
        }
    }
    pub fn selected(mut self, selected: bool) -> Self {
        if selected {
            self.variant = crate::toolkit::ButtonVariant::Primary;
        }
        self
    }
    pub fn icon(mut self, icon: crate::toolkit::IconName) -> Self {
        self.icon = Some(icon);
        self
    }
}
impl Widget for Button {
    fn show(self, ui: &mut Ui<'_, '_>, width: Option<f32>, enabled: bool) -> Response {
        let text = self.text;
        let ctx = ui.ctx.clone();
        let show = |native: &mut crate::toolkit::Ui<'_>, label: &str| {
            let mut b = native
                .button(label)
                .aria_label(&text.text)
                .variant(self.variant)
                .disabled(!enabled);
            if self.full || self.left {
                b = b.w_fill();
            } else if let Some(width) = width {
                b = b.w(width);
            }
            if self.small {
                b = b.small();
            }
            if self.no_shrink {
                b = b.no_shrink();
            }
            if !self.left
                && let Some(icon) = self.icon
            {
                b = b.icon(icon);
            }
            b.response()
        };
        let response = if self.left {
            let t = ui.native.theme();
            let c = if !enabled {
                t.muted_foreground
            } else if self.variant == crate::toolkit::ButtonVariant::Primary {
                t.accent_foreground
            } else {
                t.foreground
            };
            ui.native
                .stack()
                .w_fill()
                .h(if self.small {
                    t.control_height_sm
                } else {
                    t.control_height
                })
                .children(|native| {
                    let response = show(native, "");
                    native
                        .row()
                        .fill()
                        .px(12)
                        .gap(8)
                        .items_center()
                        .children(|native| {
                            if let Some(icon) = self.icon {
                                native.icon(icon).size(16).text_color(c).decorative();
                            }
                            let mut label =
                                native.text(&text.text).text_color(c).w_fill().truncate();
                            if text.strong {
                                label = label.font_semibold();
                            }
                            if let Some(size) = text.size {
                                label = label.text_size(size);
                            }
                            label.response();
                        });
                    response
                })
        } else {
            show(ui.native, &text.text)
        };
        Response::new(response, &ctx)
    }
}
pub struct TextEdit<'a> {
    value: &'a mut String,
    placeholder: String,
    multiline: bool,
    rows: u32,
    password: bool,
}
impl<'a> TextEdit<'a> {
    pub fn singleline(value: &'a mut String) -> Self {
        Self {
            value,
            placeholder: String::new(),
            multiline: false,
            rows: 4,
            password: false,
        }
    }
    pub fn hint_text(mut self, text: impl Display) -> Self {
        self.placeholder = text.to_string();
        self
    }
    pub fn password(mut self, password: bool) -> Self {
        self.password = password;
        self
    }
}
impl Widget for TextEdit<'_> {
    fn show(self, ui: &mut Ui<'_, '_>, width: Option<f32>, enabled: bool) -> Response {
        let mut item = ui
            .native
            .text_input(self.value)
            .placeholder(self.placeholder)
            .disabled(!enabled);
        if self.multiline {
            item = item.multiline(self.rows);
        }
        if self.password {
            item = item.password();
        }
        item = if let Some(width) = width.filter(|w| w.is_finite()) {
            item.w(width)
        } else {
            item.w_fill()
        };
        Response::new(item.response(), &ui.ctx)
    }
}
pub struct DragValue<'a, T> {
    value: &'a mut T,
    step: f64,
    min: f64,
    max: f64,
    decimals: usize,
    suffix: String,
}
impl<'a, T: crate::toolkit::Num> DragValue<'a, T> {
    pub fn new(value: &'a mut T) -> Self {
        Self {
            value,
            step: 1.0,
            min: -f64::MAX,
            max: f64::MAX,
            decimals: 6,
            suffix: String::new(),
        }
    }
    pub fn speed(mut self, step: impl Into<f64>) -> Self {
        self.step = step.into();
        self
    }
    pub fn suffix(mut self, suffix: impl Into<String>) -> Self {
        self.suffix = suffix.into();
        self
    }
    pub fn range(mut self, range: std::ops::RangeInclusive<impl Into<f64>>) -> Self {
        let (min, max) = range.into_inner();
        self.min = min.into();
        self.max = max.into();
        self
    }
    pub fn max_decimals(mut self, n: usize) -> Self {
        self.decimals = n;
        self
    }
}
impl<T: crate::toolkit::Num> Widget for DragValue<'_, T> {
    fn show(self, ui: &mut Ui<'_, '_>, width: Option<f32>, enabled: bool) -> Response {
        let total = width.unwrap_or(105.0) + if self.suffix.is_empty() { 0.0 } else { 25.0 };
        ui.container(
            crate::toolkit::Style::row().w(total).gap(6).items_center(),
            false,
            |ui| {
                let item = ui
                    .native
                    .number_input(self.value, T::from_f64(self.min)..=T::from_f64(self.max))
                    .step(T::from_f64(self.step))
                    .decimals(self.decimals)
                    .trim_zeros()
                    .steppers_hidden()
                    .disabled(!enabled)
                    .w_fill();
                let response = Response::new(item.response(), &ui.ctx);
                if !self.suffix.is_empty() {
                    ui.native.text(&self.suffix).muted();
                }
                response
            },
        )
        .inner
    }
}

pub struct Checkbox<'a> {
    value: &'a mut bool,
    label: String,
}
impl<'a> Checkbox<'a> {
    pub fn new(value: &'a mut bool, label: impl Display) -> Self {
        Self {
            value,
            label: label.to_string(),
        }
    }
}
impl Widget for Checkbox<'_> {
    fn show(self, ui: &mut Ui, width: Option<f32>, enabled: bool) -> Response {
        let _ = width;
        Response::new(
            ui.native
                .toggle(self.value, self.label)
                .disabled(!enabled)
                .response(),
            ui.ctx(),
        )
    }
}
