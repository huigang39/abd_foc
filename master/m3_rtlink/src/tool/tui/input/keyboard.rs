use super::*;

pub(super) fn handle_key(app: &mut AppState, key: KeyEvent) {
    match app.input_mode {
        InputMode::EditValue => match key.code {
            KeyCode::Esc => {
                app.input_mode = InputMode::Normal;
                app.input_buf.clear();
            }
            KeyCode::Enter => {
                let val = app.input_buf.clone();
                app.input_mode = InputMode::Normal;
                app.input_buf.clear();
                app.write_selected(&val);
            }
            KeyCode::Backspace => {
                app.input_buf.pop();
            }
            KeyCode::Char(c) => {
                app.input_buf.push(c);
            }
            _ => {}
        },
        InputMode::AddWatch => match key.code {
            KeyCode::Esc => {
                app.input_mode = InputMode::Normal;
                app.input_buf.clear();
            }
            KeyCode::Enter => {
                let spec = app.input_buf.clone();
                app.input_mode = InputMode::Normal;
                app.input_buf.clear();
                match make_entry_from_spec(&spec, app.transport, &app.symbols, app.mailbox_base) {
                    Ok((entry, binding)) => {
                        app.watches.push(WatchItem::new(entry, binding, true));
                        app.watch_table.select(Some(app.watches.len() - 1));
                        app.paused = false;
                        app.set_status(format!("已添加监控: {spec}"), false);
                    }
                    Err(e) => app.set_status(e, true),
                }
            }
            KeyCode::Backspace => {
                app.input_buf.pop();
            }
            KeyCode::Char(c) => {
                app.input_buf.push(c);
            }
            _ => {}
        },
        InputMode::FilterSymbols => match key.code {
            KeyCode::Esc => {
                app.symbol_query.clear();
                app.rebuild_symbol_filter();
                app.input_mode = InputMode::Normal;
            }
            KeyCode::Enter => {
                app.input_mode = InputMode::Normal;
            }
            KeyCode::Backspace => {
                app.symbol_query.pop();
                app.rebuild_symbol_filter();
            }
            KeyCode::Char(c) => {
                app.symbol_query.push(c);
                app.rebuild_symbol_filter();
            }
            _ => {}
        },
        InputMode::Normal => match key.code {
            KeyCode::Char('q') => app.should_quit = true,
            KeyCode::Char('1') => app.tab = TabKind::Monitor,
            KeyCode::Char('2') => app.tab = TabKind::Symbols,
            KeyCode::Char('3') => app.tab = TabKind::Discover,
            KeyCode::Tab => {
                app.tab = match app.tab {
                    TabKind::Monitor => TabKind::Symbols,
                    TabKind::Symbols => TabKind::Discover,
                    TabKind::Discover => TabKind::Monitor,
                };
            }
            KeyCode::BackTab => {
                app.tab = match app.tab {
                    TabKind::Monitor => TabKind::Discover,
                    TabKind::Symbols => TabKind::Monitor,
                    TabKind::Discover => TabKind::Symbols,
                };
            }
            KeyCode::Char(' ') if app.tab == TabKind::Monitor => app.toggle_pause(),
            KeyCode::Char('+') | KeyCode::Char('=') => {
                app.poll_hz = (app.poll_hz * 1.25).round().clamp(1.0, 200.0);
                app.set_status(format!("轮询频率设为 {:.0} Hz", app.poll_hz), false);
            }
            KeyCode::Char('-') => {
                app.poll_hz = (app.poll_hz / 1.25).round().clamp(1.0, 200.0);
                app.set_status(format!("轮询频率设为 {:.0} Hz", app.poll_hz), false);
            }
            KeyCode::Char('c') => app.toggle_connection(),
            KeyCode::Char('r') => {
                app.refresh_discovery();
            }
            KeyCode::Char('[') | KeyCode::Left if app.tab == TabKind::Discover => {
                app.discover_focus = match app.discover_focus {
                    DiscoverFocus::Sessions => DiscoverFocus::Adapters,
                    DiscoverFocus::Probes => DiscoverFocus::Sessions,
                    DiscoverFocus::Adapters => DiscoverFocus::Probes,
                };
            }
            KeyCode::Char(']') | KeyCode::Right if app.tab == TabKind::Discover => {
                app.discover_focus = match app.discover_focus {
                    DiscoverFocus::Sessions => DiscoverFocus::Probes,
                    DiscoverFocus::Probes => DiscoverFocus::Adapters,
                    DiscoverFocus::Adapters => DiscoverFocus::Sessions,
                };
            }
            KeyCode::Char('x') | KeyCode::Delete
                if app.tab == TabKind::Discover
                    && app.discover_focus == DiscoverFocus::Sessions =>
            {
                app.end_selected_session()
            }
            KeyCode::Char('b') if app.tab == TabKind::Discover => app.start_ethercat(),
            KeyCode::Char('a') if app.tab == TabKind::Monitor => {
                app.input_buf.clear();
                app.input_mode = InputMode::AddWatch;
            }
            KeyCode::Char('d') | KeyCode::Delete if app.tab == TabKind::Monitor => {
                app.remove_selected_watch()
            }
            KeyCode::Enter | KeyCode::Char('e') if app.tab == TabKind::Monitor => {
                app.edit_selected_watch()
            }
            KeyCode::Char('/') if app.tab == TabKind::Symbols => {
                app.input_mode = InputMode::FilterSymbols;
            }
            KeyCode::Enter | KeyCode::Char(' ') if app.tab == TabKind::Symbols => {
                app.toggle_symbol_watch();
            }
            KeyCode::Enter if app.tab == TabKind::Discover => app.select_target(),
            KeyCode::Up | KeyCode::Char('k') => app.move_selection(-1),
            KeyCode::Down | KeyCode::Char('j') => app.move_selection(1),
            KeyCode::PageUp if app.tab == TabKind::Symbols => app.move_selection(-20),
            KeyCode::PageDown if app.tab == TabKind::Symbols => app.move_selection(20),
            _ => {}
        },
    }
}
