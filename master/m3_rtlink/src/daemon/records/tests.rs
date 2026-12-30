use super::*;
use rusqlite::Connection;

#[test]
fn assisted_commands_are_rechecked_on_the_active_daemon() {
    let root = tempfile::tempdir().unwrap();
    let mut state = RtlinkDaemonState::initialize(None, None);
    state.profile.base_dir = Some(root.path().to_owned());
    state.begin_records(&json!("2")).unwrap();
    state.connected = true;
    let p = json!({"expectedConnected":true, "expectedEnabled":false,
        "expectedMode":state.motion_mode(), "expectedSessionId":state.device_session.as_ref().unwrap().id});
    let check = |method, params: &Value| {
        super::super::actions::check_assistant_context(&state, method, params)
    };
    assert!(check("logs.clear", &p).is_ok());
    assert!(check("pdo.write", &p).is_err());
    assert!(check("workflow.start", &p).is_err());
    for key in [
        "expectedConnected",
        "expectedMode",
        "expectedEnabled",
        "expectedSessionId",
    ] {
        let mut changed = p.clone();
        changed[key] = Value::Null;
        assert!(check("device.clear_fault", &changed).is_err());
    }
}

#[test]
fn calibration_history_plot_returns_curve_channels_and_samples() {
    let root = tempfile::tempdir().unwrap();
    let db_path = root
        .path()
        .join(device_sn::DATA_DIR)
        .join(device_sn::DB_FILE);
    let mut device = DeviceSession::open(
        &db_path,
        root.path().join("devices/7"),
        "joint",
        Some("7"),
        "joint",
        "debugger",
    )
    .unwrap();
    let session_id = device.id;
    let keys = vec![
        "electrical_angle_rad".to_owned(),
        "motor_position_rad".to_owned(),
        "iq_a".to_owned(),
    ];
    for i in 0..8 {
        let t = 1.0 + f64::from(i) * 0.01;
        device.sample(
            &keys,
            &[
                t,
                f64::from(i) * 0.1,
                f64::from(i) * 0.2,
                0.5 + f64::from(i) * 0.05,
            ],
        );
    }
    drop(device);

    let cal = Connection::open(&db_path).unwrap();
    let curve = json!({
        "name": "electrical_zero",
        "title": "电角度零位校准",
        "columns": [
            {"id": "electrical_angle_rad", "label": "电角度 (rad)"},
            {"id": "iq_a", "label": "q 轴电流 (A)"}
        ]
    });
    cal.execute(
        "INSERT INTO runs(session_id, recorded_at, workflow, first_row, end_row, curve_json)
         VALUES (?1, '2026-12-21T10:00:00+08:00', 'electrical_zero', 1, 7, ?2)",
        rusqlite::params![session_id, curve.to_string()],
    )
    .unwrap();
    let cal_id = cal.last_insert_rowid();
    drop(cal);

    let plotted = recording_history(
        &db_path,
        "joint",
        &json!({"action": "plot", "sn": "7", "calibration": cal_id}).to_string(),
    )
    .unwrap();
    assert_eq!(plotted["subsampled"], false);
    assert_eq!(plotted["samples"], 6);
    assert_eq!(
        plotted["columns"],
        json!(["elapsed_s", "electrical_angle_rad", "iq_a"])
    );
    assert_eq!(
        plotted["channelLabels"]["electrical_angle_rad"],
        "电角度 (rad)"
    );
    assert_eq!(plotted["points"].as_array().unwrap().len(), 6);
}

