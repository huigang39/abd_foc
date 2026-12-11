use crate::toolkit::{Color, IconName};
use gpui::{AssetSource, SharedString, prelude::*, px, svg};
use std::borrow::Cow;
pub(crate) struct Assets;
impl AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        Ok(match path {
            "icons/panel_left.svg" => Some(Cow::Borrowed(include_bytes!(
                "../../../assets/icons/panel_left.svg"
            ))),
            "icons/chevron_down.svg" => Some(Cow::Borrowed(include_bytes!(
                "../../../assets/icons/chevron_down.svg"
            ))),
            "icons/code.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/code.svg"))),
            "icons/copy.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/copy.svg"))),
            "icons/cpu.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/cpu.svg"))),
            "icons/workflow.svg" => Some(Cow::Borrowed(include_bytes!(
                "../../../assets/icons/workflow.svg"
            ))),
            "icons/download.svg" => Some(Cow::Borrowed(include_bytes!(
                "../../../assets/icons/download.svg"
            ))),
            "icons/maximize.svg" => Some(Cow::Borrowed(include_bytes!(
                "../../../assets/icons/maximize.svg"
            ))),
            "icons/eye.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/eye.svg"))),
            "icons/file_plus.svg" => Some(Cow::Borrowed(include_bytes!(
                "../../../assets/icons/file_plus.svg"
            ))),
            "icons/folder_open.svg" => Some(Cow::Borrowed(include_bytes!(
                "../../../assets/icons/folder_open.svg"
            ))),
            "icons/info.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/info.svg"))),
            "icons/link.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/link.svg"))),
            "icons/list.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/list.svg"))),
            "icons/monitor.svg" => {
                Some(Cow::Borrowed(include_bytes!("../../../assets/icons/monitor.svg")))
            }
            "icons/pause.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/pause.svg"))),
            "icons/play.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/play.svg"))),
            "icons/music.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/music.svg"))),
            "icons/plus.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/plus.svg"))),
            "icons/refresh_cw.svg" => Some(Cow::Borrowed(include_bytes!(
                "../../../assets/icons/refresh_cw.svg"
            ))),
            "icons/rotate_ccw.svg" => Some(Cow::Borrowed(include_bytes!(
                "../../../assets/icons/rotate_ccw.svg"
            ))),
            "icons/save.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/save.svg"))),
            "icons/search.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/search.svg"))),
            "icons/settings_2.svg" => Some(Cow::Borrowed(include_bytes!(
                "../../../assets/icons/settings_2.svg"
            ))),
            "icons/minimize.svg" => Some(Cow::Borrowed(include_bytes!(
                "../../../assets/icons/minimize.svg"
            ))),
            "icons/skip_forward.svg" => Some(Cow::Borrowed(include_bytes!(
                "../../../assets/icons/skip_forward.svg"
            ))),
            "icons/list_tree.svg" => Some(Cow::Borrowed(include_bytes!(
                "../../../assets/icons/list_tree.svg"
            ))),
            "icons/trash.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/trash.svg"))),
            "icons/unlink.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/unlink.svg"))),
            "icons/wrench.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/wrench.svg"))),
            "icons/usb.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/usb.svg"))),
            "icons/file_text.svg" => Some(Cow::Borrowed(include_bytes!(
                "../../../assets/icons/file_text.svg"
            ))),
            "icons/house.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/house.svg"))),
            "icons/settings.svg" => Some(Cow::Borrowed(include_bytes!(
                "../../../assets/icons/settings.svg"
            ))),
            "icons/zap.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/zap.svg"))),
            "icons/sigma.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/sigma.svg"))),
            "icons/spectrum.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/spectrum.svg"))),
            "icons/table.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/table.svg"))),
            "icons/filter.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/filter.svg"))),
            "icons/clock.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/clock.svg"))),
            "icons/arrow_left_right.svg" => Some(Cow::Borrowed(include_bytes!(
                "../../../assets/icons/arrow_left_right.svg"
            ))),
            "icons/locate.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/locate.svg"))),
            "icons/shield.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/shield.svg"))),
            "icons/grid_2x2.svg" => Some(Cow::Borrowed(include_bytes!(
                "../../../assets/icons/grid_2x2.svg"
            ))),
            "icons/mouse_pointer_2.svg" => Some(Cow::Borrowed(include_bytes!(
                "../../../assets/icons/mouse_pointer_2.svg"
            ))),
            "icons/move.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/move.svg"))),
            "icons/zoom_in.svg" => {
                Some(Cow::Borrowed(include_bytes!("../../../assets/icons/zoom_in.svg")))
            }
            "icons/arrow_up_down.svg" => Some(Cow::Borrowed(include_bytes!(
                "../../../assets/icons/arrow_up_down.svg"
            ))),
            "icons/chart_no_axes_combined.svg" => Some(Cow::Borrowed(include_bytes!(
                "../../../assets/icons/chart_no_axes_combined.svg"
            ))),
            "icons/bell.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/bell.svg"))),
            "icons/check_check.svg" => Some(Cow::Borrowed(include_bytes!(
                "../../../assets/icons/check_check.svg"
            ))),
            "icons/x.svg" => Some(Cow::Borrowed(include_bytes!("../../../assets/icons/x.svg"))),
            "icons/palette.svg" => {
                Some(Cow::Borrowed(include_bytes!("../../../assets/icons/palette.svg")))
            }
            "icons/database.svg" => {
                Some(Cow::Borrowed(include_bytes!("../../../assets/icons/database.svg")))
            }
            _ => None,
        })
    }
    fn list(&self, _path: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}
