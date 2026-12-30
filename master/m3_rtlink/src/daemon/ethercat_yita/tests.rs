use super::catalog::{SDO_SPECS, SdoDataType, format_sdo_entry};
use super::diagnostics::decode_fault_state;
use super::*;
use crate::daemon::{RtlinkDaemonState, ethercat_pdo::EthercatProtocol, execute_state_action};
use serde_json::json;
use std::time::{Duration, Instant};

fn build_yita_daemon() -> (RtlinkDaemonState, EthercatProtocol) {
    let mut state = RtlinkDaemonState::initialize(None, None);
    state.connected = true;
    state.transport = "ethernet".into();
    state.ethernet_protocol = "ethercat".into();
    state.ethercat_nic = "eth0".into();
    state.ethercat_slave = 1;
    state.ethercat_pdo_active = true;
    state.ethercat_session_claimed = true;

    let mut info = YitaDeviceInfo {
        device_name: "YITA_Objects".into(),
        firmware_version: Some(0x0104),
        serial_number: "YITA20260001".into(),
        active_actuator_model: Some(100),
        reduction_ratio: 100.0,
        current_limit_a: 30.0,
        velocity_limit_rad_s: 12.0,
        pos_limit_min_rad: Some(-3.14),
        pos_limit_max_rad: Some(3.14),
        supported_modes_mask: (1 << 0) | (1 << 2) | (1 << 3) | (1 << 7) | (1 << 8) | (1 << 9),
        save_supported: true,
        restore_supported: true,
        initial_pos_rad: 0.25,
        initial_mode: 8,
        ..Default::default()
    };
    info.recompute_derived();

    let layout = YitaPdoLayout::default_1600_1a00();
    let mut sdo = sdo::YitaSdoState::default();
    for spec in SDO_SPECS {
        sdo.entries
            .push(format_sdo_entry(spec, 1.0, spec.writable.then_some(1.0)));
    }
    sdo.generation = 1;

    let yita = YitaRuntimeState::new(info, layout.clone(), false, 0, sdo);
    state.rxpdo_values.insert("controlword".into(), json!(6));
    state.rxpdo_values.insert("mode".into(), json!(8));
    state.rxpdo_values.insert("target".into(), json!(0.25));
    state.rxpdo_values.insert("velocity_ff".into(), json!(0.0));
    state.rxpdo_values.insert("torque_ff".into(), json!(0.0));
    state.yita_active = Some(yita);

    let proto = EthercatProtocol::Yita(Box::new(YitaSession {
        layout,
        dc_enabled: false,
        dc_period_us: 0,
    }));
    (state, proto)
}

#[allow(clippy::too_many_arguments)]
fn encode_yita_tx_frame(
    sw: u16,
    pos_rad: f32,
    vel_rad_s: f32,
    trq_nm: f32,
    mode: i8,
    current_a: f32,
    inner_enc: u32,
    outer_enc: u32,
    motor_rpm: i32,
    motor_trq: i32,
    mos_temp: f32,
    coil_temp: f32,
    vbus: f32,
) -> [u8; 48] {
    let mut buf = [0u8; 48];
    buf[0..2].copy_from_slice(&sw.to_le_bytes());
    buf[2..6].copy_from_slice(&pos_rad.to_le_bytes());
    buf[6..10].copy_from_slice(&vel_rad_s.to_le_bytes());
    buf[10..14].copy_from_slice(&trq_nm.to_le_bytes());
    buf[14] = mode as u8;
    buf[16..20].copy_from_slice(&current_a.to_le_bytes());
    buf[20..24].copy_from_slice(&inner_enc.to_le_bytes());
    buf[24..28].copy_from_slice(&outer_enc.to_le_bytes());
    buf[28..32].copy_from_slice(&motor_rpm.to_le_bytes());
    buf[32..36].copy_from_slice(&motor_trq.to_le_bytes());
    buf[36..40].copy_from_slice(&mos_temp.to_le_bytes());
    buf[40..44].copy_from_slice(&coil_temp.to_le_bytes());
    buf[44..48].copy_from_slice(&vbus.to_le_bytes());
    buf
}

