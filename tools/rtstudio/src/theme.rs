use nsh_core::{
    element::{ImageSrc, svg},
    prelude::*,
};

/// Official `NSH Gallery UI` theme JSON (`longbridge/nsh/examples/nsh-gallery-ui/theme.json`).
pub const GALLERY_THEME_JSON: &str = r##"{
  "name": "NSH Gallery UI",
  "cssVars": {
    "theme": {
      "radius": "10px",
      "radius-card": "12px",
      "radius-control": "7px",
      "brand-fill": "#b4e04a",
      "on-brand": "#13160c",
      "scrim": "rgba(0,0,0,0.45)",
      "window-close": "#ff5f57",
      "window-minimize": "#febc2e",
      "window-zoom": "#28c840",
      "window-control-ink": "color-mix(in srgb, #000000 50%, transparent)",
      "window-control-edge": "color-mix(in srgb, #000000 12%, transparent)"
    },
    "light": {
      "background": "#f6f6f9",
      "foreground": "#101319",
      "card": "#ffffff",
      "card-foreground": "var(--foreground)",
      "popover": "#f8f8fb",
      "popover-foreground": "var(--foreground)",
      "primary": "#b4e04a",
      "primary-foreground": "#13160c",
      "secondary": "var(--raised)",
      "secondary-foreground": "var(--foreground)",
      "muted": "#eeeff2",
      "muted-foreground": "#5f636a",
      "accent": "#e8eaec",
      "accent-foreground": "var(--foreground)",
      "destructive": "#d43a4a",
      "border": "#cacbcd",
      "input": "#c1c2c4",
      "ring": "#a3a8b2",
      "chart-1": "#8fc21f",
      "chart-2": "#3a3d43",
      "chart-3": "#7d828b",
      "chart-4": "#b4b8bf",
      "chart-5": "#dedfe2",
      "sidebar": "#ecedf0",
      "sidebar-foreground": "var(--foreground)",
      "sidebar-primary": "var(--primary)",
      "sidebar-primary-foreground": "var(--primary-foreground)",
      "sidebar-accent": "var(--field)",
      "sidebar-accent-foreground": "var(--foreground)",
      "sidebar-border": "#dedee1",
      "sidebar-ring": "var(--ring)",
      "inset": "#f1f2f5",
      "raised": "#f3f4f7",
      "field": "#ffffff",
      "line": "#e4e4e7",
      "faint": "#9a9da3",
      "brand": "#4a840a",
      "track": "#e9eaed",
      "knob": "#ffffff",
      "code": "#2a2d33",
      "info": "#3d63d1",
      "warn": "#b26a00",
      "up": "#4f8f1a",
      "down": "#d9482b",
      "brand-tint": "color-mix(in srgb, #8cc01d 16%, transparent)",
      "info-tint": "color-mix(in srgb, var(--info) 10%, transparent)",
      "warn-tint": "color-mix(in srgb, var(--warn) 11%, transparent)",
      "destructive-tint": "color-mix(in srgb, var(--destructive) 10%, transparent)",
      "up-tint": "color-mix(in srgb, var(--up) 10%, transparent)",
      "down-tint": "color-mix(in srgb, var(--down) 10%, transparent)",
      "violet": "#6e56c4"
    },
    "dark": {
      "background": "#16191f",
      "foreground": "#eeeff1",
      "card": "#1f2228",
      "card-foreground": "var(--foreground)",
      "popover": "#1f2228",
      "popover-foreground": "var(--foreground)",
      "primary": "#c4ec6a",
      "primary-foreground": "#13160c",
      "secondary": "var(--raised)",
      "secondary-foreground": "var(--foreground)",
      "muted": "#2a2d33",
      "muted-foreground": "#9a9ea5",
      "accent": "#303339",
      "accent-foreground": "var(--foreground)",
      "destructive": "#ff6170",
      "border": "#31343a",
      "input": "#393c42",
      "ring": "#5d636e",
      "chart-1": "#c8f26d",
      "chart-2": "#e5e6e9",
      "chart-3": "#9ea2aa",
      "chart-4": "#686c74",
      "chart-5": "#43464c",
      "sidebar": "#101319",
      "sidebar-foreground": "var(--foreground)",
      "sidebar-primary": "var(--primary)",
      "sidebar-primary-foreground": "var(--primary-foreground)",
      "sidebar-accent": "#25282e",
      "sidebar-accent-foreground": "var(--foreground)",
      "sidebar-border": "#24272d",
      "sidebar-ring": "var(--ring)",
      "inset": "#1a1d23",
      "raised": "#33353b",
      "field": "#16191f",
      "line": "#2d3036",
      "faint": "#6b6f76",
      "brand": "#c8f26d",
      "track": "#33363c",
      "knob": "#e4e5e8",
      "code": "#d9dde3",
      "info": "#7ea8ff",
      "warn": "#ffb547",
      "up": "#9fd94c",
      "down": "#ff6b4a",
      "brand-tint": "color-mix(in srgb, var(--brand) 14%, transparent)",
      "info-tint": "color-mix(in srgb, var(--info) 16%, transparent)",
      "warn-tint": "color-mix(in srgb, var(--warn) 16%, transparent)",
      "destructive-tint": "color-mix(in srgb, var(--destructive) 16%, transparent)",
      "up-tint": "color-mix(in srgb, var(--up) 16%, transparent)",
      "down-tint": "color-mix(in srgb, var(--down) 16%, transparent)",
      "violet": "#b9a2ff"
    }
  }
}"##;

