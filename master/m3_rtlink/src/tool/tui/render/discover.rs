use super::*;
use crate::tool::session_share::{extract_ethercat_interface, extract_ethercat_slave};

pub(super) fn draw_discover_tab(f: &mut Frame, app: &mut AppState, area: Rect) {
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
                .is_some_and(|cur| cur.shm_path == s.shm_path)
                || app
                    .shared_ethercat
                    .as_ref()
                    .is_some_and(|cur| cur.shm_path == s.shm_path);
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
                Cell::from(if is_attached { "[当前]" } else { "" }).style(
                    Style::default()
                        .fg(Color::Green)
                        .add_modifier(Modifier::BOLD),
                ),
                Cell::from(tr_label).style(Style::default().fg(Color::Cyan)),
                Cell::from(s.owner.clone()),
                Cell::from(s.pid.to_string()),
                Cell::from(target_col),
                Cell::from(endpoint_col),
                Cell::from(if s.allow_shared_reads {
                    "并发读写"
                } else {
                    "独占运行"
                }),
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
        Row::new(vec![
            "状态",
            "传输层",
            "持有进程",
            "PID",
            "目标/从站",
            "调试器/网卡",
            "共享能力",
        ])
        .style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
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
            let active =
                app.transport != Some(TransportKind::Ethercat) && app.probe == Some(serial);
            Row::new(vec![
                Cell::from(if active { "[当前]" } else { "" }).style(
                    Style::default()
                        .fg(Color::Green)
                        .add_modifier(Modifier::BOLD),
                ),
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
        Row::new(vec!["状态", "J-Link S/N", "接口", "速率"]).style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
    )
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(probe_border)
            .title(" USB J-Link 调试器 (Enter 选择; 需先在终端执行 rtlink connect 建立共享会话) "),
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
                Cell::from(if active { "[当前]" } else { "" }).style(
                    Style::default()
                        .fg(Color::Green)
                        .add_modifier(Modifier::BOLD),
                ),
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
        Row::new(vec!["状态", "网卡名称", "设备标识"]).style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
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
