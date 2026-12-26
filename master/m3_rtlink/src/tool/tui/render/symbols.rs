use super::*;

pub(super) fn draw_symbols_tab(f: &mut Frame, app: &mut AppState, area: Rect) {
    app.hits.main_table_rect = Some(area);
    let header = Row::new(vec![
        Cell::from("监控"),
        Cell::from("符号名"),
        Cell::from("内存地址"),
        Cell::from("类型"),
    ])
    .style(
        Style::default()
            .fg(Color::Cyan)
            .add_modifier(Modifier::BOLD),
    );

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
                    Style::default()
                        .fg(Color::Green)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(Color::DarkGray)
                }),
                Cell::from(var.name.clone()),
                Cell::from(format!("0x{:08X}", var.address))
                    .style(Style::default().fg(Color::Yellow)),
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