/// NSH Gallery UI Design System (`https://nsh.dev/zh-CN/gallery/` · `nsh-gallery-ui/theme.json` + `finishes.json`):
/// Graphite/paper neutral surfaces, crisp system sans-serif tabular figures (`Digital-7` preserved strictly for LCD),
/// and signature citrus primary accent (`#b4e04a` / `#c4ec6a`) with olive brand ink (`#4a840a` / `#c8f26d`).
pub mod pal {
    use nsh_core::prelude::AdaptiveColor;
    pub type AdaptiveColorAlias = AdaptiveColor;

    pub const FONT_UI: &str =
        "-apple-system, BlinkMacSystemFont, 'SF Pro Text', 'PingFang SC', 'Microsoft YaHei', system-ui, sans-serif";
    pub const FONT_MONO: &str = "ui-monospace, 'SF Mono', Menlo, Consolas, monospace";
    pub const FONT_LCD: &str = "Digital-7 Mono";

    // Surfaces (`background`, `inset`, `sidebar`, `card`, `raised`, `field`, `muted`, `popover`)
    pub const APP_BG: AdaptiveColor = AdaptiveColor::rgb(0xF6F6F9, 0x16191F);
    pub const DOCK_CHROME_BG: AdaptiveColor = AdaptiveColor::rgb(0xF1F2F5, 0x1A1D23);
    pub const SIDEBAR_BG: AdaptiveColor = AdaptiveColor::rgb(0xECEDF0, 0x101319);
    pub const SIDEBAR_BORDER: AdaptiveColor = AdaptiveColor::rgb(0xDEDEE1, 0x24272D);
    pub const SIDEBAR_ACTIVE: AdaptiveColor = AdaptiveColor::rgb(0xFFFFFF, 0x25282E);
    pub const SIDEBAR_HOVER: AdaptiveColor = AdaptiveColor::rgb(0xE3E4E8, 0x1B1E25);

