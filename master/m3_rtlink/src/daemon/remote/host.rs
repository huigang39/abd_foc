use super::{
    HostCallbacks, RemotePeerSummary, SampleBroadcastItem, SharedRemoteStatus,
    protocol::{
        ActionRequest, ActionResponse, BI_TAG_ACTION, BI_TAG_SESSION, COLLAB_ALPN, ClientHello,
        SampleControlMsg, ServerWelcome, SessionClientMsg, SessionServerMsg, TelemetryPush,
        UNI_TAG_SAMPLES, UNI_TAG_TELEMETRY, encode_sample_batch_packet,
        encode_sample_control_packet, inspect_connection_path, read_json_frame, read_tag,
        write_json_frame, write_raw_frame, write_tag,
    },
    resolve_effective_db_path,
    ticket::{
        RemotePermission, RemoteTicket, default_machine_label, generate_session_token,
        is_motion_lease_action, should_audit_log_action, tokens_equal_ct,
    },
};
use iroh::{Endpoint, endpoint::Connection, endpoint::presets};
use rt_shared::{
    cloud_sync::{self, CollabPublishRequest},
    contracts::SampleChannelMeta,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Arc, Mutex, RwLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::sync::{Notify, mpsc, watch};

const MAX_REMOTE_PEERS: usize = 4;
const HEARTBEAT_TIMEOUT: Duration = Duration::from_millis(800);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostPolicy {
    pub permission: RemotePermission,
    pub watchdog_enabled: bool,
}

struct ConnectedPeer {
    endpoint_id: String,
    label: String,
    rtt_ms: Option<f64>,
    path_kind: String,
    sample_tx: mpsc::Sender<Arc<SampleBroadcastItem>>,
}

struct HostShared {
    token: String,
    host_label: String,
    db_path_override: Option<PathBuf>,
    cloud_notify: Notify,
    stop_notify: Notify,
    published_short_code: Mutex<Option<String>>,
    policy_tx: watch::Sender<HostPolicy>,
    policy_rx: watch::Receiver<HostPolicy>,
    peers: Mutex<BTreeMap<u64, ConnectedPeer>>,
    next_peer_seq: AtomicU64,
    motion_leased: AtomicBool,
    latest_channels: RwLock<Option<(u64, Arc<[SampleChannelMeta]>)>>,
    fast_tx: watch::Sender<Option<Arc<Value>>>,
    full_tx: watch::Sender<Option<Arc<Value>>>,
    last_full_rev: AtomicU64,
    stopping: AtomicBool,
    status: Arc<SharedRemoteStatus>,
    callbacks: Arc<dyn HostCallbacks>,
}

pub struct HostHandle {
    endpoint: Endpoint,
    shared: Arc<HostShared>,
    runtime: Arc<tokio::runtime::Runtime>,
}

impl HostHandle {
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        runtime: Arc<tokio::runtime::Runtime>,
        status: Arc<SharedRemoteStatus>,
        callbacks: Arc<dyn HostCallbacks>,
        permission: RemotePermission,
        watchdog_enabled: bool,
        publish_cloud: bool,
        db_path_override: Option<PathBuf>,
        local_only: bool,
    ) -> Result<Self, String> {
        let token = generate_session_token()?;
        let host_label = callbacks
            .host_label()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(default_machine_label);
        let initial_policy = HostPolicy {
            permission,
            watchdog_enabled,
        };
        let (policy_tx, policy_rx) = watch::channel(initial_policy);
        let (fast_tx, _) = watch::channel::<Option<Arc<Value>>>(None);
        let (full_tx, _) = watch::channel::<Option<Arc<Value>>>(None);

        let endpoint = runtime.block_on(async {
            let ep = if local_only {
                Endpoint::builder(presets::Minimal)
                    .alpns(vec![COLLAB_ALPN.to_vec()])
                    .bind()
                    .await
                    .map_err(|e| format!("绑定本地远程联调端口失败: {e}"))?
            } else {
                Endpoint::builder(presets::N0)
                    .alpns(vec![COLLAB_ALPN.to_vec()])
                    .bind()
                    .await
                    .map_err(|e| format!("初始化 P2P 远程联调节点失败: {e}"))?
            };
            if !local_only {
                let _ = tokio::time::timeout(Duration::from_millis(650), ep.online()).await;
            }
            Ok::<Endpoint, String>(ep)
        })?;

        let addr = endpoint.addr();
        let initial_ticket =
            RemoteTicket::from_endpoint(&addr, token.clone(), permission, host_label.clone())
                .encode()?;

        status.update(|st| {
            st.role = "host".into();
            st.active = true;
            st.connecting = false;
            st.permission = permission;
            st.watchdog_enabled = watchdog_enabled;
            st.ticket = Some(initial_ticket);
            st.host_label = Some(host_label.clone());
            st.peer_count = 0;
            st.peers.clear();
            st.rtt_ms = None;
            st.path_kind = if addr.relay_urls().next().is_some() {
                "ready".into()
            } else {
                "direct".into()
            };
            st.relay_online = addr.relay_urls().next().is_some();
            st.direct_addrs = addr.ip_addrs().map(ToString::to_string).collect();
            st.cloud_published = false;
            st.cloud_short_code = None;
            st.cloud_server_url = None;
            st.cloud_username = None;
            st.cloud_error = None;
            st.last_error = None;
            st.peer_view = None;
        });

        let shared = Arc::new(HostShared {
            token,
            host_label,
            db_path_override,
            cloud_notify: Notify::new(),
            stop_notify: Notify::new(),
            published_short_code: Mutex::new(None),
            policy_tx,
            policy_rx,
            peers: Mutex::new(BTreeMap::new()),
            next_peer_seq: AtomicU64::new(1),
            motion_leased: AtomicBool::new(false),
            latest_channels: RwLock::new(None),
            fast_tx,
            full_tx,
            last_full_rev: AtomicU64::new(0),
            stopping: AtomicBool::new(false),
            status,
            callbacks,
        });

        if !local_only {
            let ep_online = endpoint.clone();
            let shared_online = Arc::clone(&shared);
            runtime.spawn(async move {
                if tokio::time::timeout(Duration::from_secs(12), ep_online.online())
                    .await
                    .is_ok()
                {
                    refresh_host_ticket(&ep_online, &shared_online);
                    shared_online.cloud_notify.notify_one();
                }
            });
        }

        if publish_cloud {
            sync_cloud_lobby_once(&shared);
            let shared_cloud = Arc::clone(&shared);
            runtime.spawn(async move {
                cloud_lobby_heartbeat_loop(shared_cloud).await;
            });
        }

        let ep_accept = endpoint.clone();
        let shared_accept = Arc::clone(&shared);
        runtime.spawn(async move {
            accept_loop(ep_accept, shared_accept).await;
        });

        let shared_full_poll = Arc::clone(&shared);
        runtime.spawn(async move {
            full_snapshot_loop(shared_full_poll).await;
        });

        shared
            .callbacks
            .push_log("info", "已开启远程联调共享, 等待远端通过连接码接入");

        Ok(Self {
            endpoint,
            shared,
            runtime,
        })
    }

    pub fn set_options(
        &self,
        permission: Option<RemotePermission>,
        watchdog_enabled: Option<bool>,
    ) {
        let mut cur = *self.shared.policy_tx.borrow();
        if let Some(p) = permission {
            cur.permission = p;
        }
        if let Some(w) = watchdog_enabled {
            cur.watchdog_enabled = w;
        }
        let _ = self.shared.policy_tx.send(cur);
        if cur.permission == RemotePermission::Readonly {
            self.shared.motion_leased.store(false, Ordering::Release);
            self.shared.status.clear_peer_view();
        }
        refresh_host_ticket(&self.endpoint, &self.shared);
        self.shared.cloud_notify.notify_one();
    }

    pub fn takeover_and_stop(&self) {
        self.set_options(Some(RemotePermission::Readonly), None);
        self.shared
            .callbacks
            .emergency_disable("现场主机已一键收回控制权, 切换为只读观摩并执行电机安全失能");
    }

    pub fn publish_fast(&self, fast: Arc<Value>) {
        if self
            .shared
            .peers
            .lock()
            .map(|g| g.is_empty())
            .unwrap_or(true)
        {
            return;
        }
        let _ = self.shared.fast_tx.send(Some(fast));
    }

    pub fn publish_samples(&self, item: SampleBroadcastItem) {
        if let SampleBroadcastItem::Batch {
            channel_version,
            channels: Some(ref ch),
            ..
        } = item
            && let Ok(mut w) = self.shared.latest_channels.write()
        {
            *w = Some((channel_version, Arc::clone(ch)));
        }
        let senders: Vec<mpsc::Sender<Arc<SampleBroadcastItem>>> = self
            .shared
            .peers
            .lock()
            .map(|g| g.values().map(|p| p.sample_tx.clone()).collect())
            .unwrap_or_default();
        if senders.is_empty() {
            return;
        }
        let arc_item = Arc::new(item);
        for tx in senders {
            let _ = tx.try_send(Arc::clone(&arc_item));
        }
    }

    pub fn stop(self) {
        self.shared.stopping.store(true, Ordering::Release);
        self.shared.stop_notify.notify_waiters();
        self.shared.cloud_notify.notify_waiters();
        unpublish_cloud_lobby_once(&self.shared);
        let ep = self.endpoint;
        let has_peers = self
            .shared
            .peers
            .lock()
            .map(|g| !g.is_empty())
            .unwrap_or(false);
        let _ = self.runtime.block_on(async move {
            if has_peers {
                tokio::time::sleep(Duration::from_millis(80)).await;
            }
            let _ = tokio::time::timeout(Duration::from_millis(400), ep.close()).await;
        });
        self.shared.status.reset_idle();
        self.shared.callbacks.push_log("info", "已关闭远程联调共享");
    }
}

