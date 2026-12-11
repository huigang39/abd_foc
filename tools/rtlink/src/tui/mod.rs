use crate::{
    DebugInterface, MemoryVariable, TransportKind,
    cli::{collect_options, explicit_jlink_probe, find_option, has_flag, parse_f64, parse_u16, parse_u32},
    ethercat::{self, Master},
    jlink::{ffi::Jlink, list_probes, symbols},
    profile::{DeviceProfile, ObjectEntry, ResolvedBinding},
    session_share::{
        ActiveSessionInfo, SessionExtras, SessionIdentity, SessionShareHost, disconnect_session,
        ensure_exclusive_access, extract_ethercat_interface, extract_ethercat_slave,
        find_ethercat_session_any, read_memory_shared, read_sdo_shared, write_memory_shared,
        write_sdo_shared,
    },
};
use crossterm::{
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, KeyModifiers,
        MouseButton, MouseEvent, MouseEventKind,
    },
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{
    Frame, Terminal,
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    symbols::Marker,
    text::{Line, Span},
    widgets::{
        Block, Borders, Cell, Paragraph, Row, Table, TableState, Tabs,
        canvas::{Canvas, Line as CanvasLine},
    },
};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    io::{self, Stdout},
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> Result<(Self, Terminal<CrosstermBackend<Stdout>>), String> {
        enable_raw_mode().map_err(|e| format!("无法启用终端 Raw 模式: {e}"))?;
        let mut stdout = io::stdout();
        if let Err(e) = execute!(stdout, EnterAlternateScreen, EnableMouseCapture) {
            let _ = disable_raw_mode();
            return Err(format!("无法切换终端缓冲区: {e}"));
        }
        let backend = CrosstermBackend::new(stdout);
        match Terminal::new(backend) {
            Ok(term) => Ok((Self, term)),
            Err(e) => {
                let _ = execute!(io::stdout(), DisableMouseCapture, LeaveAlternateScreen);
                let _ = disable_raw_mode();
                Err(format!("初始化终端界面失败: {e}"))
            }
        }
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), DisableMouseCapture, LeaveAlternateScreen);
    }
}

#[derive(Clone)]
struct WatchItem {
    entry: ObjectEntry,
    binding: Option<ResolvedBinding>,
    custom: bool,
    latest: f64,
    min_seen: f64,
    max_seen: f64,
    history: VecDeque<f64>,
    last_error: Option<String>,
}

impl WatchItem {
    fn new(entry: ObjectEntry, binding: Option<ResolvedBinding>, custom: bool) -> Self {
        Self {
            entry,
            binding,
            custom,
            latest: f64::NAN,
            min_seen: f64::INFINITY,
            max_seen: f64::NEG_INFINITY,
            history: VecDeque::with_capacity(160),
            last_error: None,
        }
    }

    fn record(&mut self, val: f64) {
        self.latest = val;
        if val.is_finite() {
            self.min_seen = self.min_seen.min(val);
            self.max_seen = self.max_seen.max(val);
            if self.history.len() >= 160 {
                self.history.pop_front();
            }
            self.history.push_back(val);
            self.last_error = None;
        }
    }

    fn binding_text(&self) -> String {
        match &self.binding {
            Some(ResolvedBinding::Memory { address, scalar, .. }) => {
                format!("0x{address:08X} ({})", scalar.label())
            }
            Some(ResolvedBinding::BusObject { index, subindex, scalar }) => {
                format!("0x{index:04X}:0x{subindex:02X} ({})", scalar.label())
            }
            None => self
                .entry
                .address
                .clone()
                .or_else(|| self.entry.symbol.clone())
                .or_else(|| self.entry.index.clone())
                .unwrap_or_else(|| "-".into()),
        }
    }

    fn formatted_latest(&self) -> String {
        if !self.latest.is_finite() {
            return "-".into();
        }
        let v = self.entry.format_value(self.latest);
        let base = match v {
            Value::Bool(b) => {
                if b {
                    "true".into()
                } else {
                    "false".into()
                }
            }
            Value::String(s) => s,
            Value::Number(n) => n.to_string(),
            _ => format!("{:.4}", self.latest),
        };
        let with_unit = match self.entry.unit.as_deref().filter(|u| !u.is_empty()) {
            Some(u) => format!("{base} {u}"),
            None => base,
        };
        if let Some(lbl) = self.entry.enum_text(self.latest) {
            format!("{with_unit} ({lbl})")
        } else {
            with_unit
        }
    }
}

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

fn rect_contains(r: Rect, col: u16, row: u16) -> bool {
    col >= r.x && col < r.x.saturating_add(r.width) && row >= r.y && row < r.y.saturating_add(r.height)
}

struct AppState {
    tab: TabKind,
    input_mode: InputMode,
    input_buf: String,
    profile_name: String,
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
    jlink: Option<Jlink>,
    share_host: Option<SessionShareHost>,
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

fn make_entry_from_spec(
    raw: &str,
    transport: Option<TransportKind>,
    symbols: &[Arc<MemoryVariable>],
) -> Result<(ObjectEntry, Option<ResolvedBinding>), String> {
    let entry = ObjectEntry::parse_adhoc(raw, transport, Some(symbols))?;
    let binding = entry.resolve_for_transport(transport, Some(symbols))?;
    Ok((entry, Some(binding)))
}

impl AppState {
    fn rebuild_symbol_filter(&mut self) {
        let q = self.symbol_query.trim().to_lowercase();
        self.filtered_symbols.clear();
        for (idx, var) in self.symbols.iter().enumerate() {
            if q.is_empty()
                || var.name.to_lowercase().contains(&q)
                || format!("0x{:08x}", var.address).contains(&q)
            {
                self.filtered_symbols.push(idx);
                if self.filtered_symbols.len() >= 2000 {
                    break;
                }
            }
        }
        if self.filtered_symbols.is_empty() {
            self.symbol_table.select(None);
        } else if self
            .symbol_table
            .selected()
            .is_none_or(|s| s >= self.filtered_symbols.len())
        {
            self.symbol_table.select(Some(0));
        }
    }

    fn refresh_discovery(&mut self) {
        self.discover_sessions = crate::session_share::list_active_sessions();
        let mut probes = if crate::jlink::capability().available {
            list_probes()
        } else {
            Vec::new()
        };
        for s in &self.discover_sessions {
            if let Some(p) = s.identity.probe
                && !probes.contains(&p)
            {
                probes.push(p);
            }
        }
        self.discover_probes = probes;
        self.discover_adapters = if ethercat::available() {
            ethercat::adapters()
                .unwrap_or_default()
                .into_iter()
                .map(|a| (a.name, a.description))
                .collect()
        } else {
            Vec::new()
        };
        if !self.discover_sessions.is_empty() && self.session_table.selected().is_none() {
            self.session_table.select(Some(0));
        } else if self.discover_sessions.is_empty() {
            self.session_table.select(None);
        }
        if !self.discover_probes.is_empty() && self.discover_table.selected().is_none() {
            self.discover_table.select(Some(0));
        } else if self.discover_probes.is_empty() {
            self.discover_table.select(None);
        }
        if !self.discover_adapters.is_empty() && self.adapter_table.selected().is_none() {
            self.adapter_table.select(Some(0));
        } else if self.discover_adapters.is_empty() {
            self.adapter_table.select(None);
        }
        self.set_status(
            format!(
                "已刷新设备: 共享会话 {} 个 | J-Link {} 个 | EtherCAT 网卡 {} 个",
                self.discover_sessions.len(),
                self.discover_probes.len(),
                self.discover_adapters.len()
            ),
            false,
        );
    }

    fn rebind_watches_for_transport(&mut self) {
        for w in &mut self.watches {
            if let Ok(b) = w.entry.resolve_for_transport(self.transport, Some(&self.symbols)) {
                w.binding = Some(b);
            }
        }
    }

