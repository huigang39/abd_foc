#[test]
fn jlink_adapter_availability_follows_the_library_actually_loaded() {
    assert_eq!(
        rtlink::capabilities()[0].available,
        rtlink::jlink::ffi::library_available()
    );
}
#[test]
#[ignore = "requires an idle physical J-Link and powered STM32H745 mailbox firmware"]
fn physical_runtime_disconnect_repeatedly() {
    use rtcore::{AppCommand, CoreHandle, DeviceState, RuntimeSettings};
    use std::{
        thread,
        time::{Duration, Instant},
    };
    let probes = rtlink::jlink::list_probes();
    assert_eq!(probes.len(), 1, "physical test requires exactly one probe");
    let core = CoreHandle::start(Box::new(rtlink::jlink::JlinkDevice::new()));
    core.send(AppCommand::SetConnection {
        probe: Some(probes[0]),
        speed_khz: 4000,
    })
    .unwrap();
    for cycle in 0..10 {
        eprintln!("Runtime cycle {cycle}: connect");
        let before = core.snapshot().sequence;
        core.send(AppCommand::Connect(RuntimeSettings::default()))
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let state = core.snapshot();
            if state.state != DeviceState::Disconnected {
                break;
            }
            assert!(
                Instant::now() < deadline
                    && !state
                        .logs
                        .iter()
                        .any(|l| l.sequence > before && l.level == rtcore::EventLevel::Error),
                "{state:?}"
            );
            thread::sleep(Duration::from_millis(10));
        }
        thread::sleep(Duration::from_millis(300));
        eprintln!("Runtime cycle {cycle}: disconnect");
        core.send(AppCommand::Disconnect).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while core.snapshot().state != DeviceState::Disconnected {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(10));
        }
        eprintln!("Runtime cycle {cycle}: disconnected");
        thread::sleep(Duration::from_millis(300));
    }
}