fn sync_cloud_lobby_once(shared: &HostShared) {
    if shared.stopping.load(Ordering::Acquire) {
        return;
    }
    let db_path = resolve_effective_db_path(
        shared.db_path_override.as_deref(),
        shared.callbacks.records_db_path(),
    );
    if !db_path.is_file() {
        return;
    }
    let Ok(cfg) = cloud_sync::load_config(&db_path) else {
        return;
    };
    if !cfg.is_logged_in() {
        return;
    }
    let snap = shared.status.snapshot();
    let Some(ticket) = snap.ticket else {
        return;
    };
    let mid = cloud_sync::open_rw(&db_path)
        .and_then(|conn| cloud_sync::machine_id(&conn))
        .unwrap_or_else(|_| shared.host_label.clone());
    let prev_code = shared
        .published_short_code
        .lock()
        .ok()
        .and_then(|g| g.clone());
    let req = CollabPublishRequest {
        short_code: prev_code,
        ticket,
        host_label: shared.host_label.clone(),
        device_summary: shared.callbacks.device_summary(),
        permission: snap.permission.as_str().to_owned(),
        peer_count: snap.peer_count,
        machine_id: mid,
    };
    match cloud_sync::publish_collab_session(&cfg, &req) {
        Ok(entry) => {
            if let Ok(mut guard) = shared.published_short_code.lock() {
                *guard = Some(entry.short_code.clone());
            }
            shared.status.update(|st| {
                if st.role == "host" {
                    st.cloud_published = true;
                    st.cloud_short_code = Some(entry.display_code);
                    st.cloud_server_url = Some(cfg.normalized_url());
                    st.cloud_username = Some(cfg.username.clone());
                    st.cloud_error = None;
                }
            });
            shared.callbacks.notify_state_changed();
        }
        Err(err) => {
            shared.status.update(|st| {
                if st.role == "host" {
                    st.cloud_published = false;
                    st.cloud_error = Some(err);
                }
            });
            shared.callbacks.notify_state_changed();
        }
    }
}

