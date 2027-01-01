use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnTone {
    Primary,
    Outline,
    Ghost,
    Danger,
    Subtle,
}

pub fn estimate_label_width(label: &str) -> f32 {
    label
        .chars()
        .map(|c| {
            if matches!(c, '.' | ':' | ',' | ';' | '!' | '|' | ' ') {
                4.5
            } else if c.is_ascii() {
                7.5
            } else {
                13.0
            }
        })
        .sum::<f32>()
        .ceil()
}

pub fn estimate_action_btn_width(labels: &[&str], has_icon: bool, compact_pad: bool) -> f32 {
    let text_w = labels
        .iter()
        .map(|lbl| estimate_label_width(lbl))
        .fold(0.0_f32, f32::max);
    let chrome = if compact_pad {
        if has_icon { 35.0 } else { 18.0 }
    } else if has_icon {
        46.0
    } else {
        26.0
    };
    (text_w + chrome + 6.0).ceil()
}

pub fn estimate_compact_btn_width(labels: &[&str], has_icon: bool) -> f32 {
    let text_w = labels
        .iter()
        .map(|lbl| estimate_label_width(lbl))
        .fold(0.0_f32, f32::max);
    let chrome = if has_icon { 35.0 } else { 18.0 };
    (text_w + chrome + 6.0).ceil()
}

pub fn action_btn(
    label: impl Into<String>,
    icon: Option<&str>,
    tone: BtnTone,
    disabled: bool,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    action_btn_flex(label, icon, tone, disabled, false, false, on_click)
}

pub fn action_btn_fixed(
    width_px: f32,
    label: impl Into<String>,
    icon: Option<&str>,
    tone: BtnTone,
    disabled: bool,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    action_btn_build(
        label,
        icon,
        tone,
        disabled,
        false,
        false,
        Some(width_px),
        None,
        on_click,
    )
}

pub fn action_btn_flex_with_tooltip(
    label: impl Into<String>,
    icon: Option<&str>,
    tone: BtnTone,
    disabled: bool,
    tooltip: Option<&str>,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    action_btn_build(
        label, icon, tone, disabled, true, true, None, tooltip, on_click,
    )
}

