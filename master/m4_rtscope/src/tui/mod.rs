mod axis;
mod chart;
mod controls;
mod keyboard;
mod mouse;
mod screen;
mod sidebar;
mod state;
#[cfg(test)]
mod tests;

use crate::terminal_ui::{Help, TerminalGuard, footer};
use crate::{
    controls::ControlLink,
    input::{HubState, LiveConfig},
};
use axis::*;
use chart::draw_panels;
use crossterm::event::{
    self, Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use keyboard::handle_key;
use mouse::handle_scope_mouse;
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    symbols::Marker,
    text::{Line, Span},
    widgets::{
        Block, Borders, Cell, Paragraph, Row, Table, TableState, Tabs,
        canvas::{Canvas, Line as CanvasLine},
    },
};
use rt_shared::sample_pyramid::PyramidRing;
use rt_shared::terminal::format::display_width as cell_width;
use screen::draw_scope_ui;
use serde_json::{Value, json};
use sidebar::draw_sidebar;
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

type Snapshot = (Arc<[String]>, PyramidRing);

const SERIES_COLORS: &[Color] = &[
    Color::LightRed,
    Color::LightGreen,
    Color::LightYellow,
    Color::Cyan,
    Color::LightMagenta,
    Color::LightBlue,
    Color::Yellow,
    Color::Green,
];

struct ScopePanel {
    title: String,
    channels: Vec<String>,
    hidden: HashSet<String>,
}

