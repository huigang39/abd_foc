use super::*;
use rt_shared::gui::{
    GuiStreamClient, GuiStreamConfig, GuiWriteCommand, bridge_post_json,
    extract_profile_controls_and_units, normalize_controls_json, parse_widget_spec,
    probe_gui_health,
};
use serde_json::json;
use std::sync::Arc;

#[test]
fn host_accepts_session_ingest_and_roundtrips_writes() {
    let host = GuiBridgeHost::start(false, Arc::new(|| {})).expect("start host");
    let port = host.port();
    assert!(probe_gui_health(port));

    let open_resp = bridge_post_json(
        port,
        "/session/open",
        &json!({
            "source": "rtlink:test",
            "channels": [{"name": "iq", "unit": "A"}, {"name": "velocity", "unit": "rpm"}],
            "panels": [["iq"], ["velocity"]],
            "controls": [
                "g_enable:switch:0,1:使能",
                "g_kp:slider:0:10:0.1:比例增益"
            ],
            "windowSeconds": 5.0
        }),
    )
    .expect("open session");
    assert_eq!(open_resp["ok"], json!(true));

    let seq1 = host.enqueue_write("g_kp".into(), json!(1.5));
    let seq2 = host.enqueue_write("g_kp".into(), json!(2.4));
    assert!(seq2 > seq1);
    host.enqueue_write("g_enable".into(), json!(1));

    let ingest_resp = bridge_post_json(
        port,
        "/ingest",
        &json!({
            "columns": ["iq", "velocity"],
            "rows": [
                [0.01, 1.25, 300.0],
                [0.02, 1.30, 310.0]
            ]
        }),
    )
    .expect("ingest rows");
    assert_eq!(ingest_resp["ingested"], json!(2));
    let writes: Vec<GuiWriteCommand> =
        serde_json::from_value(ingest_resp["writes"].clone()).expect("parse writes");
    assert_eq!(writes.len(), 2);
    assert_eq!(writes[0].key, "g_kp");
    assert_eq!(writes[0].value, json!(2.4));
    assert_eq!(writes[1].key, "g_enable");
    assert_eq!(writes[1].value, json!(1));

    bridge_post_json(
        port,
        "/writes/ack",
        &json!({
            "seq": writes[0].seq,
            "key": "g_kp",
            "ok": true,
            "value": 2.4
        }),
    )
    .expect("ack");

    let events = host.drain_events();
    assert_eq!(events.len(), 3);
    assert!(
        matches!(&events[0], GuiBridgeEvent::SessionOpened { controls, .. } if controls.len() == 2)
    );
    assert!(matches!(&events[1], GuiBridgeEvent::RowsBatch { rows, .. } if rows.len() == 2));
    assert!(matches!(&events[2], GuiBridgeEvent::WriteAck(ack) if ack.ok && ack.key == "g_kp"));
}

#[test]
fn extracts_typed_widgets_from_profile_json() {
    let prof = json!({
        "pdo": {
            "txpdo": [{"id": "iq", "name": "iq", "unit": "A"}],
            "rxpdo": [{"id": "iq_ref", "label": "电流给定", "type": "f32", "min": -5.0, "max": 5.0, "unit": "A"}]
        },
        "sdo": [
            {"id": "enable", "label": "使能", "type": "bool"},
            {"id": "mode", "label": "模式", "type": "u8", "enumLabels": {"0": "电流环", "1": "速度环"}}
        ]
    });
    let (ctrls, chans) = extract_profile_controls_and_units(&prof);
    assert_eq!(ctrls.len(), 3);
    assert_eq!(ctrls[0]["widget"], json!("slider"));
    assert_eq!(ctrls[1]["widget"], json!("switch"));
    assert_eq!(ctrls[2]["widget"], json!("select"));
    assert!(chans.iter().any(|c| c.name == "iq" && c.unit == "A"));
}
#[test]
fn parses_typed_widget_specs_and_json_controls() {
    let sw = parse_widget_spec("g_enable:switch:使能开关").unwrap();
    assert_eq!(sw["key"], "g_enable");
    assert_eq!(sw["widget"], "switch");
    assert_eq!(sw["off"], false);
    assert_eq!(sw["on"], true);
    assert_eq!(sw["label"], "使能开关");

    let sw_addr = parse_widget_spec("0x20000100:u8:switch:0,1:标志开关").unwrap();
    assert_eq!(sw_addr["key"], "0x20000100:u8");
    assert_eq!(sw_addr["off"], 0);
    assert_eq!(sw_addr["on"], 1);
    assert_eq!(sw_addr["label"], "标志开关");

    let sl = parse_widget_spec("g_pid.kp:slider:0:1.5:0.05:比例增益").unwrap();
    assert_eq!(sl["widget"], "slider");
    assert_eq!(sl["min"], 0.0);
    assert_eq!(sl["max"], 1.5);
    assert_eq!(sl["step"], 0.05);
    assert_eq!(sl["label"], "比例增益");

    let sel = parse_widget_spec("ctrl_mode:select:0=关闭,1=闭环,2=开环:控制模式").unwrap();
    assert_eq!(sel["widget"], "select");
    assert_eq!(sel["options"].as_array().unwrap().len(), 3);
    assert_eq!(sel["options"][1]["value"], 1);
    assert_eq!(sel["options"][1]["label"], "闭环");

    let num = parse_widget_spec("sdo:0x2001:0x01:f32:number:0.02:步进参数").unwrap();
    assert_eq!(num["key"], "sdo:0x2001:0x01:f32");
    assert_eq!(num["widget"], "number");
    assert_eq!(num["step"], 0.02);

    let list = normalize_controls_json(&json!({
            "controls": [
                "g_enable:switch:开关",
                {"key": "g_kp", "label": "增益", "widget": "slider", "min": 0.0, "max": 2.0, "step": 0.1},
                {"key": "mode", "label": "模式", "widget": "select", "options": {"0": "关", "1": "开"}}
            ]
        }))
        .unwrap();
    assert_eq!(list.len(), 3);
    assert_eq!(list[0]["widget"], "switch");
    assert_eq!(list[1]["widget"], "slider");
    assert_eq!(list[2]["widget"], "select");
}

