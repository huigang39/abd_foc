mod icons;
pub mod live;
pub mod pal;
pub use icons::{animated_tab_icon, icon_svg, tab_icon, toast_kind_icon_and_color};

pub const GALLERY_THEME_JSON: &str = include_str!("gallery.json");

pub fn dark() -> bool {
    nsh_core::prelude::dark()
}
