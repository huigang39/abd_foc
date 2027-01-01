use super::*;
use std::cell::RefCell;

#[test]
fn write_log_names_parameters_units_and_switch_states() {
    let velocity = json!({"group":"摩擦辨识","label":"速度限幅","unit":"rad/s"});
    let tuning = json!({"key":"sdo.9302","temporary":true,"value":5.0});
    assert_eq!(
        parameter_log(&velocity, &tuning),
        "临时调节 摩擦辨识速度限幅 = 5 rad/s"
    );
    let flag = json!({"group":"电流环","name":"电压前馈","options":{"0":"关闭","1":"开启"}});
    assert_eq!(
        parameter_log(&flag, &json!({"value":true})),
        "写入 SDO 配置 电流环电压前馈 = 开启"
    );
    let gain = json!({"group":"摩擦辨识","label":"Kp","unit":"A·s/rad"});
    assert_eq!(
        parameter_log(&gain, &json!({"value":"2.25"})),
        "写入 SDO 配置 摩擦辨识 Kp = 2.25 A·s/rad"
    );
}

fn put(bytes: &mut [u8], index: usize, v: u32) {
    bytes[4 * index..4 * index + 4].copy_from_slice(&v.to_le_bytes());
}

#[test]
fn sdo_modified_tracks_persisted_value_and_ignores_temporary_tuning() {
    let mut reply = [0u8; 256];
    reply[112] = b'K';
    put(&mut reply, 9, 1);
    put(&mut reply, 10, 16);
    put(&mut reply, 8, 0.5f32.to_bits());
    put(&mut reply, 11, 1.0f32.to_bits());
    put(&mut reply, 12, 2.0f32.to_bits());
    assert_eq!(description(&reply).unwrap()["modified"], true);
    put(&mut reply, 11, 2.0f32.to_bits());
    assert_eq!(description(&reply).unwrap()["modified"], false);
    put(&mut reply, 11, (-0.0f32).to_bits());
    put(&mut reply, 12, 0);
    assert_eq!(description(&reply).unwrap()["modified"], false);
    put(&mut reply, 9, 2);
    put(&mut reply, 8, 1);
    put(&mut reply, 11, 1);
    assert_eq!(description(&reply).unwrap()["modified"], true);
    put(&mut reply, 10, 4);
    assert_eq!(description(&reply).unwrap()["modified"], false);
    put(&mut reply, 10, 0);
    put(&mut reply, 11, 0);
    let live_desc = description(&reply).unwrap();
    assert_eq!(live_desc["modified"], false);
    assert_eq!(live_desc["requiresReboot"], false);
    assert_eq!(live_desc["section"], "在线调整");
    put(&mut reply, 10, 16 | 1);
    let dis_desc = description(&reply).unwrap();
    assert_eq!(dis_desc["requiresDisabled"], true);
    assert_eq!(dis_desc["requiresReboot"], false);
    assert_eq!(dis_desc["section"], "需停机修改");
    put(&mut reply, 10, 16 | 1 | 32);
    let reb_desc = description(&reply).unwrap();
    assert_eq!(reb_desc["requiresDisabled"], true);
    assert_eq!(reb_desc["requiresReboot"], true);
    assert_eq!(reb_desc["section"], "重启生效");
}

struct Device {
    memory: RefCell<[u8; 512]>,
}

