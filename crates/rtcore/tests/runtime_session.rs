use rtcore::*;
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

struct BrokenLink {
    disconnected: Arc<AtomicBool>,
}

struct IncompleteConnection {
    held: Arc<AtomicBool>,
    attempts: usize,
}

impl DevicePort for IncompleteConnection {
    fn connect(&mut self, _: &RuntimeSettings) -> Result<(), String> {
        if self.held.swap(true, Ordering::SeqCst) {
            return Err("connection still held".into());
        }
        self.attempts += 1;
        if self.attempts <= 3 {
            Err(format!("handshake interrupted {}", self.attempts))
        } else {
            Ok(())
        }
    }
    fn disconnect(&mut self) {
        self.held.store(false, Ordering::SeqCst);
    }
    fn set_output(&mut self, enabled: bool, _: ControlMode, target: f64) {
        assert!(!enabled && target == 0.0);
    }
    fn poll(&mut self, _: f64) -> Option<Sample> {
        None
    }
}

#[test]
fn failed_handshakes_release_the_transport_before_retry() {
    let held = Arc::new(AtomicBool::new(false));
    let core = CoreHandle::start(Box::new(IncompleteConnection {
        held: held.clone(),
        attempts: 0,
    }));
    for attempt in 1..=3 {
        core.send(AppCommand::Connect(RuntimeSettings::default()))
            .unwrap();
        let message = format!("handshake interrupted {attempt}");
        let snapshot = wait_for(&core, |s| {
            s.logs.iter().any(|event| event.message == message)
        });
        assert_eq!(snapshot.state, DeviceState::Disconnected);
        assert!(!held.load(Ordering::SeqCst));
    }
    core.send(AppCommand::Connect(RuntimeSettings::default()))
        .unwrap();
    wait_for(&core, |s| s.state == DeviceState::Connected);
    assert!(held.load(Ordering::SeqCst));
    core.send(AppCommand::Disconnect).unwrap();
    wait_for(&core, |s| s.state == DeviceState::Disconnected);
    assert!(!held.load(Ordering::SeqCst));
}

struct UpdatingFeedback {
    ready: Arc<AtomicBool>,
    polled: Arc<AtomicBool>,
}

impl DevicePort for UpdatingFeedback {
    fn connect(&mut self, _: &RuntimeSettings) -> Result<(), String> {
        Ok(())
    }
    fn disconnect(&mut self) {}
    fn set_output(&mut self, _: bool, _: ControlMode, _: f64) {}
    fn poll(&mut self, _: f64) -> Option<Sample> {
        self.polled.store(true, Ordering::SeqCst);
        self.ready.load(Ordering::SeqCst).then_some(Sample {
            bus_v: 48.0,
            ..Default::default()
        })
    }
}

#[test]
fn updating_feedback_skips_the_sample_without_disconnect_or_fabricated_data() {
    let ready = Arc::new(AtomicBool::new(false));
    let polled = Arc::new(AtomicBool::new(false));
    let core = CoreHandle::start(Box::new(UpdatingFeedback {
        ready: ready.clone(),
        polled: polled.clone(),
    }));
    core.send(AppCommand::Connect(RuntimeSettings::default()))
        .unwrap();
    wait_for(&core, |s| {
        s.state == DeviceState::Connected && polled.load(Ordering::SeqCst)
    });
    assert!(core.drain_samples().is_empty());
    ready.store(true, Ordering::SeqCst);
    let snapshot = wait_for(&core, |s| s.telemetry.bus_v == 48.0);
    assert_eq!(snapshot.state, DeviceState::Connected);
    assert!(
        core.drain_samples()
            .iter()
            .all(|sample| sample.bus_v == 48.0)
    );
    ready.store(false, Ordering::SeqCst);
    core.send(AppCommand::Disconnect).unwrap();
    wait_for(&core, |s| s.state == DeviceState::Disconnected);
}

#[derive(Default)]
struct Captured {
    connections: Vec<RuntimeSettings>,
    outputs: Vec<(bool, ControlMode, f64)>,
    reject_mode_changes: bool,
}

struct StandaloneDevice {
    captured: Arc<Mutex<Captured>>,
    calibration_ticks: Option<u8>,
    enabled: bool,
}

