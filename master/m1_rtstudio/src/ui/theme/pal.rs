use nsh_core::prelude::AdaptiveColor;
pub type AdaptiveColorAlias = AdaptiveColor;

macro_rules! live_colors {
    ($($key:ident => $getter:ident),+ $(,)?) => {
        pub(super) const EDITABLE: &[&str] = &[$(stringify!($key)),+];
        $(pub fn $getter() -> AdaptiveColor { super::live::color(stringify!($key), $key) })+
    };
}
live_colors! {
    APP_BG => app_bg,
    DOCK_CHROME_BG => dock_chrome_bg,
    SIDEBAR_BG => sidebar_bg,
    SIDEBAR_BORDER => sidebar_border,
    CARD_BG => card_bg,
    CARD_SUBTLE => card_subtle,
    FIELD_BG => field_bg,
    TAB_TRACK => tab_track,
    CONTROL_BORDER => control_border,
    PRIMARY => primary,
    PRIMARY_HOVER => primary_hover,
    PRIMARY_BORDER => primary_border,
    PRIMARY_FG => primary_fg,
    BRAND_INK => brand_ink,
    BRAND_SOFT => brand_soft,
    BRAND_BORDER => brand_border,
}

pub const FONT_UI: &str = "'MiSans', -apple-system, BlinkMacSystemFont, 'SF Pro Text', 'PingFang SC', 'Segoe UI', 'Microsoft YaHei UI', system-ui, sans-serif";
pub const FONT_MONO: &str = "ui-monospace, 'SF Mono', Menlo, Consolas, 'MiSans', monospace";
pub const FONT_LCD: &str = "'Digital-7 Mono', 'Digital-7'";

pub fn canvas_font_ui(weight: u16, size_px: f32) -> String {
    #[cfg(windows)]
    let (w, family) = (weight.min(500), "'Segoe UI'");
    #[cfg(not(windows))]
    let (w, family) = (
        weight,
        "-apple-system, 'SF Pro Text', 'PingFang SC', sans-serif",
    );
    format!("{w} {size_px}px {family}")
}

pub const APP_BG: AdaptiveColor = AdaptiveColor::rgb(0xF6F6F9, 0x16191F);
pub const DOCK_CHROME_BG: AdaptiveColor = AdaptiveColor::rgb(0xF1F2F5, 0x1A1D23);
pub const SIDEBAR_BG: AdaptiveColor = AdaptiveColor::rgb(0xECEDF0, 0x101319);
pub const SIDEBAR_BORDER: AdaptiveColor = AdaptiveColor::rgb(0xDEDEE1, 0x24272D);

pub const CARD_BG: AdaptiveColor = AdaptiveColor::rgb(0xFFFFFF, 0x1F2228);
pub const CARD_SUBTLE: AdaptiveColor = AdaptiveColor::rgb(0xF1F2F5, 0x1A1D23);
pub const RAISED_BG: AdaptiveColor = AdaptiveColor::rgb(0xF3F4F7, 0x33353B);
pub const FIELD_BG: AdaptiveColor = AdaptiveColor::rgb(0xFFFFFF, 0x16191F);
pub const FIELD_BORDER: AdaptiveColor = AdaptiveColor::rgb(0xC1C2C4, 0x393C42);
pub const TAB_TRACK: AdaptiveColor = AdaptiveColor::rgb(0xE9EAED, 0x252830);
pub const TRACK_BG: AdaptiveColor = AdaptiveColor::rgb(0xECEEF1, 0x252830);
pub const MUTED_BG: AdaptiveColor = AdaptiveColor::rgb(0xEEEFF2, 0x2A2D33);
pub const POPOVER_BG: AdaptiveColor = AdaptiveColor::rgb(0xF8F8FB, 0x1F2228);
pub const HOVER_SURFACE: AdaptiveColor = AdaptiveColor::rgb(0xEAECEF, 0x383A40);
pub const ACTIVE_SURFACE: AdaptiveColor = AdaptiveColor::rgb(0xDFE1E6, 0x4B4F57);
pub const HOVER_WHISPER: AdaptiveColor = AdaptiveColor {
    light: nsh_core::color::rgba(0x1013_190E).to_hsla(),
    dark: nsh_core::color::rgba(0xEEEF_F110).to_hsla(),
};
pub const HOVER_CLEAR: AdaptiveColor = AdaptiveColor {
    light: nsh_core::color::rgba(0x1013_1900).to_hsla(),
    dark: nsh_core::color::rgba(0xEEEF_F100).to_hsla(),
};
pub const TABLE_ZEBRA: AdaptiveColor = AdaptiveColor {
    light: nsh_core::color::rgba(0x1013_1908).to_hsla(),
    dark: nsh_core::color::rgba(0x0000_001C).to_hsla(),
};

pub const BORDER: AdaptiveColor = AdaptiveColor::rgb(0xE4E4E7, 0x2D3036);
pub const CONTROL_BORDER: AdaptiveColor = AdaptiveColor::rgb(0xCACBCD, 0x31343A);
pub const BORDER_STRONG: AdaptiveColor = AdaptiveColor::rgb(0xB8BAC0, 0x454952);

