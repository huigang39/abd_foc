use super::*;
use rusqlite::Connection;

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
        "SN 002 · J-Link · S/N 175070275 · STM32H745II · HSS · 513 Hz"
    );
    disconnect(&mut s);
    assert_eq!(
        s.compute_connection_summary(None),
        "J-Link · S/N 175070275 · STM32H745II · HSS"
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