impl Device {
    fn new() -> Self {
        let mut mem = [0; 512];
        for (idx, v) in [0x3152_4150, 1, 42, 512].into_iter().enumerate() {
            put(&mut mem, idx, v);
        }
        Self {
            memory: RefCell::new(mem),
        }
    }
    fn cycle(&self, client: &mut Client) {
        client.tick(
            0,
            77,
            |address, out| {
                let a = address as usize;
                out.copy_from_slice(&self.memory.borrow()[a..a + out.len()]);
                Ok(())
            },
            |address, data| {
                let a = address as usize;
                self.memory.borrow_mut()[a..a + data.len()].copy_from_slice(data);
                Ok(())
            },
        );
    }
    fn respond(&self, status: u32, revision: u32, value: f32) {
        let mut mem = self.memory.borrow_mut();
        let (prefix, rest) = mem.split_at_mut(80);
        let req = &prefix[16..];
        assert_eq!(word(req, 15), crc32_ieee(&req[..60]));
        assert_eq!(word(req, 1), 77);
        assert_eq!(word(req, 8), 42);
        let resp = &mut rest[..256];
        resp.fill(0);
        for (i, n) in [
            word(req, 0),
            status,
            42,
            revision,
            revision,
            1,
            1,
            234,
            0,
            1,
            0,
            value.to_bits(),
            0,
            0,
            0,
            8f32.to_bits(),
        ]
        .into_iter()
        .enumerate()
        {
            put(resp, i, n);
        }
        resp[64..68].copy_from_slice(b"axis");
        resp[112..116].copy_from_slice(b"gain");
        resp[160] = b'A';
        put(resp, 44, 77);
        put(resp, 45, word(req, 15));
        let crc = crc32_ieee(&resp[..252]);
        put(resp, 63, crc);
    }
    fn loaded(&self) -> Client {
        let mut c = Client::default();
        let rx = c.begin("sdo.read", &Value::Null).unwrap();
        self.cycle(&mut c);
        assert_eq!(word(&*self.memory.borrow(), 6), INFO);
        self.respond(1, 11, 0.);
        self.cycle(&mut c);
        assert_eq!(word(&*self.memory.borrow(), 6), DESCRIBE);
        assert!(c.entries.is_none());
        self.respond(1, 11, 2.);
        self.cycle(&mut c);
        rx.try_recv().unwrap().unwrap();
        assert_eq!(c.entries.as_ref().unwrap()[0]["label"], "gain");
        c
    }
}

#[test]
fn tuning_checks_session_and_mode_even_on_reconnect_to_the_same_sn() {
    let root = tempfile::tempdir().unwrap();
    let mut state = RtlinkDaemonState::initialize(None, None);
    state.profile.base_dir = Some(root.path().to_owned());
    assert_eq!(
        state.build_fast_state().get("deviceSessionId"),
        Some(&Value::Null)
    );
    assert_eq!(
        state.build_full_state().get("deviceSessionId"),
        Some(&Value::Null)
    );
    state.begin_records(&json!("2")).unwrap();
    state.connected = true;
    let id = state.device_session.as_ref().unwrap().id;
    let original = json!({"expectedSessionId":id, "expectedMode":9});
    assert_eq!(state.build_fast_state()["deviceSessionId"], id);
    assert_eq!(state.build_full_state()["deviceSessionId"], id);
    assert!(check_write_context(&state, &original).is_ok());
    assert!(guarded_write(&json!({"expectedSdoVersion":[1,1]})));
    assert!(check_write_context(&state, &json!({"expectedEnabled":true})).is_err());
    assert!(check_write_context(&state, &json!({"requireDisabled":null})).is_err());
    state.rxpdo_values.insert("controlword".into(), json!(15));
    assert!(check_write_context(&state, &json!({"requireDisabled":true})).is_err());
    state.rxpdo_values.insert("controlword".into(), json!(6));
    assert!(check_write_context(&state, &json!({"requireDisabled":true})).is_ok());
    let mut guarded = original.clone();
    guarded["expectedEnabled"] = json!(false);
    guarded["expectedSdoVersion"] = json!([state.sdo.boot, state.sdo.revision]);
    assert!(check_write_context(&state, &guarded).is_ok());
    state.sdo.revision += 1;
    assert!(check_write_context(&state, &guarded).is_err());
    guarded["expectedSdoVersion"] = json!([state.sdo.boot, state.sdo.revision]);
    guarded["expectedEnabled"] = json!(true);
    assert!(check_write_context(&state, &guarded).is_err());
    state.rxpdo_values.insert("mode".into(), json!(-128));
    assert!(check_write_context(&state, &original).is_err());
    assert!(check_write_context(&state, &json!({"expectedMode":-128})).is_ok());
    assert!(check_write_context(&state, &json!({"expectedMode":null})).is_err());
    state.rxpdo_values.insert("mode".into(), json!(9));
    state.finish_records();
    assert!(check_write_context(&state, &json!({"expectedSessionId":null})).is_err());
    state.begin_records(&json!("2")).unwrap();
    assert!(check_write_context(&state, &original).is_err());
    assert!(check_write_context(&state, &json!({})).is_ok());
    state.finish_records();
}