fn unpublish_cloud_lobby_once(shared: &HostShared) {
    let Some(code) = shared
        .published_short_code
        .lock()
        .ok()
        .and_then(|mut g| g.take())
    else {
        return;
    };
    let db_path = resolve_effective_db_path(
        shared.db_path_override.as_deref(),
        shared.callbacks.records_db_path(),
    );
    if !db_path.is_file() {
        return;
    }
    if let Ok(cfg) = cloud_sync::load_config(&db_path)
        && cfg.is_logged_in()
    {
        let _ = cloud_sync::unpublish_collab_session(&cfg, &code);
    }
}

async fn cloud_lobby_heartbeat_loop(shared: Arc<HostShared>) {
    let mut ticker = tokio::time::interval(Duration::from_secs(25));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    ticker.tick().await;
    loop {
        tokio::select! {
            _ = ticker.tick() => {}
            _ = shared.cloud_notify.notified() => {}
        }
        if shared.stopping.load(Ordering::Acquire) {
            return;
        }
        let s = Arc::clone(&shared);
        let _ = tokio::task::spawn_blocking(move || sync_cloud_lobby_once(&s)).await;
    }
}

fn refresh_host_ticket(endpoint: &Endpoint, shared: &HostShared) {
    if shared.stopping.load(Ordering::Acquire) {
        return;
    }
    let policy = *shared.policy_tx.borrow();
    let addr = endpoint.addr();
    let ticket = RemoteTicket::from_endpoint(
        &addr,
        shared.token.clone(),
        policy.permission,
        shared.host_label.clone(),
    )
    .encode()
    .ok();
    let relay_online = addr.relay_urls().next().is_some();
    let direct_addrs: Vec<String> = addr.ip_addrs().map(ToString::to_string).collect();
    shared.status.update(|st| {
        if st.role == "host" {
            st.permission = policy.permission;
            st.watchdog_enabled = policy.watchdog_enabled;
            if let Some(t) = ticket {
                st.ticket = Some(t);
            }
            st.relay_online = relay_online;
            st.direct_addrs = direct_addrs;
        }
    });
    shared.callbacks.notify_state_changed();
}