pub fn action_btn_flex(
    label: impl Into<String>,
    icon: Option<&str>,
    tone: BtnTone,
    disabled: bool,
    flex_fill: bool,
    compact_pad: bool,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    action_btn_build(
        label,
        icon,
        tone,
        disabled,
        flex_fill,
        compact_pad,
        None,
        None,
        on_click,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn action_btn_fixed_opts(
    width_px: f32,
    label: impl Into<String>,
    icon: Option<&str>,
    tone: BtnTone,
    disabled: bool,
    compact_pad: bool,
    tooltip: Option<&str>,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    action_btn_build(
        label,
        icon,
        tone,
        disabled,
        false,
        compact_pad,
        Some(width_px),
        tooltip,
        on_click,
    )
}

#[allow(clippy::too_many_arguments)]
fn action_btn_build(
    label: impl Into<String>,
    icon: Option<&str>,
    tone: BtnTone,
    disabled: bool,
    flex_fill: bool,
    compact_pad: bool,
    fixed_width: Option<f32>,
    tooltip: Option<&str>,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    let lbl = label.into();
    let (bg, fg, border_c, hover_bg, hover_border, btn_cls) = match tone {
        BtnTone::Primary => (
            pal::primary(),
            pal::primary_fg(),
            pal::primary_border(),
            pal::primary_hover(),
            pal::primary(),
            crate::ui::theme::BTN_PRIMARY_HOVER_CLASS,
        ),
        BtnTone::Danger => (
            pal::DANGER_SOFT,
            pal::DANGER,
            pal::DANGER_BORDER,
            pal::DANGER_HOVER_BG,
            pal::DANGER,
            crate::ui::theme::BTN_DANGER_HOVER_CLASS,
        ),
        BtnTone::Subtle => (
            pal::MUTED_BG,
            pal::TEXT_PRIMARY,
            pal::control_border(),
            pal::HOVER_SURFACE,
            pal::brand_border(),
            crate::ui::theme::BTN_HOVER_CLASS,
        ),
        BtnTone::Ghost => (
            pal::HOVER_CLEAR,
            pal::TEXT_SECONDARY,
            pal::HOVER_CLEAR,
            pal::HOVER_SURFACE,
            pal::BORDER,
            crate::ui::theme::BTN_GHOST_HOVER_CLASS,
        ),
        BtnTone::Outline => (
            pal::RAISED_BG,
            pal::TEXT_PRIMARY,
            pal::control_border(),
            pal::HOVER_SURFACE,
            pal::brand_border(),
            crate::ui::theme::BTN_HOVER_CLASS,
        ),
    };

    let mut row = view()
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .when(flex_fill, |s| {
            s.min_w(px(0.0)).max_w(relative(1.0)).overflow_hidden()
        })
        .when(compact_pad, |s| s.gap_1())
        .when(!compact_pad, |s| s.gap_1p5());
    if let Some(ic) = icon {
        row = row.child(
            icon_svg(ic, if compact_pad { 13.0 } else { 13.5 })
                .when(
                    ic == "loader-circle" && !nsh_core::element::reduce_motion(),
                    |svg| svg.animate_spin(),
                )
                .flex_shrink_0()
                .text_color(fg),
        );
    }
    if !lbl.is_empty() {
        let mut label_el = text(lbl.clone())
            .text_xs()
            .whitespace_nowrap()
            .font_weight(FontWeight::MEDIUM)
            .text_color(fg);
        if flex_fill {
            label_el = label_el.min_w(px(0.0)).truncate();
        }
        row = row.child(label_el);
    }

    let mut b = button()
        .disabled(disabled)
        .app_class(btn_cls)
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .when_some(fixed_width, |s, w| s.w(px(w)).flex_shrink_0())
        .when(fixed_width.is_none() && flex_fill, |s| {
            s.flex_1().min_w(px(0.0))
        })
        .when(fixed_width.is_none() && !flex_fill, |s| s.flex_shrink_0())
        .h(px(28.0))
        .min_h(px(28.0))
        .max_h(px(28.0))
        .when(compact_pad, |s| s.px_2())
        .when(!compact_pad, |s| s.px_3())
        .rounded(px(7.0))
        .bg(bg)
        .border_1()
        .border_color(border_c)
        .when(!disabled, |s| {
            s.cursor(Cursor::Pointer)
                .hover(move |h| h.bg(hover_bg).border_color(hover_border))
                .active(|a| a.opacity(0.92))
        })
        .when(disabled, |s| s.opacity(0.45))
        .on_press(move || {
            if !disabled {
                on_click();
            }
        })
        .child(row);

    if tone == BtnTone::Ghost {
        b = b.px_2();
    }
    let resolved_tip = tooltip
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| (flex_fill && lbl.chars().count() > 6).then(|| lbl.clone()));
    if let Some(tip) = resolved_tip {
        b = b.tooltip(
            view()
                .px_2()
                .py_1()
                .rounded(px(5.5))
                .bg(pal::POPOVER_BG)
                .border_1()
                .border_color(pal::control_border())
                .app_class(crate::ui::theme::TOOLTIP_CLASS)
                .child(text(tip).text_xs().text_color(pal::TEXT_PRIMARY)),
        );
    }
    b.into_element()
}

pub fn compact_icon_btn(
    icon: &'static str,
    tip: impl Into<String>,
    active: bool,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    compact_icon_btn_stateful(icon, tip, active, false, on_click)
}

pub fn compact_icon_btn_stateful(
    icon: &'static str,
    tip: impl Into<String>,
    active: bool,
    disabled: bool,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    let tip_str = tip.into();
    let is_danger = icon == "trash" || icon == "stop";
    let (bg, fg, border_c, hover_bg, hover_border, btn_cls) = if is_danger {
        (
            pal::DANGER_SOFT,
            pal::DANGER,
            pal::DANGER_BORDER,
            pal::DANGER_HOVER_BG,
            pal::DANGER,
            crate::ui::theme::ICON_BTN_DANGER_HOVER_CLASS,
        )
    } else if active {
        (
            pal::primary(),
            pal::primary_fg(),
            pal::primary_border(),
            pal::primary_hover(),
            pal::primary(),
            crate::ui::theme::ICON_BTN_HOVER_CLASS,
        )
    } else {
        (
            pal::RAISED_BG,
            pal::TEXT_SECONDARY,
            pal::control_border(),
            pal::HOVER_SURFACE,
            pal::brand_border(),
            crate::ui::theme::ICON_BTN_HOVER_CLASS,
        )
    };
    let mut btn = button()
        .accessibility_label(tip_str.clone())
        .selected(active)
        .disabled(disabled)
        .app_class(btn_cls)
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .size(px(26.0))
        .rounded(px(6.0))
        .bg(bg)
        .border_1()
        .border_color(border_c)
        .when(!disabled, |b| {
            b.cursor(Cursor::Pointer)
                .hover(move |h| h.bg(hover_bg).border_color(hover_border))
        })
        .when(disabled, |b| b.opacity(0.45))
        .on_press(move || {
            if !disabled {
                on_click();
            }
        })
        .child(icon_svg(icon, 13.5).text_color(fg));
    if !tip_str.is_empty() {
        btn = btn.tooltip(
            view()
                .px_2()
                .py_1()
                .rounded(px(5.5))
                .bg(pal::POPOVER_BG)
                .border_1()
                .border_color(pal::control_border())
                .app_class(crate::ui::theme::TOOLTIP_CLASS)
                .child(
                    text(tip_str)
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_PRIMARY),
                ),
        );
    }
    btn.into_element()
}