    fn attach_shared_session_at(&mut self, idx: usize) {
        let Some(sess) = self.discover_sessions.get(idx).cloned() else {
            return;
        };
        self.disconnect();
        if sess.identity.transport == "ethercat" {
            self.transport = Some(TransportKind::Ethercat);
            if let Some(nic) = extract_ethercat_interface(&sess) {
                self.ethercat_interface = Some(nic);
            }
            if let Some(sl) = extract_ethercat_slave(&sess) {
                self.slave = sl;
            }
            self.shared_ethercat = Some(sess.clone());
            self.rebind_watches_for_transport();
            self.paused = self.watches.is_empty();
            self.set_status(
                format!(
                    "已接入 EtherCAT 共享会话: {} (PID {}, 从站 #{})",
                    sess.owner, sess.pid, self.slave
                ),
                false,
            );
        } else {
            self.transport = Some(TransportKind::Jlink);
            if let Some(p) = sess.identity.probe {
                self.probe = Some(p);
            }
            if !sess.identity.device.is_empty() {
                self.device = Some(sess.identity.device.clone());
            }
            if let Some(elf_str) = sess.extras.elf.as_deref()
                && self.symbols.is_empty()
                && PathBuf::from(elf_str).is_file()
                && let Ok(loaded) = symbols::load(&PathBuf::from(elf_str))
            {
                self.elf_path = Some(PathBuf::from(elf_str));
                self.symbols = loaded.variables;
                self.rebuild_symbol_filter();
            }
            self.shared_session = Some(sess.clone());
            self.rebind_watches_for_transport();
            self.paused = self.watches.is_empty();
            self.set_status(
                format!(
                    "已接入 J-Link 共享会话: {} (PID {}, {})",
                    sess.owner, sess.pid, sess.identity.device
                ),
                false,
            );
        }
    }

    fn set_status(&mut self, msg: impl Into<String>, is_err: bool) {
        self.status_msg = msg.into();
        self.status_err = is_err;
    }

    fn ensure_connected(&mut self) -> Result<(), String> {
        let needs_mem = self
            .watches
            .iter()
            .any(|w| matches!(w.binding, Some(ResolvedBinding::Memory { .. })));
        let needs_sdo = self
            .watches
            .iter()
            .any(|w| matches!(w.binding, Some(ResolvedBinding::BusObject { .. })));

        if needs_mem && self.jlink.is_none() && self.shared_session.is_none() {
            let active = crate::session_share::require_jlink_session(self.probe)?;
            self.shared_session = Some(active);
        }

        if needs_sdo && self.master.is_none() && self.shared_ethercat.is_none() {
            if let Some(active) = find_ethercat_session_any(self.ethercat_interface.as_deref())?
                && active.allow_shared_reads
            {
                if self.ethercat_interface.is_none() {
                    self.ethercat_interface = extract_ethercat_interface(&active);
                }
                if let Some(sl) = extract_ethercat_slave(&active)
                    && self.slave == 1
                {
                    self.slave = sl;
                }
                self.shared_ethercat = Some(active);
            } else {
                let nic = self
                    .ethercat_interface
                    .clone()
                    .ok_or("读取 EtherCAT SDO 需要先执行 `rtlink connect --transport ethercat --interface <网卡名>`, 或在设备发现页选择网卡")?;
                let id = SessionIdentity::ethercat(&nic, self.slave, 0);
                ensure_exclusive_access(&id)?;
                let opened = Master::open(&nic)?;
                self.ecat_share_host = SessionShareHost::start_with_extras(
                    id,
                    "rtlink tui",
                    true,
                    SessionExtras {
                        interface: Some(nic),
                        slave: Some(self.slave),
                        speed_khz: None,
                        elf: None,
                        profile: None,
                    },
                )
                .ok();
                self.master = Some(opened);
            }
        }
        Ok(())
    }

    fn disconnect(&mut self) {
        self.share_host = None;
        self.jlink = None;
        self.shared_session = None;
        self.ecat_share_host = None;
        self.shared_ethercat = None;
        self.master = None;
        self.last_ok_at = None;
        self.set_status("已断开本地连接", false);
    }

    fn poll_once(&mut self) {
        if let (Some(host), Some(jl)) = (&self.share_host, &self.jlink) {
            host.service_memory(
                |addr, len| {
                    let mut buf = vec![0u8; len];
                    jl.read(addr, &mut buf)?;
                    Ok(buf)
                },
                |addr, bytes| jl.write(addr, bytes),
            );
        }
        if let (Some(host), Some(master)) = (&self.ecat_share_host, self.master.as_mut()) {
            host.service_ethercat_master(master);
        }
        if self.paused || self.watches.is_empty() {
            return;
        }
        if let Err(err) = self.ensure_connected() {
            self.set_status(err, true);
            self.paused = true;
            return;
        }
        let mut any_ok = false;
        let mut first_err: Option<String> = None;
        for idx in 0..self.watches.len() {
            let Some(binding) = self.watches[idx].binding.clone() else {
                continue;
            };
            let read_res: Result<f64, String> = match binding {
                ResolvedBinding::Memory {
                    address,
                    scalar,
                    little_endian,
                } => {
                    let sz = scalar.size();
                    if let Some(jl) = &self.jlink {
                        let mut buf = [0u8; 8];
                        jl.read(address, &mut buf[..sz]).and_then(|()| {
                            scalar
                                .decode(&buf[..sz], little_endian)
                                .ok_or_else(|| "数值解码无效".into())
                        })
                    } else if let Some(shared) = &self.shared_session {
                        read_memory_shared(shared, address, sz as u32, None).and_then(|bytes| {
                            scalar
                                .decode(&bytes, little_endian)
                                .ok_or_else(|| "数值解码无效".into())
                        })
                    } else {
                        Err("未建立内存会话".into())
                    }
                }
                ResolvedBinding::BusObject {
                    index,
                    subindex,
                    scalar,
                } => {
                    let bytes_res = if let Some(shared) = &self.shared_ethercat {
                        read_sdo_shared(shared, self.slave, index, subindex)
                    } else if let Some(master) = &mut self.master {
                        master.sdo_read(self.slave, index, subindex)
                    } else {
                        Err("EtherCAT 未连接".into())
                    };
                    bytes_res.and_then(|bytes| {
                        if bytes.len() < scalar.size() {
                            Err("SDO 返回长度不足".into())
                        } else {
                            scalar
                                .decode(&bytes[..scalar.size()], true)
                                .ok_or_else(|| "SDO 解码无效".into())
                        }
                    })
                }
            };
            match read_res {
                Ok(raw_val) => {
                    let phys = self.watches[idx].entry.raw_to_physical(raw_val);
                    self.watches[idx].record(phys);
                    any_ok = true;
                }
                Err(e) => {
                    if first_err.is_none() {
                        first_err = Some(e.clone());
                    }
                    self.watches[idx].last_error = Some(e);
                }
            }
        }
        if any_ok {
            self.poll_count += 1;
            self.last_ok_at = Some(Instant::now());
        } else if let Some(err) = first_err {
            self.shared_session = None;
            self.shared_ethercat = None;
            self.set_status(format!("采样异常: {err}"), true);
        }
    }

    fn write_selected(&mut self, raw_input: &str) {
        let Some(sel) = self.watch_table.selected().filter(|&i| i < self.watches.len()) else {
            return;
        };
        if !self.watches[sel].entry.writable {
            self.set_status("该条目为只读项, 不可修改", true);
            return;
        }
        let physical = match self.watches[sel].entry.parse_input_value(raw_input) {
            Ok(v) => v,
            Err(e) => {
                self.set_status(e, true);
                return;
            }
        };
        if let Err(e) = self.ensure_connected() {
            self.set_status(e, true);
            return;
        }
        let Some(binding) = self.watches[sel].binding.clone() else {
            self.set_status("该条目尚未解析有效地址", true);
            return;
        };
        let raw_val = self.watches[sel].entry.physical_to_raw(physical);
        let write_res = match binding {
            ResolvedBinding::Memory {
                address,
                scalar,
                little_endian,
            } => scalar.encode_f64(raw_val, little_endian).and_then(|bytes| {
                if let Some(jl) = &self.jlink {
                    jl.write(address, &bytes)
                } else if let Some(shared) = &self.shared_session {
                    write_memory_shared(shared, "rtlink tui", address, &bytes)
                } else {
                    Err("未连接 J-Link".into())
                }
            }),
            ResolvedBinding::BusObject {
                index,
                subindex,
                scalar,
            } => scalar.encode_f64(raw_val, true).and_then(|bytes| {
                if let Some(shared) = &self.shared_ethercat {
                    write_sdo_shared(shared, "rtlink tui", self.slave, index, subindex, &bytes)
                } else if let Some(master) = &mut self.master {
                    master.sdo_write(self.slave, index, subindex, &bytes)
                } else {
                    Err("EtherCAT 未连接".into())
                }
            }),
        };
        match write_res {
            Ok(()) => {
                self.watches[sel].record(physical);
                let name = self.watches[sel].entry.display_name().to_owned();
                let txt = self.watches[sel].formatted_latest();
                self.set_status(format!("已写入 {name} = {txt}"), false);
            }
            Err(e) => self.set_status(format!("写入失败: {e}"), true),
        }
    }