#[test]
fn reconnect_restores_the_matching_measured_friction_run_only() {
    let root = tempfile::tempdir().unwrap();
    let db_path = root
        .path()
        .join(device_sn::DATA_DIR)
        .join(device_sn::DB_FILE);
    let open = |sn: &str| {
        DeviceSession::open(
            &db_path,
            root.path().join("devices").join(sn),
            "joint",
            Some(sn),
            "joint",
            "debugger",
        )
        .unwrap()
    };
    let device = open("002");
    let db = Connection::open(&db_path).unwrap();
    let captured = json!({
        "coulomb":0.4, "viscous":0.2, "positive":0.5, "negative":0.6, "width":0.12,
        "bias":0.01, "lugre":{"sigma0":625.0,"sigma1":2.5,"residual":0.02},
        "samples":[[0.02,0.5],[-0.02,-0.6]], "sampleCount":2
    });
    let mut rejected = captured.clone();
    rejected["lugre"]["sigma0"] = json!(200.);
    let mut truncated = captured.clone();
    truncated["sampleCount"] = json!(36);
    let mut point = captured.clone();
    point["targetC"] = json!(70);
    point["meanC"] = json!(74.52);
    let thermal = json!({"temperatures":[point]});
    for report in [&captured, &rejected, &truncated, &thermal] {
        db.execute(
            "INSERT INTO runs(session_id,recorded_at,workflow,first_row,end_row,friction_json)
             VALUES (?1,'today','friction_id',0,10,?2)",
            rusqlite::params![device.id, report.to_string()],
        )
        .unwrap();
    }
    drop(db);
    drop(device);
    let list =
        recording_history(&db_path, "joint", r#"{"action":"calibrations","sn":"002"}"#).unwrap();
    assert_eq!(list["calibrations"].as_array().unwrap().len(), 4);
    assert_eq!(list["calibrations"][0]["workflow"], "friction_id");
    let mut params: Vec<_> = [
        ("E201", 0.4),
        ("E202", 0.2),
        ("E205", 0.5),
        ("E206", 0.6),
        ("E207", 0.12),
        ("E208", 625.),
        ("E209", 2.5),
    ]
    .into_iter()
    .map(|(id, x)| json!({"id":format!("sdo.{id}"), "activeValue":x}))
    .collect();
    let device = open("002");
    assert_eq!(device.saved_friction(&params), Some(&captured));
    let mut installed = point.clone();
    installed["samples"] = json!([]);
    installed["meanC"] = json!(74.524);
    let view = device.thermal_report(&[installed.clone()], &Value::Null);
    assert_eq!(view["temperatures"][0], point);
    installed["targetC"] = json!(50);
    let view = device.thermal_report(&[installed], &Value::Null);
    assert_eq!(view["samples"], json!([]));
    assert!(open("003").saved_friction(&params).is_none());
    params[5]["activeValue"] = json!(630.);
    assert!(device.saved_friction(&params).is_none());
    params[5]["activeValue"] = json!(625.);
    params[0]["preview"] = json!(true);
    assert!(device.saved_friction(&params).is_none());
}

fn test_state(root: &Path) -> RtlinkDaemonState {
    let mut state = RtlinkDaemonState::initialize(None, None);
    state.profile.base_dir = Some(root.to_owned());
    state.transport = "virtual".into();
    state
}

fn connect(s: &mut RtlinkDaemonState, sn: &str) -> Value {
    match execute_state_action(s, "device.connect", &json!({"deviceSn": sn})) {
        Ok(v) => json!({"result": v}),
        Err(e) => json!({"error": {"message": e}}),
    }
}

fn disconnect(s: &mut RtlinkDaemonState) {
    let response = execute_state_action(s, "device.disconnect", &Value::Null).unwrap();
    assert_eq!(response["connected"], false, "{response}");
    assert!(s.device_session.is_none());
}

#[test]
fn connection_summary_shows_device_and_probe_then_target_mode_and_live_hz() {
    let root = tempfile::tempdir().unwrap();
    let mut s = test_state(root.path());
    connect(&mut s, "002");
    s.transport = "debugger".into();
    s.jlink_probe = "175070275".into();
    s.jlink_device = "STM32H745II".into();
    s.jlink_mode = "hss".into();
    s.actual_sample_hz = 512.7;
    assert_eq!(
        s.compute_connection_summary(None),
        "SN 002 · J-Link S/N 175070275 · STM32H745II · HSS · 513 Hz"
    );
    disconnect(&mut s);
    assert_eq!(
        s.compute_connection_summary(None),
        "J-Link S/N 175070275 · STM32H745II · HSS"
    );
}

#[test]
fn automatic_recording_survives_scope_clears_and_reconnects() {
    let root = tempfile::tempdir().unwrap();
    let mut s = test_state(root.path());
    let device = root.path().join("devices/002");
    let response = connect(&mut s, " 002 ");
    assert_eq!(response["result"]["state"]["deviceSn"], "002", "{response}");
    assert_eq!(response["result"]["state"]["recording"], true);
    assert_eq!(s.scope_session_dir.as_deref(), Some(device.as_path()));
    let id = s.device_session.as_ref().unwrap().id;
    s.txpdo_values.clear();
    for i in 0..1033 {
        s.txpdo_values.insert("value".into(), 0.25 + i as f64);
        s.queue_scope_sample(i as f64 / 1000.);
        s.pending_scope_rows.clear();
    }
    s.txpdo_values.insert("extra".into(), 7.);
    s.queue_scope_sample(1.034);
    disconnect(&mut s);
    assert_eq!(s.recording_error(), None);
    let data_dir = root.path().join(device_sn::DATA_DIR);
    let db_path = data_dir.join(device_sn::DB_FILE);
    let model = s.device_model_key();
    assert!(db_path.is_file());
    assert!(!device.exists());
    assert!(!root.path().join("devices").exists());
    assert_eq!(fs::read_dir(&data_dir).unwrap().count(), 1);
    let listing = recordings(&db_path, &model, "002", None, None).unwrap();
    let session = &listing["sessions"][0];
    assert_eq!(session["samples"], 1034);
    let get = |q: Value| recording_history(&db_path, &model, &q.to_string());
    assert_eq!(
        get(json!({"action":"devices"})).unwrap()["devices"],
        json!(["002"])
    );
    assert!(get(json!({"action":"sessions","sn":"../002"})).is_err());
    assert!(get(json!({"action":"sessions","sn":"002","sql":"SELECT 1"})).is_err());
    let sessions = get(json!({"action":"sessions","sn":"002"})).unwrap();
    assert_eq!(sessions["sessions"][0]["samples"], 1034);
    let keys = get(json!({"action":"channels","sn":"002","session":id})).unwrap();
    assert_eq!(keys["channels"], json!(["value", "extra"]));
    let data=get(json!({"action":"samples","sn":"002","session":id,"channels":["value","extra"],"startS":0.5,"endS":1.1})).unwrap();
    assert_eq!(data["samples"], 534);
    assert_eq!(data["points"][0], json!([0.5, 500.25, null]));
    assert_eq!(data["stats"]["value"]["min"], 500.25);
    assert_eq!(data["stats"]["extra"]["count"], 1);
    assert_eq!(data["points"].as_array().unwrap().len(), 96);
    assert_eq!(data["subsampled"], true);
    let plot = get(json!({"action":"plot","startS":-1.2,"endS":0})).unwrap();
    assert_eq!(plot["sn"], "002");
    assert_eq!(plot["session"], id);
    assert_eq!(plot["startedAt"], session["startedAt"]);
    assert_eq!(plot["subsampled"], false);
    assert_eq!(plot["points"].as_array().unwrap().len(), 1034);
    assert_eq!(plot["points"][1033], json!([1.034, 1032.25, 7.]));
    let plot = get(json!({"action":"plot","sn":"002","session":id,"channels":["extra"],"startS":-0.1,"endS":0})).unwrap();
    assert!(plot["samples"].as_u64().unwrap() < 110);
    assert_eq!(plot["stats"]["extra"]["count"], 1);
    assert!(get(json!({"action":"samples","sn":"002","session":id,"channels":["extra"],"startS":-0.1,"endS":0})).is_err());
    assert!(get(json!({"action":"samples","sn":"002","session":id,"channels":["invalid"],"startS":0.0,"endS":0.1})).is_err());
    assert!(session["connectedAt"].is_string() && session["endedAt"].is_string());
    let export = recordings(&db_path, &model, "002", Some(id), None).unwrap();
    let exported = Path::new(export["exportedPath"].as_str().unwrap());
    assert_eq!(exported.parent(), Some(data_dir.as_path()));
    assert!(!device.exists());
    let csv = fs::read_to_string(exported).unwrap();
    let lines = csv.lines().collect::<Vec<_>>();
    assert_eq!(lines.len(), 1035);
    assert!(lines[1].starts_with("0,0.25,"));
    assert!(lines[1034].starts_with("1.034,1032.25,") && lines[1034].ends_with(",7"));
    connect(&mut s, "");
    assert_eq!(
        s.scope_session_dir.as_ref().unwrap(),
        &root.path().join("devices/_unassigned")
    );
    disconnect(&mut s);
    connect(&mut s, "002");
    disconnect(&mut s);
    let listing = recordings(&db_path, &model, "002", None, None).unwrap();
    assert_eq!(listing["sessions"].as_array().unwrap().len(), 2);
    assert!(!root.path().join("devices/_unassigned").exists());
    assert_eq!(listing["sessions"][0]["samples"], 0);

    let db = Connection::open(&db_path).unwrap();
    db.execute(
        "UPDATE sessions SET ended_at = NULL, samples = 0 WHERE id = ?",
        [id],
    )
    .unwrap();
    let recovered = recordings(&db_path, &model, "002", None, None).unwrap();
    assert_eq!(recovered["sessions"][1]["samples"], 1034);
    assert!(recovered["sessions"][1]["endedAt"].is_null());
}

#[test]
fn failed_attempts_are_logged_without_starting_capture_or_leaking_snapshots() {
    let root = tempfile::tempdir().unwrap();
    let mut s = test_state(root.path());
    assert!(connect(&mut s, "../other")["error"].is_object());
    assert!(!root.path().join("devices").exists());
    s.transport = "ethernet".into();
    s.ethernet_protocol = "ethercat".into();
    s.network_adapters = vec![
        json!({"value": "nic0", "label": "NIC 0"}),
        json!({"value": "nic1", "label": "NIC 1"}),
    ];
    s.ethercat_nic.clear();
    let result = connect(&mut s, "A");
    assert_eq!(result["result"]["connected"], false);
    assert!(s.device_session.is_none());
    let db_path = root
        .path()
        .join(device_sn::DATA_DIR)
        .join(device_sn::DB_FILE);
    let db = Connection::open(&db_path).unwrap();
    let errors: i64 = db
        .query_row("SELECT COUNT(*) FROM errors", [], |r| r.get(0))
        .unwrap();
    assert_eq!(errors, 1);
    let listing = recordings(&db_path, &s.device_model_key(), "A", None, None).unwrap();
    assert!(listing["sessions"][0]["connectedAt"].is_null());
    assert_eq!(listing["sessions"][0]["samples"], 0);
}

#[test]
fn records_only_confirmed_parameters_and_fault_transitions() {
    let root = tempfile::tempdir().unwrap();
    let mut s = test_state(root.path());
    connect(&mut s, "2");
    let data = json!({"sdoSource":"profile","sdoEntries":[{"id":"real","value":1},{"id":"ignore","preview":true}]});
    for _ in 0..2 {
        s.record_parameters("sdo.read", &data);
        s.txpdo_values.insert("fault_bits".into(), 0x0810 as f64);
        s.track_device_faults();
    }
    s.txpdo_values.insert("fault_bits".into(), 0.);
    s.track_device_faults();
    disconnect(&mut s);
    let db_path = root
        .path()
        .join(device_sn::DATA_DIR)
        .join(device_sn::DB_FILE);
    let db = Connection::open(&db_path).unwrap();
    let (n, entries): (i64, String) = db
        .query_row("SELECT COUNT(*),entries_json FROM snapshots", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!(n, 1);
    assert!(entries.contains("real") && !entries.contains("ignore"));
    let n: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM events WHERE source='device'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 2);
    let n: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM errors WHERE message LIKE '%0810%'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 1);
}

