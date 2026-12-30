use super::*;
use crate::daemon::{
    RtlinkDaemonState, WorkflowPhase, ethercat_pdo::EthercatProtocol, execute_state_action,
};
use rt_shared::drive_error::{words_any, words_has_slot};
use serde_json::json;

fn std_layout(with_sensor: bool) -> TchlPdoLayout {
    let mut rx = vec![
        0x6040_0010u32,
        0x6060_0008,
        0x607A_0020,
        0x60FF_0020,
        0x6071_0010,
        0x60B1_0020,
        0x60B2_0010,
    ];
    if with_sensor {
        rx.push(0x3C18_0020);
    }
    let mut tx = vec![
        0x6041_0010u32,
        0x6061_0008,
        0x603F_0010,
        0x6064_0020,
        0x606C_0020,
        0x6077_0010,
    ];
    if with_sensor {
        tx.push(0x3C1A_0020);
    } else {
        tx.push(0x300C_0010);
    }
    tx.extend([0x6079_0020, 0x300F_0010, 0x3009_0010]);
    TchlPdoLayout::from_entries(&rx, &tx)
}

fn mit_layout() -> TchlPdoLayout {
    let rx = [
        0x6040_0010u32,
        0x6060_0008,
        0x4000_0020,
        0x4001_0020,
        0x4002_0020,
        0x4003_0020,
        0x4004_0020,
    ];
    let tx = [
        0x6041_0010u32,
        0x6061_0008,
        0x603F_0010,
        0x4007_0020,
        0x4008_0020,
        0x6077_0010,
        0x3C1A_0020,
        0x6079_0020,
        0x300F_0010,
        0x3009_0010,
    ];
    TchlPdoLayout::from_entries(&rx, &tx)
}

fn make_tchl_daemon(with_sensor: bool, mit_mapped: bool) -> (RtlinkDaemonState, EthercatProtocol) {
    let mut state = RtlinkDaemonState::new(None, None);
    state.transport = "ethernet".into();
    state.ethernet_protocol = "ethercat".into();
    state.ethercat_nic = "eth0".into();
    state.ethercat_slave = 1;
    state.connected = true;
    state.ethercat_pdo_active = true;
    state.ethercat_session_claimed = true;

    let mut info = TchlDeviceInfo {
        torque_sensor_enabled: with_sensor,
        mit_supported: true,
        gear_ratio: 101,
        ..Default::default()
    };
    info.recompute_derived();

    let layout = if mit_mapped {
        mit_layout()
    } else {
        std_layout(with_sensor)
    };
    let mut sdo_state = sdo::TchlSdoState::default();
    sdo_state.entries = vec![
        catalog::format_sdo_entry(&catalog::SDO_SPECS[0], 50.0, Some(50.0)),
        catalog::format_sdo_entry(&catalog::SDO_SPECS[1], 100.0, Some(100.0)),
    ];
    sdo_state
        .entries
        .extend(catalog::build_mit_virtual_sdo_entries(50.0, 1.0));

    let tchl = TchlRuntimeState::new(info, layout.clone(), mit_mapped, false, 0, sdo_state);
    state.tchl_active = Some(tchl);
    state
        .rxpdo_values
        .insert("mode".into(), json!(if mit_mapped { -6 } else { 8 }));
    state.rxpdo_values.insert("controlword".into(), json!(6));
    state.rxpdo_values.insert("pd_kp".into(), json!(50.0));
    state.rxpdo_values.insert("pd_kd".into(), json!(1.0));

    let proto = EthercatProtocol::Tchl(Box::new(TchlSession {
        layout,
        mit_mapped,
        dc_enabled: false,
        dc_period_us: 0,
    }));
    (state, proto)
}

#[test]
fn model_inference_distinguishes_all_seven_tchl_models() {
    let cases = [
        (2.16, 0.12, "TCHL_11"),
        (1.32, 0.16, "TCHL_14_TM"),
        (2.04, 0.24, "TCHL_14_TH"),
        (5.40, 0.60, "TCHL_17"),
        (7.08, 0.84, "TCHL_20"),
        (18.00, 1.68, "TCHL_25"),
        (24.50, 2.70, "TCHL_32"),
    ];
    for (cur, trq, expected) in cases {
        let by_both = infer_model(cur, trq).unwrap();
        assert_eq!(by_both.name, expected);
        let by_current_only = infer_model(cur, 0.032).unwrap();
        assert_eq!(by_current_only.name, expected);
    }
    assert!(infer_model(0.0, 0.0).is_none());
    assert!(infer_model(99.0, 0.0).is_none());
}

