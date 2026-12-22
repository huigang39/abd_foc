use super::ld_torque::*;
use super::*;
use crate::serial::MemorySerialStream;
use std::sync::{Arc, Mutex};

struct SharedMemoryStream {
    inner: Arc<Mutex<MemorySerialStream>>,
}

impl SerialStream for SharedMemoryStream {
    fn write_all(&mut self, data: &[u8]) -> Result<(), String> {
        self.inner.lock().unwrap().write_all(data)
    }

    fn read_available(&mut self, buf: &mut [u8]) -> Result<usize, String> {
        self.inner.lock().unwrap().read_available(buf)
    }

    fn clear_buffers(&mut self) -> Result<(), String> {
        self.inner.lock().unwrap().clear_buffers()
    }
}

#[test]
fn ld_protocol_frames_match_factory_manual_examples() {
    assert_eq!(
        cmd_start_stream(0x01),
        vec![
            0x55, 0xAA, 0x01, 0x00, 0x03, 0x51, 0x09, 0x01, 0x5A, 0xCC, 0x33
        ]
    );
    assert_eq!(
        cmd_stop_stream(0x01),
        vec![
            0x55, 0xAA, 0x01, 0x00, 0x03, 0x51, 0x09, 0x00, 0x5B, 0xCC, 0x33
        ]
    );
    assert_eq!(
        cmd_tare(0x01),
        vec![0x55, 0xAA, 0x01, 0x00, 0x02, 0x51, 0x0F, 0x5C, 0xCC, 0x33]
    );
    assert_eq!(
        cmd_single_read(0x01),
        vec![0x55, 0xAA, 0x01, 0x00, 0x02, 0x51, 0x10, 0x43, 0xCC, 0x33]
    );

    let manual_data: [u8; 14] = [
        0x55, 0xAA, 0x01, 0x00, 0x06, 0x41, 0x10, 0x8D, 0x27, 0x93, 0x42, 0x2C, 0xCC, 0x33,
    ];
    let mut parser = LdParser::default();
    let events = parser.feed(&manual_data);
    assert_eq!(events.len(), 1);
    match events[0] {
        ParsedEvent::Torque { addr, torque_nm } => {
            assert_eq!(addr, 0x01);
            assert!((torque_nm - 73.57724).abs() < 1e-4);
        }
        ref other => panic!("unexpected event: {other:?}"),
    }
}

#[test]
fn ld_parser_recovers_from_noise_and_split_frames() {
    let mut parser = LdParser::default();
    let frame = build_frame(0x01, PKT_RESP, FUNC_DATA, &(-12.25f32).to_le_bytes());
    let mut bad = frame.clone();
    bad[11] ^= 0xFF;

    let mut chunk = vec![0x00, 0x55, 0x11];
    chunk.extend_from_slice(&bad);
    chunk.extend_from_slice(&frame[..5]);
    let first = parser.feed(&chunk);
    assert!(first.contains(&ParsedEvent::ChecksumError));
    assert!(
        !first
            .iter()
            .any(|e| matches!(e, ParsedEvent::Torque { .. }))
    );

    let second = parser.feed(&frame[5..]);
    assert_eq!(
        second,
        vec![ParsedEvent::Torque {
            addr: 0x01,
            torque_nm: -12.25
        }]
    );
}

#[test]
fn ld_device_streams_samples_applies_sdo_and_handles_tare() {
    let mem = Arc::new(Mutex::new(MemorySerialStream::default()));
    let settings = ExternalDeviceSettings {
        port: "COM7".into(),
        ..Default::default()
    };
    let mut dev = LdTorqueDevice::connect(
        settings,
        Box::new(SharedMemoryStream {
            inner: Arc::clone(&mem),
        }),
    )
    .unwrap();
    assert_eq!(mem.lock().unwrap().tx_log.len(), 1);
    assert_eq!(mem.lock().unwrap().tx_log[0], cmd_start_stream(0x01));

    let f1 = build_frame(0x01, PKT_RESP, FUNC_DATA, &10.5f32.to_le_bytes());
    let f2 = build_frame(0x01, PKT_RESP, FUNC_DATA, &11.0f32.to_le_bytes());
    {
        let mut guard = mem.lock().unwrap();
        guard.push_rx(&f1);
        guard.push_rx(&f2);
    }
    let tick = dev.tick(Instant::now(), 0.010);
    assert_eq!(tick.samples.len(), 2);
    assert!(tick.samples[0].time_s < tick.samples[1].time_s);
    assert!((tick.samples[1].txpdo["sensor_torque_nm"] - 11.0).abs() < 1e-4);

    dev.write_sdo("serial.ld.zero_offset_nm", &json!(1.0))
        .unwrap();
    dev.write_sdo("serial.ld.scale_factor", &json!(-1.0))
        .unwrap();
    assert!((dev.txpdo_values()["sensor_torque_nm"] - (-10.0)).abs() < 1e-4);

    let stop_ack = build_frame(0x01, PKT_RESP, FUNC_CONTINUOUS_UPLOAD, &[0x00]);
    let tare_ack = build_frame(0x01, PKT_RESP, FUNC_TARE, &[0x00]);
    {
        let mut guard = mem.lock().unwrap();
        guard.push_rx(&stop_ack);
        guard.push_rx(&tare_ack);
    }
    let res = dev.perform_action("tare", &json!({})).unwrap();
    assert!(res.message.contains("去皮"));
    let log = mem.lock().unwrap().tx_log.clone();
    assert!(log.iter().any(|f| f == &cmd_tare(0x01)));
    assert_eq!(log.last().unwrap(), &cmd_start_stream(0x01));
}