pub fn sidebar_hover_open_delay() -> std::time::Duration {
    if cfg!(test) {
        std::time::Duration::from_millis(60)
    } else {
        std::time::Duration::from_millis(500)
    }
}

pub fn hold_sidebar_close_motion() -> bool {
    !cfg!(test) && !nsh_core::element::reduce_motion()
}

fn try_signal_untracked<T: Clone + 'static>(sig: Signal<T>) -> Option<T> {
    nsh_core::element::untracked(|| sig.try_get())
}

fn try_memo_untracked<T: Clone + 'static>(memo: Memo<T>) -> Option<T> {
    nsh_core::element::untracked(|| memo.try_get())
}

#[derive(Clone)]
pub struct SidebarHoverState {
    pub pointer_inside: Rc<Cell<bool>>,
    pub hovered: Signal<bool>,
    pub suppress_hover: Signal<bool>,
    pub closing: Signal<bool>,
    pub motion_seq: Rc<Cell<u64>>,
    last_move_at: Rc<Cell<std::time::Instant>>,
    last_pos: Rc<Cell<(f32, f32)>>,
}

impl SidebarHoverState {
    pub fn new() -> Self {
        Self {
            pointer_inside: Rc::new(Cell::new(false)),
            hovered: signal(false),
            suppress_hover: signal(false),
            closing: signal(false),
            motion_seq: Rc::new(Cell::new(0)),
            last_move_at: Rc::new(Cell::new(std::time::Instant::now())),
            last_pos: Rc::new(Cell::new((0.0, 0.0))),
        }
    }

    pub fn reset(&self) {
        self.motion_seq.set(self.motion_seq.get().wrapping_add(1));
        self.pointer_inside.set(false);
        if try_signal_untracked(self.hovered) == Some(true) {
            let _ = self.hovered.try_set(false);
        }
        if try_signal_untracked(self.suppress_hover) == Some(true) {
            let _ = self.suppress_hover.try_set(false);
        }
        if try_signal_untracked(self.closing) == Some(true) {
            let _ = self.closing.try_set(false);
        }
    }

