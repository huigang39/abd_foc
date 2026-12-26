use super::*;

pub(super) fn draw_sidebar(
    f: &mut Frame,
    app: &mut ScopeTuiApp,
    stats: &[ChannelStats],
    area: Rect,
) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Min(5)])
        .split(area);

    let tab_idx = match app.side_tab {
        SideTab::Stats => 0,
        SideTab::Control => 1,
    };
    let stat_tab_title = if app.zh {
        format!(" 统计 ({}) ", stats.len())
    } else {
        format!(" Stats ({}) ", stats.len())
    };
    let ctrl_tab_title = if app.zh {
        format!(" 控制 ({}) ", app.controls.len())
    } else {
        format!(" Controls ({}) ", app.controls.len())
    };
    app.hits.side_tabs_rect = Some(chunks[0]);
    app.hits.side_tab_split_x = chunks[0].x + cell_width(&stat_tab_title) as u16 + 2;

    let tabs = Tabs::new(vec![stat_tab_title, ctrl_tab_title])
        .select(tab_idx)
        .style(Style::default().fg(Color::Gray))
        .highlight_style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        );
    f.render_widget(tabs, chunks[0]);

    match app.side_tab {
        SideTab::Stats => {
            app.hits.stats_table_rect = Some(chunks[1]);
            app.hits.control_table_rect = None;
            let rows: Vec<Row> = stats
                .iter()
                .map(|s| {
                    let style = if s.hidden {
                        Style::default().fg(Color::DarkGray)
                    } else {
                        Style::default().fg(s.color).add_modifier(Modifier::BOLD)
                    };
                    let marker = if s.hidden { "○ " } else { "● " };
                    Row::new(vec![
                        Cell::from(format!("{marker}{}", s.name)).style(style),
                        Cell::from(fmt_val(s.latest)),
                        Cell::from(fmt_val(s.mean)),
                        Cell::from(fmt_val(s.max)),
                        Cell::from(fmt_val(s.min)),
                        Cell::from(fmt_val(s.rms)),
                    ])
                })
                .collect();
            let table = Table::new(
                rows,
                [
                    Constraint::Min(11),
                    Constraint::Length(7),
                    Constraint::Length(7),
                    Constraint::Length(7),
                    Constraint::Length(7),
                    Constraint::Length(7),
                ],
            )
            .column_spacing(1)
            .header(
                Row::new(vec![
                    app.tr("Channel", "通道"),
                    app.tr("Latest", "最新"),
                    app.tr("Mean", "平均值"),
                    app.tr("Max", "最大值"),
                    app.tr("Min", "最小值"),
                    app.tr("RMS", "有效值"),
                ])
                .style(
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ),
            )
            .block(Block::default().borders(Borders::ALL).title(app.tr(
                " Stats (Left: Toggle, Right: Solo) ",
                " 统计 (左键显隐, 右键独显) ",
            )));
            f.render_stateful_widget(table, chunks[1], &mut app.stats_table);
        }
        SideTab::Control => {
            app.hits.stats_table_rect = None;
            app.hits.control_table_rect = Some(chunks[1]);
            if app.controls.is_empty() {
                let hint = Paragraph::new(app.tr(
                    "  No controls configured.\n\n  Pass widgets via --widget / --controls,\n  or press p with --profile to sync parameters.",
                    "  尚未配置控制项.\n\n  可通过 --widget / --controls 传入控件,\n  或配置 --profile 后按 p 同步参数.",
                ))
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .title(app.tr(" Controls ", " 控制 ")),
                );
                f.render_widget(hint, chunks[1]);
                return;
            }
            let rows: Vec<Row> = app
                .controls
                .iter()
                .map(|c| {
                    let label = c["label"]
                        .as_str()
                        .or_else(|| c["key"].as_str())
                        .unwrap_or("-");
                    let widget = c["widget"].as_str().unwrap_or("number");
                    let disp = match widget {
                        "switch" => {
                            let on_v = c.get("on").cloned().unwrap_or_else(|| json!(true));
                            let is_on = c.get("value") == Some(&on_v);
                            if is_on {
                                app.tr("[ ON ]", "[ 开启 ]").to_owned()
                            } else {
                                app.tr("[ OFF ]", "[ 关闭 ]").to_owned()
                            }
                        }
                        "select" => {
                            let cur = c.get("value");
                            let lbl = c["options"]
                                .as_array()
                                .and_then(|arr| arr.iter().find(|o| Some(&o["value"]) == cur))
                                .and_then(|o| o["label"].as_str())
                                .unwrap_or("-");
                            format!("< {lbl} >")
                        }
                        "slider" => {
                            let mn = c["min"].as_f64().unwrap_or(0.0);
                            let mx = c["max"].as_f64().unwrap_or(1.0);
                            let v = c["value"].as_f64().unwrap_or(mn);
                            let ratio = if (mx - mn).abs() > 1e-9 {
                                ((v - mn) / (mx - mn)).clamp(0.0, 1.0)
                            } else {
                                0.0
                            };
                            let filled = (ratio * 10.0).round() as usize;
                            let bar = format!(
                                "{}{}",
                                "#".repeat(filled),
                                "-".repeat(10usize.saturating_sub(filled))
                            );
                            format!("[{bar}] {}", fmt_val(v))
                        }
                        _ => c
                            .get("value")
                            .and_then(Value::as_f64)
                            .map(fmt_val)
                            .unwrap_or_else(|| "0".into()),
                    };
                    Row::new(vec![
                        Cell::from(label.to_owned()),
                        Cell::from(disp).style(
                            Style::default()
                                .fg(Color::LightYellow)
                                .add_modifier(Modifier::BOLD),
                        ),
                    ])
                })
                .collect();
            let table = Table::new(
                rows,
                [Constraint::Percentage(44), Constraint::Percentage(56)],
            )
            .header(
                Row::new(vec![
                    app.tr("Name", "名称"),
                    app.tr("Value / Widget", "当前值 / 控件"),
                ])
                .style(
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ),
            )
            .block(Block::default().borders(Borders::ALL).title(app.tr(
                " Controls (Click/Drag to adjust, Double-click to edit) ",
                " 控制 (点击/拖拽调节, 双击输入) ",
            )))
            .row_highlight_style(Style::default().bg(Color::Rgb(38, 52, 74)))
            .highlight_symbol("> ");
            f.render_stateful_widget(table, chunks[1], &mut app.control_table);
        }
    }
}
