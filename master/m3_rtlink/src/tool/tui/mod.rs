mod connection;
mod discovery;
mod input;
mod monitor;
mod render;
mod startup;
mod state;
mod watch;
use crate::tool::{
    DebugInterface, MemoryVariable, TransportKind,
    cli::{
        collect_options, explicit_jlink_probe, find_option, has_flag, parse_f64, parse_u16,
        parse_u32,
    },
    ethercat::{self, Master},
    jlink::{list_probes, symbols},
    profile::{DeviceProfile, ObjectEntry, ResolvedBinding},
    session_share::{
        ActiveSessionInfo, MemoryReadSpan, SessionExtras, SessionIdentity, SessionShareHost,
        disconnect_session, ensure_exclusive_access, extract_ethercat_interface,
        extract_ethercat_slave, find_ethercat_session_any, read_memory_batch_shared,
        read_sdo_shared, write_memory_shared, write_sdo_shared,
    },
};
use crossterm::event;
use input::handle_event;
use ratatui::{layout::Rect, widgets::TableState};
use render::draw_ui;
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use watch::{WatchItem, make_entry_from_spec};

use crate::tool::terminal_ui::{Help, TerminalGuard};
#[derive(Clone, Copy, PartialEq, Eq)]
enum TabKind {
    Monitor,
    Symbols,
    Discover,
}

#[derive(Clone, PartialEq, Eq)]
enum InputMode {
    Normal,
    EditValue,
    AddWatch,
    FilterSymbols,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DiscoverFocus {
    Sessions,
    Probes,
    Adapters,
}

#[derive(Default)]
struct RtlinkHitMap {
    tab_ranges: Vec<(u16, u16, TabKind)>,
    top_pause_range: Option<(u16, u16)>,
    top_quit_range: Option<(u16, u16)>,
    main_table_rect: Option<Rect>,
    session_table_rect: Option<Rect>,
    probe_table_rect: Option<Rect>,
    adapter_table_rect: Option<Rect>,
}

struct AppState {
    tab: TabKind,
    input_mode: InputMode,
    input_buf: String,
    profile_name: String,
    mailbox_base: Option<u32>,
    transport: Option<TransportKind>,
    probe: Option<u32>,
    device: Option<String>,
    interface: DebugInterface,
    speed_khz: u32,
    ethercat_interface: Option<String>,
    slave: u16,
    elf_path: Option<PathBuf>,
    symbols: Vec<Arc<MemoryVariable>>,
    symbol_query: String,
    filtered_symbols: Vec<usize>,
    symbol_table: TableState,
    watches: Vec<WatchItem>,
    watch_table: TableState,
    discover_probes: Vec<u32>,
    discover_sessions: Vec<ActiveSessionInfo>,
    discover_adapters: Vec<(String, String)>,
    discover_focus: DiscoverFocus,
    session_table: TableState,
    discover_table: TableState,
    adapter_table: TableState,
    shared_session: Option<ActiveSessionInfo>,
    ecat_share_host: Option<SessionShareHost>,
    shared_ethercat: Option<ActiveSessionInfo>,
    master: Option<Master>,
    paused: bool,
    poll_hz: f64,
    actual_hz: f64,
    poll_count: u64,
    last_ok_at: Option<Instant>,
    status_msg: String,
    status_err: bool,
    hits: RtlinkHitMap,
    last_click: Option<(Instant, u16, u16)>,
    should_quit: bool,
}

pub fn run(args: &[String]) -> Result<Value, String> {
    TerminalGuard::check()?;
    let mut app = startup::initialize(args)?;
    let (_guard, mut terminal) = TerminalGuard::enter()?;
    let mut help = Help::default();
    let mut next_poll = Instant::now();
    let mut rate_window_start = Instant::now();
    let mut rate_window_polls = 0u64;
    let mut next_draw = Instant::now();

    loop {
        let now = Instant::now();
        if now >= next_poll {
            let before = app.poll_count;
            app.poll_once();
            if app.poll_count > before {
                rate_window_polls += app.poll_count - before;
            }
            let elapsed = now.duration_since(rate_window_start).as_secs_f64();
            if elapsed >= 0.5 {
                app.actual_hz = rate_window_polls as f64 / elapsed;
                rate_window_start = now;
                rate_window_polls = 0;
            }
            let period = Duration::from_secs_f64(1.0 / app.poll_hz.max(1.0));
            next_poll = Instant::now() + period;
        }

        if Instant::now() >= next_draw {
            terminal
                .draw(|f| {
                    draw_ui(f, &mut app);
                    help.draw(
                        f,
                        "rtlink",
                        &[
                            ("1 / 2 / 3", "监控, 符号, 发现"),
                            ("Enter / e", "编辑选中项或选择设备"),
                            ("a / d", "添加或删除监控项"),
                            ("Space", "暂停监控或切换符号监控"),
                            ("+ / -", "调节采样频率"),
                            ("/", "搜索符号"),
                            ("← → / r", "切换设备分组或刷新"),
                            ("b / x", "启动或断开 EtherCAT 驻留"),
                        ],
                    );
                })
                .map_err(|e| format!("绘制终端界面失败: {e}"))?;
            next_draw = Instant::now() + Duration::from_millis(33);
        }
        let timeout = next_poll
            .min(next_draw)
            .saturating_duration_since(Instant::now());
        if !event::poll(timeout).map_err(|e| e.to_string())? {
            continue;
        }
        let ev = event::read().map_err(|e| e.to_string())?;
        next_draw = Instant::now();
        handle_event(&mut app, &mut help, ev);
        if app.should_quit {
            break;
        }
    }

    app.disconnect();
    Ok(json!({
        "status": "tui_closed",
        "polls": app.poll_count,
        "watches": app.watches.len()
    }))
}