    fn toggle_symbol_watch(&mut self) {
        let Some(row_idx) = self.symbol_table.selected() else {
            return;
        };
        let Some(&sym_idx) = self.filtered_symbols.get(row_idx) else {
            return;
        };
        let var = self.symbols[sym_idx].clone();
        if let Some(pos) = self
            .watches
            .iter()
            .position(|w| w.custom && w.entry.symbol.as_deref() == Some(var.name.as_str()))
        {
            self.watches.remove(pos);
            self.set_status(format!("已移除监控: {}", var.name), false);
            return;
        }
        let entry = ObjectEntry::from_symbol(&var, "ELF", true);
        let binding = ResolvedBinding::Memory {
            address: var.address,
            scalar: var.scalar,
            little_endian: var.little_endian,
        };
        self.watches.push(WatchItem::new(entry, Some(binding), true));
        if self.watch_table.selected().is_none() {
            self.watch_table.select(Some(0));
        }
        self.set_status(format!("已加入监控: {} (0x{:08X})", var.name, var.address), false);
    }
}

fn draw_ui(f: &mut Frame, app: &mut AppState) {
    let area = f.area();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Min(8),
            Constraint::Length(2),
        ])
        .split(area);

    let online = app
        .last_ok_at
        .is_some_and(|t| t.elapsed() <= Duration::from_millis(1500))
        || (app.paused && app.last_ok_at.is_some());
    let has_watch_err = !app.watches.is_empty() && app.watches.iter().any(|w| w.last_error.is_some());
    let all_watch_err = !app.watches.is_empty() && app.watches.iter().all(|w| w.last_error.is_some());
    let (state_tag, bar_bg) = if (app.status_err && !online) || all_watch_err {
        ("故障", Color::Rgb(150, 24, 32))
    } else if online && (app.status_err || has_watch_err) {
        ("警告", Color::Rgb(146, 92, 16))
    } else if online {
        ("在线", Color::Rgb(20, 96, 56))
    } else {
        ("离线", Color::Rgb(30, 36, 48))
    };
    let conn_label = if let Some(s) = &app.shared_session {
        format!("共享 J-Link {} ({})", s.identity.device, s.owner)
    } else if let Some(s) = &app.shared_ethercat {
        format!("共享 EtherCAT #{} ({})", app.slave, s.owner)
    } else if app.jlink.is_some() {
        format!(
            "J-Link {} ({})",
            app.device.as_deref().unwrap_or("-"),
            app.probe.map(|p| p.to_string()).unwrap_or_else(|| "auto".into())
        )
    } else if app.master.is_some() {
        format!(
            "EtherCAT {} #{}",
            app.ethercat_interface.as_deref().unwrap_or("-"),
            app.slave
        )
    } else if app.transport == Some(TransportKind::Ethercat)
        && let Some(nic) = &app.ethercat_interface
    {
        format!("EtherCAT {} #{}", nic, app.slave)
    } else {
        app.device
            .clone()
            .unwrap_or_else(|| "离线".into())
    };
    let prefix_txt = format!(
        " rtlink TUI [{}]   Profile: {}  |  目标: {}  |  速率: {:.1} / {:.0} Hz  |  样本: {}  ",
        state_tag,
        if app.profile_name.is_empty() { "-" } else { &app.profile_name },
        conn_label,
        if online && !app.paused { app.actual_hz } else { 0.0 },
        app.poll_hz,
        app.poll_count
    );
    let pause_btn = if app.paused { " [恢复] " } else { " [暂停] " };
    let quit_btn = " [退出] ";
    let p_x0 = crate::cli_format::display_width(&prefix_txt) as u16;
    let p_x1 = p_x0 + crate::cli_format::display_width(pause_btn) as u16;
    let q_x0 = p_x1 + 1;
    let q_x1 = q_x0 + crate::cli_format::display_width(quit_btn) as u16;
    app.hits.top_pause_range = Some((p_x0, p_x1));
    app.hits.top_quit_range = Some((q_x0, q_x1));
    let top_line = Line::from(vec![
        Span::styled(
            prefix_txt,
            Style::default().fg(Color::White).bg(bar_bg).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            pause_btn,
            Style::default().fg(Color::Black).bg(Color::Cyan).add_modifier(Modifier::BOLD),
        ),
        Span::styled(" ", Style::default().bg(bar_bg)),
        Span::styled(
            quit_btn,
            Style::default().fg(Color::White).bg(Color::Rgb(80, 40, 48)).add_modifier(Modifier::BOLD),
        ),
    ]);
    let tab_idx = match app.tab {
        TabKind::Monitor => 0,
        TabKind::Symbols => 1,
        TabKind::Discover => 2,
    };
    let tab_titles = vec![
        format!(" 1 PDO / SDO 实时监控 ({}) ", app.watches.len()),
        format!(" 2 ELF 符号 ({}) ", app.symbols.len()),
        " 3 设备发现 ".to_owned(),
    ];
    app.hits.tab_ranges.clear();
    let mut tx = 0u16;
    for (i, t) in tab_titles.iter().enumerate() {
        let w = crate::cli_format::display_width(t) as u16;
        let kind = match i {
            0 => TabKind::Monitor,
            1 => TabKind::Symbols,
            _ => TabKind::Discover,
        };
        app.hits.tab_ranges.push((tx, tx + w + 2, kind));
        tx += w + 3;
    }
    let tabs = Tabs::new(tab_titles)
    .select(tab_idx)
    .style(Style::default().fg(Color::Gray))
    .highlight_style(
        Style::default()
            .fg(Color::Cyan)
            .add_modifier(Modifier::BOLD),
    );
    let top_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Length(1)])
        .split(chunks[0]);
    f.render_widget(Paragraph::new(top_line).style(Style::default().bg(bar_bg)), top_chunks[0]);
    f.render_widget(tabs, top_chunks[1]);

    match app.tab {
        TabKind::Monitor => draw_monitor_tab(f, app, chunks[1]),
        TabKind::Symbols => draw_symbols_tab(f, app, chunks[1]),
        TabKind::Discover => draw_discover_tab(f, app, chunks[1]),
    }

    let prompt_line = match app.input_mode {
        InputMode::EditValue => Line::from(vec![
            Span::styled(" 输入新值 (Enter 写入, Esc 取消): ", Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)),
            Span::styled(&app.input_buf, Style::default().fg(Color::White)),
            Span::styled("_", Style::default().fg(Color::Cyan)),
        ]),
        InputMode::AddWatch => Line::from(vec![
            Span::styled(" 添加监控 [符号名 | 0xADDR:f32 | 0xIDX:0xSUB:u16] (Enter 确认, Esc 取消): ", Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)),
            Span::styled(&app.input_buf, Style::default().fg(Color::White)),
            Span::styled("_", Style::default().fg(Color::Cyan)),
        ]),
        InputMode::FilterSymbols => Line::from(vec![
            Span::styled(" 搜索符号 (Enter 完成, Esc 清空): ", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
            Span::styled(&app.symbol_query, Style::default().fg(Color::White)),
            Span::styled("_", Style::default().fg(Color::Cyan)),
        ]),
        InputMode::Normal => {
            let status_color = if app.status_err { Color::LightRed } else { Color::LightGreen };
            Line::from(vec![
                Span::styled(format!(" {} ", app.status_msg), Style::default().fg(status_color)),
            ])
        }
    };
    let help_text = match app.tab {
        TabKind::Monitor => " 鼠标: 点击切页/选行, 双击改值, 滚轮滚动 | 键盘: Enter/e 改值 | a 添加 | d 删除 | Space 暂停 | +/- 调频 | q 退出",
        TabKind::Symbols => " 鼠标: 点击/双击勾选监控, 滚轮滚动 | 键盘: / 搜索符号 | Space/Enter 加入或移出监控 | q 退出",
        TabKind::Discover => " 鼠标: 点击切换区域, 双击接入会话/探针/网卡 | 键盘: [/] 切区域 | Enter 选择 | b 启动EtherCAT驻留 | x 断开驻留 | r 刷新 | q 退出",
    };
    let bot_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Length(1)])
        .split(chunks[2]);
    f.render_widget(Paragraph::new(prompt_line), bot_chunks[0]);
    f.render_widget(
        Paragraph::new(help_text).style(Style::default().fg(Color::DarkGray)),
        bot_chunks[1],
    );
}