#[test]
fn tuning_checks_previous_value_at_firmware_precision_before_queueing() {
    let mut client = Device::new().loaded();
    client.entries.as_mut().unwrap()[0]["value"] = json!(0.006_f32);
    for previous in [json!(0.0061), json!(null), json!("0.006"), json!(1e100)] {
        let params = json!({"key":"sdo.00EA","value":3,"expectedValue":previous});
        assert!(client.begin("sdo.write", &params).is_err());
        assert!(!client.running());
    }
    let params = json!({"key":"sdo.00EA","value":3,"expectedValue":0.006});
    assert!(client.begin("sdo.write", &params).is_ok());
}

#[test]
fn tuning_cannot_fall_back_to_unguarded_sdo_io() {
    let state = crate::daemon::StateMutex::new(RtlinkDaemonState::initialize(None, None));
    for key in ["expectedSessionId", "expectedMode", "expectedValue"] {
        let mut params = json!({"key":"sdo.4205","value":3});
        params[key] = json!(9);
        for connected in [false, true] {
            state.lock().unwrap().connected = connected;
            let message = dispatch(&state, "sdo.write", &params).unwrap_err();
            assert!(message.contains(if connected {
                "不支持在线调参"
            } else {
                "尚未连接"
            }));
            assert!(!state.lock().unwrap().sdo.running());
        }
    }
}

#[test]
fn calibration_waits_for_ack_before_refreshing_the_revision() {
    let dev = Device::new();
    let mut c = dev.loaded();
    c.refresh_after_calibration();
    assert!(c.poll_calibration_refresh(false).is_none());
    let manual = c.begin("sdo.read", &Value::Null).unwrap();
    assert!(matches!(manual.try_recv(), Err(mpsc::TryRecvError::Empty)));
    assert!(!c.running());
    assert!(
        c.begin("sdo.write", &json!({"key":"sdo.00EA","value":4.}))
            .is_err()
    );
    assert!(c.poll_calibration_refresh(true).is_none());
    dev.cycle(&mut c);
    assert_eq!(word(&*dev.memory.borrow(), 6), INFO);
    dev.respond(1, 12, 0.);
    dev.cycle(&mut c);
    assert!(c.poll_calibration_refresh(true).is_none());
    dev.respond(1, 12, 3.75);
    dev.cycle(&mut c);
    c.poll_calibration_refresh(true).unwrap().unwrap();
    manual.try_recv().unwrap().unwrap();
    assert!(!c.running());
    assert_eq!(c.entries.as_ref().unwrap()[0]["value"], 3.75);
    let _rx = c
        .begin("sdo.write", &json!({"key":"sdo.00EA","value":4.}))
        .unwrap();
    dev.cycle(&mut c);
    assert_eq!(word(&dev.memory.borrow()[16..80], 7), 12);
    c.refresh_after_calibration();
    c.reset();
    assert!(c.poll_calibration_refresh(true).is_none());
    assert!(!c.running());
}