fn sync_peers_to_status(shared: &HostShared) {
    let summaries: Vec<RemotePeerSummary> = shared
        .peers
        .lock()
        .map(|g| {
            g.values()
                .map(|p| RemotePeerSummary {
                    id: p.endpoint_id.chars().take(10).collect(),
                    label: p.label.clone(),
                    rtt_ms: p.rtt_ms,
                    path_kind: p.path_kind.clone(),
                })
                .collect()
        })
        .unwrap_or_default();
    let best_rtt = summaries.iter().filter_map(|p| p.rtt_ms).reduce(f64::min);
    let primary_path = summaries
        .first()
        .map(|p| p.path_kind.clone())
        .unwrap_or_else(|| "ready".into());
    shared.status.update(|st| {
        if st.role == "host" {
            st.peer_count = summaries.len();
            st.rtt_ms = best_rtt;
            st.path_kind = primary_path;
            st.peers = summaries;
        }
    });
    shared.callbacks.notify_state_changed();
    shared.cloud_notify.notify_one();
}

async fn full_snapshot_loop(shared: Arc<HostShared>) {
    let mut interval = tokio::time::interval(Duration::from_millis(90));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        interval.tick().await;
        if shared.stopping.load(Ordering::Acquire) {
            return;
        }
        let has_peers = shared.peers.lock().map(|g| !g.is_empty()).unwrap_or(false);
        if !has_peers {
            continue;
        }
        let current_rev = shared.callbacks.current_full_revision();
        let prev_rev = shared.last_full_rev.load(Ordering::Acquire);
        if current_rev == 0 || current_rev == prev_rev {
            continue;
        }
        let cb = Arc::clone(&shared.callbacks);
        let built = tokio::task::spawn_blocking(move || cb.query_full())
            .await
            .ok()
            .flatten();
        if let Some(full) = built {
            let rev = full["fullRevision"].as_u64().unwrap_or(current_rev);
            shared.last_full_rev.store(rev, Ordering::Release);
            let _ = shared.full_tx.send(Some(Arc::new(full)));
        }
    }
}

