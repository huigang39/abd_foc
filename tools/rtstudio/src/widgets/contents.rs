use super::*;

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
                        pal::SIDEBAR_ACTIVE
                    } else {
                        AdaptiveColor::TRANSPARENT
                    })
                    .hover(|h| if !is_sel { h.bg(pal::HOVER_WHISPER) } else { h })
                    .when_some(guide.as_ref().and_then(|g| g.marker(&key)), |b, marker| b.child(marker))
                    .on_press(move || {
                        let _ = active_sig.try_set(Some(id_click));
                        ref_click.reveal(RevealOptions::default());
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
                                .bg(pal::BRAND_INK),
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
            .w(px(164.0))
            .h_full()
            .flex_shrink_0()
            .bg(pal::APP_BG)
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
