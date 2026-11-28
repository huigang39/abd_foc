use rtcore::*;
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

struct Device {
    capabilities: Arc<AtomicU32>,
    requests: Arc<Mutex<Vec<CommissioningAction>>>,
    enabled: bool,
    ticks: u8,
}

impl DevicePort for Device {
    fn connect(&mut self, _: &RuntimeSettings) -> Result<(), String> {
        Ok(())
    }
    fn disconnect(&mut self) {}
    fn set_output(&mut self, enabled: bool, _: ControlMode, _: f64) {
        self.enabled = enabled;
    }
    fn poll(&mut self, _: f64) -> Option<Sample> {
        self.ticks = self.ticks.saturating_sub(1);
        Some(Sample::default())
    }
    fn observe(&self) -> Option<DeviceReport> {
        Some(DeviceReport {
            control_modes: ControlModes::from_word(COMMISSIONING_CAPABILITIES_V1 | 0xc0),
            commissioning: CommissioningCapabilities::from_word(
                self.capabilities.load(Ordering::Relaxed),
            ),
            statusword: if self.enabled { 0x27 } else { 0x21 },
            calibrated: true,
            calibrating: self.ticks > 0,
            calibration_progress: if self.ticks > 0 { 0.5 } else { 1.0 },
            ..Default::default()
        })
    }
    fn commission(&mut self, action: CommissioningAction) -> Result<(), String> {
        assert!(!self.enabled);
        self.requests.lock().unwrap().push(action);
        if action.is_calibration() {
            self.ticks = 8;
        }
        Ok(())
    }
}

fn wait(core: &CoreHandle, predicate: impl Fn(&RuntimeSnapshot) -> bool) -> RuntimeSnapshot {
    let until = Instant::now() + Duration::from_secs(3);
    loop {
        let snapshot = core.snapshot();
        if predicate(&snapshot) {
            return snapshot;
        }
        assert!(Instant::now() < until, "timed out: {snapshot:?}");
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn named_actions_follow_live_firmware_capabilities_and_clear_on_disconnect() {
    use CommissioningAction::*;
    let word = COMMISSIONING_CAPABILITIES_V1
        | ElectricalZero.capability_bit()
        | Gongwang.capability_bit()
        | OutputZero.capability_bit();
    let capabilities = Arc::new(AtomicU32::new(word));
    let requests = Arc::new(Mutex::new(Vec::new()));
    let core = CoreHandle::start(Box::new(Device {
        capabilities: capabilities.clone(),
        requests: requests.clone(),
        enabled: false,
        ticks: 0,
    }));
    core.send(AppCommand::Connect(RuntimeSettings::default()))
        .unwrap();
    let ready = wait(&core, |s| s.state == DeviceState::Ready);
    assert_eq!(
        ready.commissioning.actions().collect::<Vec<_>>(),
        vec![ElectricalZero, Gongwang, OutputZero]
    );

    core.send(AppCommand::Commission(Jingang)).unwrap();
    wait(&core, |s| s.sequence > ready.sequence);
    assert!(requests.lock().unwrap().is_empty());

    core.send(AppCommand::Commission(Gongwang)).unwrap();
    wait(&core, |s| {
        s.state == DeviceState::Calibrating && s.active_calibration == Some(Gongwang)
    });
    let complete = wait(&core, |s| {
        s.state == DeviceState::Ready && s.active_calibration.is_none()
    });
    assert!(
        complete
            .logs
            .iter()
            .any(|event| event.message == "弓望标定已完成。")
    );

    core.send(AppCommand::Commission(OutputZero)).unwrap();
    let zero = wait(&core, |s| s.sequence > complete.sequence);
    assert_eq!(zero.state, DeviceState::Ready);
    assert_eq!(*requests.lock().unwrap(), vec![Gongwang, OutputZero]);

    capabilities.store(COMMISSIONING_CAPABILITIES_V1, Ordering::Relaxed);
    let removed = wait(&core, |s| s.commissioning.actions().next().is_none());
    core.send(AppCommand::Commission(ElectricalZero)).unwrap();
    wait(&core, |s| s.sequence > removed.sequence);
    assert_eq!(requests.lock().unwrap().len(), 2);

    capabilities.store(word, Ordering::Relaxed);
    wait(&core, |s| s.commissioning.supports(ElectricalZero));
    core.send(AppCommand::Enable).unwrap();
    let enabled = wait(&core, |s| s.state == DeviceState::Enabled);
    core.send(AppCommand::Commission(ElectricalZero)).unwrap();
    wait(&core, |s| s.sequence > enabled.sequence);
    assert_eq!(requests.lock().unwrap().len(), 2);

    core.send(AppCommand::Disconnect).unwrap();
    let disconnected = wait(&core, |s| s.state == DeviceState::Disconnected);
    assert_eq!(disconnected.commissioning.actions().count(), 0);
    capabilities.store(
        COMMISSIONING_CAPABILITIES_V1 | Jingang.capability_bit(),
        Ordering::Relaxed,
    );
    core.send(AppCommand::Connect(RuntimeSettings::default()))
        .unwrap();
    let reconnected = wait(&core, |s| s.state == DeviceState::Ready);
    assert_eq!(
        reconnected.commissioning.actions().collect::<Vec<_>>(),
        vec![Jingang]
    );
}
