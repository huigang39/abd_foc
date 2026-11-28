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
    word: Arc<AtomicU32>,
    outputs: Arc<Mutex<Vec<(bool, f64)>>>,
    switches: Arc<AtomicU32>,
}
impl DevicePort for Device {
    fn connect(&mut self, _: &RuntimeSettings) -> Result<(), String> {
        Ok(())
    }
    fn disconnect(&mut self) {}
    fn poll(&mut self, _: f64) -> Option<Sample> {
        Some(Sample::default())
    }
    fn set_output(&mut self, enabled: bool, _: ControlMode, target: f64) {
        self.outputs.lock().unwrap().push((enabled, target));
    }
    fn set_mode(&mut self, _: ControlMode) -> Result<(), String> {
        self.switches.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }
    fn observe(&self) -> Option<DeviceReport> {
        Some(DeviceReport {
            control_modes: ControlModes::from_word(self.word.load(Ordering::Relaxed)),
            mode: -10,
            calibrated: true,
            statusword: 0x21,
            ..Default::default()
        })
    }
}
fn wait(core: &CoreHandle, condition: impl Fn(&RuntimeSnapshot) -> bool) -> RuntimeSnapshot {
    let until = Instant::now() + Duration::from_secs(3);
    loop {
        let state = core.snapshot();
        if condition(&state) {
            return state;
        }
        assert!(Instant::now() < until, "timed out: {state:?}");
        thread::sleep(Duration::from_millis(1));
    }
}
#[test]
fn commands_require_live_mode_capabilities_and_disconnect_clears_them() {
    let word = Arc::new(AtomicU32::new(0));
    let outputs = Arc::new(Mutex::new(Vec::new()));
    let switches = Arc::new(AtomicU32::new(0));
    let core = CoreHandle::start(Box::new(Device {
        word: word.clone(),
        outputs: outputs.clone(),
        switches: switches.clone(),
    }));
    assert_eq!(core.snapshot().control_modes.modes().count(), 0);
    core.send(AppCommand::Connect(RuntimeSettings::default()))
        .unwrap();
    let state = wait(&core, |s| s.state == DeviceState::Ready);
    core.send(AppCommand::SetTarget(2.0)).unwrap();
    core.send(AppCommand::SetMode(ControlMode::Speed)).unwrap();
    core.send(AppCommand::Enable).unwrap();
    wait(&core, |s| s.sequence >= state.sequence + 3);
    assert!(outputs.lock().unwrap().is_empty());
    assert_eq!(switches.load(Ordering::Relaxed), 0);
    word.store(
        COMMISSIONING_CAPABILITIES_V1 | ControlModes::CURRENT_BIT,
        Ordering::Relaxed,
    );
    wait(&core, |s| s.control_modes.supports(ControlMode::Current));
    core.send(AppCommand::SetMode(ControlMode::Speed)).unwrap();
    core.send(AppCommand::SetTarget(1.5)).unwrap();
    wait(&core, |s| s.target == 1.5);
    assert_eq!(switches.load(Ordering::Relaxed), 0);
    assert_eq!(outputs.lock().unwrap().last(), Some(&(false, 1.5)));
    core.send(AppCommand::Disconnect).unwrap();
    let state = wait(&core, |s| s.state == DeviceState::Disconnected);
    assert_eq!(state.control_modes.modes().count(), 0);
    assert_eq!(state.telemetry.session, 0);
}
