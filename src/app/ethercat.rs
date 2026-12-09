use super::{Workbench, jobs::Outcome};
use crate::gui;
use rtlink::ethercat::{
    Adapter, Esi, foe,
    session::{Command, Controller, Snapshot},
};
use std::{collections::VecDeque, path::PathBuf, sync::Arc};

pub struct Ethercat {
    pub controller: Arc<Controller>,
    pub connect_requested: bool,
    pub snapshot: Snapshot,
    pub logs: VecDeque<abd_core::RuntimeEvent>,
    pub adapters: Vec<Adapter>,
    pub interface: String,
    pub esi: Esi,
    pub selected: u16,
    pub profile: usize,
    pub tab: usize,
    pub cycle_us: u32,
    pub dc: bool,
    pub output_drafts: Vec<String>,
    pub control_mode: rtlink::ethercat::profile::ControlMode,
    pub target: f64,
    pub output_baseline: Vec<String>,
    pub last_output_revision: u64,
    pub firmware: Option<PathBuf>,
    pub firmware_hash: String,
    pub firmware_bytes: usize,
    pub firmware_preview: Option<rtlink::ethercat::update::ImageInfo>,
    pub remote_name: String,
    pub password: String,
    pub response_timeout_secs: u64,
    pub bootstrap: bool,
    pub sdo_index: String,
    pub sdo_sub: String,
    pub sdo_data: String,
    pub alias_draft: u16,
    pub alias_target: Option<rtlink::ethercat::Slave>,
    pub last_alias_revision: u64,
    pub last_notice: u64,
    pub last_sdo_revision: u64,
    pub adapters_checked: bool,
    pub esi_files: Vec<PathBuf>,
    pub restore_error: Option<String>,
    pub last_update: Option<rtlink::ethercat::update::Receipt>,
    pub mappings: Vec<rtlink::ethercat::telemetry::Mapping>,
}
impl Default for Ethercat {
    fn default() -> Self {
        let preferences = crate::store::load_ethercat_preferences();
        let mut esi = Esi {
            devices: rtcode::generator::ethercat::compatible_esi()
                .iter()
                .flat_map(|xml| Esi::parse(xml).unwrap_or_default().devices)
                .collect(),
        };
        merge_esi(
            &mut esi,
            Esi::parse(rtlink::ethercat::esi::FSANEO_XML).expect("bundled FSANeo ESI"),
        );
        let mut failures = Vec::new();
        for path in &preferences.esi_files {
            match Esi::read(path) {
                Ok(imported) => merge_esi(&mut esi, imported),
                Err(error) => failures.push(format!("{}：{error}", path.display())),
            }
        }
        let last_update = match crate::store::load_ethercat_update().and_then(|value| {
            value
                .map(serde_json::from_value)
                .transpose()
                .map_err(|error| format!("无法读取上次传输记录：{error}"))
        }) {
            Ok(receipt) => receipt,
            Err(error) => {
                failures.push(error);
                None
            }
        };
        Self {
            controller: Arc::new(Controller::new()),
            connect_requested: false,
            snapshot: Snapshot::default(),
            logs: VecDeque::new(),
            adapters: vec![],
            interface: preferences.interface,
            esi,
            selected: 1,
            profile: 0,
            tab: 0,
            cycle_us: preferences.cycle_us,
            dc: preferences.dc,
            output_drafts: vec![],
            control_mode: Default::default(),
            target: 0.0,
            output_baseline: vec![],
            last_output_revision: 0,
            firmware: None,
            firmware_hash: String::new(),
            firmware_bytes: 0,
            firmware_preview: None,
            remote_name: String::new(),
            password: String::new(),
            response_timeout_secs: 5,
            bootstrap: true,
            sdo_index: "0x6041".into(),
            sdo_sub: "0".into(),
            sdo_data: String::new(),
            alias_draft: 0,
            alias_target: None,
            last_alias_revision: 0,
            last_notice: 0,
            last_sdo_revision: 0,
            adapters_checked: false,
            esi_files: preferences.esi_files,
            last_update,
            mappings: Vec::new(),
            restore_error: (!failures.is_empty()).then(|| {
                format!(
                    "部分 EtherCAT 数据无法恢复。\n\n详情：\n{}",
                    failures.join("\n")
                )
            }),
        }
    }
}
pub fn merge_esi(catalog: &mut Esi, imported: Esi) {
    for device in imported.devices {
        catalog
            .devices
            .retain(|old| old.identity != device.identity);
        catalog.devices.push(device);
    }
}
impl Workbench {
    pub(crate) fn ethercat_frequency_hz(&self) -> f64 {
        1_000_000.0 / self.runtime.ethercat.cycle_us as f64
    }

    pub(crate) fn set_ethercat_frequency_hz(&mut self, hz: f64) {
        self.runtime.ethercat.cycle_us = (1_000_000.0 / hz.clamp(10.0, 10_000.0)).ceil() as u32;
        self.runtime.sample_rate_meter = Default::default();
        self.save_ethercat_preferences();
    }

