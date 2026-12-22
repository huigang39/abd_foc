mod discover;
mod monitor;
mod symbols;
use super::{AppState, DiscoverFocus, InputMode, TabKind, TransportKind};
use crate::tool::terminal_ui::footer;
use discover::draw_discover_tab;
use monitor::draw_monitor_tab;
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    symbols::Marker,
    text::{Line, Span},
    widgets::{
        Block, Borders, Cell, Paragraph, Row, Table, Tabs,
        canvas::{Canvas, Line as CanvasLine},
    },
};
use std::time::Duration;
use symbols::draw_symbols_tab;

pub(super) fn draw_ui(f: &mut Frame, app: &mut AppState) {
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
    let has_watch_err =
        !app.watches.is_empty() && app.watches.iter().any(|w| w.last_error.is_some());
    let all_watch_err =
        !app.watches.is_empty() && app.watches.iter().all(|w| w.last_error.is_some());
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
            app.probe
                .map(|p| p.to_string())
                .unwrap_or_else(|| "auto".into())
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
        app.device.clone().unwrap_or_else(|| "离线".into())
    };
    let prefix_txt = format!(
        " rtlink TUI [{}]   Profile: {}  |  目标: {}  |  速率: {:.1} / {:.0} Hz  |  样本: {}  ",
        state_tag,
        if app.profile_name.is_empty() {
            "-"
        } else {
            &app.profile_name
        },
        conn_label,
        if online && !app.paused {
            app.actual_hz
        } else {
            0.0
        },
        app.poll_hz,
        app.poll_count
    );
    let pause_btn = if app.paused {
        " [恢复] "
    } else {
        " [暂停] "
    };
    let quit_btn = " [退出] ";
    let p_x0 = crate::tool::cli_format::display_width(&prefix_txt) as u16;
    let p_x1 = p_x0 + crate::tool::cli_format::display_width(pause_btn) as u16;
    let q_x0 = p_x1 + 1;
    let q_x1 = q_x0 + crate::tool::cli_format::display_width(quit_btn) as u16;
    app.hits.top_pause_range = Some((p_x0, p_x1));
    app.hits.top_quit_range = Some((q_x0, q_x1));
    let top_line = Line::from(vec![
        Span::styled(
            prefix_txt,
            Style::default()
                .fg(Color::White)
                .bg(bar_bg)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            pause_btn,
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(" ", Style::default().bg(bar_bg)),
        Span::styled(
            quit_btn,
            Style::default()
                .fg(Color::White)
                .bg(Color::Rgb(80, 40, 48))
                .add_modifier(Modifier::BOLD),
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
        let w = crate::tool::cli_format::display_width(t) as u16;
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
    f.render_widget(
        Paragraph::new(top_line).style(Style::default().bg(bar_bg)),
        top_chunks[0],
    );
    f.render_widget(tabs, top_chunks[1]);

    match app.tab {
        TabKind::Monitor => draw_monitor_tab(f, app, chunks[1]),
        TabKind::Symbols => draw_symbols_tab(f, app, chunks[1]),
        TabKind::Discover => draw_discover_tab(f, app, chunks[1]),
    }

    let prompt_line = match app.input_mode {
        InputMode::EditValue => Line::from(vec![
            Span::styled(
                " 输入新值 (Enter 写入, Esc 取消): ",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(&app.input_buf, Style::default().fg(Color::White)),
            Span::styled("_", Style::default().fg(Color::Cyan)),
        ]),
        InputMode::AddWatch => Line::from(vec![
            Span::styled(
                " 添加监控 [符号名 | 0xADDR:f32 | 0xIDX:0xSUB:u16] (Enter 确认, Esc 取消): ",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(&app.input_buf, Style::default().fg(Color::White)),
            Span::styled("_", Style::default().fg(Color::Cyan)),
        ]),
        InputMode::FilterSymbols => Line::from(vec![
            Span::styled(
                " 搜索符号 (Enter 完成, Esc 清空): ",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(&app.symbol_query, Style::default().fg(Color::White)),
            Span::styled("_", Style::default().fg(Color::Cyan)),
        ]),
        InputMode::Normal => {
            let status_color = if app.status_err {
                Color::LightRed
            } else {
                Color::LightGreen
            };
            Line::from(vec![Span::styled(
                format!(" {} ", app.status_msg),
                Style::default().fg(status_color),
            )])
        }
    };
    let help_text = match app.tab {
        TabKind::Monitor => "Enter 编辑  ·  a 添加  ·  d 删除  ·  Space 暂停  ·  +/- 调频",
        TabKind::Symbols => "/ 搜索  ·  Space 或 Enter 切换监控",
        TabKind::Discover => "← → 切换区域  ·  Enter 选择  ·  r 刷新  ·  x 断开",
    };
    let bot_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Length(1)])
        .split(chunks[2]);
    f.render_widget(Paragraph::new(prompt_line), bot_chunks[0]);
    footer(f, bot_chunks[1], help_text);
}
