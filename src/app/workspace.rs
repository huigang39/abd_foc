use super::Workbench;
use crate::{navigation::Mode, theme::*, widgets as w};
use eframe::egui::{self, Color32, Id, Margin, Stroke};
use egui_dock::{DockArea, DockState, Node, NodeIndex, Style, TabViewer};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

mod persistence;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
enum Pane {
    Navigation,
    Configuration,
    Outline,
    Control,
    Scope,
    Ethercat,
    Jlink,
    CanFd,
    Logs,
    SimulationControl,
    SimulationScene,
    SimulationScope,
}
impl Pane {
    fn title(self) -> &'static str {
        match self {
            Self::Navigation => "工程",
            Self::Configuration => "配置",
            Self::Outline => "目录",
            Self::Control => "控制",
            Self::Scope => "示波器",
            Self::Ethercat | Self::Jlink => "连接设置",
            Self::CanFd => "CAN FD",
            Self::Logs => "日志",
            Self::SimulationControl => "试验设置",
            Self::SimulationScene => "机电模型",
            Self::SimulationScope => "示波器",
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Layouts {
    #[serde(default = "simulation_layout", with = "persistence")]
    simulation: DockState<Pane>,
    #[serde(default)]
    appearance_version: u32,
    #[serde(with = "persistence")]
    configuration: DockState<Pane>,
    #[serde(with = "persistence")]
    jlink: DockState<Pane>,
    #[serde(with = "persistence")]
    ethercat: DockState<Pane>,
    #[serde(with = "persistence")]
    canfd: DockState<Pane>,
}
impl Default for Layouts {
    fn default() -> Self {
        let mut configuration = DockState::new(vec![Pane::Configuration]);
        configuration.main_surface_mut().split_left(
            NodeIndex::root(),
            0.20,
            vec![Pane::Navigation],
        );
        place_outline_right(&mut configuration);
        let mut jlink = DockState::new(vec![Pane::Scope]);
        jlink
            .main_surface_mut()
            .split_left(NodeIndex::root(), 0.22, vec![Pane::Control]);
        let ethercat = jlink.clone();
        Self {
            simulation: simulation_layout(),
            appearance_version: 4,
            configuration,
            jlink,
            ethercat,
            canfd: DockState::new(vec![Pane::CanFd]),
        }
    }
}
fn simulation_layout() -> DockState<Pane> {
    let mut dock = DockState::new(vec![Pane::SimulationScene]);
    dock.main_surface_mut()
        .split_below(NodeIndex::root(), 0.34, vec![Pane::SimulationScope]);
    dock.main_surface_mut()
        .split_left(NodeIndex::root(), 0.28, vec![Pane::SimulationControl]);
    dock
}
pub(super) struct Workspace {
    layouts: Layouts,
    saved: serde_json::Value,
    last_save: Instant,
}
impl Layouts {
    fn upgrade_appearance(&mut self) {
        if self.appearance_version >= 4 {
            return;
        }
        if self.appearance_version < 2 {
            let defaults = Self::default();
            // Only upgrade the old two-pane defaults. User splits, tabs, floating
            // windows, resized panels and collapsed panels keep their saved layout.
            if legacy_pair(
                &self.configuration,
                Pane::Navigation,
                Pane::Configuration,
                0.23,
            ) {
                self.configuration = defaults.configuration;
            }
            if legacy_pair(&self.jlink, Pane::Control, Pane::Scope, 0.27) {
                self.jlink = defaults.jlink;
            }
            if legacy_pair(&self.ethercat, Pane::Control, Pane::Scope, 0.27) {
                self.ethercat = defaults.ethercat;
            }
            if self.appearance_version == 1 {
                for dock in [&mut self.jlink, &mut self.ethercat] {
                    if initial_log_layout(dock) {
                        let location = dock.find_tab(&Pane::Logs).unwrap();
                        dock.remove_tab(location);
                    }
                }
            }
        }
        if self.appearance_version < 3 {
            place_outline_right(&mut self.configuration);
        }
        for dock in [&mut self.jlink, &mut self.ethercat] {
            if legacy_pair(dock, Pane::Control, Pane::Scope, 0.26)
                && let Some(Node::Horizontal(split)) = dock.main_surface_mut().root_node_mut()
            {
                split.fraction = 0.22;
            }
        }
        self.appearance_version = 4;
    }

    fn upgrade_ethercat(&mut self) {
        if self.ethercat.find_tab(&Pane::Scope).is_none()
            && self.ethercat.find_tab(&Pane::Control).is_none()
        {
            self.ethercat = Self::default().ethercat;
        }
    }
}

fn place_outline_right(dock: &mut DockState<Pane>) {
    // Move an existing outline tab instead of creating a duplicate or resetting
    // the other panels the user has resized or arranged.
    while let Some(location) = dock.find_tab(&Pane::Outline) {
        dock.remove_tab(location);
    }
    if let Some((surface, node, _)) = dock.find_tab(&Pane::Configuration) {
        dock[surface].split_right(node, 0.79, vec![Pane::Outline]);
    } else {
        dock.main_surface_mut()
            .split_right(NodeIndex::root(), 0.82, vec![Pane::Outline]);
    }
}

fn legacy_pair(dock: &DockState<Pane>, left: Pane, right: Pane, fraction: f32) -> bool {
    if dock.surfaces_count() != 1 {
        return false;
    }
    let nodes: Vec<_> = dock.main_surface().iter().collect();
    matches!(nodes.as_slice(), [Node::Horizontal(split), Node::Leaf(a), Node::Leaf(b)]
        if (split.fraction - fraction).abs() < 0.0001
            && !split.fully_collapsed && !a.collapsed && !b.collapsed
            && a.tabs == [left] && b.tabs == [right])
}

fn initial_log_layout(dock: &DockState<Pane>) -> bool {
    if dock.surfaces_count() != 1 {
        return false;
    }
    let nodes: Vec<_> = dock.main_surface().iter().collect();
    matches!(nodes.as_slice(), [Node::Horizontal(h), Node::Leaf(c), Node::Vertical(v), Node::Empty, Node::Empty, Node::Leaf(s), Node::Leaf(l)]
        if (h.fraction - 0.26).abs() < 0.0001 && (v.fraction - 0.78).abs() < 0.0001
            && !h.fully_collapsed && !v.fully_collapsed && !c.collapsed && !s.collapsed && !l.collapsed
            && c.tabs == [Pane::Control] && s.tabs == [Pane::Scope] && l.tabs == [Pane::Logs])
}
impl Workspace {
    pub fn load() -> Self {
        let mut layouts: Layouts = rtstore::load_workspace_layout()
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        let saved = serde_json::to_value(&layouts).unwrap_or_default();
        layouts.upgrade_ethercat();
        layouts.upgrade_appearance();
        Self {
            layouts,
            saved,
            last_save: Instant::now(),
        }
    }
    fn current(&mut self, mode: Mode, transport: rtlink::TransportKind) -> &mut DockState<Pane> {
        if mode == Mode::Simulate {
            return &mut self.layouts.simulation;
        }
        if mode == Mode::Configure {
            return &mut self.layouts.configuration;
        }
        match transport {
            rtlink::TransportKind::Jlink => &mut self.layouts.jlink,
            rtlink::TransportKind::Ethercat => &mut self.layouts.ethercat,
            rtlink::TransportKind::CanFd => &mut self.layouts.canfd,
        }
    }
    fn save(&mut self) -> Result<(), String> {
        self.last_save = Instant::now();
        let value = serde_json::to_value(&self.layouts).map_err(|e| e.to_string())?;
        if value != self.saved {
            rtstore::save_workspace_layout(&value)?;
            self.saved = value;
        }
        Ok(())
    }
}

fn open(dock: &mut DockState<Pane>, pane: Pane) {
    if let Some(location) = dock.find_tab(&pane) {
        dock.set_active_tab(location);
        dock.set_focused_node_and_surface((location.0, location.1));
    } else if pane == Pane::Outline {
        place_outline_right(dock);
    } else {
        dock.push_to_first_leaf(pane);
    }
}

struct Viewer<'a>(&'a mut Workbench);
impl TabViewer for Viewer<'_> {
    type Tab = Pane;
    fn title(&mut self, tab: &mut Pane) -> egui::WidgetText {
        egui::RichText::new(tab.title())
            .size(BODY_SIZE)
            .strong()
            .into()
    }
    fn id(&mut self, tab: &mut Pane) -> Id {
        Id::new(("workbench-pane", *tab))
    }
    fn tab_style_override(
        &self,
        tab: &Pane,
        global: &egui_dock::TabStyle,
    ) -> Option<egui_dock::TabStyle> {
        if !matches!(tab, Pane::Scope | Pane::SimulationScope) {
            return None;
        }
        let mut style = global.clone();
        style.tab_body.inner_margin = Margin::same(4);
        Some(style)
    }
    fn scroll_bars(&self, _: &Pane) -> [bool; 2] {
        [false, false]
    }
    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Pane) {
        if *tab == Pane::SimulationScope {
            self.0.simulation_scope(ui);
            return;
        }
        if *tab == Pane::SimulationScene {
            self.0.simulation_scene(ui);
            return;
        }
        if *tab == Pane::Scope {
            self.0.runtime_scope_content(ui);
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt(*tab)
            .auto_shrink([false, false])
            .show(ui, |ui| match tab {
                Pane::Navigation => self.0.config_nav(ui),
                Pane::Configuration => self.0.configuration_content(ui),
                Pane::Outline => w::outline(ui),
                Pane::Control => self.0.runtime_control_content(ui),
                Pane::Ethercat => self.0.runtime_ethercat_content(ui),
                Pane::Jlink => self.0.runtime_jlink_content(ui),
                Pane::CanFd => {
                    ui.label(rtlink::canfd::capability().reason);
                }
                Pane::Logs => self.0.runtime_log_content(ui),
                Pane::SimulationControl => self.0.simulation_control(ui),
                Pane::SimulationScene | Pane::SimulationScope => {}
                Pane::Scope => {}
            });
    }
}