#[test]
fn read_during_calibration_propagates_timeout_and_reset() {
    let dev = Device::new();
    let mut c = dev.loaded();
    c.refresh_after_calibration();
    let reader = c.begin("sdo.read", &Value::Null).unwrap();
    assert_eq!(c.begin("sdo.save", &Value::Null).unwrap_err(), SDO_BUSY);
    c.calibration_refresh = Some(CalibrationRefresh::AwaitingDevice {
        started: Instant::now() - TIMEOUT,
        wait_confirm_clear: true,
    });
    let err = c.poll_calibration_refresh(false).unwrap().unwrap_err();
    assert_eq!(reader.try_recv().unwrap().unwrap_err(), err);
    assert!(c.entries.is_none() && c.failed);

    let mut c = dev.loaded();
    c.refresh_pending_calibration();
    assert!(c.poll_calibration_refresh_state(false, false).is_none());
    assert!(!c.running());
    assert!(c.poll_calibration_refresh_state(true, false).is_none());
    dev.cycle(&mut c);
    assert_eq!(word(&*dev.memory.borrow(), 6), INFO);

    let mut c = dev.loaded();
    c.refresh_after_calibration();
    assert!(c.poll_calibration_refresh(true).is_none());
    let reader = c.begin("sdo.read", &Value::Null).unwrap();
    c.reset();
    assert!(matches!(
        reader.try_recv(),
        Err(mpsc::TryRecvError::Disconnected)
    ));
    assert!(c.calibration_reader.is_none());
}

#[test]
fn torque_loop_writes_only_the_boolean_then_reads_the_firmware_value() {
    let dev = Device::new();
    let mut c = dev.loaded();
    c.entries.as_mut().unwrap()[0] = json!({
        "id":"sdo.4202","sdoId":0x4202,"type":"bool","min":0,"max":1,
        "value":1,"writable":true,"requiresDisabled":false
    });
    for value in [0, 1] {
        let rx = c
            .begin("sdo.write", &json!({"key":"sdo.4202","value":value}))
            .unwrap();
        dev.cycle(&mut c);
        {
            let mem = dev.memory.borrow();
            let req = &mem[16..80];
            assert_eq!(
                [word(req, 2), word(req, 3), word(req, 5), word(req, 6)],
                [WRITE, 0x4202, 2, value]
            );
        }
        dev.respond(1, 12 + value, 0.);
        dev.cycle(&mut c);
        assert!(rx.try_recv().is_err());
        assert_eq!(word(&*dev.memory.borrow(), 6), DESCRIBE);
        dev.respond(1, 12 + value, 0.);
        {
            let mut mem = dev.memory.borrow_mut();
            let reply = &mut mem[80..336];
            put(reply, 7, 0x4202);
            put(reply, 9, 2);
            put(reply, 11, value);
            put(reply, 15, 1f32.to_bits());
            let crc = crc32_ieee(&reply[..252]);
            put(reply, 63, crc);
        }
        dev.cycle(&mut c);
        rx.try_recv().unwrap().unwrap();
        assert!(!c.running());
        assert_eq!(c.entries.as_ref().unwrap()[0]["value"], value);
    }
}

#[test]
fn write_uses_device_id_and_waits_for_confirmed_readback() {
    let dev = Device::new();
    let mut c = dev.loaded();
    let rx = c
        .begin("sdo.write", &json!({"key":"sdo.00EA","value":3.25}))
        .unwrap();
    dev.cycle(&mut c);
    {
        let mem = dev.memory.borrow();
        let req = &mem[16..80];
        assert_eq!(
            [
                word(req, 2),
                word(req, 3),
                word(req, 5),
                word(req, 6),
                word(req, 7)
            ],
            [WRITE, 234, 1, 3.25_f32.to_bits(), 11]
        );
    }
    dev.respond(1, 12, 0.);
    dev.cycle(&mut c);
    assert!(rx.try_recv().is_err());
    dev.respond(1, 12, 3.25);
    dev.cycle(&mut c);
    rx.try_recv().unwrap().unwrap();
    assert_eq!(c.entries.as_ref().unwrap()[0]["value"], 3.25);
    assert_eq!(c.revision, 12);
}

