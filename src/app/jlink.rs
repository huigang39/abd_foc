use super::{Workbench, jobs::Outcome};
use crate::navigation::Mode;
use abd_core::{AppCommand, MemoryVariable, memory::MAX_WATCH_VARIABLES};
use abd_core::scope::Signal;
use std::{collections::HashSet, path::PathBuf, sync::Arc};

#[derive(Default)]
pub(crate) struct JlinkSetup {
    pub(super) symbols_context: String,
    pub(super) symbols_attempted: Option<PathBuf>,
    pub(super) symbols_manual: bool,
    pub(super) symbols_resolved: bool,
    pub target: rtlink::jlink::Target,
    pub path: Option<PathBuf>,
    pub variables: Vec<Arc<MemoryVariable>>,
    pub search: crate::search::Search,
    pub matching: Vec<usize>,
    pub(super) filtered_revision: Option<u64>,
    pub omitted: usize,
    pub monitored: Vec<Arc<MemoryVariable>>,
    pub only_monitored: bool,
    pub(super) available_ids: HashSet<u64>,
    pub watches: Vec<Arc<MemoryVariable>>,
    pub watch_error: Option<String>,
    pub(super) watches_initialized: bool,
    pub sampling_channels: Vec<String>,
}

impl JlinkSetup {
    pub fn requested_watches(&self, signals: &[Signal]) -> Vec<Arc<MemoryVariable>> {
        let mut ids = HashSet::new();
        self.monitored
            .iter()
            .chain(signals.iter().filter_map(|signal| match signal {
                Signal::Memory(variable) => Some(variable),
                _ => None,
            }))
            .filter(|variable| self.available_ids.contains(&variable.id) && ids.insert(variable.id))
            .cloned()
            .collect()
    }

    pub fn filter_variables(&mut self) {
        let revision = self.search.prepare();
        if self.filtered_revision == Some(revision) {
            return;
        }
        self.matching.clear();
        self.matching.extend(
            self.variables
                .iter()
                .enumerate()
                .filter_map(|(index, variable)| {
                    (self.search.is_match(&variable.name)
                        || self.search.is_match(&format!("0x{:08X}", variable.address))
                        || self.search.is_match(variable.scalar.label()))
                    .then_some(index)
                }),
        );
        self.filtered_revision = Some(revision);
    }
}

impl Workbench {
    pub(super) fn auto_load_symbols(&mut self, ctx: &crate::gui::Context) {
        let device_build = self.connected().then_some(self.runtime.snapshot.firmware_build.as_deref()).flatten();
        let context = format!("{:?}:{:?}:{:?}:{:?}", self.configuration.path, device_build, self.build.firmware_hex, self.build.symbols);
        if self.runtime.jlink.symbols_context != context {
            self.runtime.jlink.symbols_context = context;
            self.runtime.jlink.symbols_attempted = None;
            self.runtime.jlink.symbols_manual = false;
            self.runtime.jlink.symbols_resolved = false;
        }
        if self.busy() || self.runtime.jlink.symbols_manual || self.runtime.jlink.symbols_resolved { return; }
        self.runtime.jlink.symbols_resolved = true;
        let mut candidates = self.build.symbols.clone();
        if let Some(build) = device_build {
            candidates.retain(|(_, path)| super::firmware::symbol_build(path).as_deref() == Some(build));
            if candidates.is_empty() {
                if let Some(record) = self.build.firmware_history.iter().find(|record| record.build_id == build) {
                    if let Ok(hex) = record.hex(&crate::store::firmware::directory()) {
                        candidates = super::firmware::symbol_files(&hex);
                    }
                }
            }
        }
        if candidates.is_empty() && device_build.is_none() {
            candidates = super::firmware::symbol_files(&self.build_directory().join("build/foc.hex"));
        }
        candidates.sort_by_key(|(core, _)| (core != "CM7", core != "CM4"));
        let Some((_, path)) = candidates.into_iter().next() else { return; };
        if self.runtime.jlink.path.as_ref() == Some(&path) || self.runtime.jlink.symbols_attempted.as_ref() == Some(&path) { return; }
        self.runtime.jlink.symbols_attempted = Some(path.clone());
        self.load_symbols(path, ctx);
        self.runtime.jlink.symbols_manual = false;
    }

    pub(crate) fn watch_limit(&self) -> usize {
        if self.runtime.transport == rtlink::TransportKind::Ethercat {
            rtlink::ethercat::variables::MAX_VARIABLES
        } else {
            MAX_WATCH_VARIABLES
        }
    }
    pub(crate) fn load_symbols(&mut self, path: PathBuf, ctx: &crate::gui::Context) {
        self.runtime.jlink.symbols_manual = true;
        self.jobs
            .spawn(Mode::Operate, ctx, "读取变量", None, None, move || {
                match rtlink::jlink::symbols::load(&path) {
                    Ok(symbols) => Outcome::SymbolsLoaded(path, symbols),
                    Err(e) => Outcome::Failed(e),
                }
            });
    }

