use super::*;

impl AppState {
    pub(super) fn set_status(&mut self, msg: impl Into<String>, is_err: bool) {
        self.status_msg = msg.into();
        self.status_err = is_err;
    }

    pub(super) fn toggle_pause(&mut self) {
        self.paused = !self.paused;
        self.set_status(
            if self.paused {
                "已暂停实时轮询"
            } else {
                "已恢复实时轮询"
            },
            false,
        );
    }
    pub(super) fn move_selection(&mut self, delta: isize) {
        let (table, len) = match self.tab {
            TabKind::Monitor => (&mut self.watch_table, self.watches.len()),
            TabKind::Symbols => (&mut self.symbol_table, self.filtered_symbols.len()),
            TabKind::Discover => match self.discover_focus {
                DiscoverFocus::Sessions => (&mut self.session_table, self.discover_sessions.len()),
                DiscoverFocus::Probes => (&mut self.discover_table, self.discover_probes.len()),
                DiscoverFocus::Adapters => (&mut self.adapter_table, self.discover_adapters.len()),
            },
        };
        move_row(table, len, delta);
    }
}

fn move_row(table: &mut TableState, len: usize, delta: isize) {
    let selection = len.checked_sub(1).map(|last| {
        table
            .selected()
            .unwrap_or(0)
            .saturating_add_signed(delta)
            .min(last)
    });
    table.select(selection);
}

#[test]
fn empty_tables_and_page_steps_stay_in_bounds() {
    let mut table = TableState::default();
    move_row(&mut table, 4, 20);
    assert_eq!(table.selected(), Some(3));
    move_row(&mut table, 4, -20);
    assert_eq!(table.selected(), Some(0));
    move_row(&mut table, 0, 1);
    assert_eq!(table.selected(), None);
}
