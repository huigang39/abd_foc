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
    let check =
        |method, params: &Value| super::super::rpc::check_assistant_context(&state, method, params);
    assert!(check("logs.clear", &p).is_ok());
    assert!(check("control.write", &p).is_err());
    assert!(check("workflow.start", &p).is_err());
    for key in [
        "expectedConnected",
        "expectedMode",
        "expectedEnabled",
        "expectedSessionId",
    ] {
        let mut changed = p.clone();
        changed[key] = Value::Null;
        assert!(check("conn.clear_fault", &changed).is_err());
    }
}

#[test]
fn reconnect_restores_the_matching_measured_friction_run_only() {
    let root = tempfile::tempdir().unwrap();
    let open = |sn| DeviceSession::open(root.path(), Some(sn), "joint", "jlink").unwrap();
    let device = open("002");
    let db = Connection::open(device.dir.join("calibration/calibration.sqlite3")).unwrap();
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
    point["targetC"] = json!(60);
    point["meanC"] = json!(64.52);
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
    let list = recording_history(root.path(), r#"{"action":"calibrations","sn":"002"}"#).unwrap();
    assert_eq!(list["calibrations"].as_array().unwrap().len(), 4);
    assert_eq!(list["calibrations"][0]["workflow"], "friction_id");
    let mut params: Vec<_> = [
        ("8230", 0.4),
        ("8240", 0.2),
        ("8270", 0.5),
        ("8280", 0.6),
        ("8290", 0.12),
        ("82A0", 625.),
        ("82B0", 2.5),
    ]
    .into_iter()
    .map(|(id, x)| json!({"id":format!("param.{id}"), "activeValue":x}))
    .collect();
    let device = open("002");
    assert_eq!(device.saved_friction(&params), Some(&captured));
    let mut installed = point.clone();
    installed["samples"] = json!([]);
    installed["meanC"] = json!(64.524);
    let view = device.thermal_report(&[installed.clone()], &Value::Null);
    assert_eq!(view["temperatures"][0], point);
    installed["targetC"] = json!(40);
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
    state.transport = "ethercat".into();
    state.ethercat_nic = "test-no-hardware".into();
    state
}

fn connect(s: &mut RtlinkDaemonState, sn: &str) -> Value {
    handle_rpc_request(
        s,
        &json!({"method":"conn.connect","params":{"deviceSn":sn}}),
    )
}

fn disconnect(s: &mut RtlinkDaemonState) {
    let response = handle_rpc_request(s, &json!({"method":"conn.disconnect"}));
    assert_eq!(response["result"]["connected"], false, "{response}");
    assert!(s.device_session.is_none());
}

#[test]
fn connection_summary_shows_device_and_probe_then_target_mode_and_live_hz() {
    let root = tempfile::tempdir().unwrap();
    let mut s = test_state(root.path());
    connect(&mut s, "002");
    s.transport = "jlink".into();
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
    assert_eq!(fs::read_dir(&device).unwrap().count(), 4);
    for (_, category, file) in database::FILES {
        assert!(device.join(category).join(file).is_file());
        assert_eq!(fs::read_dir(device.join(category)).unwrap().count(), 1);
    }
    let listing = recordings(&device, None, None).unwrap();
    let session = &listing["sessions"][0];
    assert_eq!(session["samples"], 1034);
    let devices = root.path().join("devices");
    let get = |q: Value| recording_history(&devices, &q.to_string());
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
    assert_eq!(fs::read_dir(device.join("scope")).unwrap().count(), 1);
    assert!(session["connectedAt"].is_string() && session["endedAt"].is_string());
    let export = recordings(&device, Some(id), None).unwrap();
    let exported = Path::new(export["exportedPath"].as_str().unwrap());
    assert_eq!(exported.parent(), Some(device.join("scope").as_path()));
    assert!(device.join("scope/scope.sqlite3").is_file());
    assert!(!device.join("data").exists());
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
    let listing = recordings(&device, None, None).unwrap();
    assert_eq!(listing["sessions"].as_array().unwrap().len(), 2);
    assert!(!device.join("data").exists());
    assert!(
        root.path()
            .join("devices/_unassigned/scope/scope.sqlite3")
            .is_file()
    );
    assert_eq!(listing["sessions"][0]["samples"], 0);

    let db = Connection::open(device.join("logs/logs.sqlite3")).unwrap();
    db.execute(
        "UPDATE sessions SET ended_at = NULL, samples = 0 WHERE id = ?",
        [id],
    )
    .unwrap();
    let recovered = recordings(&device, None, None).unwrap();
    assert_eq!(recovered["sessions"][1]["samples"], 1034);
    assert!(recovered["sessions"][1]["endedAt"].is_null());
}

#[test]
fn failed_attempts_are_logged_without_starting_capture_or_leaking_snapshots() {
    let root = tempfile::tempdir().unwrap();
    let mut s = test_state(root.path());
    assert!(connect(&mut s, "../other")["error"].is_object());
    assert!(!root.path().join("devices").exists());
    s.ethercat_nic.clear();
    let result = connect(&mut s, "A");
    assert_eq!(result["result"]["connected"], false);
    assert!(s.device_session.is_none());
    let dir = root.path().join("devices/A");
    let db = Connection::open(dir.join("logs/logs.sqlite3")).unwrap();
    let errors: i64 = db
        .query_row("SELECT COUNT(*) FROM errors", [], |r| r.get(0))
        .unwrap();
    assert_eq!(errors, 1);
    let listing = recordings(&dir, None, None).unwrap();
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
        s.record_parameters("sdo.refresh", &data);
        s.txpdo_values.insert("fault_bits".into(), 0x0810 as f64);
        s.track_device_faults();
    }
    s.txpdo_values.insert("fault_bits".into(), 0.);
    s.track_device_faults();
    disconnect(&mut s);
    let dir = root.path().join("devices/2");
    let db = Connection::open(dir.join("parameters/parameters.sqlite3")).unwrap();
    let (n, entries): (i64, String) = db
        .query_row("SELECT COUNT(*),entries_json FROM snapshots", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!(n, 1);
    assert!(entries.contains("real") && !entries.contains("ignore"));
    let log = Connection::open(dir.join("logs/logs.sqlite3")).unwrap();
    let n: i64 = log
        .query_row(
            "SELECT COUNT(*) FROM events WHERE source='device'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 2);
    let n: i64 = log
        .query_row(
            "SELECT COUNT(*) FROM errors WHERE message LIKE '%0810%'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 1);
}
