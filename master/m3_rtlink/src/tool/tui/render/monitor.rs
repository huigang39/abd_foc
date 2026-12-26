use super::*;

pub(super) fn draw_monitor_tab(f: &mut Frame, app: &mut AppState, area: Rect) {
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
    .style(
        Style::default()
            .fg(Color::Cyan)
            .add_modifier(Modifier::BOLD),
    );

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
                Style::default()
                    .fg(Color::LightYellow)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD)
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
            if sel.min_seen.is_finite() {
                sel.min_seen
            } else {
                0.0
            },
            if sel.max_seen.is_finite() {
                sel.max_seen
            } else {
                0.0
            },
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
        let empty = Paragraph::new(
            "  暂无监控条目. 按 a 添加 0xADDR:f32 / 符号, 或通过 --profile / --elf 加载",
        )
        .block(Block::default().borders(Borders::ALL).title(" 趋势预览 "));
        f.render_widget(empty, split[1]);
    }
}
