use crate::toolkit::{input::TextInput, model::*};
use gpui::{
    AnyElement, App, Bounds, Div, Element, ElementId, Entity, GlobalElementId, InspectorElementId,
    LayoutId, MouseButton, Pixels, Stateful, Window, canvas, div, point, prelude::*, px,
};

struct TrackedElement {
    element: AnyElement,
    state: Rc<RefCell<State>>,
    id: u64,
}

impl IntoElement for TrackedElement {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for TrackedElement {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.element.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let visible = bounds.intersects(&window.content_mask().bounds);
        let rect = Rect::new(
            bounds.origin.x.into(),
            bounds.origin.y.into(),
            bounds.size.width.into(),
            bounds.size.height.into(),
        );
        {
            let mut state = self.state.borrow_mut();
            let visibility_changed = state.visible.insert(self.id, visible) != Some(visible);
            let changed = state.rects.insert(self.id, rect) != Some(rect);
            if changed || visibility_changed {
                state.waker.wake();
            }
        }
        self.element.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.element.paint(window, cx);
    }
}
use std::{
    cell::RefCell,
    collections::HashMap,
    rc::Rc,
    time::{Duration, Instant},
};

fn length(s: Sizing) -> gpui::Length {
    match s {
        Sizing::Fixed(v) => px(v.max(0.)).into(),
        Sizing::Fill => gpui::relative(1.).into(),
        Sizing::Fit => gpui::Length::Auto,
    }
}
pub(crate) fn element(
    i: usize,
    nodes: &[Node],
    state: &Rc<RefCell<State>>,
    inputs: &mut HashMap<u64, Entity<TextInput>>,
    window: &mut Window,
    cx: &mut App,
    parent: Direction,
) -> AnyElement {
    let node = &nodes[i];
    let s = &node.style;
    let theme = state.borrow().theme;
    let id = node.id;
    let mut d = div()
        .id(("node", id))
        .relative()
        .min_w(px(s.min_width))
        .min_h(px(s.min_height))
        .flex_shrink_0()
        .w(length(s.width))
        .h(length(s.height))
        .px(px(0.))
        .pt(px(s.padding.top))
        .pr(px(s.padding.right))
        .pb(px(s.padding.bottom))
        .pl(px(s.padding.left))
        .gap_x(px(s.gap_x))
        .gap_y(px(s.gap_y))
        .rounded(px(s.radius))
        .text_size(px(node.font_size))
        .line_height(px(node.font_size * 1.5))
        .when(node.popup || node.occlude, |d| {
            let move_state = state.clone();
            d.occlude().on_mouse_move(move |event, window, _| {
                let mut state = move_state.borrow_mut();
                if state.input.down && !event.dragging() {
                    state.release_pointer();
                }
                state.input.pointer = Some((event.position.x.into(), event.position.y.into()));
                state.input.shift = event.modifiers.shift;
                state.input.control = event.modifiers.control;
                window.refresh();
            })
        });
    if let Some(cursor) = node.cursor {
        d = d.cursor(match cursor {
            CursorIcon::Grab => gpui::CursorStyle::OpenHand,
            CursorIcon::Grabbing => gpui::CursorStyle::ClosedHand,
            CursorIcon::ResizeHorizontal => gpui::CursorStyle::ResizeLeftRight,
            CursorIcon::ResizeVertical => gpui::CursorStyle::ResizeUpDown,
        });
    } else if !node.disabled
        && (node.interactive
            || matches!(
                node.kind,
                Kind::Button
                    | Kind::Tab
                    | Kind::MenuItem
                    | Kind::Sidebar
                    | Kind::Checkbox
                    | Kind::Switch
                    | Kind::Radio
            ))
    {
        d = d.cursor_pointer();
    }
    if s.width == Sizing::Fill && parent == Direction::Row {
        d = d.flex_1().w(px(0.)).flex_shrink();
    }
    if s.no_shrink {
        d = d.flex_shrink_0();
    }
    if s.height == Sizing::Fill && parent == Direction::Column {
        d = d.flex_1().h(gpui::Length::Auto).min_h(px(0.)).flex_shrink();
    }
    if let Some(max) = s.max_width {
        d = d.max_w(px(max));
    }
    if let Some(max) = s.max_height {
        d = d.max_h(px(max));
    }
    let interactive_hover = matches!(node.kind, Kind::Container)
        && node.interactive
        && !node.disabled
        && state.borrow().response(id).hovered;
    if let Some(bg) = s.background {
        let color = if interactive_hover {
            bg.mix(theme.accent, 0.06)
        } else {
            bg
        };
        d = d.bg(gpui::Hsla::from(color));
    } else if interactive_hover {
        d = d.bg(gpui::Hsla::from(theme.accent.alpha(0.06)));
    }
    if let Some(c) = s.border_color {
        let color = if interactive_hover {
            c.mix(theme.accent, 0.35)
        } else {
            c
        };
        d = d
            .border(px(s.border_width))
            .border_color(gpui::Hsla::from(color));
    }
    d = d.text_color(gpui::Hsla::from(node.color.unwrap_or(theme.foreground)));
    if node.bold {
        d = d.font_weight(gpui::FontWeight::SEMIBOLD);
    }
    if node.mono {
        d = d.font_family("Maple Mono CN");
    }
    match s.direction {
        Direction::Row => d = d.flex().flex_row(),
        Direction::Column => d = d.flex().flex_col(),
        Direction::Grid => d = d.grid().grid_cols(s.columns.max(1) as u16),
        Direction::Stack => {}
    }
    d = match s.align {
        Align::Start => d.items_start(),
        Align::Center => d.items_center(),
        Align::End => d.items_end(),
        Align::Stretch => d,
    };
    d = match s.justify {
        Align::Center => d.justify_center(),
        Align::End => d.justify_end(),
        _ => d,
    };
    if node.reveal < 0.999 {
        d = d
            .h(px(content_height(i, nodes) * node.reveal))
            .min_h(px(0.))
            .overflow_hidden();
    }
    if s.clip {
        d = d.overflow_hidden();
    }
    if s.wrap {
        d = d.flex_wrap();
    }
    if s.scroll {
        let handle = state.borrow_mut().scrolls.entry(id).or_default().clone();
        if s.height == Sizing::Fit {
            d = d.h(px(
                content_height(i, nodes).min(s.max_height.unwrap_or(400.))
            ));
        }
        if node.follow {
            let offset = (-f32::from(handle.offset().y)).max(0.);
            let max = f32::from(handle.max_offset().height);
            let previous = state.borrow().scroll_limits.get(&id).copied().unwrap_or(0.);
            if offset + 2. >= previous {
                handle.scroll_to_bottom();
            }
            state.borrow_mut().scroll_limits.insert(id, max);
        }
        let activity = state.clone();
        let wheel_handle = handle.clone();
        let bounded = s.max_height.is_some();
        d = d
            .overflow_y_scroll()
            .track_scroll(&handle)
            .min_h(px(0.))
            .on_scroll_wheel(move |event, window, cx| {
                let max = f32::from(wheel_handle.max_offset().height);
                let delta = event.delta.pixel_delta(window.line_height());
                let applied_y = if delta.y != px(0.0) {
                    f32::from(delta.y)
                } else {
                    f32::from(delta.x)
                };
                let raw_y = f32::from(wheel_handle.offset().y);
                let prev_y = (raw_y - applied_y).clamp(-max, 0.0);
                let next_y = (prev_y + applied_y).clamp(-max, 0.0);
                wheel_handle.set_offset(point(px(0.0), px(next_y)));
                activity
                    .borrow_mut()
                    .scrollbar_activity
                    .insert(id, Instant::now());
                window.refresh();
                if max > 1.0 && ((next_y - prev_y).abs() > 0.01 || bounded) {
                    cx.stop_propagation();
                }
            });
    }
    if s.scroll_x {
        let handle = state.borrow_mut().scrolls.entry(id).or_default().clone();
        let activity = state.clone();
        let wheel_handle = handle.clone();
        d = d
            .overflow_x_scroll()
            .track_scroll(&handle)
            .min_w(px(0.))
            .on_scroll_wheel(move |event, window, cx| {
                let max = f32::from(wheel_handle.max_offset().width);
                let delta = event.delta.pixel_delta(window.line_height());
                let applied_x = if delta.x != px(0.0) {
                    f32::from(delta.x)
                } else {
                    f32::from(delta.y)
                };
                let raw_x = f32::from(wheel_handle.offset().x);
                let prev_x = (raw_x - applied_x).clamp(-max, 0.0);
                let next_x = (prev_x + applied_x).clamp(-max, 0.0);
                wheel_handle.set_offset(point(px(next_x), px(0.0)));
                activity
                    .borrow_mut()
                    .scrollbar_activity
                    .insert(id, Instant::now());
                window.refresh();
                if max > 1.0 && (next_x - prev_x).abs() > 0.01 {
                    cx.stop_propagation();
                }
            });
        let pan = state.clone();
        d = d.on_mouse_down(MouseButton::Middle, move |event, window, _| {
            let mut state = pan.borrow_mut();
            let x: f32 = event.position.x.into();
            state.input.middle_origin = Some((x, event.position.y.into()));
            let offset = state
                .scrolls
                .get(&id)
                .map_or(0.0, |handle| -f32::from(handle.offset().x));
            state.middle_pan = Some((id, x, offset));
            window.refresh();
        });
    }
    match node.kind {
        Kind::Button | Kind::Tab | Kind::MenuItem | Kind::Sidebar => {
            let icon_only = node.text.is_empty() && node.icon.is_some();
            let sidebar_columns = matches!(node.kind, Kind::Sidebar) && !icon_only;
            let constrained =
                !matches!(s.width, Sizing::Fit) || s.max_width.is_some() || node.truncate;
            let primary = matches!(
                node.variant,
                ButtonVariant::Primary | ButtonVariant::Success
            );
            let fill = if node.variant == ButtonVariant::Success {
                theme.success
            } else {
                theme.accent
            };
            let danger = node.variant == ButtonVariant::Danger;
            let fg = if danger {
                theme.danger
            } else if primary {
                theme.accent_foreground
            } else if node.selected {
                theme.accent
            } else {
                node.color.unwrap_or(theme.foreground)
            };
            d = d
                .flex()
                .flex_row()
                .items_center()
                .overflow_hidden()
                .gap(px(if sidebar_columns { 0. } else { 7. }))
                .px(px(if icon_only { 0. } else { 13. }))
                .rounded(px(theme.radius))
                .when(
                    (primary || danger) && matches!(node.kind, Kind::Button),
                    |d| d.font_weight(gpui::FontWeight::SEMIBOLD),
                )
                .text_color(gpui::Hsla::from(fg));
            if (matches!(node.kind, Kind::Button | Kind::Tab) && !node.align_left)
                || (matches!(node.kind, Kind::Sidebar) && icon_only)
            {
                d = d.justify_center();
            }
            let hovered = state.borrow().events.hovered == Some(id)
                || matches!(node.kind, Kind::MenuItem) && state.borrow().events.focused == Some(id);
            let hover = state.borrow_mut().animate(
                hash((id, "hover")),
                if hovered && !node.disabled { 1. } else { 0. },
                theme.motion.min(0.12),
            );
            let pressed = state.borrow().input.down && state.borrow().events.pressed == Some(id);
            let press = state.borrow_mut().animate(
                hash((id, "press")),
                if pressed { 1. } else { 0. },
                theme.motion.min(0.07),
            );
            let selected = state.borrow_mut().animate(
                hash((id, "selection")),
                if node.selected { 1. } else { 0. },
                theme.motion,
            );
            let invalid_outline = node.invalid
                && node.variant == ButtonVariant::Outline
                && matches!(node.kind, Kind::Button | Kind::Tab);
            let base = if primary {
                fill
            } else if danger {
                theme.danger.alpha(0.12)
            } else if invalid_outline {
                theme.danger.alpha(0.08)
            } else if node.navigation {
                Color::TRANSPARENT
            } else if node.selected {
                theme.accent.alpha(0.12 * selected)
            } else {
                Color::TRANSPARENT
            };
            let over = if primary {
                fill.mix(theme.foreground, 0.09)
            } else if danger {
                theme.danger.alpha(0.2)
            } else if invalid_outline {
                theme.danger.alpha(0.14)
            } else if node.selected && !node.navigation {
                theme.accent.alpha(0.18)
            } else {
                theme.muted
            };
            d = d.bg(gpui::Hsla::from(
                base.mix(over, hover).mix(theme.border, press * 0.2),
            ));
            if node.navigation && node.selected {
                d = d.child(
                    div()
                        .absolute()
                        .left(px(10.))
                        .right(px(10.))
                        .bottom(px(0.))
                        .h(px(2.))
                        .rounded_full()
                        .bg(gpui::Hsla::from(theme.accent)),
                );
            }
            if matches!(node.kind, Kind::Sidebar) && node.selected {
                d = d.child(
                    div()
                        .absolute()
                        .left(px(0.))
                        .top(px(8.))
                        .bottom(px(8.))
                        .w(px(3.))
                        .rounded_full()
                        .bg(gpui::Hsla::from(theme.accent)),
                );
            }
            if node.variant == ButtonVariant::Outline
                && matches!(node.kind, Kind::Button | Kind::Tab)
            {
                d = d.border_1().border_color(gpui::Hsla::from(if node.invalid {
                    theme.danger
                } else {
                    theme.border.mix(theme.border_strong, hover)
                }));
            }
            if !node.disabled {
                d = d.cursor_pointer();
            }
            if !node.trailing_icon
                && let Some(icon) = node.icon {
                    let angle = node.expanded.map(|open| {
                        state.borrow_mut().animate(
                            hash((id, "chevron")),
                            if open {
                                0.
                            } else {
                                -std::f32::consts::FRAC_PI_2
                            },
                            theme.motion,
                        )
                    });
                    let icon = crate::toolkit::icons::icon(icon, 16., fg).when_some(
                        angle,
                        |icon, angle| {
                            icon.with_transformation(gpui::Transformation::rotate(gpui::radians(
                                angle,
                            )))
                        },
                    );
                    d = if sidebar_columns {
                        d.child(
                            div()
                                .w(px(16.))
                                .h(px(16.))
                                .mr(px(8.))
                                .flex_shrink_0()
                                .child(icon),
                        )
                    } else {
                        d.child(div().flex_shrink_0().child(icon))
                    };
                }
            if !node.text.is_empty() {
                let fill_text = (sidebar_columns
                    || (constrained && (node.trailing_icon || node.align_left)))
                    && node.description.is_empty();
                d = d.child(
                    div()
                        .whitespace_nowrap()
                        .when(fill_text, |d| d.flex_1())
                        .when(constrained, |d| d.min_w(px(0.)).flex_shrink().truncate())
                        .child(node.text.clone()),
                );
            }
            if !node.description.is_empty() {
                let desc_color = if primary {
                    theme.accent_foreground.alpha(0.84)
                } else if node.selected {
                    theme.accent.alpha(0.88)
                } else {
                    theme.muted_foreground
                };
                d = d.child(
                    div()
                        .ml_auto()
                        .pl(px(16.))
                        .when(node.trailing_icon && node.icon.is_some(), |d| d.pr(px(4.)))
                        .whitespace_nowrap()
                        .flex_shrink_0()
                        .text_color(gpui::Hsla::from(desc_color))
                        .child(node.description.clone()),
                );
            }
            if node.trailing_icon
                && let Some(icon) = node.icon {
                    let ml_auto = node.description.is_empty();
                    d = d.child(
                        div()
                            .when(ml_auto, |d| d.ml_auto())
                            .flex_shrink_0()
                            .child(crate::toolkit::icons::icon(
                                icon,
                                14.,
                                theme.muted_foreground,
                            )),
                    );
                }
            if node.indicator {
                d = d.child(
                    div()
                        .absolute()
                        .right(px(5.))
                        .top(px(4.))
                        .size(px(6.))
                        .rounded_full()
                        .bg(gpui::Hsla::from(theme.accent)),
                );
            }
            if !node.value.is_empty() {
                d = d.child(
                    div()
                        .flex_shrink_0()
                        .when(sidebar_columns, |d| d.w(px(24.)).text_right())
                        .when(!sidebar_columns, |d| d.ml_auto())
                        .text_size(px(11.))
                        .text_color(gpui::Hsla::from(theme.danger))
                        .child(node.value.clone()),
                );
            }
        }
        Kind::Text => {
            d = d
                .when(node.truncate, |d| d.min_w(px(0.)).truncate())
                .child(node.text.clone());
        }
        Kind::Icon => {
            if let Some(icon) = node.icon {
                let size = if let Sizing::Fixed(v) = s.width {
                    v
                } else {
                    16.
                };
                d = d.child(crate::toolkit::icons::icon(
                    icon,
                    size,
                    node.color.unwrap_or(theme.foreground),
                ));
            }
        }
        Kind::Switch => {
            let progress = state.borrow_mut().animate(
                hash((id, "switch")),
                if node.selected { 1. } else { 0. },
                theme.motion,
            );
            d = d
                .flex()
                .flex_row()
                .gap(px(8.))
                .items_center()
                .cursor_pointer()
                .child(
                    div()
                        .relative()
                        .w(px(36.))
                        .h(px(20.))
                        .flex_shrink_0()
                        .rounded_full()
                        .bg(gpui::Hsla::from(
                            theme.border_strong.mix(theme.accent, progress),
                        ))
                        .child(
                            div()
                                .absolute()
                                .top(px(3.))
                                .left(px(3. + 16. * progress))
                                .size(px(14.))
                                .rounded_full()
                                .bg(gpui::Hsla::from(theme.accent_foreground)),
                        ),
                );
            if !node.text.is_empty() {
                d = d.child(div().whitespace_nowrap().child(node.text.clone()));
            }
            if !node.description.is_empty() {
                d = d.child(
                    div()
                        .ml_auto()
                        .pl(px(16.))
                        .whitespace_nowrap()
                        .text_color(gpui::Hsla::from(theme.muted_foreground))
                        .child(node.description.clone()),
                );
            }
        }
        Kind::Checkbox | Kind::Radio => {
            let selected = node.selected;
            let radio = matches!(node.kind, Kind::Radio);
            let accent = theme.accent;
            d = d
                .flex()
                .flex_row()
                .gap(px(8.))
                .items_center()
                .cursor_pointer();
            d = d.child(
                div()
                    .size(px(16.))
                    .rounded(px(if radio { 8. } else { 3. }))
                    .border_1()
                    .border_color(gpui::Hsla::from(if selected {
                        accent
                    } else {
                        theme.border_strong
                    }))
                    .bg(gpui::Hsla::from(if selected {
                        accent
                    } else {
                        theme.surface
                    }))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(selected, |d| {
                        d.child(
                            div()
                                .text_size(px(12.))
                                .text_color(gpui::Hsla::from(theme.accent_foreground))
                                .child(if radio { "•" } else { "✓" }),
                        )
                    }),
            );
            if !node.text.is_empty() {
                d = d.child(div().whitespace_nowrap().child(node.text.clone()));
            }
            if !node.description.is_empty() {
                d = d.child(
                    div()
                        .ml_auto()
                        .pl(px(16.))
                        .whitespace_nowrap()
                        .text_color(gpui::Hsla::from(theme.muted_foreground))
                        .child(node.description.clone()),
                );
            }
        }
        Kind::Slider => {
            let (min, max) = node.range.unwrap_or((0., 1.));
            let value = node.value.parse::<f64>().unwrap_or(min);
            let fraction = ((value - min) / (max - min)).clamp(0., 1.) as f32;
            d = d.cursor_pointer().flex().items_center().px(px(8.)).child(
                div()
                    .relative()
                    .w_full()
                    .h(px(4.))
                    .rounded(px(2.))
                    .bg(gpui::Hsla::from(theme.border))
                    .child(
                        div()
                            .h_full()
                            .w(gpui::relative(fraction))
                            .bg(gpui::Hsla::from(theme.accent))
                            .rounded(px(2.)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(gpui::relative(fraction))
                            .ml(px(-6.))
                            .top(px(-4.))
                            .size(px(12.))
                            .rounded(px(6.))
                            .bg(gpui::Hsla::from(theme.accent)),
                    ),
            );
            let slider = state.clone();
            let step = node.step;
            d = d.on_mouse_down(MouseButton::Left, move |e, w, cx| {
                let mut state = slider.borrow_mut();
                state.events.focused = Some(id);
                state.slider_drag = Some((id, min, max, step));
                state.set_slider(e.position.x.into());
                w.refresh();
                cx.stop_propagation();
            });
        }
        Kind::Input => {
            let input = inputs
                .entry(id)
                .or_insert_with(|| {
                    cx.new(|cx| TextInput::new(id, node.value.clone(), state.clone(), cx))
                })
                .clone();
            input.update(cx, |input, _| {
                input.theme = theme;
                input.disabled = node.disabled;
                input.mono = node.mono;
                input.password = node.password;
                input.idle_text = node.idle_text.clone().map(Into::into);
                input.commit_on_enter = node.commit_on_enter;
                input.placeholder = node.placeholder.clone().into();
                input.sync(&node.value, window);
            });
            let focused = input.read(cx).focus_handle.is_focused(window);
            let border_color = if node.invalid {
                theme.danger
            } else if focused {
                theme.accent
            } else {
                s.border_color.unwrap_or(theme.border)
            };
            let bg_color = if node.disabled {
                theme.muted
            } else if node.invalid {
                theme
                    .surface
                    .mix(theme.danger, if focused { 0.05 } else { 0.08 })
            } else {
                theme.surface
            };
            d = d
                .flex()
                .flex_row()
                .items_center()
                .px(px(10.))
                .border_1()
                .border_color(gpui::Hsla::from(border_color))
                .rounded(px(theme.radius))
                .bg(gpui::Hsla::from(bg_color))
                .overflow_hidden()
                .child(input);
        }
        Kind::ValueSlider => {
            let input = inputs
                .entry(id)
                .or_insert_with(|| {
                    cx.new(|cx| TextInput::new(id, node.value.clone(), state.clone(), cx))
                })
                .clone();
            input.update(cx, |input, _| {
                input.theme = theme;
                input.disabled = node.disabled;
                input.mono = node.mono;
                input.password = node.password;
                input.idle_text = node.idle_text.clone().map(Into::into);
                input.commit_on_enter = node.commit_on_enter;
                input.placeholder = node.placeholder.clone().into();
                input.sync(&node.value, window);
            });
            if state.borrow().pending_focus_input == Some(id) {
                state.borrow_mut().pending_focus_input = None;
                if !node.disabled {
                    input.update(cx, |ti, cx| ti.begin_edit(&node.value, window, cx));
                }
            }
            let focused = !node.disabled && input.read(cx).focus_handle.is_focused(window);
            if focused {
                let border_color = if node.invalid {
                    theme.danger
                } else {
                    theme.accent
                };
                let bg_color = if node.invalid {
                    theme.surface.mix(theme.danger, 0.05)
                } else {
                    theme.surface
                };
                d = d
                    .flex()
                    .flex_row()
                    .items_center()
                    .px(px(10.))
                    .border_1()
                    .border_color(gpui::Hsla::from(border_color))
                    .rounded(px(theme.radius))
                    .bg(gpui::Hsla::from(bg_color))
                    .overflow_hidden()
                    .child(input);
            } else {
                let active_drag = state.borrow().value_slider_drag.filter(|dr| dr.id == id);
                let is_dragging = active_drag.is_some_and(|dr| dr.moved);
                let hovered =
                    !node.disabled && (is_dragging || state.borrow().events.hovered == Some(id));
                let (clamp_min, clamp_max) = node.range.unwrap_or((-f64::MAX, f64::MAX));
                let (v_min, v_max) = active_drag
                    .filter(|dr| dr.moved)
                    .map(|dr| (dr.visual_min, dr.visual_max))
                    .or(node.visual_range)
                    .or_else(|| {
                        node.range.filter(|(a, b)| {
                            a.is_finite() && b.is_finite() && (*b - *a).abs() < 1e9
                        })
                    })
                    .unwrap_or((-10.0, 10.0));
                let span = (v_max - v_min).max(1e-9);
                let val = node.value.parse::<f64>().unwrap_or(0.0);
                let frac = ((val - v_min) / span).clamp(0.0, 1.0) as f32;
                let bipolar = v_min < -1e-9 && v_max > 1e-9;
                let zero_frac = if bipolar {
                    ((-v_min) / span).clamp(0.0, 1.0) as f32
                } else {
                    0.0
                };
                let (fill_left, fill_width) = if bipolar {
                    (zero_frac.min(frac), (frac - zero_frac).abs())
                } else {
                    (0.0, frac)
                };
                let border_color = if node.invalid {
                    theme.danger
                } else if is_dragging {
                    theme.accent
                } else if hovered {
                    theme.border_strong.mix(theme.accent, 0.4)
                } else {
                    s.border_color.unwrap_or(theme.border)
                };
                let bg_color = if node.disabled {
                    theme.muted
                } else if node.invalid {
                    theme.surface.mix(theme.danger, 0.08)
                } else {
                    theme.muted.mix(theme.surface, 0.52)
                };
                let fill_alpha = if is_dragging {
                    0.30
                } else if hovered {
                    0.24
                } else {
                    0.17
                };
                let edge_alpha = if is_dragging {
                    0.88
                } else if hovered {
                    0.65
                } else {
                    0.45
                };
                let display_val = node.idle_text.clone().unwrap_or_else(|| node.value.clone());
                d = d
                    .flex()
                    .flex_row()
                    .items_center()
                    .border_1()
                    .border_color(gpui::Hsla::from(border_color))
                    .rounded(px(theme.radius))
                    .bg(gpui::Hsla::from(bg_color))
                    .overflow_hidden()
                    .when(!node.disabled, |d| {
                        d.cursor(gpui::CursorStyle::ResizeLeftRight)
                    })
                    .when(bipolar, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left(gpui::relative(zero_frac))
                                .top(px(5.))
                                .bottom(px(5.))
                                .w(px(1.))
                                .bg(gpui::Hsla::from(theme.border_strong.alpha(0.55))),
                        )
                    })
                    .when(fill_width > 0.002, |d| {
                        d.child(
                            div()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .left(gpui::relative(fill_left))
                                .w(gpui::relative(fill_width))
                                .bg(gpui::Hsla::from(theme.accent.alpha(fill_alpha))),
                        )
                    })
                    .when(fill_width > 0.002 || is_dragging, |d| {
                        d.child(
                            div()
                                .absolute()
                                .top(px(2.))
                                .bottom(px(2.))
                                .left(gpui::relative(frac))
                                .ml(px(if frac > 0.98 { -2. } else { -1. }))
                                .w(px(2.))
                                .rounded(px(1.))
                                .bg(gpui::Hsla::from(theme.accent.alpha(edge_alpha))),
                        )
                    })
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .h_full()
                            .px(px(10.))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(4.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .truncate()
                                    .font_family("Maple Mono CN")
                                    .text_size(px(13.))
                                    .text_color(gpui::Hsla::from(theme.foreground))
                                    .child(display_val),
                            )
                            .when(!node.disabled, |d| {
                                d.child(
                                    div()
                                        .flex_shrink_0()
                                        .text_size(px(11.))
                                        .text_color(gpui::Hsla::from(theme.muted_foreground.alpha(
                                            if is_dragging || hovered { 0.85 } else { 0.38 },
                                        )))
                                        .child("‹›"),
                                )
                            }),
                    );
                if !node.disabled {
                    let drag_state = state.clone();
                    let step = node.step;
                    let decimals = node.decimals;
                    d = d.on_mouse_down(MouseButton::Left, move |e, w, cx| {
                        let mut st = drag_state.borrow_mut();
                        if let Some(focus) = &st.root_focus {
                            w.focus(focus);
                        }
                        st.events.focused = None;
                        let start_x: f32 = e.position.x.into();
                        st.value_slider_drag = Some(ValueSliderDrag {
                            id,
                            start_x,
                            last_x: start_x,
                            current_value: val,
                            visual_min: v_min,
                            visual_max: v_max,
                            clamp_min,
                            clamp_max,
                            step,
                            decimals,
                            moved: false,
                        });
                        w.refresh();
                        cx.stop_propagation();
                    });
                }
            }
        }
        Kind::Canvas => {
            let commands = node.commands.clone();
            d = d.overflow_hidden().child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, cx| {
                        crate::toolkit::paint::draw(&commands, bounds, window, cx)
                    },
                )
                .absolute()
                .size_full(),
            );
        }
        _ => {}
    }
    for &child in &node.children {
        let e = element(child, nodes, state, inputs, window, cx, s.direction);
        d = if s.direction == Direction::Stack {
            d.child(div().absolute().inset_0().child(e))
        } else {
            d.child(e)
        };
    }
    if node.disabled && !matches!(node.kind, Kind::Container) {
        d = d.opacity(0.5);
    }
    if node.grab_wheel && !node.disabled {
        let wheel = state.clone();
        d = d.on_scroll_wheel(move |event, window, cx| {
            let mut state = wheel.borrow_mut();
            state.input.pointer = Some((event.position.x.into(), event.position.y.into()));
            state.input.scroll += f32::from(event.delta.pixel_delta(px(20.)).y);
            state.input.shift = event.modifiers.shift;
            state.input.control = event.modifiers.control;
            window.refresh();
            cx.stop_propagation();
        });
    }
    if !node.disabled
        && (node.interactive
            || !matches!(
                node.kind,
                Kind::Input
                    | Kind::ValueSlider
                    | Kind::Text
                    | Kind::Container
                    | Kind::TabList
                    | Kind::Icon
                    | Kind::Slider
            ))
    {
        let click = state.clone();
        let press = state.clone();
        let secondary = state.clone();
        let middle = state.clone();
        let middle_up = state.clone();
        d = d
            .on_click(move |event, window, cx| {
                let mut state = click.borrow_mut();
                state.events.clicked.insert(id);
                state.events.focused = Some(id);
                if event.click_count() > 1 {
                    state.events.double.insert(id);
                }
                window.refresh();
                cx.stop_propagation();
            })
            .on_mouse_down(MouseButton::Left, move |e, window, _| {
                let mut state = press.borrow_mut();
                if let Some(focus) = &state.root_focus {
                    window.focus(focus);
                }
                state.events.pressed = Some(id);
                state.events.focused = Some(id);
                state.input.pressed = true;
                state.input.down = true;
                state.input.pointer = Some((e.position.x.into(), e.position.y.into()));
                state.input.press_origin = state.input.pointer;
                state.input.control = e.modifiers.control;
                state.input.shift = e.modifiers.shift;
                window.refresh();
            })
            .on_mouse_down(MouseButton::Right, move |e, window, _| {
                let mut state = secondary.borrow_mut();
                state.input.secondary = true;
                state.input.secondary_down = true;
                state.input.pointer = Some((e.position.x.into(), e.position.y.into()));
                state.input.secondary_origin = state.input.pointer;
                state.input.control = e.modifiers.control;
                state.input.shift = e.modifiers.shift;
                window.refresh();
            })
            .on_mouse_down(MouseButton::Middle, move |e, window, _| {
                let mut state = middle.borrow_mut();
                state.input.middle_origin = Some((e.position.x.into(), e.position.y.into()));
                window.refresh();
            })
            .on_mouse_up(MouseButton::Middle, move |e, window, cx| {
                let mut state = middle_up.borrow_mut();
                let released = (f32::from(e.position.x), f32::from(e.position.y));
                if let Some((origin_x, origin_y)) = state.input.middle_origin
                    && (released.0 - origin_x).abs() <= 4.0
                    && (released.1 - origin_y).abs() <= 4.0
                {
                    state.events.middle.insert(id);
                }
                state.input.middle_origin = None;
                window.refresh();
                cx.stop_propagation();
            });
    }
    if node.interactive
        || !node.tooltip.trim().is_empty()
        || matches!(
            node.kind,
            Kind::Button | Kind::Tab | Kind::MenuItem | Kind::Sidebar | Kind::ValueSlider
        )
    {
        let text = node.tooltip.clone();
        let hover = state.clone();
        d = d.on_hover(move |hovered, window, cx| {
            let mut state = hover.borrow_mut();
            if *hovered {
                state.events.hovered = Some(id);
            } else if state.events.hovered == Some(id) {
                state.events.hovered = None;
            }
            if *hovered && !text.trim().is_empty() {
                let rect = state.rects.get(&id).copied().unwrap_or_default();
                state.tooltip = Some((id, Instant::now(), text.clone(), rect));
                window
                    .spawn(cx, async move |cx| {
                        cx.background_executor()
                            .timer(Duration::from_millis(600))
                            .await;
                        cx.update(|window, _| window.refresh()).ok();
                    })
                    .detach();
            } else if state.tooltip.as_ref().is_some_and(|t| t.0 == id) {
                state.tooltip = None;
            }
            window.refresh();
        });
    }
    if s.scroll {
        let handle = state.borrow().scrolls.get(&id).cloned().unwrap_or_default();
        let drag = state.clone();
        let jump_handle = handle.clone();
        let bounded = s.max_height.is_some();
        let dragging_this = state
            .borrow()
            .scrollbar_drag
            .is_some_and(|(target, _, _)| target == id);
        let opacity = {
            let mut state = state.borrow_mut();
            let viewport = handle.bounds();
            let hovered_box = state.input.pointer.is_some_and(|(px_x, px_y)| {
                f32::from(viewport.size.width) > 0.0
                    && px_x >= f32::from(viewport.left())
                    && px_x <= f32::from(viewport.right())
                    && px_y >= f32::from(viewport.top())
                    && px_y <= f32::from(viewport.bottom())
            });
            let recent_wheel = state
                .scrollbar_activity
                .get(&id)
                .is_some_and(|at| at.elapsed() < Duration::from_millis(900));
            let active = hovered_box || dragging_this || recent_wheel;
            if dragging_this || recent_wheel {
                state.animating = true;
            }
            let target = if active {
                1.0
            } else if bounded {
                0.55
            } else {
                0.0
            };
            state.animate(hash((id, "scrollbar-opacity")), target, 0.18)
        };
        d = d.child(
            canvas(
                move |_, window, _| {
                    let viewport = handle.bounds();
                    let height = f32::from(viewport.size.height);
                    let max = f32::from(handle.max_offset().height);
                    if max <= 1.0 || height <= 8.0 || opacity < 0.01 {
                        return None;
                    }
                    let track_top = f32::from(viewport.top()) + 3.0;
                    let track_height = (height - 6.0).max(1.0);
                    let thumb = (track_height * height / (height + max))
                        .max(24.0)
                        .min(track_height);
                    let offset = (-f32::from(handle.offset().y)).clamp(0.0, max);
                    let thumb_top = track_top + (offset / max) * (track_height - thumb);
                    let track_bounds = gpui::Bounds::new(
                        point(viewport.right() - px(9.0), px(track_top)),
                        gpui::size(px(6.0), px(track_height)),
                    );
                    let grab_bounds = gpui::Bounds::new(
                        point(viewport.right() - px(12.0), px(track_top)),
                        gpui::size(px(10.0), px(track_height)),
                    );
                    let thumb_bounds = gpui::Bounds::new(
                        point(viewport.right() - px(9.0), px(thumb_top)),
                        gpui::size(px(6.0), px(thumb)),
                    );
                    let thumb_grab_bounds = gpui::Bounds::new(
                        point(viewport.right() - px(12.0), px(thumb_top)),
                        gpui::size(px(10.0), px(thumb)),
                    );
                    let track_hitbox =
                        window.insert_hitbox(grab_bounds, gpui::HitboxBehavior::Normal);
                    let thumb_hitbox =
                        window.insert_hitbox(thumb_grab_bounds, gpui::HitboxBehavior::Normal);
                    Some((
                        track_bounds,
                        thumb_bounds,
                        track_hitbox,
                        thumb_hitbox,
                        offset,
                        max,
                        track_top,
                        track_height,
                        thumb,
                    ))
                },
                move |_, metrics, window, _| {
                    let Some((
                        track_bounds,
                        thumb_bounds,
                        track_hitbox,
                        thumb_hitbox,
                        offset,
                        max,
                        track_top,
                        track_height,
                        thumb,
                    )) = metrics
                    else {
                        return;
                    };
                    let track_hovered = track_hitbox.is_hovered(window);
                    let thumb_hovered = thumb_hitbox.is_hovered(window);
                    if bounded || track_hovered || dragging_this {
                        window.paint_quad(gpui::quad(
                            track_bounds,
                            px(3.0),
                            gpui::Hsla::from(theme.muted.alpha(opacity * 0.65)),
                            px(0.0),
                            gpui::transparent_black(),
                            gpui::BorderStyle::default(),
                        ));
                    }
                    let thumb_color = if dragging_this || thumb_hovered {
                        theme.accent.alpha(0.78)
                    } else {
                        theme.muted_foreground.alpha(opacity * 0.48)
                    };
                    window.paint_quad(gpui::quad(
                        thumb_bounds,
                        px(3.0),
                        gpui::Hsla::from(thumb_color),
                        px(0.0),
                        gpui::transparent_black(),
                        gpui::BorderStyle::default(),
                    ));
                    window.set_cursor_style(gpui::CursorStyle::PointingHand, &track_hitbox);
                    let drag = drag.clone();
                    let jump_handle = jump_handle.clone();
                    let pressed_track = track_hitbox.clone();
                    let pressed_thumb = thumb_hitbox.clone();
                    window.on_mouse_event(
                        move |event: &gpui::MouseDownEvent, phase, window, cx| {
                            if phase.bubble()
                                && event.button == MouseButton::Left
                                && pressed_track.is_hovered(window)
                            {
                                let click_y: f32 = event.position.y.into();
                                let start_offset = if pressed_thumb.is_hovered(window) {
                                    offset
                                } else {
                                    let target = ((click_y - track_top - thumb * 0.5)
                                        / (track_height - thumb).max(1.0)
                                        * max)
                                        .clamp(0.0, max);
                                    jump_handle.set_offset(point(px(0.0), px(-target)));
                                    target
                                };
                                let mut state = drag.borrow_mut();
                                state.scrollbar_drag = Some((id, click_y, start_offset));
                                state.scrollbar_activity.insert(id, Instant::now());
                                window.refresh();
                                cx.stop_propagation();
                            }
                        },
                    );
                    window.on_mouse_event(move |_: &gpui::MouseMoveEvent, phase, window, _| {
                        if phase.bubble()
                            && (track_hitbox.is_hovered(window) != track_hovered
                                || thumb_hitbox.is_hovered(window) != thumb_hovered)
                        {
                            window.refresh();
                        }
                    });
                },
            )
            .absolute()
            .inset_0(),
        );
    }
    TrackedElement {
        element: d.into_any_element(),
        state: state.clone(),
        id,
    }
    .into_any_element()
}
fn content_height(i: usize, nodes: &[Node]) -> f32 {
    let n = &nodes[i];
    let s = &n.style;
    if let Sizing::Fixed(h) = s.height {
        return h;
    }
    let base = if n.children.is_empty() {
        if matches!(n.kind, Kind::Text) {
            n.font_size * 1.5
        } else {
            0.
        }
    } else if matches!(s.direction, Direction::Row | Direction::Stack) {
        n.children
            .iter()
            .map(|&i| content_height(i, nodes))
            .fold(0., f32::max)
    } else {
        n.children
            .iter()
            .map(|&i| content_height(i, nodes))
            .sum::<f32>()
            + s.gap_y * n.children.len().saturating_sub(1) as f32
    };
    (base + s.padding.top + s.padding.bottom).max(s.min_height)
}