#[test]
fn position_velocity_and_torque_conversions_match_semi_and_full_closed_loop() {
    let mut info = TchlDeviceInfo {
        gear_ratio: 101,
        motor_rated_current_a: 5.40,
        motor_rated_torque_nm: 0.60,
        ..Default::default()
    };
    info.recompute_derived();

    info.full_closed_loop = false;
    assert!((info.counts_per_output_rev() - 131_072.0 * 101.0).abs() < 1e-6);
    assert!((info.output_rated_torque_nm - 60.6).abs() < 1e-6);

    info.full_closed_loop = true;
    assert!((info.counts_per_output_rev() - 524_288.0).abs() < 1e-6);

    info.pos_factor_num = 2;
    info.pos_factor_den = 1;
    assert!((info.counts_per_output_rev() - 1_048_576.0).abs() < 1e-6);

    let permille = info.torque_nm_to_permille(30.3);
    assert_eq!(permille, 500);
    assert!((info.permille_to_output_torque_nm(permille) - 30.3).abs() < 1e-4);
    assert!((info.permille_to_phase_current_rms_a(permille) - 2.70).abs() < 1e-4);

    assert_eq!(calibrate_vbus_scale(Some(48_200), Some(482)), 0.1);
    assert_eq!(calibrate_vbus_scale(Some(48_200), Some(4820)), 0.01);
    assert_eq!(calibrate_vbus_scale(Some(48_000), Some(48)), 1.0);
}

#[test]
fn standard_and_mit_pdo_layouts_pack_and_decode_exact_offsets() {
    let layout = std_layout(true);
    assert_eq!(layout.rx_bytes, 23);
    assert_eq!(layout.tx_bytes, 27);
    assert!(!layout.is_mit_mapped());

    let cmd = TchlRxCommand {
        controlword: 0x000F,
        mode: 8,
        target_pos_counts: -123_456,
        target_vel_counts: 45_000,
        target_torque_permille: -350,
        vel_offset_counts: 1_200,
        torque_offset_permille: 120,
        sensor_torque_nm: 4.25,
        ..Default::default()
    };
    let wire = layout.pack_rx(&cmd);
    assert_eq!(wire.len(), 23);
    assert_eq!(u16::from_le_bytes([wire[0], wire[1]]), 0x000F);
    assert_eq!(wire[2] as i8, 8);
    assert_eq!(i32::from_le_bytes(wire[3..7].try_into().unwrap()), -123_456);
    assert_eq!(i32::from_le_bytes(wire[7..11].try_into().unwrap()), 45_000);
    assert_eq!(i16::from_le_bytes([wire[11], wire[12]]), -350);
    assert_eq!(i32::from_le_bytes(wire[13..17].try_into().unwrap()), 1_200);
    assert_eq!(i16::from_le_bytes([wire[17], wire[18]]), 120);
    assert_eq!(f32::from_le_bytes(wire[19..23].try_into().unwrap()), 4.25);

    let mut info = TchlDeviceInfo {
        full_closed_loop: true,
        gear_ratio: 101,
        torque_sensor_enabled: true,
        ..Default::default()
    };
    info.recompute_derived();

    let mut tx_wire = vec![0u8; layout.tx_bytes];
    tx_wire[0..2].copy_from_slice(&0x0027u16.to_le_bytes());
    tx_wire[2] = 8u8;
    tx_wire[3..5].copy_from_slice(&0x000Au16.to_le_bytes());
    let quarter_rev = (OUTPUT_CPR / 4.0) as i32;
    tx_wire[5..9].copy_from_slice(&quarter_rev.to_le_bytes());
    tx_wire[9..13].copy_from_slice(&quarter_rev.to_le_bytes());
    tx_wire[13..15].copy_from_slice(&500i16.to_le_bytes());
    tx_wire[15..19].copy_from_slice(&12.5_f32.to_le_bytes());
    tx_wire[19..23].copy_from_slice(&48_100u32.to_le_bytes());
    tx_wire[23..25].copy_from_slice(&42u16.to_le_bytes());
    tx_wire[25..27].copy_from_slice(&55i16.to_le_bytes());

    let decoded = layout.decode_tx(&tx_wire, &info).unwrap();
    assert_eq!(decoded.statusword, 0x0027);
    assert_eq!(decoded.mode_display, 8);
    assert_eq!(decoded.error_code, 0x000A);
    assert!((decoded.output_position_rad.unwrap() - std::f64::consts::FRAC_PI_2).abs() < 1e-4);
    assert!((decoded.output_velocity_rad_s.unwrap() - std::f64::consts::FRAC_PI_2).abs() < 1e-4);
    assert!((decoded.em_torque_nm.unwrap() - 30.3).abs() < 1e-3);
    assert!((decoded.load_torque_nm.unwrap() - 12.5).abs() < 1e-4);
    assert!((decoded.bus_voltage_v.unwrap() - 48.1).abs() < 1e-4);
    assert_eq!(decoded.inverter_temp_c, Some(42.0));
    assert_eq!(decoded.motor_temp_c, Some(55.0));

    let mit = mit_layout();
    assert!(mit.is_mit_mapped());
    assert_eq!(mit.rx_bytes, 23);
    assert_eq!(mit.tx_bytes, 27);
    let mit_cmd = TchlRxCommand {
        controlword: 0x000F,
        mode: -6,
        mit_pos_rad: 1.5,
        mit_vel_rad_s: -0.5,
        mit_torque_nm: 3.25,
        mit_kp: 60.0,
        mit_kd: 2.5,
        ..Default::default()
    };
    let mit_wire = mit.pack_rx(&mit_cmd);
    assert_eq!(mit_wire[2] as i8, -6);
    assert_eq!(f32::from_le_bytes(mit_wire[3..7].try_into().unwrap()), 1.5);
    assert_eq!(
        f32::from_le_bytes(mit_wire[7..11].try_into().unwrap()),
        -0.5
    );
    assert_eq!(
        f32::from_le_bytes(mit_wire[11..15].try_into().unwrap()),
        3.25
    );
    assert_eq!(
        f32::from_le_bytes(mit_wire[15..19].try_into().unwrap()),
        60.0
    );
    assert_eq!(
        f32::from_le_bytes(mit_wire[19..23].try_into().unwrap()),
        2.5
    );
}