fn dock_style(ui: &egui::Ui) -> Style {
    let mut style = Style::from_egui(ui.style());
    let panel = surface(ui.ctx());
    style.main_surface_border_stroke = Stroke::NONE;
    style.dock_area_padding = Some(Margin::same(SPACE_MD as i8));
    style.separator.width = SPACE_MD;
    style.separator.grip_only = true;
    style.separator.extra_interact_width = 2.0;
    style.separator.color_idle = tint(muted(ui.ctx()), 160);
    style.separator.color_hovered = accent(ui.ctx());
    style.separator.color_dragged = accent(ui.ctx());
    style.tab_bar.bg_fill = panel;
    style.tab_bar.height = 40.0;
    style.tab_bar.inner_margin = Margin::symmetric(8, 6);
    style.tab_bar.corner_radius = egui::CornerRadius {
        nw: 10,
        ne: 10,
        sw: 0,
        se: 0,
    };
    style.tab_bar.hline_color = border(ui.ctx());
    style.tab.tab_body.bg_fill = panel;
    style.tab.tab_body.stroke = Stroke::NONE;
    style.tab.tab_body.corner_radius = egui::CornerRadius {
        nw: 0,
        ne: 0,
        sw: 10,
        se: 10,
    };
    style.tab.tab_body.inner_margin = Margin::same(SPACE_LG as i8);
    for state in [
        &mut style.tab.active,
        &mut style.tab.inactive,
        &mut style.tab.focused,
        &mut style.tab.hovered,
        &mut style.tab.inactive_with_kb_focus,
        &mut style.tab.active_with_kb_focus,
        &mut style.tab.focused_with_kb_focus,
    ] {
        state.outline_color = Color32::TRANSPARENT;
        state.corner_radius = RADIUS.into();
        state.bg_fill = panel;
        state.text_color = ink(ui.ctx());
    }
    style.tab.inactive.text_color = muted(ui.ctx());
    style.tab.inactive_with_kb_focus.text_color = muted(ui.ctx());
    style.tab.hovered.bg_fill = inset(ui.ctx());
    style.buttons.close_tab_color = muted(ui.ctx()).gamma_multiply(0.65);
    style.buttons.close_tab_active_color = ink(ui.ctx());
    style.buttons.close_tab_bg_fill = bg(ui.ctx());
    style
}