#[test]
fn single_readback_write_updates_only_target_slot_and_preserves_entries_on_reject() {
    let dev = Device::new();
    let mut c = dev.loaded();
    let rx = c
        .begin(
            "sdo.write",
            &json!({"key":"sdo.00EA","value":3.75,"singleReadback":true}),
        )
        .unwrap();
    dev.cycle(&mut c);
    dev.respond(1, 12, 0.);
    dev.cycle(&mut c);
    assert!(rx.try_recv().is_err());
    dev.respond(1, 12, 3.75);
    dev.cycle(&mut c);
    rx.try_recv().unwrap().unwrap();
    assert_eq!(c.entries.as_ref().unwrap()[0]["value"], 3.75);
    assert_eq!(c.revision, 12);

    let rx_rej = c
        .begin(
            "sdo.write",
            &json!({"key":"sdo.00EA","value":4.25,"singleReadback":true}),
        )
        .unwrap();
    dev.cycle(&mut c);
    dev.respond(3, 12, 3.75);
    dev.cycle(&mut c);
    assert!(rx_rej.try_recv().unwrap().is_err());
    assert!(c.entries.is_some());
    assert!(!c.failed);
}

#[test]
fn single_readback_rejects_different_parameter_or_table_size() {
    for (field, value) in [(5, 2), (7, 235)] {
        let dev = Device::new();
        let mut c = dev.loaded();
        let rx = c
            .begin(
                "sdo.write",
                &json!({"key":"sdo.00EA","value":3.75,"singleReadback":true}),
            )
            .unwrap();
        dev.cycle(&mut c);
        dev.respond(1, 12, 0.);
        if field == 7 {
            dev.cycle(&mut c);
            dev.respond(1, 12, 3.75);
        }
        {
            let mut mem = dev.memory.borrow_mut();
            let reply = &mut mem[80..336];
            put(reply, field, value);
            let crc = crc32_ieee(&reply[..252]);
            put(reply, 63, crc);
        }
        dev.cycle(&mut c);
        assert_eq!(rx.try_recv().unwrap().unwrap_err(), TABLE_CHANGED);
        assert!(c.entries.is_none());
        assert!(c.failed);
    }
}

#[test]
fn bad_crc_wrong_session_and_stale_revisions_do_not_confirm_writes() {
    let dev = Device::new();
    let mut c = dev.loaded();
    let rx = c
        .begin("sdo.write", &json!({"key":"sdo.00EA","value":2.5}))
        .unwrap();
    dev.cycle(&mut c);
    dev.respond(1, 12, 2.5);
    dev.memory.borrow_mut()[80 + 252] ^= 1;
    dev.cycle(&mut c);
    assert!(rx.try_recv().is_err());
    dev.respond(1, 12, 2.5);
    {
        let mut mem = dev.memory.borrow_mut();
        let resp = &mut mem[80..336];
        put(resp, 44, 78);
        let crc = crc32_ieee(&resp[..252]);
        put(resp, 63, crc);
    }
    dev.cycle(&mut c);
    assert!(rx.try_recv().is_err());
    dev.respond(5, 12, 2.5);
    dev.cycle(&mut c);
    assert!(rx.try_recv().unwrap().is_err());
    assert!(c.entries.is_none());
}

#[test]
fn rejects_unknown_read_only_and_out_of_range_and_cancels_on_disconnect() {
    let dev = Device::new();
    let mut c = dev.loaded();
    for (id, value) in [("other", 3), ("sdo.00EA", 9)] {
        assert!(
            c.begin("sdo.write", &json!({"key":id,"value":value}))
                .is_err()
        );
    }
    c.entries.as_mut().unwrap()[0]["writable"] = false.into();
    assert!(
        c.begin("sdo.write", &json!({"key":"sdo.00EA","value":4}))
            .is_err()
    );
    let rx = c.begin("sdo.read", &Value::Null).unwrap();
    c.reset();
    assert!(rx.recv().is_err());
    assert!(!c.running());
}

