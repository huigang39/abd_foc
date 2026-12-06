use super::Pane;
use crate::{
    gui::{self, Id, Rect, Ui},
    widgets as w,
};
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PaneArea {
    Navigation,
    NavigationCompact,
    Header,
    Content,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum Node {
    Empty,
    Tabs {
        tabs: Vec<Pane>,
        active: usize,
        #[serde(default)]
        collapsed: bool,
    },
    Split {
        vertical: bool,
        fraction: f32,
        #[serde(default)]
        first_px: Option<f32>,
        first: Box<Node>,
        second: Box<Node>,
    },
}
impl Node {
    pub fn tabs(tabs: Vec<Pane>) -> Self {
        Self::Tabs {
            tabs,
            active: 0,
            collapsed: false,
        }
    }
    pub fn split(vertical: bool, fraction: f32, first: Self, second: Self) -> Self {
        Self::Split {
            vertical,
            fraction,
            first_px: None,
            first: Box::new(first),
            second: Box::new(second),
        }
    }
    pub fn sidebar(width: f32, first: Self, second: Self) -> Self {
        Self::Split {
            vertical: false,
            fraction: 0.25,
            first_px: Some(width),
            first: Box::new(first),
            second: Box::new(second),
        }
    }
    pub fn has(&self, pane: Pane) -> bool {
        match self {
            Self::Empty => false,
            Self::Tabs { tabs, .. } => tabs.contains(&pane),
            Self::Split { first, second, .. } => first.has(pane) || second.has(pane),
        }
    }
    fn remove(&mut self, pane: Pane) {
        match self {
            Self::Empty => {}
            Self::Tabs { tabs, active, .. } => {
                tabs.retain(|p| *p != pane);
                *active = (*active).min(tabs.len().saturating_sub(1));
                if tabs.is_empty() {
                    *self = Self::Empty;
                }
            }
            Self::Split { first, second, .. } => {
                first.remove(pane);
                second.remove(pane);
                if matches!(**first, Self::Empty) {
                    *self = std::mem::replace(&mut **second, Self::Empty);
                } else if matches!(**second, Self::Empty) {
                    *self = std::mem::replace(&mut **first, Self::Empty);
                }
            }
        }
    }
    fn select(&mut self, pane: Pane) -> bool {
        match self {
            Self::Empty => false,
            Self::Tabs {
                tabs,
                active,
                collapsed,
            } => {
                if let Some(i) = tabs.iter().position(|p| *p == pane) {
                    *active = i;
                    *collapsed = false;
                    true
                } else {
                    false
                }
            }
            Self::Split { first, second, .. } => first.select(pane) || second.select(pane),
        }
    }
    fn insert(&mut self, pane: Pane, target: Pane, zone: Zone) -> bool {
        match self {
            Self::Tabs { tabs, active, .. } if tabs.contains(&target) => {
                if zone == Zone::Center {
                    tabs.push(pane);
                    *active = tabs.len() - 1;
                } else {
                    let old = std::mem::replace(self, Self::Empty);
                    let new = Self::tabs(vec![pane]);
                    *self = if matches!(zone, Zone::Left | Zone::Top) {
                        Self::split(zone == Zone::Top, 0.35, new, old)
                    } else {
                        Self::split(zone == Zone::Bottom, 0.65, old, new)
                    };
                }
                true
            }
            Self::Split { first, second, .. } => {
                first.insert(pane, target, zone) || second.insert(pane, target, zone)
            }
            _ => false,
        }
    }
    fn first(&self) -> Option<Pane> {
        match self {
            Self::Tabs { tabs, .. } => tabs.iter().find(|p| !p.is_sidebar()).copied(),
            Self::Split { first, second, .. } => first.first().or_else(|| second.first()),
            Self::Empty => None,
        }
    }
    fn retain_unique(&mut self, seen: &mut std::collections::HashSet<Pane>) {
        match self {
            Self::Tabs { tabs, active, .. } => {
                tabs.retain(|p| seen.insert(*p));
                *active = (*active).min(tabs.len().saturating_sub(1));
                if tabs.is_empty() {
                    *self = Self::Empty;
                }
            }
            Self::Split {
                fraction,
                first_px,
                first,
                second,
                ..
            } => {
                *first_px = first_px
                    .filter(|width| width.is_finite())
                    .map(|width| width.max(160.0));
                *fraction = if fraction.is_finite() {
                    fraction.clamp(0.1, 0.9)
                } else {
                    0.5
                };
                first.retain_unique(seen);
                second.retain_unique(seen);
                if matches!(**first, Self::Empty) {
                    *self = std::mem::replace(&mut **second, Self::Empty);
                } else if matches!(**second, Self::Empty) {
                    *self = std::mem::replace(&mut **first, Self::Empty);
                }
            }
            _ => {}
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Floating {
    pub node: Node,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Dock {
    pub root: Node,
    #[serde(default)]
    pub floating: Vec<Floating>,
    #[serde(default)]
    hidden_sidebar: Option<Pane>,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Zone {
    Center,
    Left,
    Right,
    Top,
    Bottom,
}
#[derive(Clone, Copy)]
enum Change {
    Hide(Pane),
    Float(Pane),
    Move(Pane, Pane, Zone),
}
#[derive(Clone, Copy)]
struct Drag(Pane);
impl Dock {
    pub fn new(root: Node) -> Self {
        Self {
            root,
            floating: Vec::new(),
            hidden_sidebar: None,
        }
    }
    pub fn has(&self, p: Pane) -> bool {
        if self.hidden_sidebar == Some(p) {
            return false;
        }
        self.root.has(p) || self.floating.iter().any(|f| f.node.has(p))
    }
    pub fn toggle_sidebar(&mut self, p: Pane) {
        if self.hidden_sidebar == Some(p) {
            self.hidden_sidebar = None;
        } else if self.root.has(p) {
            self.hidden_sidebar = Some(p);
        } else {
            self.show(p);
        }
    }
    pub fn separate_navigation(&mut self) {
        let legacy_columns = !self.root.has(Pane::Navigation)
            && matches!(&self.root, Node::Split { vertical: false, first, second, .. }
                if matches!(first.as_ref(), Node::Tabs { tabs, .. } if tabs == &[Pane::Control])
                && matches!(second.as_ref(), Node::Split { vertical: false, first, .. }
                    if matches!(first.as_ref(), Node::Tabs { tabs, .. } if tabs == &[Pane::Readouts])));
        if legacy_columns {
            let Node::Split { first, second, .. } = std::mem::replace(&mut self.root, Node::Empty)
            else {
                unreachable!()
            };
            let Node::Split {
                first: readouts,
                second: content,
                ..
            } = *second
            else {
                unreachable!()
            };
            self.root = Node::sidebar(256., Node::split(true, 0.55, *first, *readouts), *content);
        }
        if self.hidden_sidebar.is_some() {
            self.hidden_sidebar = Some(Pane::Navigation);
        }
        self.pin_sidebar(Pane::Navigation);
    }
    pub fn navigation_state(&self) -> Option<(f32, bool)> {
        match &self.root {
            Node::Split {
                first_px: Some(width),
                first,
                ..
            } if first.has(Pane::Navigation) => {
                Some((*width, self.hidden_sidebar == Some(Pane::Navigation)))
            }
            _ => None,
        }
    }
    pub fn set_navigation_state(&mut self, width: f32, hidden: bool) {
        if let Node::Split {
            first_px, first, ..
        } = &mut self.root
            && first.has(Pane::Navigation)
        {
            *first_px = Some(width);
            self.hidden_sidebar = hidden.then_some(Pane::Navigation);
        }
    }
    fn pin_sidebar(&mut self, pane: Pane) {
        if matches!(&self.root, Node::Split { vertical: false, first_px: Some(_), first, .. } if matches!(first.as_ref(), Node::Tabs { tabs, .. } if tabs == &[pane]))
        {
            return;
        }
        self.root.remove(pane);
        for floating in &mut self.floating {
            floating.node.remove(pane);
        }
        self.floating.retain(|f| !matches!(f.node, Node::Empty));
        let content = std::mem::replace(&mut self.root, Node::Empty);
        self.root = Node::sidebar(208., Node::tabs(vec![pane]), content);
    }
    pub fn show(&mut self, p: Pane) {
        if self.hidden_sidebar == Some(p) {
            self.hidden_sidebar = None;
        }
        if self.root.select(p) || self.floating.iter_mut().any(|f| f.node.select(p)) {
            return;
        }
        if p.is_sidebar() {
            self.pin_sidebar(p);
            return;
        }
        let content = matches!(p, Pane::Jlink | Pane::Ethercat | Pane::CanFd | Pane::Variables | Pane::Sound)
            .then(|| {
                [Pane::Configuration, Pane::Scope]
                    .into_iter()
                    .find(|pane| self.root.has(*pane))
            })
            .flatten();
        if let Some(target) = content.or_else(|| self.root.first()) {
            self.root.insert(p, target, Zone::Center);
        } else if self.root.has(Pane::Navigation) {
            let state = self.navigation_state();
            self.root = Node::tabs(vec![p]);
            self.pin_sidebar(Pane::Navigation);
            if let Some((width, hidden)) = state {
                self.set_navigation_state(width, hidden);
            }
        } else {
            self.root = Node::tabs(vec![p]);
        }
    }
    pub fn add_tab(&mut self, pane: Pane, target: Pane) {
        fn append(node: &mut Node, pane: Pane, target: Pane) -> bool {
            match node {
                Node::Tabs { tabs, .. } if tabs.contains(&target) => {
                    tabs.push(pane);
                    true
                }
                Node::Split { first, second, .. } => append(first, pane, target) || append(second, pane, target),
                _ => false,
            }
        }
        if !self.has(pane) && !append(&mut self.root, pane, target)
            && !self.floating.iter_mut().any(|floating| append(&mut floating.node, pane, target)) {
            self.show(pane);
        }
    }
    pub fn hide(&mut self, p: Pane) {
        if p.is_sidebar() && self.root.has(p) {
            self.hidden_sidebar = Some(p);
            return;
        }
        let navigation = self.navigation_state();
        if self.hidden_sidebar == Some(p) {
            self.hidden_sidebar = None;
        }
        self.root.remove(p);
        for f in &mut self.floating {
            f.node.remove(p);
        }
        self.floating.retain(|f| !matches!(f.node, Node::Empty));
        if let Some((width, hidden)) = navigation {
            self.pin_sidebar(Pane::Navigation);
            self.set_navigation_state(width, hidden);
        }
    }
    fn apply(&mut self, change: Change) {
        match change {
            Change::Hide(p) => self.hide(p),
            Change::Float(p) => {
                self.hide(p);
                self.floating.push(Floating {
                    node: Node::tabs(vec![p]),
                    x: 100.0,
                    y: 100.0,
                    width: 640.0,
                    height: 480.0,
                });
            }
            Change::Move(p, target, zone) => {
                if p == target || !self.has(target) {
                    return;
                }
                self.hide(p);
                if !self.root.insert(p, target, zone) {
                    for f in &mut self.floating {
                        if f.node.insert(p, target, zone) {
                            break;
                        }
                    }
                }
            }
        }
    }
    pub fn sanitize(&mut self) {
        let mut seen = std::collections::HashSet::new();
        self.root.retain_unique(&mut seen);
        for f in &mut self.floating {
            f.node.retain_unique(&mut seen);
            for (v, default) in [
                (&mut f.x, 100.0),
                (&mut f.y, 100.0),
                (&mut f.width, 640.0),
                (&mut f.height, 480.0),
            ] {
                if !v.is_finite() {
                    *v = default;
                }
            }
            f.width = f.width.max(280.0);
            f.height = f.height.max(180.0);
        }
        self.floating.retain(|f| !matches!(f.node, Node::Empty));
    }
    pub fn draw(
        &mut self,
        ui: &mut Ui,
        titles: &[(Pane, &str, rtui::IconName)],
        mut body: impl FnMut(&mut Ui, Pane, PaneArea),
    ) {
        let mut changes = Vec::new();
        let mut targets = Vec::new();
        let ctx = ui.ctx().clone();
        let available = (ui.available_width(), ui.available_height());
        render(
            ui,
            &mut self.root,
            Id::new("dock-root"),
            &mut changes,
            &mut targets,
            &mut body,
            titles,
            self.hidden_sidebar,
        );
        for (index, floating) in self.floating.iter_mut().enumerate() {
            let key = Id::new(("floating", index));
            let context = ctx.clone();
            floating.width = floating.width.clamp(280.0, available.0.max(280.0));
            floating.height = floating.height.clamp(180.0, available.1.max(180.0));
            floating.x = floating
                .x
                .clamp(0.0, (available.0 - floating.width).max(0.0));
            floating.y = floating.y.clamp(52.0, (available.1 - 80.0).max(52.0));
            ui.native.key(key, |native| {
                let theme = native.theme();
                native
                    .overlay(rtui::Place::At(floating.x, floating.y))
                    .style(
                        rtui::Style::column()
                            .w(floating.width)
                            .h(floating.height)
                            .p(5)
                            .gap(4)
                            .bg(theme.surface)
                            .border(1, theme.border)
                            .rounded(8),
                    )
                    .children(|native| {
                        let mut ui = Ui {
                            native,
                            ctx: context,
                            id: key,
                        };
                        let handle = ui
                            .native
                            .canvas(rtui::Sizing::FILL, 14)
                            .aria_label("移动浮动面板")
                            .paint(|p| {
                                let (w, h) = p.size();
                                p.line(
                                    (w * 0.45, h * 0.5),
                                    (w * 0.55, h * 0.5),
                                    2.0,
                                    p.theme().muted_foreground,
                                );
                            });
                        let delta = drag_delta(&mut ui, &handle, key.with("move"));
                        floating.x += delta.0;
                        floating.y += delta.1;
                        render(
                            &mut ui,
                            &mut floating.node,
                            key,
                            &mut changes,
                            &mut targets,
                            &mut body,
                            titles,
                            None,
                        );
                        let mut resize = None;
                        ui.native.row().w_fill().justify_end().children(|native| {
                            resize =
                                Some(native.canvas(16, 12).aria_label("调整浮动面板大小").paint(
                                    |p| {
                                        p.line(
                                            (3.0, 10.0),
                                            (13.0, 0.0),
                                            1.0,
                                            p.theme().muted_foreground,
                                        );
                                    },
                                ));
                        });
                        let delta = drag_delta(&mut ui, &resize.unwrap(), key.with("size"));
                        floating.width += delta.0;
                        floating.height += delta.1;
                    });
            });
        }
        if let Some(Drag(pane)) = ui.data(|d| d.get_temp::<Drag>(gui::drag::payload_id()))
            && let Some((x, y)) = ui.native.pointer()
        {
            if let Some((target, rect)) = targets
                .iter()
                .rev()
                .find(|(p, r)| *p != pane && r.contains(gui::pos2(x, y)))
            {
                let zone = zone(*rect, (x, y));
                let area = preview(*rect, zone);
                let color = ui.native.theme().accent.alpha(0.18);
                ui.native
                    .overlay(rtui::Place::At(area.left(), area.top()))
                    .style(
                        rtui::Style::column()
                            .w(area.width())
                            .h(area.height())
                            .bg(color)
                            .rounded(6),
                    )
                    .children(|_| {});
                if ui.native.input().released {
                    changes.push(Change::Move(pane, *target, zone));
                }
            }
            if ui.native.input().released {
                ui.data_mut(|d| d.remove::<Drag>(gui::drag::payload_id()));
            }
        }
        for change in changes {
            self.apply(change);
            ui.native.request_repaint();
        }
    }
    pub fn from_legacy(value: &serde_json::Value) -> Option<Self> {
        let surfaces = value["surfaces"].as_array()?;
        let mut root = None;
        let mut floating = Vec::new();
        for s in surfaces {
            if let Some(main) = s.get("Main") {
                root = legacy_tree(main);
            } else if let Some(window) = s.get("Window").and_then(|v| v.as_array())
                && let Some(node) = legacy_tree(&window[0])
            {
                let state = &window[1];
                let number = |v: &serde_json::Value, k: &str, default: f32| {
                    v[k].as_f64().map_or(default, |v| v as f32)
                };
                let pos = &state["next_position"];
                let size = &state["next_size"];
                floating.push(Floating {
                    node,
                    x: number(pos, "x", 100.0),
                    y: number(pos, "y", 100.0),
                    width: number(size, "x", 640.0),
                    height: number(size, "y", 480.0),
                });
            }
        }
        let mut dock = Self {
            root: root?,
            floating,
            hidden_sidebar: None,
        };
        dock.sanitize();
        Some(dock)
    }
}
fn legacy_tree(value: &serde_json::Value) -> Option<Node> {
    fn node(nodes: &[serde_json::Value], index: usize, depth: usize) -> Option<Node> {
        if depth > 32 {
            return None;
        }
        let n = nodes.get(index)?;
        if let Some(l) = n.get("Leaf") {
            Some(Node::Tabs {
                tabs: serde_json::from_value(l["tabs"].clone()).ok()?,
                active: l["active"].as_u64().unwrap_or(0) as usize,
                collapsed: l["collapsed"].as_bool().unwrap_or(false),
            })
        } else {
            let (split, vertical) = n
                .get("Horizontal")
                .map(|s| (s, false))
                .or_else(|| n.get("Vertical").map(|s| (s, true)))?;
            Some(Node::split(
                vertical,
                split["fraction"].as_f64().unwrap_or(0.5) as f32,
                node(nodes, index * 2 + 1, depth + 1).unwrap_or(Node::Empty),
                node(nodes, index * 2 + 2, depth + 1).unwrap_or(Node::Empty),
            ))
        }
    }
    node(value["nodes"].as_array()?, 0, 0)
}
fn drag_delta(ui: &mut Ui, response: &rtui::Response, key: Id) -> (f32, f32) {
    ui.native.grab(response);
    let pressed = ui.native.input().pressed;
    let Some(at) = ui.native.pointer() else {
        return (0.0, 0.0);
    };
    if response.pressed() {
        let previous = ui.data(|d| d.get_temp::<(f32, f32)>(key));
        ui.data_mut(|d| d.insert_temp(key, at));
        if !pressed && let Some(old) = previous {
            return (at.0 - old.0, at.1 - old.1);
        }
    } else {
        ui.data_mut(|d| d.remove::<(f32, f32)>(key));
    }
    (0.0, 0.0)
}
fn zone(r: Rect, p: (f32, f32)) -> Zone {
    let (x, y) = ((p.0 - r.left()) / r.width(), (p.1 - r.top()) / r.height());
    if x < 0.2 {
        Zone::Left
    } else if x > 0.8 {
        Zone::Right
    } else if y < 0.2 {
        Zone::Top
    } else if y > 0.8 {
        Zone::Bottom
    } else {
        Zone::Center
    }
}
fn preview(r: Rect, zone: Zone) -> Rect {
    let mut p = r;
    match zone {
        Zone::Left => p.max.x = r.center().x,
        Zone::Right => p.min.x = r.center().x,
        Zone::Top => p.max.y = r.center().y,
        Zone::Bottom => p.min.y = r.center().y,
        Zone::Center => {}
    }
    p
}
fn render(
    ui: &mut Ui,
    node: &mut Node,
    key: Id,
    changes: &mut Vec<Change>,
    targets: &mut Vec<(Pane, Rect)>,
    body: &mut impl FnMut(&mut Ui, Pane, PaneArea),
    titles: &[(Pane, &str, rtui::IconName)],
    hidden_sidebar: Option<Pane>,
) {
    match node {
        Node::Empty => {
            ui.label("无打开的面板");
        }
        Node::Split {
            vertical,
            fraction,
            first_px,
            first,
            second,
        } => {
            let extent = if *vertical {
                ui.available_height()
            } else {
                ui.available_width()
            };
            let mut size = first_px.map_or((extent - 8.0).max(0.0) * *fraction, |width| {
                width.min((extent - 165.0).max(160.0))
            });
            let intended = size;
            let sidebar = first_px.is_some() && !*vertical;
            let hidden = hidden_sidebar.is_some_and(|p| first.has(p));
            if sidebar {
                let visibility = ui
                    .native
                    .animate((key, "sidebar-visibility"), if hidden { 0. } else { 1. });
                size = 56. + (size - 56.) * visibility;
            }
            let old = size;
            let ctx = ui.ctx().clone();
            let vertical = *vertical;
            ui.native.key(key, |native| {
                let split = native.resizable(&mut size).min(if hidden {
                    56
                } else if vertical {
                    100
                } else {
                    160
                });
                let split = if vertical { split.vertical() } else { split };
                split
                    .first(|native| {
                        if let Some(pane) = hidden_sidebar.filter(|p| first.has(*p)) {
                            let theme = native.theme();
                            native.column().fill().bg(theme.surface).border(1, theme.border).rounded(8).children(|native| {
                                body(
                                    &mut Ui {
                                        native,
                                        ctx: ctx.clone(),
                                        id: key.with("compact"),
                                    },
                                    pane,
                                    PaneArea::NavigationCompact,
                                );
                            });
                            return;
                        }
                        if old < 1. {
                            return;
                        }
                        let frame = if sidebar {
                            rtui::Style::column().w(intended).h_fill()
                        } else {
                            rtui::Style::column().fill()
                        };
                        native.container(frame).children(|native| {
                            render(
                                &mut Ui {
                                    native,
                                    ctx: ctx.clone(),
                                    id: key.with(0),
                                },
                                first,
                                key.with(0),
                                changes,
                                targets,
                                body,
                                titles,
                                hidden_sidebar,
                            )
                        });
                    })
                    .second(|native| {
                        render(
                            &mut Ui {
                                native,
                                ctx: ctx.clone(),
                                id: key.with(1),
                            },
                            second,
                            key.with(1),
                            changes,
                            targets,
                            body,
                            titles,
                            hidden_sidebar,
                        )
                    });
            });
            if size != old && extent > 8.0 {
                *fraction = (size / (extent - 8.0)).clamp(0.1, 0.9);
                if first_px.is_some() {
                    *first_px = Some(size);
                }
            }
        }
        Node::Tabs {
            tabs,
            active,
            collapsed,
        } => {
            if tabs.is_empty() {
                return;
            }
            *active = (*active).min(tabs.len() - 1);
            let t = ui.native.theme();
            if tabs.as_slice() == [Pane::Navigation] {
                ui.container(
                    rtui::Style::column()
                        .fill()
                        .overflow_hidden()
                        .gap(0)
                        .bg(t.surface)
                        .border(1, t.border)
                        .rounded(8),
                    false,
                    |ui| {
                        body(ui, Pane::Navigation, PaneArea::Navigation);
                        ui.container(
                            rtui::Style::column().fill().overflow_hidden().p(8).gap(2),
                            false,
                            |ui| body(ui, Pane::Navigation, PaneArea::Content),
                        );
                    },
                );
                return;
            }
            let mut selected = *active;
            let configuration = tabs.len() == 1 && tabs[0] == Pane::Configuration;
            let panel = ui.container(
                rtui::Style::column()
                    .fill()
                    .overflow_hidden()
                    .gap(0)
                    .bg(if configuration {
                        t.background
                    } else {
                        t.surface
                    })
                    .border(1, t.border)
                    .rounded(8),
                false,
                |ui| {
                    ui.container(
                        rtui::Style::row()
                            .w_fill()
                            .h(44)
                            .px(10)
                            .py(2)
                            .gap(8)
                            .items_center()
                            .bg(t.surface),
                        false,
                        |ui| {
                            for (i, pane) in tabs.iter().enumerate() {
                                let (title, icon) = titles
                                    .iter()
                                    .find(|(p, _, _)| p == pane)
                                    .map_or((pane.title(), pane.icon()), |(_, title, icon)| {
                                        (*title, *icon)
                                    });
                                let response = if tabs.len() == 1 {
                                    gui::Response::new(
                                        ui.native
                                            .button(title)
                                            .icon(icon)
                                            .when(*pane == Pane::Configuration, |button| {
                                                button.aria_label("当前配置页面")
                                            })
                                            .ghost()
                                            .align_start()
                                            .font_semibold()
                                            .text_size(14)
                                            .truncate()
                                            .w_fill()
                                            .response(),
                                        ui.ctx(),
                                    )
                                } else {
                                    gui::Response::new(
                                        ui.native
                                            .button(title)
                                            .icon(icon)
                                            .when(*pane == Pane::Configuration, |button| {
                                                button.aria_label("当前配置页面")
                                            })
                                            .h(40)
                                            .navigation()
                                            .selected(i == selected)
                                            .response(),
                                        ui.ctx(),
                                    )
                                };
                                if response.clicked() {
                                    selected = i;
                                }
                                if response.double_clicked() {
                                    *collapsed = !*collapsed;
                                }
                                if pane.is_sidebar() {
                                    continue;
                                }
                                gui::drag::source(ui, &response, Drag(*pane));
                                let ctx = ui.ctx().clone();
                                let id = ui.id();
                                ui.native.context_menu(&response.native).children(|native| {
                                    let mut ui = Ui { native, ctx, id };
                                    if w::menu_item(&mut ui, "浮动窗口", true) {
                                        changes.push(Change::Float(*pane));
                                    }
                                    if w::menu_item(&mut ui, "关闭面板", true) {
                                        changes.push(Change::Hide(*pane));
                                    }
                                });
                            }
                            if tabs.len() > 1 {
                                ui.native.spacer();
                            }
                            let header_id = key.with(("actions", tabs[selected]));
                            let ctx = ui.ctx().clone();
                            ui.native.key(header_id, |native| {
                                body(
                                    &mut Ui {
                                        native,
                                        ctx,
                                        id: header_id,
                                    },
                                    tabs[selected],
                                    PaneArea::Header,
                                );
                            });
                            if tabs[selected] == Pane::Configuration {
                                w::action_menu(
                                    ui,
                                    rtui::IconName::TableOfContents,
                                    "目录",
                                    w::Tone::Ghost,
                                    |ui| {
                                        ui.scroll_spaced(
                                            "page-outline",
                                            Some(440.0),
                                            2.0,
                                            w::outline_menu,
                                        );
                                    },
                                );
                            }
                        },
                    );
                    ui.separator();
                    if !*collapsed {
                        let pane = tabs[selected];
                        let ctx = ui.ctx().clone();
                        ui.native.key(pane, |native| {
                            let mut ui = Ui {
                                native,
                                ctx,
                                id: Id::new(("pane", pane)),
                            };
                            ui.container(
                                rtui::Style::column()
                                    .fill()
                                    .overflow_hidden()
                                    .gap(10)
                                    .px(if pane == Pane::Configuration { 16 } else { 10 })
                                    .pt(10)
                                    .pb(10),
                                false,
                                |ui| body(ui, pane, PaneArea::Content),
                            );
                        });
                    }
                },
            );
            *active = selected;
            if !tabs[selected].is_sidebar() {
                targets.push((tabs[selected], panel.response.rect));
            }
        }
    }
}
