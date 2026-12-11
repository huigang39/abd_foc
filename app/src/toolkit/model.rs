use std::{
    collections::{HashMap, HashSet},
    hash::{Hash, Hasher},
    sync::{Arc, Mutex},
    time::Instant,
};

pub fn hash(value: impl Hash) -> u64 {
    let mut state = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut state);
    state.finish()
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}
impl Color {
    pub const fn hex(value: u32) -> Self {
        Self {
            r: ((value >> 16) & 255) as f32 / 255.,
            g: ((value >> 8) & 255) as f32 / 255.,
            b: (value & 255) as f32 / 255.,
            a: 1.,
        }
    }
    pub fn mix(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0., 1.);
        let a = self.a * (1. - t);
        let b = other.a * t;
        let alpha = a + b;
        if alpha <= f32::EPSILON {
            return Self::TRANSPARENT;
        }
        Self {
            r: (self.r * a + other.r * b) / alpha,
            g: (self.g * a + other.g * b) / alpha,
            b: (self.b * a + other.b * b) / alpha,
            a: alpha,
        }
    }
    pub fn alpha(mut self, value: f32) -> Self {
        self.a = value;
        self
    }
    pub fn rgb(r: f32, g: f32, b: f32) -> Self {
        Self { r, g, b, a: 1. }
    }
    pub const TRANSPARENT: Self = Self {
        r: 0.,
        g: 0.,
        b: 0.,
        a: 0.,
    };
}
impl From<Color> for gpui::Hsla {
    fn from(c: Color) -> Self {
        gpui::Rgba {
            r: c.r,
            g: c.g,
            b: c.b,
            a: c.a,
        }
        .into()
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn contains(&self, p: (f32, f32)) -> bool {
        p.0 >= self.x && p.1 >= self.y && p.0 < self.x + self.w && p.1 < self.y + self.h
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}
pub enum BaseColor {
    Slate,
}
#[derive(Clone, Copy)]
pub struct Theme {
    pub background: Color,
    pub foreground: Color,
    pub surface: Color,
    pub muted: Color,
    pub muted_foreground: Color,
    pub border: Color,
    pub border_strong: Color,
    pub accent: Color,
    pub accent_foreground: Color,
    pub danger: Color,
    pub success: Color,
    pub warning: Color,
    pub font_size: f32,
    pub font_size_sm: f32,
    pub font_size_heading: f32,
    pub font_size_title: f32,
    pub control_height: f32,
    pub control_height_sm: f32,
    pub row_height: f32,
    pub spacing: f32,
    pub motion: f32,
    pub radius: f32,
}
impl Theme {
    pub fn light() -> Self {
        Self {
            background: Color::hex(0xf5f6f8),
            foreground: Color::hex(0x202938),
            surface: Color::hex(0xffffff),
            muted: Color::hex(0xf1f3f6),
            muted_foreground: Color::hex(0x697386),
            border: Color::hex(0xe3e6eb),
            border_strong: Color::hex(0xb7c0cd),
            accent: Color::hex(0x3266b5),
            accent_foreground: Color::hex(0xffffff),
            danger: Color::hex(0xdc2626),
            success: Color::hex(0x159767),
            warning: Color::hex(0xd99818),
            font_size: 14.,
            font_size_sm: 12.,
            font_size_heading: 16.,
            font_size_title: 22.,
            control_height: 32.,
            control_height_sm: 28.,
            row_height: 32.,
            spacing: 6.,
            motion: 0.14,
            radius: 6.,
        }
    }
    pub fn dark() -> Self {
        Self {
            background: Color::hex(0x12151a),
            surface: Color::hex(0x191d24),
            foreground: Color::hex(0xe6eaf0),
            muted: Color::hex(0x232a34),
            muted_foreground: Color::hex(0x99a4b5),
            border: Color::hex(0x2c333e),
            border_strong: Color::hex(0x485567),
            accent: Color::hex(0x89b6fa),
            accent_foreground: Color::hex(0x12151a),
            ..Self::light()
        }
    }
    pub fn is_dark(&self) -> bool {
        self.background.r < 0.5
    }
    pub fn with_base_color(self, _: BaseColor) -> Self {
        self
    }
    pub fn with_accent(mut self, c: Color) -> Self {
        self.accent = c;
        self
    }
    pub fn with_radius(mut self, v: f32) -> Self {
        self.radius = v;
        self
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Sizing {
    #[default]
    Fit,
    Fixed(f32),
    Fill,
}
impl Sizing {
    pub const FILL: Self = Self::Fill;
    pub const FIT: Self = Self::Fit;
}
macro_rules! sizing { ($($t:ty),*) => {$(impl From<$t> for Sizing { fn from(v:$t)->Self { Self::Fixed(v as f32) } })*}; }
sizing!(f32, f64, i32, u32, usize);
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Direction {
    Row,
    #[default]
    Column,
    Stack,
    Grid,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
    Stretch,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Edges {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}
impl Edges {
    pub fn all(v: f32) -> Self {
        Self {
            top: v,
            right: v,
            bottom: v,
            left: v,
        }
    }
}
#[derive(Clone, Debug, Default)]
pub struct Style {
    pub direction: Direction,
    pub width: Sizing,
    pub height: Sizing,
    pub min_width: f32,
    pub min_height: f32,
    pub max_width: Option<f32>,
    pub max_height: Option<f32>,
    pub padding: Edges,
    pub gap_x: f32,
    pub gap_y: f32,
    pub background: Option<Color>,
    pub border_color: Option<Color>,
    pub border_width: f32,
    pub radius: f32,
    pub align: Align,
    pub justify: Align,
    pub wrap: bool,
    pub columns: usize,
    pub scroll: bool,
    pub scroll_x: bool,
    pub no_shrink: bool,
    pub clip: bool,
}
impl Style {
    pub fn padding(mut self, v: Edges) -> Self {
        self.padding = v;
        self
    }
    pub fn row() -> Self {
        Self {
            direction: Direction::Row,
            ..Self::default()
        }
    }
    pub fn column() -> Self {
        Self::default()
    }
    pub fn stack() -> Self {
        Self {
            direction: Direction::Stack,
            ..Self::default()
        }
    }
    pub fn w(mut self, v: impl Into<Sizing>) -> Self {
        self.width = v.into();
        self
    }
    pub fn h(mut self, v: impl Into<Sizing>) -> Self {
        self.height = v.into();
        self
    }
    pub fn w_fill(self) -> Self {
        self.w(Sizing::Fill)
    }
    pub fn h_fill(self) -> Self {
        self.h(Sizing::Fill)
    }
    pub fn fill(self) -> Self {
        self.w_fill().h_fill()
    }
    pub fn min_w(mut self, v: impl Into<f64>) -> Self {
        self.min_width = v.into() as f32;
        self
    }
    pub fn min_h(mut self, v: impl Into<f64>) -> Self {
        self.min_height = v.into() as f32;
        self
    }
    pub fn max_w(mut self, v: impl Into<f64>) -> Self {
        self.max_width = Some(v.into() as f32);
        self
    }
    pub fn max_h(mut self, v: impl Into<f64>) -> Self {
        self.max_height = Some(v.into() as f32);
        self
    }
    pub fn gap(mut self, v: impl Into<f64>) -> Self {
        let v = v.into() as f32;
        self.gap_x = v;
        self.gap_y = v;
        self
    }
    pub fn gap_x(mut self, v: impl Into<f64>) -> Self {
        self.gap_x = v.into() as f32;
        self
    }
    pub fn gap_y(mut self, v: impl Into<f64>) -> Self {
        self.gap_y = v.into() as f32;
        self
    }
    pub fn p(mut self, v: impl Into<f64>) -> Self {
        self.padding = Edges::all(v.into() as f32);
        self
    }
    pub fn px(mut self, v: impl Into<f64>) -> Self {
        let v = v.into() as f32;
        self.padding.left = v;
        self.padding.right = v;
        self
    }
    pub fn py(mut self, v: impl Into<f64>) -> Self {
        let v = v.into() as f32;
        self.padding.top = v;
        self.padding.bottom = v;
        self
    }
    pub fn pl(mut self, v: impl Into<f64>) -> Self {
        self.padding.left = v.into() as f32;
        self
    }
    pub fn pr(mut self, v: impl Into<f64>) -> Self {
        self.padding.right = v.into() as f32;
        self
    }
    pub fn pt(mut self, v: impl Into<f64>) -> Self {
        self.padding.top = v.into() as f32;
        self
    }
    pub fn pb(mut self, v: impl Into<f64>) -> Self {
        self.padding.bottom = v.into() as f32;
        self
    }
    pub fn bg(mut self, c: Color) -> Self {
        self.background = Some(c);
        self
    }
    pub fn border(mut self, v: impl Into<f64>, c: Color) -> Self {
        self.border_width = v.into() as f32;
        self.border_color = Some(c);
        self
    }
    pub fn rounded(mut self, v: impl Into<f64>) -> Self {
        self.radius = v.into() as f32;
        self
    }
    pub fn items_center(mut self) -> Self {
        self.align = Align::Center;
        self
    }
    pub fn items_start(mut self) -> Self {
        self.align = Align::Start;
        self
    }
    pub fn items_stretch(mut self) -> Self {
        self.align = Align::Stretch;
        self
    }
    pub fn justify_end(mut self) -> Self {
        self.justify = Align::End;
        self
    }
    pub fn justify_center(mut self) -> Self {
        self.justify = Align::Center;
        self
    }
    pub fn overflow_hidden(mut self) -> Self {
        self.clip = true;
        self
    }
    pub fn flex_wrap(mut self) -> Self {
        self.wrap = true;
        self
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum ButtonVariant {
    Success,
    Primary,
    #[default]
    Outline,
    Secondary,
    Ghost,
    Danger,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IconName {
    ChevronDown,
    Code,
    Copy,
    Cpu,
    Diagram,
    Download,
    Expand,
    Eye,
    FilePlus,
    FolderOpen,
    Info,
    Link,
    List,
    Monitor,
    Music,
    Pause,
    Play,
    Plus,
    Refresh,
    RotateCcw,
    Save,
    Search,
    Settings,
    Shrink,
    SkipForward,
    TableOfContents,
    Trash,
    Unlink,
    Wrench,
    Usb,
    FileText,
    Home,
    Gear,
    Zap,
    Sigma,
    Filter,
    Clock,
    ArrowLeftRight,
    Locate,
    Shield,
    Grid,
    Pointer,
    Move,
    ZoomIn,
    ArrowUpDown,
    Chart,
    Spectrum,
    Table,
    Bell,
    CheckCheck,
    Close,
    Palette,
    PanelLeft,
    Database,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Down,
    Up,
    Left,
    Right,
    Enter,
    Escape,
    F11,
    Space,
    Tab,
    Backspace,
    Delete,
    Home,
    End,
    Character(char),
}
#[derive(Clone, Copy)]
pub struct Shortcut {
    pub key: char,
}
impl Shortcut {
    pub fn command(key: char) -> Self {
        Self { key }
    }
}
#[derive(Clone, Default)]
pub struct Input {
    pub pointer: Option<(f32, f32)>,
    pub press_origin: Option<(f32, f32)>,
    pub secondary_origin: Option<(f32, f32)>,
    pub middle_origin: Option<(f32, f32)>,
    pub pressed: bool,
    pub released: bool,
    pub down: bool,
    pub secondary: bool,
    pub secondary_down: bool,
    pub secondary_released: bool,
    pub scroll: f32,
    pub shift: bool,
    pub control: bool,
    pub keys: HashSet<Key>,
    pub repeated: HashSet<Key>,
}
#[derive(Clone, Copy)]
pub enum CursorIcon {
    Grab,
    Grabbing,
    ResizeHorizontal,
    ResizeVertical,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Response {
    pub(crate) id: u64,
    pub(crate) rect: Rect,
    pub(crate) clicked: bool,
    pub(crate) changed: bool,
    pub(crate) hovered: bool,
    pub(crate) pressed: bool,
    pub(crate) focused: bool,
    pub(crate) double: bool,
    pub(crate) middle: bool,
}
impl Response {
    pub fn id(&self) -> u64 {
        self.id
    }
    pub fn rect(&self) -> Rect {
        self.rect
    }
    pub fn clicked(&self) -> bool {
        self.clicked
    }
    pub fn changed(&self) -> bool {
        self.changed
    }
    pub fn hovered(&self) -> bool {
        self.hovered
    }
    pub fn pressed(&self) -> bool {
        self.pressed
    }
    pub fn focused(&self) -> bool {
        self.focused
    }
    pub fn double_clicked(&self) -> bool {
        self.double
    }
    pub fn middle_clicked(&self) -> bool {
        self.middle
    }
}
#[derive(Clone, Default)]
pub struct Waker(Arc<Mutex<WakeState>>);
#[derive(Default)]
struct WakeState {
    pending: bool,
    waiting: Option<std::task::Waker>,
}
impl Waker {
    pub fn wake(&self) {
        let waiting = {
            let mut state = self.0.lock().unwrap();
            state.pending = true;
            state.waiting.take()
        };
        if let Some(waiting) = waiting {
            waiting.wake();
        }
    }
    pub(crate) async fn wait(&self) {
        std::future::poll_fn(|cx| {
            let mut state = self.0.lock().unwrap();
            if state.pending {
                state.pending = false;
                state.waiting = None;
                std::task::Poll::Ready(())
            } else {
                if state
                    .waiting
                    .as_ref()
                    .is_none_or(|w| !w.will_wake(cx.waker()))
                {
                    state.waiting = Some(cx.waker().clone());
                }
                std::task::Poll::Pending
            }
        })
        .await
    }
}
#[derive(Clone, Debug)]
pub(crate) enum Kind {
    Container,
    Tab,
    TabList,
    Text,
    Button,
    Input,
    Checkbox,
    Switch,
    Radio,
    Icon,
    Canvas,
    MenuItem,
    Sidebar,
    Slider,
    ValueSlider,
}
#[derive(Clone)]
pub(crate) struct Node {
    pub id: u64,
    pub kind: Kind,
    pub style: Style,
    pub text: String,
    pub description: String,
    pub label: String,
    pub value: String,
    pub idle_text: Option<String>,
    pub commit_on_enter: bool,
    pub color: Option<Color>,
    pub font_size: f32,
    pub bold: bool,
    pub mono: bool,
    pub interactive: bool,
    pub disabled: bool,
    pub invalid: bool,
    pub selected: bool,
    pub variant: ButtonVariant,
    pub icon: Option<IconName>,
    pub truncate: bool,
    pub expanded: Option<bool>,
    pub option: bool,
    pub menu_bar: bool,
    pub navigation: bool,
    pub indicator: bool,
    pub children: Vec<usize>,
    pub commands: std::rc::Rc<[crate::toolkit::paint::Command]>,
    pub overlay: Option<Place>,
    pub occlude: bool,
    pub tooltip: String,
    pub tooltip_values: Vec<(String, String, Color)>,
    pub placeholder: String,
    pub password: bool,
    pub rows: u32,
    pub modal: bool,
    pub popup: bool,
    pub close_on_click: bool,
    pub follow: bool,
    pub align_left: bool,
    pub trailing_icon: bool,
    pub reveal: f32,
    pub range: Option<(f64, f64)>,
    pub visual_range: Option<(f64, f64)>,
    pub step: f64,
    pub decimals: usize,
    pub cursor: Option<CursorIcon>,
    pub grab_wheel: bool,
}
impl Node {
    pub fn new(id: u64, kind: Kind) -> Self {
        Self {
            id,
            kind,
            style: Style::default(),
            text: String::new(),
            description: String::new(),
            label: String::new(),
            value: String::new(),
            idle_text: None,
            commit_on_enter: false,
            color: None,
            font_size: 14.,
            bold: false,
            mono: false,
            interactive: false,
            disabled: false,
            invalid: false,
            selected: false,
            variant: ButtonVariant::Outline,
            icon: None,
            truncate: false,
            expanded: None,
            option: false,
            menu_bar: false,
            navigation: false,
            indicator: false,
            children: Vec::new(),
            commands: Default::default(),
            overlay: None,
            occlude: false,
            tooltip: String::new(),
            tooltip_values: Vec::new(),
            placeholder: String::new(),
            password: false,
            rows: 1,
            modal: false,
            popup: false,
            close_on_click: false,
            follow: false,
            align_left: false,
            trailing_icon: false,
            reveal: 1.,
            range: None,
            visual_range: None,
            step: 0.,
            decimals: 6,
            cursor: None,
            grab_wheel: false,
        }
    }
}
#[derive(Clone, Copy)]
pub(crate) struct ValueSliderDrag {
    pub id: u64,
    pub start_x: f32,
    pub last_x: f32,
    pub current_value: f64,
    pub visual_min: f64,
    pub visual_max: f64,
    pub clamp_min: f64,
    pub clamp_max: f64,
    pub step: f64,
    pub decimals: usize,
    pub moved: bool,
}
#[derive(Clone, Copy)]
pub enum Place {
    At(f32, f32),
    Above(f32, f32),
    Center,
}
#[derive(Default)]
pub(crate) struct Events {
    pub clicked: HashSet<u64>,
    pub double: HashSet<u64>,
    pub middle: HashSet<u64>,
    pub changed: HashMap<u64, String>,
    pub focused: Option<u64>,
    pub hovered: Option<u64>,
    pub pressed: Option<u64>,
}
#[derive(Clone, Copy)]
pub(crate) struct Motion {
    pub from: f32,
    pub target: f32,
    pub at: Instant,
    pub used: Instant,
}
pub(crate) const STATE_CACHE_LIMIT: usize = 16_384;
pub(crate) struct State {
    pub nodes: Vec<Node>,
    pub roots: Vec<usize>,
    pub overlays: Vec<usize>,
    pub rects: HashMap<u64, Rect>,
    pub visible: HashMap<u64, bool>,
    pub virtual_keys: HashMap<u64, u64>,
    pub events: Events,
    pub root_focus: Option<gpui::FocusHandle>,
    pub input: Input,
    pub theme: Theme,
    pub themes: (Theme, Theme),
    pub appearance: Appearance,
    pub system_dark: bool,
    pub popup_started: HashMap<u64, Instant>,
    pub context_anchors: HashMap<u64, (f32, f32)>,
    pub open_popups: HashSet<u64>,
    pub popup_ancestors: HashSet<u64>,
    pub dialogs: HashSet<u64>,
    pub expanded: HashMap<u64, bool>,
    pub size: (f32, f32),
    pub waker: Waker,
    pub quit: bool,
    pub fullscreen: bool,
    pub clipboard: Option<String>,
    pub now: Instant,
    pub motions: HashMap<u64, Motion>,
    pub animating: bool,
    pub typing: bool,
    pub scrollbar_drag: Option<(u64, f32, f32)>,
    pub middle_pan: Option<(u64, f32, f32)>,
    pub start: Instant,
    pub cursor: Option<CursorIcon>,
    pub grab: Option<u64>,
    pub scrolls: HashMap<u64, gpui::ScrollHandle>,
    pub scroll_limits: HashMap<u64, f32>,
    pub scrollbar_activity: HashMap<u64, Instant>,
    pub slider_drag: Option<(u64, f64, f64, f64)>,
    pub value_slider_drag: Option<ValueSliderDrag>,
    pub pending_focus_input: Option<u64>,
    pub searches: HashMap<u64, String>,
    pub split_drag: HashMap<u64, ((f32, f32), f32)>,
    pub tooltip: Option<(u64, Instant, String, Rect)>,
}
impl State {
    pub fn new(theme: Theme) -> Self {
        Self {
            nodes: Vec::new(),
            roots: Vec::new(),
            overlays: Vec::new(),
            rects: HashMap::new(),
            visible: HashMap::new(),
            virtual_keys: HashMap::new(),
            events: Events::default(),
            input: Input::default(),
            theme,
            themes: (theme, Theme::dark()),
            appearance: Appearance::System,
            system_dark: false,
            popup_started: HashMap::new(),
            context_anchors: HashMap::new(),
            open_popups: HashSet::new(),
            popup_ancestors: HashSet::new(),
            dialogs: HashSet::new(),
            expanded: HashMap::new(),
            size: (1298., 823.),
            waker: Waker::default(),
            quit: false,
            fullscreen: false,
            clipboard: None,
            root_focus: None,
            now: Instant::now(),
            motions: HashMap::new(),
            animating: false,
            typing: false,
            scrollbar_drag: None,
            middle_pan: None,
            start: Instant::now(),
            cursor: None,
            grab: None,
            scrolls: HashMap::new(),
            scroll_limits: HashMap::new(),
            scrollbar_activity: HashMap::new(),
            slider_drag: None,
            value_slider_drag: None,
            pending_focus_input: None,
            searches: HashMap::new(),
            split_drag: HashMap::new(),
            tooltip: None,
        }
    }
    pub fn animate(&mut self, id: u64, target: f32, duration: f32) -> f32 {
        let now = self.now;
        let motion = self.motions.entry(id).or_insert(Motion {
            from: target,
            target,
            at: now,
            used: now,
        });
        motion.used = now;
        let t = if duration > 0. {
            (now.saturating_duration_since(motion.at).as_secs_f32() / duration).min(1.)
        } else {
            1.
        };
        let current = motion.from + (motion.target - motion.from) * (1. - (1. - t).powi(3));
        if motion.target != target {
            *motion = Motion {
                from: current,
                target,
                at: now,
                used: now,
            };
        }
        if duration > 0. && (current - target).abs() > 0.001 {
            self.animating = true;
            self.waker.wake();
            current
        } else {
            target
        }
    }
    pub fn keys(&mut self) {
        let focused = self.events.focused;
        if let Some(menu) = self
            .nodes
            .iter()
            .filter(|n| n.menu_bar)
            .find(|n| self.open_popups.contains(&n.id))
        {
            let menus: Vec<_> = self
                .nodes
                .iter()
                .filter(|n| n.menu_bar && !n.disabled)
                .map(|n| n.id)
                .collect();
            let i = menus.iter().position(|id| *id == menu.id).unwrap_or(0);
            let next = if self.input.keys.remove(&Key::Right) {
                Some((i + 1) % menus.len())
            } else if self.input.keys.remove(&Key::Left) {
                Some((i + menus.len() - 1) % menus.len())
            } else {
                None
            };
            if let Some(next) = next {
                self.open_popups.clear();
                self.open_popups.insert(menus[next]);
                self.events.focused = Some(menus[next]);
            }
        }
        let candidates: Vec<_> = self
            .nodes
            .iter()
            .filter(|n| matches!(n.kind, Kind::MenuItem) && !n.disabled)
            .map(|n| n.id)
            .collect();
        if !self.open_popups.is_empty() && !candidates.is_empty() {
            let index = focused.and_then(|id| candidates.iter().position(|item| *item == id));
            let next = if self.input.keys.remove(&Key::Down) {
                Some(index.map_or(0, |i| (i + 1) % candidates.len()))
            } else if self.input.keys.remove(&Key::Up) {
                Some(index.map_or(candidates.len() - 1, |i| {
                    (i + candidates.len() - 1) % candidates.len()
                }))
            } else {
                None
            };
            if let Some(i) = next {
                self.events.focused = Some(candidates[i]);
            }
        }
        if (self.input.keys.contains(&Key::Enter) || self.input.keys.contains(&Key::Space))
            && let Some(id) = self.events.focused
                && self.nodes.iter().any(|n| {
                    n.id == id
                        && !n.disabled
                        && matches!(
                            n.kind,
                            Kind::MenuItem
                                | Kind::Tab
                                | Kind::Checkbox
                                | Kind::Switch
                                | Kind::Radio
                        )
                }) {
                    self.events.clicked.insert(id);
                    self.input.keys.remove(&Key::Enter);
                    self.input.keys.remove(&Key::Space);
                }
    }
    pub fn set_slider(&mut self, x: f32) {
        if let Some((id, min, max, step)) = self.slider_drag
            && let Some(r) = self.rects.get(&id) {
                let value = min + (max - min) * ((x - r.x - 8.) / (r.w - 16.)).clamp(0., 1.) as f64;
                let value = if step > 0. {
                    min + ((value - min) / step).round() * step
                } else {
                    value
                };
                self.events
                    .changed
                    .insert(id, value.clamp(min, max).to_string());
            }
    }
    pub fn update_value_slider(&mut self, x: f32, shift: bool) {
        let Some(mut drag) = self.value_slider_drag else {
            return;
        };
        if !drag.moved {
            if (x - drag.start_x).abs() < 3.0 {
                return;
            }
            drag.moved = true;
            drag.last_x = drag.start_x;
        }
        self.cursor = Some(CursorIcon::ResizeHorizontal);
        if let Some(r) = self.rects.get(&drag.id) {
            let width = f64::from((r.w - 4.0).max(24.0));
            let span = (drag.visual_max - drag.visual_min).max(1e-9);
            let scale = if shift { 0.1 } else { 1.0 };
            drag.current_value = (drag.current_value
                + f64::from(x - drag.last_x) / width * span * scale)
                .clamp(drag.clamp_min, drag.clamp_max);
            drag.last_x = x;
            let mut value = drag.current_value;
            let eff_step = if drag.step > 0.0 {
                if shift { drag.step * 0.1 } else { drag.step }
            } else {
                0.0
            };
            if eff_step > 0.0 {
                value =
                    ((value / eff_step).round() * eff_step).clamp(drag.clamp_min, drag.clamp_max);
            }
            if value.abs() < 1e-12 {
                value = 0.0;
            }
            self.events
                .changed
                .insert(drag.id, format!("{:.*}", drag.decimals, value));
        }
        self.value_slider_drag = Some(drag);
    }
    pub fn response(&self, id: u64) -> Response {
        Response {
            id,
            rect: self.rects.get(&id).copied().unwrap_or_default(),
            clicked: self.events.clicked.contains(&id),
            changed: self.events.changed.contains_key(&id),
            hovered: self.events.hovered == Some(id)
                || self
                    .rects
                    .get(&id)
                    .is_some_and(|r| self.input.pointer.is_some_and(|p| r.contains(p))),
            pressed: self.events.pressed == Some(id) || self.grab == Some(id),
            focused: self.events.focused == Some(id),
            double: self.events.double.contains(&id),
            middle: self.events.middle.contains(&id),
        }
    }
    pub fn begin(&mut self) {
        self.typing = self.events.focused.is_some_and(|id| {
            self.nodes
                .iter()
                .any(|n| n.id == id && matches!(n.kind, Kind::Input | Kind::ValueSlider))
        });
        self.keys();
        self.popup_ancestors.clear();
        if !self.open_popups.is_empty() {
            for node in self.nodes.iter().rev() {
                if self.open_popups.contains(&node.id)
                    || node
                        .children
                        .iter()
                        .any(|&index| self.popup_ancestors.contains(&self.nodes[index].id))
                {
                    self.popup_ancestors.insert(node.id);
                }
            }
        }
        self.nodes.clear();
        self.roots.clear();
        self.overlays.clear();
        self.cursor = None;
        self.animating = false;
    }
    pub fn release_pointer(&mut self) {
        self.input.down = false;
        self.input.released = true;
        self.scrollbar_drag = None;
        self.middle_pan = None;
        self.slider_drag = None;
        if let Some(drag) = self.value_slider_drag.take()
            && !drag.moved
        {
            self.pending_focus_input = Some(drag.id);
        }
    }
    pub fn cancel_pointer(&mut self) {
        self.value_slider_drag = None;
        self.pending_focus_input = None;
        self.release_pointer();
        self.input.press_origin = None;
        self.input.middle_origin = None;
        self.split_drag.clear();
        self.grab = None;
        self.events.pressed = None;
    }
    pub fn end(&mut self) {
        if self.rects.len() > STATE_CACHE_LIMIT
            || self.visible.len() > STATE_CACHE_LIMIT
            || self.virtual_keys.len() > STATE_CACHE_LIMIT
            || self.scrolls.len() > STATE_CACHE_LIMIT
            || self.searches.len() > STATE_CACHE_LIMIT
        {
            let active: HashSet<_> = self.nodes.iter().map(|node| node.id).collect();
            self.rects.retain(|id, _| active.contains(id));
            self.visible.retain(|id, _| active.contains(id));
            self.virtual_keys.retain(|id, _| active.contains(id));
            self.scrolls.retain(|id, _| active.contains(id));
            self.scroll_limits.retain(|id, _| active.contains(id));
            self.scrollbar_activity.retain(|id, _| active.contains(id));
            self.searches.retain(|id, _| active.contains(id));
        }
        if self.expanded.len() > STATE_CACHE_LIMIT {
            self.expanded.retain(|id, _| {
                self.motions
                    .get(id)
                    .is_some_and(|motion| motion.used == self.now)
            });
        }
        if self.motions.len() > STATE_CACHE_LIMIT {
            self.motions.retain(|_, motion| motion.used == self.now);
        }
        self.events.clicked.clear();
        self.events.double.clear();
        self.events.middle.clear();
        self.events.changed.clear();
        self.input.pressed = false;
        self.input.released = false;
        self.input.secondary = false;
        self.input.secondary_released = false;
        self.input.scroll = 0.;
        self.input.keys.clear();
        self.input.repeated.clear();
        if !self.input.down {
            self.input.press_origin = None;
            self.grab = None;
            self.events.pressed = None;
            self.split_drag.clear();
        }
        if !self.input.secondary_down {
            self.input.secondary_origin = None;
        }
    }
}
