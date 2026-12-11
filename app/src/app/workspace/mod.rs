use super::Workbench;
use crate::{
    gui::{self, Ui},
    navigation::Mode,
    widgets as w,
};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
mod layout;
use layout::{Dock, Node, PaneArea};
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(super) enum Pane {
    Navigation,
    Configuration,
    Outline,
    Control,
    #[serde(alias = "Pdo")]
    Readouts,
    Sdo,
    Scope,
    Statistics,
    Variables,
    Sound,
    Ethercat,
    Jlink,
    CanFd,
    Logs,
    SimulationControl,
    SimulationScene,
    SimulationScope,
    SimulationStatistics,
}
impl Pane {
    fn is_sidebar(self) -> bool {
        self == Self::Navigation
    }
    fn icon(self) -> crate::toolkit::IconName {
        use crate::toolkit::IconName as I;
        match self {
            Self::Navigation => I::FolderOpen,
            Self::Configuration => I::Settings,
            Self::Outline => I::TableOfContents,
            Self::Control => I::Gear,
            Self::Readouts => I::ArrowLeftRight,
            Self::Sdo => I::Database,
            Self::Statistics | Self::SimulationStatistics => I::Table,
            Self::Variables => I::Code,
            Self::Sound => I::Music,
            Self::Scope | Self::SimulationScope => I::Monitor,
            Self::Ethercat | Self::Jlink | Self::CanFd => I::Usb,
            Self::Logs => I::FileText,
            Self::SimulationControl => I::Settings,
            Self::SimulationScene => I::Diagram,
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Navigation => "侧栏",
            Self::Configuration => "配置",
            Self::Outline => "目录",
            Self::Control => "控制",
            Self::Readouts => "PDO",
            Self::Sdo => "SDO",
            Self::Statistics | Self::SimulationStatistics => "统计",
            Self::Variables => "变量监视",
            Self::Sound => "MIDI",
            Self::Scope | Self::SimulationScope => "示波器",
            Self::Ethercat | Self::Jlink => "连接设置",
            Self::CanFd => "CAN-FD",
            Self::Logs => "日志",
            Self::SimulationControl => "试验设置",
            Self::SimulationScene => "机电模型",
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Layouts {
    #[serde(default)]
    sdo_pane_added: bool,
    #[serde(default)]
    variable_pane_added: bool,
    #[serde(default)]
    sound_pane_added: bool,
    #[serde(default)]
    statistics_pane_added: bool,
    configuration: Dock,
    jlink: Dock,
    ethercat: Dock,
    canfd: Dock,
    simulation: Dock,
}
impl Default for Layouts {
    fn default() -> Self {
        let tabs = |panes: &[Pane]| Node::tabs(panes.to_vec());
        let operation = |settings| {
            Dock::new(Node::sidebar(
                256.0,
                Node::split(true, 0.55, tabs(&[Pane::Control]), tabs(&[Pane::Readouts])),
                Node::split(
                    true,
                    0.78,
                    tabs(&[Pane::Scope, Pane::Sdo, Pane::Sound, Pane::Variables, settings]),
                    tabs(&[Pane::Logs, Pane::Statistics]),
                ),
            ))
        };
        Self {
            sdo_pane_added: true,
            variable_pane_added: true,
            sound_pane_added: true,
            statistics_pane_added: true,
            configuration: Dock::new(tabs(&[Pane::Configuration])),
            jlink: operation(Pane::Jlink),
            ethercat: operation(Pane::Ethercat),
            canfd: Dock::new(Node::sidebar(
                256.,
                tabs(&[Pane::Control]),
                tabs(&[Pane::CanFd]),
            )),
            simulation: Dock::new(Node::sidebar(
                256.0,
                tabs(&[Pane::SimulationControl]),
                Node::split(
                    true,
                    0.25,
                    tabs(&[Pane::SimulationScene]),
                    tabs(&[Pane::SimulationScope]),
                ),
            )),
        }
    }
}
impl Layouts {
    fn ensure_panes(&mut self) {
        if !self.sdo_pane_added {
            self.jlink.add_tab(Pane::Sdo, Pane::Scope);
            self.ethercat.add_tab(Pane::Sdo, Pane::Scope);
            self.sdo_pane_added = true;
        }
        if !self.sound_pane_added {
            self.jlink.add_tab(Pane::Sound, Pane::Scope);
            self.ethercat.add_tab(Pane::Sound, Pane::Scope);
            self.sound_pane_added = true;
        }
        if !self.variable_pane_added {
            self.jlink.add_tab(Pane::Variables, Pane::Scope);
            self.ethercat.add_tab(Pane::Variables, Pane::Scope);
            self.variable_pane_added = true;
        }
        if !self.statistics_pane_added {
            self.jlink.add_tab(Pane::Statistics, Pane::Logs);
            self.ethercat.add_tab(Pane::Statistics, Pane::Logs);
            self.statistics_pane_added = true;
        }
        for dock in [
            &mut self.configuration,
            &mut self.jlink,
            &mut self.ethercat,
            &mut self.canfd,
            &mut self.simulation,
        ] {
            dock.strip_navigation();
        }
    }
}
pub(super) struct Workspace {
    layouts: Layouts,
    saved: serde_json::Value,
    previous: Option<Layouts>,
    last_save: Instant,
}
impl Default for Workspace {
    fn default() -> Self {
        Self {
            layouts: Layouts::default(),
            saved: serde_json::Value::Null,
            previous: None,
            last_save: Instant::now(),
        }
    }
}
impl Workspace {
    pub fn load() -> Self {
        Self::from_document(crate::store::load_workspace_layout())
    }
    fn from_document(document: Option<serde_json::Value>) -> Self {
        let mut workspace = Self::default();
        if let Some(document) = document {
            if let Ok(layouts) = serde_json::from_value::<Layouts>(document["gpui_v2"].clone()) {
                workspace.layouts = layouts;
            }
            workspace.previous = serde_json::from_value::<Layouts>(document["gpui_v1"].clone())
                .or_else(|_| serde_json::from_value::<Layouts>(document["cpui_v3"].clone()))
                .or_else(|_| serde_json::from_value::<Layouts>(document["cpui_v2"].clone()))
                .ok();
            if workspace.previous.is_none() {
                let mut previous = Layouts::default();
                let mut found = false;
                for (name, dock) in [
                    ("configuration", &mut previous.configuration),
                    ("jlink", &mut previous.jlink),
                    ("ethercat", &mut previous.ethercat),
                    ("canfd", &mut previous.canfd),
                    ("simulation", &mut previous.simulation),
                ] {
                    if let Some(saved) = Dock::from_legacy(&document[name]) {
                        *dock = saved;
                        found = true;
                    }
                }
                workspace.previous = found.then_some(previous);
            }
        }
        for dock in [
            &mut workspace.layouts.configuration,
            &mut workspace.layouts.jlink,
            &mut workspace.layouts.ethercat,
            &mut workspace.layouts.canfd,
            &mut workspace.layouts.simulation,
        ] {
            dock.sanitize();
        }
        if let Some(previous) = &mut workspace.previous {
            for dock in [
                &mut previous.configuration,
                &mut previous.jlink,
                &mut previous.ethercat,
                &mut previous.canfd,
                &mut previous.simulation,
            ] {
                dock.sanitize();
            }
        }
        workspace.layouts.ensure_panes();
        workspace.saved = serde_json::to_value(&workspace.layouts).unwrap_or_default();
        workspace
    }
    fn current(&mut self, mode: Mode, _transport: abd_core::TransportKind) -> &mut Dock {
        match mode {
            Mode::Configure => &mut self.layouts.configuration,
            Mode::Simulate => &mut self.layouts.simulation,
            Mode::Operate => &mut self.layouts.jlink,
        }
    }
    fn save(&mut self, force: bool) -> Result<(), String> {
        if !force && self.last_save.elapsed() < Duration::from_secs(1) {
            return Ok(());
        }
        self.last_save = Instant::now();
        let value = serde_json::to_value(&self.layouts).map_err(|e| e.to_string())?;
        if value == self.saved {
            return Ok(());
        }
        let mut document = crate::store::load_workspace_layout()
            .filter(|v| v.is_object())
            .unwrap_or_else(|| serde_json::json!({}));
        document["gpui_v2"] = value.clone();
        crate::store::save_workspace_layout(&document)?;
        self.saved = value;
        Ok(())
    }
}
impl Workbench {
    pub(crate) fn workspace_view(&mut self, ui: &mut Ui) {
        let fullscreen = match self.mode {
            Mode::Configure => false,
            Mode::Operate => self.scope.view.fullscreen,
            Mode::Simulate => self.simulation.view.fullscreen,
        };
        if fullscreen {
            ui.container(crate::toolkit::Style::column().fill().p(12).gap(8), false, |ui| {
                if self.mode == Mode::Simulate {
                    ui.horizontal_actions(|ui| self.simulation_toolbar(ui));
                }
                if self.mode == Mode::Operate {
                    self.runtime_scope_content(ui);
                } else {
                    self.simulation_scope(ui);
                }
            });
            return;
        }
        let theme = ui.native.theme();
        ui.container(
            crate::toolkit::Style::row().fill().overflow_hidden().gap(8),
            false,
            |ui| {
                ui.container(
                    crate::toolkit::Style::column()
                        .w(56)
                        .h_fill()
                        .bg(theme.surface)
                        .border(1, theme.border)
                        .rounded(8),
                    false,
                    |ui| self.mode_navigation(ui, true),
                );
                if self.mode == Mode::Configure {
                    self.configuration_panel(ui);
                } else {
                    let mut ws = self.workspace.take().unwrap_or_default();
                    if self.mode == Mode::Operate {
                        self.scope.view.statistics = ws
                            .current(self.mode, self.runtime.transport)
                            .is_visible(Pane::Statistics);
                    } else if self.mode == Mode::Simulate {
                        self.simulation.view.statistics = ws
                            .current(self.mode, self.runtime.transport)
                            .is_visible(Pane::SimulationStatistics);
                    }
                    ui.container(
                        crate::toolkit::Style::column().fill().overflow_hidden().gap(0),
                        false,
                        |ui| {
                            ws.current(self.mode, self.runtime.transport).draw(
                                ui,
                                &[],
                                |ui, pane, area| match area {
                                    PaneArea::Header => self.pane_actions(ui, pane),
                                    PaneArea::Content => self.pane(ui, pane),
                                },
                            );
                        },
                    );
                    let key = gui::Id::new("workspace-pane");
                    if let Some(pane) = ui.data(|d| d.get_temp::<Pane>(key)) {
                        ws.current(self.mode, self.runtime.transport).show(pane);
                        ui.data_mut(|d| d.remove::<Pane>(key));
                        ui.native.request_repaint();
                    }
                    let toggle_stats = gui::Id::new("workspace-toggle-statistics");
                    if ui.data(|d| d.get_temp::<bool>(toggle_stats)).unwrap_or(false) {
                        let target = if self.mode == Mode::Simulate {
                            Pane::SimulationStatistics
                        } else {
                            Pane::Statistics
                        };
                        let dock = ws.current(self.mode, self.runtime.transport);
                        if dock.is_visible(target) {
                            dock.hide(target);
                        } else {
                            dock.show(target);
                        }
                        ui.data_mut(|d| d.remove::<bool>(toggle_stats));
                        ui.native.request_repaint();
                    }
                    if self.smoke_seconds.is_none()
                        && let Err(error) = ws.save(false)
                    {
                        self.message(error, false);
                    }
                    self.workspace = Some(ws);
                }
            },
        );
    }
    fn pane_actions(&mut self, ui: &mut Ui, pane: Pane) {
        match pane {
            Pane::SimulationScene => {
                if ui.available_width() < 740.0 {
                    w::action_menu(
                        ui,
                        crate::toolkit::IconName::Play,
                        "仿真控制",
                        w::Tone::Secondary,
                        |ui| {
                            self.simulation_toolbar(ui);
                        },
                    );
                } else {
                    self.simulation_toolbar(ui);
                }
            }
            Pane::Control => self.runtime_control_pane_actions(ui),
            Pane::Statistics => self.runtime_statistics_header(ui),
            Pane::SimulationStatistics => self.simulation_statistics_header(ui),
            _ => {}
        }
    }

    fn pane(&mut self, ui: &mut Ui, pane: Pane) {
        match pane {
            Pane::Navigation => {}
            Pane::Configuration => self.configuration_workspace(ui),
            Pane::Outline => ui.scroll("outline", None, w::outline),
            Pane::Control => {
                self.runtime_control_header(ui);
                ui.scroll_with_footer("control", |ui| self.runtime_control_content(ui));
            }
            Pane::Readouts => self.runtime_readouts_content(ui),
            Pane::Sdo => self.runtime_sdo_content(ui),
            Pane::Statistics => self.runtime_statistics_content(ui),
            Pane::Variables => self.runtime_variables_content(ui),
            Pane::Sound => self.runtime_sound_content(ui),
            Pane::Scope => self.runtime_scope_content(ui),
            Pane::Logs => self.runtime_log_content(ui),
            Pane::Jlink => ui.scroll(
                ("connection-settings", self.runtime.transport),
                None,
                |ui| match self.runtime.transport {
                    abd_core::TransportKind::Jlink => self.runtime_jlink_content(ui),
                    abd_core::TransportKind::Ethercat => self.runtime_ethercat_content(ui),
                    abd_core::TransportKind::CanFd => {
                        ui.label("CAN-FD 通道尚未连接");
                    }
                },
            ),
            Pane::Ethercat => ui.scroll("ethercat", None, |ui| self.runtime_ethercat_content(ui)),
            Pane::CanFd => {
                ui.label("CAN-FD 通道尚未连接");
            }
            Pane::SimulationControl => ui.scroll("simulation-settings", None, |ui| {
                self.simulation_control(ui)
            }),
            Pane::SimulationScene => self.simulation_scene(ui),
            Pane::SimulationScope => self.simulation_scope(ui),
            Pane::SimulationStatistics => self.simulation_statistics(ui),
        }
    }
    fn configuration_panel(&mut self, ui: &mut Ui) {
        let t = ui.native.theme();
        ui.container(
            crate::toolkit::Style::column()
                .fill()
                .overflow_hidden()
                .gap(0)
                .bg(t.background)
                .border(1, t.border)
                .rounded(8),
            false,
            |ui| {
                ui.container(
                    crate::toolkit::Style::row()
                        .w_fill()
                        .h(42)
                        .px(12)
                        .py(2)
                        .gap(8)
                        .items_center()
                        .bg(t.surface),
                    false,
                    |ui| {
                        ui.native.icon(self.page.icon()).size(16).decorative();
                        ui.native
                            .text(self.page.title())
                            .font_semibold()
                            .text_size(14)
                            .truncate();
                        ui.native.spacer();
                        w::action_menu(
                            ui,
                            crate::toolkit::IconName::TableOfContents,
                            "目录",
                            w::Tone::Ghost,
                            |ui| {
                                ui.scroll_spaced("page-outline", Some(440.0), 2.0, w::outline_menu);
                            },
                        );
                    },
                );
                ui.separator();
                ui.container(
                    crate::toolkit::Style::column()
                        .fill()
                        .overflow_hidden()
                        .gap(12)
                        .p(12),
                    false,
                    |ui| self.configuration_workspace(ui),
                );
            },
        );
    }
    fn configuration_workspace(&mut self, ui: &mut Ui) {
        let theme = ui.native.theme();
        ui.container(crate::toolkit::Style::row().fill().gap(12), false, |ui| {
            ui.container(
                crate::toolkit::Style::column()
                    .w(184)
                    .h_fill()
                    .overflow_hidden()
                    .gap(8),
                false,
                |ui| {
                    ui.native.text("配置目录").font_semibold().text_size(15);
                    self.config_nav(ui);
                },
            );
            ui.native
                .column()
                .w(1)
                .h_fill()
                .bg(theme.border)
                .children(|_| {});
            ui.container(
                crate::toolkit::Style::column().fill().overflow_hidden(),
                false,
                |ui| {
                    ui.scroll_with_footer(self.page, |ui| self.configuration_content(ui));
                },
            );
        });
    }
    pub(super) fn window_menu(&mut self, ui: &mut Ui) {
        if self.mode == Mode::Configure {
            ui.native.menu_label("配置视图为固定布局");
            ui.separator();
            if w::menu_item(ui, "切换到运行视图", true) {
                self.mode = Mode::Operate;
                ui.native.request_repaint();
            }
            return;
        }
        let options: &[Pane] = match self.mode {
            Mode::Configure => &[],
            Mode::Simulate => &[
                Pane::SimulationControl,
                Pane::SimulationScene,
                Pane::SimulationScope,
                Pane::SimulationStatistics,
            ],
            Mode::Operate => &[
                Pane::Control,
                Pane::Readouts,
                Pane::Sdo,
                Pane::Scope,
                Pane::Statistics,
                Pane::Variables,
                Pane::Sound,
                Pane::Jlink,
                Pane::Logs,
            ],
        };
        if let Some(ws) = &mut self.workspace {
            let dock = ws.current(self.mode, self.runtime.transport);
            for pane in options {
                let mut shown = dock.has(*pane);
                if ui.checkbox(&mut shown, pane.title()).changed() {
                    if shown {
                        dock.show(*pane);
                    } else {
                        dock.hide(*pane);
                    }
                }
            }
            if w::menu_item(ui, "恢复上一版布局", ws.previous.is_some())
                && let Some(previous) = ws.previous.clone()
            {
                ws.layouts = previous;
                ws.layouts.ensure_panes();
            }
            if w::menu_item(ui, "恢复默认布局", true) {
                *ws.current(self.mode, self.runtime.transport) = Workspace::default()
                    .current(self.mode, self.runtime.transport)
                    .clone();
            }
        }
    }
    fn show_pane(&mut self, pane: Pane) {
        self.mode = Mode::Operate;
        self.scope.view.fullscreen = false;
        let pane = if matches!(pane, Pane::Ethercat | Pane::CanFd) {
            Pane::Jlink
        } else {
            pane
        };
        if let Some(ws) = &mut self.workspace {
            ws.current(self.mode, self.runtime.transport).show(pane);
        } else {
            self.gui
                .data_mut(|d| d.insert_temp(gui::Id::new("workspace-pane"), pane));
        }
        self.gui.request_repaint();
    }
    pub(crate) fn open_jlink_settings(&mut self) {
        self.show_pane(Pane::Jlink);
    }
    pub(crate) fn open_sdo(&mut self) {
        self.show_pane(Pane::Sdo);
    }
    pub(crate) fn open_pdo(&mut self) {
        self.show_pane(Pane::Readouts);
    }
    pub(crate) fn open_variables(&mut self) {
        self.show_pane(Pane::Variables);
    }
    pub(crate) fn open_ethercat_settings(&mut self) {
        self.show_pane(Pane::Ethercat);
    }
    pub(crate) fn show_ethercat_scope(&mut self) {
        self.show_pane(Pane::Scope);
    }
    pub(super) fn save_workspace(&mut self) {
        if self.smoke_seconds.is_none()
            && let Some(ws) = &mut self.workspace
            && let Err(error) = ws.save(true)
        {
            eprintln!("保存窗口布局失败: {error}");
        }
    }
}