#[test]
fn error_code_decoding_covers_faults_warnings_aliases_and_statusword_bit14() {
    let (faults, warnings) = diagnostics::decode_error_code(0x000A, 0x0008);
    assert!(words_has_slot(&faults, 9));
    assert!(!words_any(&warnings));

    let (faults, warnings) = diagnostics::decode_error_code(0x0107, 0x00A7);
    assert!(!words_any(&faults));
    assert!(words_has_slot(&warnings, 53));

    let (faults, warnings) = diagnostics::decode_error_code(0x0108, 0x00A7);
    assert!(!words_any(&faults));
    assert!(words_has_slot(&warnings, 54));

    let (faults, warnings) = diagnostics::decode_error_code(0x0000, 0x0008);
    assert!(words_has_slot(&faults, 63));
    assert!(!words_any(&warnings));

    let (mut state, proto) = make_tchl_daemon(false, false);
    let EthercatProtocol::Tchl(ref sess) = proto else {
        unreachable!()
    };
    let mut tx_wire = vec![0u8; sess.layout.tx_bytes];
    tx_wire[0..2].copy_from_slice(&0x40A7u16.to_le_bytes());
    tx_wire[2] = 8;
    assert!(state.ingest_ethercat_rx(&proto, &tx_wire, Instant::now(), 0.01));
    let summary = state.compute_status_summary();
    assert_eq!(summary["warningBits"], 0);
    assert_eq!(summary["faultBits"], 0);
}