struct ScopePage {
    name: String,
    panels: Vec<ScopePanel>,
    active_panel: usize,
    next_panel_seq: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SideTab {
    Stats,
    Control,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TopAction {
    NewPage,
    NewPanel,
    Pause,
    Follow,
    Clear,
    ToggleSide,
    Quit,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PageBarAction {
    SelectPage(usize),
    ClosePage(usize),
    ScrollLeft,
    ScrollRight,
}

#[derive(Default)]
struct ScopeUiHits {
    top_buttons: Vec<(u16, u16, TopAction)>,
    page_buttons: Vec<(u16, u16, PageBarAction)>,
    panel_rects: Vec<(Rect, Rect)>,
    panel_close_rects: Vec<(Rect, usize)>,
    empty_add_panel_rect: Option<Rect>,
    side_tabs_rect: Option<Rect>,
    side_tab_split_x: u16,
    stats_table_rect: Option<Rect>,
    control_table_rect: Option<Rect>,
}

struct ChannelStats {
    name: String,
    color: Color,
    hidden: bool,
    latest: f64,
    mean: f64,
    max: f64,
    min: f64,
    rms: f64,
}

struct ScopeTuiApp {
    zh: bool,
    title: String,
    hub: Arc<Mutex<HubState>>,
    link: ControlLink,
    pages: Vec<ScopePage>,
    active_page: usize,
    next_page_seq: usize,
    page_scroll: usize,
    follow_active_page: bool,
    auto_populated: bool,
    window_s: f64,
    follow: bool,
    paused: bool,
    pan_end_s: Option<f64>,
    ring: PyramidRing,
    channels_cache: Arc<[String]>,
    synced_ingested: u64,
    synced_revision: u64,
    synced_clear_seq: u64,
    frozen_snapshot: Option<Snapshot>,
    sidebar_open: bool,
    side_tab: SideTab,
    controls: Vec<Value>,
    control_table: TableState,
    stats_table: TableState,
    editing_control: bool,
    edit_buf: String,
    last_ingested: u64,
    rate_base_idx: u64,
    rate_check_at: Instant,
    last_data_at: Option<Instant>,
    measured_hz: f64,
    status_msg: String,
    status_err: bool,
    should_quit: bool,
    hits: ScopeUiHits,
    drag_pan: Option<(u16, f64, u16)>,
    drag_slider: Option<usize>,
    last_click: Option<(Instant, u16, u16)>,
}

fn fmt_val(v: f64) -> String {
    if !v.is_finite() {
        return "-".into();
    }
    let clean = if v.abs() < 1e-12 { 0.0 } else { v };
    let a = clean.abs();
    if a >= 1000.0 {
        format!("{clean:.1}")
    } else if a >= 10.0 {
        format!("{clean:.2}")
    } else {
        format!("{clean:.3}")
    }
}

pub(crate) fn run_tui(config: LiveConfig, input: Option<PathBuf>) -> Result<Value, String> {
    let zh = crate::is_zh();
    let max_pts = config.max_points.max(100);
    let hub = Arc::new(Mutex::new(HubState::history(max_pts, config.rate_hz)));

    if let Some(input_path) = &input {
        let mut guard = hub.lock().map_err(|_| {
            crate::tr(
                "Internal sample buffer state error; please restart",
                "采样缓冲区内部状态异常, 请重启后重试",
            )
            .to_owned()
        })?;
        guard.load_file(input_path)?;
    }
    let static_ingested = if input.is_some()
        && !config.sources.demo
        && config.sources.tail.is_none()
        && config.sources.udp.is_none()
        && !config.sources.stdin
    {
        hub.lock().map(|g| g.total_ingested).unwrap_or(0)
    } else {
        0
    };

    let _readers = config.sources.start(&hub)?;
    let init_panels: Vec<ScopePanel> = if config.panels.is_empty() {
        vec![ScopePanel {
            title: if zh {
                "子示波器 1".into()
            } else {
                "Panel 1".into()
            },
            channels: Vec::new(),
            hidden: HashSet::new(),
        }]
    } else {
        config
            .panels
            .iter()
            .enumerate()
            .map(|(i, chs)| ScopePanel {
                title: if zh {
                    format!("子示波器 {}", i + 1)
                } else {
                    format!("Panel {}", i + 1)
                },
                channels: chs.clone(),
                hidden: HashSet::new(),
            })
            .collect()
    };
    let has_explicit_panels = !config.panels.is_empty();
    let next_panel_seq = init_panels.len() + 1;
    let init_page = ScopePage {
        name: if zh {
            "示波器 1".into()
        } else {
            "Scope 1".into()
        },
        panels: init_panels,
        active_panel: 0,
        next_panel_seq,
    };
    let has_controls = !config.controls.is_empty();

    let mut app = ScopeTuiApp {
        zh,
        title: config.title,
        hub: Arc::clone(&hub),
        link: config.link,
        pages: vec![init_page],
        active_page: 0,
        next_page_seq: 2,
        page_scroll: 0,
        follow_active_page: true,
        auto_populated: has_explicit_panels,
        window_s: config.window_s.max(0.05),
        follow: true,
        paused: false,
        pan_end_s: None,
        ring: PyramidRing::new(max_pts, false),
        channels_cache: Arc::from([]),
        synced_ingested: 0,
        synced_revision: 0,
        synced_clear_seq: 0,
        frozen_snapshot: None,
        sidebar_open: true,
        side_tab: if has_controls {
            SideTab::Control
        } else {
            SideTab::Stats
        },
        controls: config.controls,
        control_table: TableState::default(),
        stats_table: TableState::default(),
        editing_control: false,
        edit_buf: String::new(),
        last_ingested: static_ingested,
        rate_base_idx: static_ingested,
        rate_check_at: Instant::now(),
        last_data_at: if config.sources.demo {
            Some(Instant::now())
        } else {
            None
        },
        measured_hz: if config.sources.demo { 200.0 } else { 0.0 },
        status_msg: if zh { "就绪".into() } else { "Ready".into() },
        status_err: false,
        should_quit: false,
        hits: ScopeUiHits::default(),
        drag_pan: None,
        drag_slider: None,
        last_click: None,
    };
    if !app.controls.is_empty() {
        app.control_table.select(Some(0));
    }

    let (_guard, mut terminal) = TerminalGuard::enter()?;
    let mut help = Help::default();

    loop {
        if app.should_quit {
            break;
        }
        app.refresh_measured_rate();

        terminal
            .draw(|f| {
                let shortcuts: [(&str, &str); 9] = [
                    (
                        "Space",
                        app.tr(
                            "Pause waveform or toggle selected switch",
                            "暂停波形或切换选中的控制开关",
                        ),
                    ),
                    (
                        "+ / - / f",
                        app.tr("Zoom time window or follow latest", "缩放时间窗或恢复跟随"),
                    ),
                    (
                        "s / Tab",
                        app.tr(
                            "Toggle sidebar or switch Stats / Controls",
                            "显示侧栏或切换统计与控制",
                        ),
                    ),
                    (
                        "t / w",
                        app.tr("New or close scope page", "新建或关闭示波器页"),
                    ),
                    (", / .", app.tr("Switch scope pages", "切换示波器页")),
                    ("n / x", app.tr("Add or close sub-panel", "新增或关闭子窗")),
                    (
                        "[ / ]",
                        app.tr("Select prev / next sub-panel", "选中前后子窗"),
                    ),
                    (
                        "Enter",
                        app.tr("Edit selected control value", "编辑选中的控制值"),
                    ),
                    ("c", app.tr("Clear buffer", "清空数据")),
                ];
                draw_scope_ui(f, &mut app);
                help.draw(f, "rtscope", &shortcuts);
            })
            .map_err(|e| {
                crate::tr_format!(
                    "Failed to render terminal waveform UI: {e}",
                    "绘制终端波形失败: {e}"
                )
            })?;

        if !event::poll(Duration::from_millis(33)).map_err(|e| e.to_string())? {
            continue;
        }
        match event::read().map_err(|e| e.to_string())? {
            Event::Mouse(mouse) => {
                if help.open {
                    continue;
                }
                handle_scope_mouse(&mut app, mouse);
                continue;
            }
            Event::Key(key) => handle_key(&mut app, key, &mut help),
            _ => {}
        }
    }

    let total_rows = hub.lock().map(|g| g.buffer.len()).unwrap_or(0);
    Ok(json!({
        "status": "tui_closed",
        "bufferedRows": total_rows
    }))
}
