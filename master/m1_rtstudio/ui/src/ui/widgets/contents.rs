use super::*;
use std::time::{Duration, Instant};

const JUMP_TIME: Duration = Duration::from_millis(1560);

fn highlight_strength(elapsed: Duration, reduced_motion: bool) -> f32 {
    if elapsed >= JUMP_TIME {
        return 0.;
    }
    let phase = elapsed.as_secs_f32() / JUMP_TIME.as_secs_f32();
    let peak = if reduced_motion { 0.8 } else { 1. };
    peak * (phase * std::f32::consts::TAU).sin().powi(2)
}

#[derive(Clone, Copy)]
pub struct JumpHighlight(Signal<f32>);

impl JumpHighlight {
    pub fn tint(
        self,
        mut base: AdaptiveColor,
        color: AdaptiveColor,
        strength: f32,
    ) -> AdaptiveColor {
        let mix = self.0.get() * strength;
        if mix > 0. {
            base.light = color.light.mix_oklab(base.light, mix);
            base.dark = color.dark.mix_oklab(base.dark, mix);
        }
        base
    }
}

#[derive(Clone)]
pub struct TocItem {
    pub id: u64,
    pub block_order: u32,
    pub sub_order: u32,
    pub seq: u64,
    pub depth: u8,
    pub group_title: Option<String>,
    pub title: String,
    pub el_ref: ElementRef,
}

#[derive(Clone)]
pub struct PageTocRegistry {
    next_id: Rc<Cell<u64>>,
    version_counter: Rc<Cell<u64>>,
    active_cache: Rc<Cell<Option<u64>>>,
    jump: Signal<Option<(u64, Instant)>>,
    pub block_order: u32,
    items: Rc<RefCell<Vec<TocItem>>>,
    pub version: Signal<u64>,
    pub active_id: Signal<Option<u64>>,
}

impl PageTocRegistry {
    pub fn new() -> Self {
        Self {
            next_id: Rc::new(Cell::new(1)),
            version_counter: Rc::new(Cell::new(0)),
            active_cache: Rc::new(Cell::new(None)),
            jump: signal(None),
            block_order: 0,
            items: Rc::new(RefCell::new(Vec::new())),
            version: signal(0u64),
            active_id: signal(None),
        }
    }

    pub fn for_block(&self, block_order: u32) -> Self {
        let mut c = self.clone();
        c.block_order = block_order;
        c
    }

    pub fn alloc_id(&self) -> u64 {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        id
    }