pub const TEXT_PRIMARY: AdaptiveColor = AdaptiveColor::rgb(0x101319, 0xEEEFF1);
pub const TEXT_SECONDARY: AdaptiveColor = AdaptiveColor::rgb(0x4E525A, 0xB4B8C0);
pub const TEXT_MUTED: AdaptiveColor = AdaptiveColor::rgb(0x5F636A, 0x9A9EA5);
pub const TEXT_FAINT: AdaptiveColor = AdaptiveColor::rgb(0x9A9DA3, 0x6B6F76);

pub const PRIMARY: AdaptiveColor = AdaptiveColor::rgb(0x00B424, 0x00DC30);
pub const PRIMARY_HOVER: AdaptiveColor = AdaptiveColor::rgb(0x009A1F, 0x22EB4E);
pub const PRIMARY_BORDER: AdaptiveColor = AdaptiveColor::rgb(0x00851B, 0x00B828);
pub const PRIMARY_FG: AdaptiveColor = AdaptiveColor::rgb(0xFFFFFF, 0x041A08);

pub const BRAND_INK: AdaptiveColor = AdaptiveColor::rgb(0x009E20, 0x1EE64A);
pub const BRAND_SOFT: AdaptiveColor = AdaptiveColor::rgb(0xE6FAEA, 0x0F2B15);
pub const BRAND_BORDER: AdaptiveColor = AdaptiveColor::rgb(0x7BE392, 0x186628);

pub const ACCENT_BLUE: AdaptiveColor = AdaptiveColor::rgb(0x3D63D1, 0x7EA8FF);
pub const ACCENT_BLUE_SOFT: AdaptiveColor = AdaptiveColor::rgb(0xECF0FC, 0x1E263B);
pub const ACCENT_BLUE_BORDER: AdaptiveColor = AdaptiveColor::rgb(0xC3D1F7, 0x354878);

pub const SUCCESS: AdaptiveColor = AdaptiveColor::rgb(0x00A822, 0x00E034);
pub const SUCCESS_SOFT: AdaptiveColor = AdaptiveColor::rgb(0xE6FAEA, 0x0F2B15);
pub const SUCCESS_BORDER: AdaptiveColor = AdaptiveColor::rgb(0x7BE392, 0x186628);

pub const WARNING: AdaptiveColor = AdaptiveColor::rgb(0xE0AA00, 0xFFD400);
pub const WARNING_BADGE: AdaptiveColor = AdaptiveColor::rgb(0xFFE000, 0xFFE000);
pub const WARNING_BADGE_BORDER: AdaptiveColor = AdaptiveColor::rgb(0xEBC800, 0xFFE000);
pub const WARNING_SOFT: AdaptiveColor = AdaptiveColor::rgb(0xFFF9D6, 0x2E2604);
pub const WARNING_BORDER: AdaptiveColor = AdaptiveColor::rgb(0xFFDA47, 0x8A7000);

pub const DANGER: AdaptiveColor = AdaptiveColor::rgb(0xE61010, 0xFF2424);
pub const DANGER_SOFT: AdaptiveColor = AdaptiveColor::rgb(0xFFECEC, 0x330E0E);
pub const DANGER_HOVER_BG: AdaptiveColor = AdaptiveColor::rgb(0xFFD6D6, 0x4A1414);
pub const DANGER_BORDER: AdaptiveColor = AdaptiveColor::rgb(0xFF9E9E, 0x851818);

pub const CARD_HOVER_BG: AdaptiveColor = AdaptiveColor::rgb(0xFCFFFC, 0x242830);

pub const DROP_ZONE_BG: AdaptiveColor = AdaptiveColor::rgb(0xE6FAEA, 0x0F2B15);
pub const DROP_ZONE_BORDER: AdaptiveColor = AdaptiveColor::rgb(0x00B424, 0x00DC30);

pub const SCOPE_LIGHT_PALETTE: [[u8; 3]; 9] = [
    [0, 180, 36],
    [52, 102, 204],
    [224, 170, 0],
    [110, 86, 196],
    [230, 16, 16],
    [24, 138, 134],
    [152, 74, 158],
    [132, 98, 56],
    [58, 62, 70],
];

pub const SCOPE_DARK_PALETTE: [[u8; 3]; 9] = [
    [0, 220, 48],
    [126, 168, 255],
    [255, 212, 0],
    [185, 162, 255],
    [255, 36, 36],
    [82, 212, 198],
    [226, 142, 228],
    [210, 168, 112],
    [214, 218, 226],
];

pub fn scope_rgb(is_dark: bool, index: usize) -> [u8; 3] {
    if is_dark {
        SCOPE_DARK_PALETTE[index % SCOPE_DARK_PALETTE.len()]
    } else {
        SCOPE_LIGHT_PALETTE[index % SCOPE_LIGHT_PALETTE.len()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_font_stacks_match_platform_defaults() {
        assert!(FONT_UI.starts_with("'MiSans'"));
        assert!(FONT_MONO.contains("'MiSans'"));
        #[cfg(windows)]
        {
            assert_eq!(canvas_font_ui(600, 11.0), "500 11px 'Segoe UI'");
            assert_eq!(canvas_font_ui(400, 12.0), "400 12px 'Segoe UI'");
        }
    }
}
