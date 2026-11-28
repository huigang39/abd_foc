use super::{Workbench, jobs::Outcome};
use crate::navigation::Mode;
use rtcore::{AppCommand, MemoryVariable, memory::MAX_WATCH_VARIABLES};
use rtscope::Signal;
use std::{path::PathBuf, sync::Arc};

#[derive(Default)]
pub(crate) struct JlinkSetup {
    pub target: rtlink::jlink::Target,
    pub path: Option<PathBuf>,
    pub variables: Vec<Arc<MemoryVariable>>,
    pub search: String,
    pub omitted: usize,
    pub watches: Vec<Arc<MemoryVariable>>,
}
impl Workbench {
    pub(crate) fn load_symbols(&mut self, path: PathBuf, ctx: &eframe::egui::Context) {
        self.jobs
            .spawn(Mode::Operate, ctx, "读取变量", None, None, move || {
                match rtlink::jlink::symbols::load(&path) {
                    Ok(symbols) => Outcome::SymbolsLoaded(path, symbols),
                    Err(e) => Outcome::Failed(e),
                }
            });
    }
    pub(crate) fn apply_symbols(
        &mut self,
        path: PathBuf,
        symbols: rtlink::jlink::symbols::Symbols,
    ) {
        let previous = self.scope_signals.items().to_vec();
        for signal in previous {
            if let Signal::Memory(v) = &signal
                && !symbols.variables.iter().any(|new| new.id == v.id)
            {
                self.scope_signals.remove(signal);
            }
        }
        self.jlink.path = Some(path);
        self.jlink.variables = symbols.variables;
        self.jlink.omitted = symbols.omitted;
        self.jlink.search.clear();
        self.sync_watches();
    }
    pub(crate) fn add_scope_signal(&mut self, signal: Signal, panel: Option<u64>, separate: bool) {
        if matches!(signal, Signal::Memory(_))
            && !self.scope_signals.items().contains(&signal)
            && self
                .scope_signals
                .items()
                .iter()
                .filter(|s| matches!(s, Signal::Memory(_)))
                .count()
                >= MAX_WATCH_VARIABLES
        {
            self.runtime_message(format!("最多同时采集 {MAX_WATCH_VARIABLES} 个变量。"), true);
            return;
        }
        self.scope_signals.drop_on(signal, panel, separate);
        self.sync_watches();
    }
    pub(crate) fn sync_watches(&mut self) {
        let variables: Vec<_> = if self.transport == rtlink::TransportKind::Jlink {
            self.scope_signals
                .items()
                .iter()
                .filter_map(|s| match s {
                    Signal::Memory(v)
                        if self.jlink.variables.iter().any(|loaded| loaded.id == v.id) =>
                    {
                        Some(v.clone())
                    }
                    _ => None,
                })
                .collect()
        } else {
            Vec::new()
        };
        if variables != self.jlink.watches
            && self
                .core
                .send(AppCommand::SetWatches(variables.clone()))
                .is_ok()
        {
            self.jlink.watches = variables;
        }
    }
}
