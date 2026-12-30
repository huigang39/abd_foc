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
pub const TAB_ITEM_CLASS: &str = "transition duration-150 ease-out active:scale-[0.97]";
pub const TAB_LABEL_CLASS: &str = "transition-colors duration-150 ease-out";
pub const TAB_PILL_INDICATOR_CLASS: &str =
    "inset-y-[3px] shadow-2xs transition-all ease-spring-[540,38]";
pub const TAB_CHOICE_INDICATOR_CLASS: &str =
    "inset-y-[2px] shadow-2xs transition-all ease-spring-[540,38]";
pub const TAB_UNDERLINE_INDICATOR_CLASS: &str =
    "bottom-0 h-[2px] rounded-[1px] transition-all ease-spring-[540,38]";
pub const RAIL_INDICATOR_CLASS: &str =
    "inset-x-0 rounded-[8px] shadow-xs transition-all ease-spring-[540,38]";
pub const SIDEBAR_RAIL_INDICATOR_CLASS: &str =
    "inset-x-[6px] rounded-[8px] shadow-xs transition-all ease-spring-[540,38]";
pub const SIDEBAR_NAV_INDICATOR_CLASS: &str =
    "inset-x-[10px] rounded-[7px] shadow-xs transition-all ease-spring-[540,38]";
pub const TOC_INDICATOR_CLASS: &str =
    "inset-x-0 rounded-r-[7px] transition-all ease-spring-[540,38]";
pub const CARD_HOVER_CLASS: &str = "group shadow-2xs transition-colors duration-120 ease-out";
pub const SUBCARD_HOVER_CLASS: &str = "group shadow-2xs transition-colors duration-120 ease-out";
pub const NAV_RAIL_ITEM_HOVER_CLASS: &str =
    "group transition-colors duration-120 ease-out active:scale-[0.95]";
pub const TOC_ITEM_HOVER_CLASS: &str =
    "group transition-colors duration-120 ease-out active:scale-[0.985]";
pub const BTN_HOVER_CLASS: &str = "group shadow-2xs hover:ring-2 hover:ring-[#00B424]/16 dark:hover:ring-[#00DC30]/22 active:scale-[0.98] transition-colors duration-100 ease-out";
pub const BTN_PRIMARY_HOVER_CLASS: &str = "group shadow-2xs hover:ring-2 hover:ring-[#00B424]/28 dark:hover:ring-[#00DC30]/34 active:scale-[0.98] transition-colors duration-100 ease-out";
pub const BTN_DANGER_HOVER_CLASS: &str = "group shadow-2xs hover:ring-2 hover:ring-[#E61010]/22 dark:hover:ring-[#FF2424]/30 active:scale-[0.98] transition-colors duration-100 ease-out";
pub const BTN_GHOST_HOVER_CLASS: &str =
    "group active:scale-[0.97] transition-colors duration-100 ease-out";
pub const ICON_BTN_HOVER_CLASS: &str = "group shadow-2xs hover:ring-2 hover:ring-[#00B424]/16 dark:hover:ring-[#00DC30]/24 active:scale-[0.95] transition-colors duration-100 ease-out";
pub const ICON_BTN_DANGER_HOVER_CLASS: &str = "group shadow-2xs hover:ring-2 hover:ring-[#E61010]/24 dark:hover:ring-[#FF2424]/32 active:scale-[0.95] transition-colors duration-100 ease-out";

pub fn dark() -> bool {
    nsh_core::prelude::dark()
}
