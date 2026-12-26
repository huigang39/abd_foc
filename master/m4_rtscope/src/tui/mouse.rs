use super::*;

fn rect_contains(r: Rect, col: u16, row: u16) -> bool {
    col >= r.x
        && col < r.x.saturating_add(r.width)
        && row >= r.y
        && row < r.y.saturating_add(r.height)
}

pub(super) fn handle_scope_mouse(app: &mut ScopeTuiApp, mouse: MouseEvent) {
    if app.editing_control {
        return;
    }
    let col = mouse.column;
    let row = mouse.row;

    match mouse.kind {
        MouseEventKind::Up(_) => {
            app.drag_pan = None;
            app.drag_slider = None;
        }
        MouseEventKind::Drag(MouseButton::Left) => {
            if let Some((start_col, start_end_t, canvas_w)) = app.drag_pan {
                let w = canvas_w.max(10) as f64;
                let dx_cols = col as f64 - start_col as f64;
                let dt = -dx_cols / w * app.window_s;
                let win = app.window_s.clamp(0.02, 3600.0);
                let last_t = app.latest_hub_time();
                let next_end = (start_end_t + dt).max(win);
                if last_t > win && next_end >= last_t {
                    app.follow = true;
                    app.pan_end_s = None;
                } else {
                    app.follow = false;
                    app.pan_end_s = Some(next_end.min(last_t.max(win)));
                }
                return;
            }
            if let Some(ctrl_idx) = app.drag_slider
                && let Some(tbl) = app.hits.control_table_rect
            {
                let val_x0 = tbl.x + (tbl.width * 44) / 100 + 2;
                let bar_w = 12.0_f64;
                let ratio = ((col as f64 - val_x0 as f64) / bar_w).clamp(0.0, 1.0);
                app.set_slider_ratio(ctrl_idx, ratio);
            }
        }
        MouseEventKind::ScrollUp => {
            if row == 1 {
                app.page_scroll = app.page_scroll.saturating_sub(1);
                app.follow_active_page = false;
                return;
            }
            if let Some(tbl) = app.hits.control_table_rect
                && rect_contains(tbl, col, row)
                && !app.controls.is_empty()
            {
                app.step_selected_control(1.0);
                return;
            }
            if let Some(tbl) = app.hits.stats_table_rect
                && rect_contains(tbl, col, row)
            {
                let i = app.stats_table.selected().unwrap_or(0).saturating_sub(1);
                app.stats_table.select(Some(i));
                return;
            }
            app.window_s = (app.window_s * 0.82).clamp(0.02, 3600.0);
            if !app.follow
                && let Some(end_t) = app.pan_end_s
            {
                app.pan_end_s = Some(end_t.max(app.window_s));
            }
            let msg = if app.zh {
                format!("时间窗缩放至 {:.3} s", app.window_s)
            } else {
                format!("Time window zoomed to {:.3} s", app.window_s)
            };
            app.set_status(msg, false);
        }
        MouseEventKind::ScrollDown => {
            if row == 1 {
                if !app.pages.is_empty() {
                    app.page_scroll = (app.page_scroll + 1).min(app.pages.len() - 1);
                    app.follow_active_page = false;
                }
                return;
            }
            if let Some(tbl) = app.hits.control_table_rect
                && rect_contains(tbl, col, row)
                && !app.controls.is_empty()
            {
                app.step_selected_control(-1.0);
                return;
            }
            if let Some(tbl) = app.hits.stats_table_rect
                && rect_contains(tbl, col, row)
            {
                let total = app.hub.lock().map(|g| g.channels.len()).unwrap_or(0);
                if total > 0 {
                    let i = (app.stats_table.selected().unwrap_or(0) + 1).min(total - 1);
                    app.stats_table.select(Some(i));
                }
                return;
            }
            app.window_s = (app.window_s * 1.22).clamp(0.02, 3600.0);
            if !app.follow
                && let Some(end_t) = app.pan_end_s
            {
                app.pan_end_s = Some(end_t.max(app.window_s));
            }
            let msg = if app.zh {
                format!("时间窗缩放至 {:.3} s", app.window_s)
            } else {
                format!("Time window zoomed to {:.3} s", app.window_s)
            };
            app.set_status(msg, false);
        }
        MouseEventKind::Down(MouseButton::Right) => {
            if let Some(tbl) = app.hits.stats_table_rect
                && rect_contains(tbl, col, row)
            {
                let data_y = tbl.y.saturating_add(2);
                if row >= data_y && row < tbl.y + tbl.height.saturating_sub(1) {
                    let idx = app.stats_table.offset() + (row - data_y) as usize;
                    app.toggle_channel_at(idx, true);
                }
                return;
            }
            for (p_idx, (outer, _)) in app.hits.panel_rects.iter().enumerate() {
                if rect_contains(*outer, col, row) {
                    app.current_page_mut().active_panel = p_idx;
                    app.restore_follow();
                    return;
                }
            }
        }
        MouseEventKind::Down(MouseButton::Middle) => {
            if row == 1 {
                let page_acts = app.hits.page_buttons.clone();
                for (x0, x1, act) in page_acts {
                    if col >= x0
                        && col < x1
                        && let PageBarAction::SelectPage(idx) | PageBarAction::ClosePage(idx) = act
                    {
                        app.remove_page_at(idx);
                        return;
                    }
                }
            }
        }
        MouseEventKind::Down(MouseButton::Left) => {
            let is_double = app.last_click.is_some_and(|(t, lc, lr)| {
                t.elapsed() <= Duration::from_millis(380) && lc.abs_diff(col) <= 2 && lr == row
            });
            app.last_click = Some((Instant::now(), col, row));

            if row == 0 {
                let actions = app.hits.top_buttons.clone();
                for (x0, x1, act) in actions {
                    if col >= x0 && col < x1 {
                        match act {
                            TopAction::NewPage => app.add_new_page(),
                            TopAction::NewPanel => app.add_new_panel(),
                            TopAction::Pause => app.toggle_pause(),
                            TopAction::Follow => app.restore_follow(),
                            TopAction::Clear => app.clear_buffer(),
                            TopAction::ToggleSide => app.sidebar_open = !app.sidebar_open,
                            TopAction::Quit => app.should_quit = true,
                        }
                        return;
                    }
                }
            }

            if row == 1 {
                let page_acts = app.hits.page_buttons.clone();
                for (x0, x1, act) in page_acts {
                    if col >= x0 && col < x1 {
                        match act {
                            PageBarAction::SelectPage(idx) => {
                                if idx < app.pages.len() {
                                    app.active_page = idx;
                                    app.follow_active_page = true;
                                }
                            }
                            PageBarAction::ClosePage(idx) => app.remove_page_at(idx),
                            PageBarAction::ScrollLeft => {
                                app.page_scroll = app.page_scroll.saturating_sub(2);
                                app.follow_active_page = false;
                            }
                            PageBarAction::ScrollRight => {
                                if !app.pages.is_empty() {
                                    app.page_scroll =
                                        (app.page_scroll + 2).min(app.pages.len() - 1);
                                    app.follow_active_page = false;
                                }
                            }
                        }
                        return;
                    }
                }
            }

            for (close_rect, p_idx) in app.hits.panel_close_rects.clone() {
                if rect_contains(close_rect, col, row) {
                    app.remove_panel_at(p_idx);
                    return;
                }
            }

            if let Some(empty_r) = app.hits.empty_add_panel_rect
                && rect_contains(empty_r, col, row)
            {
                app.add_new_panel();
                return;
            }

            if let Some(tr) = app.hits.side_tabs_rect
                && rect_contains(tr, col, row)
            {
                app.side_tab = if col < app.hits.side_tab_split_x {
                    SideTab::Stats
                } else {
                    SideTab::Control
                };
                return;
            }

            if let Some(tbl) = app.hits.stats_table_rect
                && rect_contains(tbl, col, row)
            {
                let data_y = tbl.y.saturating_add(2);
                if row >= data_y && row < tbl.y + tbl.height.saturating_sub(1) {
                    let idx = app.stats_table.offset() + (row - data_y) as usize;
                    app.stats_table.select(Some(idx));
                    app.toggle_channel_at(idx, is_double);
                }
                return;
            }

            if let Some(tbl) = app.hits.control_table_rect
                && rect_contains(tbl, col, row)
                && !app.controls.is_empty()
            {
                let data_y = tbl.y.saturating_add(2);
                if row >= data_y && row < tbl.y + tbl.height.saturating_sub(1) {
                    let idx = app.control_table.offset() + (row - data_y) as usize;
                    if idx < app.controls.len() {
                        app.control_table.select(Some(idx));
                        let widget = app.controls[idx]["widget"].as_str().unwrap_or("number");
                        if is_double && (widget == "slider" || widget == "number") {
                            app.begin_edit_selected_control();
                        } else if widget == "switch" || widget == "select" {
                            app.step_selected_control(1.0);
                        } else if widget == "slider" {
                            let val_x0 = tbl.x + (tbl.width * 44) / 100 + 2;
                            if col >= val_x0 {
                                let ratio = ((col as f64 - val_x0 as f64) / 12.0).clamp(0.0, 1.0);
                                app.set_slider_ratio(idx, ratio);
                                app.drag_slider = Some(idx);
                            }
                        }
                    }
                }
                return;
            }

            for (p_idx, (outer, canvas)) in app.hits.panel_rects.iter().copied().enumerate() {
                if rect_contains(outer, col, row) {
                    app.current_page_mut().active_panel = p_idx;
                    if is_double {
                        app.restore_follow();
                    } else if rect_contains(canvas, col, row) {
                        let win = app.window_s.clamp(0.02, 3600.0);
                        let last_t = app.latest_hub_time();
                        let cur_end = if app.follow {
                            last_t.max(win)
                        } else {
                            app.pan_end_s.unwrap_or(last_t).max(win)
                        };
                        app.drag_pan = Some((col, cur_end, canvas.width));
                    }
                    return;
                }
            }
        }
        _ => {}
    }
}