fn draw_monitor_tab(f: &mut Frame, app: &mut AppState, area: Rect) {
    let split = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(6), Constraint::Length(8)])
        .split(area);
    app.hits.session_table_rect = None;
    app.hits.probe_table_rect = None;
    app.hits.adapter_table_rect = None;
    app.hits.main_table_rect = Some(split[0]);

    let header = Row::new(vec![
        Cell::from("分组"),
        Cell::from("名称"),
        Cell::from("绑定地址"),
        Cell::from("当前值"),
        Cell::from("最大值"),
        Cell::from("最小值"),
        Cell::from("权限"),
    ])
    .style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD));

    let rows: Vec<Row> = app
        .watches
        .iter()
        .map(|w| {
            let grp = w.entry.group.as_deref().unwrap_or("-");
            let max_s = if w.max_seen.is_finite() {
                format!("{:.4}", w.max_seen)
            } else {
                "-".into()
            };
            let min_s = if w.min_seen.is_finite() {
                format!("{:.4}", w.min_seen)
            } else {
                "-".into()
            };
            let rw = if w.entry.writable { "可写" } else { "只读" };
            let val_style = if w.last_error.is_some() {
                Style::default().fg(Color::LightRed)
            } else if w.entry.writable {
                Style::default().fg(Color::LightYellow).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::White).add_modifier(Modifier::BOLD)
            };
            Row::new(vec![
                Cell::from(grp.to_owned()),
                Cell::from(w.entry.display_name().to_owned()),
                Cell::from(w.binding_text()).style(Style::default().fg(Color::DarkGray)),
                Cell::from(w.formatted_latest()).style(val_style),
                Cell::from(max_s),
                Cell::from(min_s),
                Cell::from(rw).style(if w.entry.writable {
                    Style::default().fg(Color::Green)
                } else {
                    Style::default().fg(Color::DarkGray)
                }),
            ])
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(10),
            Constraint::Percentage(24),
            Constraint::Percentage(24),
            Constraint::Percentage(20),
            Constraint::Length(12),
            Constraint::Length(12),
            Constraint::Length(6),
        ],
    )
    .header(header)
    .block(
        Block::default()
            .borders(Borders::ALL)
            .title(" PDO / SDO 实时监控与修改 (选中可写项按 Enter 修改) "),
    )
    .row_highlight_style(
        Style::default()
            .bg(Color::Rgb(38, 52, 74))
            .add_modifier(Modifier::BOLD),
    )
    .highlight_symbol("> ");
    f.render_stateful_widget(table, split[0], &mut app.watch_table);

    if let Some(sel) = app.watch_table.selected().and_then(|i| app.watches.get(i)) {
        let hist: Vec<f64> = sel.history.iter().copied().collect();
        let (y_min, y_max) = if hist.is_empty() {
            (-1.0, 1.0)
        } else {
            let mut mn = f64::INFINITY;
            let mut mx = f64::NEG_INFINITY;
            for &v in &hist {
                mn = mn.min(v);
                mx = mx.max(v);
            }
            if (mx - mn).abs() < 1e-9 {
                (mn - 1.0, mx + 1.0)
            } else {
                let pad = (mx - mn) * 0.1;
                (mn - pad, mx + pad)
            }
        };
        let range_hint = match (sel.entry.min, sel.entry.max) {
            (Some(a), Some(b)) => format!(" | 范围 [{a}, {b}]"),
            _ => String::new(),
        };
        let title = format!(
            " 趋势: {} = {}  (窗口极值 [{:.4}, {:.4}]{range_hint}) ",
            sel.entry.display_name(),
            sel.formatted_latest(),
            if sel.min_seen.is_finite() { sel.min_seen } else { 0.0 },
            if sel.max_seen.is_finite() { sel.max_seen } else { 0.0 },
        );
        let x_max = (hist.len().max(2) - 1) as f64;
        let canvas = Canvas::default()
            .block(Block::default().borders(Borders::ALL).title(title))
            .marker(Marker::Braille)
            .x_bounds([0.0, x_max])
            .y_bounds([y_min, y_max])
            .paint(move |ctx| {
                for i in 1..hist.len() {
                    ctx.draw(&CanvasLine {
                        x1: (i - 1) as f64,
                        y1: hist[i - 1],
                        x2: i as f64,
                        y2: hist[i],
                        color: Color::Cyan,
                    });
                }
            });
        f.render_widget(canvas, split[1]);
    } else {
        let empty = Paragraph::new("  暂无监控条目. 按 a 添加 0xADDR:f32 / 符号, 或通过 --profile / --elf 加载")
            .block(Block::default().borders(Borders::ALL).title(" 趋势预览 "));
        f.render_widget(empty, split[1]);
    }
}

fn draw_symbols_tab(f: &mut Frame, app: &mut AppState, area: Rect) {
    app.hits.main_table_rect = Some(area);
    let header = Row::new(vec![
        Cell::from("监控"),
        Cell::from("符号名"),
        Cell::from("内存地址"),
        Cell::from("类型"),
    ])
    .style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD));

    let rows: Vec<Row> = app
        .filtered_symbols
        .iter()
        .filter_map(|&idx| app.symbols.get(idx))
        .map(|var| {
            let watched = app
                .watches
                .iter()
                .any(|w| w.entry.symbol.as_deref() == Some(var.name.as_str()));
            Row::new(vec![
                Cell::from(if watched { "[*]" } else { "[ ]" }).style(if watched {
                    Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(Color::DarkGray)
                }),
                Cell::from(var.name.clone()),
                Cell::from(format!("0x{:08X}", var.address)).style(Style::default().fg(Color::Yellow)),
                Cell::from(var.scalar.label()),
            ])
        })
        .collect();

    let elf_name = app
        .elf_path
        .as_ref()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("未加载 ELF");
    let title = format!(
        " ELF 符号浏览器 [{elf_name}] (匹配 {} / 总计 {} | 过滤词: \"{}\") ",
        app.filtered_symbols.len(),
        app.symbols.len(),
        app.symbol_query
    );
    app.hits.session_table_rect = None;
    app.hits.probe_table_rect = None;
    app.hits.adapter_table_rect = None;
    app.hits.main_table_rect = Some(area);
    let table = Table::new(
        rows,
        [
            Constraint::Length(6),
            Constraint::Percentage(64),
            Constraint::Length(14),
            Constraint::Length(10),
        ],
    )
    .header(header)
    .block(Block::default().borders(Borders::ALL).title(title))
    .row_highlight_style(Style::default().bg(Color::Rgb(38, 52, 74)))
    .highlight_symbol("> ");
    f.render_stateful_widget(table, area, &mut app.symbol_table);
}