#[test]
fn yita_default_pdo_layout_matches_esi_16b_rx_and_48b_tx() {
    let layout = YitaPdoLayout::default_1600_1a00();
    assert_eq!(layout.rx_bytes, 16);
    assert_eq!(layout.tx_bytes, 48);

    let cmd = YitaRxCommand {
        controlword: 0x000F,
        mode: 8,
        target_pos_rad: 1.25,
        target_vel_rad_s: -0.5,
        target_torque_nm: 3.75,
    };
    let wire = layout.pack_rx(&cmd);
    assert_eq!(wire.len(), 16);
    assert_eq!(u16::from_le_bytes([wire[0], wire[1]]), 0x000F);
    assert_eq!(f32::from_le_bytes(wire[2..6].try_into().unwrap()), 1.25);
    assert_eq!(f32::from_le_bytes(wire[6..10].try_into().unwrap()), -0.5);
    assert_eq!(f32::from_le_bytes(wire[10..14].try_into().unwrap()), 3.75);
    assert_eq!(wire[14] as i8, 8);
    assert_eq!(wire[15], 0);

    let info = YitaDeviceInfo::default();
    let tx = encode_yita_tx_frame(
        0x0027, 0.5, -1.25, 8.5, 8, 4.2, 123_456, 654_321, -1200, 9, 42.5, 51.0, 48.2,
    );
    let dec = layout.decode_tx(&tx, &info).unwrap();
    assert_eq!(dec.statusword, 0x0027);
    assert_eq!(dec.mode_display, 8);
    assert!((dec.output_position_rad.unwrap() - 0.5).abs() < 1e-6);
    assert!((dec.output_velocity_rad_s.unwrap() + 1.25).abs() < 1e-6);
    assert!((dec.em_torque_nm.unwrap() - 8.5).abs() < 1e-6);
    assert!((dec.motor_position_rad.unwrap() - 50.0).abs() < 1e-4);
    assert_eq!(dec.motor_velocity_rpm, Some(-1200.0));
    assert_eq!(dec.motor_torque_raw_nm, Some(9));
    assert!((dec.iq_a.unwrap() - 4.2).abs() < 1e-5);
    assert_eq!(dec.inner_encoder_counts, Some(123_456));
    assert_eq!(dec.outer_encoder_counts, Some(654_321));
    assert!((dec.inverter_temp_c.unwrap() - 42.5).abs() < 1e-5);
    assert!((dec.motor_temp_c.unwrap() - 51.0).abs() < 1e-5);
    assert!((dec.bus_voltage_v.unwrap() - 48.2).abs() < 1e-4);
}

#[test]
fn yita_identification_serial_decoding_and_sdo_f32_codec_work() {
    let slave = ethercat::Slave {
        position: 1,
        name: "YT_Objects".into(),
        vendor: YITA_VENDOR_ID,
        product: YITA_PRODUCT_CODE,
        revision: 4,
        serial: 0x0000_002A,
        alias: 0,
        state: 2,
        mailbox_protocols: 0x0C,
        output_bits: 128,
        input_bits: 384,
        al_code: 0,
    };
    assert!(is_yita_slave_info(&slave));
    assert_eq!(
        normalize_yita_serial(" YITA-SN009/A. \0"),
        Some("YITA-SN009_A".into())
    );
    assert_eq!(
        normalize_yita_serial(" YT-SN009/A. \0"),
        Some("YITA-SN009_A".into())
    );
    let mut raw_sn = [0u8; 20];
    raw_sn[..10].copy_from_slice(b"YITA100P07");
    assert_eq!(decode_serial_bytes(&raw_sn), Some("YITA-YITA100P07".into()));

    let encoded = SdoDataType::F32.encode_raw(12.345).unwrap();
    let decoded = SdoDataType::F32.decode_raw(&encoded).unwrap();
    assert!((decoded - 12.345).abs() < 1e-4);
}