#[test]
fn save_and_restore_are_only_successful_after_the_device_confirms() {
    let device = Device::new();
    let mut client = device.loaded();
    assert_eq!(client.entries.as_ref().unwrap()[0]["modified"], true);
    let saved = client.begin("sdo.save", &Value::Null).unwrap();
    device.cycle(&mut client);
    assert_eq!(word(&*device.memory.borrow(), 6), SAVE);
    device.respond(1, 11, 0.);
    device.cycle(&mut client);
    saved.try_recv().unwrap().unwrap();
    assert_eq!(client.entries.as_ref().unwrap()[0]["savedValue"], 2.);
    assert_eq!(client.entries.as_ref().unwrap()[0]["modified"], false);
    let defaults = client.begin("sdo.restore", &Value::Null).unwrap();
    device.cycle(&mut client);
    assert_eq!(word(&*device.memory.borrow(), 6), DEFAULTS);
    device.respond(1, 12, 0.);
    device.cycle(&mut client);
    assert!(defaults.try_recv().is_err());
    device.respond(1, 12, 1.);
    device.cycle(&mut client);
    defaults.try_recv().unwrap().unwrap();
    assert_eq!(client.entries.as_ref().unwrap()[0]["value"], 1.0);
    let busy = client.begin("sdo.save", &Value::Null).unwrap();
    device.cycle(&mut client);
    device.respond(4, 12, 0.);
    device.cycle(&mut client);
    assert!(busy.try_recv().unwrap().is_err());
    assert!(client.failed);
}

#[test]
fn friction_report_is_read_in_pages_without_replacing_sdo_entries() {
    check_friction_report(0x2047_554c, 32);
    check_friction_report(0x2447_554c, 36);
}

fn check_friction_report(tag: u32, total: usize) {
    let dev = Device::new();
    let mut client = dev.loaded();
    let entries = client.entries.clone();
    client.request_friction();
    dev.cycle(&mut client);
    for page in 0..total.div_ceil(12) as u32 {
        dev.respond(1, 12, 0.);
        {
            let mut data = dev.memory.borrow_mut();
            assert_eq!(word(&*data, 6), FRICTION);
            assert_eq!(word(&*data, 7), page);
            let resp = &mut data[80..336];
            put(resp, 7, 1234);
            put(resp, 13, 0.5_f32.to_bits());
            put(resp, 15, page * 12);
            put(resp, 40, tag);
            put(resp, 41, 800_f32.to_bits());
            put(resp, 42, 0.25_f32.to_bits());
            put(resp, 43, 0.03125_f32.to_bits());
            for i in 0..24 {
                put(resp, 16 + i, ((page * 24 + i as u32) as f32).to_bits());
            }
            let crc = crc32_ieee(&resp[..252]);
            put(resp, 63, crc);
        }
        dev.cycle(&mut client);
    }
    assert_eq!(client.friction["samples"].as_array().unwrap().len(), total);
    let last = (2 * total - 1) as f32;
    assert_eq!(
        client.friction["samples"][total - 1],
        json!([last - 1., last])
    );
    assert_eq!(client.friction["samples"][23], json!([46., 47.]));
    assert_eq!(
        client.friction["lugre"],
        json!({"sigma0":800., "sigma1":0.25, "residual":0.03125})
    );
    assert_eq!(client.entries, entries);
    assert!(!client.running());
}

#[test]
fn info_reads_only_valid_temperature_slots() {
    let mut data = [0u8; 256];
    assert!(read_friction_table(&data).unwrap().is_empty());
    put(&mut data, 9, 0x3154_4604);
    assert!(read_friction_table(&data).is_err());
    for (i, v) in [74.5_f32, 0.4, 0.1, 0.55, 0.5, 0.2, 640., 1.25]
        .into_iter()
        .enumerate()
    {
        put(&mut data, 26 + i, v.to_bits());
    }
    let models = read_friction_table(&data).unwrap();
    assert_eq!(models.len(), 1);
    assert_eq!(models[0]["targetC"], 70);
    assert_eq!(models[0]["meanC"], 74.5);
    assert_eq!(models[0]["lugre"]["sigma0"], 640.);
}