    pub fn highlight(&self, id: u64) -> JumpHighlight {
        let jump = self.jump;
        let amount = signal(0_f32);
        effect(move || {
            let Some((_, started)) = jump.get().filter(|(target, _)| *target == id) else {
                amount.set(0.);
                return;
            };
            let reduced = nsh_core::element::reduce_motion();
            let stopped = Rc::new(Cell::new(false));
            let stop = stopped.clone();
            cleanup(move || stop.set(true));
            spawn(async move {
                while !stopped.get() && jump.get_untracked() == Some((id, started)) {
                    let elapsed = started.elapsed();
                    amount.set(highlight_strength(elapsed, reduced));
                    if elapsed >= JUMP_TIME {
                        break;
                    }
                    next_frame().await;
                }
            });
        });
        JumpHighlight(amount)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn register_entry(
        &self,
        id: u64,
        block_order: u32,
        sub_order: u32,
        depth: u8,
        group_title: Option<String>,
        title: String,
        el_ref: ElementRef,
    ) {
        let mut changed = false;
        {
            let mut list = self.items.borrow_mut();
            if let Some(existing) = list.iter_mut().find(|x| x.id == id) {
                if existing.title != title
                    || existing.block_order != block_order
                    || existing.sub_order != sub_order
                    || existing.depth != depth
                    || existing.group_title != group_title
                {
                    existing.title = title;
                    existing.block_order = block_order;
                    existing.sub_order = sub_order;
                    existing.depth = depth;
                    existing.group_title = group_title;
                    existing.el_ref = el_ref;
                    changed = true;
                }
            } else {
                list.push(TocItem {
                    id,
                    block_order,
                    sub_order,
                    seq: id,
                    depth,
                    group_title,
                    title,
                    el_ref,
                });
                changed = true;
            }
        }
        if changed {
            let next = self.version_counter.get().wrapping_add(1);
            self.version_counter.set(next);
            let _ = self.version.try_set(next);
        }
    }

    pub fn unregister(&self, id: u64) {
        let removed = {
            let mut list = self.items.borrow_mut();
            let before = list.len();
            list.retain(|x| x.id != id);
            list.len() != before
        };
        if removed {
            if self.active_cache.get() == Some(id) {
                self.active_cache.set(None);
                let _ = self.active_id.try_set(None);
            }
            let next = self.version_counter.get().wrapping_add(1);
            self.version_counter.set(next);
            let _ = self.version.try_set(next);
        }
    }

    pub fn reveal_title(&self, title: &str) {
        let Some(item) = self
            .sorted_items()
            .into_iter()
            .find(|item| item.title == title)
        else {
            return;
        };
        self.active_cache.set(Some(item.id));
        let _ = self.active_id.try_set(Some(item.id));
        item.el_ref
            .reveal(RevealOptions::default().animated(!nsh_core::element::reduce_motion()));
        let _ = self.jump.try_set(Some((item.id, Instant::now())));
    }

    pub fn sorted_items(&self) -> Vec<TocItem> {
        let mut list = self.items.borrow().clone();
        list.sort_by_key(|x| (x.block_order, x.sub_order, x.seq));
        list
    }
}

struct TocDisplayRow {
    tab_id: u64,
    jump_id: u64,
    depth: u8,
    title: String,
    el_ref: ElementRef,
}

fn build_toc_display_rows(entries: Vec<TocItem>) -> Vec<TocDisplayRow> {
    let mut rows = Vec::with_capacity(entries.len());
    let mut last_group: Option<String> = None;
    let mut group_idx = 0u64;
    for item in entries {
        if let Some(group) = item.group_title.as_deref().filter(|s| !s.is_empty()) {
            if last_group.as_deref() != Some(group) {
                group_idx += 1;
                rows.push(TocDisplayRow {
                    tab_id: u64::MAX - group_idx,
                    jump_id: item.id,
                    depth: 0,
                    title: group.to_owned(),
                    el_ref: item.el_ref,
                });
                last_group = Some(group.to_owned());
            }
        } else if item.depth == 0 {
            last_group = None;
        }
        rows.push(TocDisplayRow {
            tab_id: item.id,
            jump_id: item.id,
            depth: item.depth,
            title: item.title,
            el_ref: item.el_ref,
        });
    }
    rows
}

pub fn render_page_toc_rail_responsive(
    toc: PageTocRegistry,
    viewport_width: Option<Signal<f32>>,
    guide: Option<crate::ui::shell::guide::Guide>,
    nav_collapsed: Option<Signal<std::collections::BTreeSet<String>>>,
) -> AnyElement {
    let local_collapsed = signal(false);
    let hover_state = SidebarHoverState::new();
    let hovered = hover_state.hovered;
    let suppress_hover = hover_state.suppress_hover;
    let closing = hover_state.closing;
    let show_toc = computed(move || {
        let style = crate::ui::theme::live::current();
        match viewport_width {
            Some(sig) => style.layout.responsive(sig.get()).show_toc,
            None => true,
        }
    });
    let is_pinned_collapsed = computed(move || {
        let toc_key = crate::ui::state::StudioCtx::sidebar_collapsed_key("toc");
        match nav_collapsed {
            Some(sig) => sig.with(|set| set.contains(&toc_key)),
            None => local_collapsed.get(),
        }
    });
    let drawer_open =
        computed(move || !is_pinned_collapsed.get() || (hovered.get() && !suppress_hover.get()));
    let content_expanded =
        computed(move || drawer_open.get() || (is_pinned_collapsed.get() && closing.get()));
    let visually_collapsed = computed(move || !content_expanded.get());
    let hover_expanded = computed(move || is_pinned_collapsed.get() && !visually_collapsed.get());
    let floating_active =
        computed(move || is_pinned_collapsed.get() && (drawer_open.get() || closing.get()));
    let toc_vis = toc.clone();
    let has_enough_rows = computed(move || {
        let _ = toc_vis.version.get();
        build_toc_display_rows(toc_vis.sorted_items()).len() >= 2
    });
    let visible = computed(move || show_toc.get() && has_enough_rows.get());

    let pin_transition = signal(false);
    {
        let was_collapsed = Cell::new(None::<bool>);
        let pin_seq = Rc::new(Cell::new(0u32));
        let st_eff = hover_state.clone();
        effect(move || {
            let now = is_pinned_collapsed.get();
            if let Some(prev) = was_collapsed.replace(Some(now))
                && now != prev
            {
                st_eff.on_pinned_collapsed_change(now);
                let seq = pin_seq.get().wrapping_add(1);
                pin_seq.set(seq);
                let _ = pin_transition.try_set(true);
                let seq_chk = Rc::clone(&pin_seq);
                spawn(async move {
                    nsh_core::element::timer(std::time::Duration::from_millis(260)).await;
                    if seq_chk.get() == seq {
                        let _ = pin_transition.try_set(false);
                    }
                });
            }
        });
    }
    let spring_active = computed(move || pin_transition.get() || floating_active.get());
    {
        let st_vis = hover_state.clone();
        effect(move || {
            if !visible.get() {
                st_vis.reset();
            }
        });
    }

    let metrics = move || {
        let style = crate::ui::theme::live::current();
        match viewport_width {
            Some(sig) => style.layout.responsive(sig.get()),
            None => style.layout.responsive(1680.0),
        }
    };

    dynamic(move || {
        if !visible.get() {
            return view().into_element();
        }
        let toc_inner = toc.clone();
        let guide_inner = guide.clone();
        let st_enter = hover_state.clone();
        let st_move = hover_state.clone();
        let st_leave = hover_state.clone();

        let drawer = view()
            .flex()
            .flex_row()
            .justify_start()
            .h_full()
            .w(move || px(metrics().toc_width))
            .bg(pal::app_bg())
            .translate_x(move || {
                if is_pinned_collapsed.get() && !drawer_open.get() {
                    let shift = (metrics().toc_width - 36.0).max(0.0);
                    px(shift)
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
            .child(dynamic(move || {
                let _ = toc_inner.version.get();
                let display_rows = build_toc_display_rows(toc_inner.sorted_items());
                if display_rows.len() < 2 {
                    return view().into_element();
                }
                let pinned_collapsed = is_pinned_collapsed.get();
                let collapsed_view = visually_collapsed.get();
                let floating = hover_expanded.get();
                let toggle_toc = move || match nav_collapsed {
                    Some(sig) => {
                        let key = crate::ui::state::StudioCtx::sidebar_collapsed_key("toc");
                        let mut next = sig.get_untracked();
                        if !next.remove(&key) {
                            next.insert(key);
                        }
                        sig.set(next);
                    }
                    None => {
                        local_collapsed.set(!local_collapsed.get_untracked());
                    }
                };
                let first_id = display_rows.first().map(|e| e.tab_id);

                if collapsed_view {
                    let mut mini_col = view().flex().flex_col().items_center().w_full().gap_0p5();
                    for row in display_rows {
                        let id_click = row.tab_id;
                        let jump_id = row.jump_id;
                        let ref_click = row.el_ref;
                        let depth = row.depth;
                        let active_sig = toc_inner.active_id;
                        let active_cache = toc_inner.active_cache.clone();
                        let jump = toc_inner.jump;
                        let key = format!("toc:{}", row.title);
                        let guide = guide_inner.clone();

                        let is_sel = move || active_sig.get().or(first_id) == Some(id_click);
                        let is_sel_bg = is_sel;
                        let is_sel_h = is_sel;
                        let bar_w = match depth {
                            0 => 16.0_f32,
                            1 => 11.0_f32,
                            _ => 7.5_f32,
                        };

                        mini_col = mini_col.child(
                            button()
                                .accessibility_label(row.title.clone())
                                .app_class("group transition-all ease-spring-[540,32] hover:scale-x-110 active:scale-95")
                                .relative()
                                .flex()
                                .items_center()
                                .justify_end()
                                .w_full()
                                .h(px(18.0))
                                .px_2()
                                .rounded(px(4.0))
                                .cursor(Cursor::Pointer)
                                .hover(|h| h.bg(pal::HOVER_WHISPER))
                                .tooltip(sidebar_rail_tooltip(row.title, None))
                                .when_some(
                                    guide.as_ref().and_then(|g| g.marker(&key)),
                                    |b, marker| b.child(marker),
                                )
                                .on_press(move || {
                                    active_cache.set(Some(id_click));
                                    let _ = active_sig.try_set(Some(id_click));
                                    ref_click.reveal(
                                        RevealOptions::default()
                                            .animated(!nsh_core::element::reduce_motion()),
                                    );
                                    let _ = jump.try_set(Some((jump_id, Instant::now())));
                                    if let Some(guide) = &guide {
                                        guide.hit(&key);
                                    }
                                })
                                .child(
                                    view()
                                        .w(px(bar_w))
                                        .h(move || px(if is_sel_h() { 2.5 } else { 1.8 }))
                                        .rounded_full()
                                        .bg(move || {
                                            if is_sel_bg() {
                                                pal::brand_ink()
                                            } else if depth == 0 {
                                                pal::TEXT_FAINT
                                            } else {
                                                pal::BORDER_STRONG
                                            }
                                        }),
                                ),
                        );
                    }
                    return view()
                        .flex()
                        .flex_col()
                        .items_center()
                        .w(px(36.0))
                        .h_full()
                        .pt_2p5()
                        .pb_2p5()
                        .gap_2()
                        .border_l_1()
                        .border_color(pal::BORDER)
                        .bg(pal::app_bg())
                        .child(compact_icon_btn(
                            "panel-right-open",
                            "展开本页目录",
                            false,
                            toggle_toc,
                        ))
                        .child(scroll().flex_1().w_full().min_h(px(0.0)).child(mini_col))
                        .into_element();
                }

                let mut list_col = tabs()
                    .orientation(Some(nsh_core::geometry::Axis::Vertical))
                    .relative()
                    .flex()
                    .flex_col()
                    .w_full()
                    .border_l_1()
                    .border_color(pal::BORDER)
                    .gap_0p5()
                    .indicator_class(crate::ui::theme::TOC_INDICATOR_CLASS)
                    .indicator_style(|s| {
                        s.bg(pal::brand_soft())
                            .border_l(px(3.0))
                            .border_l_color(pal::brand_ink())
                    });

                for row in display_rows {
                    let id_click = row.tab_id;
                    let jump_id = row.jump_id;
                    let ref_click = row.el_ref;
                    let depth = row.depth;
                    let active_sig = toc_inner.active_id;
                    let active_cache = toc_inner.active_cache.clone();
                    let jump = toc_inner.jump;
                    let key = format!("toc:{}", row.title);
                    let guide = guide_inner.clone();

                    let is_sel = move || active_sig.get().or(first_id) == Some(id_click);
                    let is_sel_hov = is_sel;
                    let is_sel_txt = is_sel;

                    let indent_px = match depth {
                        0 => 12.0_f32,
                        1 => 22.0_f32,
                        2 => 32.0_f32,
                        _ => 42.0_f32,
                    };

                    list_col = list_col.child(
                        tab()
                            .selected(is_sel)
                            .app_class(crate::ui::theme::TOC_ITEM_HOVER_CLASS)
                            .relative()
                            .flex()
                            .flex_row()
                            .items_center()
                            .w_full()
                            .min_h(move || {
                                let base = metrics().nav_row_height;
                                let h = match depth {
                                    0 => base,
                                    1 => (base - 6.0).max(24.0),
                                    _ => (base - 8.0).max(22.0),
                                };
                                px(h)
                            })
                            .pl(px(indent_px))
                            .pr_2p5()
                            .py_0p5()
                            .rounded_r(px(7.0))
                            .cursor(Cursor::Pointer)
                            .hover(|h| {
                                h.bg(move || {
                                    if is_sel_hov() {
                                        pal::HOVER_CLEAR
                                    } else {
                                        pal::HOVER_WHISPER
                                    }
                                })
                            })
                            .when_some(guide.as_ref().and_then(|g| g.marker(&key)), |b, marker| {
                                b.child(marker)
                            })
                            .on_press(move || {
                                active_cache.set(Some(id_click));
                                let _ = active_sig.try_set(Some(id_click));
                                ref_click.reveal(
                                    RevealOptions::default()
                                        .animated(!nsh_core::element::reduce_motion()),
                                );
                                let _ = jump.try_set(Some((jump_id, Instant::now())));
                                if let Some(guide) = &guide {
                                    guide.hit(&key);
                                }
                            })
                            .child(
                                text(row.title)
                                    .app_class("transition-colors duration-200 ease-out")
                                    .w_full()
                                    .truncate()
                                    .text_size(move || {
                                        let base = metrics().nav_font_size;
                                        let sz = match depth {
                                            0 => base,
                                            1 => (base - 1.0).max(11.0),
                                            2 => (base - 1.5).max(10.5),
                                            _ => (base - 2.0).max(10.0),
                                        };
                                        px(sz)
                                    })
                                    .font_weight(if depth == 0 {
                                        FontWeight::MEDIUM
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(move || {
                                        if is_sel_txt() {
                                            pal::brand_ink()
                                        } else if depth == 0 {
                                            pal::TEXT_SECONDARY
                                        } else {
                                            pal::TEXT_MUTED
                                        }
                                    }),
                            ),
                    );
                }

                scroll()
                    .w_full()
                    .h_full()
                    .bg(pal::app_bg())
                    .when(floating, |s| s.border_l_1().border_color(pal::BORDER))
                    .child(
                        view()
                            .flex()
                            .flex_col()
                            .w_full()
                            .pt_2p5()
                            .pb_3()
                            .pr_2p5()
                            .pl_1p5()
                            .gap_2()
                            .child(
                                view()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .w_full()
                                    .pl_3()
                                    .child(
                                        text("本页目录")
                                            .text_size(move || px(metrics().nav_font_size))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(pal::TEXT_SECONDARY),
                                    )
                                    .child(compact_icon_btn(
                                        if pinned_collapsed {
                                            "panel-right-open"
                                        } else {
                                            "panel-right-close"
                                        },
                                        if pinned_collapsed {
                                            "展开本页目录"
                                        } else {
                                            "收起本页目录"
                                        },
                                        false,
                                        toggle_toc,
                                    )),
                            )
                            .child(list_col),
                    )
                    .into_element()
            }));

        let viewport = view()
            .flex()
            .flex_row()
            .justify_end()
            .absolute()
            .top(px(0.0))
            .bottom(px(0.0))
            .right(px(0.0))
            .h_full()
            .w(move || {
                let w = metrics().toc_width;
                if !is_pinned_collapsed.get() {
                    px(w)
                } else if floating_active.get() {
                    px(w + 28.0)
                } else {
                    px(36.0)
                }
            })
            .overflow_hidden()
            .pointer_events(PointerEvents::BoxNone)
            .child(drawer);

        view()
            .relative()
            .h_full()
            .flex_shrink_0()
            .w(move || {
                if is_pinned_collapsed.get() {
                    px(36.0)
                } else {
                    px(metrics().toc_width)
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
    })
    .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jump_pulses_twice_and_returns_to_normal() {
        let value = |ms| highlight_strength(Duration::from_millis(ms), false);
        assert_eq!(value(0), 0.);
        assert!(value(390) > 0.99 && value(1170) > 0.99);
        assert!(value(780) < 0.001);
        assert_eq!(value(1560), 0.);
        assert_eq!(value(2000), 0.);
    }

    #[test]
    fn reduced_motion_keeps_the_color_cue_at_lower_contrast() {
        let value = |ms| highlight_strength(Duration::from_millis(ms), true);
        assert!((0.7..0.9).contains(&value(390)));
        assert!(value(780) < 0.001);
        assert!((0.7..0.9).contains(&value(1170)));
        assert_eq!(value(1560), 0.);
    }

    #[test]
    fn toc_sorts_sub_items_deterministically_and_groups_cards() {
        use nsh_core::{ApproxTextEngine, Core, element::Root};

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct TestTocProps {}

        #[component]
        fn TestToc(_props: TestTocProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let toc = PageTocRegistry::new();
            let el = element_ref();
            let id_w1 = toc.alloc_id();
            let id_w0 = toc.alloc_id();
            let id_sub = toc.alloc_id();
            let id_grp = toc.alloc_id();
            let id_tbl = toc.alloc_id();
            toc.register_entry(
                id_w1,
                3,
                0,
                1,
                Some("故障字".into()),
                "字1 · 驱动板".into(),
                el,
            );
            toc.register_entry(
                id_w0,
                2,
                0,
                1,
                Some("故障字".into()),
                "字0 · 执行器".into(),
                el,
            );
            toc.register_entry(id_sub, 1, 2, 2, None, "无感控制".into(), el);
            toc.register_entry(id_grp, 1, 1, 1, None, "软件".into(), el);
            toc.register_entry(id_tbl, 1, 0, 0, None, "故障表".into(), el);
            let rows = build_toc_display_rows(toc.sorted_items());
            let summary: Vec<(u8, &str)> =
                rows.iter().map(|r| (r.depth, r.title.as_str())).collect();
            assert_eq!(
                summary,
                [
                    (0, "故障表"),
                    (1, "软件"),
                    (2, "无感控制"),
                    (0, "故障字"),
                    (1, "字0 · 执行器"),
                    (1, "字1 · 驱动板"),
                ]
            );
            assert_eq!(rows[3].jump_id, id_w0);
            assert_ne!(rows[3].tab_id, rows[4].tab_id);
            view()
        }

        let mut core = Core::new(ApproxTextEngine, Size::new(px(400.0), px(300.0)));
        core.mount_root(&Root::new::<TestToc>(TestTocProps::default));
        core.commit().expect("commit toc test");
    }

    #[test]
    fn collapsed_toc_and_left_sidebar_auto_expand_on_hover_and_collapse_on_leave() {
        use nsh_core::{
            ApproxTextEngine, Core, EventKind, EventPayload, MountItem, MouseEvent, NodeId,
            PressEvent, ViewKind, element::Root,
        };
        use std::collections::BTreeMap;

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct HoverSidebarProps {}

        #[component]
        fn HoverSidebarHarness(_props: HoverSidebarProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let ctx = crate::ui::state::StudioCtx::new_headless(json!({}), true);
            ctx.toggle_sidebar_collapsed("configure");
            ctx.toggle_sidebar_collapsed("toc");

            let toc = PageTocRegistry::new();
            let el_a = element_ref();
            let el_b = element_ref();
            let id_a = toc.alloc_id();
            let id_b = toc.alloc_id();
            toc.register_entry(id_a, 0, 0, 0, None, "时钟".into(), el_a);
            toc.register_entry(id_b, 1, 0, 0, None, "电流采样".into(), el_b);

            view()
                .flex()
                .flex_row()
                .size_full()
                .child(collapsible_sidebar_shell(
                    &ctx,
                    "configure",
                    |_| 240.0,
                    move |visually_collapsed| {
                        view().child(dynamic(move || {
                            if visually_collapsed.get() {
                                text("RAIL_ONLY").into_element()
                            } else {
                                text("LEFT_EXPANDED").into_element()
                            }
                        }))
                    },
                ))
                .child(view().flex_1().h_full().child(text("MAIN_BODY")))
                .child(render_page_toc_rail_responsive(
                    toc,
                    None,
                    None,
                    Some(ctx.nav_collapsed),
                ))
        }

        let track_texts = |map: &mut BTreeMap<NodeId, String>, items: &[MountItem]| {
            for item in items {
                match item {
                    MountItem::Text { id, text, .. } => {
                        map.insert(*id, text.text.as_str().to_owned());
                    }
                    MountItem::Remove { id } | MountItem::Delete { id } => {
                        map.remove(id);
                    }
                    _ => {}
                }
            }
        };
        let has_live_text =
            |core: &Core<ApproxTextEngine>, map: &BTreeMap<NodeId, String>, needle: &str| {
                map.iter()
                    .any(|(id, s)| s == needle && core.measure(*id).is_some())
            };

        crate::install();
        let mut core = Core::new(ApproxTextEngine, Size::new(px(1200.0), px(600.0)));
        core.mount_root(&Root::new::<HoverSidebarHarness>(
            HoverSidebarProps::default,
        ));
        let initial = core.commit().expect("initial mount");
        let mut texts = BTreeMap::new();
        track_texts(&mut texts, &initial.items);

        let mut view_slots = Vec::new();
        for item in &initial.items {
            if let MountItem::Create {
                id,
                kind: ViewKind::View,
            } = item
                && let Some(b) = core.measure(*id)
            {
                view_slots.push((*id, b.page.x.0, b.frame.size.width.0, b.frame.size.height.0));
            }
        }
        assert!(has_live_text(&core, &texts, "RAIL_ONLY"));
        assert!(!has_live_text(&core, &texts, "LEFT_EXPANDED"));
        assert!(!has_live_text(&core, &texts, "本页目录"));

        let mouse_at = |x: f32, y: f32| {
            let mut ev = MouseEvent::default();
            ev.position = Point::new(px(x), px(y));
            ev.page_position = Point::new(px(x), px(y));
            EventPayload::Mouse(ev)
        };
        let mouse = mouse_at(8.0, 12.0);
        let dwell = |core: &mut Core<ApproxTextEngine>, texts: &mut BTreeMap<NodeId, String>| {
            core.run_component_tasks();
            std::thread::sleep(Duration::from_millis(80));
            core.run_component_tasks();
            if let Some(batch) = core.commit() {
                track_texts(texts, &batch.items);
            }
        };

        let left_slot = view_slots
            .iter()
            .find_map(|&(id, x, w, h)| {
                (x < 1.0
                    && (w - 52.0).abs() < 1.0
                    && (h - 600.0).abs() < 1.0
                    && core.component_event(id, EventKind::MouseEnter, &mouse))
                .then_some(id)
            })
            .expect("left collapsed sidebar hover slot");
        core.run_component_tasks();
        if let Some(batch) = core.commit() {
            track_texts(&mut texts, &batch.items);
        }
        assert!(has_live_text(&core, &texts, "RAIL_ONLY"));
        assert!(!has_live_text(&core, &texts, "LEFT_EXPANDED"));

        assert!(core.component_event(left_slot, EventKind::MouseLeave, &mouse));
        dwell(&mut core, &mut texts);
        assert!(has_live_text(&core, &texts, "RAIL_ONLY"));
        assert!(!has_live_text(&core, &texts, "LEFT_EXPANDED"));

        assert!(core.component_event(left_slot, EventKind::MouseEnter, &mouse_at(8.0, 12.0)));
        core.run_component_tasks();
        std::thread::sleep(Duration::from_millis(25));
        assert!(core.component_event(left_slot, EventKind::MouseMove, &mouse_at(8.0, 36.0)));
        core.run_component_tasks();
        std::thread::sleep(Duration::from_millis(25));
        assert!(core.component_event(left_slot, EventKind::MouseMove, &mouse_at(8.0, 64.0)));
        core.run_component_tasks();
        std::thread::sleep(Duration::from_millis(25));
        core.run_component_tasks();
        if let Some(batch) = core.commit() {
            track_texts(&mut texts, &batch.items);
        }
        assert!(has_live_text(&core, &texts, "RAIL_ONLY"));
        assert!(!has_live_text(&core, &texts, "LEFT_EXPANDED"));

        std::thread::sleep(Duration::from_millis(55));
        core.run_component_tasks();
        if let Some(batch) = core.commit() {
            track_texts(&mut texts, &batch.items);
        }
        assert!(has_live_text(&core, &texts, "LEFT_EXPANDED"));
        assert!(!has_live_text(&core, &texts, "RAIL_ONLY"));
        assert!((core.measure(left_slot).unwrap().frame.size.width.0 - 52.0).abs() < 0.5);

        assert!(core.component_event(left_slot, EventKind::MouseLeave, &mouse));
        if let Some(batch) = core.commit() {
            track_texts(&mut texts, &batch.items);
        }
        assert!(has_live_text(&core, &texts, "RAIL_ONLY"));
        assert!(!has_live_text(&core, &texts, "LEFT_EXPANDED"));

        let toc_slot = view_slots
            .iter()
            .find_map(|&(id, x, w, h)| {
                (x > 1150.0
                    && (w - 36.0).abs() < 1.0
                    && (h - 600.0).abs() < 1.0
                    && core.component_event(id, EventKind::MouseEnter, &mouse_at(10.0, 16.0)))
                .then_some(id)
            })
            .expect("right collapsed toc hover slot");
        core.run_component_tasks();
        std::thread::sleep(Duration::from_millis(25));
        assert!(core.component_event(toc_slot, EventKind::MouseMove, &mouse_at(10.0, 42.0)));
        core.run_component_tasks();
        std::thread::sleep(Duration::from_millis(25));
        assert!(core.component_event(toc_slot, EventKind::MouseMove, &mouse_at(10.0, 72.0)));
        core.run_component_tasks();
        std::thread::sleep(Duration::from_millis(25));
        core.run_component_tasks();
        if let Some(batch) = core.commit() {
            track_texts(&mut texts, &batch.items);
        }
        assert!(!has_live_text(&core, &texts, "本页目录"));

        std::thread::sleep(Duration::from_millis(55));
        core.run_component_tasks();
        let toc_expanded = core
            .commit()
            .expect("toc hover expand after stationary delay");
        track_texts(&mut texts, &toc_expanded.items);
        assert!(has_live_text(&core, &texts, "本页目录"));
        assert!(has_live_text(&core, &texts, "时钟"));
        assert!((core.measure(toc_slot).unwrap().frame.size.width.0 - 36.0).abs() < 0.5);

        assert!(core.component_event(toc_slot, EventKind::MouseLeave, &mouse));
        if let Some(batch) = core.commit() {
            track_texts(&mut texts, &batch.items);
        }
        assert!(!has_live_text(&core, &texts, "本页目录"));

        assert!(core.component_event(toc_slot, EventKind::MouseEnter, &mouse));
        core.run_component_tasks();
        std::thread::sleep(Duration::from_millis(80));
        core.run_component_tasks();
        let toc_reexpanded = core.commit().expect("toc hover expand again");
        track_texts(&mut texts, &toc_reexpanded.items);
        let pin_btn = toc_reexpanded
            .items
            .iter()
            .chain(toc_expanded.items.iter())
            .find_map(|item| match item {
                MountItem::ViewProps { id, props }
                    if props.accessibility.label.as_deref() == Some("展开本页目录")
                        && core.measure(*id).is_some() =>
                {
                    Some(*id)
                }
                _ => None,
            })
            .expect("pin toc open button");
        assert!(core.component_event(
            pin_btn,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default()),
        ));
        let pinned = core.commit().expect("pin toc open");
        track_texts(&mut texts, &pinned.items);
        assert!(core.measure(toc_slot).unwrap().frame.size.width.0 > 150.0);

        assert!(core.component_event(toc_slot, EventKind::MouseLeave, &mouse));
        if let Some(batch) = core.commit() {
            track_texts(&mut texts, &batch.items);
        }
        assert!(has_live_text(&core, &texts, "本页目录"));

        assert!(core.component_event(toc_slot, EventKind::MouseEnter, &mouse));
        if let Some(batch) = core.commit() {
            track_texts(&mut texts, &batch.items);
        }
        let collapse_btn = pinned
            .items
            .iter()
            .find_map(|item| match item {
                MountItem::ViewProps { id, props }
                    if props.accessibility.label.as_deref() == Some("收起本页目录")
                        && core.measure(*id).is_some() =>
                {
                    Some(*id)
                }
                _ => None,
            })
            .expect("collapse toc button");
        assert!(core.component_event(
            collapse_btn,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default()),
        ));
        if let Some(batch) = core.commit() {
            track_texts(&mut texts, &batch.items);
        }
        assert!(!has_live_text(&core, &texts, "本页目录"));
        assert!((core.measure(toc_slot).unwrap().frame.size.width.0 - 36.0).abs() < 0.5);
    }

    #[test]
    fn toggling_toc_or_left_sidebar_inside_parent_dynamic_does_not_remount_or_panic() {
        use nsh_core::{
            ApproxTextEngine, Core, EventKind, EventPayload, MountItem, PressEvent, element::Root,
        };

        thread_local! {
            static PARENT_DYNAMIC_RUNS: Cell<usize> = const { Cell::new(0) };
        }

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct DynamicWorkspaceProps {}

        #[component]
        fn DynamicWorkspaceHarness(
            _props: DynamicWorkspaceProps,
            _cx: Scope<NoEvent>,
        ) -> impl IntoElement {
            let ctx = crate::ui::state::StudioCtx::new_headless(json!({}), true);
            let active_ws = signal("configure");

            view().size_full().child(dynamic(move || {
                let ws = active_ws.get();
                PARENT_DYNAMIC_RUNS.with(|c| c.set(c.get() + 1));
                if ws != "configure" {
                    return text("OTHER_WS").into_element();
                }

                let toc = PageTocRegistry::new();
                let el_a = element_ref();
                let el_b = element_ref();
                let id_a = toc.alloc_id();
                let id_b = toc.alloc_id();
                toc.register_entry(id_a, 0, 0, 0, None, "时钟".into(), el_a);
                toc.register_entry(id_b, 1, 0, 0, None, "电流采样".into(), el_b);

                view()
                    .flex()
                    .flex_col()
                    .size_full()
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .child(sidebar_toggle_btn(&ctx, "configure", "导航栏"))
                            .child(
                                button()
                                    .accessibility_label("切换工作区")
                                    .on_press(move || active_ws.set("other")),
                            ),
                    )
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .flex_1()
                            .size_full()
                            .child(collapsible_sidebar_shell(
                                &ctx,
                                "configure",
                                |_| 240.0,
                                move |visually_collapsed| {
                                    view().child(dynamic(move || {
                                        if visually_collapsed.get() {
                                            text("RAIL_ONLY").into_element()
                                        } else {
                                            text("LEFT_EXPANDED").into_element()
                                        }
                                    }))
                                },
                            ))
                            .child(view().flex_1().h_full().child(text("MAIN_BODY")))
                            .child(render_page_toc_rail_responsive(
                                toc,
                                None,
                                None,
                                Some(ctx.nav_collapsed),
                            )),
                    )
                    .into_element()
            }))
        }

        let find_live_label = |core: &Core<ApproxTextEngine>, items: &[MountItem], label: &str| {
            items.iter().rev().find_map(|item| match item {
                MountItem::ViewProps { id, props }
                    if props.accessibility.label.as_deref() == Some(label)
                        && core.measure(*id).is_some() =>
                {
                    Some(*id)
                }
                _ => None,
            })
        };

        PARENT_DYNAMIC_RUNS.with(|c| c.set(0));
        crate::install();
        let mut core = Core::new(ApproxTextEngine, Size::new(px(1200.0), px(600.0)));
        core.mount_root(&Root::new::<DynamicWorkspaceHarness>(
            DynamicWorkspaceProps::default,
        ));
        let mut all_items = core.commit().expect("initial mount").items;
        assert_eq!(PARENT_DYNAMIC_RUNS.with(Cell::get), 1);

        let collapse_toc =
            find_live_label(&core, &all_items, "收起本页目录").expect("collapse toc btn");
        assert!(core.component_event(
            collapse_toc,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default()),
        ));
        if let Some(batch) = core.commit() {
            all_items.extend(batch.items);
        }
        assert_eq!(
            PARENT_DYNAMIC_RUNS.with(Cell::get),
            1,
            "toggling TOC must not re-run enclosing workspace dynamic"
        );

        let expand_toc =
            find_live_label(&core, &all_items, "展开本页目录").expect("expand toc btn");
        assert!(core.component_event(
            expand_toc,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default()),
        ));
        if let Some(batch) = core.commit() {
            all_items.extend(batch.items);
        }
        assert_eq!(PARENT_DYNAMIC_RUNS.with(Cell::get), 1);

        let collapse_left =
            find_live_label(&core, &all_items, "收起导航栏").expect("collapse left nav btn");
        assert!(core.component_event(
            collapse_left,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default()),
        ));
        if let Some(batch) = core.commit() {
            all_items.extend(batch.items);
        }
        assert_eq!(
            PARENT_DYNAMIC_RUNS.with(Cell::get),
            1,
            "toggling left sidebar must not re-run enclosing workspace dynamic"
        );

        let switch_ws = find_live_label(&core, &all_items, "切换工作区").expect("switch ws btn");
        assert!(core.component_event(
            switch_ws,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default()),
        ));
        if let Some(batch) = core.commit() {
            all_items.extend(batch.items);
        }
        assert_eq!(PARENT_DYNAMIC_RUNS.with(Cell::get), 2);
    }
}