#[test]
fn fault_clear_never_emits_phantom_error_from_stale_diagnostics() {
    let root = tempfile::tempdir().unwrap();
    let mut s = test_state(root.path());
    s.profile.diagnostics = json!({
        "faults": [{
            "word": 2,
            "bitIndex": 6,
            "bit": 1u32 << 6,
            "slot": 70,
            "id": "calibration_0309",
            "title": "无感控制失锁或转速超差",
            "category": "软件"
        }]
    });
    connect(&mut s, "2");
    s.transport = "debugger".into();
    let fault_words = [0, 0, 1u32 << 6, 0, 0, 0];
    s.txpdo_values.insert("statusword".into(), 8.);
    s.txpdo_values.insert("error_code".into(), 0x0309 as f64);
    s.update_fault_words_txpdo(&fault_words);
    s.diagnostics
        .accept(rt_shared::model::status::DiagnosticFrame {
            faults: fault_words,
            ..Default::default()
        });
    s.track_device_faults();

    s.begin_fault_reset(None).unwrap();
    s.txpdo_values.insert("statusword".into(), 0x0040 as f64);
    s.txpdo_values.insert("error_code".into(), 0.);
    s.update_fault_words_txpdo(&[0; 6]);
    s.track_device_faults();
    assert_eq!(s.compute_status_summary()["state"], "disabled");
    assert_eq!(
        s.compute_status_summary()["faultWords"],
        json!([0, 0, 0, 0, 0, 0])
    );

    s.pending_ctrl_pulses.clear();
    s.fault_reset_sent();
    s.txpdo_values.insert("statusword".into(), 0x0021 as f64);
    let now = Instant::now();
    s.observe_fault_reset(now);
    s.observe_fault_reset(now + Duration::from_millis(50));
    assert!(s.fault_reset.is_none());
    s.track_device_faults();
    assert_eq!(s.compute_status_summary()["state"], "disabled");

    s.diagnostics
        .accept(rt_shared::model::status::DiagnosticFrame::default());
    s.track_device_faults();
    disconnect(&mut s);

    let db_path = root
        .path()
        .join(device_sn::DATA_DIR)
        .join(device_sn::DB_FILE);
    let log = Connection::open(&db_path).unwrap();
    let mut stmt = log
        .prepare("SELECT level, message FROM events WHERE source='device' ORDER BY id")
        .unwrap();
    let rows: Vec<(String, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<std::result::Result<_, _>>()
        .unwrap();
    assert_eq!(rows.len(), 2, "unexpected device events: {rows:?}");
    assert_eq!(rows[0].0, "error");
    assert!(rows[0].1.contains("0x0309") && rows[0].1.contains("无感控制失锁或转速超差"));
    assert_eq!(rows[1].0, "info");
    assert_eq!(rows[1].1, "设备错误和警告已清除.");
}

#[test]
fn cleared_statusword_and_reset_warnings_suppress_stale_diagnostics() {
    let root = tempfile::tempdir().unwrap();
    let mut s = test_state(root.path());
    connect(&mut s, "2");
    s.transport = "debugger".into();

    s.txpdo_values.insert("statusword".into(), 8.);
    s.txpdo_values.insert("fault_bits".into(), 0.);
    s.diagnostics
        .accept(rt_shared::model::status::DiagnosticFrame {
            faults: [0, 0, 1u32 << 6, 0, 0, 0],
            ..Default::default()
        });
    assert_eq!(
        s.effective_fault_and_warning_masks().0,
        [0, 0, 1u32 << 6, 0, 0, 0]
    );

    s.txpdo_values.insert("statusword".into(), 0x0021 as f64);
    assert_eq!(s.effective_fault_and_warning_masks().0, [0; 6]);
    assert_eq!(s.compute_status_summary()["state"], "disabled");

    s.txpdo_values.insert("statusword".into(), 0x0027 as f64);
    let mut elec_faults = [0u32; 6];
    rt_shared::drive_error::words_set_slot(&mut elec_faults, ELECTRICAL_OFFSET_SLOT);
    s.diagnostics
        .accept(rt_shared::model::status::DiagnosticFrame {
            faults: elec_faults,
            ..Default::default()
        });
    assert_eq!(s.effective_fault_and_warning_masks().0, [0; 6]);
    assert_eq!(s.compute_status_summary()["state"], "enabled");

    s.txpdo_values.insert("statusword".into(), 0x0021 as f64);
    s.txpdo_values.insert("error_code".into(), 0x0309 as f64);
    s.diagnostics
        .accept(rt_shared::model::status::DiagnosticFrame {
            warnings: [0, 0, 1u32 << 6, 0, 0, 0],
            ..Default::default()
        });
    s.begin_fault_reset(None).unwrap();
    assert_eq!(
        s.effective_fault_and_warning_masks().1,
        [0, 0, 1u32 << 6, 0, 0, 0]
    );
    s.txpdo_values.insert("error_code".into(), 0.);
    assert_eq!(s.effective_fault_and_warning_masks().1, [0; 6]);
    s.pending_ctrl_pulses.clear();
    s.fault_reset_sent();
    let now = Instant::now();
    s.observe_fault_reset(now);
    s.observe_fault_reset(now + Duration::from_millis(50));
    assert!(s.fault_reset.is_none());
    assert_eq!(s.effective_fault_and_warning_masks().1, [0; 6]);
    disconnect(&mut s);
}

#[test]
fn track_device_faults_suppresses_electrical_offset_during_alignment_calibration() {
    let root = tempfile::tempdir().unwrap();
    let mut s = test_state(root.path());
    s.profile.workflows = vec![json!({
        "id": "electrical_zero",
        "alignment": true
    })];
    connect(&mut s, "7");
    s.workflow_states.insert(
        "electrical_zero".into(),
        WorkflowPhase::Running {
            started: Instant::now(),
            progress_tenths: 10,
            feedback_seen: true,
            prior_error: 0,
        },
    );
    s.txpdo_values.insert("valid_flags".into(), 16.0);
    s.txpdo_values.insert("statusword".into(), 8.0);
    s.txpdo_values.insert(
        rt_shared::drive_error::FAULT_WORD_SIGNAL_IDS[ELECTRICAL_OFFSET_SLOT / 32].into(),
        (1u32 << (ELECTRICAL_OFFSET_SLOT % 32)) as f64,
    );
    s.track_device_faults();
    assert_eq!(
        s.logs.iter().filter(|e| e.source == "device").count(),
        0,
        "alignment calibration must not log electrical offset fault"
    );

    s.txpdo_values.insert("error_code".into(), 0x0304 as f64);
    s.txpdo_values.insert("fault_bits_2".into(), 8.0);
    s.track_device_faults();
    let device_logs: Vec<_> = s.logs.iter().filter(|e| e.source == "device").collect();
    assert_eq!(device_logs.len(), 1);
    assert_eq!(device_logs[0].level, "error");
    assert!(device_logs[0].message.contains("0x0304"));
    disconnect(&mut s);
}

#[test]
fn track_gw_calibration_report_logs_fault_and_success_details() {
    let root = tempfile::tempdir().unwrap();
    let mut s = test_state(root.path());
    connect(&mut s, "gw-1");
    s.diagnostics.accept(Default::default());
    s.track_gw_calibration_report();
    assert_eq!(
        s.logs.iter().filter(|e| e.source == "calibration").count(),
        0
    );

    let frame = rt_shared::model::status::DiagnosticFrame {
        gw_calibration: Some(rt_shared::model::status::GwCalibrationReport {
            sequence: 1,
            flags: 1 | 16,
            motor_fault_sts: 0xe1,
            motor_fault_val: 2600,
            ..Default::default()
        }),
        ..Default::default()
    };
    s.diagnostics.accept(frame);
    s.track_gw_calibration_report();
    s.track_gw_calibration_report();
    let cal_logs: Vec<_> = s
        .logs
        .iter()
        .filter(|e| e.source == "calibration")
        .collect();
    assert_eq!(cal_logs.len(), 1);
    assert_eq!(cal_logs[0].level, "error");
    assert!(cal_logs[0].message.contains("2600 mV"));

    let ok_frame = rt_shared::model::status::DiagnosticFrame {
        gw_calibration: Some(rt_shared::model::status::GwCalibrationReport {
            sequence: 2,
            flags: 2 | 8,
            motor_counts_per_rev: 524_288,
            motor: Some(rt_shared::model::status::GwCalibrationAxisResult {
                nsin_vpp: 8000,
                nsin_offset: 100,
                ncos_vpp: 8100,
                ncos_offset: -50,
                msin_vpp: 7900,
                msin_offset: 20,
                mcos_vpp: 7950,
                mcos_offset: -10,
                err: 61,
            }),
            ..Default::default()
        }),
        ..Default::default()
    };
    s.diagnostics.accept(ok_frame);
    s.track_gw_calibration_report();
    let cal_logs: Vec<_> = s
        .logs
        .iter()
        .filter(|e| e.source == "calibration")
        .collect();
    assert_eq!(cal_logs.len(), 2);
    assert_eq!(cal_logs[1].level, "info");
    assert!(cal_logs[1].message.contains("1784.0 mV"));
    assert!(cal_logs[1].message.contains("ERR=61"));
    disconnect(&mut s);
}

#[test]
fn recordings_to_exports_scope_csv_into_selected_folder() {
    let root = tempfile::tempdir().unwrap();
    let custom_out = tempfile::tempdir().unwrap();
    let mut s = test_state(root.path());
    connect(&mut s, "007");
    let channels = vec!["iq_a".into(), "velocity_rad_s".into()];
    s.device_session
        .as_mut()
        .unwrap()
        .sample(&channels, &[0.0, 1.25, -0.5]);
    s.device_session
        .as_mut()
        .unwrap()
        .sample(&channels, &[0.001, 1.5, -0.25]);
    disconnect(&mut s);

    let db_path = root
        .path()
        .join(device_sn::DATA_DIR)
        .join(device_sn::DB_FILE);
    let model = s.device_model_key();
    let listing = recordings(&db_path, &model, "007", None, None).unwrap();
    let id = listing["sessions"][0]["id"].as_i64().unwrap();
    let export = recordings_to(
        &db_path,
        Some(&model),
        Some("007"),
        Some(id),
        None,
        Some(custom_out.path()),
    )
    .unwrap();
    let exported = Path::new(export["exportedPath"].as_str().unwrap());
    assert_eq!(exported.parent(), Some(custom_out.path()));
    assert!(exported.is_file());
    let csv = fs::read_to_string(exported).unwrap();
    let lines: Vec<_> = csv.lines().collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0], "time_s,iq_a,velocity_rad_s");
    assert_eq!(lines[1], "0,1.25,-0.5");
    assert_eq!(lines[2], "0.001,1.5,-0.25");
}

