use super::{Color32, Id, InnerResponse, Response, Ui, Vec2, color};
use std::hash::Hash;

#[derive(Clone, Copy, Default)]
pub struct Margin {
    pub left: i8,
    pub right: i8,
    pub top: i8,
    pub bottom: i8,
}
impl Margin {
    pub const ZERO: Self = Self {
        left: 0,
        right: 0,
        top: 0,
        bottom: 0,
    };
    pub fn same(n: i8) -> Self {
        Self {
            left: n,
            right: n,
            top: n,
            bottom: n,
        }
    }
    pub fn symmetric(x: i8, y: i8) -> Self {
        Self {
            left: x,
            right: x,
            top: y,
            bottom: y,
        }
    }
}
impl From<i8> for Margin {
    fn from(n: i8) -> Self {
        Self::same(n)
    }
}
pub struct Frame {
    style: crate::toolkit::Style,
}
impl Frame {
    pub fn new() -> Self {
        Self {
            style: crate::toolkit::Style::column().w_fill().gap(8),
        }
    }
    pub fn fill(mut self, c: Color32) -> Self {
        self.style = self.style.bg(color(c));
        self
    }
    pub fn corner_radius(mut self, r: impl Into<f32>) -> Self {
        self.style = self.style.rounded(r.into());
        self
    }
    pub fn inner_margin(mut self, m: impl Into<Margin>) -> Self {
        let m = m.into();
        self.style = self
            .style
            .pl(m.left as f32)
            .pr(m.right as f32)
            .pt(m.top as f32)
            .pb(m.bottom as f32);
        self
    }
    pub fn show<R>(self, ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        ui.container(self.style, false, f)
    }
}
pub struct Grid {
    id: Id,
    columns: u32,
    gap: Vec2,
}
impl Grid {
    pub fn new(id: impl Hash) -> Self {
        Self {
            id: Id::new(id),
            columns: 2,
            gap: super::vec2(24.0, 12.0),
        }
    }
    pub fn num_columns(mut self, columns: usize) -> Self {
        self.columns = columns as u32;
        self
    }
    pub fn show<R>(self, ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let ctx = ui.ctx().clone();
        let id = ui.id().with(self.id);
        let (inner, response) = ui.native.key(id, |native| {
            native
                .grid_cols(self.columns)
                .w_fill()
                .gap_x(self.gap.x)
                .gap_y(self.gap.y)
                .children_with_response(|native| f(&mut Ui { native, ctx, id }))
        });
        InnerResponse {
            inner,
            response: Response::new(response, ui.ctx()),
        }
    }
}
pub struct ScrollArea {
    id: Id,
    height: Option<f32>,
    follow: bool,
    gap: f32,
}
impl ScrollArea {
    pub fn vertical() -> Self {
        Self {
            id: Id::new("scroll"),
            height: None,
            follow: false,
            gap: 8.0,
        }
    }
    pub fn stick_to_bottom(mut self, follow: bool) -> Self {
        self.follow = follow;
        self
    }
    pub fn spacing(mut self, gap: f32) -> Self {
        self.gap = gap.max(0.0);
        self
    }
    pub fn id_salt(mut self, id: impl Hash) -> Self {
        self.id = Id::new(id);
        self
    }
    pub fn max_height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }
    pub fn show<R>(self, ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R {
        {
            let ctx = ui.ctx().clone();
            let id = ui.id().with(self.id);
            ui.native.key(id, |native| {
                let scroll = native.scroll().w_fill().gap(self.gap).follow_end(self.follow);
                let scroll = if let Some(h) = self.height {
                    scroll.max_h(h).pr(14)
                } else {
                    scroll.h_fill()
                };
                scroll.children(|native| f(&mut Ui { native, ctx, id }))
            })
        }
    }
}
pub struct ProgressBar {
    fraction: f32,
    width: Option<f32>,
    height: f32,
    fill: Option<Color32>,
    text: Option<String>,
}
impl ProgressBar {
    pub fn new(fraction: f32) -> Self {
        Self {
            fraction,
            width: None,
            height: 12.0,
            fill: None,
            text: None,
        }
    }
    pub fn desired_height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }
    pub fn fill(mut self, color: Color32) -> Self {
        self.fill = Some(color);
        self
    }
    pub fn show_percentage(mut self) -> Self {
        self.text = Some(format!("{:.0}%", self.fraction * 100.0));
        self
    }
    pub fn text(mut self, text: impl ToString) -> Self {
        self.text = Some(text.to_string());
        self
    }
}
impl super::Widget for ProgressBar {
    fn show(self, ui: &mut Ui, width: Option<f32>, _enabled: bool) -> Response {
        let theme = ui.native.theme();
        let fill = self.fill.map(color).unwrap_or(theme.accent);
        let width = width.or(self.width).map_or(crate::toolkit::Sizing::FILL, Into::into);
        let response = ui
            .native
            .canvas(width, self.height)
            .aria_label(self.text.as_deref().unwrap_or("进度"))
            .aria_value(format!("{:.0}%", self.fraction * 100.0))
            .paint(|p| {
                let (w, h) = p.size();
                p.rounded(crate::toolkit::Rect::new(0.0, 0.0, w, h), 4.0, theme.muted);
                p.rounded(
                    crate::toolkit::Rect::new(0.0, 0.0, w * self.fraction.clamp(0.0, 1.0), h),
                    4.0,
                    fill,
                );
            });
        if let Some(text) = self.text {
            ui.native.text(text).muted();
        }
        Response::new(response, ui.ctx())
    }
}