    pub fn on_pinned_collapsed_change(&self, collapsed_now: bool) {
        self.motion_seq.set(self.motion_seq.get().wrapping_add(1));
        let Some(was_closing) = try_signal_untracked(self.closing) else {
            return;
        };
        if was_closing {
            let _ = self.closing.try_set(false);
        }
        if collapsed_now && self.pointer_inside.get() {
            let _ = self.suppress_hover.try_set(true);
            if try_signal_untracked(self.hovered) == Some(true) {
                let _ = self.hovered.try_set(false);
            }
        } else if try_signal_untracked(self.suppress_hover) == Some(true) {
            let _ = self.suppress_hover.try_set(false);
        }
    }

    pub fn handle_mouse_enter(&self, e: &MouseEvent, is_pinned_collapsed: Memo<bool>) {
        let (Some(pinned_collapsed), Some(was_closing), Some(was_hovered), Some(suppressed)) = (
            try_memo_untracked(is_pinned_collapsed),
            try_signal_untracked(self.closing),
            try_signal_untracked(self.hovered),
            try_signal_untracked(self.suppress_hover),
        ) else {
            return;
        };
        self.pointer_inside.set(true);
        self.last_pos.set((e.position.x.0, e.position.y.0));
        self.last_move_at.set(std::time::Instant::now());
        let seq = self.motion_seq.get().wrapping_add(1);
        self.motion_seq.set(seq);
        if !pinned_collapsed {
            if was_closing {
                let _ = self.closing.try_set(false);
            }
            let _ = self.hovered.try_set(true);
            return;
        }
        if suppressed {
            return;
        }
        if was_closing || was_hovered {
            if was_closing {
                let _ = self.closing.try_set(false);
            }
            let _ = self.hovered.try_set(true);
            return;
        }
        let st = self.clone();
        spawn(async move {
            let delay = sidebar_hover_open_delay();
            loop {
                if st.motion_seq.get() != seq
                    || !st.pointer_inside.get()
                    || try_memo_untracked(is_pinned_collapsed) != Some(true)
                    || try_signal_untracked(st.suppress_hover) != Some(false)
                {
                    return;
                }
                let elapsed = st.last_move_at.get().elapsed();
                if elapsed >= delay {
                    let _ = st.hovered.try_set(true);
                    return;
                }
                nsh_core::element::timer(delay - elapsed).await;
            }
        });
    }

    pub fn handle_mouse_move(&self, e: &MouseEvent, is_pinned_collapsed: Memo<bool>) {
        if !self.pointer_inside.get()
            || try_memo_untracked(is_pinned_collapsed) != Some(true)
            || try_signal_untracked(self.hovered) != Some(false)
            || try_signal_untracked(self.closing) != Some(false)
            || try_signal_untracked(self.suppress_hover) != Some(false)
        {
            return;
        }
        let (x, y) = (e.position.x.0, e.position.y.0);
        let (prev_x, prev_y) = self.last_pos.get();
        if (x - prev_x).abs() >= 0.25 || (y - prev_y).abs() >= 0.25 {
            self.last_pos.set((x, y));
            self.last_move_at.set(std::time::Instant::now());
        }
    }

