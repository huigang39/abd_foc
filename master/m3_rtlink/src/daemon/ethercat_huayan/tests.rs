use super::*;
use crate::daemon::{
    RtlinkDaemonState, WorkflowPhase, ethercat_pdo::EthercatProtocol, execute_state_action,
};
use rt_shared::drive_error::{words_any, words_has_slot};
use serde_json::json;
use std::time::Duration;

fn make_huayan_daemon(model_preset: u8) -> (RtlinkDaemonState, EthercatProtocol) {
    let mut state = RtlinkDaemonState::new(None, None);
    state.transport = "ethernet".into();
    state.ethernet_protocol = "ethercat".into();
    state.ethercat_nic = "eth0".into();
    state.ethercat_slave = 1;
    state.connected = true;
    state.ethercat_pdo_active = true;
    state.ethercat_session_claimed = true;

    let mut info = HuayanDeviceInfo::default();
    let _ = info.apply_virtual_sdo("huayan.model", f64::from(model_preset));
    info.initial_pos_counts = 4_449_200;

    let layout = HuayanPdoLayout::default_v1_1_9();
    let mut sdo_state = sdo::HuayanSdoState::default();
    sdo_state
        .entries
        .extend(catalog::build_virtual_scaling_entries(&info));
    sdo_state.entries.extend([
        catalog::format_sdo_entry(&catalog::SDO_SPECS[0], 120.0, Some(120.0)),
        catalog::format_sdo_entry(&catalog::SDO_SPECS[1], 40.0, Some(40.0)),
        catalog::format_sdo_entry(&catalog::SDO_SPECS[2], 10.0, Some(10.0)),
        catalog::format_sdo_entry(&catalog::SDO_SPECS[3], 80.0, Some(80.0)),
        catalog::format_sdo_entry(&catalog::SDO_SPECS[4], 25.0, Some(25.0)),
    ]);

    let huayan = HuayanRuntimeState::new(info, layout.clone(), false, 0, sdo_state);
    state.huayan_active = Some(huayan);
    state.rxpdo_values.insert("mode".into(), json!(8));
    state.rxpdo_values.insert("controlword".into(), json!(6));
    state.rxpdo_values.insert("target".into(), json!(0.0));
    state.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
    state.rxpdo_values.insert("torque_ff".into(), json!(0.0));

    let proto = EthercatProtocol::Huayan(Box::new(HuayanSession {
        layout,
        dc_enabled: false,
        dc_period_us: 0,
    }));
    (state, proto)
}

#[test]
fn huayan_identification_matches_hans_robot_sii_and_vendor_product() {
    let hans_sii = ethercat::Slave {
        position: 1,
        vendor: HUAYAN_TI_VENDOR_ID,
        product: HUAYAN_ELFIN_V2_PRODUCT_CODE,
        name: "Hans Robot".into(),
        ..Default::default()
    };
    assert!(is_huayan_slave_info(&hans_sii));

    let blank_name_ti = ethercat::Slave {
        position: 1,
        vendor: HUAYAN_TI_VENDOR_ID,
        product: HUAYAN_ELFIN_V2_PRODUCT_CODE,
        name: String::new(),
        ..Default::default()
    };
    assert!(is_huayan_slave_info(&blank_name_ti));

    let huayan_named = ethercat::Slave {
        position: 1,
        vendor: 0x0000_1234,
        product: 0x0000_5678,
        name: "Huayan Joint 20".into(),
        ..Default::default()
    };
    assert!(is_huayan_slave_info(&huayan_named));
    assert_eq!(infer_preset_from_name("Huayan Joint 20"), Some(3));
    assert_eq!(infer_preset_from_name("F28388_old"), None);

    let other_slave = ethercat::Slave {
        position: 1,
        vendor: 0x0000_0001,
        product: 0x0000_0002,
        name: "GenericDrive".into(),
        ..Default::default()
    };
    assert!(!is_huayan_slave_info(&other_slave));
}

