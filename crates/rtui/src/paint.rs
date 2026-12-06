use crate::{Color, Rect, Response, Theme};
use gpui::{App, Bounds, PathBuilder, Pixels, TextRun, Window, point, px, quad, size};

pub(crate) fn load_fonts(cx: &mut App) {
    cx.text_system()
        .add_fonts(vec![
            std::borrow::Cow::Borrowed(include_bytes!("../assets/fonts/MapleMono-CN-Regular.ttf")),
            std::borrow::Cow::Borrowed(include_bytes!("../assets/fonts/MapleMono-CN-Bold.ttf")),
            std::borrow::Cow::Borrowed(include_bytes!("../assets/fonts/Digital-7-Mono.ttf")),
        ])
        .expect("load LCD font");
}





#[derive(Clone, Copy)]
pub struct Font {
    pub size: f32,
    pub mono: bool,
    pub digital: bool,
}
impl Font {
    pub fn mono(size: f32) -> Self {
        Self {
            size,
            mono: true,
            digital: false,
        }
    }
    pub fn ui(size: f32) -> Self {
        Self {
            size,
            mono: false,
            digital: false,
        }
    }
    pub fn digital(size: f32) -> Self {
        Self {
            size,
            mono: false,
            digital: true,
        }
    }
}
#[derive(Clone)]
pub(crate) enum Command {
    Rounded(Rect, f32, Color),
    Line((f32, f32), (f32, f32), f32, Color),
    Text(Font, (f32, f32), String, Color),
}
pub struct Painter<'a> {
    pub(crate) commands: &'a mut Vec<Command>,
    pub(crate) response: Response,
    pub(crate) theme: Theme,
    pub(crate) visible: bool,
}
impl Painter<'_> {
    pub fn size(&self) -> (f32, f32) {
        (self.response.rect.w, self.response.rect.h)
    }
    pub fn theme(&self) -> &Theme {
        &self.theme
    }
    pub fn response(&self) -> Response {
        self.response
    }
    pub fn is_visible(&self) -> bool {
        self.visible
    }
    pub fn opaque(&mut self) {}
    pub fn rounded(&mut self, r: Rect, radius: f32, c: Color) {
        self.commands.push(Command::Rounded(r, radius, c));
    }
    pub fn rect(&mut self, r: Rect, c: Color) {
        self.rounded(r, 0., c);
    }
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), width: f32, c: Color) {
        if width > 0.0 && [a.0, a.1, b.0, b.1, width].iter().all(|v| v.is_finite()) {
            if a.0 == b.0 {
                if a.1 != b.1 {
                    self.rect(
                        Rect::new(a.0 - width * 0.5, a.1.min(b.1), width, (b.1 - a.1).abs()),
                        c,
                    );
                }
            } else if a.1 == b.1 {
                self.rect(
                    Rect::new(a.0.min(b.0), a.1 - width * 0.5, (b.0 - a.0).abs(), width),
                    c,
                );
            } else {
                self.commands.push(Command::Line(a, b, width, c));
            }
        }
    }
    pub fn text(&mut self, font: Font, point: (f32, f32), text: impl ToString, c: Color) {
        let text = text.to_string();
        if font.digital {
            let mut x = point.0;
            for character in text.chars() {
                if character == '.' {
                    let diameter = font.size * 0.22;
                    self.rounded(Rect::new(x + font.size * 0.07, point.1 + font.size * 1.03,
                        diameter, diameter), diameter * 0.5, c);
                    x += font.size * 0.34;
                    continue;
                }
                self.commands.push(Command::Text(font, (x, point.1), character.to_ascii_uppercase().to_string(), c));
                x += font.size * 0.816;
            }
        } else {
            self.commands.push(Command::Text(font, point, text, c));
        }
    }
    pub fn measure(&self, font: Font, text: &str) -> f32 {
        text.chars()
            .map(|c| {
                if font.digital {
                    if c == '.' {
                        font.size * 0.34
                    } else {
                        font.size * 0.816
                    }
                } else if c.is_ascii() {
                    font.size * 0.6
                } else {
                    font.size
                }
            })
            .sum()
    }
}
pub(crate) fn draw(
    commands: &[Command],
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    if !bounds.intersects(&window.content_mask().bounds) {
        return;
    }
    
    
    let point_at = |p: (f32, f32)| point(bounds.origin.x + px(p.0), bounds.origin.y + px(p.1));
    let mut index = 0;
    while index < commands.len() {
        
        match &commands[index] {
            Command::Rounded(r, radius, c) => window.paint_quad(quad(
                Bounds::new(point_at((r.x, r.y)), size(px(r.w.max(0.)), px(r.h.max(0.)))),
                px(*radius),
                gpui::Hsla::from(*c),
                px(0.),
                gpui::transparent_black(),
                gpui::BorderStyle::Solid,
            )),
            Command::Line(a, b, width, c) => {
                let mut path = PathBuilder::stroke(px(*width));
                path.move_to(point_at(*a));
                path.line_to(point_at(*b));
                let mut previous = *b;
                while index + 1 < commands.len() {
                    if let Command::Line(a, b, next_width, next_color) = &commands[index + 1] {
                        if next_width == width && next_color == c {
                            if *a != previous {
                                path.move_to(point_at(*a));
                            }
                            path.line_to(point_at(*b));
                            previous = *b;
                            
                            index += 1;
                            continue;
                        }
                    }
                    break;
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, gpui::Hsla::from(*c));
                }
            }
            Command::Text(font, p, text, c) => {
                let family = if font.digital {
                    "Digital-7 Mono"
                } else if font.mono {
                    "Maple Mono CN"
                } else {
                    "Maple Mono CN"
                };
                let face = gpui::font(family);
                let line = window.text_system().shape_line(
                    text.clone().into(),
                    px(if font.digital { font.size * 1.8 } else { font.size }),
                    &[TextRun {
                        len: text.len(),
                        font: face,
                        color: (*c).into(),
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    }],
                    None,
                );
                let _ = line.paint(point_at(*p), px(font.size * 1.25), window, cx);
            }
        }
        index += 1;
    }
    
}
