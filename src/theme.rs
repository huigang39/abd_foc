use eframe::egui::{
    self, Color32, FontData, FontDefinitions, FontFamily, FontId, Stroke, Theme, Visuals,
};

// Logical pixels at 100% zoom. Keep the same rhythm in native and painted widgets.
pub const SPACE_XS: f32 = 4.0;
pub const SPACE_SM: f32 = 8.0;
pub const SPACE_MD: f32 = 12.0;
pub const SPACE_LG: f32 = 16.0;
pub const SPACE_XL: f32 = 24.0;
pub const BODY_SIZE: f32 = 13.0;
pub const SMALL_SIZE: f32 = 12.0;
pub const HEADING_SIZE: f32 = 16.0;
pub const CONTROL_HEIGHT: f32 = 32.0;
pub const COMPACT_HEIGHT: f32 = 28.0;
pub const TOOLBAR_HEIGHT: f32 = 52.0;
pub const STATUS_HEIGHT: f32 = 36.0;
pub const FORM_MAX_WIDTH: f32 = 880.0;
pub const RADIUS: u8 = 7;
pub const CARD_RADIUS: u8 = 10;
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

pub fn scope_color(ctx: &egui::Context, index: usize) -> Color32 {
    if ctx.theme() == Theme::Dark {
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

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub surface: Color32,
    pub raised: Color32,
    pub raised_hot: Color32,
    pub inset: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub accent_hot: Color32,
    pub accent_press: Color32,
    pub accent_text: Color32,
    pub accent_soft: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub danger: Color32,
}

impl Palette {
    fn of(visuals: &Visuals, dark: bool) -> Self {
        let accent = visuals.selection.bg_fill;
        Self {
            bg: visuals.panel_fill,
            surface: visuals.window_fill,
            raised: visuals.widgets.inactive.bg_fill,
            raised_hot: visuals.widgets.hovered.bg_fill,
            inset: visuals.extreme_bg_color,
            border: visuals.widgets.noninteractive.bg_stroke.color,
            border_strong: visuals.widgets.hovered.bg_stroke.color,
            text: visuals.text_color(),
            muted: visuals.weak_text_color(),
            faint: visuals.weak_text_color().gamma_multiply(0.85),
            accent,
            accent_hot: accent.gamma_multiply(1.15),
            accent_press: accent.gamma_multiply(0.85),
            accent_text: visuals.hyperlink_color,
            accent_soft: tint(accent, if dark { 52 } else { 22 }),
            success: if dark {
                Color32::from_rgb(123, 212, 166)
            } else {
                Color32::from_rgb(38, 116, 81)
            },
            warning: visuals.warn_fg_color,
            danger: visuals.error_fg_color,
        }
    }
}

pub fn tint(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

pub fn palette(ctx: &egui::Context) -> Palette {
    let theme = ctx.theme();
    let style = ctx.style_of(theme);
    Palette::of(&style.visuals, theme == Theme::Dark)
}

pub fn accent(ctx: &egui::Context) -> Color32 {
    palette(ctx).accent_text
}

pub fn muted(ctx: &egui::Context) -> Color32 {
    palette(ctx).muted
}

pub fn faint(ctx: &egui::Context) -> Color32 {
    palette(ctx).faint
}

pub fn ink(ctx: &egui::Context) -> Color32 {
    palette(ctx).text
}

pub fn border(ctx: &egui::Context) -> Color32 {
    palette(ctx).border
}

pub fn bg(ctx: &egui::Context) -> Color32 {
    palette(ctx).bg
}

pub fn surface(ctx: &egui::Context) -> Color32 {
    palette(ctx).surface
}

pub fn inset(ctx: &egui::Context) -> Color32 {
    palette(ctx).inset
}

pub fn warn(ctx: &egui::Context) -> Color32 {
    palette(ctx).warning
}

pub fn error(ctx: &egui::Context) -> Color32 {
    palette(ctx).danger
}

pub fn success(ctx: &egui::Context) -> Color32 {
    palette(ctx).success
}

pub fn panel_frame(ctx: &egui::Context, padding: i8) -> egui::Frame {
    egui::Frame::new()
        .fill(surface(ctx))
        .stroke(Stroke::new(1.0_f32, border(ctx)))
        .corner_radius(CARD_RADIUS)
        .inner_margin(padding)
}

pub fn heading_font(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn install(ctx: &egui::Context) {
    egui_extras::install_image_loaders(ctx);
    ctx.set_fonts(fonts());
    ctx.set_theme(egui::ThemePreference::System);
    ctx.set_zoom_factor(1.0);
    for theme in [Theme::Light, Theme::Dark] {
        let mut style = (*ctx.style_of(theme)).clone();
        let dark = theme == Theme::Dark;
        let color = |light: [u8; 3], dark_rgb: [u8; 3]| {
            let rgb = if dark { dark_rgb } else { light };
            Color32::from_rgb(rgb[0], rgb[1], rgb[2])
        };
        let text = color([36, 43, 54], [232, 235, 240]);
        let muted = color([102, 112, 128], [164, 173, 186]);
        let edge = color([227, 230, 235], [53, 59, 69]);
        let accent = color([50, 102, 181], [49, 95, 158]);
        let accent_text = color([43, 95, 172], [137, 182, 250]);
        let visual = &mut style.visuals;
        visual.panel_fill = color([239, 241, 244], [24, 27, 33]);
        visual.window_fill = color([255, 255, 255], [35, 39, 47]);
        visual.extreme_bg_color = color([247, 248, 250], [27, 31, 38]);
        visual.text_edit_bg_color = Some(color([255, 255, 255], [27, 31, 38]));
        visual.override_text_color = Some(text);
        visual.weak_text_color = Some(muted);
        visual.faint_bg_color = color([247, 248, 250], [30, 34, 41]);
        visual.code_bg_color = visual.extreme_bg_color;
        visual.warn_fg_color = color([151, 103, 23], [225, 186, 112]);
        visual.error_fg_color = color([179, 68, 74], [240, 149, 155]);
        visual.window_stroke = Stroke::new(1.0_f32, edge);
        visual.selection.bg_fill = accent;
        visual.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
        visual.hyperlink_color = accent_text;
        visual.indent_has_left_vline = false;
        visual.window_corner_radius = 12.into();
        visual.menu_corner_radius = 10.into();
        for widget in [
            &mut visual.widgets.inactive,
            &mut visual.widgets.hovered,
            &mut visual.widgets.active,
            &mut visual.widgets.noninteractive,
            &mut visual.widgets.open,
        ] {
            widget.corner_radius = RADIUS.into();
            widget.bg_stroke = Stroke::new(1.0_f32, edge);
            widget.fg_stroke = Stroke::new(1.0_f32, text);
            widget.expansion = 0.0;
        }
        visual.widgets.noninteractive.bg_fill = visual.window_fill;
        visual.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, muted);
        visual.widgets.inactive.bg_fill = color([255, 255, 255], [41, 46, 55]);
        visual.widgets.inactive.weak_bg_fill = color([247, 248, 250], [41, 46, 55]);
        visual.widgets.hovered.bg_fill = color([241, 244, 248], [48, 55, 66]);
        visual.widgets.hovered.weak_bg_fill = visual.widgets.hovered.bg_fill;
        visual.widgets.hovered.bg_stroke =
            Stroke::new(1.0_f32, color([170, 184, 204], [91, 112, 141]));
        visual.widgets.active.bg_fill = color([232, 239, 249], [44, 60, 82]);
        visual.widgets.active.weak_bg_fill = visual.widgets.active.bg_fill;
        visual.widgets.active.bg_stroke = Stroke::new(1.0_f32, accent_text);
        visual.widgets.open.bg_fill = visual.widgets.active.bg_fill;
        visual.widgets.open.weak_bg_fill = visual.widgets.open.bg_fill;
        visual.widgets.open.bg_stroke = Stroke::new(1.0_f32, accent_text);
        style.text_styles = [
            (egui::TextStyle::Heading, FontId::proportional(HEADING_SIZE)),
            (egui::TextStyle::Body, FontId::proportional(BODY_SIZE)),
            (egui::TextStyle::Button, FontId::proportional(BODY_SIZE)),
            (egui::TextStyle::Small, FontId::proportional(SMALL_SIZE)),
            (egui::TextStyle::Monospace, FontId::monospace(BODY_SIZE)),
        ]
        .into();
        style.drag_value_text_style = egui::TextStyle::Monospace;
        style.animation_time = 0.16;
        style.spacing.item_spacing = egui::vec2(SPACE_SM, SPACE_SM);
        style.spacing.button_padding = egui::vec2(SPACE_MD, 7.0);
        style.spacing.interact_size = egui::vec2(40.0, CONTROL_HEIGHT);
        style.spacing.text_edit_width = 240.0;
        style.spacing.combo_width = 180.0;
        style.spacing.icon_width = 16.0;
        style.spacing.icon_width_inner = 10.0;
        style.spacing.icon_spacing = SPACE_SM;
        style.spacing.indent = SPACE_LG;
        style.spacing.menu_margin = egui::Margin::same(6);
        ctx.set_style_of(theme, style);
    }
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let mut paths = vec![
        std::path::PathBuf::from("/System/Library/Fonts/STHeiti Light.ttc"),
        std::path::PathBuf::from("/System/Library/Fonts/PingFang.ttc"),
    ];
    if let Some(w) = std::env::var_os("WINDIR") {
        paths.push(std::path::PathBuf::from(w).join("Fonts/msyh.ttc"));
    }
    paths.push("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc".into());
    if let Ok(assets) = std::fs::read_dir("/System/Library/AssetsV2/com_apple_MobileAsset_Font8") {
        for asset in assets.flatten() {
            let path = asset.path().join("AssetData/PingFang.ttc");
            if path.is_file() {
                paths.insert(0, path);
            }
        }
    }
    for path in paths {
        if let Ok(bytes) = std::fs::read(&path) {
            fonts.font_data.insert("cjk".into(), {
                let mut data = FontData::from_owned(bytes);
                if path.file_name().is_some_and(|name| name == "PingFang.ttc") {
                    data.index = 3;
                }
                data.into()
            });
            for family in [FontFamily::Proportional, FontFamily::Monospace] {
                fonts.families.entry(family).or_default().push("cjk".into());
            }
            break;
        }
    }
    fonts
}
