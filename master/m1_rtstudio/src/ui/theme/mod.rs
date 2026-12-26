mod icons;
pub mod live;
pub mod pal;
pub use icons::{animated_tab_icon, icon_svg, tab_icon, toast_kind_icon_and_color};

pub const GALLERY_THEME_JSON: &str = include_str!("gallery.json");

pub const POPOVER_CLASS: &str =
    "shadow-xl transition duration-150 ease-out starting:opacity-0 starting:scale-95";
pub const TOOLTIP_CLASS: &str =
    "shadow-md transition duration-100 ease-out starting:opacity-0 starting:scale-95";
pub const MODAL_BACKDROP_CLASS: &str =
    "transition-opacity duration-150 ease-out starting:opacity-0";
pub const MODAL_CARD_CLASS: &str = "shadow-2xl transition-all ease-spring-[520,36] starting:opacity-0 starting:scale-95 starting:translate-y-2";
pub const PAGE_ENTER_CLASS: &str = "transition-opacity duration-150 ease-out starting:opacity-0";

pub fn dark() -> bool {
    nsh_core::prelude::dark()
}
