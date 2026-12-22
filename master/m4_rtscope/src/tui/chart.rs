use super::*;

pub(super) fn draw_panels(
    f: &mut Frame,
    app: &mut ScopeTuiApp,
    channels: &[String],
    rows: &[Vec<f64>],
    t0: f64,
    t1: f64,
    area: Rect,
) {
    app.hits.panel_rects.clear();
    app.hits.panel_close_rects.clear();
    app.hits.empty_add_panel_rect = None;

    let page_idx = app.active_page.min(app.pages.len().saturating_sub(1));
    let panel_count = app.pages.get(page_idx).map(|p| p.panels.len()).unwrap_or(0);
    if panel_count == 0 {
        let empty_block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::DarkGray))
            .title(" 暂无子示波器 ");
        let inner = empty_block.inner(area);
        f.render_widget(empty_block, area);
        if inner.height >= 2 {
            let mid_y = inner.y + inner.height / 2;
            let msg_rect = Rect::new(inner.x, mid_y, inner.width, 1);
            app.hits.empty_add_panel_rect = Some(area);
            f.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    "  当前示波器页面暂无子示波器, 点击此处或 [+子示波器] (快捷键 n) 新建",
                    Style::default().fg(Color::Gray),
                ))),
                msg_rect,
            );
        }
        return;
    }

    let active_panel = app.pages[page_idx].active_panel;
    let panels_snapshot: Vec<(String, Vec<String>, HashSet<String>)> = app.pages[page_idx]
        .panels
        .iter()
        .map(|p| (p.title.clone(), p.channels.clone(), p.hidden.clone()))
        .collect();

    let constraints: Vec<Constraint> = (0..panel_count)
        .map(|_| Constraint::Ratio(1, panel_count as u32))
        .collect();
    let rects = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(area);

    let t0 = t0.max(0.0);
    let x_hi = if t1 > t0 { t1 } else { t0 + 1.0 };

    for (p_idx, (p_title, p_channels, p_hidden)) in panels_snapshot.iter().enumerate() {
        let rect = rects[p_idx];
        let is_active = p_idx == active_panel;
        let active_chs: Vec<(usize, String, Color)> = if p_channels.is_empty() {
            channels
                .iter()
                .enumerate()
                .filter(|(_, c)| !p_hidden.contains(*c))
                .map(|(i, c)| (i + 1, c.clone(), SERIES_COLORS[i % SERIES_COLORS.len()]))
                .collect()
        } else {
            p_channels
                .iter()
                .filter(|c| !p_hidden.contains(*c))
                .filter_map(|c| {
                    channels
                        .iter()
                        .position(|x| x == c)
                        .map(|i| (i + 1, c.clone(), SERIES_COLORS[i % SERIES_COLORS.len()]))
                })
                .collect()
        };

        let mut y_min = f64::INFINITY;
        let mut y_max = f64::NEG_INFINITY;
        let max_buckets = (rect.width.saturating_sub(10) as usize * 2).max(64);
        let mut series_segments: Vec<(Color, Vec<(f64, f64)>)> = Vec::new();

        let start_row = rows.partition_point(|r| r.first().copied().unwrap_or(0.0) < t0);
        let end_row = rows.partition_point(|r| r.first().copied().unwrap_or(0.0) <= x_hi);
        let slice = &rows[start_row.min(rows.len())..end_row.min(rows.len())];

        for &(col, _, color) in &active_chs {
            let mut pts = Vec::new();
            if slice.len() <= max_buckets {
                for r in slice {
                    if let (Some(&t), Some(&v)) = (r.first(), r.get(col))
                        && t.is_finite()
                        && v.is_finite()
                        && t >= 0.0
                    {
                        y_min = y_min.min(v);
                        y_max = y_max.max(v);
                        pts.push((t, v));
                    }
                }
            } else {
                let step = (slice.len() / (max_buckets / 2).max(1)).max(1);
                for chunk in slice.chunks(step) {
                    let mut c_min: Option<(f64, f64)> = None;
                    let mut c_max: Option<(f64, f64)> = None;
                    for r in chunk {
                        if let (Some(&t), Some(&v)) = (r.first(), r.get(col))
                            && t.is_finite()
                            && v.is_finite()
                            && t >= 0.0
                        {
                            y_min = y_min.min(v);
                            y_max = y_max.max(v);
                            if c_min.is_none_or(|(_, mv)| v < mv) {
                                c_min = Some((t, v));
                            }
                            if c_max.is_none_or(|(_, mv)| v > mv) {
                                c_max = Some((t, v));
                            }
                        }
                    }
                    match (c_min, c_max) {
                        (Some(a), Some(b)) => {
                            if a.0 <= b.0 {
                                pts.push(a);
                                if (b.0 - a.0).abs() > 1e-12 || (b.1 - a.1).abs() > 1e-12 {
                                    pts.push(b);
                                }
                            } else {
                                pts.push(b);
                                pts.push(a);
                            }
                        }
                        (Some(a), None) | (None, Some(a)) => pts.push(a),
                        (None, None) => {}
                    }
                }
            }
            if !pts.is_empty() {
                series_segments.push((color, pts));
            }
        }

        if !y_min.is_finite() || !y_max.is_finite() {
            y_min = -1.2;
            y_max = 1.2;
        } else if (y_max - y_min).abs() < 1e-9 {
            let pad = y_max.abs().max(1.0) * 0.2;
            y_min -= pad;
            y_max += pad;
        } else {
            let pad = (y_max - y_min) * 0.08;
            y_min -= pad;
            y_max += pad;
        }

        let legend = if active_chs.is_empty() {
            "无激活通道".to_owned()
        } else {
            active_chs
                .iter()
                .map(|(_, name, _)| name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let border_style = if is_active {
            Style::default().fg(Color::Cyan)
        } else {
            Style::default().fg(Color::DarkGray)
        };
        let title = format!(" {} [{}] ", p_title, legend);
        let outer_block = Block::default()
            .borders(Borders::ALL)
            .border_style(border_style)
            .title(title);
        let inner = outer_block.inner(rect);
        f.render_widget(outer_block, rect);

        if rect.width >= 16 {
            let close_rect = Rect::new(rect.x + rect.width - 6, rect.y, 5, 1);
            app.hits.panel_close_rects.push((close_rect, p_idx));
            f.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    " [×] ",
                    Style::default()
                        .fg(Color::LightRed)
                        .bg(Color::Rgb(42, 28, 34))
                        .add_modifier(Modifier::BOLD),
                ))),
                close_rect,
            );
        }

        if inner.width < 10 || inner.height < 3 {
            app.hits.panel_rects.push((rect, inner));
            continue;
        }

        let has_x_axis = inner.height >= 4;
        let (plot_row, x_axis_row) = if has_x_axis {
            let v = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Min(3), Constraint::Length(1)])
                .split(inner);
            (v[0], Some(v[1]))
        } else {
            (inner, None)
        };

        let y_gutter_w = if plot_row.width >= 28 { 8u16 } else { 0u16 };
        let (y_gutter_rect, canvas_rect) = if y_gutter_w > 0 {
            let h = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Length(y_gutter_w), Constraint::Min(10)])
                .split(plot_row);
            (Some(h[0]), h[1])
        } else {
            (None, plot_row)
        };

        app.hits.panel_rects.push((rect, canvas_rect));

        if let Some(yg) = y_gutter_rect {
            render_y_axis_gutter(f, yg, y_min, y_max);
        }

        let (tick_step, ticks) = compute_time_ticks(t0, x_hi, canvas_rect.width);
        let grid_ticks = ticks.clone();

        let canvas = Canvas::default()
            .marker(Marker::Braille)
            .x_bounds([t0, x_hi])
            .y_bounds([y_min, y_max])
            .paint(move |ctx| {
                for &gt in &grid_ticks {
                    ctx.draw(&CanvasLine {
                        x1: gt,
                        y1: y_min,
                        x2: gt,
                        y2: y_max,
                        color: Color::Rgb(36, 44, 58),
                    });
                }
                if y_min <= 0.0 && y_max >= 0.0 {
                    ctx.draw(&CanvasLine {
                        x1: t0,
                        y1: 0.0,
                        x2: x_hi,
                        y2: 0.0,
                        color: Color::Rgb(62, 74, 94),
                    });
                }
                for (color, pts) in &series_segments {
                    for w in pts.windows(2) {
                        ctx.draw(&CanvasLine {
                            x1: w[0].0,
                            y1: w[0].1,
                            x2: w[1].0,
                            y2: w[1].1,
                            color: *color,
                        });
                    }
                }
            });
        f.render_widget(canvas, canvas_rect);

        if let Some(xr) = x_axis_row {
            if y_gutter_w > 0 {
                let x_cols = Layout::default()
                    .direction(Direction::Horizontal)
                    .constraints([Constraint::Length(y_gutter_w), Constraint::Min(10)])
                    .split(xr);
                let unit_lbl = format!("{:>width$}┘", "t(s)", width = (y_gutter_w - 1) as usize);
                f.render_widget(
                    Paragraph::new(Line::from(Span::styled(
                        unit_lbl,
                        Style::default().fg(Color::DarkGray),
                    ))),
                    x_cols[0],
                );
                let axis_line = build_time_axis_line(x_cols[1].width, t0, x_hi, tick_step, &ticks);
                f.render_widget(Paragraph::new(axis_line), x_cols[1]);
            } else {
                let axis_line = build_time_axis_line(xr.width, t0, x_hi, tick_step, &ticks);
                f.render_widget(Paragraph::new(axis_line), xr);
            }
        }
    }
}