async fn accept_loop(endpoint: Endpoint, shared: Arc<HostShared>) {
    while let Some(incoming) = endpoint.accept().await {
        if shared.stopping.load(Ordering::Acquire) {
            break;
        }
        let Ok(accepting) = incoming.accept() else {
            continue;
        };
        let peer_shared = Arc::clone(&shared);
        tokio::spawn(async move {
            if let Ok(conn) = accepting.await {
                handle_peer_connection(conn, peer_shared).await;
            }
        });
    }
}

async fn handle_peer_connection(conn: Connection, shared: Arc<HostShared>) {
    let Ok((mut sess_send, mut sess_recv)) =
        tokio::time::timeout(Duration::from_secs(5), conn.accept_bi())
            .await
            .ok()
            .and_then(Result::ok)
            .ok_or(())
    else {
        conn.close(1u32.into(), b"handshake timeout");
        return;
    };

    if read_tag(&mut sess_recv).await.ok() != Some(BI_TAG_SESSION) {
        conn.close(2u32.into(), b"invalid session stream");
        return;
    }
    let Ok(hello) = read_json_frame::<ClientHello>(&mut sess_recv).await else {
        conn.close(3u32.into(), b"invalid client hello");
        return;
    };

    if hello.version != 1 || !tokens_equal_ct(hello.token.trim(), &shared.token) {
        let _ = write_json_frame(
            &mut sess_send,
            &ServerWelcome {
                ok: false,
                error: Some("连接码已过期或会话密钥不匹配, 请向主机索取最新连接码".into()),
                host_label: shared.host_label.clone(),
                permission: RemotePermission::Readonly,
                watchdog_enabled: true,
                peer_count: 0,
                initial_full_state: None,
            },
        )
        .await;
        let _ = sess_send.finish();
        tokio::time::sleep(Duration::from_millis(60)).await;
        conn.close(4u32.into(), b"unauthorized");
        return;
    }

    let peer_label = {
        let trimmed = hello.client_label.trim();
        if trimmed.is_empty() {
            "远端协作者".to_owned()
        } else {
            trimmed.chars().take(48).collect()
        }
    };
    let remote_id_str = conn.remote_id().to_string();
    let (sample_tx, sample_rx) = mpsc::channel::<Arc<SampleBroadcastItem>>(16);
    let peer_seq = shared.next_peer_seq.fetch_add(1, Ordering::Relaxed);
    let (init_path_kind, init_rtt) = inspect_connection_path(&conn);

    let accepted_count = {
        let Ok(mut guard) = shared.peers.lock() else {
            return;
        };
        if guard.len() >= MAX_REMOTE_PEERS {
            None
        } else {
            guard.insert(
                peer_seq,
                ConnectedPeer {
                    endpoint_id: remote_id_str.clone(),
                    label: peer_label.clone(),
                    rtt_ms: init_rtt,
                    path_kind: init_path_kind.to_owned(),
                    sample_tx,
                },
            );
            Some(guard.len())
        }
    };

    let Some(peer_count) = accepted_count else {
        let _ = write_json_frame(
            &mut sess_send,
            &ServerWelcome {
                ok: false,
                error: Some(format!("主机同时接入人数已达上限 ({MAX_REMOTE_PEERS})")),
                host_label: shared.host_label.clone(),
                permission: RemotePermission::Readonly,
                watchdog_enabled: true,
                peer_count: MAX_REMOTE_PEERS,
                initial_full_state: None,
            },
        )
        .await;
        let _ = sess_send.finish();
        tokio::time::sleep(Duration::from_millis(60)).await;
        conn.close(5u32.into(), b"room full");
        return;
    };

    sync_peers_to_status(&shared);

    let cb_init = Arc::clone(&shared.callbacks);
    let initial_full = tokio::task::spawn_blocking(move || cb_init.query_full())
        .await
        .ok()
        .flatten();
    if let Some(ref full) = initial_full
        && let Some(rev) = full["fullRevision"].as_u64()
    {
        shared.last_full_rev.store(rev, Ordering::Release);
    }

    let policy = *shared.policy_tx.borrow();
    if write_json_frame(
        &mut sess_send,
        &ServerWelcome {
            ok: true,
            error: None,
            host_label: shared.host_label.clone(),
            permission: policy.permission,
            watchdog_enabled: policy.watchdog_enabled,
            peer_count,
            initial_full_state: initial_full,
        },
    )
    .await
    .is_err()
    {
        remove_peer(&shared, peer_seq, false, &peer_label);
        return;
    }

    shared.callbacks.push_log(
        "info",
        &format!(
            "[远程联调] 远端上位机 \"{peer_label}\" 已接入 (权限: {})",
            policy.permission.label()
        ),
    );
    shared.status.push_event(
        "info",
        "远端控制方已连接",
        format!("\"{peer_label}\" 已接入 ({})", policy.permission.label()),
    );
    shared.callbacks.notify_state_changed();

    let conn_telem = conn.clone();
    let shared_telem = Arc::clone(&shared);
    let telem_task = tokio::spawn(async move {
        run_peer_telemetry_sender(conn_telem, shared_telem).await;
    });

    let conn_samples = conn.clone();
    let shared_samples = Arc::clone(&shared);
    let sample_task = tokio::spawn(async move {
        run_peer_sample_sender(conn_samples, shared_samples, sample_rx).await;
    });

    let conn_rpc = conn.clone();
    let shared_rpc = Arc::clone(&shared);
    let rpc_label = peer_label.clone();
    let rpc_task = tokio::spawn(async move {
        run_peer_action_loop(conn_rpc, shared_rpc, rpc_label).await;
    });

    let mut graceful_bye = false;
    let mut policy_rx = shared.policy_rx.clone();
    loop {
        tokio::select! {
            _ = shared.stop_notify.notified() => {
                let _ = write_json_frame(
                    &mut sess_send,
                    &SessionServerMsg::Closing {
                        reason: "主机已结束远程联调共享".into(),
                    },
                )
                .await;
                let _ = sess_send.finish();
                break;
            }
            changed = policy_rx.changed() => {
                if changed.is_err() || shared.stopping.load(Ordering::Acquire) {
                    let _ = write_json_frame(
                        &mut sess_send,
                        &SessionServerMsg::Closing {
                            reason: "主机已结束远程联调共享".into(),
                        },
                    )
                    .await;
                    let _ = sess_send.finish();
                    break;
                }
                let next_p = *policy_rx.borrow();
                let count = shared.peers.lock().map(|g| g.len()).unwrap_or(1);
                if write_json_frame(
                    &mut sess_send,
                    &SessionServerMsg::SessionUpdate {
                        permission: next_p.permission,
                        watchdog_enabled: next_p.watchdog_enabled,
                        peer_count: count,
                    },
                )
                .await
                .is_err()
                {
                    break;
                }
            }
            msg_res = tokio::time::timeout(HEARTBEAT_TIMEOUT, read_json_frame::<SessionClientMsg>(&mut sess_recv)) => {
                match msg_res {
                    Ok(Ok(SessionClientMsg::Ping { client_mono_ms })) => {
                        let (path_kind, rtt_ms) = inspect_connection_path(&conn);
                        let mut changed = false;
                        if let Ok(mut guard) = shared.peers.lock()
                            && let Some(entry) = guard.get_mut(&peer_seq)
                            && (entry.path_kind != path_kind || entry.rtt_ms != rtt_ms)
                        {
                            entry.path_kind = path_kind.to_owned();
                            entry.rtt_ms = rtt_ms;
                            changed = true;
                        }
                        if changed {
                            sync_peers_to_status(&shared);
                        }
                        let cur_p = *shared.policy_tx.borrow();
                        let count = shared.peers.lock().map(|g| g.len()).unwrap_or(1);
                        if write_json_frame(
                            &mut sess_send,
                            &SessionServerMsg::Pong {
                                client_mono_ms,
                                permission: cur_p.permission,
                                watchdog_enabled: cur_p.watchdog_enabled,
                                peer_count: count,
                            },
                        )
                        .await
                        .is_err()
                        {
                            break;
                        }
                    }
                    Ok(Ok(SessionClientMsg::ViewSync { view })) => {
                        let cur_p = *shared.policy_tx.borrow();
                        if cur_p.permission == RemotePermission::Control && view.is_object() {
                            shared.status.set_peer_view(peer_label.clone(), view);
                            shared.callbacks.notify_state_changed();
                        }
                    }
                    Ok(Ok(SessionClientMsg::Bye)) => {
                        graceful_bye = true;
                        break;
                    }
                    _ => {
                        if matches!(
                            conn.close_reason(),
                            Some(iroh::endpoint::ConnectionError::ApplicationClosed(ref c))
                                if c.error_code == 0u32.into()
                        ) {
                            graceful_bye = true;
                        }
                        break;
                    }
                }
            }
        }
    }

    telem_task.abort();
    sample_task.abort();
    rpc_task.abort();
    if shared.stopping.load(Ordering::Acquire) {
        tokio::time::sleep(Duration::from_millis(40)).await;
        conn.close(0u32.into(), b"host stopped");
    } else {
        conn.close(0u32.into(), b"session ended");
    }
    remove_peer(&shared, peer_seq, !graceful_bye, &peer_label);
}

