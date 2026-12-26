use super::*;

#[derive(Clone)]
pub(super) struct WatchItem {
    pub(super) entry: ObjectEntry,
    pub(super) binding: Option<ResolvedBinding>,
    pub(super) custom: bool,
    pub(super) latest: f64,
    pub(super) min_seen: f64,
    pub(super) max_seen: f64,
    pub(super) history: VecDeque<f64>,
    pub(super) last_error: Option<String>,
}

impl WatchItem {
    pub(super) fn new(entry: ObjectEntry, binding: Option<ResolvedBinding>, custom: bool) -> Self {
        Self {
            entry,
            binding,
            custom,
            latest: f64::NAN,
            min_seen: f64::INFINITY,
            max_seen: f64::NEG_INFINITY,
            history: VecDeque::with_capacity(160),
            last_error: None,
        }
    }

    pub(super) fn record(&mut self, val: f64) {
        self.latest = val;
        if val.is_finite() {
            self.min_seen = self.min_seen.min(val);
            self.max_seen = self.max_seen.max(val);
            if self.history.len() >= 160 {
                self.history.pop_front();
            }
            self.history.push_back(val);
            self.last_error = None;
        }
    }

    pub(super) fn binding_text(&self) -> String {
        match &self.binding {
            Some(ResolvedBinding::Memory {
                address, scalar, ..
            }) => {
                format!("0x{address:08X} ({})", scalar.label())
            }
            Some(ResolvedBinding::BusObject {
                index,
                subindex,
                scalar,
            }) => {
                format!("0x{index:04X}:0x{subindex:02X} ({})", scalar.label())
            }
            None => self
                .entry
                .effective_address()
                .map(str::to_owned)
                .or_else(|| self.entry.effective_symbol().map(str::to_owned))
                .or_else(|| self.entry.effective_index().map(str::to_owned))
                .or_else(|| {
                    self.entry
                        .effective_mailbox_offset()
                        .map(|off| format!("mbox+0x{off:02X}"))
                })
                .unwrap_or_else(|| "-".into()),
        }
    }

    pub(super) fn formatted_latest(&self) -> String {
        if !self.latest.is_finite() {
            return "-".into();
        }
        let v = self.entry.format_value(self.latest);
        let base = match v {
            Value::Bool(b) => {
                if b {
                    "true".into()
                } else {
                    "false".into()
                }
            }
            Value::String(s) => s,
            Value::Number(n) => n.to_string(),
            _ => format!("{:.4}", self.latest),
        };
        let with_unit = match self.entry.unit.as_deref().filter(|u| !u.is_empty()) {
            Some(u) => format!("{base} {u}"),
            None => base,
        };
        if let Some(lbl) = self.entry.enum_text(self.latest) {
            format!("{with_unit} ({lbl})")
        } else {
            with_unit
        }
    }
}

pub(super) fn make_entry_from_spec(
    raw: &str,
    transport: Option<TransportKind>,
    symbols: &[Arc<MemoryVariable>],
    mailbox_base: Option<u32>,
) -> Result<(ObjectEntry, Option<ResolvedBinding>), String> {
    let entry = ObjectEntry::parse_adhoc(raw, transport, Some(symbols))?;
    let binding =
        entry.resolve_for_transport_with_mailbox(transport, Some(symbols), mailbox_base)?;
    Ok((entry, Some(binding)))
}

impl AppState {
    pub(super) fn rebuild_symbol_filter(&mut self) {
        let q = self.symbol_query.trim().to_lowercase();
        self.filtered_symbols.clear();
        for (idx, var) in self.symbols.iter().enumerate() {
            if q.is_empty()
                || var.name.to_lowercase().contains(&q)
                || format!("0x{:08x}", var.address).contains(&q)
            {
                self.filtered_symbols.push(idx);
                if self.filtered_symbols.len() >= 2000 {
                    break;
                }
            }
        }
        if self.filtered_symbols.is_empty() {
            self.symbol_table.select(None);
        } else if self
            .symbol_table
            .selected()
            .is_none_or(|s| s >= self.filtered_symbols.len())
        {
            self.symbol_table.select(Some(0));
        }
    }

    pub(super) fn toggle_symbol_watch(&mut self) {
        let Some(row_idx) = self.symbol_table.selected() else {
            return;
        };
        let Some(&sym_idx) = self.filtered_symbols.get(row_idx) else {
            return;
        };
        let var = self.symbols[sym_idx].clone();
        if let Some(pos) = self
            .watches
            .iter()
            .position(|w| w.custom && w.entry.symbol.as_deref() == Some(var.name.as_str()))
        {
            self.watches.remove(pos);
            self.set_status(format!("已移除监控: {}", var.name), false);
            return;
        }
        let entry = ObjectEntry::from_symbol(&var, "ELF", true);
        let binding = ResolvedBinding::Memory {
            address: var.address,
            scalar: var.scalar,
            little_endian: var.little_endian,
        };
        self.watches
            .push(WatchItem::new(entry, Some(binding), true));
        if self.watch_table.selected().is_none() {
            self.watch_table.select(Some(0));
        }
        self.set_status(
            format!("已加入监控: {} (0x{:08X})", var.name, var.address),
            false,
        );
    }
    pub(super) fn edit_selected_watch(&mut self) {
        if let Some(sel) = self
            .watch_table
            .selected()
            .and_then(|i| self.watches.get(i))
        {
            if !sel.entry.writable {
                self.set_status("该条目为只读项", true);
            } else if sel.entry.data_type.eq_ignore_ascii_case("bool") {
                let next = if sel.latest != 0.0 && sel.latest.is_finite() {
                    "0"
                } else {
                    "1"
                };
                self.write_selected(next);
            } else {
                self.input_buf = if sel.latest.is_finite() {
                    format!("{}", sel.entry.clean_physical_float(sel.latest))
                } else {
                    String::new()
                };
                self.input_mode = InputMode::EditValue;
            }
        }
    }
    pub(super) fn remove_selected_watch(&mut self) {
        if let Some(sel) = self
            .watch_table
            .selected()
            .filter(|&i| i < self.watches.len())
        {
            if self.watches[sel].custom {
                let removed = self.watches.remove(sel);
                if self.watches.is_empty() {
                    self.watch_table.select(None);
                } else {
                    self.watch_table
                        .select(Some(sel.min(self.watches.len() - 1)));
                }
                self.set_status(
                    format!("已移除监控: {}", removed.entry.display_name()),
                    false,
                );
            } else {
                self.set_status("Profile 内置条目不可删除", true);
            }
        }
    }
}