#[test]
fn yita_cia402_enable_csp_csv_cst_and_snapshot_metadata_work() {
    let (mut state, proto) = build_yita_daemon();
    let t0 = Instant::now();

    let tx_ready = encode_yita_tx_frame(
        0x0021, 0.4, 0.0, 0.0, 8, 0.0, 10, 20, 0, 0, 30.0, 32.0, 48.0,
    );
    assert!(state.ingest_ethercat_rx(&proto, &tx_ready, t0, 0.0));

    let mut last_wire = Vec::new();
    state
        .step_ethercat_tx(&proto, t0, 0.0, |w| {
            last_wire = w.to_vec();
            Ok(())
        })
        .unwrap();
    assert_eq!(u16::from_le_bytes([last_wire[0], last_wire[1]]), 0);
    assert!((f32::from_le_bytes(last_wire[2..6].try_into().unwrap()) - 0.4).abs() < 1e-6);

    execute_state_action(&mut state, "device.enable", &Value::Null).unwrap();

    state
        .step_ethercat_tx(&proto, t0 + Duration::from_millis(2), 0.002, |w| {
            last_wire = w.to_vec();
            Ok(())
        })
        .unwrap();
    assert_eq!(u16::from_le_bytes([last_wire[0], last_wire[1]]), 7);

    let tx_switched = encode_yita_tx_frame(
        0x0023, 0.4, 0.0, 0.0, 8, 0.0, 10, 20, 0, 0, 30.0, 32.0, 48.0,
    );
    state.ingest_ethercat_rx(&proto, &tx_switched, t0 + Duration::from_millis(4), 0.004);
    state
        .step_ethercat_tx(&proto, t0 + Duration::from_millis(4), 0.004, |w| {
            last_wire = w.to_vec();
            Ok(())
        })
        .unwrap();
    assert_eq!(u16::from_le_bytes([last_wire[0], last_wire[1]]), 15);

    let tx_enabled = encode_yita_tx_frame(
        0x0027, 0.4, 0.0, 0.0, 8, 0.5, 10, 20, 0, 0, 30.0, 32.0, 48.0,
    );
    state.ingest_ethercat_rx(&proto, &tx_enabled, t0 + Duration::from_millis(6), 0.006);

    execute_state_action(
        &mut state,
        "pdo.write",
        &json!({
            "writes": {
                "rxpdo.target": 1.2,
                "rxpdo.velocity_ff": 0.5,
                "rxpdo.torque_ff": 2.0
            }
        }),
    )
    .unwrap();
    state
        .step_ethercat_tx(&proto, t0 + Duration::from_millis(8), 0.008, |w| {
            last_wire = w.to_vec();
            Ok(())
        })
        .unwrap();
    assert_eq!(u16::from_le_bytes([last_wire[0], last_wire[1]]), 15);
    assert!((f32::from_le_bytes(last_wire[2..6].try_into().unwrap()) - 1.2).abs() < 1e-5);
    assert!((f32::from_le_bytes(last_wire[6..10].try_into().unwrap()) - 0.5).abs() < 1e-5);
    assert!((f32::from_le_bytes(last_wire[10..14].try_into().unwrap()) - 2.0).abs() < 1e-5);

    execute_state_action(
        &mut state,
        "pdo.write",
        &json!({
            "writes": {
                "rxpdo.mode": 10,
                "rxpdo.target": 3.5,
                "rxpdo.torque_ff": 0.5
            }
        }),
    )
    .unwrap();
    state
        .step_ethercat_tx(&proto, t0 + Duration::from_millis(10), 0.010, |w| {
            last_wire = w.to_vec();
            Ok(())
        })
        .unwrap();
    assert_eq!(last_wire[14] as i8, 10);
    assert!((f32::from_le_bytes(last_wire[10..14].try_into().unwrap()) - 4.0).abs() < 1e-5);

    let full = state.build_full_state();
    assert_eq!(full["sdoSource"], "coe");
    assert_eq!(full["deviceModel"], "YITA");
    assert_eq!(full["deviceProjectBound"], false);
    assert_eq!(full["capabilities"]["canSdoSave"], true);
    assert_eq!(full["capabilities"]["canSdoRestore"], true);
    assert!(
        full["tuningGroups"]
            .as_array()
            .is_some_and(|g| !g.is_empty())
    );
    let workflows = full["workflows"].as_array().expect("workflows array");
    let wf_ids: Vec<&str> = workflows.iter().filter_map(|w| w["id"].as_str()).collect();
    assert_eq!(
        wf_ids,
        vec![
            "encoder_calibration",
            "electrical_zero",
            "position_zero",
            "yita_friction_id"
        ]
    );

    execute_state_action(&mut state, "device.disable", &Value::Null).unwrap();
    let tx_disabled = encode_yita_tx_frame(
        0x0040, 0.4, 0.0, 0.0, 8, 0.0, 10, 20, 0, 0, 30.0, 32.0, 48.0,
    );
    state.ingest_ethercat_rx(&proto, &tx_disabled, t0 + Duration::from_millis(12), 0.012);

    let blocked_elec = execute_state_action(
        &mut state,
        "workflow.start",
        &json!({"id": "electrical_zero"}),
    );
    assert!(blocked_elec.is_err());

    execute_state_action(
        &mut state,
        "workflow.start",
        &json!({"id": "encoder_calibration"}),
    )
    .unwrap();
    assert!(
        state
            .yita_active
            .as_ref()
            .unwrap()
            .active_workflow
            .is_some()
    );
    execute_state_action(
        &mut state,
        "workflow.discard",
        &json!({"id": "encoder_calibration"}),
    )
    .unwrap();
    assert!(
        state
            .yita_active
            .as_ref()
            .unwrap()
            .active_workflow
            .is_none()
    );
}

#[test]
fn yita_fault_classification_maps_2130_bitmask_warnings_and_cia402() {
    let (f_uncal, w_none) = decode_fault_state(0x3010, 0x0000_3010, 0, 0x0008);
    assert_eq!(f_uncal[0], (1 << 4) | (1 << 12) | (1 << 13));
    assert_eq!(w_none[0], 0);

    let (f_oc, w_temp) = decode_fault_state(0x0002, 0x0000_0002, 0x0000_0003, 0x0088);
    assert_eq!(f_oc[0], 1 << 1);
    assert_eq!(w_temp[0], (1 << 16) | (1 << 17));

    let (f_cia_sensor, _) = decode_fault_state(0x7300, 0, 0, 0x0008);
    assert_eq!(f_cia_sensor[0], 1 << 29);

    let (f_sw_only, _) = decode_fault_state(0, 0, 0, 0x0008);
    assert_eq!(f_sw_only[1], 1 << 31);

    let mut cal_bytes = [0u8; 64];
    cal_bytes[4..8].copy_from_slice(&1u32.to_le_bytes());
    cal_bytes[8..12].copy_from_slice(&1u32.to_le_bytes());
    cal_bytes[16..20].copy_from_slice(&USER_CALI_COMPLETED.to_le_bytes());
    cal_bytes[24..28].copy_from_slice(&3u32.to_le_bytes());
    let snap = YitaCalibrationSnapshot::decode(&cal_bytes).unwrap();
    assert!(snap.can_start && snap.calibrated);
    assert_eq!(snap.phase, USER_CALI_COMPLETED);
    assert_eq!(snap.attempt, 3);
}
