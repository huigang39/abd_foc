use super::{Workbench, jobs::Outcome};
use eframe::egui;
use rtlink::ethercat::{
    Adapter, Esi, foe,
    session::{Command, Controller, Snapshot},
};
use std::{collections::VecDeque, path::PathBuf, sync::Arc};

pub struct Ethercat {
    pub controller: Arc<Controller>,
    pub connect_requested: bool,
    pub snapshot: Snapshot,
    pub logs: VecDeque<rtcore::RuntimeEvent>,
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
        let preferences = rtstore::load_ethercat_preferences();
        let mut esi = Esi {
            devices: codeforge::generator::ethercat::compatible_esi()
                .iter()
                .flat_map(|xml| Esi::parse(xml).unwrap_or_default().devices)
                .collect(),
        };
        let mut failures = Vec::new();
        for path in &preferences.esi_files {
            match Esi::read(path) {
                Ok(imported) => merge_esi(&mut esi, imported),
                Err(error) => failures.push(format!("{}：{error}", path.display())),
            }
        }
        let last_update = match rtstore::load_ethercat_update().and_then(|value| {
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
            last_notice: 0,
            last_sdo_revision: 0,
            adapters_checked: false,
            esi_files: preferences.esi_files,
            last_update,
            mappings: Vec::new(),
            restore_error: (!failures.is_empty()).then(|| {
                format!(
                    "部分 EtherCAT 数据无法恢复。\n\n技术详情：\n{}",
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
    pub(super) fn save_ethercat_preferences(&mut self) {
        if let Err(error) = rtstore::save_ethercat_preferences(&rtstore::EthercatPreferences {
            esi_files: self.ethercat.esi_files.clone(),
            interface: self.ethercat.interface.clone(),
            cycle_us: self.ethercat.cycle_us,
            dc: self.ethercat.dc,
        }) {
            self.runtime_message(error, true);
        }
    }
    pub fn ethercat_command(&mut self, command: Command) {
        if matches!(&command, Command::Scan(_) | Command::Start { .. }) {
            self.save_ethercat_preferences();
        }
        match self.ethercat.controller.send(command) {
            Ok(()) => self.ethercat.snapshot.busy = true,
            Err(error) => self.runtime_message(error, true),
        }
    }
    pub fn import_esi(&mut self, ctx: &egui::Context) {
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
    pub fn refresh_network_adapters(&mut self, ctx: &egui::Context) {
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
    pub fn choose_ota_firmware(&mut self, ctx: &egui::Context) {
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
        if let Some(error) = self.ethercat.restore_error.take() {
            self.runtime_message(error, true);
        }
        let running = self.ethercat.snapshot.running;
        self.ethercat.snapshot = self.ethercat.controller.snapshot();
        if self.ethercat.connect_requested && !self.ethercat.snapshot.busy {
            self.ethercat.connect_requested = false;
            if self.ethercat.snapshot.connected && !self.ethercat.snapshot.running {
                if self.ethercat.snapshot.slaves.len() == 1 {
                    self.ethercat.selected = self.ethercat.snapshot.slaves[0].position;
                    self.start_ethercat_communication();
                } else {
                    self.open_ethercat_settings();
                }
            }
        }
        if !running && self.ethercat.snapshot.running {
            self.ethercat.mappings = self.ethercat.snapshot.mappings.clone();
            self.show_ethercat_scope();
            if self.transport == rtlink::TransportKind::Ethercat
                && self.ethercat.snapshot.profile == rtlink::ethercat::profile::Kind::AbdFoc
            {
                self.command(rtcore::AppCommand::Connect(self.runtime_settings));
            }
        }
        let mut record_error = None;
        if !self.ethercat.snapshot.busy
            && let Some(receipt) = &self.ethercat.snapshot.update
            && self.ethercat.last_update.as_ref() != Some(receipt)
        {
            let result = serde_json::to_value(receipt)
                .map_err(|error| error.to_string())
                .and_then(|value| rtstore::save_ethercat_update(&value));
            self.ethercat.last_update = Some(receipt.clone());
            if let Err(error) = result {
                record_error = Some(format!("传输记录未保存。\n\n技术详情：\n{error}"));
            }
        }
        let state = &self.ethercat.snapshot;
        if state.output_revision != self.ethercat.last_output_revision {
            self.ethercat.last_output_revision = state.output_revision;
            self.ethercat.output_drafts.clear();
        }
        if state.sdo_revision != self.ethercat.last_sdo_revision {
            self.ethercat.last_sdo_revision = state.sdo_revision;
            self.ethercat.sdo_data = rtlink::ethercat::process::hex(&state.sdo_value);
        }
        if state.notice_id != self.ethercat.last_notice {
            self.ethercat.last_notice = state.notice_id;
            let (message, error) = (state.message.clone(), state.error);
            self.ethercat.logs.push_back(rtcore::RuntimeEvent {
                sequence: state.notice_id,
                level: if error {
                    rtcore::EventLevel::Error
                } else {
                    rtcore::EventLevel::Info
                },
                message: message.clone(),
            });
            while self.ethercat.logs.len() > 500 {
                self.ethercat.logs.pop_front();
            }
            self.runtime_message(message, error);
        }
        if let Some(error) = record_error {
            self.runtime_message(error, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rtlink::ethercat::profile::{Action, Kind, Profile};
    #[test]
    fn bundled_esi_preserves_legacy_layout_without_inventing_command_echo() {
        let devices = codeforge::generator::ethercat::compatible_esi()
            .into_iter()
            .flat_map(|xml| Esi::parse(&xml).unwrap().devices)
            .collect::<Vec<_>>();
        assert_eq!(devices.len(), 2);
        for (revision, bytes) in [(6, 100), (7, 132)] {
            let device = devices
                .iter()
                .find(|d| d.identity.revision == Some(revision))
                .unwrap();
            let rx = device.layout(true).unwrap();
            let tx = device.layout(false).unwrap();
            assert_eq!((rx.bytes(), tx.bytes()), (68, bytes));
            assert_eq!(Profile::new(device, rx, tx.clone()).kind, Kind::AbdFoc);
            let sample = rtlink::ethercat::telemetry::Decoder::new(Kind::AbdFoc, tx, &[])
                .unwrap()
                .decode(&vec![0; bytes])
                .unwrap();
            assert!(sample.command_speed_rpm.is_none());
            assert!(sample.command_iq_a.is_none());
            assert!(sample.command_mode.is_none());
            assert!(sample.command_controlword.is_none());
            assert!(sample.command_sequence.is_none());
            assert!(sample.command_live.is_none());
        }
    }

    #[test]
    fn generated_neo_esi_and_adapter_agree_on_layout_and_calibration() {
        let d = Esi::parse(&codeforge::generator::ethercat::esi())
            .unwrap()
            .devices
            .remove(0);
        let rx = d.layout(true).unwrap();
        let tx = d.layout(false).unwrap();
        assert_eq!((rx.bytes(), tx.bytes()), (68, 132));
        let mut feedback = vec![0; tx.bytes()];
        for (index, value) in [
            (0x2200, "255"),
            (0x2207, "0.1"),
            (0x2208, "0.8"),
            (0x220b, "48"),
            (0x2202, "123"),
            (0x2203, "5000"),
            (0x2300, "826559811"),
            (0x2301, "42"),
            (0x2303, "3"),
            (0x2304, "0.12"),
            (0x2305, "1.2"),
            (0x2306, "15"),
            (0x2307, "9"),
        ] {
            tx.entries
                .iter()
                .find(|e| e.index == index)
                .unwrap()
                .write(&mut feedback, value)
                .unwrap();
        }
        let sample = rtlink::ethercat::telemetry::Decoder::new(Kind::AbdFoc, tx.clone(), &[])
            .unwrap()
            .decode(&feedback)
            .unwrap();
        assert!((sample.speed_rpm - 0.9549296585).abs() < 1e-6);
        assert!((sample.iq_a - 0.8).abs() < 1e-6);
        assert_eq!(sample.bus_v, 48.0);
        assert_eq!(sample.device_sequence, 123);
        assert!(
            (sample.command_speed_rpm.unwrap() - 0.12 * 60.0 / std::f64::consts::TAU).abs() < 1e-6
        );
        assert!((sample.command_iq_a.unwrap() - 1.2).abs() < 1e-6);
        assert_eq!(sample.command_controlword, Some(15));
        assert_eq!(sample.command_mode, Some(9));
        assert_eq!(sample.command_sequence, Some(42));
        assert_eq!(sample.command_live, Some(true));
        assert!(!d.foe);
        let mut profile = Profile::new(&d, rx.clone(), tx.clone());
        assert_eq!(profile.kind, Kind::AbdFoc);
        let mut outputs = vec![0; rx.bytes()];
        let mut inputs = vec![0; tx.bytes()];
        for (index, value) in [
            (0x2300, 0x3144_4d43u32),
            (
                0x2309,
                rtcore::COMMISSIONING_CAPABILITIES_V1
                    | rtcore::CommissioningAction::ElectricalZero.capability_bit(),
            ),
        ] {
            tx.entries
                .iter()
                .find(|entry| entry.index == index)
                .unwrap()
                .write(&mut inputs, &value.to_string())
                .unwrap();
        }
        profile.initialize(&mut outputs).unwrap();
        assert!(profile.action(Action::Enable, &inputs).is_err());
        let value = |index, bytes: &[u8]| {
            rx.entries
                .iter()
                .find(|e| e.index == index)
                .unwrap()
                .read(bytes)
                .unwrap()
        };
        assert_eq!(value(0x6060, &outputs), "-10");
        profile
            .action(
                Action::Commission(rtcore::CommissioningAction::ElectricalZero),
                &inputs,
            )
            .unwrap();
        profile.update(&inputs, &mut outputs).unwrap();
        assert_eq!(value(0x2100, &outputs), "1");
        assert_eq!(value(0x2101, &outputs), "1");
        profile.update(&inputs, &mut outputs).unwrap();
        assert_eq!(value(0x2100, &outputs), "0");
        assert_eq!(value(0x2101, &outputs), "2");
        profile.action(Action::Disable, &inputs).unwrap();
        profile.update(&inputs, &mut outputs).unwrap();
        assert_eq!(value(0x2100, &outputs), "2");
        profile.update(&inputs, &mut outputs).unwrap();
        assert_eq!(value(0x2100, &outputs), "0");
    }
}
