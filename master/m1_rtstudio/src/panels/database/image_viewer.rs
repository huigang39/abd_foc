use crate::ui::{
    shell::capture,
    theme::pal,
    widgets::{compact_btn, compact_icon_btn},
};
use nsh_core::{
    MouseButton, MouseEvent, ResizeMode, WheelDelta, WheelEvent,
    desktop::WindowPosition,
    element::{blocking, desktop, image, set_clipboard_image},
    prelude::*,
};
use std::{cell::Cell, path::PathBuf, rc::Rc};

const MIN_ZOOM: f32 = 1.0;
const MAX_ZOOM: f32 = 16.0;
const DEFAULT_VIEWPORT_W: f32 = 1080.0;
const DEFAULT_VIEWPORT_H: f32 = 696.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ZoomViewState {
    pub scale: f32,
    pub pan_x: f32,
    pub pan_y: f32,
}

impl Default for ZoomViewState {
    fn default() -> Self {
        Self {
            scale: MIN_ZOOM,
            pan_x: 0.0,
            pan_y: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ImageRect {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl ZoomViewState {
    pub fn clamp(self, vw: f32, vh: f32) -> Self {
        let scale = if self.scale.is_finite() {
            self.scale.clamp(MIN_ZOOM, MAX_ZOOM)
        } else {
            MIN_ZOOM
        };
        let w = vw.max(0.0);
        let h = vh.max(0.0);
        let max_x = ((w * scale - w) * 0.5).max(0.0);
        let max_y = ((h * scale - h) * 0.5).max(0.0);
        Self {
            scale,
            pan_x: if self.pan_x.is_finite() {
                self.pan_x.clamp(-max_x, max_x)
            } else {
                0.0
            },
            pan_y: if self.pan_y.is_finite() {
                self.pan_y.clamp(-max_y, max_y)
            } else {
                0.0
            },
        }
    }

    pub fn zoom_at(self, vw: f32, vh: f32, cursor_x: f32, cursor_y: f32, factor: f32) -> Self {
        if !factor.is_finite() || factor <= 0.0 {
            return self.clamp(vw, vh);
        }
        let cur = self.clamp(vw, vh);
        let next_scale = (cur.scale * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        if (next_scale - cur.scale).abs() < 1e-5 {
            return cur;
        }
        let cx = vw * 0.5;
        let cy = vh * 0.5;
        let dx = cursor_x - cx;
        let dy = cursor_y - cy;
        let ratio = next_scale / cur.scale;
        Self {
            scale: next_scale,
            pan_x: dx - (dx - cur.pan_x) * ratio,
            pan_y: dy - (dy - cur.pan_y) * ratio,
        }
        .clamp(vw, vh)
    }

    pub fn zoom_center(self, vw: f32, vh: f32, factor: f32) -> Self {
        self.zoom_at(vw, vh, vw * 0.5, vh * 0.5, factor)
    }

    pub fn pan_by(self, vw: f32, vh: f32, dx: f32, dy: f32) -> Self {
        Self {
            scale: self.scale,
            pan_x: self.pan_x + dx,
            pan_y: self.pan_y + dy,
        }
        .clamp(vw, vh)
    }

    pub fn toggle_double_click(self, vw: f32, vh: f32, cursor_x: f32, cursor_y: f32) -> Self {
        if self.scale > 1.02 {
            Self::default()
        } else {
            self.zoom_at(vw, vh, cursor_x, cursor_y, 2.0)
        }
    }

    pub fn rect(self, vw: f32, vh: f32) -> ImageRect {
        let w = vw.max(1.0);
        let h = vh.max(1.0);
        let s = self.clamp(w, h);
        let width = w * s.scale;
        let height = h * s.scale;
        ImageRect {
            left: (w - width) * 0.5 + s.pan_x,
            top: (h - height) * 0.5 + s.pan_y,
            width,
            height,
        }
    }
}

pub(super) fn wheel_zoom_factor(delta: WheelDelta) -> Option<f32> {
    match delta {
        WheelDelta::Lines(l) => {
            if l.y.abs() < 0.05 {
                return None;
            }
            let mag = (l.y.abs() / 3.0).clamp(0.65, 3.0);
            let steps = if l.y < 0.0 { mag } else { -mag };
            Some(1.22_f32.powf(steps))
        }
        WheelDelta::Points(p) => {
            if p.y.0.abs() < 0.1 {
                return None;
            }
            let steps = (-p.y.0 / 100.0).clamp(-2.5, 2.5);
            Some(1.25_f32.powf(steps))
        }
    }
}

pub(crate) fn open_image_preview_window(path: PathBuf, title: String) {
    let copy_path = path.clone();
    let reveal_path = path.clone();
    let src: SharedString = path.to_string_lossy().into_owned().into();
    let _ = desktop::open_window(
        desktop::window()
            .title(format!("{title} · ABD-FOC"))
            .default_size(Size::new(px(1080.0), px(740.0)))
            .default_position(WindowPosition::Center)
            .restore_bounds(false)
            .content(move || {
                let copy_p = copy_path.clone();
                let reveal_p = reveal_path.clone();
                let note = signal(String::new());
                let viewport = signal((DEFAULT_VIEWPORT_W, DEFAULT_VIEWPORT_H));
                let zoom = signal(ZoomViewState::default());
                let dragging = signal(false);
                let moved = signal(false);
                let drag_anchor = Rc::new(Cell::new(None::<(f32, f32, ZoomViewState)>));
                let drag_down = Rc::clone(&drag_anchor);
                let drag_move = Rc::clone(&drag_anchor);
                let drag_up = Rc::clone(&drag_anchor);
                let drag_leave = Rc::clone(&drag_anchor);

                let toolbar = view()
                    .flex()
                    .flex_row()
                    .w_full()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .bg(pal::card_bg())
                    .border_b_1()
                    .border_color(pal::BORDER)
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1()
                            .child(compact_icon_btn("zoom-out", "缩小", false, move || {
                                let (vw, vh) = viewport.get_untracked();
                                zoom.set(zoom.get_untracked().zoom_center(vw, vh, 1.0 / 1.25));
                            }))
                            .child(dynamic(move || {
                                let s = zoom.get().scale;
                                let pct = format!("{}%", (s * 100.0).round() as u32);
                                crate::ui::widgets::compact_btn_fixed(
                                    58.0,
                                    pct,
                                    s > 1.01,
                                    move || {
                                        zoom.set(ZoomViewState::default());
                                    },
                                )
                            }))
                            .child(compact_icon_btn("zoom-in", "放大", false, move || {
                                let (vw, vh) = viewport.get_untracked();
                                zoom.set(zoom.get_untracked().zoom_center(vw, vh, 1.25));
                            }))
                            .child(dynamic(move || {
                                let can_reset = zoom.get().scale > 1.01;
                                crate::ui::widgets::compact_btn_stateful(
                                    None,
                                    "适应窗口",
                                    None,
                                    false,
                                    !can_reset,
                                    move || {
                                        zoom.set(ZoomViewState::default());
                                    },
                                )
                            })),
                    )
                    .child(dynamic(move || {
                        let msg = note.get();
                        let display = if msg.is_empty() {
                            "滚轮缩放 · 拖动平移 · 双击重置".to_owned()
                        } else {
                            msg
                        };
                        text(display)
                            .text_xs()
                            .flex_1()
                            .truncate()
                            .text_color(pal::TEXT_SECONDARY)
                    }))
                    .child(compact_btn("复制图片", false, move || {
                        let p = copy_p.clone();
                        spawn(async move {
                            if let Ok(Ok(bytes)) = blocking(move || std::fs::read(&p)).await {
                                set_clipboard_image(super::image_data_uri(&bytes));
                                note.set("图片已复制到剪贴板".into());
                            }
                        });
                    }))
                    .child(compact_btn("打开目录", false, move || {
                        capture::reveal_file(&reveal_p);
                    }));

                let canvas_wrap = view()
                    .relative()
                    .w_full()
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_hidden()
                    .bg(pal::app_bg())
                    .cursor(move || {
                        if dragging.get() {
                            Cursor::Grabbing
                        } else if zoom.get().scale > 1.01 {
                            Cursor::Grab
                        } else {
                            Cursor::ZoomIn
                        }
                    })
                    .on_layout(
                        move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                            let w = b.size.width.0.max(1.0);
                            let h = b.size.height.0.max(1.0);
                            let (ow, oh) = viewport.get_untracked();
                            if (w - ow).abs() >= 1.0 || (h - oh).abs() >= 1.0 {
                                viewport.set((w, h));
                                let cur = zoom.get_untracked();
                                let clamped = cur.clamp(w, h);
                                if clamped != cur {
                                    zoom.set(clamped);
                                }
                            }
                        },
                    )
                    .on_wheel(move |e: &WheelEvent| {
                        let Some(factor) = wheel_zoom_factor(e.delta) else {
                            return;
                        };
                        let (vw, vh) = viewport.get_untracked();
                        let next = zoom.get_untracked().zoom_at(
                            vw,
                            vh,
                            e.position.x.0,
                            e.position.y.0,
                            factor,
                        );
                        zoom.set(next);
                    })
                    .on_press_down(move |e: &PressEvent| {
                        moved.set(false);
                        let cur = zoom.get_untracked();
                        if cur.scale > 1.01 {
                            drag_down.set(Some((e.position.x.0, e.position.y.0, cur)));
                        } else {
                            drag_down.set(None);
                        }
                    })
                    .on_mouse_move(move |e: &MouseEvent| {
                        if e.pressed_button != Some(MouseButton::Left) {
                            if drag_move.get().is_some() {
                                drag_move.set(None);
                                dragging.set(false);
                            }
                            return;
                        }
                        let Some((x0, y0, base)) = drag_move.get() else {
                            return;
                        };
                        let dx = e.position.x.0 - x0;
                        let dy = e.position.y.0 - y0;
                        if !moved.get_untracked() && dx.abs() < 2.0 && dy.abs() < 2.0 {
                            return;
                        }
                        moved.set(true);
                        if !dragging.get_untracked() {
                            dragging.set(true);
                        }
                        let (vw, vh) = viewport.get_untracked();
                        zoom.set(base.pan_by(vw, vh, dx, dy));
                    })
                    .on_mouse_up(move |_: &MouseEvent| {
                        drag_up.set(None);
                        dragging.set(false);
                    })
                    .on_mouse_leave(move |_: &MouseEvent| {
                        drag_leave.set(None);
                        dragging.set(false);
                    })
                    .on_press(move |e: &PressEvent| {
                        if !moved.get_untracked() && e.clicks >= 2 {
                            let (vw, vh) = viewport.get_untracked();
                            let next = zoom.get_untracked().toggle_double_click(
                                vw,
                                vh,
                                e.position.x.0,
                                e.position.y.0,
                            );
                            zoom.set(next);
                        }
                    })
                    .child(
                        image(src.clone())
                            .absolute()
                            .pointer_events(PointerEvents::None)
                            .left(move || {
                                let (vw, vh) = viewport.get();
                                px(zoom.get().rect(vw, vh).left)
                            })
                            .top(move || {
                                let (vw, vh) = viewport.get();
                                px(zoom.get().rect(vw, vh).top)
                            })
                            .w(move || {
                                let (vw, vh) = viewport.get();
                                px(zoom.get().rect(vw, vh).width)
                            })
                            .h(move || {
                                let (vw, vh) = viewport.get();
                                px(zoom.get().rect(vw, vh).height)
                            })
                            .object_fit(ResizeMode::Contain),
                    );

                view()
                    .size_full()
                    .flex()
                    .flex_col()
                    .bg(pal::app_bg())
                    .font_family(pal::FONT_UI)
                    .child(toolbar)
                    .child(canvas_wrap)
            }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_zoom_keeps_cursor_anchor_and_clamps_on_reset() {
        let vw = 1000.0;
        let vh = 600.0;
        let s0 = ZoomViewState::default();
        let s1 = s0.zoom_at(vw, vh, 800.0, 450.0, 2.0);
        assert!((s1.scale - 2.0).abs() < 1e-4);
        let r0 = s0.rect(vw, vh);
        let r1 = s1.rect(vw, vh);
        let u0 = (800.0 - r0.left) / r0.width;
        let v0 = (450.0 - r0.top) / r0.height;
        let u1 = (800.0 - r1.left) / r1.width;
        let v1 = (450.0 - r1.top) / r1.height;
        assert!((u0 - u1).abs() < 1e-4);
        assert!((v0 - v1).abs() < 1e-4);

        let s2 = s1.zoom_at(vw, vh, 800.0, 450.0, 0.2);
        assert_eq!(s2, ZoomViewState::default());
        assert_eq!(
            s2.rect(vw, vh),
            ImageRect {
                left: 0.0,
                top: 0.0,
                width: vw,
                height: vh,
            }
        );
    }

    #[test]
    fn pan_and_double_click_respect_viewport_bounds() {
        let vw = 800.0;
        let vh = 600.0;
        let zoomed = ZoomViewState::default().toggle_double_click(vw, vh, 400.0, 300.0);
        assert!((zoomed.scale - 2.0).abs() < 1e-4);
        let panned = zoomed.pan_by(vw, vh, 2000.0, -2000.0);
        assert!((panned.pan_x - 400.0).abs() < 1e-4);
        assert!((panned.pan_y + 300.0).abs() < 1e-4);
        let reset = panned.toggle_double_click(vw, vh, 400.0, 300.0);
        assert_eq!(reset, ZoomViewState::default());
    }

    #[test]
    fn wheel_factor_direction_matches_scroll_convention() {
        let up_lines = wheel_zoom_factor(WheelDelta::Lines(point(0.0, -3.0))).unwrap();
        let down_lines = wheel_zoom_factor(WheelDelta::Lines(point(0.0, 3.0))).unwrap();
        assert!(up_lines > 1.0);
        assert!(down_lines < 1.0);
        assert!((up_lines * down_lines - 1.0).abs() < 1e-4);

        let up_pts = wheel_zoom_factor(WheelDelta::Points(point(px(0.0), px(-60.0)))).unwrap();
        let down_pts = wheel_zoom_factor(WheelDelta::Points(point(px(0.0), px(60.0)))).unwrap();
        assert!(up_pts > 1.0);
        assert!(down_pts < 1.0);
        assert!(wheel_zoom_factor(WheelDelta::Points(point(px(0.0), px(0.0)))).is_none());
    }
}
