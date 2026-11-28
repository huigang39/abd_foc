use super::*;
use crate::ethercat::device::EthercatDevice;
use rtcore::{AppCommand, CoreHandle, DeviceState, RuntimeSettings};

pub(super) fn exchange(record: &mut Record) {
    let outputs = record.outputs.last().unwrap().clone();
    let mut inputs = record.process_inputs.take().unwrap_or_else(|| vec![0; 132]);
    let word = u16::from_le_bytes(outputs[..2].try_into().unwrap());
    if word == 0x80 {
        record.neo_faults = 0;
    }
    let mut status: u16 = if record.neo_faults != 0 {
        8
    } else {
        match word {
            6 => 0x21,
            7 => 0x23,
            15 => 0x27,
            _ => 0x40,
        }
    };
    if record.neo_drop && word == 15 && inputs[0] == 0x27 {
        status = 0x40;
        record.neo_drop = false;
    }
    if outputs[3] & 1 != 0 {
        record.neo_calibration = 80;
    }
    if outputs[3] & 2 != 0 {
        record.neo_calibration = 0;
    }
    let calibrating = record.neo_calibration > 0;
    record.neo_calibration = record.neo_calibration.saturating_sub(1);
    inputs[..2].copy_from_slice(&status.to_le_bytes());
    if !record.neo_hold_mode {
        inputs[2] = outputs[2];
    }
    inputs[3] = if calibrating { 19 } else { 11 };
    inputs[4..8].copy_from_slice(&record.neo_faults.to_le_bytes());
    let sequence = u32::from_le_bytes(inputs[8..12].try_into().unwrap()) + 1;
    inputs[8..12].copy_from_slice(&sequence.to_le_bytes());
    inputs[12..16].copy_from_slice(&(sequence * 1000).to_le_bytes());
    let speed = if status == 0x27 && inputs[2] == 9 {
        f32::from_le_bytes(outputs[12..16].try_into().unwrap())
    } else {
        0.0
    };
    let current = if status == 0x27 && inputs[2] as i8 == -10 {
        f32::from_le_bytes(outputs[20..24].try_into().unwrap())
    } else {
        0.0
    };
    inputs[28..32].copy_from_slice(&speed.to_le_bytes());
    inputs[32..36].copy_from_slice(&current.to_le_bytes());
    inputs[44..48].copy_from_slice(&48.0_f32.to_le_bytes());
    let progress = if calibrating { 500_u32 } else { 1000_u32 };
    inputs[56..60].copy_from_slice(&progress.to_le_bytes());
    inputs[100..104].copy_from_slice(&0x3144_4d43u32.to_le_bytes());
    inputs[104..108].copy_from_slice(&outputs[4..8]);
    inputs[112..116].copy_from_slice(&3u32.to_le_bytes());
    inputs[116..120].copy_from_slice(&outputs[12..16]);
    inputs[120..124].copy_from_slice(&outputs[20..24]);
    inputs[124..126].copy_from_slice(&outputs[..2]);
    inputs[126] = outputs[2];
    inputs[128..132].copy_from_slice(
        &(rtcore::COMMISSIONING_CAPABILITIES_V1
            | rtcore::ControlModes::CURRENT_BIT
            | rtcore::ControlModes::SPEED_BIT
            | rtcore::CommissioningAction::ElectricalZero.capability_bit())
        .to_le_bytes(),
    );
    record.process_inputs = Some(inputs);
}

fn setup() -> (Arc<Mutex<Record>>, Arc<Controller>, CoreHandle) {
    let description = Esi::parse(&codeforge::generator::ethercat::esi())
        .unwrap()
        .devices
        .remove(0);
    let record = Arc::new(Mutex::new(Record {
        neo: true,
        ..Default::default()
    }));
    let events = record.clone();
    let c = Arc::new(Controller::with_factory(move |_| {
        Ok(Mock {
            slaves: vec![Slave {
                vendor: 0x46494946,
                product: 0x41424431,
                revision: 7,
                input_bits: 1056,
                output_bits: 544,
                ..slave()
            }],
            record: events.clone(),
        })
    }));
    scan(&c);
    start(&c, description);
    wait(&c, |s| s.running && !s.busy && s.cycles > 10);
    let core = CoreHandle::start(Box::new(EthercatDevice::new(c.clone())));
    core.send(AppCommand::Connect(RuntimeSettings::default()))
        .unwrap();
    core_wait(&core, |s| s.state == DeviceState::Ready);
    (record, c, core)
}

fn core_wait(
    core: &CoreHandle,
    ready: impl Fn(&rtcore::RuntimeSnapshot) -> bool,
) -> rtcore::RuntimeSnapshot {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let state = core.snapshot();
        if ready(&state) {
            return state;
        }
        assert!(Instant::now() < deadline, "runtime stalled: {state:?}");
        thread::sleep(Duration::from_millis(2));
    }
}

