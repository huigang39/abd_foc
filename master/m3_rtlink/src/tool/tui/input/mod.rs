mod keyboard;
mod mouse;
use super::{AppState, DiscoverFocus, InputMode, TabKind, WatchItem, make_entry_from_spec};
use crate::tool::terminal_ui::Help;
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};

pub(super) fn handle_event(app: &mut AppState, help: &mut Help, event: Event) {
    match event {
        Event::Mouse(mouse) if !help.open => mouse::handle_rtlink_mouse(app, mouse),
        Event::Key(key) if key.kind == KeyEventKind::Press => {
            if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
                app.should_quit = true;
            } else if !help.handle(key.code, app.input_mode != InputMode::Normal) {
                keyboard::handle_key(app, key);
            }
        }
        _ => {}
    }
}
