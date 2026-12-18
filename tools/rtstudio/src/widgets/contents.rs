use super::*;
use std::time::{Duration, Instant};

const JUMP_TIME: Duration = Duration::from_millis(1560);

fn highlight_strength(elapsed: Duration, reduced_motion: bool) -> f32 {
    if elapsed >= JUMP_TIME {
        return 0.;
    }
    // Two soft pulses. The first crest lands after the animated scroll.
    // Keep the color cue when Windows disables movement, at lower contrast.
    let phase = elapsed.as_secs_f32() / JUMP_TIME.as_secs_f32();
    let peak = if reduced_motion { 0.8 } else { 1. };
    peak * (phase * std::f32::consts::TAU).sin().powi(2)
}

#[derive(Clone, Copy)]
pub(super) struct JumpHighlight(Signal<f32>);

impl JumpHighlight {
    pub(super) fn tint(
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
    pub seq: u64,
    pub title: String,
    pub el_ref: ElementRef,
}

#[derive(Clone)]
pub struct PageTocRegistry {
    next_id: Rc<Cell<u64>>,
    version_counter: Rc<Cell<u64>>,
    active_cache: Rc<Cell<Option<u64>>>,
    jump: Signal<Option<(u64, Instant)>>,
    pub(super) block_order: u32,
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

    // Keep the animation on the card. The navigation buttons themselves are
    // replaced whenever selection changes, including during a reveal.
    pub(super) fn highlight(&self, id: u64) -> JumpHighlight {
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

    pub fn register_mounted(&self, id: u64, block_order: u32, title: String, el_ref: ElementRef) {
        let mut changed = false;
        {
            let mut list = self.items.borrow_mut();
            if let Some(existing) = list.iter_mut().find(|x| x.id == id) {
                if existing.title != title || existing.block_order != block_order {
                    existing.title = title;
                    existing.block_order = block_order;
                    existing.el_ref = el_ref;
                    changed = true;
                }
            } else {
                list.push(TocItem {
                    id,
                    block_order,
                    seq: id,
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

    pub(crate) fn reveal_title(&self, title: &str) {
        let Some(item) = self.sorted_items().into_iter().find(|item| item.title == title) else {
            return;
        };
        self.active_cache.set(Some(item.id));
        let _ = self.active_id.try_set(Some(item.id));
        item.el_ref.reveal(
            RevealOptions::default().animated(!nsh_core::element::reduce_motion()),
        );
        let _ = self.jump.try_set(Some((item.id, Instant::now())));
    }

    pub fn sorted_items(&self) -> Vec<TocItem> {
        let mut list = self.items.borrow().clone();
        list.sort_by_key(|x| (x.block_order, x.seq));
        list
    }
}

pub fn render_page_toc_rail(toc: PageTocRegistry) -> AnyElement {
    render_page_toc_rail_guided(toc, None)
}

pub(crate) fn render_page_toc_rail_guided(
    toc: PageTocRegistry,
    guide: Option<crate::shell::guide::Guide>,
) -> AnyElement {
    dynamic(move || {
        let _ = toc.version.get();
        let cur_active = toc.active_id.get();
        let entries = toc.sorted_items();
        if entries.len() < 2 {
            return view().into_element();
        }
        let eff_active = cur_active.or_else(|| entries.first().map(|e| e.id));

        let mut list_col = view()
            .flex()
            .flex_col()
            .w_full()
            .border_l_1()
            .border_color(pal::BORDER)
            .gap_0p5();

        for item in entries {
            let is_sel = eff_active == Some(item.id);
            let id_click = item.id;
            let ref_click = item.el_ref;
            let active_sig = toc.active_id;
            let active_cache = toc.active_cache.clone();
            let jump = toc.jump;
            let key = format!("toc:{}", item.title);
            let guide = guide.clone();

            list_col = list_col.child(
                button()
                    .selected(is_sel)
                    .relative()
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .min_h(px(26.0))
                    .pl_3()
                    .pr_2()
                    .py_1()
                    .rounded_r(px(6.0))
                    .cursor(Cursor::Pointer)
                    .bg(if is_sel {
                        pal::sidebar_active()
                    } else {
                        AdaptiveColor::TRANSPARENT
                    })
                    .hover(|h| if !is_sel { h.bg(pal::HOVER_WHISPER) } else { h })
                    .when_some(guide.as_ref().and_then(|g| g.marker(&key)), |b, marker| {
                        b.child(marker)
                    })
                    .on_press(move || {
                        active_cache.set(Some(id_click));
                        let _ = active_sig.try_set(Some(id_click));
                        ref_click.reveal(
                            RevealOptions::default().animated(!nsh_core::element::reduce_motion()),
                        );
                        let _ = jump.try_set(Some((id_click, Instant::now())));
                        if let Some(guide) = &guide {
                            guide.hit(&key);
                        }
                    })
                    .when(is_sel, |b| {
                        b.child(
                            view()
                                .absolute()
                                .left(px(-1.0))
                                .top(px(5.0))
                                .bottom(px(5.0))
                                .w(px(2.5))
                                .rounded_full()
                                .bg(pal::brand_ink()),
                        )
                    })
                    .child(
                        text(item.title)
                            .w_full()
                            .truncate()
                            .text_xs()
                            .font_weight(if is_sel {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if is_sel {
                                pal::TEXT_PRIMARY
                            } else {
                                pal::TEXT_MUTED
                            }),
                    ),
            );
        }

        scroll()
            .w(px(f32::from(
                crate::theme::live::current().layout.toc_width,
            )))
            .h_full()
            .flex_shrink_0()
            .bg(pal::app_bg())
            .child(
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .pt_4()
                    .pb_4()
                    .pr_3()
                    .pl_1()
                    .gap_2()
                    .child(
                        text("本页目录")
                            .pl_3()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::TEXT_FAINT),
                    )
                    .child(list_col),
            )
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
}