#[test]
fn unsaved_project_and_external_devices_use_workspace_devices_dir() {
    let ws = tempfile::tempdir().unwrap();
    let build_dir = ws.path().join("build/firmware/project-New-FOC");
    let devices_dir = ws.path().join("devices");
    fs::create_dir_all(&build_dir).unwrap();

    let mut s = RtlinkDaemonState::new(None, None);
    s.profile.name = "New FOC".into();
    s.profile.base_dir = Some(build_dir);
    s.profile.devices_dir = Some(devices_dir.clone());
    s.profile.project_unsaved = true;
    s.transport = "debugger".into();
    assert_eq!(s.device_root(), devices_dir.join("New FOC"));
    assert!(s.device_project_bound());

    s.transport = "serial".into();
    assert_eq!(s.device_root(), devices_dir.join("ld_torque"));
    assert!(!s.device_project_bound());

    s.transport = "ethernet".into();
    s.ethernet_protocol = "ethercat".into();
    s.ethercat_slave = 1;
    s.scanned_slaves = vec![json!({
        "value": 1,
        "vendor": 0x0000_0001u32,
        "product": 0x0000_0002u32,
        "name": "FSANeo",
        "deviceFamily": "fsaneo"
    })];
    assert_eq!(s.device_root(), devices_dir.join("FSANeo"));
    assert!(!s.device_project_bound());
}
