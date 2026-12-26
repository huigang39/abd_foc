use super::*;
use ratatui::layout::Rect;
use std::time::{Duration, Instant};

fn rect_contains(r: Rect, col: u16, row: u16) -> bool {
    col >= r.x
        && col < r.x.saturating_add(r.width)
        && row >= r.y
        && row < r.y.saturating_add(r.height)
}

pub(super) fn handle_rtlink_mouse(app: &mut AppState, mouse: MouseEvent) {
    if app.input_mode != InputMode::Normal {
        return;
    }
    let col = mouse.column;
    let row = mouse.row;
    match mouse.kind {
        MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
            if app.tab == TabKind::Discover {
                let hits = &app.hits;
                let Some(focus) = [
                    (hits.session_table_rect, DiscoverFocus::Sessions),
                    (hits.probe_table_rect, DiscoverFocus::Probes),
                    (hits.adapter_table_rect, DiscoverFocus::Adapters),
                ]
                .into_iter()
                .find_map(|(area, focus)| {
                    area.filter(|r| rect_contains(*r, col, row)).map(|_| focus)
                }) else {
                    return;
                };
                app.discover_focus = focus;
            }
            let step = if app.tab == TabKind::Symbols { 3 } else { 1 };
            app.move_selection(if mouse.kind == MouseEventKind::ScrollUp {
                -step
            } else {
                step
            });
        }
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
                    app.toggle_pause();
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
                                app.select_target();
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
                                app.select_target();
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
                                app.select_target();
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
                                    app.edit_selected_watch();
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