#[test]
fn thermal_lugre_reports_are_separate_and_ordered() {
    for mask in [4u32, 7] {
        let dev = Device::new();
        let mut client = dev.loaded();
        client.request_friction();
        dev.cycle(&mut client);
        let count = if mask == 7 { 3 } else { 1 };
        for page in 0..count * 3 {
            dev.respond(1, 12, 0.);
            {
                let mut data = dev.memory.borrow_mut();
                assert_eq!(word(&*data, 7), page);
                let resp = &mut data[80..336];
                let slot = if count == 3 { page / 3 } else { 2 };
                put(resp, 7, 1234);
                put(resp, 13, 0.5_f32.to_bits());
                put(resp, 15, page % 3 * 12);
                put(resp, 40, 0x2447_554c);
                put(resp, 41, 750_f32.to_bits());
                put(resp, 42, 0.5_f32.to_bits());
                put(resp, 43, 0.02_f32.to_bits());
                put(
                    resp,
                    49,
                    0x5400_0000 | mask << 20 | slot << 16 | (3500 + 2000 * slot),
                );
                for i in 0..24 {
                    put(resp, 16 + i, ((page * 24 + i as u32) as f32).to_bits());
                }
                let crc = crc32_ieee(&resp[..252]);
                put(resp, 63, crc);
            }
            dev.cycle(&mut client);
        }
        let temps = client.friction["temperatures"].as_array().unwrap();
        assert_eq!(temps.len(), count as usize);
        for (i, model) in temps.iter().enumerate() {
            assert_eq!(model["samples"].as_array().unwrap().len(), 36);
            assert_eq!(model["targetC"], if count == 3 { 30 + i * 20 } else { 70 });
            assert_eq!(
                model["meanC"].as_f64(),
                Some(if count == 3 {
                    35. + i as f64 * 20.
                } else {
                    75.
                })
            );
            assert_eq!(model["samples"][0][0].as_f64(), Some((i * 72) as f64));
        }
    }
}

fn simulate_install(
    storage_flags: u32,
    failure: u32,
    calibration: bool,
) -> (Vec<u32>, Result<(), String>) {
    let device = Device::new();
    let ops = RefCell::new(Vec::new());
    let result = install_project(
        0,
        77,
        42,
        |address, out| {
            let start = address as usize;
            out.copy_from_slice(&device.memory.borrow()[start..start + out.len()]);
            Ok(())
        },
        |address, data| {
            let start = address as usize;
            device.memory.borrow_mut()[start..start + data.len()].copy_from_slice(data);
            if address == 16 {
                let mut operations = ops.borrow_mut();
                let op = word(&*device.memory.borrow(), 6);
                let saved = operations.contains(&SAVE);
                operations.push(op);
                let current = if failure == 1 && !saved { 7.0 } else { 1.5 };
                device.respond(
                    if failure == 2 && op == SAVE { 6 } else { 1 },
                    if op == INFO { 11 } else { 12 },
                    current,
                );
                let mut mem = device.memory.borrow_mut();
                let response = &mut mem[80..336];
                put(response, 6, storage_flags);
                if calibration && op == DESCRIBE {
                    put(response, 10, 2);
                }
                put(
                    response,
                    12,
                    if saved && failure != 3 {
                        1.5f32
                    } else {
                        7.0f32
                    }
                    .to_bits(),
                );
                put(response, 13, 1.5f32.to_bits());
                let crc = crc32_ieee(&response[..252]);
                put(response, 63, crc);
            }
            Ok(())
        },
        || Ok(()),
        &|_| {},
    );
    (ops.into_inner(), result)
}

#[test]
fn direct_programming_loads_project_before_saving_and_checks_readback() {
    let (ops, result) = simulate_install(1, 0, false);
    result.unwrap();
    assert_eq!(ops, [INFO, DEFAULTS, DESCRIBE, SAVE, DESCRIBE]);
    for flags in [0, 3] {
        let (ops, result) = simulate_install(flags, 0, false);
        assert!(result.is_err());
        assert_eq!(ops, [INFO]);
    }
    let (ops, result) = simulate_install(1, 1, false);
    assert!(result.is_err());
    assert!(!ops.contains(&SAVE));
    let (ops, result) = simulate_install(1, 0, true);
    assert!(result.is_err());
    assert!(!ops.contains(&SAVE));
    for failure in [2, 3] {
        let (ops, result) = simulate_install(1, failure, false);
        assert!(result.is_err());
        assert_eq!(ops.iter().filter(|op| **op == SAVE).count(), 1);
    }
}