#[test]
fn daemon_serial_mode_previews_and_runs_external_device_sdo_and_actions() {
    use crate::daemon::{RtlinkDaemonState, handle_rpc_request, sdo};

    let mut state = RtlinkDaemonState::initialize(None, None);
    let set_resp = handle_rpc_request(
        &mut state,
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "device.configure",
            "params": {
                "transport": "serial",
                "serialDevice": "ld_torque",
                "serialPort": "COM9",
                "serialBaudRate": 256000,
                "serialAddress": 1
            }
        }),
    );
    let preview_state = &set_resp["result"];
    assert_eq!(preview_state["transport"], "serial");
    assert_eq!(preview_state["deviceKind"], "sensor");
    assert_eq!(preview_state["deviceCapabilities"]["isJoint"], false);
    assert_eq!(preview_state["connection"]["serialPort"], "COM9");
    assert_eq!(preview_state["connection"]["serialBaudRate"], 256000);
    assert!(
        preview_state["txpdoEntries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["id"] == "sensor_torque_nm")
    );
    assert!(
        preview_state["sdoEntries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["id"] == "serial.ld.continuous_upload" && e["preview"] == true)
    );

    let mem = Arc::new(Mutex::new(MemorySerialStream::default()));
    let dev = LdTorqueDevice::connect(
        state.serial_settings.clone(),
        Box::new(SharedMemoryStream {
            inner: Arc::clone(&mem),
        }),
    )
    .unwrap();
    state.txpdo_values = dev.txpdo_values();
    state.rxpdo_actual_values = dev.rxpdo_actual_values();
    state.external_diagnostic_profile = Some(dev.diagnostic_profile());
    state.external_device = Some(Box::new(dev));
    state.connected = true;

    let sample_frame = build_frame(0x01, PKT_RESP, FUNC_DATA, &24.5f32.to_le_bytes());
    mem.lock().unwrap().push_rx(&sample_frame);
    let mut jl = None;
    let mut canfd = None;
    let mut ecat = None;
    state.tick_hardware(&mut jl, &mut canfd, &mut ecat);
    assert!((state.txpdo_values["sensor_torque_nm"] - 24.5).abs() < 1e-4);

    let full = state.build_full_state();
    assert_eq!(full["sdoSource"], "device");
    assert_eq!(full["statusSummary"]["state"], "streaming");
    assert_eq!(full["devicePanel"]["connected"], true);

    let shared = Arc::new(Mutex::new(state));
    let write_resp = sdo::dispatch(
        &shared,
        &json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "sdo.write",
            "params": {
                "key": "serial.ld.zero_offset_nm",
                "value": 4.5
            }
        }),
    );
    assert!(write_resp.get("error").is_none());
    let updated = &write_resp["result"];
    assert!((updated["txpdoValues"]["sensor_torque_nm"].as_f64().unwrap() - 20.0).abs() < 1e-4);

    let act_resp = {
        let mut guard = shared.lock().unwrap();
        handle_rpc_request(
            &mut guard,
            &json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "device.action",
                "params": { "action": "soft_zero" }
            }),
        )
    };
    assert!(act_resp.get("error").is_none());
    assert!(
        act_resp["result"]["state"]["txpdoValues"]["sensor_torque_nm"]
            .as_f64()
            .unwrap()
            .abs()
            < 1e-4
    );

    let joint_err = {
        let mut guard = shared.lock().unwrap();
        handle_rpc_request(
            &mut guard,
            &json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "device.enable",
                "params": {}
            }),
        )
    };
    assert!(joint_err.get("error").is_some());
}

