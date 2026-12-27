use super::*;
use rt_shared::contracts::{SAMPLE_BATCH_SCHEMA_VERSION, SampleChannelMeta};
use rt_shared::shm::{SampleSink, ShmCommandClient};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};

const MAX_COALESCED_F64S: usize = 262_144;

pub(super) struct Handle {
    tx: SyncSender<Item>,
    recycle_rx: Mutex<Receiver<Vec<f64>>>,
}

enum Item {
    Batch(Batch),
    Action { action: &'static str, params: Value },
}

struct Batch {
    channel_version: u64,
    seq: u64,
    channels: Arc<[SampleChannelMeta]>,
    rows: telemetry::batch::Rows,
}

pub(super) fn enqueue(handle: &Handle, state: &mut RtlinkDaemonState) -> bool {
    let channel_version = state.scope_channel_version.max(1);
    state.scope_channel_version = channel_version;
    let seq = state.scope_batch_seq.wrapping_add(1).max(1);
    let recycled = handle
        .recycle_rx
        .try_lock()
        .ok()
        .and_then(|rx| rx.try_recv().ok());
    let batch = Batch {
        channel_version,
        seq,
        channels: Arc::clone(&state.scope_layout.channel_meta),
        rows: state.pending_scope_rows.take_with_recycle(recycled),
    };
    match handle.tx.try_send(Item::Batch(batch)) {
        Ok(()) => {
            state.scope_batch_seq = seq;
            true
        }
        Err(TrySendError::Full(Item::Batch(b))) => {
            state.pending_scope_rows.restore_unqueued(b.rows);
            false
        }
        Err(_) => false,
    }
}

pub(super) fn enqueue_actions(handle: &Handle, state: &mut RtlinkDaemonState) {
    while let Some((action, params)) = state.pending_scope_actions.pop_front() {
        match handle.tx.try_send(Item::Action { action, params }) {
            Ok(()) => {}
            Err(TrySendError::Full(Item::Action { action, params })) => {
                state.pending_scope_actions.push_front((action, params));
                break;
            }
            Err(_) => break,
        }
    }
}

fn recycle_rows(recycle_tx: &SyncSender<Vec<f64>>, rows: telemetry::batch::Rows) {
    let mut vec = rows.into_vec();
    if vec.capacity() > 0 && vec.capacity() <= MAX_COALESCED_F64S {
        vec.clear();
        let _ = recycle_tx.try_send(vec);
    }
}

fn default_scope_shm_path() -> PathBuf {
    std::env::temp_dir()
        .join("rtscope")
        .join("rtscope-daemon.shm")
}

pub(super) fn spawn(
    direct_sink: Option<Arc<dyn SampleSink>>,
    scope_shm_override: Option<PathBuf>,
) -> Handle {
    let (tx, rx) = sync_channel::<Item>(64);
    let (recycle_tx, recycle_rx) = sync_channel::<Vec<f64>>(16);
    thread::spawn(move || {
        let mut shm_client: Option<(PathBuf, ShmCommandClient)> = None;
        let mut last_shm_probe: Option<Instant> = None;
        let mut last_channel_version: Option<u64> = None;
        let mut pending_next: Option<Item> = None;

        loop {
            let item = match pending_next.take() {
                Some(buffered) => buffered,
                None => match rx.recv() {
                    Ok(received) => received,
                    Err(_) => break,
                },
            };

            if let Some(sink) = direct_sink.as_ref() {
                match item {
                    Item::Batch(mut batch) => {
                        while batch.rows.raw_data().0.len() < MAX_COALESCED_F64S {
                            match rx.try_recv() {
                                Ok(Item::Batch(next))
                                    if next.channel_version == batch.channel_version
                                        && next.rows.raw_data().1 == batch.rows.raw_data().1
                                        && batch.rows.raw_data().1 > 0 =>
                                {
                                    batch.rows.extend_from_other(&next.rows);
                                    batch.seq = next.seq;
                                    recycle_rows(&recycle_tx, next.rows);
                                }
                                Ok(other) => {
                                    pending_next = Some(other);
                                    break;
                                }
                                Err(_) => break,
                            }
                        }
                        let include_channels = last_channel_version != Some(batch.channel_version);
                        let (raw, stride) = batch.rows.raw_data();
                        if stride >= 2 && !raw.is_empty() {
                            sink.ingest_rows(
                                batch.channel_version,
                                batch.seq,
                                include_channels.then_some(batch.channels.as_ref()),
                                stride,
                                raw,
                            );
                            last_channel_version = Some(batch.channel_version);
                        }
                        recycle_rows(&recycle_tx, batch.rows);
                    }
                    Item::Action { action, params } => {
                        sink.dispatch_action(action, params);
                    }
                }
                continue;
            }

            let target_shm = scope_shm_override
                .clone()
                .unwrap_or_else(default_scope_shm_path);
            let need_open = shm_client
                .as_ref()
                .is_none_or(|(p, c)| p != &target_shm || !c.is_alive());
            if need_open {
                shm_client = None;
                last_channel_version = None;
                let allow_probe =
                    last_shm_probe.is_none_or(|last| last.elapsed() >= Duration::from_millis(200));
                if allow_probe {
                    last_shm_probe = Some(Instant::now());
                    if target_shm.is_file()
                        && let Ok(c) = ShmCommandClient::open(&target_shm)
                    {
                        shm_client = Some((target_shm, c));
                    }
                }
            }

            match item {
                Item::Batch(mut batch) => {
                    while batch.rows.raw_data().0.len() < MAX_COALESCED_F64S {
                        match rx.try_recv() {
                            Ok(Item::Batch(next))
                                if next.channel_version == batch.channel_version
                                    && next.rows.raw_data().1 == batch.rows.raw_data().1
                                    && batch.rows.raw_data().1 > 0 =>
                            {
                                batch.rows.extend_from_other(&next.rows);
                                batch.seq = next.seq;
                                recycle_rows(&recycle_tx, next.rows);
                            }
                            Ok(other) => {
                                pending_next = Some(other);
                                break;
                            }
                            Err(_) => break,
                        }
                    }
                    if let Some((_, ref client)) = shm_client {
                        let include_channels = last_channel_version != Some(batch.channel_version);
                        let (raw, stride) = batch.rows.raw_data();
                        if stride >= 2 && !raw.is_empty() {
                            let sent_ok = if client.supports_binary_samples() {
                                client
                                    .send_sample_batch(
                                        batch.channel_version,
                                        batch.seq,
                                        include_channels.then_some(batch.channels.as_ref()),
                                        stride,
                                        raw,
                                        Duration::from_millis(300),
                                    )
                                    .is_ok()
                            } else {
                                let mut payload = json!({
                                    "schemaVersion": SAMPLE_BATCH_SCHEMA_VERSION,
                                    "channelVersion": batch.channel_version,
                                    "seq": batch.seq,
                                    "source": "rtlink",
                                    "rowStride": stride,
                                    "rowsB64": rt_shared::f64_b64::encode_f64s(raw),
                                });
                                if include_channels {
                                    payload["channels"] = json!(batch.channels.as_ref());
                                }
                                client
                                    .call_action(
                                        "scope.ingest",
                                        &payload,
                                        Duration::from_millis(300),
                                    )
                                    .is_ok()
                            };
                            if sent_ok {
                                last_channel_version = Some(batch.channel_version);
                            } else {
                                shm_client = None;
                                last_channel_version = None;
                            }
                        }
                    }
                    recycle_rows(&recycle_tx, batch.rows);
                }
                Item::Action { action, params } => {
                    if let Some((_, ref client)) = shm_client
                        && client
                            .call_action(action, &params, Duration::from_millis(400))
                            .is_err()
                    {
                        shm_client = None;
                        last_channel_version = None;
                    }
                }
            }
        }
    });
    Handle {
        tx,
        recycle_rx: Mutex::new(recycle_rx),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Condvar;

    #[derive(Default)]
    struct RecordedSink {
        events: Mutex<Vec<RecordedEvent>>,
        wake: Condvar,
    }

    #[derive(Clone, Debug)]
    enum RecordedEvent {
        Rows {
            channel_version: u64,
            seq: u64,
            channels: Option<Vec<SampleChannelMeta>>,
            stride: usize,
            flat_rows: Vec<f64>,
        },
        Action {
            action: String,
            params: Value,
        },
    }

    impl SampleSink for RecordedSink {
        fn ingest_rows(
            &self,
            channel_version: u64,
            seq: u64,
            channels: Option<&[SampleChannelMeta]>,
            row_stride: usize,
            flat_rows: &[f64],
        ) {
            let mut guard = self.events.lock().unwrap();
            guard.push(RecordedEvent::Rows {
                channel_version,
                seq,
                channels: channels.map(|c| c.to_vec()),
                stride: row_stride,
                flat_rows: flat_rows.to_vec(),
            });
            self.wake.notify_all();
        }

        fn dispatch_action(&self, action: &str, params: Value) {
            let mut guard = self.events.lock().unwrap();
            guard.push(RecordedEvent::Action {
                action: action.to_owned(),
                params,
            });
            self.wake.notify_all();
        }
    }

    impl RecordedSink {
        fn wait_count(&self, min_count: usize) -> Vec<RecordedEvent> {
            let mut guard = self.events.lock().unwrap();
            let deadline = Instant::now() + Duration::from_secs(2);
            while guard.len() < min_count && Instant::now() < deadline {
                let rem = deadline.saturating_duration_since(Instant::now());
                let (g, _) = self.wake.wait_timeout(guard, rem).unwrap();
                guard = g;
            }
            guard.clone()
        }
    }

    #[test]
    fn scope_control_actions_and_batches_stream_in_order_to_direct_sample_sink() {
        let sink = Arc::new(RecordedSink::default());
        let handle = spawn(Some(Arc::clone(&sink) as Arc<dyn SampleSink>), None);
        let mut state = RtlinkDaemonState::initialize(None, None);
        state.send_to_rtscope("scope.configure", json!({"action": "clear"}));
        state.notify_scope_model("electrical_zero", "model-electrical_zero", false);
        assert_eq!(state.pending_scope_actions.len(), 2);
        enqueue_actions(&handle, &mut state);
        assert!(state.pending_scope_actions.is_empty());

        state.profile.pdo.txpdo = serde_json::from_value(json!([
            {"name": "iq_a", "unit": "A"},
            {"name": "vbus_v", "unit": "V"}
        ]))
        .unwrap();
        state.txpdo_values.insert("iq_a".into(), 1.5);
        state.queue_scope_sample(0.01);
        assert!(enqueue(&handle, &mut state));

        state.txpdo_values.insert("vbus_v".into(), 48.0);
        state.queue_scope_sample(0.03);
        assert!(enqueue(&handle, &mut state));

        let events = sink.wait_count(4);
        assert!(matches!(
            &events[0],
            RecordedEvent::Action { action, params }
                if action == "scope.configure" && params["action"] == "clear" && params["quiet"] == true
        ));
        assert!(matches!(
            &events[1],
            RecordedEvent::Action { action, params }
                if action == "scope.configure" && params["action"] == "open_model"
        ));
        match &events[2] {
            RecordedEvent::Rows {
                channel_version,
                seq,
                channels,
                stride,
                flat_rows,
            } => {
                assert!(*channel_version >= 1);
                assert_eq!(*seq, 1);
                assert_eq!(*stride, 2);
                assert_eq!(flat_rows, &vec![0.01, 1.5]);
                assert_eq!(
                    *channels,
                    Some(vec![SampleChannelMeta {
                        name: "iq_a".into(),
                        unit: "A".into()
                    }])
                );
            }
            other => panic!("unexpected event: {other:?}"),
        }
        match &events[3] {
            RecordedEvent::Rows {
                seq,
                channels,
                stride,
                flat_rows,
                ..
            } => {
                assert_eq!(*seq, 2);
                assert_eq!(*stride, 3);
                assert_eq!(flat_rows, &vec![0.03, 1.5, 48.0]);
                assert_eq!(channels.as_ref().map(Vec::len), Some(2));
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }

    #[test]
    fn scope_sink_uses_binary_shm_fast_path_when_server_advertises_capability() {
        let shm_path = std::env::temp_dir().join(format!(
            "rtlink_scope_binsink_test_{}.shm",
            std::process::id()
        ));
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let sink = Arc::new(RecordedSink::default());
        let server =
            rt_shared::shm::ShmCommandServer::create_with_caps(&shm_path, 512, 131_072, 8192)
                .unwrap();
        let stop_bg = Arc::clone(&stop);
        let sink_bg = Arc::clone(&sink);
        let srv_thread = thread::spawn(move || {
            server.serve_actions_with_samples(&stop_bg, sink_bg.as_ref(), |action, params, _| {
                sink_bg.dispatch_action(action, params.clone());
                Ok(json!({"ok": true}))
            });
        });

        let handle = spawn(None, Some(shm_path.clone()));
        let mut state = RtlinkDaemonState::initialize(None, Some(shm_path.clone()));
        state.profile.pdo.txpdo = serde_json::from_value(json!([
            {"name": "iq_a", "unit": "A"},
            {"name": "vel_rad_s", "unit": "rad/s"}
        ]))
        .unwrap();
        state.txpdo_values.insert("iq_a".into(), 2.25);
        state.txpdo_values.insert("vel_rad_s".into(), 12.5);
        state.queue_scope_sample(0.001);
        assert!(enqueue(&handle, &mut state));

        state.txpdo_values.insert("iq_a".into(), 3.5);
        state.queue_scope_sample(0.002);
        assert!(enqueue(&handle, &mut state));

        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            let total_rows: usize = sink
                .events
                .lock()
                .unwrap()
                .iter()
                .map(|ev| match ev {
                    RecordedEvent::Rows {
                        stride, flat_rows, ..
                    } if *stride > 0 => flat_rows.len() / *stride,
                    _ => 0,
                })
                .sum();
            if total_rows >= 2 {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }

        let captured = sink.events.lock().unwrap().clone();
        assert!(!captured.is_empty());
        match &captured[0] {
            RecordedEvent::Rows {
                channels,
                stride,
                flat_rows,
                ..
            } => {
                assert_eq!(*stride, 3);
                assert_eq!(channels.as_ref().map(Vec::len), Some(2));
                assert!(flat_rows.len() >= 3);
                assert!((flat_rows[0] - 0.001).abs() < 1e-9);
                assert!((flat_rows[1] - 2.25).abs() < 1e-9);
                assert!((flat_rows[2] - 12.5).abs() < 1e-9);
            }
            other => panic!("expected binary rows event, got {other:?}"),
        }

        stop.store(true, std::sync::atomic::Ordering::Release);
        srv_thread.join().unwrap();
        let _ = fs::remove_file(&shm_path);
    }
}