pub(crate) fn scene(
    state: &Rc<RefCell<State>>,
    inputs: &mut HashMap<u64, Entity<TextInput>>,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let (nodes, roots, overlays, theme) = {
        let state = state.borrow();
        (
            state.nodes.clone(),
            state.roots.clone(),
            state.overlays.clone(),
            state.theme,
        )
    };
    if inputs.len() > STATE_CACHE_LIMIT {
        let active: std::collections::HashSet<_> = nodes
            .iter()
            .filter(|node| matches!(node.kind, Kind::Input | Kind::ValueSlider))
            .map(|node| node.id)
            .collect();
        inputs.retain(|id, _| active.contains(id));
    }
    let pointer = state.clone();
    let press = state.clone();
    let release = state.clone();
    let release_out = state.clone();
    let middle_out = state.clone();
    let secondary_out = state.clone();
    let mut root = div()
        .id("workbench")
        .relative()
        .flex()
        .flex_col()
        .size_full()
        .overflow_hidden()
        .bg(gpui::Hsla::from(theme.background))
        .text_color(gpui::Hsla::from(theme.foreground))
        .font_family("Maple Mono CN")
        .text_size(px(theme.font_size))
        .capture_any_mouse_down(move |event, window, _| {
            let mut state = press.borrow_mut();
            state.input.pointer = Some((event.position.x.into(), event.position.y.into()));
            if event.button == MouseButton::Left {
                state.input.press_origin = state.input.pointer;
                state.input.pressed = true;
                state.input.down = true;
            } else if event.button == MouseButton::Right {
                state.input.secondary_origin = state.input.pointer;
                state.input.secondary = true;
                state.input.secondary_down = true;
            } else if event.button == MouseButton::Middle {
                state.input.middle_origin = state.input.pointer;
            }
            window.refresh();
        })
        .capture_any_mouse_up(move |event, window, _| {
            let mut state = release.borrow_mut();
            state.input.pointer = Some((event.position.x.into(), event.position.y.into()));
            if event.button == MouseButton::Left {
                state.release_pointer();
            } else if event.button == MouseButton::Right {
                state.input.secondary_down = false;
                state.input.secondary_released = true;
            } else if event.button == MouseButton::Middle {
                state.middle_pan = None;
            }
            window.refresh();
        })
        .on_mouse_up_out(MouseButton::Left, move |event, window, _| {
            let mut state = release_out.borrow_mut();
            state.input.pointer = Some((event.position.x.into(), event.position.y.into()));
            state.release_pointer();
            window.refresh();
        })
        .on_mouse_up_out(MouseButton::Right, move |_, window, _| {
            let mut state = secondary_out.borrow_mut();
            state.input.secondary_down = false;
            state.input.secondary_released = true;
            window.refresh();
        })
        .on_mouse_up_out(MouseButton::Middle, move |_, window, _| {
            let mut state = middle_out.borrow_mut();
            state.middle_pan = None;
            state.input.middle_origin = None;
            window.refresh();
        })
        .on_mouse_move(move |event, window, _| {
            let mut state = pointer.borrow_mut();
            if state.input.down && !event.dragging() {
                state.release_pointer();
            }
            state.input.pointer = Some((event.position.x.into(), event.position.y.into()));
            state.input.shift = event.modifiers.shift;
            state.input.control = event.modifiers.control;
            state.set_slider(event.position.x.into());
            state.update_value_slider(event.position.x.into(), event.modifiers.shift);
            if let Some((id, start, offset)) = state.middle_pan
                && let Some(handle) = state.scrolls.get(&id).cloned()
            {
                let max = f32::from(handle.max_offset().width);
                let x = offset - (f32::from(event.position.x) - start);
                handle.set_offset(point(px(-x.clamp(0.0, max)), px(0.0)));
            }
            if let Some((id, start, offset)) = state.scrollbar_drag {
                state.scrollbar_activity.insert(id, Instant::now());
                if let Some(handle) = state.scrolls.get(&id) {
                    let height = f32::from(handle.bounds().size.height);
                    let track_height = (height - 6.0).max(1.0);
                    let max = f32::from(handle.max_offset().height);
                    let thumb = (track_height * height / (height + max))
                        .max(24.)
                        .min(track_height);
                    let y = offset
                        + (f32::from(event.position.y) - start) * max
                            / (track_height - thumb).max(1.);
                    handle.set_offset(point(px(0.), px(-y.clamp(0., max))));
                }
            }
            window.refresh();
        });
    for i in roots {
        root = root.child(element(
            i,
            &nodes,
            state,
            inputs,
            window,
            cx,
            Direction::Column,
        ));
    }
    if overlays.iter().any(|&i| nodes[i].popup) {
        let down_state = state.clone();
        let move_state = state.clone();
        let up_state = state.clone();
        let dragging_resize = !state.borrow().split_drag.is_empty();
        root = root.child(
            div()
                .id("popup-scrim")
                .absolute()
                .inset_0()
                .occlude()
                .when(dragging_resize, |d| {
                    d.cursor(gpui::CursorStyle::ResizeUpDown)
                })
                .when(overlays.iter().any(|&i| nodes[i].modal), |d| {
                    d.bg(gpui::rgba(0x00000038))
                })
                .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                    let mut state = down_state.borrow_mut();
                    state.open_popups.clear();
                    window.refresh();
                    cx.stop_propagation();
                })
                .on_mouse_move(move |event, window, _| {
                    let mut state = move_state.borrow_mut();
                    if state.input.down && !event.dragging() {
                        state.release_pointer();
                    }
                    state.input.pointer = Some((event.position.x.into(), event.position.y.into()));
                    state.input.shift = event.modifiers.shift;
                    state.input.control = event.modifiers.control;
                    if !state.split_drag.is_empty()
                        || state.scrollbar_drag.is_some()
                        || state.middle_pan.is_some()
                    {
                        window.refresh();
                    }
                })
                .on_mouse_up(gpui::MouseButton::Left, move |event, window, _| {
                    let mut state = up_state.borrow_mut();
                    state.input.pointer = Some((event.position.x.into(), event.position.y.into()));
                    state.release_pointer();
                    window.refresh();
                }),
        );
    }
    let live: std::collections::HashSet<_> = overlays.iter().map(|&i| nodes[i].id).collect();
    {
        let mut state = state.borrow_mut();
        state.popup_started.retain(|id, _| live.contains(id));
    }
    for i in overlays {
        let n = &nodes[i];
        let overlay_place = n.overlay.unwrap_or(Place::At(0., 0.));
        let is_above = matches!(overlay_place, Place::Above(..));
        let measured_h = state
            .borrow()
            .rects
            .get(&n.id)
            .map(|r| r.h)
            .filter(|h| *h > 1.0)
            .unwrap_or_else(|| content_height(i, &nodes) + 10.0);
        let (x, y) = match overlay_place {
            Place::At(x, y) => {
                let size = state.borrow().size;
                (x, y.clamp(12., (size.1 - measured_h - 12.).max(12.)))
            }
            Place::Above(x, anchor_top_y) => {
                let size = state.borrow().size;
                (
                    x,
                    (anchor_top_y - measured_h - 8.0)
                        .clamp(12., (size.1 - measured_h - 12.).max(12.)),
                )
            }
            Place::Center => {
                let size = state.borrow().size;
                let w = if let Sizing::Fixed(w) = n.style.width {
                    w
                } else {
                    500.
                };
                ((size.0 - w) * 0.5, ((size.1 - measured_h) * 0.5).max(24.))
            }
        };
        let progress = if n.popup {
            let mut state = state.borrow_mut();
            let now = state.now;
            let start = *state.popup_started.entry(n.id).or_insert(now);
            let duration = if is_above {
                theme.motion.max(0.18)
            } else {
                theme.motion.min(0.12)
            };
            let t = if duration > 0. {
                (now.saturating_duration_since(start).as_secs_f32() / duration).min(1.)
            } else {
                1.
            };
            if t < 1. {
                state.animating = true;
                state.waker.wake();
            }
            1. - (1. - t).powi(3)
        } else {
            1.
        };
        let child_el = element(
            i,
            &nodes,
            state,
            inputs,
            window,
            cx,
            Direction::Column,
        );
        if is_above && progress < 0.999 {
            let visible_h = (measured_h * (0.18 + 0.82 * progress)).max(8.0);
            let top_y = y + (measured_h - visible_h);
            root = root.child(
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(top_y))
                    .h(px(visible_h))
                    .overflow_hidden()
                    .opacity((0.15 + 0.85 * progress).min(1.0))
                    .when(n.popup, |d| d.shadow_md())
                    .child(div().mt(px((1.0 - progress) * 14.0)).child(child_el)),
            );
        } else {
            root = root.child(
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(if is_above {
                        y
                    } else {
                        y - (1. - progress) * 4.
                    }))
                    .opacity(progress)
                    .when(n.popup, |d| d.shadow_md())
                    .child(child_el),
            );
        }
    }
    {
        let mut state = state.borrow_mut();
        if let Some((id, _, _, _)) = state.tooltip.as_ref() {
            if let Some(n) = nodes
                .iter()
                .find(|n| n.id == *id && !n.tooltip.trim().is_empty())
            {
                let text = n.tooltip.clone();
                if let Some(t) = state.tooltip.as_mut() {
                    t.2 = text;
                }
            } else {
                state.tooltip = None;
            }
        }
    }
    if let Some((id, _, text, rect)) = state.borrow().tooltip.as_ref().filter(|t| {
        state.borrow().now.saturating_duration_since(t.1) >= Duration::from_millis(600)
            && !state.borrow().open_popups.contains(&t.0)
    }) {
        let size = state.borrow().size;
        let values = nodes
            .iter()
            .find(|n| n.id == *id)
            .map(|n| n.tooltip_values.as_slice())
            .unwrap_or_default();
        let rich = !values.is_empty();
        let height = if rich {
            44. + values.len() as f32 * 24.
        } else {
            22. + text.lines().count() as f32 * 18.
        };
        let width = if rich { 320. } else { 360. };
        let (left, top) = if rich {
            let (x, y) = state.borrow().input.pointer.unwrap_or((rect.x, rect.y));
            (
                if x + width + 24. > size.0 {
                    x - width - 16.
                } else {
                    x + 16.
                },
                y + 18.,
            )
        } else {
            (rect.x, rect.y + rect.h + 8.)
        };
        let mut tip = div()
            .absolute()
            .left(px(left.clamp(8., (size.0 - width - 8.).max(8.))))
            .top(px(top.min(size.1 - height - 8.).max(8.)))
            .max_w(px(width))
            .when(rich, |d| d.w(px(width)))
            .px(px(12.))
            .py(px(8.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .rounded(px(8.))
            .border_1()
            .border_color(gpui::Hsla::from(theme.border))
            .bg(gpui::Hsla::from(theme.surface.alpha(0.97)))
            .text_size(px(12.))
            .shadow_md()
            .child(
                div()
                    .when(rich, |d| {
                        d.font_family("Maple Mono CN")
                            .text_color(gpui::Hsla::from(theme.muted_foreground))
                    })
                    .child(text.clone()),
            );
        for (label, value, color) in values {
            tip = tip.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .h(px(18.))
                    .child(
                        div()
                            .size(px(6.))
                            .flex_shrink_0()
                            .rounded(px(2.))
                            .bg(gpui::Hsla::from(*color)),
                    )
                    .child(div().flex_1().min_w(px(0.)).truncate().child(label.clone()))
                    .child(
                        div()
                            .font_family("Maple Mono CN")
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(gpui::Hsla::from(*color))
                            .child(value.clone()),
                    ),
            );
        }
        root = root.child(tip);
    }

    root
}