#[test]
fn smh_protocol_frames_and_commands_match_manual_examples() {
    use super::smh_torque::*;

    assert_eq!(xor8(&CMD_ZERO_POS_SAVE[..4]), CMD_ZERO_POS_SAVE[4]);
    assert_eq!(xor8(&CMD_ZERO_NEG_SAVE[..4]), CMD_ZERO_NEG_SAVE[4]);
    assert_eq!(xor8(&CMD_ZERO_POS_TEMP[..4]), CMD_ZERO_POS_TEMP[4]);
    assert_eq!(xor8(&CMD_ZERO_NEG_TEMP[..4]), CMD_ZERO_NEG_TEMP[4]);

    let mut parser = SmhParser::default();
    let pos_frame = [0x8A, 0x00, 0x39, 0x30, 0x00, 0x83];
    let neg_frame = [0x8A, 0x00, 0xC7, 0xCF, 0xFF, 0x7D];
    let mut mixed = vec![0x00, 0x12];
    mixed.extend_from_slice(&pos_frame);
    mixed.extend_from_slice(&neg_frame[..3]);
    let first = parser.feed(&mixed);
    assert_eq!(
        first,
        vec![SmhEvent::Torque {
            status: 0x00,
            torque_nm: 123.45
        }]
    );
    let second = parser.feed(&neg_frame[3..]);
    assert_eq!(
        second,
        vec![SmhEvent::Torque {
            status: 0x00,
            torque_nm: -123.45
        }]
    );

    parser.accept_temperature = true;
    let temp_pos = [0x92, 0x25, 0xB7];
    let temp_neg = [0x92, 0xDB, 0x49];
    assert_eq!(
        parser.feed(&temp_pos),
        vec![SmhEvent::Temperature { temp_c: 37.0 }]
    );
    assert_eq!(
        parser.feed(&temp_neg),
        vec![SmhEvent::Temperature { temp_c: -37.0 }]
    );

    parser.accept_temperature = false;
    parser.accept_diagnostic = true;
    let mut diag_frame = [0x1A, 0x01, 0x00, 0x00, 0x00, 0x11, 0x00, 0x0A, 0x00];
    diag_frame[8] = xor8(&diag_frame[..8]);
    assert_eq!(
        parser.feed(&diag_frame),
        vec![SmhEvent::Diagnostic {
            status: 0x01,
            diag_byte: 0x0A
        }]
    );
}

#[test]
fn smh_device_streams_reads_temperature_diagnostics_and_zeroes() {
    use super::smh_torque::*;

    let mem = Arc::new(Mutex::new(MemorySerialStream::default()));
    let mut settings = ExternalDeviceSettings::default();
    settings.apply_device_defaults("smh_torque");
    settings.port = "COM8".into();
    assert_eq!(settings.baud_rate, 2_500_000);

    let mut dev = SmhTorqueDevice::connect(
        settings,
        Box::new(SharedMemoryStream {
            inner: Arc::clone(&mem),
        }),
    )
    .unwrap();
    assert_eq!(mem.lock().unwrap().tx_log[0], CMD_START_STREAM);

    mem.lock()
        .unwrap()
        .push_rx(&[0x8A, 0x00, 0x39, 0x30, 0x00, 0x83]);
    let tick = dev.tick(Instant::now(), 0.005);
    assert_eq!(tick.samples.len(), 1);
    assert!((tick.samples[0].txpdo["sensor_torque_nm"] - 123.45).abs() < 1e-4);

    dev.perform_action("stop_stream", &json!({})).unwrap();
    assert_eq!(mem.lock().unwrap().tx_log.last().unwrap(), &CMD_STOP_STREAM);

    mem.lock().unwrap().push_rx(&[0x92, 0x25, 0xB7]);
    let temp = dev.perform_action("read_temperature", &json!({})).unwrap();
    assert!(temp.message.contains("37"));
    assert_eq!(dev.txpdo_values()["sensor_temperature_c"], 37.0);

    let mut diag_frame = [0x1A, 0x01, 0x00, 0x00, 0x00, 0x11, 0x00, 0x02, 0x00];
    diag_frame[8] = xor8(&diag_frame[..8]);
    mem.lock().unwrap().push_rx(&diag_frame);
    let diag = dev.perform_action("read_diagnostics", &json!({})).unwrap();
    assert!(diag.message.contains("异常"));
    let summary = dev.status_summary();
    assert_eq!(summary["state"], "fault");
    let fault_bits = summary["faultBits"].as_u64().unwrap();
    assert_ne!(fault_bits & (1 << 2), 0);
    assert_ne!(fault_bits & (1 << 3), 0);

    dev.perform_action("zero_pos_save", &json!({})).unwrap();
    assert!(
        mem.lock()
            .unwrap()
            .tx_log
            .iter()
            .any(|f| f == &CMD_ZERO_POS_SAVE)
    );
    dev.perform_action("zero_neg_temp", &json!({})).unwrap();
    assert!(
        mem.lock()
            .unwrap()
            .tx_log
            .iter()
            .any(|f| f == &CMD_ZERO_NEG_TEMP)
    );
}