    pub fn handle_mouse_leave(&self, is_pinned_collapsed: Memo<bool>) {
        self.pointer_inside.set(false);
        let seq = self.motion_seq.get().wrapping_add(1);
        self.motion_seq.set(seq);
        let (Some(pinned_collapsed), Some(was_hovered), Some(was_suppressed)) = (
            try_memo_untracked(is_pinned_collapsed),
            try_signal_untracked(self.hovered),
            try_signal_untracked(self.suppress_hover),
        ) else {
            return;
        };
        let was_open = pinned_collapsed && was_hovered && !was_suppressed;
        if was_hovered {
            let _ = self.hovered.try_set(false);
        }
        if was_suppressed {
            let _ = self.suppress_hover.try_set(false);
        }
        if was_open && hold_sidebar_close_motion() && self.closing.try_set(true) {
            let seq_chk = Rc::clone(&self.motion_seq);
            let closing = self.closing;
            spawn(async move {
                nsh_core::element::timer(std::time::Duration::from_millis(220)).await;
                if seq_chk.get() == seq {
                    let _ = closing.try_set(false);
                }
            });
        }
    }
}

pub fn collapsible_sidebar_shell(
    ctx: &crate::ui::state::StudioCtx,
    area: impl Into<String>,
    expanded_width: impl Fn(&crate::ui::state::StudioCtx) -> f32 + 'static,
    build: impl FnOnce(Memo<bool>) -> View,
) -> AnyElement {
    let area = area.into();
    let expanded_width = Rc::new(expanded_width);
    let hover_state = SidebarHoverState::new();
    let hovered = hover_state.hovered;
    let suppress_hover = hover_state.suppress_hover;
    let closing = hover_state.closing;

    let c_pinned = ctx.clone();
    let area_pinned = area;
    let is_pinned_collapsed = computed(move || c_pinned.is_sidebar_collapsed(&area_pinned));

    let was_collapsed = Cell::new(None::<bool>);
    let pin_transition = signal(false);
    let pin_seq = Rc::new(Cell::new(0u32));
    let pin_seq_eff = Rc::clone(&pin_seq);
    let st_eff = hover_state.clone();
    effect(move || {
        let now = is_pinned_collapsed.get();
        if let Some(prev) = was_collapsed.replace(Some(now))
            && now != prev
        {
            st_eff.on_pinned_collapsed_change(now);
            let seq = pin_seq_eff.get().wrapping_add(1);
            pin_seq_eff.set(seq);
            let _ = pin_transition.try_set(true);
            let seq_chk = Rc::clone(&pin_seq_eff);
            spawn(async move {
                nsh_core::element::timer(std::time::Duration::from_millis(260)).await;
                if seq_chk.get() == seq {
                    let _ = pin_transition.try_set(false);
                }
            });
        }
    });
    let drawer_open =
        computed(move || !is_pinned_collapsed.get() || (hovered.get() && !suppress_hover.get()));
    let content_expanded =
        computed(move || drawer_open.get() || (is_pinned_collapsed.get() && closing.get()));
    let visually_collapsed = computed(move || !content_expanded.get());
    let floating_active =
        computed(move || is_pinned_collapsed.get() && (drawer_open.get() || closing.get()));
    let spring_active = computed(move || pin_transition.get() || floating_active.get());

    let c_outer_w = ctx.clone();
    let ew_outer = Rc::clone(&expanded_width);
    let c_vp_w = ctx.clone();
    let ew_vp = Rc::clone(&expanded_width);
    let c_dr_w = ctx.clone();
    let ew_dr = Rc::clone(&expanded_width);
    let c_tx_w = ctx.clone();
    let ew_tx = Rc::clone(&expanded_width);
    let c_inner_w = ctx.clone();
    let ew_inner = expanded_width;

    let inner = build(visually_collapsed).h_full().w(move || {
        if visually_collapsed.get() {
            px(crate::ui::state::SIDEBAR_RAIL_WIDTH)
        } else {
            px(ew_inner(&c_inner_w))
        }
    });

    let drawer = view()
        .flex()
        .flex_row()
        .justify_end()
        .h_full()
        .w(move || px(ew_dr(&c_dr_w)))
        .bg(pal::sidebar_bg())
        .border_r_1()
        .border_color(pal::sidebar_border())
        .translate_x(move || {
            if is_pinned_collapsed.get() && !drawer_open.get() {
                let shift = (ew_tx(&c_tx_w) - crate::ui::state::SIDEBAR_RAIL_WIDTH).max(0.0);
                px(-shift)
            } else {
                px(0.0)
            }
        })
        .pointer_events(move || {
            if is_pinned_collapsed.get() && !drawer_open.get() && closing.get() {
                PointerEvents::None
            } else {
                PointerEvents::Auto
            }
        })
        .app_class(move || {
            let shadow = if is_pinned_collapsed.get() && drawer_open.get() {
                "shadow-lg"
            } else {
                "shadow-none"
            };
            if !spring_active.get() || nsh_core::element::reduce_motion() {
                Some(SharedString::from(shadow))
            } else {
                Some(SharedString::from(format!(
                    "{shadow} transition-all ease-spring-[460,40]"
                )))
            }
        })
        .child(inner);

    let viewport = view()
        .absolute()
        .top(px(0.0))
        .bottom(px(0.0))
        .left(px(0.0))
        .h_full()
        .w(move || {
            let w = ew_vp(&c_vp_w);
            if !is_pinned_collapsed.get() {
                px(w)
            } else if floating_active.get() {
                px(w + 28.0)
            } else {
                px(crate::ui::state::SIDEBAR_RAIL_WIDTH)
            }
        })
        .overflow_hidden()
        .pointer_events(PointerEvents::BoxNone)
        .child(drawer);

    let st_enter = hover_state.clone();
    let st_move = hover_state.clone();
    let st_leave = hover_state;

    view()
        .relative()
        .h_full()
        .flex_shrink_0()
        .w(move || {
            if is_pinned_collapsed.get() {
                px(crate::ui::state::SIDEBAR_RAIL_WIDTH)
            } else {
                px(ew_outer(&c_outer_w))
            }
        })
        .z_index(move || if floating_active.get() { 20 } else { 0 })
        .on_mouse_enter(move |e: &MouseEvent| {
            st_enter.handle_mouse_enter(e, is_pinned_collapsed);
        })
        .on_mouse_move(move |e: &MouseEvent| {
            st_move.handle_mouse_move(e, is_pinned_collapsed);
        })
        .on_mouse_leave(move |_: &MouseEvent| {
            st_leave.handle_mouse_leave(is_pinned_collapsed);
        })
        .child(viewport)
        .into_element()
}