fn remove_peer(shared: &HostShared, peer_seq: u64, unexpected_drop: bool, peer_label: &str) {
    let remaining = {
        let Ok(mut guard) = shared.peers.lock() else {
            return;
        };
        guard.remove(&peer_seq);
        guard.len()
    };
    sync_peers_to_status(shared);
    if shared.stopping.load(Ordering::Acquire) {
        return;
    }
    let policy = *shared.policy_tx.borrow();
    let leased = shared.motion_leased.load(Ordering::Acquire);
    if remaining == 0 {
        shared.motion_leased.store(false, Ordering::Release);
        shared.status.clear_peer_view();
    }
    let mut disarmed = false;
    if policy.watchdog_enabled && (unexpected_drop || leased) && remaining == 0 {
        disarmed = shared.callbacks.watchdog_disarm(&format!(
            "[远程联调] 远端 \"{peer_label}\" 连接中断, 安全看门狗已自动检查并执行失能保护"
        ));
    } else {
        shared.callbacks.push_log(
            "info",
            &format!("[远程联调] 远端上位机 \"{peer_label}\" 已断开连接"),
        );
    }
    let title = if unexpected_drop {
        "远端连接中断"
    } else {
        "远端已断开连接"
    };
    let detail = if disarmed {
        format!("\"{peer_label}\" 已离线, 断线失能保护已自动使电机失能")
    } else if unexpected_drop {
        format!("\"{peer_label}\" 与本机的连接已中断")
    } else {
        format!("\"{peer_label}\" 已退出远程控制")
    };
    shared.status.push_event("warning", title, detail);
    shared.callbacks.notify_state_changed();
}