fn draw_discover_tab(f: &mut Frame, app: &mut AppState, area: Rect) {
    let split = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage(36),
            Constraint::Percentage(32),
            Constraint::Percentage(32),
        ])
        .split(area);
    app.hits.main_table_rect = None;
    app.hits.session_table_rect = Some(split[0]);
    app.hits.probe_table_rect = Some(split[1]);
    app.hits.adapter_table_rect = Some(split[2]);

    let sess_rows: Vec<Row> = app
        .discover_sessions
        .iter()
        .map(|s| {
            let is_attached = app
                .shared_session
                .as_ref()
                .is_some_and(|cur| cur.port == s.port)
                || app
                    .shared_ethercat
                    .as_ref()
                    .is_some_and(|cur| cur.port == s.port);
            let tr_label = if s.identity.transport == "ethercat" {
                "EtherCAT"
            } else {
                "J-Link"
            };
            let target_col = if s.identity.transport == "ethercat" {
                format!("slave #{}", extract_ethercat_slave(s).unwrap_or(1))
            } else {
                s.identity.device.clone()
            };
            let endpoint_col = if s.identity.transport == "ethercat" {
                extract_ethercat_interface(s).unwrap_or_else(|| "-".into())
            } else {
                s.identity
                    .probe
                    .map(|p| format!("S/N {p}"))
                    .unwrap_or_else(|| "auto".into())
            };
            Row::new(vec![
                Cell::from(if is_attached { "[当前]" } else { "" })
                    .style(Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)),
                Cell::from(tr_label).style(Style::default().fg(Color::Cyan)),
                Cell::from(s.owner.clone()),
                Cell::from(s.pid.to_string()),
                Cell::from(target_col),
                Cell::from(endpoint_col),
                Cell::from(if s.allow_shared_reads { "并发读写" } else { "独占运行" }),
            ])
        })
        .collect();
    let sess_border = if app.discover_focus == DiscoverFocus::Sessions {
        Style::default().fg(Color::Cyan)
    } else {
        Style::default().fg(Color::DarkGray)
    };
    let sess_table = Table::new(
        sess_rows,
        [
            Constraint::Length(8),
            Constraint::Length(10),
            Constraint::Length(16),
            Constraint::Length(8),
            Constraint::Length(16),
            Constraint::Percentage(35),
            Constraint::Min(10),
        ],
    )
    .header(
        Row::new(vec!["状态", "传输层", "持有进程", "PID", "目标/从站", "探针/网卡", "共享能力"])
            .style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
    )
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(sess_border)
            .title(" 活跃共享会话 (J-Link / EtherCAT, 双击或 Enter 接入, x 断开驻留) "),
    )
    .row_highlight_style(Style::default().bg(Color::Rgb(38, 52, 74)))
    .highlight_symbol("> ");
    f.render_stateful_widget(sess_table, split[0], &mut app.session_table);

    let probe_rows: Vec<Row> = app
        .discover_probes
        .iter()
        .map(|&serial| {
            let active = app.transport != Some(TransportKind::Ethercat) && app.probe == Some(serial);
            Row::new(vec![
                Cell::from(if active { "[当前]" } else { "" })
                    .style(Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)),
                Cell::from(serial.to_string()),
                Cell::from(app.interface.name()),
                Cell::from(format!("{} kHz", app.speed_khz)),
            ])
        })
        .collect();
    let probe_border = if app.discover_focus == DiscoverFocus::Probes {
        Style::default().fg(Color::Cyan)
    } else {
        Style::default().fg(Color::DarkGray)
    };
    let probe_table = Table::new(
        probe_rows,
        [
            Constraint::Length(8),
            Constraint::Length(18),
            Constraint::Length(10),
            Constraint::Length(14),
        ],
    )
    .header(
        Row::new(vec!["状态", "J-Link S/N", "接口", "速率"])
            .style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
    )
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(probe_border)
            .title(" USB J-Link 调试器 (双击或 Enter 选择) "),
    )
    .row_highlight_style(Style::default().bg(Color::Rgb(38, 52, 74)))
    .highlight_symbol("> ");
    f.render_stateful_widget(probe_table, split[1], &mut app.discover_table);

    let nic_rows: Vec<Row> = app
        .discover_adapters
        .iter()
        .map(|(name, desc)| {
            let active = app.transport == Some(TransportKind::Ethercat)
                && app.ethercat_interface.as_deref() == Some(name.as_str());
            Row::new(vec![
                Cell::from(if active { "[当前]" } else { "" })
                    .style(Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)),
                Cell::from(desc.clone()),
                Cell::from(name.clone()),
            ])
        })
        .collect();
    let nic_border = if app.discover_focus == DiscoverFocus::Adapters {
        Style::default().fg(Color::Cyan)
    } else {
        Style::default().fg(Color::DarkGray)
    };
    let nic_table = Table::new(
        nic_rows,
        [
            Constraint::Length(8),
            Constraint::Percentage(42),
            Constraint::Percentage(50),
        ],
    )
    .header(
        Row::new(vec!["状态", "网卡名称", "设备标识"])
            .style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
    )
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(nic_border)
            .title(" EtherCAT 网卡 (双击或 Enter 选择, 按 b 启动后台驻留共享会话) "),
    )
    .row_highlight_style(Style::default().bg(Color::Rgb(38, 52, 74)))
    .highlight_symbol("> ");
    f.render_stateful_widget(nic_table, split[2], &mut app.adapter_table);
}