impl DevicePort for StandaloneDevice {
    fn connect(&mut self, settings: &RuntimeSettings) -> Result<(), String> {
        self.captured.lock().unwrap().connections.push(*settings);
        Ok(())
    }
    fn disconnect(&mut self) {}
    fn set_mode(&mut self, mode: ControlMode) -> Result<(), String> {
        if self.captured.lock().unwrap().reject_mode_changes {
            return Err("设备拒绝切换模式".into());
        }
        self.set_output(false, mode, 0.0);
        Ok(())
    }
    fn set_output(&mut self, enabled: bool, mode: ControlMode, target: f64) {
        self.enabled = enabled;
        self.captured
            .lock()
            .unwrap()
            .outputs
            .push((enabled, mode, target));
    }
    fn poll(&mut self, _: f64) -> Option<Sample> {
        if let Some(ticks) = &mut self.calibration_ticks {
            *ticks = ticks.saturating_add(1);
        }
        Some(Sample::default())
    }
    fn commission(&mut self, action: CommissioningAction) -> Result<(), String> {
        assert_eq!(action, CommissioningAction::ElectricalZero);
        self.calibration_ticks = Some(0);
        Ok(())
    }
    fn observe(&self) -> Option<DeviceReport> {
        Some(DeviceReport {
            control_modes: ControlModes::from_word(COMMISSIONING_CAPABILITIES_V1 | 0xc0),
            commissioning: CommissioningCapabilities::from_word(
                COMMISSIONING_CAPABILITIES_V1
                    | CommissioningAction::ElectricalZero.capability_bit(),
            ),
            statusword: if self.enabled { 0x27 } else { 0x21 },
            calibrating: self.calibration_ticks.is_some_and(|ticks| ticks < 2),
            calibrated: self.calibration_ticks.is_some_and(|ticks| ticks >= 2),
            ..Default::default()
        })
    }
}