#[test]
fn huayan_manual_formulas_match_position_velocity_torque_and_vel_feedforward() {
    let mut info20 = HuayanDeviceInfo::default();
    info20.apply_virtual_sdo("huayan.model", 3.0).unwrap();
    assert_eq!(info20.model_preset, 3);
    assert!((info20.counts_per_output_rev() - 13_107_200.0).abs() < 1e-6);

    let trq_nm = info20.raw_current_to_output_torque_nm(1000);
    assert!((trq_nm - 44.850_498).abs() < 1e-3);
    assert_eq!(info20.output_torque_nm_to_raw_current(trq_nm), 1000);
    assert!((info20.raw_current_to_iq_a(2408) - 10.0).abs() < 1e-6);

    let mot_rpm = info20.raw_vel_to_motor_rpm(2957);
    assert!((mot_rpm - 1015.611_22).abs() < 1e-5);
    let out_rad_s = info20.raw_vel_to_output_rad_s(2957);
    assert!((out_rad_s - (mot_rpm / 100.0) * (TAU / 60.0)).abs() < 1e-6);

    let cmd_deg_s = 90.0_f64;
    let cmd_rad_s = cmd_deg_s.to_radians();
    let expected_vff = (cmd_deg_s * 131_072.0 * 100.0 / 360.0 * 0.003_166_956).round() as i16;
    assert_eq!(
        info20.vel_rad_s_to_feedforward_counts(cmd_rad_s),
        expected_vff
    );

    for (preset, kt, scale) in [
        (1u8, 0.097, 722.4),
        (2, 0.108, 722.4),
        (3, 0.108, 240.8),
        (4, 0.110, 240.8),
    ] {
        let mut info = HuayanDeviceInfo::default();
        info.apply_virtual_sdo("huayan.model", f64::from(preset))
            .unwrap();
        assert!((info.torque_constant - kt).abs() < 1e-6);
        assert!((info.current_scale - scale).abs() < 1e-6);
        assert!((info.gear_ratio - 100.0).abs() < 1e-6);
    }
}

#[test]
fn v1_1_9_32_byte_pdo_layout_packs_and_decodes_exact_offsets_with_empty_pdo_padding() {
    let layout = HuayanPdoLayout::default_v1_1_9();
    assert_eq!(layout.rx_bytes, 32);
    assert_eq!(layout.tx_bytes, 32);

    let cmd = HuayanRxCommand {
        controlword: 0x001F,
        mode: 8,
        target_pos_counts: 4_449_200,
        target_torque_counts: -320,
        vel_ff_counts: 1024,
        target_joint_torque_raw: -55_000,
    };
    let wire = layout.pack_rx(&cmd);
    assert_eq!(wire.len(), 32);
    assert_eq!(u16::from_le_bytes([wire[0], wire[1]]), 0x001F);
    assert_eq!(wire[2] as i8, 8);
    assert_eq!(wire[3], 0);
    assert_eq!(
        i32::from_le_bytes(wire[4..8].try_into().unwrap()),
        4_449_200
    );
    assert_eq!(i16::from_le_bytes([wire[8], wire[9]]), -320);
    assert_eq!(i16::from_le_bytes([wire[10], wire[11]]), 1024);
    assert_eq!(
        i32::from_le_bytes(wire[12..16].try_into().unwrap()),
        -55_000
    );
    assert_eq!(&wire[16..32], &[0u8; 16]);

    let mut info = HuayanDeviceInfo::default();
    info.apply_virtual_sdo("huayan.model", 3.0).unwrap();

    let mut tx_wire = [0u8; 32];
    tx_wire[0..2].copy_from_slice(&0x0027u16.to_le_bytes());
    tx_wire[2..4].copy_from_slice(&1000i16.to_le_bytes());
    let quarter_rev = (13_107_200i32) / 4;
    tx_wire[4..8].copy_from_slice(&quarter_rev.to_le_bytes());
    tx_wire[8..12].copy_from_slice(&2957i32.to_le_bytes());
    tx_wire[12..14].copy_from_slice(&0x0080u16.to_le_bytes());
    tx_wire[14] = 10u8;
    tx_wire[15] = 0xAA;
    tx_wire[16..18].copy_from_slice(&(-512i16).to_le_bytes());
    tx_wire[20..24].copy_from_slice(&91_966i32.to_le_bytes());
    tx_wire[24..28].copy_from_slice(&12_345i32.to_le_bytes());

    let decoded = layout.decode_tx(&tx_wire, &info).unwrap();
    assert_eq!(decoded.statusword, 0x0027);
    assert_eq!(decoded.mode_display, 10);
    assert_eq!(decoded.error_code, 0x0080);
    assert_eq!(decoded.raw_position_counts, Some(quarter_rev));
    assert!((decoded.output_position_rad.unwrap() - std::f64::consts::FRAC_PI_2).abs() < 1e-5);
    assert!((decoded.motor_velocity_rpm.unwrap() - 1015.611_22).abs() < 1e-4);
    assert!((decoded.em_torque_nm.unwrap() - 44.850_498).abs() < 1e-3);
    assert_eq!(decoded.accelerometer_raw, Some(-512));
    assert_eq!(decoded.multi_position_counts, Some(91_966));
    assert_eq!(decoded.joint_torque_raw, Some(12_345));
}