#[test]
fn tchl_daemon_latches_position_respects_brake_cooldown_and_pulses_pp() {
    let (mut state, proto) = make_tchl_daemon(false, false);
    let EthercatProtocol::Tchl(ref sess) = proto else {
        unreachable!()
    };
    let t0 = Instant::now();

    let mut tx_wire = vec![0u8; sess.layout.tx_bytes];
    tx_wire[0..2].copy_from_slice(&0x0021u16.to_le_bytes());
    tx_wire[2] = 8;
    let cpr = state
        .tchl_active
        .as_ref()
        .unwrap()
        .info
        .counts_per_output_rad();
    let actual_counts = (1.234 * cpr).round() as i32;
    tx_wire[5..9].copy_from_slice(&actual_counts.to_le_bytes());
    assert!(state.ingest_ethercat_rx(&proto, &tx_wire, t0, 0.0));

    state.rxpdo_values.insert("target".into(), json!(9.9));
    let mut last_wire = Vec::new();
    state
        .step_ethercat_tx(&proto, t0, 0.0, |w| {
            last_wire = w.to_vec();
            Ok(())
        })
        .unwrap();
    let sent_counts = i32::from_le_bytes(last_wire[3..7].try_into().unwrap());
    assert_eq!(sent_counts, actual_counts);

    tx_wire[0..2].copy_from_slice(&0x0027u16.to_le_bytes());
    state.ingest_ethercat_rx(&proto, &tx_wire, t0 + Duration::from_millis(5), 0.005);
    state
        .step_ethercat_tx(&proto, t0 + Duration::from_millis(5), 0.005, |_| Ok(()))
        .unwrap();

    tx_wire[0..2].copy_from_slice(&0x0021u16.to_le_bytes());
    state.ingest_ethercat_rx(&proto, &tx_wire, t0 + Duration::from_millis(10), 0.010);
    state.rxpdo_values.insert("controlword".into(), json!(15));
    state
        .step_ethercat_tx(&proto, t0 + Duration::from_millis(10), 0.010, |w| {
            last_wire = w.to_vec();
            Ok(())
        })
        .unwrap();
    assert_eq!(u16::from_le_bytes([last_wire[0], last_wire[1]]), 6);

    state
        .step_ethercat_tx(&proto, t0 + Duration::from_millis(250), 0.250, |w| {
            last_wire = w.to_vec();
            Ok(())
        })
        .unwrap();
    assert_eq!(u16::from_le_bytes([last_wire[0], last_wire[1]]), 7);

    state.rxpdo_values.insert("mode".into(), json!(1));
    state.rxpdo_values.insert("target".into(), json!(0.5));
    tx_wire[0..2].copy_from_slice(&0x0027u16.to_le_bytes());
    tx_wire[2] = 1;
    state.ingest_ethercat_rx(&proto, &tx_wire, t0 + Duration::from_millis(260), 0.26);
    state
        .step_ethercat_tx(&proto, t0 + Duration::from_millis(260), 0.26, |w| {
            last_wire = w.to_vec();
            Ok(())
        })
        .unwrap();
    assert_eq!(u16::from_le_bytes([last_wire[0], last_wire[1]]), 0x000F);

    state.rxpdo_values.insert("target".into(), json!(1.0));
    state
        .step_ethercat_tx(&proto, t0 + Duration::from_millis(265), 0.265, |w| {
            last_wire = w.to_vec();
            Ok(())
        })
        .unwrap();
    assert_eq!(u16::from_le_bytes([last_wire[0], last_wire[1]]), 0x003F);

    state
        .step_ethercat_tx(&proto, t0 + Duration::from_millis(270), 0.270, |w| {
            last_wire = w.to_vec();
            Ok(())
        })
        .unwrap();
    assert_eq!(u16::from_le_bytes([last_wire[0], last_wire[1]]), 0x000F);
}

