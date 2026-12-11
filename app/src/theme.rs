use crate::gui::{Color32, Context, FontId};

pub const SPACE_XS: f32 = 4.0;
pub const SPACE_SM: f32 = 8.0;
pub const SPACE_MD: f32 = 12.0;
pub const BODY_SIZE: f32 = 14.0;
pub const SMALL_SIZE: f32 = 12.0;
pub const HEADING_SIZE: f32 = 22.0;
pub const SECTION_SIZE: f32 = 16.0;
pub const SUBHEADING_SIZE: f32 = 14.0;
pub const CONTROL_HEIGHT: f32 = 34.0;
pub const COMPACT_HEIGHT: f32 = 28.0;
pub const RADIUS: u8 = 7;
pub const MOTION_SECONDS: f32 = 0.14;
pub fn scope_color(ctx: &Context, index: usize) -> Color32 {
    let [r, g, b] = abd_core::scope::plot::palette_rgb(ctx.theme().is_dark(), index);
    Color32::from_rgb(r, g, b)
}

pub fn themes() -> (crate::toolkit::Theme, crate::toolkit::Theme) {
    let common = |base: crate::toolkit::Theme| crate::toolkit::Theme {
        font_size: BODY_SIZE,
        font_size_sm: SMALL_SIZE,
        font_size_heading: SECTION_SIZE,
        font_size_title: HEADING_SIZE,
        control_height: CONTROL_HEIGHT,
        control_height_sm: COMPACT_HEIGHT,
        row_height: 32.0,
        spacing: 6.0,
        motion: MOTION_SECONDS,
        ..base
    };
    (
        common(crate::toolkit::Theme {
            background: crate::toolkit::Color::hex(0xf3f5f8),
            surface: crate::toolkit::Color::hex(0xffffff),
            border: crate::toolkit::Color::hex(0xdce0e6),
            muted: crate::toolkit::Color::hex(0xf1f3f6),
            muted_foreground: crate::toolkit::Color::hex(0x6b7482),
            foreground: crate::toolkit::Color::hex(0x28303b),
            ..crate::toolkit::Theme::light()
                .with_base_color(crate::toolkit::BaseColor::Slate)
                .with_radius(7.0)
                .with_accent(crate::toolkit::Color::hex(0x7c52cc))
        }),
        common(crate::toolkit::Theme {
            background: crate::toolkit::Color::hex(0x0f131b),
            surface: crate::toolkit::Color::hex(0x161b25),
            border: crate::toolkit::Color::hex(0x2c3442),
            muted: crate::toolkit::Color::hex(0x1f2633),
            muted_foreground: crate::toolkit::Color::hex(0x8e98aa),
            foreground: crate::toolkit::Color::hex(0xe3e8f0),
            ..crate::toolkit::Theme::dark()
                .with_base_color(crate::toolkit::BaseColor::Slate)
                .with_radius(7.0)
                .with_accent(crate::toolkit::Color::hex(0xb396ef))
        }),
    )
}
fn native(c: crate::toolkit::Color) -> Color32 {
    Color32::from_rgba_unmultiplied(
        (c.r * 255.0).round() as u8,
        (c.g * 255.0).round() as u8,
        (c.b * 255.0).round() as u8,
        (c.a * 255.0).round() as u8,
    )
}
#[derive(Clone, Copy)]
pub struct Palette {
    pub surface: Color32,
    pub inset: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub danger: Color32,
}
pub fn palette(ctx: &Context) -> Palette {
    let t = ctx.theme();
    Palette {
        surface: native(t.surface),
        inset: native(t.muted),
        text: native(t.foreground),
        muted: native(t.muted_foreground),
        accent: native(t.accent),
        success: native(t.success),
        warning: native(t.warning),
        danger: native(t.danger),
    }
}
pub fn tint(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}
pub fn heading_font(size: f32) -> FontId {
    FontId::proportional(size)
}
pub fn accent(ctx: &Context) -> Color32 {
    palette(ctx).accent
}
pub fn muted(ctx: &Context) -> Color32 {
    palette(ctx).muted
}
pub fn ink(ctx: &Context) -> Color32 {
    palette(ctx).text
}
pub fn surface(ctx: &Context) -> Color32 {
    palette(ctx).surface
}
pub fn inset(ctx: &Context) -> Color32 {
    palette(ctx).inset
}
pub fn warn(ctx: &Context) -> Color32 {
    palette(ctx).warning
}
pub fn error(ctx: &Context) -> Color32 {
    palette(ctx).danger
}
pub fn success(ctx: &Context) -> Color32 {
    palette(ctx).success
}