#[test]
fn bitmask_error_decoding_handles_single_combined_and_unknown_faults() {
    let (faults, warnings) = diagnostics::decode_error_code(0x0020 | 0x0800, 0x0028);
    assert!(words_has_slot(&faults, 0));
    assert!(words_has_slot(&faults, 3));
    assert!(!words_has_slot(&faults, 63));
    assert!(!words_any(&warnings));

    let (faults_unk, _) = diagnostics::decode_error_code(0x0001, 0x0028);
    assert!(words_has_slot(&faults_unk, 63));

    let (faults_sw_only, _) = diagnostics::decode_error_code(0x0000, 0x0028);
    assert!(words_has_slot(&faults_sw_only, 63));
}

#[test]
fn enable_sequence_steps_6_7_f_1f_and_cst_keeps_target_position_equal_to_actual() {
    let (mut state, proto) = make_huayan_daemon(3);
    let t0 = Instant::now();

    let make_tx = |sw: u16, mode_disp: i8, pos_counts: i32, err: u16| -> [u8; 32] {
        let mut tx = [0u8; 32];
        tx[0..2].copy_from_slice(&sw.to_le_bytes());
        tx[4..8].copy_from_slice(&pos_counts.to_le_bytes());
        tx[12..14].copy_from_slice(&err.to_le_bytes());
        tx[14] = mode_disp as u8;
        tx
    };

    let tx_ready = make_tx(0x0021, 8, 4_449_200, 0);
    assert!(state.ingest_ethercat_rx(&proto, &tx_ready, t0, 0.0));

    state.rxpdo_values.insert("mode".into(), json!(10));
    state.rxpdo_values.insert("target".into(), json!(44.85));
    state.rxpdo_values.insert("controlword".into(), json!(15));

    let mut wire = Vec::new();
    state
        .step_ethercat_tx(&proto, t0, 0.0, |w| {
            wire = w.to_vec();
            Ok(())
        })
        .unwrap();
    assert_eq!(u16::from_le_bytes([wire[0], wire[1]]), 0x0007);
    assert_eq!(wire[2] as i8, 8);
    assert_eq!(
        i32::from_le_bytes(wire[4..8].try_into().unwrap()),
        4_449_200
    );
    assert_eq!(i16::from_le_bytes([wire[8], wire[9]]), 0);

    let tx_switched = make_tx(0x0023, 8, 4_449_210, 0);
    state.ingest_ethercat_rx(&proto, &tx_switched, t0 + Duration::from_millis(2), 0.002);
    state
        .step_ethercat_tx(&proto, t0 + Duration::from_millis(2), 0.002, |w| {
            wire = w.to_vec();
            Ok(())
        })
        .unwrap();
    assert_eq!(u16::from_le_bytes([wire[0], wire[1]]), 0x000F);
    assert_eq!(wire[2] as i8, 8);
    assert_eq!(
        i32::from_le_bytes(wire[4..8].try_into().unwrap()),
        4_449_210
    );

    let tx_enabled_csp = make_tx(0x0027, 8, 4_449_220, 0);
    state.ingest_ethercat_rx(
        &proto,
        &tx_enabled_csp,
        t0 + Duration::from_millis(4),
        0.004,
    );
    state
        .step_ethercat_tx(&proto, t0 + Duration::from_millis(4), 0.004, |w| {
            wire = w.to_vec();
            Ok(())
        })
        .unwrap();
    assert_eq!(u16::from_le_bytes([wire[0], wire[1]]), 0x001F);
    assert_eq!(wire[2] as i8, 10);
    assert_eq!(
        i32::from_le_bytes(wire[4..8].try_into().unwrap()),
        4_449_220
    );
    assert_eq!(i16::from_le_bytes([wire[8], wire[9]]), 0);

    let tx_enabled_cst = make_tx(0x0027, 10, 4_512_345, 0);
    state.ingest_ethercat_rx(
        &proto,
        &tx_enabled_cst,
        t0 + Duration::from_millis(6),
        0.006,
    );
    state
        .step_ethercat_tx(&proto, t0 + Duration::from_millis(6), 0.006, |w| {
            wire = w.to_vec();
            Ok(())
        })
        .unwrap();
    assert_eq!(u16::from_le_bytes([wire[0], wire[1]]), 0x001F);
    assert_eq!(wire[2] as i8, 10);
    assert_eq!(
        i32::from_le_bytes(wire[4..8].try_into().unwrap()),
        4_512_345
    );
    assert_eq!(i16::from_le_bytes([wire[8], wire[9]]), 1000);
}

