use crate::gui::{Color32, Context, FontId};

pub const SPACE_XS: f32 = 4.0;
pub const SPACE_SM: f32 = 8.0;
pub const SPACE_MD: f32 = 12.0;
pub const BODY_SIZE: f32 = 14.0;
pub const SMALL_SIZE: f32 = 12.0;
pub const HEADING_SIZE: f32 = 22.0;
pub const SECTION_SIZE: f32 = 16.0;
pub const SUBHEADING_SIZE: f32 = 14.0;
pub const CONTROL_HEIGHT: f32 = 32.0;
pub const COMPACT_HEIGHT: f32 = 28.0;
pub const RADIUS: u8 = 6;
pub const MOTION_SECONDS: f32 = 0.14;
const SCOPE_COLORS: [Color32; 9] = [
    Color32::from_rgb(111, 219, 166),
    Color32::from_rgb(117, 185, 247),
    Color32::from_rgb(235, 193, 109),
    Color32::from_rgb(214, 134, 224),
    Color32::from_rgb(237, 137, 108),
    Color32::from_rgb(74, 190, 192),
    Color32::from_rgb(166, 152, 237),
    Color32::from_rgb(205, 162, 107),
    Color32::from_rgb(213, 118, 162),
];

pub fn scope_color(ctx: &Context, index: usize) -> Color32 {
    if ctx.theme().is_dark() {
        SCOPE_COLORS[index % SCOPE_COLORS.len()]
    } else {
        const COLORS: [Color32; 9] = [
            Color32::from_rgb(35, 132, 96),
            Color32::from_rgb(50, 102, 181),
            Color32::from_rgb(154, 108, 24),
            Color32::from_rgb(147, 77, 165),
            Color32::from_rgb(183, 83, 52),
            Color32::from_rgb(30, 128, 136),
            Color32::from_rgb(107, 90, 174),
            Color32::from_rgb(139, 102, 62),
            Color32::from_rgb(170, 74, 111),
        ];
        COLORS[index % COLORS.len()]
    }
}

pub fn themes() -> (rtui::Theme, rtui::Theme) {
    let common = |base: rtui::Theme| rtui::Theme {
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
        common(rtui::Theme {
            background: rtui::Color::hex(0xf3f5f7),
            surface: rtui::Color::hex(0xfcfcfc),
            border: rtui::Color::hex(0xd5d7da),
            muted: rtui::Color::hex(0xf2f3f4),
            muted_foreground: rtui::Color::hex(0x929aa3),
            foreground: rtui::Color::hex(0x5c626b),
            ..rtui::Theme::light()
                .with_base_color(rtui::BaseColor::Slate)
                .with_radius(6.0)
                .with_accent(rtui::Color::hex(0x8057cf))
        }),
        common(rtui::Theme {
            background: rtui::Color::hex(0x10141c),
            surface: rtui::Color::hex(0x151a24),
            border: rtui::Color::hex(0x303744),
            muted: rtui::Color::hex(0x1e2531),
            muted_foreground: rtui::Color::hex(0x8993a5),
            foreground: rtui::Color::hex(0xd0d6df),
            ..rtui::Theme::dark()
                .with_base_color(rtui::BaseColor::Slate)
                .with_radius(6.0)
                .with_accent(rtui::Color::hex(0xb396ef))
        }),
    )
}
fn native(c: rtui::Color) -> Color32 {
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