    pub const CARD_BG: AdaptiveColor = AdaptiveColor::rgb(0xFFFFFF, 0x1F2228);
    pub const CARD_SUBTLE: AdaptiveColor = AdaptiveColor::rgb(0xF1F2F5, 0x1A1D23);
    pub const RAISED_BG: AdaptiveColor = AdaptiveColor::rgb(0xF3F4F7, 0x33353B);
    pub const FIELD_BG: AdaptiveColor = AdaptiveColor::rgb(0xFFFFFF, 0x16191F);
    pub const FIELD_BORDER: AdaptiveColor = AdaptiveColor::rgb(0xC1C2C4, 0x393C42);
    pub const THUMB_BG: AdaptiveColor = AdaptiveColor::rgb(0xFFFFFF, 0x3A3E47);
    pub const THUMB_BORDER: AdaptiveColor = AdaptiveColor::rgb(0xE2E4E8, 0x4A4F5A);
    pub const TRACK_BG: AdaptiveColor = AdaptiveColor::rgb(0xECEEF1, 0x252830);
    pub const TOOL_ON_BG: AdaptiveColor = AdaptiveColor::rgb(0xDFE1E6, 0x4B4F57);
    pub const TOOL_ON_BORDER: AdaptiveColor = AdaptiveColor::rgb(0xC3C6CC, 0x5B606A);
    pub const MUTED_BG: AdaptiveColor = AdaptiveColor::rgb(0xEEEFF2, 0x2A2D33);
    pub const POPOVER_BG: AdaptiveColor = AdaptiveColor::rgb(0xF8F8FB, 0x1F2228);
    pub const HOVER_SURFACE: AdaptiveColor = AdaptiveColor::rgb(0xEAECEF, 0x383A40);
    pub const ACTIVE_SURFACE: AdaptiveColor = AdaptiveColor::rgb(0xDFE1E6, 0x4B4F57);
    /// NSH Gallery `hovered()` (`alpha(colors.text, 0.055)`): whisper of foreground ink + matching RGB zero-alpha clear
    /// (avoids `AdaptiveColor::TRANSPARENT` = `transparent_black` dark grey flash during color interpolation!).
    pub const HOVER_WHISPER: AdaptiveColor = AdaptiveColor {
        light: nsh_core::color::rgba(0x1013_190E).to_hsla(),
        dark: nsh_core::color::rgba(0xEEEF_F110).to_hsla(),
    };
    pub const HOVER_CLEAR: AdaptiveColor = AdaptiveColor {
        light: nsh_core::color::rgba(0x1013_1900).to_hsla(),
        dark: nsh_core::color::rgba(0xEEEF_F100).to_hsla(),
    };

    // Hairlines (`line`, `border`, `input`)
    pub const BORDER: AdaptiveColor = AdaptiveColor::rgb(0xE4E4E7, 0x2D3036);
    pub const CONTROL_BORDER: AdaptiveColor = AdaptiveColor::rgb(0xCACBCD, 0x31343A);
    pub const BORDER_STRONG: AdaptiveColor = AdaptiveColor::rgb(0xB8BAC0, 0x454952);

    // Foregrounds (`foreground`, `muted-foreground`, `faint`)
    pub const TEXT_PRIMARY: AdaptiveColor = AdaptiveColor::rgb(0x101319, 0xEEEFF1);
    pub const TEXT_SECONDARY: AdaptiveColor = AdaptiveColor::rgb(0x4E525A, 0xB4B8C0);
    pub const TEXT_MUTED: AdaptiveColor = AdaptiveColor::rgb(0x5F636A, 0x9A9EA5);
    pub const TEXT_FAINT: AdaptiveColor = AdaptiveColor::rgb(0x9A9DA3, 0x6B6F76);

    // NSH Gallery signature Citrus Primary fill (`#b4e04a` / `#c4ec6a`) + dark ink (`#13160c`)
    pub const PRIMARY: AdaptiveColor = AdaptiveColor::rgb(0xB4E04A, 0xC4EC6A);
    pub const PRIMARY_HOVER: AdaptiveColor = AdaptiveColor::rgb(0xA7D53B, 0xD0F280);
    pub const PRIMARY_BORDER: AdaptiveColor = AdaptiveColor::rgb(0x8CBA22, 0x9EC944);
    pub const PRIMARY_FG: AdaptiveColor = AdaptiveColor::rgb(0x13160C, 0x13160C);

    // Brand foreground ink (`brand`: `#4a840a` / `#c8f26d`) & tint (`brand-tint`) for text/icons on cards
    pub const BRAND_INK: AdaptiveColor = AdaptiveColor::rgb(0x4A840A, 0xC8F26D);
    pub const BRAND_SOFT: AdaptiveColor = AdaptiveColor::rgb(0xEAF4D3, 0x252E1D);
    pub const BRAND_BORDER: AdaptiveColor = AdaptiveColor::rgb(0xB5D86E, 0x4D6624);

    // Info / Blue (`info`: `#3d63d1` / `#7ea8ff`)
    pub const ACCENT_BLUE: AdaptiveColor = AdaptiveColor::rgb(0x3D63D1, 0x7EA8FF);
    pub const ACCENT_BLUE_SOFT: AdaptiveColor = AdaptiveColor::rgb(0xECF0FC, 0x1E263B);
    pub const ACCENT_BLUE_BORDER: AdaptiveColor = AdaptiveColor::rgb(0xC3D1F7, 0x354878);