pub(crate) fn icon(name: IconName, size: f32, color: Color) -> gpui::Svg {
    let path = match name {
        IconName::Bell => "icons/bell.svg",
        IconName::CheckCheck => "icons/check_check.svg",
        IconName::Close => "icons/x.svg",
        IconName::Palette => "icons/palette.svg",

        IconName::Grid => "icons/grid_2x2.svg",
        IconName::Pointer => "icons/mouse_pointer_2.svg",
        IconName::Move => "icons/move.svg",
        IconName::ZoomIn => "icons/zoom_in.svg",
        IconName::ArrowUpDown => "icons/arrow_up_down.svg",
        IconName::Chart => "icons/chart_no_axes_combined.svg",
        IconName::Spectrum => "icons/spectrum.svg",
        IconName::Table => "icons/table.svg",

        IconName::ChevronDown => "icons/chevron_down.svg",
        IconName::Code => "icons/code.svg",
        IconName::Copy => "icons/copy.svg",
        IconName::Cpu => "icons/cpu.svg",
        IconName::Diagram => "icons/workflow.svg",
        IconName::Download => "icons/download.svg",
        IconName::Expand => "icons/maximize.svg",
        IconName::Eye => "icons/eye.svg",
        IconName::FilePlus => "icons/file_plus.svg",
        IconName::FolderOpen => "icons/folder_open.svg",
        IconName::Info => "icons/info.svg",
        IconName::Link => "icons/link.svg",
        IconName::List => "icons/list.svg",
        IconName::Monitor => "icons/monitor.svg",
        IconName::Music => "icons/music.svg",
        IconName::Pause => "icons/pause.svg",
        IconName::Play => "icons/play.svg",
        IconName::Plus => "icons/plus.svg",
        IconName::Refresh => "icons/refresh_cw.svg",
        IconName::RotateCcw => "icons/rotate_ccw.svg",
        IconName::Save => "icons/save.svg",
        IconName::Search => "icons/search.svg",
        IconName::Settings => "icons/settings_2.svg",
        IconName::Shrink => "icons/minimize.svg",
        IconName::SkipForward => "icons/skip_forward.svg",
        IconName::TableOfContents => "icons/list_tree.svg",
        IconName::Trash => "icons/trash.svg",
        IconName::Unlink => "icons/unlink.svg",
        IconName::Wrench => "icons/wrench.svg",
        IconName::Usb => "icons/usb.svg",
        IconName::FileText => "icons/file_text.svg",
        IconName::Home => "icons/house.svg",
        IconName::Gear => "icons/settings.svg",
        IconName::Zap => "icons/zap.svg",
        IconName::Sigma => "icons/sigma.svg",
        IconName::Filter => "icons/filter.svg",
        IconName::Clock => "icons/clock.svg",
        IconName::ArrowLeftRight => "icons/arrow_left_right.svg",
        IconName::Locate => "icons/locate.svg",
        IconName::Shield => "icons/shield.svg",
        IconName::PanelLeft => "icons/panel_left.svg",
        IconName::Database => "icons/database.svg",
    };
    svg()
        .path(path)
        .size(px(size))
        .flex_shrink_0()
        .text_color(gpui::Hsla::from(color))
}