    pub(crate) fn select_symbols(&mut self, ctx: &crate::gui::Context) {
        self.runtime.jlink.symbols_manual = true;
        self.jobs
            .spawn(Mode::Operate, ctx, "读取变量", None, None, || {
                let Some(path) = rfd::FileDialog::new()
                    .set_title("加载固件符号")
                    .add_filter("固件符号", &["elf", "axf", "out"])
                    .pick_file()
                else {
                    return Outcome::Cancelled;
                };
                match rtlink::jlink::symbols::load(&path) {
                    Ok(symbols) => Outcome::SymbolsLoaded(path, symbols),
                    Err(error) => Outcome::Failed(error),
                }
            });
    }
    pub(crate) fn apply_symbols(
        &mut self,
        path: PathBuf,
        symbols: rtlink::jlink::symbols::Symbols,
    ) {
        let previous = self.scope.signals.items().to_vec();
        let ids: HashSet<_> = symbols.variables.iter().map(|v| v.id).collect();
        for signal in previous {
            if let Signal::Memory(v) = &signal
                && !ids.contains(&v.id)
            {
                self.scope.signals.remove(signal);
            }
        }
        self.runtime.jlink.path = Some(path);
        self.runtime.jlink.monitored.retain(|v| ids.contains(&v.id));
        self.runtime.jlink.available_ids = ids;
        self.runtime.jlink.variables = symbols.variables;
        self.runtime.jlink.omitted = symbols.omitted;
        self.runtime.jlink.search.query.text.clear();
        self.runtime.jlink.filtered_revision = None;
        self.sync_watches();
    }
    pub(crate) fn add_scope_signal(&mut self, signal: Signal, panel: Option<u64>, separate: bool) {
        if let Signal::Memory(variable) = &signal {
            let historical = !self.runtime.jlink.available_ids.contains(&variable.id)
                && self.scope.buffer.available_signals().contains(&signal);
            if !historical && !self.can_watch_variable(variable) {
                return;
            }
        }
        self.scope.signals.drop_on(signal, panel, separate);
        self.sync_watches();
    }
    fn can_watch_variable(&mut self, variable: &MemoryVariable) -> bool {
        if !self.runtime.jlink.available_ids.contains(&variable.id) {
            self.runtime_message("变量不属于当前符号文件，请重新选择。", true);
            return false;
        }
        let requested = self
            .runtime
            .jlink
            .requested_watches(self.scope.signals.items());
        let limit = self.watch_limit();
        if requested.len() >= limit && !requested.iter().any(|v| v.id == variable.id) {
            self.runtime_message(format!("最多同时采集 {limit} 个变量。"), true);
            return false;
        }
        if self.runtime.transport == rtlink::TransportKind::Ethercat
            && let Err(error) = rtlink::ethercat::variables::validate(&[Arc::new(variable.clone())])
        {
            self.runtime_message(error, true);
            return false;
        }
        true
    }
    pub(crate) fn monitor_variable(&mut self, variable: Arc<MemoryVariable>, selected: bool) {
        if selected {
            if !self.can_watch_variable(&variable) {
                return;
            }
            if !self
                .runtime
                .jlink
                .monitored
                .iter()
                .any(|v| v.id == variable.id)
            {
                self.runtime.jlink.monitored.push(variable);
            }
        } else {
            self.runtime.jlink.monitored.retain(|v| v.id != variable.id);
            self.scope.signals.remove(Signal::Memory(variable));
        }
        self.sync_watches();
    }
    pub(crate) fn sync_watches(&mut self) {
        let channels: Vec<_> = self
            .scope
            .signals
            .items()
            .iter()
            .filter(|signal| !matches!(signal, Signal::Memory(_) | Signal::Channel { .. }))
            .map(|signal| signal.csv_name().to_owned())
            .collect();
        if channels != self.runtime.jlink.sampling_channels
            && self
                .runtime
                .core
                .send(AppCommand::SetSamplingChannels(channels.clone()))
                .is_ok()
        {
            self.runtime.jlink.sampling_channels = channels;
        }
        let variables: Vec<_> = if matches!(
            self.runtime.transport,
            rtlink::TransportKind::Jlink | rtlink::TransportKind::Ethercat
        ) {
            self.runtime
                .jlink
                .requested_watches(self.scope.signals.items())
        } else {
            Vec::new()
        };
        let mismatch = self.connected() && self.runtime.snapshot.firmware_build.as_ref().is_some_and(|build|
            variables.iter().any(|variable| variable.image.as_ref().map_or(true, |image|
                image.build.iter().map(|b| format!("{b:02x}")).collect::<String>() != *build)));
        let variables = if mismatch { Vec::new() } else { variables };
        if variables != self.runtime.jlink.watches || !self.runtime.jlink.watches_initialized {
            let result = if self.runtime.transport == rtlink::TransportKind::Ethercat {
                let error = rtlink::ethercat::variables::validate(&variables).err();
                let request = if error.is_none() {
                    variables.clone()
                } else {
                    Vec::new()
                };
                self.runtime.jlink.watch_error = error;
                self.runtime
                    .ethercat
                    .controller
                    .send(rtlink::ethercat::session::Command::SetVariables(request))
            } else {
                self.runtime.jlink.watch_error = mismatch.then(|| "ELF 与设备固件不匹配，请加载对应版本。".into());
                self.runtime
                    .core
                    .send(AppCommand::SetWatches(variables.clone()))
            };
            if result.is_err() {
                return;
            }
            self.runtime.jlink.watches = variables;
            self.runtime.jlink.watches_initialized = true;
        }
    }
    pub(super) fn reset_watch_transport(&mut self) {
        self.runtime.jlink.watches.clear();
        self.runtime.jlink.watches_initialized = false;
    }
}