pub fn sidebar_toggle_btn(
    ctx: &crate::ui::state::StudioCtx,
    area: impl Into<String>,
    target_name: impl Into<String>,
) -> AnyElement {
    let area = area.into();
    let target_name = target_name.into();
    let c = ctx.clone();
    dynamic(move || {
        let collapsed = c.is_sidebar_collapsed(&area);
        let c_press = c.clone();
        let area_press = area.clone();
        compact_icon_btn(
            if collapsed {
                "panel-left-open"
            } else {
                "panel-left-close"
            },
            if collapsed {
                format!("展开{target_name}")
            } else {
                format!("收起{target_name}")
            },
            false,
            move || c_press.toggle_sidebar_collapsed(&area_press),
        )
    })
    .into_element()
}

pub fn sidebar_rail_divider() -> AnyElement {
    view()
        .w_full()
        .py_1()
        .flex()
        .items_center()
        .justify_center()
        .child(view().w(px(22.0)).h(px(1.0)).bg(pal::BORDER))
        .into_element()
}

pub fn sidebar_rail_tooltip(title: impl Into<String>, subtitle: Option<String>) -> View {
    let mut col = view()
        .flex()
        .flex_col()
        .gap_0p5()
        .max_w(px(240.0))
        .px_2()
        .py_1()
        .rounded(px(5.5))
        .bg(pal::POPOVER_BG)
        .border_1()
        .border_color(pal::control_border())
        .app_class(crate::ui::theme::TOOLTIP_CLASS)
        .child(
            text(title.into())
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal::TEXT_PRIMARY),
        );
    if let Some(sub) = subtitle.filter(|s| !s.is_empty()) {
        col = col.child(text(sub).text_size(px(11.0)).text_color(pal::TEXT_MUTED));
    }
    col
}

