use super::*;
use std::sync::mpsc::{SyncSender, TrySendError, sync_channel};

#[derive(serde::Serialize)]
pub(super) struct Batch {
    #[serde(skip)]
    port: u16,
    source: &'static str,
    channels: Vec<String>,
    rows: telemetry::batch::Rows,
}
#[derive(serde::Serialize)]
struct Request {
    jsonrpc: &'static str,
    method: &'static str,
    id: u32,
    params: Batch,
}

pub(super) fn enqueue(
    sender: &SyncSender<Batch>,
    state: &mut RtlinkDaemonState,
    port: u16,
) -> bool {
    let batch = Batch {
        port,
        source: "rtlink",
        channels: state.scope_layout.channels.clone(),
        rows: std::mem::take(&mut state.pending_scope_rows),
    };
    match sender.try_send(batch) {
        Ok(()) => true,
        Err(TrySendError::Full(b)) => {
            state.pending_scope_rows = b.rows;
            false
        }
        Err(TrySendError::Disconnected(_)) => false,
    }
}

pub(super) fn spawn(tick_state: Arc<Mutex<RtlinkDaemonState>>) -> SyncSender<Batch> {
    let (tx, rx) = sync_channel::<Batch>(2);
    thread::spawn(move || {
        let mut scope_stream: Option<(u16, TcpStream, BufReader<TcpStream>)> = None;
        let mut bytes = Vec::with_capacity(65536);
        for batch in rx {
            let port = batch.port;
            bytes.clear();
            if serde_json::to_writer(
                &mut bytes,
                &Request {
                    jsonrpc: "2.0",
                    method: "scope.ingest_batch",
                    id: 1,
                    params: batch,
                },
            )
            .is_err()
            {
                continue;
            }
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