fn q(snapshot: &Snapshot) -> f32 {
    f32::from_le_bytes(snapshot.outputs[20..24].try_into().unwrap())
}

#[test]
fn ethercat_uses_shared_control_flow_for_targets_modes_calibration_faults_and_disconnect() {
    let (record, c, core) = setup();
    core.send(AppCommand::SetTarget(0.8)).unwrap();
    core_wait(&core, |s| s.target == 0.8 && s.state == DeviceState::Ready);
    let staged = wait(&c, |s| (q(s) - 0.8).abs() < 1e-6);
    assert_eq!(&staged.outputs[..2], &[0, 0]);
    core.send(AppCommand::Enable).unwrap();
    core_wait(&core, |s| {
        s.state == DeviceState::Enabled && (s.telemetry.iq_a - 0.8).abs() < 1e-6
    });
    core.send(AppCommand::SetTarget(2.1)).unwrap();
    core_wait(&core, |s| {
        s.target == 2.1 && (s.telemetry.iq_a - 2.1).abs() < 1e-6
    });
    core.send(AppCommand::SetTarget(f64::NAN)).unwrap();
    let refused = core_wait(&core, |s| {
        s.logs
            .back()
            .is_some_and(|l| l.level == rtcore::EventLevel::Error)
    });
    assert_eq!(refused.target, 2.1);
    assert!((q(&c.snapshot()) - 2.1).abs() < 1e-6);
    core.send(AppCommand::SetTarget(1.2)).unwrap();
    core_wait(&core, |s| (s.telemetry.iq_a - 1.2).abs() < 1e-6);
    core.send(AppCommand::Disable).unwrap();
    core_wait(&core, |s| {
        s.state == DeviceState::Ready && s.target == 0.0 && s.telemetry.iq_a == 0.0
    });
    assert_eq!(q(&c.snapshot()), 0.0);
    core.send(AppCommand::SetMode(rtcore::ControlMode::Speed))
        .unwrap();
    core_wait(&core, |s| s.mode == rtcore::ControlMode::Speed);
    core.send(AppCommand::SetTarget(5.0)).unwrap();
    core_wait(&core, |s| s.target == 5.0);
    core.send(AppCommand::Enable).unwrap();
    let enabled = core_wait(&core, |s| {
        s.state == DeviceState::Enabled && (s.telemetry.speed_rpm - 5.0).abs() < 1e-5
    });
    assert!((enabled.telemetry.command_speed_rpm.unwrap() - 5.0).abs() < 1e-5);
    assert_eq!(enabled.telemetry.command_mode, Some(9));
    assert_eq!(enabled.telemetry.command_controlword, Some(15));
    assert_eq!(enabled.telemetry.command_live, Some(true));
    assert!(enabled.telemetry.command_sequence.is_some_and(|n| n > 0));
    record.lock().unwrap().neo_drop = true;
    core_wait(&core, |s| s.state == DeviceState::Ready && s.target == 0.0);
    let cycle = c.snapshot().cycles;
    let disabled = wait(&c, |s| s.cycles > cycle + 30);
    assert_eq!(&disabled.outputs[..2], &[0, 0]);
    core.send(AppCommand::Commission(
        rtcore::CommissioningAction::ElectricalZero,
    ))
    .unwrap();
    core_wait(&core, |s| {
        s.state == DeviceState::Calibrating && s.calibration_progress == 0.5
    });
    core_wait(&core, |s| {
        s.state == DeviceState::Ready && s.calibration_progress == 1.0
    });
    record.lock().unwrap().neo_faults = 8;
    core_wait(&core, |s| {
        s.state == DeviceState::Fault && s.fault.as_ref().is_some_and(|f| f.contains("编码器"))
    });
    core.send(AppCommand::ResetFault).unwrap();
    core_wait(&core, |s| s.state == DeviceState::Ready);
    record.lock().unwrap().fail_cycle = true;
    core_wait(&core, |s| s.state == DeviceState::Disconnected);
    assert!(!c.snapshot().running);
}

#[test]
fn missing_mode_ack_preserves_previous_mode_and_never_enables() {
    let (record, c, core) = setup();
    record.lock().unwrap().neo_hold_mode = true;
    core.send(AppCommand::SetMode(rtcore::ControlMode::Speed))
        .unwrap();
    let state = core_wait(&core, |s| {
        s.logs
            .back()
            .is_some_and(|l| l.message.contains("未确认控制模式"))
    });
    assert_eq!(state.mode, rtcore::ControlMode::Current);
    assert_eq!(state.state, DeviceState::Ready);
    assert_eq!(state.target, 0.0);
    assert_eq!(&c.snapshot().outputs[..2], &[0, 0]);
    assert!(!record.lock().unwrap().outputs.iter().any(|o| o[0] == 15));
}
