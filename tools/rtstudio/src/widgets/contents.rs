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
        list.sort_by_key(|x| (x.block_order, x.seq));
        list
    }
}

pub fn render_page_toc_rail(toc: PageTocRegistry) -> AnyElement {
    render_page_toc_rail_responsive(toc, None, None)
}

pub(crate) fn render_page_toc_rail_responsive(
    toc: PageTocRegistry,
    viewport_width: Option<Signal<f32>>,
    guide: Option<crate::shell::guide::Guide>,
) -> AnyElement {
    let show_toc = computed(move || {
        let style = crate::theme::live::current();
        match viewport_width {
            Some(sig) => style.layout.responsive(sig.get()).show_toc,
            None => true,
        }
    });
    dynamic(move || {
        if !show_toc.get() {
            return view().into_element();
        }
        let _ = toc.version.get();
        let entries = toc.sorted_items();
        if entries.len() < 2 {
            return view().into_element();
        }
        let metrics = move || {
            let style = crate::theme::live::current();
            match viewport_width {
                Some(sig) => style.layout.responsive(sig.get()),
                None => style.layout.responsive(1680.0),
            }
        };
        let first_id = entries.first().map(|e| e.id);

        let mut list_col = tabs()
            .orientation(Some(nsh_core::geometry::Axis::Vertical))
            .relative()
            .flex()
            .flex_col()
            .w_full()
            .border_l_1()
            .border_color(pal::BORDER)
            .gap_1()
            .indicator_class("inset-x-0 rounded-r-[7px]")
            .indicator_style(|s| {
                s.bg(pal::brand_soft())
                    .border_l(px(3.0))
                    .border_l_color(pal::brand_ink())
            });

        for item in entries {
            let id_click = item.id;
            let ref_click = item.el_ref;
            let active_sig = toc.active_id;
            let active_cache = toc.active_cache.clone();
            let jump = toc.jump;
            let key = format!("toc:{}", item.title);
            let guide = guide.clone();

            let is_sel = move || active_sig.get().or(first_id) == Some(id_click);
            let is_sel_hov = is_sel;
            let is_sel_txt = is_sel;

            list_col = list_col.child(
                tab()
                    .selected(is_sel)
                    .app_class("transition-transform duration-150 ease-out active:scale-[0.98]")
                    .relative()
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .min_h(move || px(metrics().nav_row_height))
                    .pl_3()
                    .pr_2p5()
                    .py_1()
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
                            RevealOptions::default().animated(!nsh_core::element::reduce_motion()),
                        );
                        let _ = jump.try_set(Some((id_click, Instant::now())));
                        if let Some(guide) = &guide {
                            guide.hit(&key);
                        }
                    })
                    .child(
                        text(item.title)
                            .app_class("transition-colors duration-200 ease-out")
                            .w_full()
                            .truncate()
                            .text_size(move || px(metrics().nav_font_size))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(move || {
                                if is_sel_txt() {
                                    pal::brand_ink()
                                } else {
                                    pal::TEXT_SECONDARY
                                }
                            }),
                    ),
            );
        }

        scroll()
            .w(move || px(metrics().toc_width))
            .h_full()
            .flex_shrink_0()
            .bg(pal::app_bg())
            .child(
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .pt_3()
                    .pb_3()
                    .pr_3()
                    .pl_1p5()
                    .gap_2()
                    .child(
                        text("本页目录")
                            .pl_3()
                            .text_size(move || px(metrics().nav_font_size))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::TEXT_SECONDARY),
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