fn dock_area<'a>(dock: &'a mut DockState<Pane>, ui: &egui::Ui) -> DockArea<'a, Pane> {
    DockArea::new(dock)
        .show_close_buttons(false)
        .show_leaf_collapse_buttons(false)
        .show_leaf_close_all_buttons(false)
        .show_secondary_button_hint(false)
        .style(dock_style(ui))
}

impl Workbench {
    pub(crate) fn workspace_view(&mut self, ctx: &egui::Context) {
        if self.mode == Mode::Simulate && self.simulation.view.fullscreen {
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(surface(ctx)).inner_margin(4))
                .show(ctx, |ui| self.simulation_scope(ui));
            return;
        }
        if self.mode == Mode::Operate
            && self.transport != rtlink::TransportKind::CanFd
            && self.scope_view.fullscreen
        {
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(surface(ctx)).inner_margin(4))
                .show(ctx, |ui| self.runtime_scope_content(ui));
            return;
        }
        let Some(mut workspace) = self.workspace.take() else {
            return;
        };
        let mode = self.mode;
        let transport = self.transport;
        w::begin_outline(ctx, (mode, self.page));
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(bg(ctx)))
            .show(ctx, |ui| {
                let dock = workspace.current(mode, transport);
                dock.translations.tab_context_menu.close_button = "关闭".into();
                dock.translations.tab_context_menu.eject_button = "浮动窗口".into();
                dock.translations.leaf.close_all_button = "关闭窗口".into();
                dock.translations.leaf.minimize_button = "最小化".into();
                dock.translations.leaf.close_all_button_menu_hint = "右键管理窗口".into();
                dock.translations.leaf.minimize_button_menu_hint = "右键管理窗口".into();
                dock_area(dock, ui)
                    .id(Id::new(("workspace", mode, transport)))
                    .show_inside(ui, &mut Viewer(self));
            });
        if workspace.last_save.elapsed() > Duration::from_secs(3)
            && !ctx.input(|i| i.pointer.any_down())
            && let Err(error) = workspace.save()
        {
            self.message_in(
                self.mode,
                format!("布局未保存。\n\n技术详情：\n{error}"),
                true,
            );
        }
        self.workspace = Some(workspace);
    }
    pub(super) fn window_menu(&mut self, ui: &mut egui::Ui) {
        let Some(workspace) = self.workspace.as_mut() else {
            return;
        };
        let panes: &[Pane] = if self.mode == Mode::Configure {
            &[Pane::Navigation, Pane::Configuration, Pane::Outline]
        } else if self.mode == Mode::Simulate {
            &[
                Pane::SimulationControl,
                Pane::SimulationScene,
                Pane::SimulationScope,
            ]
        } else {
            match self.transport {
                rtlink::TransportKind::Jlink => {
                    &[Pane::Control, Pane::Scope, Pane::Jlink, Pane::Logs]
                }
                rtlink::TransportKind::Ethercat => {
                    &[Pane::Control, Pane::Scope, Pane::Ethercat, Pane::Logs]
                }
                rtlink::TransportKind::CanFd => &[Pane::CanFd, Pane::Logs],
            }
        };
        let dock = workspace.current(self.mode, self.transport);
        for &pane in panes {
            if w::menu_item(ui, pane.title(), true) {
                open(dock, pane);
            }
        }
        ui.separator();
        if w::menu_item(ui, "恢复默认布局", true) {
            let mut defaults = Workspace {
                layouts: Layouts::default(),
                saved: serde_json::Value::Null,
                last_save: Instant::now(),
            };
            std::mem::swap(dock, defaults.current(self.mode, self.transport));
        }
    }
    pub(crate) fn open_jlink_settings(&mut self) {
        if let Some(workspace) = &mut self.workspace {
            let dock = &mut workspace.layouts.jlink;
            if dock.find_tab(&Pane::Jlink).is_none() {
                if let Some((surface, node, _)) = dock.find_tab(&Pane::Control) {
                    dock[surface][node].append_tab(Pane::Jlink);
                } else if let Some((surface, node, _)) = dock.find_tab(&Pane::Scope) {
                    dock[surface].split_left(node, 0.30, vec![Pane::Jlink]);
                } else {
                    dock.push_to_first_leaf(Pane::Jlink);
                }
            }
            open(dock, Pane::Jlink);
        }
    }
    pub(crate) fn open_ethercat_settings(&mut self) {
        if let Some(workspace) = &mut self.workspace {
            let dock = &mut workspace.layouts.ethercat;
            if dock.find_tab(&Pane::Ethercat).is_none() {
                open(dock, Pane::Scope);
                dock.push_to_focused_leaf(Pane::Ethercat);
            }
            open(dock, Pane::Ethercat);
        }
    }
    pub(crate) fn show_ethercat_scope(&mut self) {
        if let Some(workspace) = &mut self.workspace {
            open(&mut workspace.layouts.ethercat, Pane::Control);
            open(&mut workspace.layouts.ethercat, Pane::Scope);
        }
    }
    pub(super) fn save_workspace(&mut self) {
        if let Some(workspace) = &mut self.workspace
            && let Err(error) = workspace.save()
        {
            self.message_in(
                self.mode,
                format!("布局未保存。\n\n技术详情：\n{error}"),
                true,
            );
        }
    }
}
