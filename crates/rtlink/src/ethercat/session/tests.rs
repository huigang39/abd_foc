use super::*;
use crate::ethercat::{Esi, esi::InitCommand};
#[path = "runtime_tests.rs"]
mod runtime_tests;

fn description() -> DeviceDescription {
    Esi::parse(r##"<EtherCATInfo><Vendor><Id>1</Id></Vendor><Descriptions><Devices><Device><Type ProductCode="2" RevisionNo="3"/><Mailbox><CoE/></Mailbox><RxPdo Sm="2"><Index>#x1600</Index><Entry><Index>#x7000</Index><SubIndex>1</SubIndex><BitLen>8</BitLen><DataType>USINT</DataType></Entry></RxPdo><TxPdo Sm="3"><Index>#x1a00</Index><Entry><Index>#x6000</Index><SubIndex>1</SubIndex><BitLen>8</BitLen><DataType>USINT</DataType></Entry></TxPdo></Device></Devices></Descriptions></EtherCATInfo>"##).unwrap().devices.remove(0)
}
fn slave() -> Slave {
    Slave {
        position: 1,
        vendor: 1,
        product: 2,
        revision: 3,
        serial: 42,
        input_bits: 8,
        output_bits: 8,
        mailbox_protocols: 12,
        ..Slave::default()
    }
}
#[derive(Default)]
struct Record {
    neo: bool,
    neo_drop: bool,
    neo_hold_mode: bool,
    neo_faults: u32,
    neo_calibration: u32,
    events: Vec<&'static str>,
    fail_start: bool,
    fail_cycle: bool,
    outputs: Vec<Vec<u8>>,
    process_inputs: Option<Vec<u8>>,
    allow_update: bool,
    download_error: Option<String>,
    versions: std::collections::VecDeque<Vec<u8>>,
}
struct Mock {
    slaves: Vec<Slave>,
    record: Arc<Mutex<Record>>,
}
impl Mock {
    fn event(&self, name: &'static str) {
        self.record.lock().unwrap().events.push(name);
    }
}
impl Drop for Mock {
    fn drop(&mut self) {
        self.event("drop");
    }
}
impl Bus for Mock {
    fn slaves(&self) -> &[Slave] {
        &self.slaves
    }
    fn layout(&mut self, _: u16, output: bool, d: &DeviceDescription) -> Result<Layout, String> {
        d.layout(output)
    }
    fn map(&mut self) -> Result<(), String> {
        self.event("map");
        Ok(())
    }
    fn dc(&mut self, _: u16, _: u32, _: bool) -> Result<(), String> {
        self.event("dc");
        Ok(())
    }
    fn safe_op(&mut self) -> Result<(), String> {
        self.event("safeop");
        Ok(())
    }
    fn start(&mut self) -> Result<(), String> {
        self.event("start");
        if self.record.lock().unwrap().fail_start {
            Err("OP rejected".into())
        } else {
            Ok(())
        }
    }
    fn stop(&mut self) -> Result<(), String> {
        self.event("stop");
        Ok(())
    }
    fn write_outputs(&mut self, _: u16, bytes: &[u8]) -> Result<(), String> {
        self.record.lock().unwrap().outputs.push(bytes.into());
        Ok(())
    }
    fn exchange(&mut self) -> Result<(), String> {
        let mut record = self.record.lock().unwrap();
        if record.fail_cycle {
            Err("WKC mismatch".into())
        } else {
            if record.neo {
                runtime_tests::exchange(&mut record);
            }
            Ok(())
        }
    }
    fn inputs(&self, _: u16) -> Result<Vec<u8>, String> {
        Ok(self
            .record
            .lock()
            .unwrap()
            .process_inputs
            .clone()
            .unwrap_or_else(|| vec![17]))
    }
    fn sdo_read(&mut self, _: u16, index: u16, _: u8) -> Result<Vec<u8>, String> {
        if index == 0x100a
            && let Some(value) = self.record.lock().unwrap().versions.pop_front()
        {
            return Ok(value);
        }
        Ok(vec![1, 0])
    }
    fn sdo_write(&mut self, _: u16, _: u16, _: u8, _: &[u8]) -> Result<(), String> {
        self.event("sdo");
        Ok(())
    }
    fn download(
        &mut self,
        _: u16,
        firmware: &foe::Firmware,
        _: &foe::Options,
        mut report: impl FnMut(foe::Progress) -> bool,
    ) -> Result<(), String> {
        let record = self.record.lock().unwrap();
        assert!(record.allow_update, "unexpected firmware transfer");
        let error = record.download_error.clone();
        drop(record);
        self.event("download");
        if let Some(error) = error {
            report(foe::Progress {
                stage: foe::Stage::Transferring,
                acknowledged: 1,
                total: firmware.bytes.len(),
            });
            return Err(error);
        }
        report(foe::Progress {
            stage: foe::Stage::Transferred,
            acknowledged: firmware.bytes.len(),
            total: firmware.bytes.len(),
        });
        Ok(())
    }
}
fn controller(record: &Arc<Mutex<Record>>) -> Controller {
    let record = record.clone();
    Controller::with_factory(move |_| {
        Ok(Mock {
            slaves: vec![slave()],
            record: record.clone(),
        })
    })
}
fn wait(controller: &Controller, ready: impl Fn(&Snapshot) -> bool) -> Snapshot {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let s = controller.snapshot();
        if ready(&s) {
            return s;
        }
        assert!(Instant::now() < deadline, "worker stalled: {s:?}");
        thread::sleep(Duration::from_millis(2));
    }
}
fn scan(c: &Controller) {
    c.send(Command::Scan("mock".into())).unwrap();
    wait(c, |s| s.connected && !s.busy);
}
fn start(c: &Controller, d: DeviceDescription) {
    c.send(Command::Start {
        slave: 1,
        description: d,
        cycle_us: 1000,
        dc: false,
    })
    .unwrap();
}
#[test]
fn cyclic_capture_records_without_ui_and_reconnects_without_stale_feedback() {
    struct Sink(Arc<Mutex<Vec<rtcore::Sample>>>);
    impl rtcore::SampleSink for Sink {
        fn record(&mut self, sample: rtcore::Sample) -> Result<(), String> {
            self.0.lock().unwrap().push(sample);
            Ok(())
        }
    }
    let record = Arc::new(Mutex::new(Record::default()));
    let captured = Arc::new(Mutex::new(Vec::new()));
    let c = controller(&record);
    c.set_sample_sink(Box::new(Sink(captured.clone())));
    scan(&c);
    start(&c, description());
    wait(&c, |s| s.running && !s.busy && s.cycles > 10);
    c.send(Command::SetTelemetry(vec![Mapping {
        channel: super::super::telemetry::Channel::Current,
        index: 0x6000,
        subindex: 1,
        scale: 0.1,
        offset: 0.0,
    }]))
    .unwrap();
    let active = wait(&c, |s| {
        !s.busy && s.cycles > 40 && (s.telemetry.iq_a - 1.7).abs() < 1e-6
    });
    assert!(active.telemetry.command_iq_a.is_none());
    record.lock().unwrap().fail_cycle = true;
    let stopped = wait(&c, |s| !s.running && !s.connected);
    assert!(stopped.error);
    let samples = c.drain_samples();
    assert!(samples.len() > 10);
    assert!(
        samples
            .windows(2)
            .all(|v| v[0].time < v[1].time && v[0].session == v[1].session)
    );
    assert!(samples.iter().all(|s| (s.iq_a - 1.7).abs() < 1e-6));
    assert_eq!(captured.lock().unwrap().len() as u64, stopped.cycles);
    assert!(c.drain_samples().is_empty());
    record.lock().unwrap().fail_cycle = false;
    scan(&c);
    start(&c, description());
    let restarted = wait(&c, |s| s.running && s.cycles > 10 && !s.busy);
    assert_ne!(restarted.telemetry.session, active.telemetry.session);
    assert!(restarted.telemetry.iq_a.is_nan());
    c.send(Command::Stop).unwrap();
    wait(&c, |s| !s.running && !s.busy);
    let samples = c.drain_samples();
    assert!(
        samples
            .iter()
            .all(|s| s.session == restarted.telemetry.session)
    );
    assert!(samples.iter().all(|s| s.iq_a.is_nan()));
}
#[test]
fn control_commands_follow_device_mode_and_drop_the_bus_if_it_changes() {
    let record = Arc::new(Mutex::new(Record {
        process_inputs: Some(vec![0x40, 0, 0]),
        ..Default::default()
    }));
    let events = record.clone();
    let c = Controller::with_factory(move |_| {
        Ok(Mock {
            slaves: vec![Slave {
                input_bits: 24,
                output_bits: 56,
                ..slave()
            }],
            record: events.clone(),
        })
    });
    scan(&c);
    let d = Esi::parse(r##"<EtherCATInfo><Vendor><Id>1</Id></Vendor><Descriptions><Devices><Device><Type ProductCode="2" RevisionNo="3"/><Mailbox><CoE/></Mailbox><RxPdo Sm="2"><Index>#x1600</Index><Entry><Index>#x6040</Index><SubIndex>0</SubIndex><BitLen>16</BitLen><DataType>UINT</DataType></Entry><Entry><Index>#x6060</Index><SubIndex>0</SubIndex><BitLen>8</BitLen><DataType>SINT</DataType></Entry><Entry><Index>#x60FF</Index><SubIndex>0</SubIndex><BitLen>32</BitLen><DataType>DINT</DataType></Entry></RxPdo><TxPdo Sm="3"><Index>#x1a00</Index><Entry><Index>#x6041</Index><SubIndex>0</SubIndex><BitLen>16</BitLen><DataType>UINT</DataType></Entry><Entry><Index>#x6061</Index><SubIndex>0</SubIndex><BitLen>8</BitLen><DataType>SINT</DataType></Entry></TxPdo></Device></Devices></Descriptions></EtherCATInfo>"##).unwrap().devices.remove(0);
    start(&c, d);
    wait(&c, |s| s.running && !s.busy);
    c.send(Command::EnableControl(ControlMode::Velocity))
        .unwrap();
    let pending = wait(&c, |s| !s.busy && s.outputs[2] == 9 && s.cycles > 5);
    assert_eq!(&pending.outputs[..2], &[0, 0]);
    for (state, word) in [(0x40, 6), (0x21, 7), (0x23, 15)] {
        record.lock().unwrap().process_inputs = Some(vec![state, 0, 9]);
        wait(&c, |s| s.outputs[0] == word);
    }
    record.lock().unwrap().process_inputs = Some(vec![0x27, 0, 9]);
    wait(&c, |s| s.inputs[0] == 0x27);
    c.send(Command::Target(-456.0)).unwrap();
    let submitted = wait(&c, |s| {
        !s.busy && s.outputs[3..7] == (-456i32).to_le_bytes()
    });
    assert!(submitted.running);
    c.send(Command::Target(f64::NAN)).unwrap();
    let rejected = wait(&c, |s| !s.busy && s.error);
    assert!(rejected.running);
    assert_eq!(&rejected.outputs[3..7], &(-456i32).to_le_bytes());
    record.lock().unwrap().process_inputs = Some(vec![0x27, 0, 10]);
    let stopped = wait(&c, |s| !s.connected && !s.running);
    assert!(stopped.outputs.iter().all(|b| *b == 0));
    assert!(record.lock().unwrap().events.contains(&"drop"));
}
#[test]
fn startup_configures_dc_before_safeop_and_rebuilds_after_stop() {
    let record = Arc::new(Mutex::new(Record::default()));
    let c = controller(&record);
    scan(&c);
    let mut d = description();
    d.init_commands = vec![
        InitCommand {
            transition: "PS".into(),
            index: 0x8000,
            subindex: 0,
            data: vec![1],
        },
        InitCommand {
            transition: "SO".into(),
            index: 0x8001,
            subindex: 0,
            data: vec![2],
        },
    ];
    start(&c, d);
    wait(&c, |s| s.running && !s.busy && s.cycles > 0);
    assert_eq!(
        record.lock().unwrap().events,
        ["sdo", "map", "dc", "safeop", "sdo", "start"]
    );
    assert_eq!(record.lock().unwrap().outputs.first().unwrap(), &[0]);
    c.send(Command::Stop).unwrap();
    wait(&c, |s| !s.running && !s.busy);
    start(&c, description());
    wait(&c, |s| s.running && !s.busy);
    assert_eq!(
        record
            .lock()
            .unwrap()
            .events
            .iter()
            .filter(|e| **e == "map")
            .count(),
        2
    );
}
#[test]
fn mapping_and_cycle_failures_release_the_session() {
    for start_failure in [true, false] {
        let record = Arc::new(Mutex::new(Record {
            fail_start: start_failure,
            fail_cycle: !start_failure,
            ..Record::default()
        }));
        let c = controller(&record);
        scan(&c);
        start(&c, description());
        let s = wait(&c, |s| s.error && !s.busy);
        assert!(!s.connected && !s.running);
        assert!(s.outputs.iter().all(|b| *b == 0));
        assert!(record.lock().unwrap().events.contains(&"drop"));
    }
}
#[test]
fn wrong_identity_is_rejected_before_any_startup_write() {
    let record = Arc::new(Mutex::new(Record::default()));
    let c = controller(&record);
    scan(&c);
    let mut d = description();
    d.identity.product = 999;
    d.init_commands.push(InitCommand {
        transition: "PS".into(),
        index: 0x8000,
        subindex: 0,
        data: vec![1],
    });
    start(&c, d);
    wait(&c, |s| s.error && !s.busy);
    assert_eq!(record.lock().unwrap().events, ["drop"]);
}
#[test]
fn topology_change_in_another_slave_prevents_upgrade() {
    let target = slave();
    let mut other = slave();
    other.position = 2;
    other.serial = 56;
    let expected = vec![target.clone(), other];
    let mut actual = expected.clone();
    validate_topology(&actual, &expected, &target).unwrap();
    actual[1].serial = 57;
    assert!(validate_topology(&actual, &expected, &target).is_err());
    assert!(validate_topology(&expected[..1], &expected, &target).is_err());
}
#[test]
fn unsupported_startup_commands_block_pdo_but_leave_the_esi_importable() {
    let mut d = description();
    d.startup_error = Some("unsupported startup".into());
    assert!(validate_start(&slave(), &d).is_err());
}
#[test]
fn worker_panic_finishes_with_a_visible_error() {
    let c =
        Controller::with_factory(|_| -> Result<Mock, String> { panic!("injected open failure") });
    c.send(Command::Scan("mock".into())).unwrap();
    let state = wait(&c, |s| s.error && !s.busy);
    assert!(!state.connected);
    assert!(state.message.contains("意外中断"));
}
#[test]
fn invalid_output_edit_keeps_the_previous_outputs_and_session() {
    let record = Arc::new(Mutex::new(Record::default()));
    let c = controller(&record);
    scan(&c);
    start(&c, description());
    wait(&c, |s| s.running && !s.busy);
    c.send(Command::Outputs(vec![(0, "23".into())])).unwrap();
    wait(&c, |s| s.output_revision == 1 && !s.busy);
    c.send(Command::Outputs(vec![(0, "256".into())])).unwrap();
    let s = wait(&c, |s| s.error && !s.busy);
    assert!(s.running && s.connected);
    assert_eq!(s.outputs, [23]);
}

struct TempFirmware(PathBuf);
impl TempFirmware {
    fn new() -> Self {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "rtlink-ethercat-ota-test-{}-{nonce}.bin",
            std::process::id()
        ));
        std::fs::write(&path, [1, 2, 3, 4]).unwrap();
        Self(path)
    }
}
impl Drop for TempFirmware {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
fn update_file(c: &Controller, path: &TempFirmware) {
    c.send(Command::Update {
        interface: "mock".into(),
        expected: slave(),
        topology: vec![slave()],
        path: path.0.clone(),
        expected_sha256: foe::Firmware::read(&path.0).unwrap().sha256,
        options: foe::Options {
            remote_name: "vendor.bin".into(),
            ..Default::default()
        },
    })
    .unwrap();
}
#[test]
fn final_ack_is_not_installation_and_rescanning_keeps_the_receipt() {
    let record = Arc::new(Mutex::new(Record {
        allow_update: true,
        versions: [
            b"1.0".to_vec(),
            b"1.0".to_vec(),
            b"2.0".to_vec(),
            b"0".to_vec(),
        ]
        .into(),
        ..Default::default()
    }));
    let c = controller(&record);
    scan(&c);
    let file = TempFirmware::new();
    update_file(&c, &file);
    let s = wait(&c, |s| !s.busy);
    assert!(!s.error, "{}", s.message);
    let receipt = s.update.unwrap();
    assert!(receipt.transferred);
    assert_eq!(receipt.acknowledged, 4);
    assert_eq!(receipt.verification(), update::Verification::Pending);
    assert!(receipt.status().contains("升级未确认"));
    scan(&c);
    assert_eq!(c.snapshot().update.as_ref(), Some(&receipt));
    for outcome in [
        update::Verification::Unchanged,
        update::Verification::Changed,
        update::Verification::Unavailable,
    ] {
        c.send(Command::CheckUpdate(Box::new(receipt.clone())))
            .unwrap();
        let s = wait(&c, |s| !s.busy);
        assert_eq!(s.update.unwrap().verification(), outcome);
    }
    assert_eq!(
        record
            .lock()
            .unwrap()
            .events
            .iter()
            .filter(|e| **e == "download")
            .count(),
        1
    );
}
#[test]
fn failed_transfer_records_the_partial_ack_and_never_allows_verification() {
    let record = Arc::new(Mutex::new(Record {
        allow_update: true,
        download_error: Some("disk full".into()),
        ..Default::default()
    }));
    let c = controller(&record);
    scan(&c);
    let file = TempFirmware::new();
    update_file(&c, &file);
    let s = wait(&c, |s| !s.busy);
    assert!(s.error);
    let receipt = s.update.unwrap();
    assert!(!receipt.transferred);
    assert_eq!(receipt.acknowledged, 1);
    assert_eq!(receipt.transfer_error.as_deref(), Some("disk full"));
    c.send(Command::CheckUpdate(Box::new(receipt))).unwrap();
    let s = wait(&c, |s| !s.busy);
    assert!(s.error && s.message.contains("传输未完成"));
}
#[test]
fn restored_receipt_checks_versions_without_repeating_a_download() {
    let record = Arc::new(Mutex::new(Record {
        allow_update: true,
        versions: [b"v1".to_vec(), b"v2".to_vec()].into(),
        ..Default::default()
    }));
    let c = controller(&record);
    let file = TempFirmware::new();
    update_file(&c, &file);
    let receipt = wait(&c, |s| !s.busy).update.unwrap();
    drop(c);
    let c = controller(&record);
    c.send(Command::CheckUpdate(Box::new(receipt.clone())))
        .unwrap();
    let s = wait(&c, |s| !s.busy);
    assert_eq!(
        s.update.unwrap().verification(),
        update::Verification::Changed
    );
    let mut other = slave();
    other.serial += 1;
    assert!(!receipt.matches_device(&other));
    other.serial = slave().serial;
    other.revision += 1;
    assert!(receipt.matches_device(&other));
    let c = Controller::with_factory(move |_| {
        Ok(Mock {
            slaves: vec![Slave {
                serial: 999,
                ..slave()
            }],
            record: record.clone(),
        })
    });
    c.send(Command::CheckUpdate(Box::new(receipt))).unwrap();
    let s = wait(&c, |s| !s.busy);
    assert!(s.error);
    assert!(s.update.unwrap().version_after.is_none());
}