#[test]
fn fault_reset_sends_6_86_6_and_virtual_scaling_updates_live_snapshot() {
    let (mut state, proto) = make_huayan_daemon(2);
    let t0 = Instant::now();

    let mut tx_fault = [0u8; 32];
    tx_fault[0..2].copy_from_slice(&0x0028u16.to_le_bytes());
    tx_fault[4..8].copy_from_slice(&123_456i32.to_le_bytes());
    tx_fault[12..14].copy_from_slice(&0x2000u16.to_le_bytes());
    tx_fault[14] = 8;
    state.ingest_ethercat_rx(&proto, &tx_fault, t0, 0.0);

    state.begin_fault_reset(None).unwrap();
    assert_eq!(state.pending_ctrl_pulses, [6, 0x86, 6]);

    let mut sent_cws = Vec::new();
    for step in 0..3u64 {
        let now = t0 + Duration::from_millis(step * 25);
        state
            .step_ethercat_tx(&proto, now, step as f64 * 0.025, |w| {
                sent_cws.push(u16::from_le_bytes([w[0], w[1]]));
                assert_eq!(i32::from_le_bytes(w[4..8].try_into().unwrap()), 123_456);
                Ok(())
            })
            .unwrap();
    }
    assert_eq!(sent_cws, vec![6, 0x86, 6]);

    let mut tx_cleared = [0u8; 32];
    tx_cleared[0..2].copy_from_slice(&0x0021u16.to_le_bytes());
    tx_cleared[4..8].copy_from_slice(&123_456i32.to_le_bytes());
    tx_cleared[14] = 8;
    state.ingest_ethercat_rx(&proto, &tx_cleared, t0 + Duration::from_millis(80), 0.08);
    state.observe_fault_reset(t0 + Duration::from_millis(80));
    state.observe_fault_reset(t0 + Duration::from_millis(130));
    assert!(state.fault_reset.is_none());

    let resp = execute_state_action(
        &mut state,
        "sdo.write",
        &json!({ "key": "huayan.model", "value": 4 }),
    )
    .unwrap();
    assert_eq!(resp["sdoSource"], "coe");
    assert_eq!(resp["deviceCapabilities"]["canSdoSave"], true);
    assert_eq!(resp["deviceCapabilities"]["canSdoRestore"], false);
    assert!(resp["deviceTargetName"].as_str().unwrap().contains("25 轴"));

    let mut sdo_state = sdo::HuayanSdoState::default();
    assert!(sdo_state.enqueue_save_flash(true).is_err());
    assert!(sdo_state.enqueue_save_flash(false).is_ok());
    assert!(sdo_state.enqueue_write("huayan.6502", 1.0, false).is_err());
    assert!(sdo_state.enqueue_write("huayan.607C", 100.0, true).is_err());
    assert!(sdo_state.enqueue_write("huayan.607C", 100.0, false).is_ok());
    assert!(
        sdo_state
            .enqueue_write("huayan.3200.01", 250.0, true)
            .is_ok()
    );
}

#[test]
fn disabled_zeroing_workflow_completes_on_method_clear_and_isolates_records() {
    let workspace = tempfile::tempdir().unwrap();
    let project_dir = workspace.path().join("projects").join("NEO_75H_LD");
    std::fs::create_dir_all(&project_dir).unwrap();

    let (mut state, proto) = make_huayan_daemon(2);
    state.profile.name = "NEO_75H_LD".into();
    state.profile.base_dir = Some(project_dir);

    assert_eq!(
        state.device_root(),
        workspace.path().join("devices").join("Huayan")
    );
    assert!(!state.device_project_bound());

    let mut tx_enabled = [0u8; 32];
    tx_enabled[0..2].copy_from_slice(&0x0027u16.to_le_bytes());
    tx_enabled[14] = 8;
    state.ingest_ethercat_rx(&proto, &tx_enabled, Instant::now(), 0.0);
    assert!(state.start_workflow("position_zero", None).is_err());

    let mut tx_disabled = [0u8; 32];
    tx_disabled[0..2].copy_from_slice(&0x0021u16.to_le_bytes());
    tx_disabled[4..8].copy_from_slice(&4_449_200i32.to_le_bytes());
    tx_disabled[14] = 8;
    state.ingest_ethercat_rx(&proto, &tx_disabled, Instant::now(), 0.01);

    state.rxpdo_values.insert("target".into(), json!(1.5));
    state.start_workflow("position_zero", None).unwrap();
    assert!(matches!(
        state.workflow_states.get("position_zero"),
        Some(WorkflowPhase::Running { .. })
    ));

    state.handle_huayan_sdo_event(sdo::SdoEvent::HomingMethodTriggered);
    state.handle_huayan_sdo_event(sdo::SdoEvent::HomingStatusPolled {
        method: Some(0),
        home_offset: Some(17_817_900),
    });

    assert_eq!(
        state.workflow_states.get("position_zero"),
        Some(&WorkflowPhase::Committed)
    );
    assert_eq!(state.rxpdo_values["target"], json!(0.0));
}