    // Status tones (`up`, `warn`, `destructive`)
    pub const SUCCESS: AdaptiveColor = AdaptiveColor::rgb(0x4F8F1A, 0x9FD94C);
    pub const SUCCESS_SOFT: AdaptiveColor = AdaptiveColor::rgb(0xECF5E4, 0x1F2A1A);
    pub const SUCCESS_BORDER: AdaptiveColor = AdaptiveColor::rgb(0xB7DB98, 0x3F5C27);

    pub const WARNING: AdaptiveColor = AdaptiveColor::rgb(0xB26A00, 0xFFB547);
    pub const WARNING_SOFT: AdaptiveColor = AdaptiveColor::rgb(0xFCF3E3, 0x2E2417);
    pub const WARNING_BORDER: AdaptiveColor = AdaptiveColor::rgb(0xF2D29B, 0x63481F);

    pub const DANGER: AdaptiveColor = AdaptiveColor::rgb(0xD43A4A, 0xFF6170);
    pub const DANGER_SOFT: AdaptiveColor = AdaptiveColor::rgb(0xFCEBEC, 0x2F1B20);
    pub const DANGER_BORDER: AdaptiveColor = AdaptiveColor::rgb(0xF4BFC5, 0x662B34);

    pub const DROP_ZONE_BG: AdaptiveColor = AdaptiveColor::rgb(0xEAF4D3, 0x252E1D);
    pub const DROP_ZONE_BORDER: AdaptiveColor = AdaptiveColor::rgb(0x6FA819, 0xC4EC6A);

    // Scope multi-channel series palette (NSH Gallery citrus/emerald/cobalt/amber/violet/coral)
    pub const SCOPE_LIGHT_PALETTE: [[u8; 3]; 9] = [
        [98, 158, 18],
        [52, 102, 204],
        [186, 110, 12],
        [110, 86, 196],
        [206, 68, 74],
        [24, 138, 134],
        [152, 74, 158],
        [132, 98, 56],
        [58, 62, 70],
    ];

