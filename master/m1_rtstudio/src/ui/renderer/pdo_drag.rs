use super::*;
use nsh_core::element::desktop::{WindowRef, current_window};
use nsh_core::geometry::Bounds;
use std::{cell::Cell, collections::BTreeMap};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Site {
    Tab(String),
    Pane(String),
}

type Rect = Bounds<Points>;

#[derive(Clone, PartialEq)]
struct Drag {
    label: String,
    pointer: Point<Points>,
    zones: Rc<Vec<(Site, Rect)>>,
}

fn parent_scope(id: &str) -> &str {
    id.split_once("::sub").map_or(id, |(root, _)| root)
}

fn is_sibling_pane(target: &str, candidate: &str) -> bool {
    candidate != target && parent_scope(candidate) == parent_scope(target)
}

fn hit(zones: &[(Site, Rect)], at: Point<Points>) -> Option<&(Site, Rect)> {
    zones.iter().find(|(_, r)| {
        let d = at - r.origin;
        d.x.0 >= 0. && d.y.0 >= 0. && d.x < r.size.width && d.y < r.size.height
    })
}

fn surface_origin(window: &WindowRef) -> Point<Points> {
    window
        .state()
        .map(|s| s.content_bounds.origin)
        .unwrap_or_default()
}

type Targets = BTreeMap<Site, (ElementRef, WindowRef)>;

#[derive(Clone)]
pub(crate) struct PdoDrag {
    refs: Rc<RefCell<Targets>>,
    serial: Rc<Cell<u64>>,
    drag: Signal<Option<Drag>>,
}

impl PdoDrag {
    pub(crate) fn new() -> Self {
        Self {
            refs: Default::default(),
            serial: Default::default(),
            drag: signal(None),
        }
    }

    fn register(&self, site: Site, anchor: ElementRef) -> ElementRef {
        let refs = Rc::clone(&self.refs);
        refs.borrow_mut()
            .insert(site.clone(), (anchor, current_window()));
        cleanup(move || {
            let mut refs = refs.borrow_mut();
            if refs.get(&site).is_some_and(|v| v.0 == anchor) {
                refs.remove(&site);
            }
        });
        anchor
    }

    pub(super) fn tab(&self, panel: &str, anchor: Option<ElementRef>) -> ElementRef {
        self.register(Site::Tab(panel.into()), anchor.unwrap_or_else(element_ref))
    }

    pub(super) fn pane(&self, panel: &str) -> ElementRef {
        self.register(Site::Pane(panel.into()), element_ref())
    }

    async fn measure(&self, ctx: &StudioCtx) -> Vec<(Site, Rect)> {
        let visible = ctx.visible_panels();
        let floating = ctx.floating_panels.get_untracked();
        let pending: Vec<_> = self
            .refs
            .borrow()
            .iter()
            .filter(|(site, _)| match site {
                Site::Tab(id) => !floating.contains_key(id),
                Site::Pane(id) => {
                    floating.contains_key(parent_scope(id))
                        || visible.iter().any(|panel| panel == parent_scope(id))
                }
            })
            .map(|(site, (anchor, window))| {
                (site.clone(), *anchor, window.clone(), anchor.measure())
            })
            .collect();
        let mut zones = Vec::new();
        for (site, anchor, window, answer) in pending {
            if let Some(m) = answer.await
                && m.frame.size.width.0 > 0.
                && m.frame.size.height.0 > 0.
                && self.refs.borrow().get(&site).is_some_and(|v| v.0 == anchor)
                && window.state().is_none_or(|s| s.visible && !s.minimized)
            {
                zones.push((
                    site,
                    Bounds {
                        origin: surface_origin(&window) + m.page,
                        size: m.frame.size,
                    },
                ));
            }
        }
        zones.sort_by_key(
            |(site, _)| !matches!(site, Site::Pane(id) if floating.contains_key(parent_scope(id))),
        );
        zones
    }

    fn start(&self, ctx: &StudioCtx, label: String, pointer: Point<Points>) {
        let serial = self.serial.get().wrapping_add(1);
        self.serial.set(serial);
        self.drag.set(Some(Drag {
            label,
            pointer,
            zones: Default::default(),
        }));
        let state = self.clone();
        let c = ctx.clone();
        ctx.spawn_task(async move {
            let zones = state.measure(&c).await;
            if state.serial.get() == serial {
                state.drag.update(|value| {
                    if let Some(d) = value {
                        d.zones = Rc::new(zones);
                    }
                });
            }
        });
    }

    fn finish(&self, ctx: &StudioCtx, channel: String, at: Point<Points>) {
        if self.drag.get_untracked().is_none() {
            return;
        }
        self.drag.set(None);
        let serial = self.serial.get();
        let c = ctx.clone();
        ctx.spawn_task(async move {
            let zones = c.pdo_drag.measure(&c).await;
            if c.pdo_drag.serial.get() != serial {
                return;
            }
            let Some((site, _)) = hit(&zones, at) else {
                return;
            };
            let id = match site {
                Site::Pane(id) | Site::Tab(id) => id,
            };
            let handler = c.scope_controls.borrow().get(id).cloned();
            if let Some(handler) = handler {
                if let Err(err) = handler(&json!({"op":"add_channel","channel":channel})) {
                    c.push_toast("warning", "通道未添加", err);
                    return;
                }
                if matches!(site, Site::Pane(_)) {
                    let siblings: Vec<_> = c
                        .scope_controls
                        .borrow()
                        .iter()
                        .filter(|(other, _)| is_sibling_pane(id, other))
                        .map(|(_, h)| Rc::clone(h))
                        .collect();
                    for sibling in siblings {
                        let _ = sibling(&json!({"op":"remove_channel","channel":channel}));
                    }
                    let mut selections = c.scope_selections.borrow_mut();
                    for (other, sel) in selections.iter_mut() {
                        if is_sibling_pane(id, other) {
                            sel.channels.retain(|ch| ch != &channel);
                            sel.hidden.remove(&channel);
                        }
                    }
                }
            } else if let Site::Tab(_) = site {
                let tab = c
                    .scope_target()
                    .and_then(|(_, root)| id.strip_prefix(&format!("{root}:")));
                let mut selections = c.scope_selections.borrow_mut();
                let selection = selections.entry(id.clone()).or_insert_with(|| {
                    c.scope_buf.borrow().scope_defaults(tab).unwrap_or_default()
                });
                selection.hidden.remove(&channel);
                if !selection.channels.contains(&channel) {
                    selection.channels.push(channel);
                }
            } else {
                return;
            }
            let parent = parent_scope(id);
            c.media_panel.set(parent.into());
            if matches!(site, Site::Tab(_)) {
                c.focus_or_open_dock_panel(None, id);
            }
        });
    }