async fn run_peer_telemetry_sender(conn: Connection, shared: Arc<HostShared>) {
    let Ok(mut send) = conn.open_uni().await else {
        return;
    };
    if write_tag(&mut send, UNI_TAG_TELEMETRY).await.is_err() {
        return;
    }
    let mut fast_rx = shared.fast_tx.subscribe();
    let mut full_rx = shared.full_tx.subscribe();
    loop {
        tokio::select! {
            res = full_rx.changed() => {
                if res.is_err() {
                    break;
                }
                let next = full_rx.borrow_and_update().clone();
                if let Some(full_val) = next {
                    let msg = TelemetryPush::Full { state: (*full_val).clone() };
                    if write_json_frame(&mut send, &msg).await.is_err() {
                        break;
                    }
                }
            }
            res = fast_rx.changed() => {
                if res.is_err() {
                    break;
                }
                let next = fast_rx.borrow_and_update().clone();
                if let Some(fast_val) = next {
                    let msg = TelemetryPush::Fast { state: (*fast_val).clone() };
                    if write_json_frame(&mut send, &msg).await.is_err() {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(22)).await;
                }
            }
        }
    }
}

async fn run_peer_sample_sender(
    conn: Connection,
    shared: Arc<HostShared>,
    mut rx: mpsc::Receiver<Arc<SampleBroadcastItem>>,
) {
    let Ok(mut send) = conn.open_uni().await else {
        return;
    };
    if write_tag(&mut send, UNI_TAG_SAMPLES).await.is_err() {
        return;
    }
    let mut sent_channel_version: Option<u64> = None;
    while let Some(item) = rx.recv().await {
        match item.as_ref() {
            SampleBroadcastItem::Batch {
                channel_version,
                seq,
                channels,
                stride,
                flat_rows,
            } => {
                let need_meta = sent_channel_version != Some(*channel_version);
                let meta_owned: Option<Arc<[SampleChannelMeta]>> = if need_meta {
                    channels.clone().or_else(|| {
                        shared.latest_channels.read().ok().and_then(|g| {
                            g.as_ref()
                                .filter(|(v, _)| *v == *channel_version)
                                .map(|(_, m)| Arc::clone(m))
                        })
                    })
                } else {
                    None
                };
                let Ok(packet) = encode_sample_batch_packet(
                    *channel_version,
                    *seq,
                    meta_owned.as_deref(),
                    *stride,
                    flat_rows,
                ) else {
                    continue;
                };
                if write_raw_frame(&mut send, &packet, true).await.is_err() {
                    break;
                }
                if meta_owned.is_some() || channels.is_none() {
                    sent_channel_version = Some(*channel_version);
                }
            }
            SampleBroadcastItem::Action { action, params } => {
                let ctrl = SampleControlMsg::Action {
                    action: action.clone(),
                    params: params.clone(),
                };
                let Ok(packet) = encode_sample_control_packet(&ctrl) else {
                    continue;
                };
                if write_raw_frame(&mut send, &packet, false).await.is_err() {
                    break;
                }
            }
        }
    }
}

