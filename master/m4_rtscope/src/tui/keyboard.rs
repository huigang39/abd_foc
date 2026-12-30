use super::*;

pub(super) fn handle_key(app: &mut ScopeTuiApp, key: event::KeyEvent, help: &mut Help) {
    if key.kind != KeyEventKind::Press {
        return;
    }
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
        app.should_quit = true;
        return;
    }

    if help.handle(key.code, app.editing_control) {
        return;
    }
    if app.editing_control {
        match key.code {
            KeyCode::Esc => {
                app.editing_control = false;
                app.edit_buf.clear();
            }
            KeyCode::Enter => {
                let raw = app.edit_buf.trim().to_owned();
                app.editing_control = false;
                app.edit_buf.clear();
                if let Some(idx) = app.control_table.selected() {
                    let widget = app
                        .controls
                        .get(idx)
                        .and_then(|c| c["widget"].as_str())
                        .unwrap_or("number");
                    let cleaned = rt_shared::strip_number_separators(&raw);
                    let parsed = if raw.eq_ignore_ascii_case("true") {
                        Some(json!(true))
                    } else if raw.eq_ignore_ascii_case("false") {
                        Some(json!(false))
                    } else if let Ok(i) = cleaned.parse::<i64>() {
                        Some(json!(i))
                    } else if let Ok(v) = cleaned.parse::<f64>()
                        && v.is_finite()
                    {
                        Some(json!(v))
                    } else if matches!(widget, "slider" | "number") {
                        None
                    } else {
                        Some(json!(raw.clone()))
                    };
                    if let Some(val) = parsed {
                        app.apply_control_value(idx, val);
                    } else {
                        let msg = if app.zh {
                            format!("输入格式无效: \"{raw}\" 不是有效数值")
                        } else {
                            format!("Invalid number format: \"{raw}\"")
                        };
                        app.set_status(msg, true);
                    }
                }
            }
            KeyCode::Backspace => {
                app.edit_buf.pop();
            }
            KeyCode::Char(c) => {
                app.edit_buf.push(c);
            }
            _ => {}
        }
        return;
    }

    match key.code {
        KeyCode::Char('q') => app.should_quit = true,
        KeyCode::Char(' ') => {
            if app.sidebar_open
                && app.side_tab == SideTab::Control
                && app
                    .control_table
                    .selected()
                    .and_then(|i| app.controls.get(i))
                    .is_some_and(|c| c["widget"].as_str() == Some("switch"))
            {
                app.step_selected_control(1.0);
            } else {
                app.toggle_pause();
            }
        }
        KeyCode::Char('+') | KeyCode::Char('=') => {
            app.window_s = (app.window_s * 0.8).clamp(0.02, 3600.0);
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
        KeyCode::Char('-') => {
            app.window_s = (app.window_s * 1.25).clamp(0.02, 3600.0);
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
        KeyCode::Char('f') | KeyCode::Home => {
            app.restore_follow();
        }
        KeyCode::Char('c') => {
            app.clear_buffer();
        }
        KeyCode::Char('s') => {
            app.sidebar_open = !app.sidebar_open;
        }
        KeyCode::Tab | KeyCode::BackTab => {
            app.sidebar_open = true;
            app.side_tab = match app.side_tab {
                SideTab::Stats => SideTab::Control,
                SideTab::Control => SideTab::Stats,
            };
        }
        KeyCode::Char('p') => {
            app.sync_profile_params();
        }
        KeyCode::Char('[') => {
            let page = app.current_page_mut();
            if !page.panels.is_empty() {
                page.active_panel = (page.active_panel + page.panels.len() - 1) % page.panels.len();
            }
        }
        KeyCode::Char(']') => {
            let page = app.current_page_mut();
            if !page.panels.is_empty() {
                page.active_panel = (page.active_panel + 1) % page.panels.len();
            }
        }
        KeyCode::Char('n') => {
            app.add_new_panel();
        }
        KeyCode::Char('x') => {
            app.remove_active_panel();
        }
        KeyCode::Char('t') => {
            app.add_new_page();
        }
        KeyCode::Char('w') => {
            let cur = app.active_page;
            app.remove_page_at(cur);
        }
        KeyCode::Char(',') | KeyCode::Char('{') => {
            if !app.pages.is_empty() {
                app.active_page = (app.active_page + app.pages.len() - 1) % app.pages.len();
                app.follow_active_page = true;
            }
        }
        KeyCode::Char('.') | KeyCode::Char('}') => {
            if !app.pages.is_empty() {
                app.active_page = (app.active_page + 1) % app.pages.len();
                app.follow_active_page = true;
            }
        }
        KeyCode::Char(d @ '1'..='9') => {
            let idx = (d as usize) - ('1' as usize);
            app.toggle_channel_at(idx, false);
        }
        KeyCode::Up | KeyCode::Char('k')
            if app.sidebar_open && app.side_tab == SideTab::Control && !app.controls.is_empty() =>
        {
            let i = app.control_table.selected().unwrap_or(0).saturating_sub(1);
            app.control_table.select(Some(i));
        }
        KeyCode::Down | KeyCode::Char('j')
            if app.sidebar_open && app.side_tab == SideTab::Control && !app.controls.is_empty() =>
        {
            let i = (app.control_table.selected().unwrap_or(0) + 1).min(app.controls.len() - 1);
            app.control_table.select(Some(i));
        }
        KeyCode::Left => {
            if app.sidebar_open && app.side_tab == SideTab::Control && !app.controls.is_empty() {
                app.step_selected_control(-1.0);
            } else {
                let win = app.window_s.clamp(0.02, 3600.0);
                let last_t = app.latest_hub_time();
                let cur_end = app.pan_end_s.unwrap_or(last_t).max(win);
                app.follow = false;
                app.pan_end_s = Some((cur_end - win * 0.2).max(win));
            }
        }
        KeyCode::Right => {
            if app.sidebar_open && app.side_tab == SideTab::Control && !app.controls.is_empty() {
                app.step_selected_control(1.0);
            } else {
                let win = app.window_s.clamp(0.02, 3600.0);
                let last_t = app.latest_hub_time();
                let cur_end = app.pan_end_s.unwrap_or(last_t).max(win);
                let next_end = cur_end + win * 0.2;
                if next_end >= last_t.max(win) {
                    app.follow = true;
                    app.pan_end_s = None;
                } else {
                    app.follow = false;
                    app.pan_end_s = Some(next_end);
                }
            }
        }
        KeyCode::Enter
            if app.sidebar_open && app.side_tab == SideTab::Control && !app.controls.is_empty() =>
        {
            app.begin_edit_selected_control();
        }
        _ => {}
    }
}