fn wait_for(core: &CoreHandle, condition: impl Fn(&RuntimeSnapshot) -> bool) -> RuntimeSnapshot {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let state = core.snapshot();
        if condition(&state) {
            return state;
        }
        assert!(Instant::now() < deadline, "state did not settle: {state:?}");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn standalone_control_stages_targets_while_disabled_without_software_limits() {
    for mode in [ControlMode::Speed, ControlMode::Current] {
        let captured = Arc::new(Mutex::new(Captured::default()));
        let core = CoreHandle::start(Box::new(StandaloneDevice {
            captured: captured.clone(),
            calibration_ticks: None,
            enabled: false,
        }));
        let settings = RuntimeSettings { mode };
        core.send(AppCommand::Connect(settings)).unwrap();
        wait_for(&core, |s| s.state == DeviceState::Connected);
        assert_eq!(captured.lock().unwrap().connections[0].mode, mode);
        let target = if mode == ControlMode::Speed {
            1500.0
        } else {
            2.5
        };
        core.send(AppCommand::SetTarget(target)).unwrap();
        wait_for(&core, |s| {
            s.target == target && s.state == DeviceState::Connected
        });
        assert_eq!(
            captured.lock().unwrap().outputs.last(),
            Some(&(false, mode, target))
        );
        core.send(AppCommand::Commission(CommissioningAction::ElectricalZero))
            .unwrap();
        wait_for(&core, |s| s.state == DeviceState::Ready);
        core.send(AppCommand::Enable).unwrap();
        wait_for(&core, |s| s.state == DeviceState::Enabled);
        let target = -target;
        core.send(AppCommand::SetTarget(target)).unwrap();
        let accepted = wait_for(&core, |s| s.target == target);
        for rejected in [f64::MAX, f64::NAN, f64::INFINITY] {
            core.send(AppCommand::SetTarget(rejected)).unwrap();
        }
        let rejected = wait_for(&core, |s| s.sequence >= accepted.sequence + 3);
        assert_eq!(rejected.target, target);
        assert!(
            captured
                .lock()
                .unwrap()
                .outputs
                .iter()
                .all(|(_, _, v)| v.is_finite() && v.abs() <= f32::MAX as f64)
        );
        core.send(AppCommand::Disable).unwrap();
        wait_for(&core, |s| s.state == DeviceState::Ready && s.target == 0.0);
        assert_eq!(
            captured.lock().unwrap().outputs.last(),
            Some(&(false, mode, 0.0))
        );
    }
}

#[test]
fn mode_changes_require_stopped_output_and_clear_the_target() {
    let captured = Arc::new(Mutex::new(Captured::default()));
    let core = CoreHandle::start(Box::new(StandaloneDevice {
        captured: captured.clone(),
        calibration_ticks: None,
        enabled: false,
    }));
    core.send(AppCommand::Connect(RuntimeSettings {
        mode: ControlMode::Current,
    }))
    .unwrap();
    wait_for(&core, |s| s.state == DeviceState::Connected);
    core.send(AppCommand::SetMode(ControlMode::Speed)).unwrap();
    wait_for(&core, |s| {
        s.mode == ControlMode::Speed && s.state == DeviceState::Connected
    });
    core.send(AppCommand::SetMode(ControlMode::Current))
        .unwrap();
    wait_for(&core, |s| {
        s.mode == ControlMode::Current && s.state == DeviceState::Connected
    });
    core.send(AppCommand::Commission(CommissioningAction::ElectricalZero))
        .unwrap();
    wait_for(&core, |s| s.state == DeviceState::Ready);
    core.send(AppCommand::SetTarget(0.4)).unwrap();
    wait_for(&core, |s| s.target == 0.4);
    core.send(AppCommand::SetMode(ControlMode::Speed)).unwrap();
    let changed = wait_for(&core, |s| s.mode == ControlMode::Speed);
    assert_eq!(changed.target, 0.0);
    assert_eq!(changed.state, DeviceState::Ready);
    assert_eq!(captured.lock().unwrap().connections.len(), 1);
    core.send(AppCommand::SetTarget(1.0)).unwrap();
    wait_for(&core, |s| s.target == 1.0);
    core.send(AppCommand::Enable).unwrap();
    let enabled = wait_for(&core, |s| s.state == DeviceState::Enabled);
    core.send(AppCommand::SetMode(ControlMode::Current))
        .unwrap();
    let rejected = wait_for(&core, |s| s.sequence > enabled.sequence);
    assert_eq!(rejected.mode, ControlMode::Speed);
    assert_eq!(rejected.target, 1.0);
    core.send(AppCommand::Disable).unwrap();
    wait_for(&core, |s| s.state == DeviceState::Ready);
    core.send(AppCommand::SetMode(ControlMode::Current))
        .unwrap();
    let changed = wait_for(&core, |s| s.mode == ControlMode::Current);
    core.send(AppCommand::SetTarget(1.0)).unwrap();
    let accepted = wait_for(&core, |s| s.sequence > changed.sequence && s.target == 1.0);
    captured.lock().unwrap().reject_mode_changes = true;
    core.send(AppCommand::SetMode(ControlMode::Speed)).unwrap();
    let failed = wait_for(&core, |s| s.sequence > accepted.sequence);
    assert_eq!(failed.mode, ControlMode::Current);
    assert_eq!(failed.target, 0.0);
    assert_eq!(failed.state, DeviceState::Ready);
}

#[test]
fn disconnected_targets_never_reach_the_device() {
    let captured = Arc::new(Mutex::new(Captured::default()));
    let core = CoreHandle::start(Box::new(StandaloneDevice {
        captured: captured.clone(),
        calibration_ticks: None,
        enabled: false,
    }));
    for (index, target) in [1500.0, -2.5, f64::NAN, f64::INFINITY]
        .into_iter()
        .enumerate()
    {
        core.send(AppCommand::SetTarget(target)).unwrap();
        let state = wait_for(&core, |s| s.sequence > index as u64);
        assert_eq!(state.state, DeviceState::Disconnected);
    }
    assert!(captured.lock().unwrap().connections.is_empty());
    assert!(captured.lock().unwrap().outputs.is_empty());
}
impl DevicePort for BrokenLink {
    fn connect(&mut self, _: &RuntimeSettings) -> Result<(), String> {
        Ok(())
    }
    fn disconnect(&mut self) {
        self.disconnected.store(true, Ordering::SeqCst);
    }
    fn set_output(&mut self, _: bool, _: ControlMode, _: f64) {}
    fn poll(&mut self, _: f64) -> Option<Sample> {
        Some(Sample::default())
    }
    fn take_error(&mut self) -> Option<String> {
        Some("USB disconnected".into())
    }
}

#[test]
fn transport_failure_disconnects_instead_of_publishing_zero_measurements() {
    let disconnected = Arc::new(AtomicBool::new(false));
    let core = CoreHandle::start(Box::new(BrokenLink {
        disconnected: disconnected.clone(),
    }));
    core.send(AppCommand::Connect(RuntimeSettings::default()))
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let snapshot = core.snapshot();
        if snapshot
            .logs
            .iter()
            .any(|entry| entry.message.contains("设备通信已中断"))
        {
            assert_eq!(snapshot.state, DeviceState::Disconnected);
            assert!(disconnected.load(Ordering::SeqCst));
            assert!(core.drain_samples().is_empty());
            break;
        }
        assert!(
            Instant::now() < deadline,
            "communication failure was not reported: {:?}",
            snapshot.logs
        );
        thread::sleep(Duration::from_millis(5));
    }
}