pub fn compact_btn(
    label: impl Into<String>,
    active: bool,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    compact_btn_stateful(None, label, None, active, false, on_click)
}

pub fn compact_btn_fixed(
    width_px: f32,
    label: impl Into<String>,
    active: bool,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    compact_btn_stateful(Some(width_px), label, None, active, false, on_click)
}

pub fn compact_btn_with_icon(
    label: impl Into<String>,
    icon: Option<&str>,
    active: bool,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    compact_btn_stateful(None, label, icon, active, false, on_click)
}

pub fn compact_btn_with_icon_fixed(
    width_px: f32,
    label: impl Into<String>,
    icon: Option<&str>,
    active: bool,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    compact_btn_stateful(Some(width_px), label, icon, active, false, on_click)
}

pub fn compact_btn_stateful(
    fixed_width: Option<f32>,
    label: impl Into<String>,
    icon: Option<&str>,
    active: bool,
    disabled: bool,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    let lbl = label.into();
    let fg = if active {
        pal::primary_fg()
    } else {
        pal::TEXT_SECONDARY
    };
    button()
        .selected(active)
        .disabled(disabled)
        .app_class(if active {
            crate::ui::theme::BTN_PRIMARY_HOVER_CLASS
        } else {
            crate::ui::theme::BTN_HOVER_CLASS
        })
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .overflow_hidden()
        .when_some(fixed_width, |b, w| b.w(px(w)))
        .h(px(24.0))
        .px_2()
        .rounded(px(6.0))
        .bg(if active {
            pal::primary()
        } else {
            pal::RAISED_BG
        })
        .border_1()
        .border_color(if active {
            pal::primary_border()
        } else {
            pal::control_border()
        })
        .when(!disabled, |b| {
            b.cursor(Cursor::Pointer).hover(|h| {
                h.bg(if active {
                    pal::primary_hover()
                } else {
                    pal::HOVER_SURFACE
                })
                .border_color(if active {
                    pal::primary()
                } else {
                    pal::brand_border()
                })
            })
        })
        .when(disabled, |b| b.opacity(0.45))
        .on_press(move || {
            if !disabled {
                on_click();
            }
        })
        .when_some(icon, |b, icon| {
            b.gap_1()
                .child(icon_svg(icon, 13.).flex_shrink_0().text_color(fg))
        })
        .child(
            text(lbl)
                .text_xs()
                .whitespace_nowrap()
                .font_weight(FontWeight::MEDIUM)
                .text_color(fg),
        )
        .into_element()
}

pub fn status_badge(label: impl Into<String>, tone: &str) -> AnyElement {
    let lbl = label.into();
    let is_live = matches!(tone, "success" | "warning" | "warn" | "danger" | "error");
    let pulse_danger = matches!(tone, "danger" | "error") && !nsh_core::element::reduce_motion();
    let (bg, border_c, fg) = match tone {
        "success" => (pal::SUCCESS_SOFT, pal::SUCCESS_BORDER, pal::SUCCESS),
        "warning" | "warn" => (pal::WARNING_SOFT, pal::WARNING_BORDER, pal::WARNING),
        "danger" | "error" => (pal::DANGER_SOFT, pal::DANGER_BORDER, pal::DANGER),
        "info" | "blue" => (
            pal::ACCENT_BLUE_SOFT,
            pal::ACCENT_BLUE_BORDER,
            pal::ACCENT_BLUE,
        ),
        _ => (pal::MUTED_BG, pal::BORDER, pal::TEXT_SECONDARY),
    };
    view()
        .app_class("transition-colors duration-150 ease-out")
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .gap_1()
        .px_2()
        .py_0p5()
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(border_c)
        .child(
            view()
                .relative()
                .size(px(5.5))
                .flex_shrink_0()
                .when(is_live, |d| {
                    d.child(
                        view()
                            .pointer_events(PointerEvents::None)
                            .when(pulse_danger, |r| r.app_class("animate-pulse"))
                            .absolute()
                            .inset(px(-2.0))
                            .rounded_full()
                            .bg(fg.opacity(0.24)),
                    )
                })
                .child(view().size(px(5.5)).rounded_full().bg(fg)),
        )
        .child(
            text(lbl)
                .text_xs()
                .whitespace_nowrap()
                .font_weight(FontWeight::MEDIUM)
                .text_color(fg),
        )
        .into_element()
}

