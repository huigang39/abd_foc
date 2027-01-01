use crate::daemon::{LinkEngine, LinkEngineOptions};
use rt_shared::contracts::SampleChannelMeta;
use rt_shared::shm::SampleSink;
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

#[derive(Default)]
struct TestScopeCollector {
    rows_count: Mutex<usize>,
    channels: Mutex<Vec<SampleChannelMeta>>,
    clears: Mutex<usize>,
}

impl TestScopeCollector {
    fn total_rows(&self) -> usize {
        *self.rows_count.lock().unwrap()
    }

    fn channel_count(&self) -> usize {
        self.channels.lock().unwrap().len()
    }
}

impl SampleSink for TestScopeCollector {
    fn ingest_rows(
        &self,
        _channel_version: u64,
        _seq: u64,
        channels: Option<&[SampleChannelMeta]>,
        row_stride: usize,
        flat_rows: &[f64],
    ) -> Result<(), String> {
        if let Some(ch) = channels {
            *self.channels.lock().unwrap() = ch.to_vec();
        }
        if row_stride >= 2 {
            *self.rows_count.lock().unwrap() += flat_rows.len() / row_stride;
        }
        Ok(())
    }

    fn dispatch_action(&self, action: &str, params: Value) {
        if action == "scope.configure" && params["action"] == "clear" {
            *self.clears.lock().unwrap() += 1;
            *self.rows_count.lock().unwrap() = 0;
        }
    }
}

fn wait_until(timeout: Duration, mut pred: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if pred() {
            return true;
        }
        thread::sleep(Duration::from_millis(20));
    }
    pred()
}