struct FailedRecorder;
impl SampleSink for FailedRecorder {
    fn record(&mut self, _: Sample) -> Result<(), String> {
        Err("test recording disk full".into())
    }
}
#[test]
fn recorder_failure_is_visible_and_does_not_disconnect_control() {
    let core = CoreHandle::start(Box::new(StandaloneDevice {
        captured: Arc::new(Mutex::new(Captured::default())),
        calibration_ticks: None,
        enabled: false,
    }));
    core.send(AppCommand::SetSampleSink(Box::new(FailedRecorder)))
        .unwrap();
    core.send(AppCommand::Connect(RuntimeSettings::default()))
        .unwrap();
    let snapshot = wait_for(&core, |s| {
        s.logs
            .iter()
            .any(|e| e.message == "test recording disk full")
    });
    assert_eq!(snapshot.state, DeviceState::Connected);
    core.send(AppCommand::Commission(CommissioningAction::ElectricalZero))
        .unwrap();
    wait_for(&core, |s| s.state == DeviceState::Ready);
    assert_eq!(
        core.snapshot()
            .logs
            .iter()
            .filter(|e| e.message == "test recording disk full")
            .count(),
        1
    );
}

#[derive(Clone, Default)]
struct BackupStore(Arc<Mutex<Option<CalibrationBackup>>>);
impl CalibrationStore for BackupStore {
    fn load(&self, key: &str) -> Result<Option<CalibrationBackup>, String> {
        Ok(self.0.lock().unwrap().clone().filter(|b| b.key() == key))
    }
    fn save(&self, backup: &CalibrationBackup) -> Result<(), String> {
        *self.0.lock().unwrap() = Some(backup.clone());
        Ok(())
    }
}
struct BackupDevice {
    inner: StandaloneDevice,
    backup: CalibrationBackup,
    restores: Arc<Mutex<usize>>,
}
impl DevicePort for BackupDevice {
    fn connect(&mut self, settings: &RuntimeSettings) -> Result<(), String> {
        self.inner.calibration_ticks = None;
        self.inner.connect(settings)
    }
    fn disconnect(&mut self) {
        self.inner.disconnect();
    }
    fn set_output(&mut self, enabled: bool, mode: ControlMode, target: f64) {
        self.inner.set_output(enabled, mode, target);
    }
    fn poll(&mut self, dt: f64) -> Option<Sample> {
        self.inner.poll(dt)
    }
    fn commission(&mut self, action: CommissioningAction) -> Result<(), String> {
        self.inner.commission(action)
    }
    fn observe(&self) -> Option<DeviceReport> {
        self.inner.observe()
    }
    fn calibration_key(&mut self) -> Result<Option<String>, String> {
        Ok(Some(self.backup.key()))
    }
    fn read_calibration(&mut self) -> Result<Option<CalibrationBackup>, String> {
        if self.inner.observe().unwrap().calibrated {
            Ok(Some(self.backup.clone()))
        } else {
            Err("未校准".into())
        }
    }
    fn restore_calibration(&mut self, backup: &CalibrationBackup) -> Result<(), String> {
        if backup.key() != self.backup.key() {
            return Err("备份身份不匹配".into());
        }
        assert!(!self.inner.enabled);
        *self.restores.lock().unwrap() += 1;
        self.inner.calibration_ticks = Some(2);
        Ok(())
    }
}
#[test]
fn successful_calibration_is_backed_up_and_restored_after_power_cycle_without_enabling() {
    let captured = Arc::new(Mutex::new(Captured::default()));
    let restores = Arc::new(Mutex::new(0));
    let backup = CalibrationBackup {
        version: 1,
        chip_uid: "a".repeat(24),
        firmware: "b".repeat(64),
        values: [0.75, -1.0, -1.0, 1.0, 10.0, 51.0, 1.0, 1.0],
    };
    let core = CoreHandle::start(Box::new(BackupDevice {
        inner: StandaloneDevice {
            captured: captured.clone(),
            calibration_ticks: None,
            enabled: false,
        },
        backup: backup.clone(),
        restores: restores.clone(),
    }));
    let store = BackupStore::default();
    core.send(AppCommand::SetCalibrationStore(Box::new(store.clone())))
        .unwrap();
    core.send(AppCommand::Connect(RuntimeSettings::default()))
        .unwrap();
    wait_for(&core, |s| s.state == DeviceState::Connected);
    core.send(AppCommand::Commission(CommissioningAction::ElectricalZero))
        .unwrap();
    let saved = wait_for(&core, |s| s.state == DeviceState::Ready);
    assert_eq!(saved.calibration_backup, Some(backup.clone()));
    assert_eq!(*store.0.lock().unwrap(), Some(backup.clone()));
    core.send(AppCommand::Disconnect).unwrap();
    wait_for(&core, |s| s.state == DeviceState::Disconnected);
    core.send(AppCommand::Connect(RuntimeSettings::default()))
        .unwrap();
    let restored = wait_for(&core, |s| s.state == DeviceState::Ready);
    assert_eq!(restored.backup_status, "已恢复本机备份");
    assert_eq!(*restores.lock().unwrap(), 1);
    assert!(
        captured
            .lock()
            .unwrap()
            .outputs
            .iter()
            .all(|(enabled, _, _)| !enabled)
    );
    core.send(AppCommand::Enable).unwrap();
    let enabled = wait_for(&core, |s| s.state == DeviceState::Enabled);
    core.send(AppCommand::RestoreCalibration(backup)).unwrap();
    wait_for(&core, |s| s.sequence > enabled.sequence);
    assert_eq!(*restores.lock().unwrap(), 1);
    core.send(AppCommand::Disable).unwrap();
    wait_for(&core, |s| s.state == DeviceState::Ready);
}

