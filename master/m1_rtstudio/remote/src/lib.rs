pub mod guest;
pub mod host;
pub mod protocol;
pub mod ticket;

use guest::GuestHandle;
use host::HostHandle;
use rt_shared::{
    cloud_sync::{self, normalize_collab_short_code},
    contracts::SampleChannelMeta,
    device_sn,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock, RwLock,
        atomic::{AtomicU64, Ordering},
    },
};
pub use ticket::{RemotePermission, RemoteTicket};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemotePeerSummary {
    pub id: String,
    pub label: String,
    pub rtt_ms: Option<f64>,
    pub path_kind: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteEventNotice {
    pub seq: u64,
    pub tone: String,
    pub title: String,
    pub detail: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemotePeerView {
    pub seq: u64,
    pub peer_label: String,
    pub view: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteStatusSnapshot {
    pub role: String,
    pub active: bool,
    pub connecting: bool,
    pub permission: RemotePermission,
    pub watchdog_enabled: bool,
    pub ticket: Option<String>,
    pub host_label: Option<String>,
    pub peer_count: usize,
    pub peers: Vec<RemotePeerSummary>,
    pub rtt_ms: Option<f64>,
    pub path_kind: String,
    pub relay_online: bool,
    pub direct_addrs: Vec<String>,
    pub cloud_published: bool,
    pub cloud_short_code: Option<String>,
    pub cloud_server_url: Option<String>,
    pub cloud_username: Option<String>,
    pub cloud_error: Option<String>,
    pub last_error: Option<String>,
    #[serde(default)]
    pub events: Vec<RemoteEventNotice>,
    #[serde(default)]
    pub peer_view: Option<RemotePeerView>,
}

impl Default for RemoteStatusSnapshot {
    fn default() -> Self {
        Self {
            role: "off".into(),
            active: false,
            connecting: false,
            permission: RemotePermission::Control,
            watchdog_enabled: true,
            ticket: None,
            host_label: None,
            peer_count: 0,
            peers: Vec::new(),
            rtt_ms: None,
            path_kind: "idle".into(),
            relay_online: false,
            direct_addrs: Vec::new(),
            cloud_published: false,
            cloud_short_code: None,
            cloud_server_url: None,
            cloud_username: None,
            cloud_error: None,
            last_error: None,
            events: Vec::new(),
            peer_view: None,
        }
    }
}

const MAX_REMOTE_EVENTS: usize = 8;

pub struct SharedRemoteStatus {
    inner: RwLock<RemoteStatusSnapshot>,
    generation: AtomicU64,
    next_event_seq: AtomicU64,
    next_view_seq: AtomicU64,
}

impl Default for SharedRemoteStatus {
    fn default() -> Self {
        Self {
            inner: RwLock::new(RemoteStatusSnapshot::default()),
            generation: AtomicU64::new(1),
            next_event_seq: AtomicU64::new(1),
            next_view_seq: AtomicU64::new(1),
        }
    }
}

impl SharedRemoteStatus {
    pub fn update(&self, f: impl FnOnce(&mut RemoteStatusSnapshot)) {
        if let Ok(mut w) = self.inner.write() {
            f(&mut w);
            self.generation.fetch_add(1, Ordering::AcqRel);
        }
    }

    pub fn reset_idle(&self) {
        self.update(|st| {
            let keep_perm = st.permission;
            let keep_wd = st.watchdog_enabled;
            let keep_events = std::mem::take(&mut st.events);
            *st = RemoteStatusSnapshot::default();
            st.permission = keep_perm;
            st.watchdog_enabled = keep_wd;
            st.events = keep_events;
        });
    }

    pub fn push_event(
        &self,
        tone: &str,
        title: impl Into<String>,
        detail: impl Into<String>,
    ) -> u64 {
        let seq = self.next_event_seq.fetch_add(1, Ordering::Relaxed);
        let item = RemoteEventNotice {
            seq,
            tone: tone.to_owned(),
            title: title.into(),
            detail: detail.into(),
        };
        self.update(|st| {
            st.events.push(item);
            if st.events.len() > MAX_REMOTE_EVENTS {
                let drop_n = st.events.len() - MAX_REMOTE_EVENTS;
                st.events.drain(0..drop_n);
            }
        });
        seq
    }

    pub fn set_peer_view(&self, peer_label: String, view: Value) -> u64 {
        let seq = self.next_view_seq.fetch_add(1, Ordering::Relaxed);
        self.update(|st| {
            st.peer_view = Some(RemotePeerView {
                seq,
                peer_label,
                view,
            });
        });
        seq
    }

    pub fn clear_peer_view(&self) {
        self.update(|st| {
            st.peer_view = None;
        });
    }

    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }

    pub fn permission(&self) -> RemotePermission {
        self.inner
            .read()
            .map(|g| g.permission)
            .unwrap_or(RemotePermission::Control)
    }

    pub fn is_host(&self) -> bool {
        self.inner
            .read()
            .map(|g| g.active && g.role == "host")
            .unwrap_or(false)
    }

    pub fn is_guest(&self) -> bool {
        self.inner
            .read()
            .map(|g| g.active && g.role == "guest")
            .unwrap_or(false)
    }

    pub fn snapshot(&self) -> RemoteStatusSnapshot {
        self.inner.read().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn to_json(&self) -> Value {
        serde_json::to_value(self.snapshot())
            .unwrap_or_else(|_| json!({"role": "off", "active": false}))
    }
}

pub enum SampleBroadcastItem {
    Batch {
        channel_version: u64,
        seq: u64,
        channels: Option<Arc<[SampleChannelMeta]>>,
        stride: usize,
        flat_rows: Vec<f64>,
    },
    Action {
        action: String,
        params: Value,
    },
}

pub trait HostCallbacks: Send + Sync + 'static {
    fn host_label(&self) -> Option<String>;
    fn device_summary(&self) -> String;
    fn records_db_path(&self) -> Option<PathBuf>;
    fn current_full_revision(&self) -> u64;
    fn query_full(&self) -> Option<Value>;
    fn execute_action(&self, action: &str, params: &Value) -> Result<Value, String>;
    fn watchdog_disarm(&self, reason: &str) -> bool;
    fn emergency_disable(&self, reason: &str);
    fn push_log(&self, level: &str, message: &str);
    fn notify_state_changed(&self);
}

pub trait GuestCallbacks: Send + Sync + 'static {
    fn publish_mirrored_fast(&self, fast: Arc<Value>);
    fn ingest_remote_samples(
        &self,
        channel_version: u64,
        seq: u64,
        channels: Option<&[SampleChannelMeta]>,
        stride: usize,
        flat_rows: &[f64],
    );
    fn dispatch_remote_scope_action(&self, action: &str, params: Value);
    fn clear_local_scope(&self);
    fn on_guest_disconnected(&self);
    fn notify_state_changed(&self);
}

enum ActiveRole {
    Idle,
    Host(HostHandle),
    Guest(GuestHandle),
}

fn shared_p2p_runtime() -> Result<Arc<tokio::runtime::Runtime>, String> {
    static RT: OnceLock<Arc<tokio::runtime::Runtime>> = OnceLock::new();
    if let Some(existing) = RT.get() {
        return Ok(Arc::clone(existing));
    }
    let built = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("rtlink-p2p")
        .enable_all()
        .build()
        .map(Arc::new)
        .map_err(|e| format!("启动远程联调异步运行时失败: {e}"))?;
    let _ = RT.set(Arc::clone(&built));
    Ok(RT.get().cloned().unwrap_or(built))
}

pub fn resolve_effective_db_path(explicit: Option<&Path>, fallback: Option<PathBuf>) -> PathBuf {
    if let Some(p) = explicit.filter(|p| !p.as_os_str().is_empty()) {
        return p.to_path_buf();
    }
    if let Some(p) = fallback.filter(|p| !p.as_os_str().is_empty()) {
        return p;
    }
    PathBuf::from(device_sn::DATA_DIR).join(device_sn::DB_FILE)
}

pub struct RemoteManager {
    status: Arc<SharedRemoteStatus>,
    role: Mutex<ActiveRole>,
}

impl Default for RemoteManager {
    fn default() -> Self {
        Self::new()
    }
}

impl RemoteManager {
    pub fn new() -> Self {
        Self {
            status: Arc::new(SharedRemoteStatus::default()),
            role: Mutex::new(ActiveRole::Idle),
        }
    }

    pub fn status_arc(&self) -> Arc<SharedRemoteStatus> {
        Arc::clone(&self.status)
    }

    pub fn status_json(&self) -> Value {
        self.reap_dead_guest();
        self.status.to_json()
    }

    pub fn generation(&self) -> u64 {
        self.status.generation()
    }

    pub fn is_host_active(&self) -> bool {
        self.status.is_host()
    }

    pub fn is_guest_active(&self) -> bool {
        self.reap_dead_guest();
        self.status.is_guest()
    }

    fn reap_dead_guest(&self) {
        let Ok(mut guard) = self.role.try_lock() else {
            return;
        };
        if let ActiveRole::Guest(ref g) = *guard
            && !g.is_alive()
        {
            *guard = ActiveRole::Idle;
        }
    }

    pub fn start_host(
        &self,
        callbacks: Arc<dyn HostCallbacks>,
        permission: RemotePermission,
        watchdog_enabled: bool,
        publish_cloud: bool,
        db_path_override: Option<PathBuf>,
        local_only: bool,
    ) -> Result<Value, String> {
        let rt = shared_p2p_runtime()?;
        let mut guard = self.role.lock().map_err(|_| "远程联调会话锁已损坏")?;
        match std::mem::replace(&mut *guard, ActiveRole::Idle) {
            ActiveRole::Host(old) => old.stop(),
            ActiveRole::Guest(old) => old.leave(),
            ActiveRole::Idle => {}
        }
        let host = HostHandle::start(
            rt,
            Arc::clone(&self.status),
            callbacks,
            permission,
            watchdog_enabled,
            publish_cloud,
            db_path_override,
            local_only,
        )?;
        *guard = ActiveRole::Host(host);
        Ok(self.status.to_json())
    }

    pub fn stop_host(&self) -> Result<Value, String> {
        let mut guard = self.role.lock().map_err(|_| "远程联调会话锁已损坏")?;
        if let ActiveRole::Host(host) = std::mem::replace(&mut *guard, ActiveRole::Idle) {
            host.stop();
        } else {
            self.status.reset_idle();
        }
        Ok(self.status.to_json())
    }

    pub fn stop_any(&self) -> Result<Value, String> {
        let mut guard = self.role.lock().map_err(|_| "远程联调会话锁已损坏")?;
        match std::mem::replace(&mut *guard, ActiveRole::Idle) {
            ActiveRole::Host(host) => host.stop(),
            ActiveRole::Guest(guest) => guest.leave(),
            ActiveRole::Idle => self.status.reset_idle(),
        }
        Ok(self.status.to_json())
    }

    pub fn set_host_options(
        &self,
        permission: Option<RemotePermission>,
        watchdog_enabled: Option<bool>,
    ) -> Result<Value, String> {
        let guard = self.role.lock().map_err(|_| "远程联调会话锁已损坏")?;
        if let ActiveRole::Host(ref host) = *guard {
            host.set_options(permission, watchdog_enabled);
        } else {
            self.status.update(|st| {
                if let Some(p) = permission {
                    st.permission = p;
                }
                if let Some(w) = watchdog_enabled {
                    st.watchdog_enabled = w;
                }
            });
        }
        Ok(self.status.to_json())
    }

    pub fn takeover_stop(&self) -> Result<Value, String> {
        let guard = self.role.lock().map_err(|_| "远程联调会话锁已损坏")?;
        if let ActiveRole::Host(ref host) = *guard {
            host.takeover_and_stop();
            Ok(self.status.to_json())
        } else {
            Err("当前未处于远程联调主机共享模式".into())
        }
    }

    pub fn join_guest(
        &self,
        callbacks: Arc<dyn GuestCallbacks>,
        raw_ticket_or_code: &str,
        client_label: Option<&str>,
        db_path: Option<&Path>,
        local_only: bool,
    ) -> Result<Value, String> {
        let trimmed = raw_ticket_or_code.trim();
        let resolved_ticket = if !trimmed.contains("rtlink1:")
            && let Some(short_code) = normalize_collab_short_code(trimmed)
        {
            let target_db = resolve_effective_db_path(db_path, None);
            let cfg = cloud_sync::load_config(&target_db)?;
            if !cfg.is_logged_in() {
                return Err(
                    "解析 6 位联调短码需先在数据库页面登录 RTCloud 账户, 或直接粘贴 rtlink1: 免服连接码"
                        .into(),
                );
            }
            let entry = cloud_sync::resolve_collab_session(&cfg, &short_code)?;
            entry
                .ticket
                .ok_or_else(|| "云端联调房间未返回有效的 P2P 连接码".to_owned())?
        } else {
            trimmed.to_owned()
        };

        let rt = shared_p2p_runtime()?;
        let mut guard = self.role.lock().map_err(|_| "远程联调会话锁已损坏")?;
        match std::mem::replace(&mut *guard, ActiveRole::Idle) {
            ActiveRole::Host(old) => old.stop(),
            ActiveRole::Guest(old) => old.leave(),
            ActiveRole::Idle => {}
        }
        let guest = GuestHandle::connect(
            rt,
            Arc::clone(&self.status),
            callbacks,
            &resolved_ticket,
            client_label,
            local_only,
        )?;
        let initial_full = guest.query(&json!({"view": "full"}));
        *guard = ActiveRole::Guest(guest);
        Ok(json!({
            "ok": true,
            "remote": self.status.to_json(),
            "state": initial_full,
        }))
    }

    pub fn list_cloud_sessions(&self, db_path: Option<&Path>) -> Result<Value, String> {
        let target_db = resolve_effective_db_path(db_path, None);
        if !target_db.is_file() {
            return Ok(json!({
                "loggedIn": false,
                "serverUrl": "",
                "username": "",
                "sessions": [],
            }));
        }
        let cfg = cloud_sync::load_config(&target_db)?;
        if !cfg.is_logged_in() {
            return Ok(json!({
                "loggedIn": false,
                "serverUrl": cfg.server_url,
                "username": cfg.username,
                "sessions": [],
            }));
        }
        let sessions = cloud_sync::list_collab_sessions(&cfg)?;
        Ok(json!({
            "loggedIn": true,
            "serverUrl": cfg.normalized_url(),
            "username": cfg.username,
            "displayName": cfg.display_name,
            "sessions": sessions,
        }))
    }

    pub fn leave_guest(&self) -> Result<Value, String> {
        let mut guard = self.role.lock().map_err(|_| "远程联调会话锁已损坏")?;
        if let ActiveRole::Guest(guest) = std::mem::replace(&mut *guard, ActiveRole::Idle) {
            guest.leave();
        } else {
            self.status.reset_idle();
        }
        Ok(self.status.to_json())
    }

    pub fn shutdown(&self) {
        if let Ok(mut guard) = self.role.lock() {
            match std::mem::replace(&mut *guard, ActiveRole::Idle) {
                ActiveRole::Host(h) => h.stop(),
                ActiveRole::Guest(g) => g.leave(),
                ActiveRole::Idle => {}
            }
        }
    }

    pub fn publish_host_fast(&self, fast: Arc<Value>) {
        if !self.status.is_host() {
            return;
        }
        if let Ok(guard) = self.role.try_lock()
            && let ActiveRole::Host(ref host) = *guard
        {
            host.publish_fast(fast);
        }
    }

    pub fn publish_host_samples(&self, item: SampleBroadcastItem) {
        if !self.status.is_host() {
            return;
        }
        if let Ok(guard) = self.role.try_lock()
            && let ActiveRole::Host(ref host) = *guard
        {
            host.publish_samples(item);
        }
    }

    pub fn guest_fast_snapshot(&self) -> Option<Arc<Value>> {
        if !self.status.is_guest() {
            return None;
        }
        let mut guard = self.role.lock().ok()?;
        match *guard {
            ActiveRole::Guest(ref g) if g.is_alive() => Some(g.fast_snapshot()),
            ActiveRole::Guest(_) => {
                *guard = ActiveRole::Idle;
                None
            }
            _ => None,
        }
    }

    pub fn guest_feedback_snapshot(&self) -> Option<Arc<Value>> {
        if !self.status.is_guest() {
            return None;
        }
        let mut guard = self.role.lock().ok()?;
        match *guard {
            ActiveRole::Guest(ref g) if g.is_alive() => Some(g.feedback_snapshot()),
            ActiveRole::Guest(_) => {
                *guard = ActiveRole::Idle;
                None
            }
            _ => None,
        }
    }

    pub fn guest_query(&self, params: &Value) -> Option<Value> {
        if !self.status.is_guest() {
            return None;
        }
        let mut guard = self.role.lock().ok()?;
        match *guard {
            ActiveRole::Guest(ref g) if g.is_alive() => Some(g.query(params)),
            ActiveRole::Guest(_) => {
                *guard = ActiveRole::Idle;
                None
            }
            _ => None,
        }
    }

    pub fn guest_call_action(&self, action: &str, params: &Value) -> Result<Value, String> {
        let guard = self.role.lock().map_err(|_| "远程联调会话锁已损坏")?;
        match *guard {
            ActiveRole::Guest(ref g) if g.is_alive() => g.call_action(action, params),
            _ => Err("当前未接入任何远端联调主机".into()),
        }
    }

    pub fn guest_sync_view(&self, view: Value) -> Result<Value, String> {
        let guard = self.role.lock().map_err(|_| "远程联调会话锁已损坏")?;
        match *guard {
            ActiveRole::Guest(ref g) if g.is_alive() => {
                g.sync_view(view)?;
                Ok(json!({"ok": true}))
            }
            _ => Ok(json!({"ok": false})),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticket_roundtrip_extracts_from_chat_message_and_rejects_tampering() {
        let secret = iroh_base::SecretKey::from_bytes(&[7u8; 32]);
        let addr = iroh::EndpointAddr::from_parts(
            secret.public(),
            [
                iroh_base::TransportAddr::Ip("192.168.1.50:19400".parse().unwrap()),
                iroh_base::TransportAddr::Ip("[240e:3b0:1234::8]:19400".parse().unwrap()),
            ],
        );
        let tok = ticket::generate_session_token().unwrap();
        let orig = RemoteTicket::from_endpoint(
            &addr,
            tok.clone(),
            RemotePermission::Control,
            "LAB-BENCH-A".into(),
        );
        let encoded = orig.encode().unwrap();
        assert!(encoded.starts_with("rtlink1:"));

        let chat_msg = format!("请打开上位机远程联调粘贴连接码: {encoded} 即可直连调试!");
        let decoded = RemoteTicket::decode(&chat_msg).unwrap();
        assert_eq!(decoded, orig);
        assert_eq!(decoded.token, tok);
        assert_eq!(decoded.addrs.len(), 2);

        assert!(RemoteTicket::decode("无效文本没有连接码").is_err());
        assert!(RemoteTicket::decode("rtlink1:bad_corrupted_payload!!!").is_err());
    }

    #[test]
    fn sample_packet_preserves_f64_timestamps_and_channel_metadata() {
        let channels = vec![
            SampleChannelMeta::named("iq_a", "A"),
            SampleChannelMeta::named("bus_voltage_v", "V"),
        ];
        let t0 = 86_400.123_456_7;
        let t1 = 86_400.123_556_7;
        let rows = vec![t0, 3.25, 48.5, t1, -1.5, 48.25];
        let encoded =
            protocol::encode_sample_batch_packet(5, 42, Some(&channels), 3, &rows).unwrap();
        match protocol::decode_sample_packet(&encoded).unwrap() {
            protocol::DecodedSamplePacket::Batch(batch) => {
                assert_eq!(batch.channel_version, 5);
                assert_eq!(batch.seq, 42);
                assert_eq!(batch.stride, 3);
                assert_eq!(batch.channels.as_ref().map(Vec::len), Some(2));
                assert!((batch.flat_rows[0] - t0).abs() < 1e-11);
                assert!((batch.flat_rows[3] - t1).abs() < 1e-11);
                assert!((batch.flat_rows[1] - 3.25).abs() < 1e-5);
                assert!((batch.flat_rows[5] - 48.25).abs() < 1e-5);
            }
            _ => panic!("expected sample batch"),
        }
    }
}