pub fn run(args: &[String]) -> Result<Value, String> {
    let explicit_ecat_nic = find_option(args, "--interface")
        .filter(|s| !s.eq_ignore_ascii_case("swd") && !s.eq_ignore_ascii_case("jtag"));
    let active_jlink =
        crate::session_share::find_jlink_session(explicit_jlink_probe(args)?).ok().flatten();
    let active_ecat =
        find_ethercat_session_any(explicit_ecat_nic.as_deref()).ok().flatten();
    let profile = if let Some(explicit) = find_option(args, "--profile") {
        DeviceProfile::discover_optional(Some(&explicit))?
    } else if let Some(found) = DeviceProfile::discover_optional(None)? {
        Some(found)
    } else if let Some(prof_p) = active_jlink
        .as_ref()
        .and_then(|s| s.extras.profile.as_deref())
        .or_else(|| active_ecat.as_ref().and_then(|s| s.extras.profile.as_deref()))
    {
        DeviceProfile::discover_optional(Some(prof_p))?
    } else {
        None
    };
    let transport = if let Some(raw) = find_option(args, "--transport") {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ethercat" => Some(TransportKind::Ethercat),
            "jlink" | "j-link" => Some(TransportKind::Jlink),
            "canfd" | "can-fd" => Some(TransportKind::CanFd),
            _ => None,
        }
    } else if explicit_ecat_nic.is_some() {
        Some(TransportKind::Ethercat)
    } else if let Some(tr) = profile.as_ref().and_then(DeviceProfile::default_transport) {
        Some(tr)
    } else if active_ecat.is_some() && active_jlink.is_none() {
        Some(TransportKind::Ethercat)
    } else {
        None
    };
    let probe = explicit_jlink_probe(args)?
        .or_else(|| active_jlink.as_ref().and_then(|s| s.identity.probe))
        .or_else(|| profile.as_ref().and_then(|p| p.connection.probe));
    let device = find_option(args, "--device")
        .or_else(|| active_jlink.as_ref().map(|s| s.identity.device.clone()))
        .or_else(|| profile.as_ref().and_then(|p| p.connection.device.clone()));
    let interface = match find_option(args, "--interface") {
        Some(raw) if raw.eq_ignore_ascii_case("swd") || raw.eq_ignore_ascii_case("jtag") => {
            DebugInterface::parse(&raw)?
        }
        _ => profile
            .as_ref()
            .and_then(|p| p.connection.interface)
            .unwrap_or(DebugInterface::Swd),
    };
    let speed_khz = match find_option(args, "--speed-khz") {
        Some(raw) => parse_u32(&raw, "--speed-khz")?,
        None => profile
            .as_ref()
            .and_then(|p| p.connection.speed_khz)
            .unwrap_or(4_000),
    };
    let ethercat_interface = explicit_ecat_nic
        .or_else(|| active_ecat.as_ref().and_then(extract_ethercat_interface))
        .or_else(|| {
            profile
                .as_ref()
                .and_then(|p| p.connection.ethercat_interface.clone())
        });
    let slave = match find_option(args, "--slave") {
        Some(raw) => parse_u16(&raw, "--slave")?,
        None => active_ecat
            .as_ref()
            .and_then(extract_ethercat_slave)
            .or_else(|| profile.as_ref().and_then(|p| p.connection.slave))
            .unwrap_or(1),
    };
    let poll_hz = match find_option(args, "--hz") {
        Some(raw) => parse_f64(&raw, "--hz")?.clamp(1.0, 200.0),
        None => 20.0,
    };

    let elf_path = match &profile {
        Some(p) => p.resolved_elf(find_option(args, "--elf").as_deref()),
        None => find_option(args, "--elf").map(PathBuf::from),
    }
    .or_else(|| {
        active_jlink
            .as_ref()
            .and_then(|s| s.extras.elf.as_deref())
            .map(PathBuf::from)
    });
    let loaded_symbols = if let Some(path) = &elf_path {
        symbols::load(path)?.variables
    } else {
        Vec::new()
    };

    let mut watches = Vec::new();
    if let Some(p) = &profile {
        for mut e in p.pdo.txpdo.clone() {
            e.writable = false;
            if e.group.is_none() {
                e.group = Some("TxPDO".into());
            }
            let binding = e.resolve_for_transport(transport, Some(&loaded_symbols)).ok();
            watches.push(WatchItem::new(e, binding, false));
        }
        for mut e in p.pdo.rxpdo.clone() {
            if e.group.is_none() {
                e.group = Some("RxPDO".into());
            }
            let binding = e.resolve_for_transport(transport, Some(&loaded_symbols)).ok();
            watches.push(WatchItem::new(e, binding, false));
        }
        for mut e in p.sdo.clone() {
            if e.group.is_none() {
                e.group = Some("SDO".into());
            }
            let binding = e.resolve_for_transport(transport, Some(&loaded_symbols)).ok();
            watches.push(WatchItem::new(e, binding, false));
        }
    }
    for sym in collect_options(args, "--watch") {
        let (entry, binding) = make_entry_from_spec(&sym, transport, &loaded_symbols)?;
        watches.push(WatchItem::new(entry, binding, true));
    }
    for var_spec in collect_options(args, "--var") {
        let (entry, binding) = make_entry_from_spec(&var_spec, transport, &loaded_symbols)?;
        watches.push(WatchItem::new(entry, binding, true));
    }

    let start_paused = has_flag(args, "--paused") || watches.is_empty();
    let mut app = AppState {
        tab: if watches.is_empty() && !loaded_symbols.is_empty() {
            TabKind::Symbols
        } else if watches.is_empty() {
            TabKind::Discover
        } else {
            TabKind::Monitor
        },
        input_mode: InputMode::Normal,
        input_buf: String::new(),
        profile_name: profile.map(|p| p.name).unwrap_or_default(),
        transport,
        probe,
        device,
        interface,
        speed_khz,
        ethercat_interface,
        slave,
        elf_path,
        symbols: loaded_symbols,
        symbol_query: String::new(),
        filtered_symbols: Vec::new(),
        symbol_table: TableState::default(),
        watches,
        watch_table: TableState::default(),
        discover_probes: Vec::new(),
        discover_sessions: Vec::new(),
        discover_adapters: Vec::new(),
        discover_focus: if active_jlink.is_some() || active_ecat.is_some() {
            DiscoverFocus::Sessions
        } else if transport == Some(TransportKind::Ethercat) {
            DiscoverFocus::Adapters
        } else {
            DiscoverFocus::Probes
        },
        session_table: TableState::default(),
        discover_table: TableState::default(),
        adapter_table: TableState::default(),
        jlink: None,
        share_host: None,
        shared_session: if transport != Some(TransportKind::Ethercat) {
            active_jlink
        } else {
            None
        },
        ecat_share_host: None,
        shared_ethercat: if transport == Some(TransportKind::Ethercat) {
            active_ecat
        } else {
            None
        },
        master: None,
        paused: start_paused,
        poll_hz,
        actual_hz: 0.0,
        poll_count: 0,
        last_ok_at: None,
        status_msg: "就绪".into(),
        status_err: false,
        hits: RtlinkHitMap::default(),
        last_click: None,
        should_quit: false,
    };
    if !app.watches.is_empty() {
        app.watch_table.select(Some(0));
    }
    app.rebuild_symbol_filter();
    app.refresh_discovery();

    let (_guard, mut terminal) = TerminalGuard::enter()?;
    let mut next_poll = Instant::now();
    let mut rate_window_start = Instant::now();
    let mut rate_window_polls = 0u64;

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

        terminal
            .draw(|f| draw_ui(f, &mut app))
            .map_err(|e| format!("绘制终端界面失败: {e}"))?;

        let timeout = next_poll
            .saturating_duration_since(Instant::now())
            .min(Duration::from_millis(40));
        if !event::poll(timeout).map_err(|e| e.to_string())? {
            continue;
        }
        let ev = event::read().map_err(|e| e.to_string())?;
        if let Event::Mouse(mouse) = ev {
            handle_rtlink_mouse(&mut app, mouse);
            if app.should_quit {
                break;
            }
            continue;
        }
        let Event::Key(key) = ev else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            break;
        }

        match app.input_mode {
            InputMode::EditValue => match key.code {
                KeyCode::Esc => {
                    app.input_mode = InputMode::Normal;
                    app.input_buf.clear();
                }
                KeyCode::Enter => {
                    let val = app.input_buf.clone();
                    app.input_mode = InputMode::Normal;
                    app.input_buf.clear();
                    app.write_selected(&val);
                }
                KeyCode::Backspace => {
                    app.input_buf.pop();
                }
                KeyCode::Char(c) => {
                    app.input_buf.push(c);
                }
                _ => {}
            },
            InputMode::AddWatch => match key.code {
                KeyCode::Esc => {
                    app.input_mode = InputMode::Normal;
                    app.input_buf.clear();
                }
                KeyCode::Enter => {
                    let spec = app.input_buf.clone();
                    app.input_mode = InputMode::Normal;
                    app.input_buf.clear();
                    match make_entry_from_spec(&spec, app.transport, &app.symbols) {
                        Ok((entry, binding)) => {
                            app.watches.push(WatchItem::new(entry, binding, true));
                            app.watch_table.select(Some(app.watches.len() - 1));
                            app.paused = false;
                            app.set_status(format!("已添加监控: {spec}"), false);
                        }
                        Err(e) => app.set_status(e, true),
                    }
                }
                KeyCode::Backspace => {
                    app.input_buf.pop();
                }
                KeyCode::Char(c) => {
                    app.input_buf.push(c);
                }
                _ => {}
            },
            InputMode::FilterSymbols => match key.code {
                KeyCode::Esc => {
                    app.symbol_query.clear();
                    app.rebuild_symbol_filter();
                    app.input_mode = InputMode::Normal;
                }
                KeyCode::Enter => {
                    app.input_mode = InputMode::Normal;
                }
                KeyCode::Backspace => {
                    app.symbol_query.pop();
                    app.rebuild_symbol_filter();
                }
                KeyCode::Char(c) => {
                    app.symbol_query.push(c);
                    app.rebuild_symbol_filter();
                }
                _ => {}
            },
            InputMode::Normal => match key.code {
                KeyCode::Char('q') => break,
                KeyCode::Char('1') => app.tab = TabKind::Monitor,
                KeyCode::Char('2') => app.tab = TabKind::Symbols,
                KeyCode::Char('3') => app.tab = TabKind::Discover,
                KeyCode::Tab => {
                    app.tab = match app.tab {
                        TabKind::Monitor => TabKind::Symbols,
                        TabKind::Symbols => TabKind::Discover,
                        TabKind::Discover => TabKind::Monitor,
                    };
                }
                KeyCode::BackTab => {
                    app.tab = match app.tab {
                        TabKind::Monitor => TabKind::Discover,
                        TabKind::Symbols => TabKind::Monitor,
                        TabKind::Discover => TabKind::Symbols,
                    };
                }
                KeyCode::Char(' ') if app.tab == TabKind::Monitor => {
                    app.paused = !app.paused;
                    app.set_status(
                        if app.paused { "已暂停实时轮询" } else { "已恢复实时轮询" },
                        false,
                    );
                }
                KeyCode::Char('+') | KeyCode::Char('=') => {
                    app.poll_hz = (app.poll_hz * 1.25).round().clamp(1.0, 200.0);
                    app.set_status(format!("轮询频率设为 {:.0} Hz", app.poll_hz), false);
                }
                KeyCode::Char('-') => {
                    app.poll_hz = (app.poll_hz / 1.25).round().clamp(1.0, 200.0);
                    app.set_status(format!("轮询频率设为 {:.0} Hz", app.poll_hz), false);
                }
                KeyCode::Char('c') => {
                    if app.jlink.is_some()
                        || app.shared_session.is_some()
                        || app.shared_ethercat.is_some()
                        || app.master.is_some()
                    {
                        app.disconnect();
                        app.paused = true;
                    } else {
                        app.paused = false;
                        if let Err(e) = app.ensure_connected() {
                            app.paused = true;
                            app.set_status(e, true);
                        } else {
                            app.set_status("已连接目标设备", false);
                        }
                    }
                }
                KeyCode::Char('r') => {
                    app.refresh_discovery();
                }
                KeyCode::Char('[') | KeyCode::Left if app.tab == TabKind::Discover => {
                    app.discover_focus = match app.discover_focus {
                        DiscoverFocus::Sessions => DiscoverFocus::Adapters,
                        DiscoverFocus::Probes => DiscoverFocus::Sessions,
                        DiscoverFocus::Adapters => DiscoverFocus::Probes,
                    };
                }
                KeyCode::Char(']') | KeyCode::Right if app.tab == TabKind::Discover => {
                    app.discover_focus = match app.discover_focus {
                        DiscoverFocus::Sessions => DiscoverFocus::Probes,
                        DiscoverFocus::Probes => DiscoverFocus::Adapters,
                        DiscoverFocus::Adapters => DiscoverFocus::Sessions,
                    };
                }
                KeyCode::Char('x') | KeyCode::Delete
                    if app.tab == TabKind::Discover
                        && app.discover_focus == DiscoverFocus::Sessions =>
                {
                    if let Some(sel) = app
                        .session_table
                        .selected()
                        .and_then(|i| app.discover_sessions.get(i).cloned())
                    {
                        match disconnect_session(&sel) {
                            Ok(()) => {
                                if app.shared_session.as_ref().is_some_and(|s| s.port == sel.port) {
                                    app.shared_session = None;
                                }
                                if app.shared_ethercat.as_ref().is_some_and(|s| s.port == sel.port) {
                                    app.shared_ethercat = None;
                                }
                                app.refresh_discovery();
                                app.set_status("已断开后台驻留共享会话", false);
                            }
                            Err(e) => app.set_status(e, true),
                        }
                    }
                }
                KeyCode::Char('b') if app.tab == TabKind::Discover => {
                    let chosen_nic = if app.discover_focus == DiscoverFocus::Adapters {
                        app.adapter_table
                            .selected()
                            .and_then(|i| app.discover_adapters.get(i).map(|(n, _)| n.clone()))
                    } else {
                        None
                    }
                    .or_else(|| app.ethercat_interface.clone());
                    if let Some(nic) = chosen_nic {
                        app.disconnect();
                        let conn_args = vec![
                            "--interface".to_owned(),
                            nic.clone(),
                            "--slave".to_owned(),
                            app.slave.to_string(),
                        ];
                        match crate::cli::ethercat_cli::run_connect(&conn_args) {
                            Ok(_) => {
                                app.transport = Some(TransportKind::Ethercat);
                                app.ethercat_interface = Some(nic.clone());
                                app.refresh_discovery();
                                if let Ok(Some(active)) = find_ethercat_session_any(Some(&nic)) {
                                    app.shared_ethercat = Some(active);
                                    app.rebind_watches_for_transport();
                                }
                                app.set_status(
                                    format!("已启动并接入 EtherCAT 驻留共享会话: {nic} #{}", app.slave),
                                    false,
                                );
                            }
                            Err(e) => app.set_status(format!("启动 EtherCAT 驻留会话失败: {e}"), true),
                        }
                    } else {
                        app.set_status("请先在下方 EtherCAT 网卡列表中选择一个网卡", true);
                    }
                }
                KeyCode::Char('a') if app.tab == TabKind::Monitor => {
                    app.input_buf.clear();
                    app.input_mode = InputMode::AddWatch;
                }
                KeyCode::Char('d') | KeyCode::Delete if app.tab == TabKind::Monitor => {
                    if let Some(sel) = app.watch_table.selected().filter(|&i| i < app.watches.len()) {
                        if app.watches[sel].custom {
                            let removed = app.watches.remove(sel);
                            if app.watches.is_empty() {
                                app.watch_table.select(None);
                            } else {
                                app.watch_table.select(Some(sel.min(app.watches.len() - 1)));
                            }
                            app.set_status(
                                format!("已移除监控: {}", removed.entry.display_name()),
                                false,
                            );
                        } else {
                            app.set_status("Profile 内置条目不可删除", true);
                        }
                    }
                }
                KeyCode::Enter | KeyCode::Char('e') if app.tab == TabKind::Monitor => {
                    if let Some(sel) = app.watch_table.selected().and_then(|i| app.watches.get(i)) {
                        if !sel.entry.writable {
                            app.set_status("该条目为只读项", true);
                        } else if sel.entry.data_type.eq_ignore_ascii_case("bool") {
                            let next = if sel.latest != 0.0 && sel.latest.is_finite() {
                                "0"
                            } else {
                                "1"
                            };
                            app.write_selected(next);
                        } else {
                            app.input_buf = if sel.latest.is_finite() {
                                format!("{}", (sel.latest * 1e6).round() / 1e6)
                            } else {
                                String::new()
                            };
                            app.input_mode = InputMode::EditValue;
                        }
                    }
                }
                KeyCode::Char('/') if app.tab == TabKind::Symbols => {
                    app.input_mode = InputMode::FilterSymbols;
                }
                KeyCode::Enter | KeyCode::Char(' ') if app.tab == TabKind::Symbols => {
                    app.toggle_symbol_watch();
                }
                KeyCode::Enter if app.tab == TabKind::Discover => match app.discover_focus {
                    DiscoverFocus::Sessions => {
                        if let Some(idx) = app.session_table.selected() {
                            app.attach_shared_session_at(idx);
                        }
                    }
                    DiscoverFocus::Probes => {
                        if let Some(sel) = app
                            .discover_table
                            .selected()
                            .and_then(|i| app.discover_probes.get(i).copied())
                        {
                            app.disconnect();
                            app.transport = Some(TransportKind::Jlink);
                            app.probe = Some(sel);
                            app.rebind_watches_for_transport();
                            app.set_status(format!("已选择 J-Link 调试器 S/N {sel}"), false);
                        }
                    }
                    DiscoverFocus::Adapters => {
                        if let Some((nic, desc)) = app
                            .adapter_table
                            .selected()
                            .and_then(|i| app.discover_adapters.get(i).cloned())
                        {
                            app.disconnect();
                            app.transport = Some(TransportKind::Ethercat);
                            app.ethercat_interface = Some(nic.clone());
                            if let Ok(Some(active)) = find_ethercat_session_any(Some(&nic)) {
                                app.shared_ethercat = Some(active);
                            }
                            app.rebind_watches_for_transport();
                            app.set_status(
                                format!("已选择 EtherCAT 网卡: {desc} ({nic}), 按 b 可启动后台驻留会话"),
                                false,
                            );
                        }
                    }
                },
                KeyCode::Up | KeyCode::Char('k') => match app.tab {
                    TabKind::Monitor if !app.watches.is_empty() => {
                        let i = app.watch_table.selected().unwrap_or(0).saturating_sub(1);
                        app.watch_table.select(Some(i));
                    }
                    TabKind::Symbols if !app.filtered_symbols.is_empty() => {
                        let i = app.symbol_table.selected().unwrap_or(0).saturating_sub(1);
                        app.symbol_table.select(Some(i));
                    }
                    TabKind::Discover => match app.discover_focus {
                        DiscoverFocus::Sessions if !app.discover_sessions.is_empty() => {
                            let i = app.session_table.selected().unwrap_or(0).saturating_sub(1);
                            app.session_table.select(Some(i));
                        }
                        DiscoverFocus::Probes if !app.discover_probes.is_empty() => {
                            let i = app.discover_table.selected().unwrap_or(0).saturating_sub(1);
                            app.discover_table.select(Some(i));
                        }
                        DiscoverFocus::Adapters if !app.discover_adapters.is_empty() => {
                            let i = app.adapter_table.selected().unwrap_or(0).saturating_sub(1);
                            app.adapter_table.select(Some(i));
                        }
                        _ => {}
                    },
                    _ => {}
                },
                KeyCode::Down | KeyCode::Char('j') => match app.tab {
                    TabKind::Monitor if !app.watches.is_empty() => {
                        let i = (app.watch_table.selected().unwrap_or(0) + 1)
                            .min(app.watches.len() - 1);
                        app.watch_table.select(Some(i));
                    }
                    TabKind::Symbols if !app.filtered_symbols.is_empty() => {
                        let i = (app.symbol_table.selected().unwrap_or(0) + 1)
                            .min(app.filtered_symbols.len() - 1);
                        app.symbol_table.select(Some(i));
                    }
                    TabKind::Discover => match app.discover_focus {
                        DiscoverFocus::Sessions if !app.discover_sessions.is_empty() => {
                            let i = (app.session_table.selected().unwrap_or(0) + 1)
                                .min(app.discover_sessions.len() - 1);
                            app.session_table.select(Some(i));
                        }
                        DiscoverFocus::Probes if !app.discover_probes.is_empty() => {
                            let i = (app.discover_table.selected().unwrap_or(0) + 1)
                                .min(app.discover_probes.len() - 1);
                            app.discover_table.select(Some(i));
                        }
                        DiscoverFocus::Adapters if !app.discover_adapters.is_empty() => {
                            let i = (app.adapter_table.selected().unwrap_or(0) + 1)
                                .min(app.discover_adapters.len() - 1);
                            app.adapter_table.select(Some(i));
                        }
                        _ => {}
                    },
                    _ => {}
                },
                KeyCode::PageUp if app.tab == TabKind::Symbols && !app.filtered_symbols.is_empty() => {
                    let i = app.symbol_table.selected().unwrap_or(0).saturating_sub(20);
                    app.symbol_table.select(Some(i));
                }
                KeyCode::PageDown if app.tab == TabKind::Symbols && !app.filtered_symbols.is_empty() => {
                    let i = (app.symbol_table.selected().unwrap_or(0) + 20)
                        .min(app.filtered_symbols.len() - 1);
                    app.symbol_table.select(Some(i));
                }
                _ => {}
            },
        }
    }

    app.disconnect();
    Ok(json!({
        "status": "tui_closed",
        "polls": app.poll_count,
        "watches": app.watches.len()
    }))
}