#[test]
fn daemon_switching_to_smh_applies_2m5_baud_and_hides_address_field() {
    use crate::daemon::{RtlinkDaemonState, handle_rpc_request};

    let mut state = RtlinkDaemonState::initialize(None, None);
    let resp = handle_rpc_request(
        &mut state,
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "device.configure",
            "params": {
                "transport": "serial",
                "serialDevice": "smh_torque",
                "serialPort": "COM8"
            }
        }),
    );
    let result = &resp["result"];
    assert_eq!(result["connection"]["serialDevice"], "smh_torque");
    assert_eq!(result["connection"]["serialBaudRate"], 2_500_000);
    assert_eq!(result["connection"]["serialHasAddress"], false);
    assert!(
        result["txpdoEntries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["id"] == "sensor_temperature_c")
    );
    assert!(
        result["sdoEntries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["id"] == "serial.smh.continuous_upload")
    );
}

#[test]
fn external_sensor_enforces_capabilities_and_exposes_adapter_exchange_and_pdo_read() {
    use super::ld_torque::*;
    use crate::daemon::{RtlinkDaemonState, handle_rpc_request, sdo};

    let mut state = RtlinkDaemonState::initialize(None, None);
    state.transport = "serial".into();
    let mem = Arc::new(Mutex::new(MemorySerialStream::default()));
    let dev = LdTorqueDevice::connect(
        state.serial_settings.clone(),
        Box::new(SharedMemoryStream {
            inner: Arc::clone(&mem),
        }),
    )
    .unwrap();
    state.txpdo_values = dev.txpdo_values();
    state.external_device = Some(Box::new(dev));
    state.connected = true;

    let sample_frame = build_frame(0x01, PKT_RESP, FUNC_DATA, &24.5f32.to_le_bytes());
    mem.lock().unwrap().push_rx(&sample_frame);
    let mut jl = None;
    let mut canfd = None;
    let mut ecat = None;
    state.tick_hardware(&mut jl, &mut canfd, &mut ecat);

    let caps_resp = handle_rpc_request(
        &mut state,
        &json!({"jsonrpc":"2.0","id":1,"method":"device.query","params":{"view":"capabilities"}}),
    );
    assert_eq!(caps_resp["result"]["capabilities"]["isExternal"], true);
    assert_eq!(caps_resp["result"]["capabilities"]["canSdoSave"], false);
    assert_eq!(
        caps_resp["result"]["capabilities"]["canUpdateTransfer"],
        false
    );

    let exch_resp = handle_rpc_request(
        &mut state,
        &json!({"jsonrpc":"2.0","id":2,"method":"adapter.exchange","params":{"action":"read"}}),
    );
    assert_eq!(exch_resp["result"]["ok"], true);
    assert!(exch_resp["result"]["timestampS"].as_f64().is_some());
    assert!(
        exch_resp["result"]["measurements"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["id"] == "sensor_torque_nm"
                && m["unit"].as_str().is_some_and(|u| !u.is_empty()))
    );

    let pdo_resp = handle_rpc_request(
        &mut state,
        &json!({"jsonrpc":"2.0","id":3,"method":"pdo.read","params":{}}),
    );
    assert!(pdo_resp["result"]["txpdo"]["sensor_torque_nm"].is_number());

    let ota_err = handle_rpc_request(
        &mut state,
        &json!({"jsonrpc":"2.0","id":4,"method":"update.transfer","params":{}}),
    );
    assert!(ota_err.get("error").is_some());

    let shared = Arc::new(Mutex::new(state));
    let save_err = sdo::dispatch(
        &shared,
        &json!({"jsonrpc":"2.0","id":5,"method":"sdo.save","params":{}}),
    );
    assert!(save_err.get("error").is_some());
}