struct ExistingCalibration {
    ready: Arc<AtomicBool>,
    fault: Arc<AtomicBool>,
}
impl DevicePort for ExistingCalibration {
    fn connect(&mut self, _: &RuntimeSettings) -> Result<(), String> {
        Ok(())
    }
    fn disconnect(&mut self) {}
    fn set_output(&mut self, enabled: bool, _: ControlMode, _: f64) {
        assert!(!enabled);
    }
    fn poll(&mut self, _: f64) -> Option<Sample> {
        Some(Sample::default())
    }
    fn commission(&mut self, _: CommissioningAction) -> Result<(), String> {
        panic!("existing valid calibration must be reused");
    }
    fn reset_fault(&mut self) {
        self.fault.store(false, Ordering::Relaxed);
    }
    fn observe(&self) -> Option<DeviceReport> {
        Some(DeviceReport {
            control_modes: ControlModes::from_word(COMMISSIONING_CAPABILITIES_V1 | 0xc0),
            calibrated: self.ready.load(Ordering::Relaxed),
            faults: u32::from(self.fault.load(Ordering::Relaxed)),
            statusword: 0x21,
            ..Default::default()
        })
    }
}
#[test]
fn late_ready_and_fault_reset_reuse_valid_mcu_calibration_without_recalibrating() {
    let ready = Arc::new(AtomicBool::new(false));
    let fault = Arc::new(AtomicBool::new(false));
    let core = CoreHandle::start(Box::new(ExistingCalibration {
        ready: ready.clone(),
        fault: fault.clone(),
    }));
    core.send(AppCommand::Connect(RuntimeSettings::default()))
        .unwrap();
    wait_for(&core, |s| s.state == DeviceState::Connected);
    ready.store(true, Ordering::Relaxed);
    wait_for(&core, |s| s.state == DeviceState::Ready);
    fault.store(true, Ordering::Relaxed);
    wait_for(&core, |s| s.state == DeviceState::Fault);
    core.send(AppCommand::ResetFault).unwrap();
    wait_for(&core, |s| s.state == DeviceState::Ready);
}