#[test]
fn tchl_homing_35_workflow_advances_through_all_phases() {
    let (mut state, proto) = make_tchl_daemon(false, false);
    let EthercatProtocol::Tchl(ref sess) = proto else {
        unreachable!()
    };
    let t0 = Instant::now();
    let mut tx_wire = vec![0u8; sess.layout.tx_bytes];
    tx_wire[0..2].copy_from_slice(&0x0021u16.to_le_bytes());
    tx_wire[2] = 8;
    state.ingest_ethercat_rx(&proto, &tx_wire, t0, 0.0);

    state
        .start_workflow("position_zero", Some("homing"))
        .unwrap();
    assert!(matches!(
        state.workflow_states.get("position_zero"),
        Some(WorkflowPhase::Running { .. })
    ));

    state
        .tchl_active
        .as_mut()
        .unwrap()
        .homing
        .as_mut()
        .unwrap()
        .phase = HomingPhase::Enabling;
    let mut wire = Vec::new();
    state
        .step_ethercat_tx(&proto, t0 + Duration::from_millis(5), 0.005, |w| {
            wire = w.to_vec();
            Ok(())
        })
        .unwrap();
    assert_eq!(wire[2] as i8, 6);
    assert_eq!(u16::from_le_bytes([wire[0], wire[1]]), 7);

    tx_wire[0..2].copy_from_slice(&0x0027u16.to_le_bytes());
    tx_wire[2] = 6;
    state.ingest_ethercat_rx(&proto, &tx_wire, t0 + Duration::from_millis(10), 0.01);
    state
        .step_ethercat_tx(&proto, t0 + Duration::from_millis(10), 0.01, |w| {
            wire = w.to_vec();
            Ok(())
        })
        .unwrap();
    assert_eq!(u16::from_le_bytes([wire[0], wire[1]]), 0x001F);

    tx_wire[0..2].copy_from_slice(&0x1427u16.to_le_bytes());
    state.ingest_ethercat_rx(&proto, &tx_wire, t0 + Duration::from_millis(15), 0.015);
    state
        .step_ethercat_tx(&proto, t0 + Duration::from_millis(15), 0.015, |w| {
            wire = w.to_vec();
            Ok(())
        })
        .unwrap();
    assert_eq!(u16::from_le_bytes([wire[0], wire[1]]), 6);
    assert_eq!(wire[2] as i8, 8);

    tx_wire[0..2].copy_from_slice(&0x0021u16.to_le_bytes());
    tx_wire[2] = 8;
    state.ingest_ethercat_rx(&proto, &tx_wire, t0 + Duration::from_millis(20), 0.02);
    state
        .step_ethercat_tx(&proto, t0 + Duration::from_millis(20), 0.02, |_| Ok(()))
        .unwrap();
    assert_eq!(
        state.workflow_states.get("position_zero"),
        Some(&WorkflowPhase::Committed)
    );
    assert!(state.tchl_active.as_ref().unwrap().homing.is_none());
}

#[test]
fn tchl_snapshot_guards_mit_switch_and_exposes_coe_tuning_and_workflows() {
    let (mut state, _proto) = make_tchl_daemon(true, true);
    state
        .txpdo_values
        .insert("statusword".into(), 0x0027 as f64);

    let denied = execute_state_action(
        &mut state,
        "pdo.write",
        &json!({ "writes": { "rxpdo.mode": 8 } }),
    );
    assert!(denied.is_err());

    let full = state.build_full_state();
    assert_eq!(full["sdoSource"], "coe");
    assert_eq!(full["pdoTuningSupported"], true);
    assert!(full["tuningGroups"].as_array().unwrap().len() >= 4);
    assert_eq!(full["workflows"].as_array().unwrap().len(), 3);
    assert_eq!(full["workflows"][1]["id"], "tchl_torque_zero");

    execute_state_action(
        &mut state,
        "pdo.tune",
        &json!({ "values": { "tchl.4003": 85.0, "tchl.4004": 3.5 } }),
    )
    .unwrap();
    assert_eq!(state.rxpdo_values["pd_kp"], json!(85.0));
    assert_eq!(state.rxpdo_values["pd_kd"], json!(3.5));
}

#[test]
fn sdo_codec_validates_bounds_readonly_and_disabled_requirements() {
    let mut sdo = sdo::TchlSdoState::default();
    assert!(sdo.enqueue_write("tchl.6075", 5.0, false).is_err());
    assert!(sdo.enqueue_write("tchl.3C01", 1.0, true).is_err());
    assert!(sdo.enqueue_write("tchl.3C01", 1.0, false).is_ok());
    assert!(sdo.enqueue_write("tchl.3500", 5000.0, false).is_err());
    assert!(sdo.enqueue_write("tchl.3503", 1.5, false).is_err());
    assert!(sdo.enqueue_write("tchl.3500", 125.5, false).is_ok());
    assert!(sdo.enqueue_save_eeprom(true).is_err());
    assert!(sdo.enqueue_save_eeprom(false).is_ok());
    assert!(sdo.enqueue_restore_defaults(true).is_err());
    assert!(sdo.enqueue_restore_defaults(false).is_ok());

    assert_eq!(
        catalog::SdoDataType::I16.decode_raw(&(-42i16).to_le_bytes()),
        Some(-42.0)
    );
    assert_eq!(
        catalog::SdoDataType::I16.encode_raw(-42.0).unwrap(),
        (-42i16).to_le_bytes().to_vec()
    );
    assert_eq!(
        catalog::SdoDataType::U32.encode_raw(123_456.0).unwrap(),
        123_456u32.to_le_bytes().to_vec()
    );
}

