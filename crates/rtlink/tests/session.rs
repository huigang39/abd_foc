use rtcore::*;
use std::time::{Duration, Instant};

#[test]
fn unavailable_hardware_never_connects_or_produces_samples() {
    let core = CoreHandle::start(Box::new(rtlink::UnavailableDevice));
    core.send(AppCommand::Connect(Box::new(Project::example())))
        .unwrap();
    let snapshot = wait(&core, |s| s.sequence > 0);
    assert_eq!(snapshot.state, DeviceState::Disconnected);
    assert_eq!(snapshot.logs.back().unwrap().level, EventLevel::Error);
    assert!(core.drain_samples().is_empty());
    assert!(
        rtlink::capabilities()
            .iter()
            .all(|adapter| !adapter.available)
    );
}

fn wait(core: &CoreHandle, condition: impl Fn(&RuntimeSnapshot) -> bool) -> RuntimeSnapshot {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        let s = core.snapshot();
        if condition(&s) {
            return s;
        }
        assert!(
            Instant::now() < deadline,
            "runtime did not reach expected state: {:?}",
            s
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}
#[test]
fn session_requires_calibration_and_never_resumes_after_fault_reset() {
    let core = CoreHandle::start(Box::new(rtlink::SimulatedDevice::default()));
    core.send(AppCommand::Connect(Box::new(Project::example())))
        .unwrap();
    wait(&core, |s| s.state == DeviceState::Connected);
    core.send(AppCommand::Enable).unwrap();
    let s = wait(&core, |s| s.sequence >= 2);
    assert_eq!(s.state, DeviceState::Connected);
    assert_eq!(s.logs.back().unwrap().level, EventLevel::Warning);
    core.send(AppCommand::Calibrate).unwrap();
    wait(&core, |s| s.state == DeviceState::Ready);
    core.send(AppCommand::SetTarget(300.0)).unwrap();
    core.send(AppCommand::Enable).unwrap();
    wait(&core, |s| {
        s.state == DeviceState::Enabled && s.telemetry.speed_rpm > 1.0
    });
    core.send(AppCommand::InjectFault).unwrap();
    let fault = wait(&core, |s| s.state == DeviceState::Fault);
    assert_eq!(fault.logs.back().unwrap().level, EventLevel::Error);
    core.send(AppCommand::ResetFault).unwrap();
    let s = wait(&core, |s| s.state == DeviceState::Connected);
    assert_eq!(s.target, 0.0);
    core.send(AppCommand::Enable).unwrap();
    let next = wait(&core, |next| next.sequence > s.sequence);
    assert_eq!(next.state, DeviceState::Connected);
    core.send(AppCommand::Disconnect).unwrap();
    wait(&core, |s| s.state == DeviceState::Disconnected);
}
