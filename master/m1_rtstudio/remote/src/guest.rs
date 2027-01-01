use super::{
    GuestCallbacks, SharedRemoteStatus,
    protocol::{
        ActionRequest, ActionResponse, BI_TAG_ACTION, BI_TAG_SESSION, COLLAB_ALPN, ClientHello,
        DecodedSamplePacket, SampleControlMsg, ServerWelcome, SessionClientMsg, SessionServerMsg,
        TelemetryPush, UNI_TAG_SAMPLES, UNI_TAG_TELEMETRY, decode_sample_packet,
        inspect_connection_path, read_json_frame, read_raw_frame, read_tag, write_json_frame,
        write_tag,
    },
    ticket::{RemotePermission, RemoteTicket, default_machine_label},
};
use iroh::{Endpoint, endpoint::Connection, endpoint::presets};
use serde_json::{Value, json};
use std::{
    sync::{
        Arc, RwLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::{Notify, watch};

struct GuestMirror {
    fast: RwLock<Arc<Value>>,
    full: RwLock<Arc<Value>>,
    revision_seq: AtomicU64,
}

impl GuestMirror {
    fn new(initial_full: Value, status: &SharedRemoteStatus) -> Self {
        let mut clean_full = sanitize_guest_state(initial_full);
        let remote_json = status.to_json();
        let rev_salt = status.generation();
        decorate_guest_snapshot(&mut clean_full, &remote_json, 1, rev_salt);
        let fast = extract_fast_from_state(&clean_full);
        Self {
            fast: RwLock::new(Arc::new(fast)),
            full: RwLock::new(Arc::new(clean_full)),
            revision_seq: AtomicU64::new(2),
        }
    }

    fn apply_fast(&self, raw: Value, status: &SharedRemoteStatus) -> Arc<Value> {
        let seq = self.revision_seq.fetch_add(1, Ordering::Relaxed);
        let remote_json = status.to_json();
        let rev_salt = status.generation();
        let mut clean = sanitize_guest_state(raw);
        decorate_guest_snapshot(&mut clean, &remote_json, seq, rev_salt);
        let arc_val = Arc::new(clean);
        if let Ok(mut w) = self.fast.write() {
            *w = Arc::clone(&arc_val);
        }
        arc_val
    }

    fn apply_full(&self, raw: Value, status: &SharedRemoteStatus) -> (Arc<Value>, Arc<Value>) {
        let seq = self.revision_seq.fetch_add(1, Ordering::Relaxed);
        let remote_json = status.to_json();
        let rev_salt = status.generation();
        let mut clean_full = sanitize_guest_state(raw);
        decorate_guest_snapshot(&mut clean_full, &remote_json, seq, rev_salt);
        let fast_val = Arc::new(extract_fast_from_state(&clean_full));
        let full_val = Arc::new(clean_full);
        if let Ok(mut w) = self.fast.write() {
            *w = Arc::clone(&fast_val);
        }
        if let Ok(mut w) = self.full.write() {
            *w = Arc::clone(&full_val);
        }
        (fast_val, full_val)
    }

    fn refresh_remote_decoration(&self, status: &SharedRemoteStatus) -> Arc<Value> {
        let seq = self.revision_seq.fetch_add(1, Ordering::Relaxed);
        let remote_json = status.to_json();
        let rev_salt = status.generation();
        if let Ok(mut w) = self.full.write() {
            let mut cloned = (**w).clone();
            decorate_guest_snapshot(&mut cloned, &remote_json, seq, rev_salt);
            *w = Arc::new(cloned);
        }
        let next_fast = if let Ok(mut w) = self.fast.write() {
            let mut cloned = (**w).clone();
            decorate_guest_snapshot(&mut cloned, &remote_json, seq, rev_salt);
            let arc = Arc::new(cloned);
            *w = Arc::clone(&arc);
            arc
        } else {
            Arc::new(json!({"remote": remote_json}))
        };
        next_fast
    }

    fn fast_snapshot(&self) -> Arc<Value> {
        self.fast
            .read()
            .map(|g| Arc::clone(&g))
            .unwrap_or_else(|_| Arc::new(Value::Null))
    }

    fn full_snapshot(&self) -> Arc<Value> {
        self.full
            .read()
            .map(|g| Arc::clone(&g))
            .unwrap_or_else(|_| Arc::new(Value::Null))
    }

    fn feedback_snapshot(&self) -> Arc<Value> {
        let fast = self.fast_snapshot();
        Arc::new(json!({
            "connected": fast["connected"],
            "deviceSessionId": fast["deviceSessionId"],
            "enabled": fast["enabled"],
            "feedbackFresh": fast["feedbackFresh"],
            "feedbackSequence": fast["feedbackSequence"],
            "txpdoValues": fast["txpdoValues"],
            "statusSummary": fast["statusSummary"],
            "remote": fast["remote"],
        }))
    }
}

fn sanitize_guest_state(mut state: Value) -> Value {
    if let Some(obj) = state.as_object_mut() {
        obj.insert("recordsDb".into(), Value::Null);
        obj.insert("sessionDir".into(), Value::Null);
        obj.insert("deviceRoot".into(), Value::Null);
        obj.insert("profilePath".into(), Value::Null);
    }
    state
}

fn decorate_guest_snapshot(state: &mut Value, remote_json: &Value, seq: u64, rev_salt: u64) {
    let Some(obj) = state.as_object_mut() else {
        return;
    };
    let orig_rev = obj.get("revision").and_then(Value::as_u64).unwrap_or(0);
    let orig_full_rev = obj.get("fullRevision").and_then(Value::as_u64).unwrap_or(1);
    obj.insert("revision".into(), json!(orig_rev.wrapping_add(seq)));
    obj.insert(
        "fullRevision".into(),
        json!(orig_full_rev ^ rev_salt.wrapping_mul(0x9E37_79B9_7F4A_7C15)),
    );
    if let Some(host_lbl) = remote_json["hostLabel"].as_str().filter(|s| !s.is_empty())
        && let Some(summary) = obj
            .get("connectionSummary")
            .and_then(Value::as_str)
            .map(str::to_owned)
        && !summary.starts_with("远程 · ")
    {
        obj.insert(
            "connectionSummary".into(),
            json!(format!("远程 · {host_lbl} · {summary}")),
        );
    }
    obj.insert("remote".into(), remote_json.clone());
}

fn extract_fast_from_state(full: &Value) -> Value {
    let Some(obj) = full.as_object() else {
        return full.clone();
    };
    let mut fast = obj.clone();
    fast.remove("sdoEntries");
    fast.remove("txpdo");
    fast.remove("rxpdo");
    fast.remove("hostCommands");
    fast.remove("connection");
    fast.remove("diagnosticProfile");
    fast.remove("modeOptions");
    Value::Object(fast)
}

pub struct GuestHandle {
    endpoint: Endpoint,
    connection: Connection,
    client_label: String,
    mirror: Arc<GuestMirror>,
    view_tx: watch::Sender<Option<Value>>,
    stop_notify: Arc<Notify>,
    alive: Arc<AtomicBool>,
    stopping: Arc<AtomicBool>,
    status: Arc<SharedRemoteStatus>,
    callbacks: Arc<dyn GuestCallbacks>,
    runtime: Arc<tokio::runtime::Runtime>,
}

impl GuestHandle {
    pub fn connect(
        runtime: Arc<tokio::runtime::Runtime>,
        status: Arc<SharedRemoteStatus>,
        callbacks: Arc<dyn GuestCallbacks>,
        raw_ticket: &str,
        client_label_opt: Option<&str>,
        local_only: bool,
    ) -> Result<Self, String> {
        let ticket = RemoteTicket::decode(raw_ticket)?;
        let addr = ticket.to_endpoint_addr()?;
        let client_label = client_label_opt
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(default_machine_label);

        status.update(|st| {
            st.role = "connecting".into();
            st.active = false;
            st.connecting = true;
            st.permission = ticket.permission;
            st.host_label = Some(ticket.host_label.clone());
            st.last_error = None;
        });
        callbacks.notify_state_changed();

        let connect_res = runtime.block_on(async {
            let endpoint = if local_only {
                Endpoint::builder(presets::Minimal)
                    .bind()
                    .await
                    .map_err(|e| format!("创建本地客机节点失败: {e}"))?
            } else {
                Endpoint::builder(presets::N0)
                    .bind()
                    .await
                    .map_err(|e| format!("初始化远程联调客机网络失败: {e}"))?
            };

            let conn = match tokio::time::timeout(
                Duration::from_secs(12),
                endpoint.connect(addr, COLLAB_ALPN),
            )
            .await
            {
                Ok(Ok(c)) => c,
                Ok(Err(e)) => {
                    let _ =
                        tokio::time::timeout(Duration::from_millis(200), endpoint.close()).await;
                    return Err(format!("无法连接远端主机 (请确认主机共享仍在开启中): {e}"));
                }
                Err(_) => {
                    let _ =
                        tokio::time::timeout(Duration::from_millis(200), endpoint.close()).await;
                    return Err("连接远端主机超时, 请检查网络或确认连接码未过期".into());
                }
            };

            let (mut sess_send, mut sess_recv) = conn
                .open_bi()
                .await
                .map_err(|e| format!("打开远程握手通道失败: {e}"))?;
            write_tag(&mut sess_send, BI_TAG_SESSION).await?;
            write_json_frame(
                &mut sess_send,
                &ClientHello {
                    version: 1,
                    token: ticket.token.clone(),
                    client_label: client_label.clone(),
                },
            )
            .await?;

            let welcome: ServerWelcome =
                tokio::time::timeout(Duration::from_secs(6), read_json_frame(&mut sess_recv))
                    .await
                    .map_err(|_| "远端主机握手响应超时".to_owned())??;

            if !welcome.ok {
                conn.close(1u32.into(), b"rejected");
                let _ = tokio::time::timeout(Duration::from_millis(200), endpoint.close()).await;
                return Err(welcome
                    .error
                    .unwrap_or_else(|| "远端主机拒绝了连接请求".into()));
            }

            Ok::<_, String>((endpoint, conn, sess_send, sess_recv, welcome))
        });

        let (endpoint, connection, sess_send, sess_recv, welcome) = match connect_res {
            Ok(tuple) => tuple,
            Err(err) => {
                status.update(|st| {
                    st.role = "off".into();
                    st.active = false;
                    st.connecting = false;
                    st.last_error = Some(err.clone());
                });
                callbacks.notify_state_changed();
                return Err(err);
            }
        };

        let (init_path, init_rtt) = inspect_connection_path(&connection);
        status.update(|st| {
            st.role = "guest".into();
            st.active = true;
            st.connecting = false;
            st.permission = welcome.permission;
            st.watchdog_enabled = welcome.watchdog_enabled;
            st.ticket = None;
            st.host_label = Some(welcome.host_label.clone());
            st.peer_count = welcome.peer_count;
            st.peers.clear();
            st.rtt_ms = init_rtt;
            st.path_kind = init_path.into();
            st.last_error = None;
            st.peer_view = None;
        });

        let initial_state = welcome.initial_full_state.unwrap_or_else(|| {
            json!({
                "tool": "rtlink",
                "connected": false,
                "revision": 1,
                "fullRevision": 1,
            })
        });
        let mirror = Arc::new(GuestMirror::new(initial_state, &status));
        callbacks.clear_local_scope();
        callbacks.publish_mirrored_fast(mirror.fast_snapshot());

        let (view_tx, view_rx) = watch::channel::<Option<Value>>(None);
        let stop_notify = Arc::new(Notify::new());
        let alive = Arc::new(AtomicBool::new(true));
        let stopping = Arc::new(AtomicBool::new(false));

        let conn_uni = connection.clone();
        let mirror_uni = Arc::clone(&mirror);
        let status_uni = Arc::clone(&status);
        let cb_uni = Arc::clone(&callbacks);
        let alive_uni = Arc::clone(&alive);
        runtime.spawn(async move {
            guest_uni_receiver_loop(conn_uni, mirror_uni, status_uni, cb_uni, alive_uni).await;
        });

        let conn_hb = connection.clone();
        let mirror_hb = Arc::clone(&mirror);
        let status_hb = Arc::clone(&status);
        let cb_hb = Arc::clone(&callbacks);
        let alive_hb = Arc::clone(&alive);
        let stopping_hb = Arc::clone(&stopping);
        let stop_notify_hb = Arc::clone(&stop_notify);
        runtime.spawn(async move {
            guest_heartbeat_loop(
                conn_hb,
                sess_send,
                sess_recv,
                view_rx,
                stop_notify_hb,
                mirror_hb,
                status_hb,
                cb_hb,
                alive_hb,
                stopping_hb,
            )
            .await;
        });

        Ok(Self {
            endpoint,
            connection,
            client_label,
            mirror,
            view_tx,
            stop_notify,
            alive,
            stopping,
            status,
            callbacks,
            runtime,
        })
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Acquire)
    }

    pub fn fast_snapshot(&self) -> Arc<Value> {
        self.mirror.fast_snapshot()
    }

    pub fn feedback_snapshot(&self) -> Arc<Value> {
        self.mirror.feedback_snapshot()
    }

    pub fn query(&self, params: &Value) -> Value {
        match params["view"].as_str().unwrap_or("full") {
            "fast" => (*self.mirror.fast_snapshot()).clone(),
            "feedback" => (*self.mirror.feedback_snapshot()).clone(),
            "capabilities" => {
                let full = self.mirror.full_snapshot();
                json!({
                    "connected": full["connected"],
                    "capabilities": full["capabilities"],
                    "deviceCapabilities": full["deviceCapabilities"],
                    "remote": full["remote"],
                })
            }
            _ => (*self.mirror.full_snapshot()).clone(),
        }
    }

    pub fn call_action(&self, action: &str, params: &Value) -> Result<Value, String> {
        if !self.is_alive() {
            return Err("远程联调会话已断开".into());
        }
        let cur_perm = self.status.permission();
        cur_perm.validate_remote_action(action)?;

        let conn = self.connection.clone();
        let req = ActionRequest {
            action: action.to_owned(),
            params: params.clone(),
            client_label: self.client_label.clone(),
        };
        let resp: ActionResponse = self.runtime.block_on(async move {
            let (mut send, mut recv) = conn
                .open_bi()
                .await
                .map_err(|e| format!("发送远端指令失败 (连接已断开): {e}"))?;
            write_tag(&mut send, BI_TAG_ACTION).await?;
            write_json_frame(&mut send, &req).await?;
            let _ = send.finish();
            tokio::time::timeout(Duration::from_secs(30), read_json_frame(&mut recv))
                .await
                .map_err(|_| "等待远端主机执行操作超时".to_owned())?
        })?;

        if !resp.ok {
            return Err(resp.error.unwrap_or_else(|| "远端主机拒绝了该操作".into()));
        }

        let mut payload = resp.payload.unwrap_or_else(|| json!({"ok": true}));
        if payload.get("sdoEntries").is_some() {
            let (fast_arc, full_arc) = self.mirror.apply_full(payload, &self.status);
            self.callbacks.publish_mirrored_fast(fast_arc);
            return Ok((*full_arc).clone());
        }
        if payload.get("state").is_some_and(Value::is_object) {
            let inner = payload["state"].take();
            if inner.get("sdoEntries").is_some() {
                let (fast_arc, full_arc) = self.mirror.apply_full(inner, &self.status);
                self.callbacks.publish_mirrored_fast(fast_arc);
                payload["state"] = (*full_arc).clone();
            } else {
                let fast_arc = self.mirror.apply_fast(inner, &self.status);
                self.callbacks.publish_mirrored_fast(Arc::clone(&fast_arc));
                payload["state"] = (*fast_arc).clone();
            }
            return Ok(payload);
        }
        if payload.get("revision").is_some() && payload.get("connected").is_some() {
            let fast_arc = self.mirror.apply_fast(payload, &self.status);
            self.callbacks.publish_mirrored_fast(Arc::clone(&fast_arc));
            return Ok((*fast_arc).clone());
        }
        Ok(payload)
    }

    pub fn sync_view(&self, view: Value) -> Result<(), String> {
        if !self.is_alive() {
            return Err("远程联调会话已断开".into());
        }
        if self.status.permission() == RemotePermission::Readonly {
            return Ok(());
        }
        if view.is_object() {
            let _ = self.view_tx.send(Some(view));
        }
        Ok(())
    }

    pub fn leave(self) {
        self.stopping.store(true, Ordering::Release);
        self.stop_notify.notify_waiters();
        self.alive.store(false, Ordering::Release);
        let conn = self.connection;
        let ep = self.endpoint;
        let _ = self.runtime.block_on(async move {
            tokio::time::sleep(Duration::from_millis(35)).await;
            conn.close(0u32.into(), b"guest left");
            let _ = tokio::time::timeout(Duration::from_millis(300), ep.close()).await;
        });
        self.status.reset_idle();
        self.callbacks.clear_local_scope();
        self.callbacks.notify_state_changed();
    }
}

async fn guest_uni_receiver_loop(
    conn: Connection,
    mirror: Arc<GuestMirror>,
    status: Arc<SharedRemoteStatus>,
    callbacks: Arc<dyn GuestCallbacks>,
    alive: Arc<AtomicBool>,
) {
    while let Ok(mut recv) = conn.accept_uni().await {
        let Ok(tag) = read_tag(&mut recv).await else {
            continue;
        };
        match tag {
            UNI_TAG_TELEMETRY => {
                let m = Arc::clone(&mirror);
                let st = Arc::clone(&status);
                let cb = Arc::clone(&callbacks);
                let al = Arc::clone(&alive);
                tokio::spawn(async move {
                    while al.load(Ordering::Acquire) {
                        let Ok(push) = read_json_frame::<TelemetryPush>(&mut recv).await else {
                            break;
                        };
                        match push {
                            TelemetryPush::Fast { state } => {
                                let fast_arc = m.apply_fast(state, &st);
                                cb.publish_mirrored_fast(fast_arc);
                            }
                            TelemetryPush::Full { state } => {
                                let (fast_arc, _) = m.apply_full(state, &st);
                                cb.publish_mirrored_fast(fast_arc);
                            }
                        }
                    }
                });
            }
            UNI_TAG_SAMPLES => {
                let cb = Arc::clone(&callbacks);
                let al = Arc::clone(&alive);
                tokio::spawn(async move {
                    while al.load(Ordering::Acquire) {
                        let Ok(raw) = read_raw_frame(&mut recv).await else {
                            break;
                        };
                        let Ok(decoded) = decode_sample_packet(&raw) else {
                            continue;
                        };
                        match decoded {
                            DecodedSamplePacket::Batch(batch) => {
                                cb.ingest_remote_samples(
                                    batch.channel_version,
                                    batch.seq,
                                    batch.channels.as_deref(),
                                    batch.stride,
                                    &batch.flat_rows,
                                );
                            }
                            DecodedSamplePacket::Control(SampleControlMsg::Action {
                                action,
                                params,
                            }) => {
                                cb.dispatch_remote_scope_action(&action, params);
                            }
                        }
                    }
                });
            }
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn guest_heartbeat_loop(
    conn: Connection,
    mut sess_send: iroh::endpoint::SendStream,
    mut sess_recv: iroh::endpoint::RecvStream,
    mut view_rx: watch::Receiver<Option<Value>>,
    stop_notify: Arc<Notify>,
    mirror: Arc<GuestMirror>,
    status: Arc<SharedRemoteStatus>,
    callbacks: Arc<dyn GuestCallbacks>,
    alive: Arc<AtomicBool>,
    stopping: Arc<AtomicBool>,
) {
    let origin = Instant::now();
    let mut ticker = tokio::time::interval(Duration::from_millis(150));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut last_pong = Instant::now();
    let mut close_reason: Option<String> = None;

    loop {
        tokio::select! {
            _ = stop_notify.notified() => {
                let _ = write_json_frame(&mut sess_send, &SessionClientMsg::Bye).await;
                let _ = sess_send.finish();
                break;
            }
            changed = view_rx.changed() => {
                if changed.is_ok() {
                    let next_view = view_rx.borrow_and_update().clone();
                    if let Some(view) = next_view
                        && !stopping.load(Ordering::Acquire)
                        && status.permission() == RemotePermission::Control
                        && write_json_frame(&mut sess_send, &SessionClientMsg::ViewSync { view })
                            .await
                            .is_err()
                    {
                        close_reason = Some("远端主机连接已关闭".into());
                        break;
                    }
                }
            }
            _ = ticker.tick() => {
                if stopping.load(Ordering::Acquire) {
                    let _ = write_json_frame(&mut sess_send, &SessionClientMsg::Bye).await;
                    let _ = sess_send.finish();
                    break;
                }
                if last_pong.elapsed() > Duration::from_millis(1400) {
                    close_reason = Some("与远端主机的连接已中断 (心跳超时)".into());
                    break;
                }
                let mono_ms = origin.elapsed().as_millis() as u64;
                if write_json_frame(
                    &mut sess_send,
                    &SessionClientMsg::Ping { client_mono_ms: mono_ms },
                )
                .await
                .is_err()
                {
                    close_reason = Some("远端主机连接已关闭".into());
                    break;
                }
            }
            incoming = read_json_frame::<SessionServerMsg>(&mut sess_recv) => {
                match incoming {
                    Ok(SessionServerMsg::Pong {
                        client_mono_ms,
                        permission,
                        watchdog_enabled,
                        peer_count,
                    }) => {
                        last_pong = Instant::now();
                        let now_ms = origin.elapsed().as_millis() as u64;
                        let measured_rtt = ((now_ms.saturating_sub(client_mono_ms) as f64) * 10.0).round() / 10.0;
                        let (path_kind, quic_rtt) = inspect_connection_path(&conn);
                        let effective_rtt = if measured_rtt > 0.0 {
                            Some(measured_rtt)
                        } else {
                            quic_rtt
                        };
                        let mut policy_changed = false;
                        let mut perm_changed = false;
                        status.update(|st| {
                            if st.role == "guest" {
                                if st.permission != permission {
                                    perm_changed = true;
                                }
                                if st.permission != permission
                                    || st.watchdog_enabled != watchdog_enabled
                                    || st.peer_count != peer_count
                                    || st.path_kind != path_kind
                                {
                                    policy_changed = true;
                                }
                                st.permission = permission;
                                st.watchdog_enabled = watchdog_enabled;
                                st.peer_count = peer_count;
                                st.path_kind = path_kind.into();
                                st.rtt_ms = effective_rtt;
                            }
                        });
                        if perm_changed {
                            let (tone, detail) = match permission {
                                RemotePermission::Readonly => {
                                    ("warning", "主机已收回控制权, 当前切换为只读观摩模式")
                                }
                                RemotePermission::Control => ("info", "主机已开启协同操控权限"),
                            };
                            status.push_event(tone, "控制权限已变更", detail);
                        }
                        if policy_changed {
                            let refreshed = mirror.refresh_remote_decoration(&status);
                            callbacks.publish_mirrored_fast(refreshed);
                        }
                    }
                    Ok(SessionServerMsg::SessionUpdate {
                        permission,
                        watchdog_enabled,
                        peer_count,
                    }) => {
                        last_pong = Instant::now();
                        let mut perm_changed = false;
                        status.update(|st| {
                            if st.role == "guest" {
                                if st.permission != permission {
                                    perm_changed = true;
                                }
                                st.permission = permission;
                                st.watchdog_enabled = watchdog_enabled;
                                st.peer_count = peer_count;
                            }
                        });
                        if perm_changed {
                            let (tone, detail) = match permission {
                                RemotePermission::Readonly => {
                                    ("warning", "主机已收回控制权, 当前切换为只读观摩模式")
                                }
                                RemotePermission::Control => ("info", "主机已开启协同操控权限"),
                            };
                            status.push_event(tone, "控制权限已变更", detail);
                        }
                        let refreshed = mirror.refresh_remote_decoration(&status);
                        callbacks.publish_mirrored_fast(refreshed);
                    }
                    Ok(SessionServerMsg::Closing { reason }) => {
                        close_reason = Some(reason);
                        break;
                    }
                    Err(_) => {
                        if !stopping.load(Ordering::Acquire) {
                            let host_stopped = matches!(
                                conn.close_reason(),
                                Some(iroh::endpoint::ConnectionError::ApplicationClosed(ref c))
                                    if c.reason.as_ref() == b"host stopped"
                            );
                            close_reason = Some(if host_stopped {
                                "主机已结束远程联调共享".into()
                            } else {
                                "远端主机已断开远程联调连接".into()
                            });
                        }
                        break;
                    }
                }
            }
        }
    }

    alive.store(false, Ordering::Release);
    if !stopping.load(Ordering::Acquire) {
        let detail = close_reason.unwrap_or_else(|| "远端主机已断开远程联调连接".into());
        status.update(|st| {
            st.role = "off".into();
            st.active = false;
            st.connecting = false;
            st.ticket = None;
            st.peer_count = 0;
            st.peers.clear();
            st.rtt_ms = None;
            st.peer_view = None;
            st.last_error = Some(detail.clone());
        });
        status.push_event("warning", "远程控制已断开", detail);
        callbacks.on_guest_disconnected();
    }
}
