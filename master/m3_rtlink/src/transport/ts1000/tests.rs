use super::*;

fn build_raw_symbol_entry(
    name: &str,
    plc_type: &str,
    comment: &str,
    group: u32,
    offset: u32,
    size: u32,
) -> Vec<u8> {
    let nb = name.as_bytes();
    let tb = plc_type.as_bytes();
    let cb = comment.as_bytes();
    let total = 30 + nb.len() + 1 + tb.len() + 1 + cb.len() + 1;
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&group.to_le_bytes());
    out.extend_from_slice(&offset.to_le_bytes());
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(nb.len() as u16).to_le_bytes());
    out.extend_from_slice(&(tb.len() as u16).to_le_bytes());
    out.extend_from_slice(&(cb.len() as u16).to_le_bytes());
    out.extend_from_slice(nb);
    out.push(0);
    out.extend_from_slice(tb);
    out.push(0);
    out.extend_from_slice(cb);
    out.push(0);
    out
}

#[test]
fn parses_ams_net_id_and_ads_symbol_entries_strictly() {
    assert_eq!(
        parse_ams_net_id("192.168.2.100.1.1").unwrap(),
        [192, 168, 2, 100, 1, 1]
    );
    for bad in [
        "",
        "192.168.2.100",
        "192.168.2.100.1.1.1",
        "0.0.0.0.0.0",
        "192.168.2.299.1.1",
        "192.168.2.a.1.1",
    ] {
        assert!(parse_ams_net_id(bad).is_err(), "{bad}");
    }

    let raw = build_raw_symbol_entry(
        ".RmtInt.Read.spdDisp[0]",
        "REAL",
        "speed rpm",
        0x4020,
        550,
        4,
    );
    let parsed = parse_symbol_entry(&raw, Some(".RmtInt.Read.spdDisp[0]")).unwrap();
    assert_eq!(parsed.group, 0x4020);
    assert_eq!(parsed.offset, 550);
    assert_eq!(parsed.size, 4);
    assert_eq!(parsed.plc_type, "REAL");
    assert!(parse_symbol_entry(&raw, Some(".RmtInt.Read.torqDisp[0]")).is_err());
    assert!(parse_symbol_entry(&raw[..29], None).is_err());

    let mut blob = raw.clone();
    blob.extend_from_slice(&build_raw_symbol_entry(
        ".RmtInt.Write.digitOut[2]",
        "BOOL",
        "cylinder lock",
        0x4020,
        900,
        1,
    ));
    let list = parse_uploaded_symbols(&blob).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[1].name, ".RmtInt.Write.digitOut[2]");

    let tc2_padded =
        build_raw_symbol_entry(".RMTINT.READ.RUNNING[0]\0", "BOOL\0", "\0", 0x4020, 0, 1);
    let tc2_sym = parse_symbol_entry(&tc2_padded, Some(".RmtInt.Read.running[0]")).unwrap();
    assert_eq!(tc2_sym.name, ".RMTINT.READ.RUNNING[0]");
    assert_eq!(tc2_sym.plc_type, "BOOL");
    assert_eq!(tc2_sym.size, 1);
}

#[test]
fn real_plc_control_flow_executes_four_actions_and_three_modes() {
    let mut rig = ZhifangRig::default();
    let dut_idle = DutSafetySnapshot {
        connected: true,
        enabled: false,
        stationary: true,
        velocity_rpm: 0.0,
    };
    rig.update_config(
        &json!({
            "lockedDiIndex": 0,
            "releasedDiIndex": 1,
        }),
        dut_idle,
    )
    .unwrap();

    let plc = VirtualAdsPlc::new_standard(true);
    let snap0 = rig
        .connect_with_transport(Box::new(plc), true, dut_idle)
        .unwrap();
    assert!(snap0.connected && !snap0.claimed);
    assert_eq!(
        snap0.feedback.as_ref().unwrap().cylinder_state,
        ZhifangCylinderState::Released
    );

    assert!(rig.enable_load(dut_idle).is_err());

    let claimed = rig.claim(dut_idle).unwrap();
    assert!(claimed.claimed);
    assert_eq!(claimed.feedback.unwrap().in_testing, Some(true));

    rig.select_mode(ZhifangControlMode::Speed, dut_idle)
        .unwrap();
    let en = rig.enable_load(dut_idle).unwrap();
    assert!(en.feedback.as_ref().unwrap().load_running);
    assert_eq!(en.feedback.unwrap().speed_rpm, 0.0);

    let spd = rig
        .set_target(ZhifangControlMode::Speed, -24.5, dut_idle)
        .unwrap();
    assert!((spd.feedback.as_ref().unwrap().speed_rpm - (-24.5)).abs() < 1e-3);

    assert!(
        rig.set_target(ZhifangControlMode::Torque, 1.5, dut_idle)
            .is_err()
    );
    assert!(rig.set_cylinder(true, dut_idle).is_err());

    let stopped = rig.stop_load(dut_idle).unwrap();
    assert!(!stopped.feedback.as_ref().unwrap().load_running);
    assert_eq!(stopped.feedback.unwrap().speed_rpm, 0.0);

    rig.select_mode(ZhifangControlMode::Torque, dut_idle)
        .unwrap();
    rig.enable_load(dut_idle).unwrap();
    let trq = rig
        .set_target(ZhifangControlMode::Torque, 6.25, dut_idle)
        .unwrap();
    assert!((trq.feedback.unwrap().torque_nm - 6.25).abs() < 1e-3);
    rig.stop_load(dut_idle).unwrap();

    rig.select_mode(ZhifangControlMode::Position, dut_idle)
        .unwrap();
    rig.enable_load(dut_idle).unwrap();
    let pos = rig
        .set_target(ZhifangControlMode::Position, 90.0, dut_idle)
        .unwrap();
    assert_eq!(pos.feedback.unwrap().position_deg, Some(90.0));
    rig.stop_load(dut_idle).unwrap();

    let locked = rig.set_cylinder(true, dut_idle).unwrap();
    assert_eq!(
        locked.feedback.as_ref().unwrap().cylinder_state,
        ZhifangCylinderState::Locked
    );
    assert!(rig.enable_load(dut_idle).is_err());

    let released = rig.set_cylinder(false, dut_idle).unwrap();
    assert_eq!(
        released.feedback.as_ref().unwrap().cylinder_state,
        ZhifangCylinderState::Released
    );

    let rel = rig.release_control(dut_idle).unwrap();
    assert!(!rel.claimed);
    assert_eq!(rel.feedback.unwrap().in_testing, Some(false));
}