    pub(crate) fn save_ethercat_preferences(&mut self) {
        if let Err(error) = crate::store::save_ethercat_preferences(&crate::store::EthercatPreferences {
            esi_files: self.runtime.ethercat.esi_files.clone(),
            interface: self.runtime.ethercat.interface.clone(),
            cycle_us: self.runtime.ethercat.cycle_us,
            dc: self.runtime.ethercat.dc,
        }) {
            self.runtime_message(error, true);
        }
    }
    pub fn ethercat_command(&mut self, command: Command) {
        if matches!(&command, Command::Scan(_) | Command::Disconnect) {
            self.runtime.ethercat.alias_target = None;
        }
        if matches!(&command, Command::Scan(_) | Command::Start { .. }) {
            self.save_ethercat_preferences();
            self.record_context("ethercat_connect_requested");
        }
        match self.runtime.ethercat.controller.send(command) {
            Ok(()) => self.runtime.ethercat.snapshot.busy = true,
            Err(error) => self.runtime_message(error, true),
        }
    }
    pub fn import_esi(&mut self, ctx: &gui::Context) {
        self.jobs.spawn(
            crate::navigation::Mode::Operate,
            ctx,
            "导入 ESI",
            None,
            None,
            || {
                let Some(path) = rfd::FileDialog::new()
                    .set_title("导入 EtherCAT ESI")
                    .add_filter("ESI XML", &["xml"])
                    .pick_file()
                else {
                    return Outcome::Cancelled;
                };
                match Esi::read(&path) {
                    Ok(esi) => Outcome::EsiLoaded(path, esi),
                    Err(error) => Outcome::Failed(error),
                }
            },
        );
    }
    pub fn refresh_network_adapters(&mut self, ctx: &gui::Context) {
        self.jobs.spawn(
            crate::navigation::Mode::Operate,
            ctx,
            "刷新网卡",
            None,
            None,
            || match rtlink::ethercat::adapters() {
                Ok(adapters) => Outcome::EthercatAdapters(adapters),
                Err(error) => Outcome::Failed(error),
            },
        );
    }
    pub fn choose_ota_firmware(&mut self, ctx: &gui::Context) {
        self.jobs.spawn(
            crate::navigation::Mode::Operate,
            ctx,
            "选择升级文件",
            None,
            None,
            || {
                let Some(path) = rfd::FileDialog::new()
                    .set_title("选择厂商升级文件")
                    .pick_file()
                else {
                    return Outcome::Cancelled;
                };
                match foe::Firmware::read(&path) {
                    Ok(file) => {
                        let preview = rtlink::ethercat::update::preview(&file);
                        Outcome::OtaFile(path, file.sha256, file.bytes.len(), preview)
                    }
                    Err(error) => Outcome::Failed(error),
                }
            },
        );
    }
    pub(super) fn poll_ethercat(&mut self) {
        if let Some(error) = self.runtime.ethercat.restore_error.take() {
            self.runtime_message(error, true);
        }
        let running = self.runtime.ethercat.snapshot.running;
        self.runtime.ethercat.snapshot = self.runtime.ethercat.controller.snapshot();
        if self.runtime.ethercat.connect_requested && !self.runtime.ethercat.snapshot.busy {
            self.runtime.ethercat.connect_requested = false;
            if self.runtime.ethercat.snapshot.connected && !self.runtime.ethercat.snapshot.running {
                if self.runtime.ethercat.snapshot.slaves.len() == 1 {
                    self.runtime.ethercat.selected =
                        self.runtime.ethercat.snapshot.slaves[0].position;
                    self.start_ethercat_communication();
                } else {
                    self.open_ethercat_settings();
                }
            }
        }
        if !running && self.runtime.ethercat.snapshot.running {
            self.runtime.ethercat.mappings = self.runtime.ethercat.snapshot.mappings.clone();
            self.show_ethercat_scope();
            if self.runtime.transport == rtlink::TransportKind::Ethercat
                && matches!(
                    self.runtime.ethercat.snapshot.profile,
                    rtlink::ethercat::profile::Kind::AbdFoc
                        | rtlink::ethercat::profile::Kind::FsaNeo
                )
            {
                self.command(abd_core::AppCommand::Connect(self.runtime.settings));
            }
        }
        let mut record_error = None;
        if !self.runtime.ethercat.snapshot.busy
            && let Some(receipt) = &self.runtime.ethercat.snapshot.update
            && self.runtime.ethercat.last_update.as_ref() != Some(receipt)
        {
            let result = serde_json::to_value(receipt)
                .map_err(|error| error.to_string())
                .and_then(|value| crate::store::save_ethercat_update(&value));
            self.runtime.ethercat.last_update = Some(receipt.clone());
            if let Err(error) = result {
                record_error = Some(abd_core::diagnostics::message("传输记录未保存", "", error));
            }
        }
        let state = &self.runtime.ethercat.snapshot;
        if state.output_revision != self.runtime.ethercat.last_output_revision {
            self.runtime.ethercat.last_output_revision = state.output_revision;
            self.runtime.ethercat.output_drafts.clear();
        }
        if state.sdo_revision != self.runtime.ethercat.last_sdo_revision {
            self.runtime.ethercat.last_sdo_revision = state.sdo_revision;
            self.runtime.ethercat.sdo_data = rtlink::ethercat::process::hex(&state.sdo_value);
        }
        if state.notice_id != self.runtime.ethercat.last_notice {
            self.runtime.ethercat.last_notice = state.notice_id;
            let (message, error) = (
                abd_core::diagnostics::ascii_punctuation(&state.message),
                state.error,
            );
            self.runtime.ethercat.logs.push_back(abd_core::RuntimeEvent {
                sequence: state.notice_id,
                timestamp: state.notice_time.unwrap_or_else(std::time::SystemTime::now),
                level: if error {
                    abd_core::EventLevel::Error
                } else {
                    abd_core::EventLevel::Info
                },
                message: message.clone(),
            });
            while self.runtime.ethercat.logs.len() > 500 {
                self.runtime.ethercat.logs.pop_front();
            }
            self.runtime_message(message, error);
        }
        if let Some(error) = record_error {
            self.runtime_message(error, true);
        }
    }
}