fn handle_rtlink_mouse(app: &mut AppState, mouse: MouseEvent) {
    if app.input_mode != InputMode::Normal {
        return;
    }
    let col = mouse.column;
    let row = mouse.row;
    match mouse.kind {
        MouseEventKind::ScrollUp => match app.tab {
            TabKind::Monitor if !app.watches.is_empty() => {
                let i = app.watch_table.selected().unwrap_or(0).saturating_sub(1);
                app.watch_table.select(Some(i));
            }
            TabKind::Symbols if !app.filtered_symbols.is_empty() => {
                let i = app.symbol_table.selected().unwrap_or(0).saturating_sub(3);
                app.symbol_table.select(Some(i));
            }
            TabKind::Discover => {
                if app.hits.session_table_rect.is_some_and(|r| rect_contains(r, col, row))
                    && !app.discover_sessions.is_empty()
                {
                    app.discover_focus = DiscoverFocus::Sessions;
                    let i = app.session_table.selected().unwrap_or(0).saturating_sub(1);
                    app.session_table.select(Some(i));
                } else if app.hits.adapter_table_rect.is_some_and(|r| rect_contains(r, col, row))
                    && !app.discover_adapters.is_empty()
                {
                    app.discover_focus = DiscoverFocus::Adapters;
                    let i = app.adapter_table.selected().unwrap_or(0).saturating_sub(1);
                    app.adapter_table.select(Some(i));
                } else if !app.discover_probes.is_empty() {
                    app.discover_focus = DiscoverFocus::Probes;
                    let i = app.discover_table.selected().unwrap_or(0).saturating_sub(1);
                    app.discover_table.select(Some(i));
                }
            }
            _ => {}
        },
        MouseEventKind::ScrollDown => match app.tab {
            TabKind::Monitor if !app.watches.is_empty() => {
                let i = (app.watch_table.selected().unwrap_or(0) + 1).min(app.watches.len() - 1);
                app.watch_table.select(Some(i));
            }
            TabKind::Symbols if !app.filtered_symbols.is_empty() => {
                let i = (app.symbol_table.selected().unwrap_or(0) + 3)
                    .min(app.filtered_symbols.len() - 1);
                app.symbol_table.select(Some(i));
            }
            TabKind::Discover => {
                if app.hits.session_table_rect.is_some_and(|r| rect_contains(r, col, row))
                    && !app.discover_sessions.is_empty()
                {
                    app.discover_focus = DiscoverFocus::Sessions;
                    let i = (app.session_table.selected().unwrap_or(0) + 1)
                        .min(app.discover_sessions.len() - 1);
                    app.session_table.select(Some(i));
                } else if app.hits.adapter_table_rect.is_some_and(|r| rect_contains(r, col, row))
                    && !app.discover_adapters.is_empty()
                {
                    app.discover_focus = DiscoverFocus::Adapters;
                    let i = (app.adapter_table.selected().unwrap_or(0) + 1)
                        .min(app.discover_adapters.len() - 1);
                    app.adapter_table.select(Some(i));
                } else if !app.discover_probes.is_empty() {
                    app.discover_focus = DiscoverFocus::Probes;
                    let i = (app.discover_table.selected().unwrap_or(0) + 1)
                        .min(app.discover_probes.len() - 1);
                    app.discover_table.select(Some(i));
                }
            }
            _ => {}
        },
        MouseEventKind::Down(MouseButton::Left) => {
            let is_double = app.last_click.is_some_and(|(t, lc, lr)| {
                t.elapsed() <= Duration::from_millis(380) && lc.abs_diff(col) <= 2 && lr == row
            });
            app.last_click = Some((Instant::now(), col, row));

            if row == 0 {
                if let Some((x0, x1)) = app.hits.top_pause_range
                    && col >= x0
                    && col < x1
                {
                    app.paused = !app.paused;
                    app.set_status(
                        if app.paused { "已暂停实时轮询" } else { "已恢复实时轮询" },
                        false,
                    );
                    return;
                }
                if let Some((x0, x1)) = app.hits.top_quit_range
                    && col >= x0
                    && col < x1
                {
                    app.should_quit = true;
                    return;
                }
            }
            if row == 1 {
                for &(x0, x1, kind) in &app.hits.tab_ranges {
                    if col >= x0 && col < x1 {
                        app.tab = kind;
                        return;
                    }
                }
            }
            if app.tab == TabKind::Discover {
                if let Some(tbl) = app.hits.session_table_rect
                    && rect_contains(tbl, col, row)
                {
                    app.discover_focus = DiscoverFocus::Sessions;
                    let data_y = tbl.y.saturating_add(2);
                    if row >= data_y && row < tbl.y + tbl.height.saturating_sub(1) {
                        let idx = app.session_table.offset() + (row - data_y) as usize;
                        if idx < app.discover_sessions.len() {
                            app.session_table.select(Some(idx));
                            if is_double {
                                app.attach_shared_session_at(idx);
                            }
                        }
                    }
                    return;
                }
                if let Some(tbl) = app.hits.probe_table_rect
                    && rect_contains(tbl, col, row)
                {
                    app.discover_focus = DiscoverFocus::Probes;
                    let data_y = tbl.y.saturating_add(2);
                    if row >= data_y && row < tbl.y + tbl.height.saturating_sub(1) {
                        let idx = app.discover_table.offset() + (row - data_y) as usize;
                        if idx < app.discover_probes.len() {
                            app.discover_table.select(Some(idx));
                            if is_double {
                                let sel = app.discover_probes[idx];
                                app.disconnect();
                                app.transport = Some(TransportKind::Jlink);
                                app.probe = Some(sel);
                                app.rebind_watches_for_transport();
                                app.set_status(format!("已选择 J-Link 调试器 S/N {sel}"), false);
                            }
                        }
                    }
                    return;
                }
                if let Some(tbl) = app.hits.adapter_table_rect
                    && rect_contains(tbl, col, row)
                {
                    app.discover_focus = DiscoverFocus::Adapters;
                    let data_y = tbl.y.saturating_add(2);
                    if row >= data_y && row < tbl.y + tbl.height.saturating_sub(1) {
                        let idx = app.adapter_table.offset() + (row - data_y) as usize;
                        if idx < app.discover_adapters.len() {
                            app.adapter_table.select(Some(idx));
                            if is_double {
                                let (nic, desc) = app.discover_adapters[idx].clone();
                                app.disconnect();
                                app.transport = Some(TransportKind::Ethercat);
                                app.ethercat_interface = Some(nic.clone());
                                if let Ok(Some(active)) = find_ethercat_session_any(Some(&nic)) {
                                    app.shared_ethercat = Some(active);
                                }
                                app.rebind_watches_for_transport();
                                app.set_status(
                                    format!("已选择 EtherCAT 网卡: {desc} ({nic}), 按 b 可启动后台驻留会话"),
                                    false,
                                );
                            }
                        }
                    }
                    return;
                }
            }
            if let Some(tbl) = app.hits.main_table_rect
                && rect_contains(tbl, col, row)
            {
                let data_y = tbl.y.saturating_add(2);
                if row >= data_y && row < tbl.y + tbl.height.saturating_sub(1) {
                    let rel_row = (row - data_y) as usize;
                    match app.tab {
                        TabKind::Monitor if !app.watches.is_empty() => {
                            let idx = app.watch_table.offset() + rel_row;
                            if idx < app.watches.len() {
                                app.watch_table.select(Some(idx));
                                if is_double {
                                    let sel = &app.watches[idx];
                                    if !sel.entry.writable {
                                        app.set_status("该条目为只读项", true);
                                    } else if sel.entry.data_type.eq_ignore_ascii_case("bool") {
                                        let next = if sel.latest != 0.0 && sel.latest.is_finite() {
                                            "0"
                                        } else {
                                            "1"
                                        };
                                        app.write_selected(next);
                                    } else {
                                        app.input_buf = if sel.latest.is_finite() {
                                            format!("{}", (sel.latest * 1e6).round() / 1e6)
                                        } else {
                                            String::new()
                                        };
                                        app.input_mode = InputMode::EditValue;
                                    }
                                }
                            }
                        }
                        TabKind::Symbols if !app.filtered_symbols.is_empty() => {
                            let idx = app.symbol_table.offset() + rel_row;
                            if idx < app.filtered_symbols.len() {
                                app.symbol_table.select(Some(idx));
                                if is_double || col < tbl.x + 10 {
                                    app.toggle_symbol_watch();
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        _ => {}
    }
}