#[test]
fn safety_interlocks_block_dut_motion_coasting_faults_and_plc_stop() {
    let mut rig = ZhifangRig::default();
    let dut_idle = DutSafetySnapshot::default();
    let mut plc = VirtualAdsPlc::new_standard(false);
    plc.set_auto_dynamics(false);
    plc.write_f32(".RmtInt.Read.spdDisp[0]", 12.0);

    rig.connect_with_transport(Box::new(plc), true, dut_idle)
        .unwrap();
    assert!(
        rig.claim(dut_idle).is_err(),
        "must refuse claim while load shaft is coasting"
    );

    let plc2 = VirtualAdsPlc::new_standard(false);
    rig.connect_with_transport(Box::new(plc2), true, dut_idle)
        .unwrap();
    rig.claim(dut_idle).unwrap();
    assert!(
        rig.select_mode(ZhifangControlMode::Position, dut_idle)
            .is_err(),
        "must refuse position mode when PLC exports no load position target symbol"
    );

    let dut_moving = DutSafetySnapshot {
        connected: true,
        enabled: true,
        stationary: false,
        velocity_rpm: 35.0,
    };
    assert!(
        rig.set_cylinder(true, dut_moving).is_err(),
        "must refuse cylinder lock while DUT actuator is enabled/moving"
    );

    let plc3 = VirtualAdsPlc::new_standard(true);
    rig.connect_with_transport(Box::new(plc3), true, dut_idle)
        .unwrap();
    rig.claim(dut_idle).unwrap();
    rig.enable_load(dut_idle).unwrap();
    rig.set_target(ZhifangControlMode::Speed, 30.0, dut_idle)
        .unwrap();

    if let Some(tr) = rig.transport.as_mut() {
        let _ = tr.write_bytes(0x4020, 10, &5u16.to_le_bytes());
    }
    rig.stop_load(dut_idle).unwrap();
    assert!(rig.enable_load(dut_idle).is_err());
    rig.reset_alarm(dut_idle).unwrap();
    assert_eq!(rig.status(dut_idle).feedback.unwrap().axis_fault, 0);

    let mut plc4 = VirtualAdsPlc::new_standard(true);
    plc4.set_ads_state(0);
    assert!(
        rig.connect_with_transport(Box::new(plc4), true, dut_idle)
            .is_err(),
        "must fail closed when PLC is not in ADSSTATE_RUN"
    );
    assert!(!rig.is_connected());
    assert!(rig.status(dut_idle).feedback.is_none());
}

#[test]
fn cylinder_release_succeeds_when_read_digit_out_stays_zero_and_preload_torque_is_trapped() {
    let mut rig = ZhifangRig::default();
    let dut_idle = DutSafetySnapshot::default();
    let mut plc = VirtualAdsPlc::new_standard(false);
    plc.set_auto_dynamics(false);

    rig.connect_with_transport(Box::new(plc), true, dut_idle)
        .unwrap();
    rig.claim(dut_idle).unwrap();

    let locked = rig.set_cylinder(true, dut_idle).unwrap();
    let fb_locked = locked.feedback.as_ref().unwrap();
    assert!(fb_locked.cylinder_output_bit);
    assert!(fb_locked.cylinder_commanded_lock);
    assert!(
        rig.enable_load(dut_idle).is_err(),
        "must block load enable while Write.digitOut[2] is commanded locked"
    );

    if let Some(tr) = rig.transport.as_mut() {
        tr.write_bytes(0x4020, 30, &6.5f32.to_le_bytes()).unwrap();
    }
    let polled = rig.poll(dut_idle).unwrap();
    assert!(!polled.feedback.as_ref().unwrap().unloaded);
    assert!(polled.feedback.as_ref().unwrap().cylinder_commanded_lock);

    let released = rig.set_cylinder(false, dut_idle).unwrap();
    let fb_released = released.feedback.as_ref().unwrap();
    assert!(!fb_released.cylinder_output_bit);
    assert!(!fb_released.cylinder_commanded_lock);
}