#[test]
fn stream_roundtrips_missing_values_dynamic_columns_and_ack() {
    let host = GuiBridgeHost::start(false, Arc::new(|| {})).unwrap();
    let config = GuiStreamConfig {
        port: host.port(),
        source: "instrument".into(),
        panels: vec![],
        controls: vec![],
        window_s: 5.,
    };
    let mut client = GuiStreamClient::open(
        &config,
        vec![GuiChannelSpec {
            name: "x".into(),
            unit: "mm".into(),
        }],
    )
    .unwrap();
    let seq = host.enqueue_write("limit".into(), json!(0.25));
    client.push_row(0., &[2.]);
    let writes = client.poll_and_flush(true);
    assert_eq!(
        writes,
        [GuiWriteCommand {
            seq,
            key: "limit".into(),
            value: json!(0.25)
        }]
    );
    client.ack_write(seq, "limit", Ok(json!(0.25)));
    client.push_row(0.5, &[9.]);
    assert!(
        client
            .send_batch(&["y".into(), "z".into()], vec![vec![1., f64::NAN, 5.]])
            .is_empty()
    );
    client.close();
    let events = host.drain_events();
    assert!(events.iter().any(|e| matches!(e,GuiBridgeEvent::RowsBatch{columns,rows} if columns==&["x"] && rows[0]==[0.5,9.])));
    assert!(
        events
            .iter()
            .any(|e| matches!(e, GuiBridgeEvent::WriteAck(ack) if ack.seq==seq && ack.ok))
    );
    assert!(events.iter().any(|e| matches!(e, GuiBridgeEvent::RowsBatch{columns,rows} if columns==&["y","z"] && rows[0][1].is_nan() && rows[0][2]==5.)));
}

#[test]
fn control_metadata_survives_normalization() {
    let raw = json!([{"id":"x","group":"level","unit":"mm","widget":"select","options":["0=Off","1=On"]}]);
    let normalized = normalize_controls_json(&raw).unwrap();
    assert_eq!(normalized[0]["unit"], "mm");
    assert_eq!(normalized[0]["group"], "level");
    assert_eq!(normalized[0]["options"][1], json!({"value":1,"label":"On"}));
    assert_eq!(
        normalize_controls_json(&json!(normalized)).unwrap(),
        normalized
    );
}

#[test]
fn stale_writes_stay_in_the_previous_session_and_bad_columns_fail() {
    let host = GuiBridgeHost::start(false, Arc::new(|| {})).unwrap();
    let port = host.port();
    bridge_post_json(port, "/session/open", &json!({"source":"one"})).unwrap();
    host.enqueue_write("value".into(), json!(99));
    bridge_post_json(port, "/session/open", &json!({"source":"two"})).unwrap();
    let writes = bridge_post_json(port, "/writes/take", &json!({})).unwrap();
    assert_eq!(writes["writes"], json!([]));
    let bad = json!({"columns":["a",null,"b"],"rows":[[0.,1.,2.,3.]]});
    assert!(bridge_post_json(port, "/ingest", &bad).is_err());
    assert!(
        !host
            .drain_events()
            .iter()
            .any(|e| matches!(e, GuiBridgeEvent::RowsBatch { .. }))
    );
}