    pub const SCOPE_DARK_PALETTE: [[u8; 3]; 9] = [
        [200, 242, 109],
        [126, 168, 255],
        [255, 181, 71],
        [185, 162, 255],
        [255, 107, 112],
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
}

pub fn dark() -> bool {
    nsh_core::prelude::dark()
}

pub fn toast_kind_icon_and_color(tone: &str) -> (&'static str, pal::AdaptiveColorAlias) {
    match tone {
        "success" => ("circle-check", pal::SUCCESS),
        "danger" | "error" => ("circle-x", pal::DANGER),
        "warning" | "warn" => ("triangle-alert", pal::WARNING),
        "loading" => ("loader-circle", pal::TEXT_MUTED),
        _ => ("info", pal::ACCENT_BLUE),
    }
}

/// NSH Gallery `TabTitle` dual-layer icon tint cross-fade (`look/tabs.tsx` lines 229-236):
/// Smoothly cross-fades `TEXT_MUTED` and `TEXT_PRIMARY` glyphs over 200ms as the tab indicator arrives,
/// avoiding abrupt 0ms SVG `currentColor` re-rasterization snaps!
pub fn animated_tab_icon(
    name: &str,
    size_px: f32,
    selected: impl Fn() -> bool + Clone + 'static,
) -> AnyElement {
    let sel_off = selected.clone();
    let sel_on = selected;
    view()
        .pointer_events(PointerEvents::None)
        .relative()
        .size(px(size_px))
        .flex_shrink_0()
        .child(
            view()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .app_class("transition-opacity duration-200 ease-out")
                .opacity(move || if sel_off() { 0.0_f32 } else { 1.0_f32 })
                .child(icon_svg(name, size_px).text_color(pal::TEXT_MUTED)),
        )
        .child(
            view()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .app_class("transition-opacity duration-200 ease-out")
                .opacity(move || if sel_on() { 1.0_f32 } else { 0.0_f32 })
                .child(icon_svg(name, size_px).text_color(pal::TEXT_PRIMARY)),
        )
        .into_element()
}

pub fn icon_svg(name: &str, size_px: f32) -> Svg {
    let body = match name {
        "circle-check" => {
            r#"<circle cx="12" cy="12" r="9.5"/><path d="m8.5 12.2 2.4 2.4 4.8-5.1"/>"#
        }
        "circle-x" => {
            r#"<circle cx="12" cy="12" r="9.5"/><path d="m14.8 9.2-5.6 5.6M9.2 9.2l5.6 5.6"/>"#
        }
        "triangle-alert" => {
            r#"<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3z"/><path d="M12 9v4M12 17h.01"/>"#
        }
        "info" => r#"<circle cx="12" cy="12" r="9.5"/><path d="M12 16v-4M12 8h.01"/>"#,
        "loader-circle" => r#"<path d="M21 12a9 9 0 1 1-6.219-8.56"/>"#,
        "home" | "overview" => {
            r#"<path d="M3 10.5 12 3l9 7.5V20a1 1 0 0 1-1 1h-5.5v-6h-5v6H4a1 1 0 0 1-1-1z"/>"#
        }
        "folder" => {
            r#"<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>"#
        }
        "cpu" | "board" => {
            r#"<rect x="6" y="6" width="12" height="12" rx="2"/><path d="M9 9h6v6H9zM9 2v4M15 2v4M9 18v4M15 18v4M2 9h4M2 15h4M18 9h4M18 15h4"/>"#
        }
        "actuator" | "gear" | "motor" => {
            r#"<path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"/><circle cx="12" cy="12" r="3"/>"#
        }
        "zap" | "algo-current" => r#"<path d="M13 2 4 14h7l-1 8 9-12h-7z"/>"#,
        "power-off" | "power" => {
            r#"<path d="M12 2v10"/><path d="M18.4 6.6a9 9 0 1 1-12.77.04"/>"#
        }
        "gauge" | "status" => {
            r#"<path d="m12 14 4-4"/><path d="M3.34 19a10 10 0 1 1 17.32 0"/>"#
        }
        "wave" | "algo-modulation" => {
            r#"<path d="M2 12c2.5-6 5-6 7.5 0s5 6 7.5 0 3.5-4 5-2"/>"#
        }
        "eye" | "algo-observer" => {
            r#"<path d="M2 12s3.5-6 10-6 10 6 10 6-3.5 6-10 6-10-6-10-6z"/><circle cx="12" cy="12" r="2.8"/>"#
        }
        "filter" | "algo-filter" => r#"<path d="M3 5h18l-7 8v5l-4 2v-7z"/>"#,
        "refresh" | "algo-compensator" | "rotate-ccw" => {
            r#"<path d="M20 11a8 8 0 0 0-14.5-4.5M4 4v4h4M4 13a8 8 0 0 0 14.5 4.5M20 20v-4h-4"/>"#
        }
        "clock" | "app-scheduler" => {
            r#"<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3.5 2"/>"#
        }
        "diagram" | "app-state" | "topology" | "control_chain" => {
            r#"<rect x="3" y="4" width="6" height="5" rx="1"/><rect x="15" y="4" width="6" height="5" rx="1"/><rect x="9" y="15" width="6" height="5" rx="1"/><path d="M9 6.5h6M12 9v6"/>"#
        }
        "sliders" | "app-control" | "control" | "settings" | "configure" => {
            r#"<path d="M4 21v-7M4 10V3M12 21v-9M12 8V3M20 21v-5M20 12V3M2 14h4M10 8h4M18 16h4"/>"#
        }
        "monitor" | "operate" => {
            r#"<rect x="2" y="3" width="20" height="14" rx="2"/><path d="M8 21h8M12 17v4"/>"#
        }
        "link" | "app-communication" | "connection" => {
            r#"<path d="M10 13a5 5 0 0 0 7.07 0l2.83-2.83a5 5 0 0 0-7.07-7.07L11 4.93"/><path d="M14 11a5 5 0 0 0-7.07 0L4.1 13.83a5 5 0 0 0 7.07 7.07L13 19.07"/>"#
        }
        "unlink" | "disconnect" => {
            r#"<path d="m18.84 12.25 1.72-1.71h-.02a5.004 5.004 0 0 0-.12-7.07 5.006 5.006 0 0 0-6.95 0l-1.72 1.71"/><path d="m5.17 11.75-1.71 1.71a5.004 5.004 0 0 0 .12 7.07 5.006 5.006 0 0 0 6.95 0l1.71-1.71"/><path d="M8 2v3M2 8h3M16 19v3M19 16h3"/>"#
        }
        "target" | "app-calibration" => {
            r#"<circle cx="12" cy="12" r="8"/><circle cx="12" cy="12" r="3"/><path d="M12 2v2M12 20v2M2 12h2M20 12h2"/>"#
        }
        "shield" | "app-fault" | "inspector" => {
            r#"<path d="M12 3 4 6.5V12c0 5 3.5 8.2 8 9.5 4.5-1.3 8-4.5 8-9.5V6.5z"/>"#
        }
        "hammer" | "build" | "wrench" => {
            r#"<path d="m14.5 5.5 4 4M3 21l8.5-8.5M12 6l6 6 3-3-6-6z"/>"#
        }
        "download" | "flash" => {
            r#"<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><path d="m7 10 5 5 5-5"/><path d="M12 15V3"/>"#
        }
        "upload" => {
            r#"<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><path d="m17 8-5-5-5 5"/><path d="M12 3v12"/>"#
        }
        "activity" | "scope" => r#"<path d="M22 12h-4l-3 8-6-16-3 8H2"/>"#,
        "database" | "sdo" => {
            r#"<ellipse cx="12" cy="5" rx="8" ry="3"/><path d="M4 5v14c0 1.66 3.58 3 8 3s8-1.34 8-3V5"/><path d="M4 12c0 1.66 3.58 3 8 3s8-1.34 8-3"/>"#
        }
        "pdo" | "arrows" => r#"<path d="M7 7h13l-3-3M20 7l-3 3M17 17H4l3-3M4 17l3 3"/>"#,
        "code" | "variables" => r#"<path d="m8 8-4 4 4 4M16 8l4 4-4 4M14 4l-4 16"/>"#,
        "table" | "stats" => {
            r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 10h18M9 10v10M15 10v10"/>"#
        }
        "terminal" | "logs" => {
            r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="m7 9 3 3-3 3M13 15h4"/>"#
        }
        "layout" | "dock" => {
            r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M9 4v16M9 14h12"/>"#
        }
        "window-panels" => {
            r#"<rect x="3" y="4" width="7" height="16" rx="1.8"/><rect x="13.5" y="4" width="7.5" height="6.5" rx="1.8"/><rect x="13.5" y="13.5" width="7.5" height="6.5" rx="1.8"/>"#
        }
        "split" => {
            r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M12 4v16M15 12h3M16.5 10.5v3"/>"#
        }
        "play" => r#"<polygon points="6 4 20 12 6 20 6 4"/>"#,
        "pause" => r#"<rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/>"#,
        "stop" | "square" => r#"<rect x="6" y="6" width="12" height="12" rx="1.8"/>"#,
        "music" | "midi" => {
            r#"<path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/>"#
        }
        "scale" | "gravity" => {
            r#"<path d="M12 3v18"/><path d="m19 8 3 8a5 5 0 0 1-6 0zM2 16l3-8 3 8a5 5 0 0 1-6 0z"/><path d="M7 21h10"/><path d="M5 8h14"/>"#
        }
        "plus" => r#"<path d="M12 5v14M5 12h14"/>"#,
        "minus" => r#"<path d="M5 12h14"/>"#,
        "maximize" => r#"<path d="M15 3h6v6M9 21H3v-6M21 3l-7 7M3 21l7-7"/>"#,
        "minimize" => r#"<path d="M4 14h6v6M20 10h-6V4M14 10l7-7M3 21l7-7"/>"#,
        "close" | "x" => r#"<path d="M6 6l12 12M18 6 6 18"/>"#,
        "check" => r#"<path d="m5 12.5 4.5 4.5L19 7.5"/>"#,
        "chevron-down" => r#"<path d="m6 9 6 6 6-6"/>"#,
        "chevron-right" => r#"<path d="m9 6 6 6-6 6"/>"#,
        "bell" => {
            r#"<path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9"/><path d="M10.3 21a1.94 1.94 0 0 0 3.4 0"/>"#
        }
        "sun" => {
            r#"<circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41"/>"#
        }
        "search" => r#"<circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/>"#,
        "save" => {
            r#"<path d="M19 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11l5 5v11a2 2 0 0 1-2 2z"/><path d="M17 21v-8H7v8"/><path d="M7 3v5h8"/>"#
        }
        "trash" | "clear" => {
            r#"<path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/>"#
        }
        _ => r#"<circle cx="12" cy="12" r="8"/>"#,
    };
    let markup = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"#
    );
    svg(move || ImageSrc::svg_markup(&markup)).size(px(size_px))
}