async fn run_peer_action_loop(conn: Connection, shared: Arc<HostShared>, peer_label: String) {
    while let Ok((mut send, mut recv)) = conn.accept_bi().await {
        let shared_call = Arc::clone(&shared);
        let label = peer_label.clone();
        tokio::spawn(async move {
            if read_tag(&mut recv).await.ok() != Some(BI_TAG_ACTION) {
                return;
            }
            let Ok(req) = read_json_frame::<ActionRequest>(&mut recv).await else {
                return;
            };
            let policy = *shared_call.policy_tx.borrow();
            let resp = match policy.permission.validate_remote_action(&req.action) {
                Err(reason) => ActionResponse {
                    ok: false,
                    payload: None,
                    error: Some(reason),
                },
                Ok(()) => {
                    if is_motion_lease_action(&req.action) {
                        shared_call.motion_leased.store(true, Ordering::Release);
                    }
                    let actor = if req.client_label.trim().is_empty() {
                        label
                    } else {
                        req.client_label.trim().to_owned()
                    };
                    if should_audit_log_action(&req.action) {
                        shared_call
                            .callbacks
                            .push_log("info", &format!("[远程联调 · {actor}] 执行 {}", req.action));
                    }
                    let cb = Arc::clone(&shared_call.callbacks);
                    let act = req.action.clone();
                    let prm = req.params.clone();
                    let exec_res =
                        tokio::task::spawn_blocking(move || cb.execute_action(&act, &prm)).await;
                    match exec_res {
                        Ok(Ok(val)) => ActionResponse {
                            ok: true,
                            payload: Some(val),
                            error: None,
                        },
                        Ok(Err(err)) => ActionResponse {
                            ok: false,
                            payload: None,
                            error: Some(err),
                        },
                        Err(join_err) => ActionResponse {
                            ok: false,
                            payload: None,
                            error: Some(format!("主机执行动作异常: {join_err}")),
                        },
                    }
                }
            };
            let _ = write_json_frame(&mut send, &resp).await;
            let _ = send.finish();
            let _ = json!({});
        });
    }
}
