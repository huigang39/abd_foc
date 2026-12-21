use super::*;
use std::sync::mpsc::{SyncSender, TrySendError, sync_channel};

pub(super) enum Item {
    Batch(Batch),
    Rpc {
        port: u16,
        method: &'static str,
        params: Value,
    },
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct EncodedBatch<'a> {
    source: &'static str,
    channels: &'a [String],
    row_stride: usize,
    rows_b64: String,
}

pub(super) struct Batch {
    port: u16,
    source: &'static str,
    channels: Vec<String>,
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
    let batch = Batch {
        port,
        source: "rtlink",
        channels: state.scope_layout.channels.clone(),
        rows: std::mem::take(&mut state.pending_scope_rows),
    };
    match sender.try_send(Item::Batch(batch)) {
        Ok(()) => true,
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
        let mut bytes = Vec::with_capacity(65536);
        for item in rx {
            bytes.clear();
            let port = match item {
                Item::Batch(batch) => {
                    let port = batch.port;
                    let (raw, stride) = batch.rows.raw_data();
                    let encoded = EncodedBatch {
                        source: batch.source,
                        channels: &batch.channels,
                        row_stride: stride,
                        rows_b64: rt_shared::f64_b64::encode_f64s(raw),
                    };
                    if serde_json::to_writer(
                        &mut bytes,
                        &Request {
                            jsonrpc: "2.0",
                            method: "scope.ingest_batch",
                            id: 1,
                            params: encoded,
                        },
                    )
                    .is_err()
                    {
                        continue;
                    }
                    port
                }
                Item::Rpc {
                    port,
                    method,
                    params,
                } => {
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
                    port
                }
            };
            bytes.push(b'\n');
            let need_connect = scope_stream.as_ref().is_none_or(|(p, _, _)| *p != port);
            if need_connect {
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
            let mut ok = false;
            if let Some((_, ref mut writer, ref mut reader)) = scope_stream
                && writer.write_all(&bytes).is_ok()
                && writer.flush().is_ok()
            {
                let mut ack = String::new();
                ok = reader.read_line(&mut ack).is_ok() && !ack.is_empty();
            }
            if !ok {
                scope_stream = None;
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

    #[test]
    fn scope_control_rpcs_queue_without_blocking_and_stream_in_order() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let received = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut methods = Vec::new();
            for _ in 0..2 {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let doc: Value = serde_json::from_str(&line).unwrap();
                assert_eq!(doc["params"]["quiet"], true);
                methods.push(doc["method"].as_str().unwrap().to_owned());
                let _ = writeln!(
                    stream,
                    r#"{{"jsonrpc":"2.0","id":1,"result":{{"ok":true}}}}"#
                );
                let _ = stream.flush();
            }
            methods
        });

        let state = Arc::new(Mutex::new(RtlinkDaemonState::initialize(None, Some(port))));
        let tx = spawn(Arc::clone(&state));
        {
            let mut guard = state.lock().unwrap();
            guard.send_to_rtscope("scope.clear", json!({}));
            guard.notify_scope_model("electrical_zero", "model-electrical_zero", false);
            assert_eq!(guard.pending_scope_rpcs.len(), 2);
            enqueue_rpcs(&tx, &mut guard, port);
            assert!(guard.pending_scope_rpcs.is_empty());
        }
        assert_eq!(
            received.join().unwrap(),
            vec!["scope.clear", "scope.open_model"]
        );
    }
}