pub fn header_pill(label: impl Into<String>) -> AnyElement {
    view()
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .px_2()
        .py_0p5()
        .rounded_full()
        .bg(pal::MUTED_BG)
        .border_1()
        .border_color(pal::BORDER)
        .child(
            text(label.into())
                .app_class("tabular-nums")
                .font_family(pal::FONT_MONO)
                .text_xs()
                .whitespace_nowrap()
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal::TEXT_SECONDARY),
        )
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{
        ApproxTextEngine, Core, EventKind, EventPayload, MountItem, PressEvent, element::Root,
    };

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct ButtonStabilityProps {}

    #[component]
    fn ButtonStabilityFixture(
        _props: ButtonStabilityProps,
        _cx: Scope<NoEvent>,
    ) -> impl IntoElement {
        let active = signal(false);
        let fixed_w =
            estimate_action_btn_width(&["连接设备", "正在连接...", "断开设备"], true, false);
        view()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(view().test_id("toggle-btn-state").on_press(move || {
                active.set(!active.get_untracked());
            }))
            .child(dynamic(move || {
                let on = active.get();
                action_btn_fixed(
                    fixed_w,
                    if on {
                        "正在连接..."
                    } else {
                        "连接设备"
                    },
                    Some("connection"),
                    if on {
                        BtnTone::Danger
                    } else {
                        BtnTone::Primary
                    },
                    false,
                    || {},
                )
            }))
            .child(dynamic(move || compact_btn("延音", active.get(), || {})))
            .child(text("锚点").text_xs())
    }

    #[test]
    fn buttons_keep_stable_geometry_across_tone_active_and_fixed_labels() {
        let mut core = Core::new(ApproxTextEngine, Size::new(px(480.0), px(80.0)));
        core.mount_root(&Root::new::<ButtonStabilityFixture>(
            ButtonStabilityProps::default,
        ));
        let mut items = core.commit().unwrap().items;
        let driver = items
            .iter()
            .find_map(|item| match item {
                MountItem::ViewProps { id, props }
                    if props.test_id.as_deref() == Some("toggle-btn-state") =>
                {
                    Some(*id)
                }
                _ => None,
            })
            .unwrap();

        let anchor_pos = |core: &Core<ApproxTextEngine>, items: &[MountItem]| {
            let id = items
                .iter()
                .rev()
                .find_map(|item| match item {
                    MountItem::Text { id, text, .. }
                        if text.text.as_str() == "锚点" && core.measure(*id).is_some() =>
                    {
                        Some(*id)
                    }
                    _ => None,
                })
                .unwrap();
            let b = core.measure(id).unwrap();
            (b.page.x.0, b.page.y.0)
        };

        let before = anchor_pos(&core, &items);
        assert!(core.component_event(
            driver,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default()),
        ));
        if let Some(batch) = core.commit() {
            items.extend(batch.items);
        }
        let after = anchor_pos(&core, &items);
        assert!(
            (before.0 - after.0).abs() < 0.5 && (before.1 - after.1).abs() < 0.5,
            "sibling anchor shifted from {before:?} to {after:?}"
        );
    }
}