#[test]
fn tchl_workflow_variant_labels_stay_compact_with_tooltips() {
    let info = TchlDeviceInfo::default();
    let workflows = catalog::build_workflows(&info);
    let pos_zero = workflows
        .iter()
        .find(|w| w["id"] == "position_zero")
        .expect("position_zero workflow");
    let variants = pos_zero["variants"].as_array().expect("variants");
    assert_eq!(variants.len(), 2);
    for var in variants {
        let label = var["label"].as_str().expect("variant label");
        let tip = var["tooltip"].as_str().expect("variant tooltip");
        assert!(
            label.chars().count() <= 6,
            "variant label too wide for narrow panel: {label}"
        );
        assert!(!tip.is_empty());
    }
    assert!(variants[0]["tooltip"].as_str().unwrap().contains("模式 35"));
    assert!(
        variants[1]["tooltip"]
            .as_str()
            .unwrap()
            .contains("Pr8.01=5")
    );
}

#[test]
fn tchl_and_serial_devices_isolate_recordings_outside_project_folder() {
    let workspace = tempfile::tempdir().unwrap();
    let project_dir = workspace.path().join("projects").join("NEO_75H_LD");
    std::fs::create_dir_all(&project_dir).unwrap();

    let mut state = RtlinkDaemonState::new(None, None);
    state.profile.name = "NEO_75H_LD".into();
    state.profile.base_dir = Some(project_dir.clone());
    state.transport = "debugger".into();
    assert_eq!(state.device_root(), project_dir.join("devices"));
    assert_eq!(state.device_target_name(), "NEO_75H_LD");
    assert!(state.device_project_bound());

    state.transport = "serial".into();
    assert_eq!(
        state.device_root(),
        workspace.path().join("devices").join("ld_torque")
    );
    assert!(!state.device_project_bound());
    state.begin_records(&json!("LD-001")).unwrap();
    state.finish_records();
    let db_path = workspace
        .path()
        .join(rt_shared::device_sn::DATA_DIR)
        .join(rt_shared::device_sn::DB_FILE);
    assert!(db_path.is_file());
    assert!(!workspace.path().join("devices").exists());
    assert!(!project_dir.join("devices").exists());

    state.transport = "ethernet".into();
    state.ethernet_protocol = "ethercat".into();
    state.ethercat_slave = 1;
    state.scanned_slaves = RtlinkDaemonState::format_ethercat_slaves(&[ethercat::Slave {
        position: 1,
        vendor: TCHL_VENDOR_ID,
        product: 0x0000_0001,
        name: "TC600E".into(),
        ..Default::default()
    }]);
    assert_eq!(
        state.device_root(),
        workspace.path().join("devices").join("TCHL")
    );
    assert_eq!(state.device_target_name(), "TCHL (TC600E)");
    assert!(!state.device_project_bound());

    let (mut tchl_state, _proto) = make_tchl_daemon(false, false);
    tchl_state.profile.name = "NEO_75H_LD".into();
    tchl_state.profile.base_dir = Some(project_dir.clone());
    assert_eq!(
        tchl_state.device_root(),
        workspace.path().join("devices").join("TCHL")
    );
    assert_eq!(tchl_state.device_target_name(), "TCHL_17 (TC600E)");
    assert!(!tchl_state.device_project_bound());
    let full = tchl_state.build_full_state();
    assert_eq!(full["deviceProjectBound"], false);
    assert_eq!(full["deviceTargetName"], "TCHL_17 (TC600E)");
    assert_eq!(
        full["deviceRoot"],
        json!(workspace.path().join("devices").join("TCHL"))
    );

    tchl_state.begin_records(&json!("TC-001")).unwrap();
    tchl_state.finish_records();
    assert!(db_path.is_file());
    assert!(!workspace.path().join("devices/TCHL").exists());
    assert!(!project_dir.join("devices").exists());
    let db = rusqlite::Connection::open(&db_path).unwrap();
    let (recorded_model, recorded_sn, recorded_project): (String, String, String) = db
        .query_row(
            "SELECT model, unit_sn, project FROM sessions ORDER BY id DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(recorded_model, "TCHL");
    assert_eq!(recorded_sn, "TC-001");
    assert_eq!(recorded_project, "TCHL_17 (TC600E)");

    state.scanned_slaves = RtlinkDaemonState::format_ethercat_slaves(&[ethercat::Slave {
        position: 1,
        vendor: 0x0000_0001,
        product: 0x0000_0002,
        name: "ABD_FOC".into(),
        ..Default::default()
    }]);
    assert_eq!(state.device_root(), project_dir.join("devices"));
    assert!(state.device_project_bound());
}

#[test]
fn tchl_serial_decoder_and_cst_pt_torque_loop_routing_work() {
    assert_eq!(
        decode_coe_string(b"TCHL26F02277\xFF\xFF\x00"),
        Some("TCHL26F02277".to_owned())
    );
    assert_eq!(
        decode_coe_string(b"TC600E\x00\xFF"),
        Some("TC600E".to_owned())
    );
    assert_eq!(decode_coe_string(b"\xFF\xFF\x00"), None);

    let (mut state, proto) = make_tchl_daemon(true, false);
    let crate::daemon::ethercat_pdo::EthercatProtocol::Tchl(tchl_sess) = &proto else {
        panic!("expected tchl protocol");
    };
    state
        .txpdo_values
        .insert("statusword".into(), f64::from(0x0027u16));
    state.rxpdo_values.insert("controlword".into(), json!(15));
    state.rxpdo_values.insert("mode".into(), json!(10));
    state.rxpdo_values.insert("target".into(), json!(3.0));
    state.rxpdo_values.insert("torque_ff".into(), json!(1.5));

    let mut wire = Vec::new();
    state
        .step_tchl_tx(tchl_sess, Instant::now(), 0.0, |bytes| {
            wire.extend_from_slice(bytes);
            Ok(())
        })
        .unwrap();
    assert_eq!(state.rxpdo_actual_values["rx_mode"], 10.0);
    assert!((state.rxpdo_actual_values["rx_torque_nm"] - 3.0).abs() < 1e-6);

    if let Some(tchl) = state.tchl_active.as_mut() {
        tchl.info.mit_torque_closed_loop = true;
    }
    wire.clear();
    state
        .step_tchl_tx(tchl_sess, Instant::now(), 0.01, |bytes| {
            wire.extend_from_slice(bytes);
            Ok(())
        })
        .unwrap();
    assert_eq!(state.rxpdo_actual_values["rx_mode"], -1.0);
    assert!((state.rxpdo_actual_values["rx_torque_nm"] - 4.5).abs() < 1e-6);

    let mut sdo = sdo::TchlSdoState::default();
    sdo.entries.push(json!({"id": "tchl.3C00", "value": 0.0}));
    assert!(sdo.enqueue_write("tchl.3C01", 1.0, false).is_err());
    sdo.entries[0]["value"] = json!(1.0);
    assert!(sdo.enqueue_write("tchl.3C01", 1.0, false).is_ok());
}

#[test]
fn mit_layout_supports_standard_6064_606c_tx_and_unsupported_fallback_hides_mit() {
    let rx = [
        0x6040_0010u32,
        0x6060_0008,
        0x4000_0020,
        0x4001_0020,
        0x4002_0020,
        0x4003_0020,
        0x4004_0020,
    ];
    let tx = [
        0x6041_0010u32,
        0x6061_0008,
        0x603F_0010,
        0x6064_0020,
        0x606C_0020,
        0x6077_0010,
        0x300C_0010,
    ];
    let layout = TchlPdoLayout::from_entries(&rx, &tx);
    assert!(layout.is_mit_mapped());
    assert!(!layout.has_tx(0x4007, 0));

    let mut info = TchlDeviceInfo {
        full_closed_loop: true,
        torque_sensor_enabled: false,
        ..Default::default()
    };
    info.recompute_derived();
    let mut tx_wire = vec![0u8; layout.tx_bytes];
    tx_wire[0..2].copy_from_slice(&0x0027u16.to_le_bytes());
    tx_wire[2] = (-6i8) as u8;
    let half_rev = (OUTPUT_CPR / 2.0) as i32;
    tx_wire[5..9].copy_from_slice(&half_rev.to_le_bytes());
    let decoded = layout.decode_tx(&tx_wire, &info).unwrap();
    assert_eq!(decoded.mode_display, -6);
    assert!((decoded.output_position_rad.unwrap() - std::f64::consts::PI).abs() < 1e-4);

    let (mut state, _) = make_tchl_daemon(false, false);
    let tchl = state.tchl_active.as_mut().unwrap();
    assert!(tchl.mode_options.iter().any(|m| m["value"] == -6));
    assert!(tchl.sdo.entries.iter().any(|e| e["id"] == "tchl.4003"));
    tchl.info.mit_supported = false;
    tchl.sdo.remove_mit_virtual_entries();
    tchl.rebuild_metadata();
    assert!(!tchl.mode_options.iter().any(|m| m["value"] == -6));
    assert!(!tchl.sdo.entries.iter().any(|e| e["id"] == "tchl.4003"));
    assert!(!tchl.sdo.entries.iter().any(|e| e["id"] == "tchl.4004"));
}

#[test]
fn tchl_exposes_phase_current_rms_without_dq_axis_channels_and_syncs_scope_profile() {
    let (mut state, proto) = make_tchl_daemon(true, false);
    let EthercatProtocol::Tchl(session) = &proto else {
        panic!("expected Tchl protocol");
    };

    let full = state.build_full_state();
    let tx_entries = full["txpdoEntries"].as_array().unwrap();
    let cur_entry = tx_entries
        .iter()
        .find(|e| e["id"] == "phase_current_rms_a")
        .expect("phase_current_rms_a in txpdoEntries");
    assert_eq!(cur_entry["label"], "相电流有效值");
    assert_eq!(cur_entry["unit"], "A");
    assert!(!tx_entries.iter().any(|e| e["id"] == "id_a"));
    assert!(!tx_entries.iter().any(|e| e["id"] == "iq_a"));

    let scope_prof = state
        .active_external_scope_profile()
        .expect("tchl scope profile");
    let scope_channels = scope_prof["channels"].as_array().unwrap();
    let scope_cur = scope_channels
        .iter()
        .find(|c| c["id"] == "phase_current_rms_a")
        .expect("phase_current_rms_a in scope_profile");
    assert_eq!(scope_cur["label"], "Tx 相电流有效值");
    assert_eq!(scope_cur["unit"], "A");
    for forbidden in ["id_a", "iq_a", "rx_id_a", "rx_iq_a", "cmd_id_a", "cmd_iq_a"] {
        assert!(
            !scope_channels.iter().any(|c| c["id"] == forbidden),
            "unexpected dq channel {forbidden} in tchl scope_profile"
        );
    }

    let mut tx_wire = vec![0u8; session.layout.tx_bytes];
    tx_wire[0..2].copy_from_slice(&0x0027u16.to_le_bytes());
    tx_wire[2] = 8u8;
    tx_wire[13..15].copy_from_slice(&500i16.to_le_bytes());
    assert!(state.decode_tchl_feedback(session, &tx_wire).is_some());
    assert!(
        (state
            .txpdo_values
            .get("phase_current_rms_a")
            .copied()
            .unwrap()
            - 2.70)
            .abs()
            < 1e-4
    );
    assert!(!state.txpdo_values.contains_key("iq_a"));
    assert!(!state.txpdo_values.contains_key("id_a"));

    state.pending_scope_actions.clear();
    let in_house_scope = json!({
        "name": "NEO_80E",
        "channels": [
            {"id": "id_a", "label": "Tx d 轴电流", "unit": "A"},
            {"id": "iq_a", "label": "Tx q 轴电流", "unit": "A"}
        ]
    });
    let _ = crate::daemon::actions::execute_state_action(
        &mut state,
        "device.load_description",
        &json!({
            "profile": { "name": "NEO_80E" },
            "scopeProfile": in_house_scope
        }),
    )
    .unwrap();
    assert!(
        state.pending_scope_actions.is_empty(),
        "reloading rtcode project while connected to TCHL must not overwrite TCHL scope profile"
    );

    state.sync_scope_profile();
    let (_, applied_tchl) = state.pending_scope_actions.pop_back().unwrap();
    assert!(
        applied_tchl["profile"]["name"]
            .as_str()
            .unwrap()
            .starts_with("TCHL · ")
    );

    state.pending_scope_actions.clear();
    state.end_link();
    state.sync_scope_profile();
    let (_, restored) = state.pending_scope_actions.pop_back().unwrap();
    assert_eq!(restored["profile"]["name"], "NEO_80E");
}
