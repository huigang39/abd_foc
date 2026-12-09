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
    }
    if s.width == Sizing::Fill && parent == Direction::Row {
        d = d.flex_1().w(px(0.)).flex_shrink();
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
    if let Some(bg) = s.background {
        d = d.bg(gpui::Hsla::from(bg));
    }
    if let Some(c) = s.border_color {
        d = d
            .border(px(s.border_width))
            .border_color(gpui::Hsla::from(c));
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
            let offset = f32::from(handle.offset().y).abs();
            let max = f32::from(handle.max_offset().height);
            let previous = state.borrow().scroll_limits.get(&id).copied().unwrap_or(0.);
            if offset + 2. >= previous {
                handle.scroll_to_bottom();
            }
            state.borrow_mut().scroll_limits.insert(id, max);
        }
        let activity = state.clone();
        d = d.overflow_y_scroll().track_scroll(&handle).min_h(px(0.))
            .on_scroll_wheel(move |_, window, _| {
                activity.borrow_mut().scrollbar_activity.insert(id, Instant::now());
                window.refresh();
            });
    }
    match node.kind {
        Kind::Button | Kind::Tab | Kind::MenuItem | Kind::Sidebar => {
            let icon_only = node.text.is_empty() && node.icon.is_some();
            let sidebar_columns = matches!(node.kind, Kind::Sidebar) && !icon_only;
            let primary = matches!(node.variant, ButtonVariant::Primary | ButtonVariant::Success);
            let fill = if node.variant == ButtonVariant::Success { theme.success } else { theme.accent };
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
                .gap(px(if sidebar_columns { 0. } else { 6. }))
                .px(px(if icon_only { 0. } else { 10. }))
                .rounded(px(theme.radius))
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
            let invalid_outline =
                node.invalid && node.variant == ButtonVariant::Outline && matches!(node.kind, Kind::Button | Kind::Tab);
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
            if !node.trailing_icon {
                if let Some(icon) = node.icon {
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
                    let icon = crate::toolkit::icons::icon(icon, 16., fg).when_some(angle, |icon, angle| {
                        icon.with_transformation(gpui::Transformation::rotate(gpui::radians(angle)))
                    });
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
                        d.child(icon)
                    };
                }
            }
            if !node.text.is_empty() {
                d = d.child(
                    div()
                        .when(sidebar_columns, |d| d.flex_1().min_w(px(0.)).truncate())
                        .when(node.truncate, |d| d.truncate())
                        .child(node.text.clone()),
                );
            }
            if node.trailing_icon {
                if let Some(icon) = node.icon {
                    d = d.child(div().ml_auto().child(crate::toolkit::icons::icon(
                        icon,
                        14.,
                        theme.muted_foreground,
                    )));
                }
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
                        .when(sidebar_columns, |d| {
                            d.w(px(24.)).flex_shrink_0().text_right()
                        })
                        .when(!sidebar_columns, |d| d.ml_auto())
                        .text_size(px(11.))
                        .text_color(gpui::Hsla::from(theme.danger))
                        .child(node.value.clone()),
                );
            }
        }
        Kind::Text => {
            d = d
                .when(node.truncate, |d| d.truncate())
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
            let progress = state.borrow_mut().animate(hash((id, "switch")), if node.selected { 1. } else { 0. }, theme.motion);
            d = d.flex().flex_row().gap(px(8.)).items_center().cursor_pointer().child(
                div().relative().w(px(36.)).h(px(20.)).flex_shrink_0().rounded_full()
                    .bg(gpui::Hsla::from(theme.border_strong.mix(theme.accent, progress)))
                    .child(div().absolute().top(px(3.)).left(px(3. + 16. * progress))
                        .size(px(14.)).rounded_full().bg(gpui::Hsla::from(theme.accent_foreground)))
            );
            if !node.text.is_empty() {
                d = d.child(node.text.clone());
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
                d = d.child(node.text.clone());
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
                theme.surface.mix(theme.danger, if focused { 0.05 } else { 0.08 })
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
        Kind::Canvas => {
            let commands = node.commands.clone();
            d = d.overflow_hidden().child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, cx| crate::toolkit::paint::draw(&commands, bounds, window, cx),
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
            });
    }
    if node.interactive
        || !node.tooltip.trim().is_empty()
        || matches!(
            node.kind,
            Kind::Button | Kind::Tab | Kind::MenuItem | Kind::Sidebar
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
                    let offset = f32::from(handle.offset().y).abs().min(max);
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
                    let track_hitbox =
                        window.insert_hitbox(grab_bounds, gpui::HitboxBehavior::Normal);
                    let thumb_hitbox =
                        window.insert_hitbox(thumb_bounds, gpui::HitboxBehavior::Normal);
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
            .filter(|node| matches!(node.kind, Kind::Input))
            .map(|node| node.id)
            .collect();
        inputs.retain(|id, _| active.contains(id));
    }
    let pointer = state.clone();
    let press = state.clone();
    let release = state.clone();
    let release_out = state.clone();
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
        .on_mouse_move(move |event, window, _| {
            let mut state = pointer.borrow_mut();
            if state.input.down && !event.dragging() {
                state.release_pointer();
            }
            state.input.pointer = Some((event.position.x.into(), event.position.y.into()));
            state.input.shift = event.modifiers.shift;
            state.input.control = event.modifiers.control;
            state.set_slider(event.position.x.into());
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
            &state,
            inputs,
            window,
            cx,
            Direction::Column,
        ));
    }
    if overlays.iter().any(|&i| nodes[i].popup) {
        let state = state.clone();
        root = root.child(
            div()
                .id("popup-scrim")
                .absolute()
                .inset_0()
                .occlude()
                .when(overlays.iter().any(|&i| nodes[i].modal), |d| {
                    d.bg(gpui::rgba(0x00000038))
                })
                .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                    let mut state = state.borrow_mut();
                    state.open_popups.clear();
                    window.refresh();
                    cx.stop_propagation();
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
        let (x, y) = match n.overlay.unwrap_or(Place::At(0., 0.)) {
            Place::At(x, y) => {
                let size = state.borrow().size;
                let r = state.borrow().rects.get(&n.id).copied().unwrap_or_default();
                (x, y.clamp(12., (size.1 - r.h - 12.).max(12.)))
            }
            Place::Center => {
                let size = state.borrow().size;
                let w = if let Sizing::Fixed(w) = n.style.width {
                    w
                } else {
                    500.
                };
                let h = state.borrow().rects.get(&n.id).map_or(300., |r| r.h);
                ((size.0 - w) * 0.5, ((size.1 - h) * 0.5).max(24.))
            }
        };
        let progress = if n.popup {
            let mut state = state.borrow_mut();
            let now = state.now;
            let start = *state.popup_started.entry(n.id).or_insert(now);
            let t = if theme.motion > 0. {
                (now.saturating_duration_since(start).as_secs_f32() / theme.motion.min(0.12))
                    .min(1.)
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
        root = root.child(
            div()
                .absolute()
                .left(px(x))
                .top(px(y - (1. - progress) * 4.))
                .opacity(progress)
                .when(n.popup, |d| d.shadow_md())
                .child(element(
                    i,
                    &nodes,
                    &state,
                    inputs,
                    window,
                    cx,
                    Direction::Column,
                )),
        );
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