#[test]
fn dual_link_engine_p2p_control_waveforms_readonly_takeover_and_watchdog() {
    let dir = tempfile::tempdir().unwrap();
    let host_scope = Arc::new(TestScopeCollector::default());
    let guest_scope = Arc::new(TestScopeCollector::default());

    let profile_path = crate::project_profiles::yita_dir().join("YITA_100P_C.rtlink.json");
    let host = LinkEngine::start(
        LinkEngineOptions {
            profile_path: Some(profile_path),
            virtual_mode: true,
            prefs_path_override: Some(dir.path().join("host_prefs.json")),
            telemetry_shm_path: Some(dir.path().join("host_telem.shm")),
            ..Default::default()
        },
        Some(Arc::clone(&host_scope) as Arc<dyn SampleSink>),
    );
    let guest = LinkEngine::start(
        LinkEngineOptions {
            virtual_mode: false,
            prefs_path_override: Some(dir.path().join("guest_prefs.json")),
            telemetry_shm_path: Some(dir.path().join("guest_telem.shm")),
            ..Default::default()
        },
        Some(Arc::clone(&guest_scope) as Arc<dyn SampleSink>),
    );

    let conn_res = host
        .execute("device.connect", &json!({"deviceSn": "VIRT-P2P-01"}))
        .unwrap();
    assert_eq!(conn_res["connected"], true);

    let host_start = host
        .execute(
            "remote.host_start",
            &json!({
                "permission": "control",
                "watchdogEnabled": true,
                "publishCloud": false,
                "localOnly": true,
            }),
        )
        .unwrap();
    let ticket = host_start["remote"]["ticket"].as_str().unwrap().to_owned();
    assert!(ticket.starts_with("rtlink1:"));

    let join_res = guest
        .execute(
            "remote.join",
            &json!({
                "ticket": ticket,
                "clientLabel": "REMOTE-ENGINEER-B",
                "localOnly": true,
            }),
        )
        .unwrap();
    assert_eq!(join_res["ok"], true);
    assert_eq!(join_res["remote"]["role"], "guest");
    assert_eq!(join_res["state"]["connected"], true);

    assert!(wait_until(Duration::from_secs(3), || {
        let st = host.execute("remote.status", &json!({})).unwrap();
        st["peerCount"] == 1
            && st["events"]
                .as_array()
                .is_some_and(|evs| evs.iter().any(|e| e["title"] == "远端控制方已连接"))
    }));

    guest
        .execute(
            "remote.sync_view",
            &json!({
                "workspace": "operate",
                "controlTab": "calibration",
                "motionInputMode": "waveform",
                "focusedPanel": "op::sdo",
                "focusSeq": 1
            }),
        )
        .unwrap();
    assert!(wait_until(Duration::from_secs(2), || {
        let st = host.poll_fast_snapshot().unwrap();
        st["remote"]["peerView"]["view"]["focusedPanel"] == "op::sdo"
            && st["remote"]["peerView"]["view"]["motionInputMode"] == "waveform"
    }));

    assert!(wait_until(Duration::from_secs(3), || {
        guest_scope.total_rows() >= 10 && guest_scope.channel_count() >= 2
    }));

    let _ = guest.execute("device.enable", &json!({})).unwrap();
    assert!(wait_until(Duration::from_secs(3), || {
        host.poll_fast_snapshot().unwrap()["enabled"] == true
            && guest.poll_fast_snapshot().unwrap()["enabled"] == true
    }));

    host.execute("remote.set_options", &json!({ "permission": "readonly" }))
        .unwrap();
    assert!(
        host.poll_fast_snapshot().unwrap()["remote"]["peerView"].is_null(),
        "switching host to readonly must clear peerView"
    );
    assert!(wait_until(Duration::from_secs(2), || {
        let st = guest.execute("remote.status", &json!({})).unwrap();
        st["permission"] == "readonly"
            && st["events"]
                .as_array()
                .is_some_and(|evs| evs.iter().any(|e| e["title"] == "控制权限已变更"))
    }));
    guest
        .execute(
            "remote.sync_view",
            &json!({ "workspace": "test", "focusSeq": 2 }),
        )
        .unwrap();
    thread::sleep(Duration::from_millis(120));
    assert!(
        host.poll_fast_snapshot().unwrap()["remote"]["peerView"].is_null(),
        "readonly guest must not push peerView to host"
    );
    let denied = guest.execute("device.disable", &json!({}));
    assert!(denied.is_err());

    host.execute("remote.takeover_stop", &json!({})).unwrap();
    assert!(wait_until(Duration::from_secs(2), || {
        host.poll_fast_snapshot().unwrap()["enabled"] == false
    }));

    host.execute(
        "remote.set_options",
        &json!({ "permission": "control", "watchdogEnabled": true }),
    )
    .unwrap();
    assert!(wait_until(Duration::from_secs(2), || {
        guest.execute("remote.status", &json!({})).unwrap()["permission"] == "control"
    }));
    let _ = guest.execute("device.enable", &json!({})).unwrap();
    assert!(wait_until(Duration::from_secs(3), || {
        host.poll_fast_snapshot().unwrap()["enabled"] == true
    }));

    guest.execute("remote.leave", &json!({})).unwrap();
    assert!(wait_until(Duration::from_secs(3), || {
        let st = host.poll_fast_snapshot().unwrap();
        st["enabled"] == false
            && st["remote"]["peerCount"] == 0
            && st["remote"]["events"].as_array().is_some_and(|evs| {
                evs.iter().any(|e| {
                    e["title"] == "远端已断开连接"
                        && e["detail"]
                            .as_str()
                            .is_some_and(|d| d.contains("断线失能保护已自动使电机失能"))
                })
            })
    }));

    let rejoin_ticket = host.execute("remote.status", &json!({})).unwrap()["ticket"]
        .as_str()
        .unwrap()
        .to_owned();
    guest
        .execute(
            "remote.join",
            &json!({
                "ticket": rejoin_ticket,
                "clientLabel": "REMOTE-ENGINEER-C",
                "localOnly": true,
            }),
        )
        .unwrap();
    assert!(wait_until(Duration::from_secs(2), || {
        host.execute("remote.status", &json!({})).unwrap()["peerCount"] == 1
    }));
    host.execute("remote.host_stop", &json!({})).unwrap();
    assert!(wait_until(Duration::from_secs(3), || {
        let gst = guest.poll_fast_snapshot().unwrap();
        gst["remote"]["role"] == "off"
            && gst["remote"]["events"].as_array().is_some_and(|evs| {
                evs.iter().any(|e| {
                    e["title"] == "远程控制已断开"
                        && e["detail"]
                            .as_str()
                            .is_some_and(|d| d.contains("主机已结束远程联调共享"))
                })
            })
    }));

    guest.shutdown();
    host.shutdown();
}
