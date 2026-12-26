use super::*;

pub(super) fn draw_scope_ui(f: &mut Frame, app: &mut ScopeTuiApp) {
    let (channels, ring) = app.snapshot_data();
    app.sync_panels(&channels);
    let (t0, t1) = app.compute_window(&ring);
    let stats = app.compute_stats(&channels, &ring, t0, t1);

    let area = f.area();
    let root = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(7),
            Constraint::Length(2),
        ])
        .split(area);

    let flowing = app
        .last_data_at
        .is_some_and(|t| t.elapsed() <= Duration::from_millis(1200));
    let (status_badge, bar_bg) = if flowing {
        (app.tr(" Online ", " 在线 "), Color::Rgb(20, 102, 58))
    } else {
        (app.tr(" Offline ", " 离线 "), Color::Rgb(30, 36, 48))
    };
    let follow_badge = if app.follow {
        app.tr("Follow", "跟随")
    } else {
        app.tr("Pan", "漫游")
    };
    let rate_str = if flowing && !app.paused {
        format!("{:.0} Hz", app.measured_hz)
    } else {
        "0 Hz".into()
    };
    let compact_top = root[0].width < 126;
    let prefix = if compact_top {
        format!(
            " {} |{}| {:.2} s ({follow_badge}) ",
            app.title, status_badge, app.window_s,
        )
    } else if app.zh {
        format!(
            " {} |{}|  {}  |  样本: {}  |  时窗: {:.2} s ({follow_badge})  ",
            app.title,
            status_badge,
            rate_str,
            ring.len(),
            app.window_s,
        )
    } else {
        format!(
            " {} |{}|  {}  |  Samples: {}  |  Window: {:.2} s ({follow_badge})  ",
            app.title,
            status_badge,
            rate_str,
            ring.len(),
            app.window_s,
        )
    };

    let buttons: [(&str, &str, TopAction, Color, Color); 7] = [
        (
            app.tr(" [+Scope] ", " [+示波器] "),
            app.tr("[+Scope]", "[+示波器]"),
            TopAction::NewPage,
            Color::Cyan,
            Color::Rgb(34, 52, 74),
        ),
        (
            app.tr(" [+Panel] ", " [+子示波器] "),
            app.tr("[+Panel]", "[+子示波器]"),
            TopAction::NewPanel,
            Color::LightGreen,
            Color::Rgb(28, 56, 44),
        ),
        (
            if app.paused {
                app.tr(" [Resume] ", " [继续] ")
            } else {
                app.tr(" [Pause] ", " [暂停] ")
            },
            if app.paused {
                app.tr("[Resume]", "[继续]")
            } else {
                app.tr("[Pause]", "[暂停]")
            },
            TopAction::Pause,
            if app.paused {
                Color::Black
            } else {
                Color::White
            },
            if app.paused {
                Color::Yellow
            } else {
                Color::Rgb(46, 60, 82)
            },
        ),
        (
            app.tr(" [Follow] ", " [跟随] "),
            app.tr("[Follow]", "[跟随]"),
            TopAction::Follow,
            if app.follow {
                Color::Black
            } else {
                Color::White
            },
            if app.follow {
                Color::Cyan
            } else {
                Color::Rgb(46, 60, 82)
            },
        ),
        (
            app.tr(" [Clear] ", " [清空] "),
            app.tr("[Clear]", "[清空]"),
            TopAction::Clear,
            Color::White,
            Color::Rgb(46, 60, 82),
        ),
        (
            if app.sidebar_open {
                app.tr(" [Hide Side] ", " [收起侧栏] ")
            } else {
                app.tr(" [Show Side] ", " [展开侧栏] ")
            },
            app.tr("[Side]", "[侧栏]"),
            TopAction::ToggleSide,
            Color::White,
            Color::Rgb(46, 60, 82),
        ),
        (
            app.tr(" [Quit] ", " [退出] "),
            app.tr("[Quit]", "[退出]"),
            TopAction::Quit,
            Color::White,
            Color::Rgb(92, 36, 44),
        ),
    ];

    app.hits.top_buttons.clear();
    let mut cur_x = cell_width(&prefix) as u16;
    let mut spans = vec![Span::styled(
        prefix,
        Style::default()
            .fg(Color::White)
            .bg(bar_bg)
            .add_modifier(Modifier::BOLD),
    )];
    for (wide_lbl, short_lbl, act, fg, bg) in buttons {
        let lbl = if compact_top { short_lbl } else { wide_lbl };
        let w = cell_width(lbl) as u16;
        if cur_x + w <= root[0].width {
            app.hits.top_buttons.push((cur_x, cur_x + w, act));
            spans.push(Span::styled(
                lbl,
                Style::default().fg(fg).bg(bg).add_modifier(Modifier::BOLD),
            ));
            cur_x += w;
            if cur_x < root[0].width {
                spans.push(Span::styled(" ", Style::default().bg(bar_bg)));
                cur_x += 1;
            }
        }
    }
    f.render_widget(
        Paragraph::new(Line::from(spans)).style(Style::default().bg(bar_bg)),
        root[0],
    );

    app.hits.page_buttons.clear();
    let page_bar_bg = Color::Rgb(20, 25, 34);
    let tabs_avail = root[1].width.saturating_sub(1);
    let multi_pages = app.pages.len() > 1;
    let close_lbl = "× ";
    let close_w = if multi_pages {
        cell_width(close_lbl) as u16
    } else {
        0
    };
    let tab_widths: Vec<u16> = app
        .pages
        .iter()
        .map(|pg| cell_width(&format!(" {} ", pg.name)) as u16 + close_w + 1)
        .collect();
    let total_tabs_w: u16 = tab_widths.iter().sum();

    let (vis_start, vis_end, overflowed) = if total_tabs_w <= tabs_avail || app.pages.is_empty() {
        app.page_scroll = 0;
        app.follow_active_page = false;
        (0usize, app.pages.len(), false)
    } else {
        let arrow_budget = 8u16;
        let inner_budget = tabs_avail.saturating_sub(arrow_budget).max(12);
        let pack_from = |s: usize| -> usize {
            let mut used = 0u16;
            let mut e = s;
            while e < tab_widths.len() {
                let w = tab_widths[e];
                if e > s && used + w > inner_budget {
                    break;
                }
                used += w;
                e += 1;
            }
            e.max((s + 1).min(tab_widths.len()))
        };
        let mut start = app.page_scroll.min(app.pages.len() - 1);
        let mut end = pack_from(start);
        if app.follow_active_page {
            if app.active_page < start {
                start = app.active_page;
                end = pack_from(start);
            }
            while app.active_page >= end && start + 1 < app.pages.len() {
                start += 1;
                end = pack_from(start);
            }
            app.follow_active_page = false;
        }
        while start > 0 {
            let used: u16 = tab_widths[start - 1..end].iter().sum();
            if used <= inner_budget {
                start -= 1;
            } else {
                break;
            }
        }
        end = pack_from(start);
        app.page_scroll = start;
        (start, end, true)
    };

    let mut page_spans: Vec<Span> = vec![Span::styled(" ", Style::default().bg(page_bar_bg))];
    let mut px = 1u16;

    if overflowed && vis_start > 0 {
        let left_arrow = " ‹ ";
        let aw = cell_width(left_arrow) as u16;
        if px + aw <= root[1].width {
            app.hits
                .page_buttons
                .push((px, px + aw, PageBarAction::ScrollLeft));
            page_spans.push(Span::styled(
                left_arrow,
                Style::default()
                    .fg(Color::Yellow)
                    .bg(Color::Rgb(42, 52, 68))
                    .add_modifier(Modifier::BOLD),
            ));
            px += aw;
            page_spans.push(Span::styled(" ", Style::default().bg(page_bar_bg)));
            px += 1;
        }
    }

    for idx in vis_start..vis_end {
        let pg = &app.pages[idx];
        let active = idx == app.active_page;
        let tab_fg = if active { Color::Black } else { Color::Gray };
        let tab_bg = if active {
            Color::Cyan
        } else {
            Color::Rgb(36, 44, 58)
        };
        let name_lbl = format!(" {} ", pg.name);
        let nw = cell_width(&name_lbl) as u16;
        if px + nw + close_w <= root[1].width {
            app.hits
                .page_buttons
                .push((px, px + nw, PageBarAction::SelectPage(idx)));
            page_spans.push(Span::styled(
                name_lbl,
                Style::default()
                    .fg(tab_fg)
                    .bg(tab_bg)
                    .add_modifier(Modifier::BOLD),
            ));
            px += nw;
            if multi_pages {
                app.hits
                    .page_buttons
                    .push((px, px + close_w, PageBarAction::ClosePage(idx)));
                page_spans.push(Span::styled(
                    close_lbl,
                    Style::default()
                        .fg(if active {
                            Color::Rgb(120, 16, 24)
                        } else {
                            Color::LightRed
                        })
                        .bg(tab_bg)
                        .add_modifier(Modifier::BOLD),
                ));
                px += close_w;
            }
            if px < root[1].width {
                page_spans.push(Span::styled(" ", Style::default().bg(page_bar_bg)));
                px += 1;
            }
        }
    }

    if overflowed && vis_end < app.pages.len() {
        let right_arrow = " › ";
        let aw = cell_width(right_arrow) as u16;
        if px + aw <= root[1].width {
            app.hits
                .page_buttons
                .push((px, px + aw, PageBarAction::ScrollRight));
            page_spans.push(Span::styled(
                right_arrow,
                Style::default()
                    .fg(Color::Yellow)
                    .bg(Color::Rgb(42, 52, 68))
                    .add_modifier(Modifier::BOLD),
            ));
        }
    }
    f.render_widget(
        Paragraph::new(Line::from(page_spans)).style(Style::default().bg(page_bar_bg)),
        root[1],
    );

    let side_w = if root[2].width >= 98 {
        Some(56u16)
    } else if root[2].width >= 86 {
        Some(53u16)
    } else {
        None
    };
    let body_areas = if app.sidebar_open
        && let Some(sw) = side_w
    {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Min(33), Constraint::Length(sw)])
            .split(root[2]);
        (cols[0], Some(cols[1]))
    } else {
        app.hits.side_tabs_rect = None;
        app.hits.stats_table_rect = None;
        app.hits.control_table_rect = None;
        (root[2], None)
    };

    draw_panels(f, app, &channels, &ring, t0, t1, body_areas.0);
    if let Some(side_rect) = body_areas.1 {
        draw_sidebar(f, app, &stats, side_rect);
    }

    let status_line = if app.editing_control {
        Line::from(vec![
            Span::styled(
                app.tr(
                    " Enter control value (Enter to write, Esc to cancel): ",
                    " 输入控制值 (Enter 写入设备, Esc 取消): ",
                ),
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(&app.edit_buf, Style::default().fg(Color::White)),
            Span::styled("_", Style::default().fg(Color::Cyan)),
        ])
    } else {
        let color = if app.status_err {
            Color::LightRed
        } else {
            Color::LightGreen
        };
        Line::from(vec![Span::styled(
            format!(" {} ", app.status_msg),
            Style::default().fg(color),
        )])
    };
    let help = app.tr(
        "Space Pause  ·  +/- Zoom  ·  f Follow  ·  s Sidebar  ·  t New Page  ·  n New Panel",
        "Space 暂停  ·  +/- 缩放  ·  f 跟随  ·  s 侧栏  ·  t 新建页面  ·  n 新增子窗",
    );
    let bot = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Length(1)])
        .split(root[3]);
    f.render_widget(Paragraph::new(status_line), bot[0]);
    footer(f, bot[1], help);
}