    pub(super) fn source(&self, card: View, ctx: &StudioCtx, key: String, label: String) -> View {
        let start = ctx.clone();
        let end = ctx.clone();
        let drag = self.drag;
        let source = current_window();
        let first = source.clone();
        let last = source.clone();
        card.claim_touches(TouchClaim::on_move().ask(|request: &ClaimRequest| {
            let delta = request.event.gesture.delta;
            if delta.x.0.hypot(delta.y.0) >= 5. {
                request.claim();
            }
        }))
        .keep_touches(true)
        .on_responder_grant(move |e: &ResponderEvent| {
            start
                .pdo_drag
                .start(&start, label.clone(), surface_origin(&first) + e.page)
        })
        .on_responder_move(move |e: &ResponderEvent| {
            drag.update(|d| {
                if let Some(d) = d {
                    d.pointer = surface_origin(&source) + e.page;
                }
            })
        })
        .on_responder_release(move |e: &ResponderEvent| {
            end.pdo_drag
                .finish(&end, key.clone(), surface_origin(&last) + e.page)
        })
        .on_responder_terminate(move |_: &ResponderEvent| drag.set(None))
    }

    pub(crate) fn indicator(&self) -> AnyElement {
        let drag = self.drag;
        let window = current_window();
        dynamic(move || {
            let d = drag.get()?;
            let offset = surface_origin(&window);
            let target = hit(&d.zones, d.pointer);
            let over_target = target.is_some();
            let caption = if over_target {
                format!("+ {}", d.label)
            } else {
                d.label
            };
            let highlight = target.map(|(_, r)| {
                overlay()
                    .pointer_events(PointerEvents::None)
                    .focusable(false)
                    .app_class("transition-all duration-100 ease-out")
                    .left(r.origin.x - offset.x)
                    .top(r.origin.y - offset.y)
                    .w(r.size.width)
                    .h(r.size.height)
                    .bg(pal::ACCENT_BLUE_SOFT.opacity(0.24))
                    .border_2()
                    .border_color(pal::ACCENT_BLUE)
                    .rounded(px(6.))
            });
            Some(
                view()
                    .size(px(0.))
                    .pointer_events(PointerEvents::None)
                    .child(highlight)
                    .child(
                        overlay()
                            .pointer_events(PointerEvents::None)
                            .focusable(false)
                            .app_class("shadow-lg transition-colors duration-100 ease-out")
                            .left(d.pointer.x - offset.x + px(12.))
                            .top(d.pointer.y - offset.y + px(12.))
                            .px_2p5()
                            .py_1()
                            .rounded(px(6.))
                            .bg(if over_target {
                                pal::ACCENT_BLUE_SOFT
                            } else {
                                pal::POPOVER_BG
                            })
                            .border_1()
                            .border_color(pal::ACCENT_BLUE)
                            .child(
                                text(caption)
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(pal::ACCENT_BLUE),
                            ),
                    ),
            )
        })
        .into_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drop_targets_use_window_offsets_and_exclude_gaps_and_edges() {
        let point = |x, y| Point { x: px(x), y: px(y) };
        let rect = |x, y, w, h| Bounds {
            origin: point(x, y),
            size: Size::new(px(w), px(h)),
        };
        let panes = [
            (Site::Tab("a:cal".into()), rect(250., 30., 100., 28.)),
            (Site::Pane("a".into()), rect(250., 60., 500., 200.)),
            (Site::Pane("a::sub1".into()), rect(250., 262., 500., 200.)),
            (Site::Pane("b::sub2".into()), rect(752., 60., 300., 402.)),
        ];
        for (x, y, idx) in [
            (252., 32., 0),
            (450., 70., 1),
            (510., 262., 2),
            (1000., 440., 3),
        ] {
            assert_eq!(hit(&panes, point(x, y)).unwrap().0, panes[idx].0);
        }
        for (x, y) in [(249., 70.), (420., 260.), (750., 342.), (390., 462.)] {
            assert!(hit(&panes, point(x, y)).is_none());
        }
        assert_eq!(parent_scope("op::scope:cal::sub3"), "op::scope:cal");
        assert!(is_sibling_pane("op::scope::sub1", "op::scope"));
        assert!(is_sibling_pane("op::scope", "op::scope::sub1"));
        assert!(is_sibling_pane("op::scope::sub2", "op::scope::sub1"));
        assert!(!is_sibling_pane("op::scope::sub1", "op::scope::sub1"));
        assert!(!is_sibling_pane("op::scope::sub1", "op::scope:cal"));
    }
}
