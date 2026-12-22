use super::*;
use rt_shared::contracts::{SAMPLE_BATCH_SCHEMA_VERSION, SampleBatch, SampleChannelMeta};
use std::sync::mpsc::{SyncSender, TrySendError, sync_channel};

pub(super) enum Item {
    Batch(Batch),
    Rpc {
        port: u16,
        method: &'static str,
        params: Value,
    },
}

pub(super) struct Batch {
    port: u16,
    source: &'static str,
    channel_version: u64,
    seq: u64,
    channels: Arc<[SampleChannelMeta]>,
    rows: telemetry::batch::Rows,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Request<T> {
    jsonrpc: &'static str,
    method: &'static str,
    id: u32,
    params: T,
}

pub(super) fn enqueue(sender: &SyncSender<Item>, state: &mut RtlinkDaemonState, port: u16) -> bool {
    let channel_version = state.scope_channel_version.max(1);
    state.scope_channel_version = channel_version;
    let seq = state.scope_batch_seq.wrapping_add(1).max(1);
    let batch = Batch {
        port,
        source: "rtlink",
        channel_version,
        seq,
        channels: Arc::clone(&state.scope_layout.channel_meta),
        rows: std::mem::take(&mut state.pending_scope_rows),
    };
    match sender.try_send(Item::Batch(batch)) {
        Ok(()) => {
            state.scope_batch_seq = seq;
            true
        }
        Err(TrySendError::Full(Item::Batch(b))) => {
            state.pending_scope_rows = b.rows;
            false
        }
        Err(_) => false,
    }
}

pub(super) fn enqueue_rpcs(sender: &SyncSender<Item>, state: &mut RtlinkDaemonState, port: u16) {
    while let Some((method, params)) = state.pending_scope_rpcs.pop_front() {
        match sender.try_send(Item::Rpc {
            port,
            method,
            params,
        }) {
            Ok(()) => {}
            Err(TrySendError::Full(Item::Rpc { method, params, .. })) => {
                state.pending_scope_rpcs.push_front((method, params));
                break;
            }
            Err(_) => break,
        }
    }
}

pub(super) fn spawn(tick_state: Arc<Mutex<RtlinkDaemonState>>) -> SyncSender<Item> {
    let (tx, rx) = sync_channel::<Item>(16);
    thread::spawn(move || {
        let mut scope_stream: Option<(u16, TcpStream, BufReader<TcpStream>)> = None;
        let mut last_channel_version: Option<u64> = None;
        let mut bytes = Vec::with_capacity(65536);
        for item in rx {
            bytes.clear();
            let port = match &item {
                Item::Batch(batch) => batch.port,
                Item::Rpc { port, .. } => *port,
            };
            let need_connect = scope_stream.as_ref().is_none_or(|(p, _, _)| *p != port);
            if need_connect {
                last_channel_version = None;
                scope_stream = TcpStream::connect_timeout(
                    &SocketAddr::from(([127, 0, 0, 1], port)),
                    Duration::from_millis(60),
                )
                .ok()
                .and_then(|s| {
                    let _ = s.set_nodelay(true);
                    let _ = s.set_read_timeout(Some(Duration::from_millis(120)));
                    let _ = s.set_write_timeout(Some(Duration::from_millis(120)));
                    let r = s.try_clone().ok()?;
                    Some((port, s, BufReader::new(r)))
                });
            }
            let sent_version = match item {
                Item::Batch(batch) => {
                    let (raw, stride) = batch.rows.raw_data();
                    let include_channels = last_channel_version != Some(batch.channel_version);
                    let encoded = SampleBatch {
                        schema_version: SAMPLE_BATCH_SCHEMA_VERSION,
                        channel_version: batch.channel_version,
                        seq: batch.seq,
                        source: batch.source.to_owned(),
                        channels: include_channels.then(|| batch.channels.to_vec()),
                        row_stride: stride,
                        rows_b64: rt_shared::f64_b64::encode_f64s(raw),
                    };
                    if serde_json::to_writer(
                        &mut bytes,
                        &Request {
                            jsonrpc: "2.0",
                            method: "scope.ingest",
                            id: 1,
                            params: encoded,
                        },
                    )
                    .is_err()
                    {
                        continue;
                    }
                    Some(batch.channel_version)
                }
                Item::Rpc { method, params, .. } => {
                    if serde_json::to_writer(
                        &mut bytes,
                        &Request {
                            jsonrpc: "2.0",
                            method,
                            id: 1,
                            params,
                        },
                    )
                    .is_err()
                    {
                        continue;
                    }
                    None
                }
            };
            bytes.push(b'\n');
            let mut ok = false;
            if let Some((_, ref mut writer, ref mut reader)) = scope_stream
                && writer.write_all(&bytes).is_ok()
                && writer.flush().is_ok()
            {
                let mut ack = String::new();
                ok = rt_shared::fs_util::read_bounded_line(reader, &mut ack, 64 * 1024).is_ok()
                    && !ack.is_empty();
            }
            if ok {
                if let Some(version) = sent_version {
                    last_channel_version = Some(version);
                }
            } else {
                scope_stream = None;
                last_channel_version = None;
                if let Ok(mut guard) = tick_state.lock()
                    && guard.scope_port == Some(port)
                {
                    guard.scope_port = None;
                }
            }
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufRead;

    #[test]
    fn scope_control_rpcs_queue_without_blocking_and_stream_in_order() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let received = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut docs = Vec::new();
            for _ in 0..2 {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let doc: Value = serde_json::from_str(&line).unwrap();
                assert_eq!(doc["params"]["quiet"], true);
                docs.push(doc);
                let _ = writeln!(
                    stream,
                    r#"{{"jsonrpc":"2.0","id":1,"result":{{"ok":true}}}}"#
                );
                let _ = stream.flush();
            }
            docs
        });

        let state = Arc::new(Mutex::new(RtlinkDaemonState::initialize(None, Some(port))));
        let tx = spawn(Arc::clone(&state));
        {
            let mut guard = state.lock().unwrap();
            guard.send_to_rtscope("scope.configure", json!({"action": "clear"}));
            guard.notify_scope_model("electrical_zero", "model-electrical_zero", false);
            assert_eq!(guard.pending_scope_rpcs.len(), 2);
            enqueue_rpcs(&tx, &mut guard, port);
            assert!(guard.pending_scope_rpcs.is_empty());
        }
        let docs = received.join().unwrap();
        assert_eq!(docs[0]["method"], "scope.configure");
        assert_eq!(docs[0]["params"]["action"], "clear");
        assert_eq!(docs[1]["method"], "scope.configure");
        assert_eq!(docs[1]["params"]["action"], "open_model");
    }

    #[test]
    fn sample_batch_includes_channel_units_on_first_batch_and_schema_changes() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let received = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut docs = Vec::new();
            for _ in 0..3 {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let doc: Value = serde_json::from_str(&line).unwrap();
                docs.push(doc);
                let _ = writeln!(
                    stream,
                    r#"{{"jsonrpc":"2.0","id":1,"result":{{"ok":true}}}}"#
                );
                let _ = stream.flush();
            }
            docs
        });

        let state = Arc::new(Mutex::new(RtlinkDaemonState::initialize(None, Some(port))));
        let tx = spawn(Arc::clone(&state));
        {
            let mut guard = state.lock().unwrap();
            guard.profile.pdo.txpdo = serde_json::from_value(json!([
                {"name": "iq_a", "unit": "A"},
                {"name": "vbus_v", "unit": "V"}
            ]))
            .unwrap();
            guard.txpdo_values.insert("iq_a".into(), 1.5);
            guard.queue_scope_sample(0.01);
            assert!(enqueue(&tx, &mut guard, port));

            guard.txpdo_values.insert("iq_a".into(), 2.0);
            guard.queue_scope_sample(0.02);
            assert!(enqueue(&tx, &mut guard, port));

            guard.txpdo_values.insert("vbus_v".into(), 48.0);
            guard.queue_scope_sample(0.03);
            assert!(enqueue(&tx, &mut guard, port));
        }

        let docs = received.join().unwrap();
        assert_eq!(docs[0]["method"], "scope.ingest");
        assert_eq!(docs[0]["params"]["schemaVersion"], 1);
        assert_eq!(docs[0]["params"]["seq"], 1);
        assert_eq!(
            docs[0]["params"]["channels"],
            json!([{"name": "iq_a", "unit": "A"}])
        );
        assert_eq!(docs[1]["params"]["seq"], 2);
        assert!(docs[1]["params"].get("channels").is_none());
        assert_eq!(
            docs[1]["params"]["channelVersion"],
            docs[0]["params"]["channelVersion"]
        );
        assert_eq!(docs[2]["params"]["seq"], 3);
        assert_ne!(
            docs[2]["params"]["channelVersion"],
            docs[0]["params"]["channelVersion"]
        );
        assert_eq!(
            docs[2]["params"]["channels"],
            json!([{"name": "iq_a", "unit": "A"}, {"name": "vbus_v", "unit": "V"}])
        );
    }
}