#[test]
fn refresh_never_writes_defaults_and_manual_save_keeps_ram_values() {
    let device = Device::new();
    let mut client = device.loaded();
    assert_eq!(client.entries.as_ref().unwrap()[0]["value"], 2.);
    assert!(!client.running());
    let done = client.begin("sdo.save", &Value::Null).unwrap();
    device.cycle(&mut client);
    assert_eq!(word(&*device.memory.borrow(), 6), SAVE);
    device.respond(1, 11, 0.);
    device.cycle(&mut client);
    done.try_recv().unwrap().unwrap();
    assert_eq!(client.entries.as_ref().unwrap()[0]["value"], 2.);
    assert!(!client.running());
}

#[test]
fn enabled_drive_rejects_flash_save_reset_and_disabled_only_write_without_clearing_sdo() {
    let profile = crate::project_profiles::yita_dir().join("YITA_100P_C.rtlink.json");
    let mut state = RtlinkDaemonState::initialize(Some(&profile), None);
    state.connected = true;
    state
        .txpdo_values
        .insert("statusword".into(), 0x0027 as f64);
    assert!(state.disable_available());
    state.sdo.entries = Some(vec![json!({
        "id": "sdo.6702",
        "sdoId": 0x6702,
        "type": "float",
        "min": 0.0,
        "max": 100.0,
        "value": 10.0,
        "writable": true,
        "requiresDisabled": true
    })]);
    let shared = crate::daemon::StateMutex::new(state);
    for (method, params) in [
        ("sdo.save", json!({})),
        ("sdo.restore", json!({})),
        ("sdo.write", json!({"key": "sdo.6702", "value": 20.0})),
    ] {
        let err = dispatch(&shared, method, &params).unwrap_err();
        assert!(err.contains("失能"), "{err}");
    }
    let state = shared.lock().unwrap();
    assert!(!state.sdo.failed);
    assert!(state.sdo.entries.is_some());
    assert!(!state.sdo.running());
}

#[test]
fn sdo_read_accepts_up_to_384_entries_and_rejects_overflow() {
    let reply_with_count = |device: &Device, count: u32, id: u32| {
        let mut mem = device.memory.borrow_mut();
        let (prefix, rest) = mem.split_at_mut(80);
        let req = &prefix[16..];
        let resp = &mut rest[..256];
        resp.fill(0);
        for (i, n) in [
            word(req, 0),
            1,
            42,
            11,
            11,
            count,
            1,
            id,
            0,
            1,
            0,
            1.0f32.to_bits(),
            0,
            0,
            0,
            8f32.to_bits(),
        ]
        .into_iter()
        .enumerate()
        {
            put(resp, i, n);
        }
        resp[64..68].copy_from_slice(b"axis");
        resp[112..116].copy_from_slice(b"gain");
        resp[160] = b'A';
        put(resp, 44, 77);
        put(resp, 45, word(req, 15));
        let crc = crc32_ieee(&resp[..252]);
        put(resp, 63, crc);
    };

    let device = Device::new();
    let mut client = Client::default();
    let rx = client.begin("sdo.read", &Value::Null).unwrap();
    device.cycle(&mut client);
    assert_eq!(word(&*device.memory.borrow(), 6), INFO);
    reply_with_count(&device, 384, 0x1000);
    device.cycle(&mut client);
    assert_eq!(word(&*device.memory.borrow(), 6), DESCRIBE);
    for idx in 0..384u32 {
        reply_with_count(&device, 384, 0x1000 + idx);
        device.cycle(&mut client);
    }
    rx.try_recv().unwrap().unwrap();
    assert_eq!(client.entries.as_ref().unwrap().len(), 384);

    let overflow_device = Device::new();
    let mut overflow_client = Client::default();
    let overflow_rx = overflow_client.begin("sdo.read", &Value::Null).unwrap();
    overflow_device.cycle(&mut overflow_client);
    reply_with_count(&overflow_device, 385, 0x1000);
    overflow_device.cycle(&mut overflow_client);
    let err = overflow_rx.try_recv().unwrap().unwrap_err();
    assert!(err.contains("超出协议范围"));
}
