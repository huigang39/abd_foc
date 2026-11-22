use eframe::egui::{self, Color32, FontData, FontFamily, FontId, Stroke};

pub const AMBER: Color32 = Color32::from_rgb(255, 143, 0);
pub const RED: Color32 = Color32::from_rgb(255, 0, 0);
pub const SELECTED: Color32 = Color32::from_rgb(0, 92, 128);
pub const CONTROL_HEIGHT: f32 = 20.0;
pub const SIDEBAR_WIDTH: f32 = 160.0;
pub const SCOPE_BG: Color32 = Color32::from_gray(10);
pub const SCOPE_GRID: Color32 = Color32::from_gray(42);
pub const SCOPE_TEXT: Color32 = Color32::from_gray(140);
pub const SCOPE_COLORS: [Color32; 3] = [
    Color32::from_rgb(111, 219, 166),
    Color32::from_rgb(117, 185, 247),
    Color32::from_rgb(235, 193, 109),
];

pub fn accent(ctx: &egui::Context) -> Color32 {
    ctx.style().visuals.hyperlink_color
}

pub fn muted(ctx: &egui::Context) -> Color32 {
    ctx.style().visuals.widgets.noninteractive.fg_stroke.color
}

pub fn border(ctx: &egui::Context) -> Color32 {
    ctx.style().visuals.widgets.noninteractive.bg_stroke.color
}

pub fn bg(ctx: &egui::Context) -> Color32 {
    ctx.style().visuals.panel_fill
}

pub fn surface(ctx: &egui::Context) -> Color32 {
    ctx.style().visuals.window_fill
}

pub fn inset(ctx: &egui::Context) -> Color32 {
    ctx.style().visuals.extreme_bg_color
}

pub fn soft(ctx: &egui::Context) -> Color32 {
    ctx.style().visuals.widgets.inactive.weak_bg_fill
}

pub fn warn(ctx: &egui::Context) -> Color32 {
    if ctx.theme() == egui::Theme::Dark {
        AMBER
    } else {
        Color32::from_rgb(176, 102, 0)
    }
}

pub fn error(ctx: &egui::Context) -> Color32 {
    if ctx.theme() == egui::Theme::Dark {
        RED
    } else {
        Color32::from_rgb(211, 0, 0)
    }
}

pub fn install(ctx: &egui::Context) {
    egui_extras::install_image_loaders(ctx);
    let mut fonts = egui::FontDefinitions::default();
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
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::ThemePreference::System);
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        ctx.style_mut_of(theme, |style| {
            style.spacing.button_padding = egui::vec2(8.0, 2.0);
            style.spacing.interact_size = egui::vec2(40.0, CONTROL_HEIGHT);
            let visuals = &mut style.visuals;
            visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::same(4);
            for widget in [
                &mut visuals.widgets.inactive,
                &mut visuals.widgets.hovered,
                &mut visuals.widgets.active,
                &mut visuals.widgets.open,
            ] {
                widget.corner_radius = egui::CornerRadius::same(6);
                widget.expansion = 0.0;
            }
            match theme {
                egui::Theme::Dark => {
                    visuals.hyperlink_color = Color32::from_rgb(90, 170, 255);
                    visuals.panel_fill = Color32::from_gray(20);
                    visuals.window_fill = Color32::from_gray(27);
                    visuals.extreme_bg_color = Color32::from_gray(10);
                    visuals.widgets.noninteractive.bg_stroke =
                        Stroke::new(1.0_f32, Color32::from_gray(60));
                    visuals.widgets.noninteractive.fg_stroke =
                        Stroke::new(1.0_f32, Color32::from_gray(110));
                    visuals.widgets.inactive.weak_bg_fill = Color32::from_gray(50);
                    visuals.widgets.inactive.fg_stroke.color = Color32::from_gray(215);
                    visuals.widgets.hovered.weak_bg_fill = Color32::from_gray(64);
                    visuals.widgets.hovered.fg_stroke.color = Color32::from_gray(245);
                    visuals.widgets.active.weak_bg_fill = Color32::from_gray(40);
                }
                egui::Theme::Light => {
                    visuals.hyperlink_color = Color32::from_rgb(0, 105, 217);
                    visuals.panel_fill = Color32::from_gray(246);
                    visuals.window_fill = Color32::from_gray(252);
                    visuals.extreme_bg_color = Color32::from_gray(255);
                    visuals.widgets.noninteractive.bg_stroke =
                        Stroke::new(1.0_f32, Color32::from_gray(185));
                    visuals.widgets.noninteractive.fg_stroke =
                        Stroke::new(1.0_f32, Color32::from_gray(100));
                    visuals.widgets.inactive.weak_bg_fill = Color32::from_gray(230);
                    visuals.widgets.inactive.fg_stroke.color = Color32::from_gray(35);
                    visuals.widgets.hovered.weak_bg_fill = Color32::from_gray(218);
                    visuals.widgets.hovered.fg_stroke.color = Color32::from_gray(10);
                    visuals.widgets.active.weak_bg_fill = Color32::from_gray(206);
                }
            }
        });
    }
    ctx.set_zoom_factor(1.0);
}

pub fn page_padding(_ctx: &egui::Context) -> f32 {
    8.0
}

pub fn panel_frame(ctx: &egui::Context, padding: i8) -> egui::Frame {
    egui::Frame::new()
        .fill(surface(ctx))
        .stroke(Stroke::new(1.0_f32, border(ctx)))
        .corner_radius(6)
        .inner_margin(padding)
}

pub fn heading_font(size: f32) -> FontId {
    FontId::proportional(size)
}
