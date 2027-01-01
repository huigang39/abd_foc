use super::*;
use rt_shared::contracts::SampleChannelMeta;
use rt_shared::shm::{SampleSink, ShmCommandClient, ShmCommandServer, ShmTelemetryWriter};
use std::sync::{
    Condvar, RwLock, Weak,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

pub fn daemon_shm_file() -> PathBuf {
    let dir = std::env::temp_dir().join("rtlink").join("sessions");
    let _ = fs::create_dir_all(&dir);
    dir.join("rtlink-daemon.shm")
}

#[derive(Clone, Default)]
pub struct LinkEngineOptions {
    pub profile_path: Option<PathBuf>,
    pub scope_shm_path: Option<PathBuf>,
    pub virtual_mode: bool,
    pub ephemeral_prefs: bool,
    pub prefs_path_override: Option<PathBuf>,
    pub command_shm_path: Option<PathBuf>,
    pub telemetry_shm_path: Option<PathBuf>,
}

struct TickWake {
    generation: Mutex<u64>,
    cond: Condvar,
}

impl TickWake {
    fn new() -> Self {
        Self {
            generation: Mutex::new(0),
            cond: Condvar::new(),
        }
    }

    fn notify(&self) {
        if let Ok(mut guard) = self.generation.lock() {
            *guard = guard.wrapping_add(1);
            self.cond.notify_one();
        }
    }

    fn current(&self) -> u64 {
        self.generation.lock().map(|g| *g).unwrap_or(0)
    }

    fn wait_idle(&self, seen: &mut u64, timeout: Duration) -> bool {
        let Ok(guard) = self.generation.lock() else {
            thread::sleep(timeout);
            return false;
        };
        if *guard != *seen {
            *seen = *guard;
            return true;
        }
        let (guard, _) = match self.cond.wait_timeout(guard, timeout) {
            Ok(res) => res,
            Err(poisoned) => poisoned.into_inner(),
        };
        if *guard != *seen {
            *seen = *guard;
            true
        } else {
            false
        }
    }
}

#[derive(Default)]
struct CachedView {
    revision: u64,
    feedback_seq: u64,
    captured_at: Option<Instant>,
    payload: Arc<Value>,
}

struct LiveQueryCache {
    latest_revision: AtomicU64,
    latest_feedback_seq: AtomicU64,
    published_remote_gen: AtomicU64,
    live_activity: AtomicBool,
    fast: RwLock<CachedView>,
    feedback: RwLock<CachedView>,
    shm_telemetry: Mutex<Option<ShmTelemetryWriter>>,
}

struct PendingTickPublish {
    rev: u64,
    fb_seq: u64,
    now: Instant,
    fast: Option<Value>,
    feedback: Option<Value>,
}

impl LiveQueryCache {
    fn new(rev: u64, shm_telemetry: Option<ShmTelemetryWriter>) -> Self {
        Self {
            latest_revision: AtomicU64::new(rev),
            latest_feedback_seq: AtomicU64::new(0),
            published_remote_gen: AtomicU64::new(0),
            live_activity: AtomicBool::new(false),
            fast: RwLock::new(CachedView::default()),
            feedback: RwLock::new(CachedView::default()),
            shm_telemetry: Mutex::new(shm_telemetry),
        }
    }

    fn telemetry_path(&self) -> Option<PathBuf> {
        self.shm_telemetry
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|w| w.path().to_path_buf()))
    }

    fn close_shm(&self) {
        if let Ok(mut guard) = self.shm_telemetry.lock() {
            let _ = guard.take();
        }
    }

    fn publish_shm_fast(&self, rev: u64, fb_seq: u64, val: &Value) {
        let Ok(bytes) = serde_json::to_vec(val) else {
            return;
        };
        let full_rev = val["fullRevision"].as_u64().unwrap_or(0);
        let Ok(mut guard) = self.shm_telemetry.try_lock() else {
            return;
        };
        let Some(writer) = guard.as_mut() else {
            return;
        };
        let _ = writer.publish(rev, full_rev, fb_seq, &bytes);
    }

    fn touch_shm_heartbeat(&self) {
        if let Ok(guard) = self.shm_telemetry.try_lock()
            && let Some(writer) = guard.as_ref()
        {
            writer.touch_heartbeat();
        }
    }

    fn mark_state_versions(&self, rev: u64, fb_seq: u64) {
        self.latest_revision.store(rev, Ordering::Release);
        self.latest_feedback_seq.store(fb_seq, Ordering::Release);
    }

    fn needs_publish(&self, rev: u64, fb_seq: u64, now: Instant, live_activity: bool) -> bool {
        let need_fast = self.fast.read().ok().is_none_or(|c| {
            c.revision != rev
                || c.feedback_seq != fb_seq
                || c.captured_at.is_none_or(|t| {
                    live_activity && now.saturating_duration_since(t) >= Duration::from_millis(12)
                })
        });
        if need_fast {
            return true;
        }
        self.feedback.read().ok().is_none_or(|c| {
            c.revision != rev
                || c.feedback_seq != fb_seq
                || c.captured_at.is_none_or(|t| {
                    live_activity && now.saturating_duration_since(t) >= Duration::from_millis(6)
                })
        })
    }

    fn snapshot_for_tick(
        &self,
        state: &RtlinkDaemonState,
        now: Instant,
        live_activity: bool,
    ) -> PendingTickPublish {
        let rev = state.revision;
        let fb_seq = state.motion_feedback.generation;
        self.mark_state_versions(rev, fb_seq);
        let need_fast = self.fast.read().ok().is_none_or(|c| {
            c.revision != rev
                || c.feedback_seq != fb_seq
                || c.captured_at.is_none_or(|t| {
                    live_activity && now.saturating_duration_since(t) >= Duration::from_millis(12)
                })
        });
        let need_fb = self.feedback.read().ok().is_none_or(|c| {
            c.revision != rev
                || c.feedback_seq != fb_seq
                || c.captured_at.is_none_or(|t| {
                    live_activity && now.saturating_duration_since(t) >= Duration::from_millis(6)
                })
        });
        PendingTickPublish {
            rev,
            fb_seq,
            now,
            fast: need_fast.then(|| state.build_fast_state()),
            feedback: need_fb.then(|| state.build_feedback_state()),
        }
    }

    fn commit_tick_publish(&self, pending: PendingTickPublish) -> Option<Arc<Value>> {
        let mut published_fast = None;
        if let Some(fast_val) = pending.fast {
            let arc_val = Arc::new(fast_val);
            self.publish_shm_fast(pending.rev, pending.fb_seq, &arc_val);
            if let Ok(mut w) = self.fast.write() {
                w.revision = pending.rev;
                w.feedback_seq = pending.fb_seq;
                w.captured_at = Some(pending.now);
                w.payload = Arc::clone(&arc_val);
            }
            published_fast = Some(arc_val);
        } else {
            self.touch_shm_heartbeat();
        }
        if let Some(fb_val) = pending.feedback {
            let arc_val = Arc::new(fb_val);
            if let Ok(mut w) = self.feedback.write() {
                w.revision = pending.rev;
                w.feedback_seq = pending.fb_seq;
                w.captured_at = Some(pending.now);
                w.payload = arc_val;
            }
        }
        published_fast
    }

    fn try_read_fast(&self, remote_gen: u64) -> Option<Arc<Value>> {
        if self.published_remote_gen.load(Ordering::Acquire) != remote_gen {
            return None;
        }
        let rev = self.latest_revision.load(Ordering::Acquire);
        let guard = self.fast.read().ok()?;
        let at = guard.captured_at?;
        if guard.revision == rev && at.elapsed() < Duration::from_millis(14) {
            Some(Arc::clone(&guard.payload))
        } else {
            None
        }
    }

    fn try_read_feedback(&self) -> Option<Arc<Value>> {
        let rev = self.latest_revision.load(Ordering::Acquire);
        let fb_seq = self.latest_feedback_seq.load(Ordering::Acquire);
        let guard = self.feedback.read().ok()?;
        let at = guard.captured_at?;
        if guard.revision == rev
            && guard.feedback_seq == fb_seq
            && at.elapsed() < Duration::from_millis(8)
        {
            Some(Arc::clone(&guard.payload))
        } else {
            None
        }
    }

    fn store_fast(&self, rev: u64, fb_seq: u64, val: Arc<Value>) {
        self.mark_state_versions(rev, fb_seq);
        self.publish_shm_fast(rev, fb_seq, &val);
        if let Ok(mut w) = self.fast.write() {
            w.revision = rev;
            w.feedback_seq = fb_seq;
            w.captured_at = Some(Instant::now());
            w.payload = val;
        }
    }

    fn store_feedback(&self, rev: u64, fb_seq: u64, val: Arc<Value>) {
        self.mark_state_versions(rev, fb_seq);
        if let Ok(mut w) = self.feedback.write() {
            w.revision = rev;
            w.feedback_seq = fb_seq;
            w.captured_at = Some(Instant::now());
            w.payload = val;
        }
    }
}

struct ActionWaitGuard<'a>(&'a AtomicU64);

impl<'a> ActionWaitGuard<'a> {
    fn enter(counter: &'a AtomicU64) -> Self {
        counter.fetch_add(1, Ordering::AcqRel);
        Self(counter)
    }
}

impl Drop for ActionWaitGuard<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

pub(in crate::daemon) struct StateMutex {
    inner: Mutex<RtlinkDaemonState>,
    pending_actions: AtomicU64,
}

impl StateMutex {
    pub(in crate::daemon) fn new(state: RtlinkDaemonState) -> Self {
        Self {
            inner: Mutex::new(state),
            pending_actions: AtomicU64::new(0),
        }
    }

    pub(in crate::daemon) fn lock(
        &self,
    ) -> std::sync::LockResult<std::sync::MutexGuard<'_, RtlinkDaemonState>> {
        let _wait = ActionWaitGuard::enter(&self.pending_actions);
        self.inner.lock()
    }

    fn lock_background(
        &self,
    ) -> std::sync::LockResult<std::sync::MutexGuard<'_, RtlinkDaemonState>> {
        self.inner.lock()
    }

    fn try_lock(&self) -> std::sync::TryLockResult<std::sync::MutexGuard<'_, RtlinkDaemonState>> {
        self.inner.try_lock()
    }

    fn has_pending_actions(&self) -> bool {
        self.pending_actions.load(Ordering::Acquire) > 0
    }
}

struct LinkEngineInner {
    state: Arc<StateMutex>,
    zhifang: Arc<Mutex<crate::ts1000::ZhifangRig>>,
    zhifang_scope: Arc<std::sync::RwLock<Option<bench::ZhifangScopeTelemetry>>>,
    cache: Arc<LiveQueryCache>,
    remote: Arc<remote::RemoteManager>,
    sample_sink: Option<Arc<dyn SampleSink>>,
    scope_shm_path: Option<PathBuf>,
    shutdown_flag: Arc<AtomicBool>,
    tick_stopped: Arc<AtomicBool>,
    tick_wake: Arc<TickWake>,
    telemetry_wake: Arc<TickWake>,
}

impl Drop for LinkEngineInner {
    fn drop(&mut self) {
        self.remote.shutdown();
        self.telemetry_wake.notify();
        cleanup_state_for_shutdown(
            &self.state,
            &self.shutdown_flag,
            &self.tick_stopped,
            &self.tick_wake,
        );
        if let Ok(mut rig) = self.zhifang.lock() {
            let _ = rig.disconnect(crate::ts1000::DutSafetySnapshot::default());
        }
        self.telemetry_wake.notify();
        self.cache.close_shm();
    }
}

struct EngineHostCallbacks {
    inner: Weak<LinkEngineInner>,
}

impl remote::HostCallbacks for EngineHostCallbacks {
    fn host_label(&self) -> Option<String> {
        let machine = remote::ticket::default_machine_label();
        let Some(inner) = self.inner.upgrade() else {
            return Some(machine);
        };
        let target = inner
            .state
            .lock_background()
            .ok()
            .map(|g| g.device_target_name());
        match target {
            Some(t) if !t.trim().is_empty() => Some(format!("{machine} ({t})")),
            _ => Some(machine),
        }
    }

    fn device_summary(&self) -> String {
        let Some(inner) = self.inner.upgrade() else {
            return String::new();
        };
        inner
            .state
            .lock_background()
            .ok()
            .map(|g| g.compute_connection_summary(g.probe_serials.first().copied()))
            .unwrap_or_default()
    }

    fn records_db_path(&self) -> Option<PathBuf> {
        let inner = self.inner.upgrade()?;
        inner
            .state
            .lock_background()
            .ok()
            .map(|g| g.records_db_path())
    }

    fn current_full_revision(&self) -> u64 {
        let Some(inner) = self.inner.upgrade() else {
            return 0;
        };
        inner
            .state
            .try_lock()
            .ok()
            .map(|g| g.full_state_fingerprint())
            .unwrap_or_else(|| {
                inner
                    .cache
                    .fast
                    .read()
                    .ok()
                    .and_then(|c| c.payload["fullRevision"].as_u64())
                    .unwrap_or(0)
            })
    }

    fn query_full(&self) -> Option<Value> {
        let inner = self.inner.upgrade()?;
        let guard = inner.state.lock().ok()?;
        Some(guard.build_full_state())
    }

    fn execute_action(&self, action: &str, params: &Value) -> Result<Value, String> {
        let inner = self
            .inner
            .upgrade()
            .ok_or_else(|| "主机通信引擎已关闭".to_owned())?;
        let engine = LinkEngine { inner };
        engine.execute(action, params)
    }

    fn watchdog_disarm(&self, reason: &str) -> bool {
        let Some(inner) = self.inner.upgrade() else {
            return false;
        };
        let need_disable = if let Ok(mut guard) = inner.state.lock() {
            let active_drive = guard.connected
                && (guard.is_drive_enabled()
                    || guard.disable_available()
                    || guard.waveform_running
                    || guard.manual_ramp.running
                    || guard.trajectory.running
                    || guard.sysid_running()
                    || guard.gravity_running());
            if active_drive {
                guard.push_log("warn", LogSource::Control, reason.to_owned());
            } else {
                guard.push_log(
                    "info",
                    LogSource::Rtlink,
                    "[远程控制] 远端会话已断开 (电机处于安全失能状态)",
                );
            }
            guard.revision += 1;
            inner
                .cache
                .mark_state_versions(guard.revision, guard.motion_feedback.generation);
            active_drive
        } else {
            false
        };
        if need_disable {
            let engine = LinkEngine {
                inner: Arc::clone(&inner),
            };
            let _ = engine.execute("device.disable", &json!({}));
        }
        inner.telemetry_wake.notify();
        need_disable
    }

    fn emergency_disable(&self, reason: &str) {
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        let connected = if let Ok(mut guard) = inner.state.lock() {
            guard.push_log("warn", LogSource::Control, reason.to_owned());
            guard.revision += 1;
            inner
                .cache
                .mark_state_versions(guard.revision, guard.motion_feedback.generation);
            guard.connected
        } else {
            false
        };
        if connected {
            let engine = LinkEngine {
                inner: Arc::clone(&inner),
            };
            let _ = engine.execute("device.disable", &json!({}));
        }
        inner.telemetry_wake.notify();
    }

    fn push_log(&self, level: &str, message: &str) {
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        if let Ok(mut guard) = inner.state.lock() {
            guard.push_log(level, LogSource::Rtlink, message.to_owned());
            guard.revision += 1;
            inner
                .cache
                .mark_state_versions(guard.revision, guard.motion_feedback.generation);
        }
        inner.telemetry_wake.notify();
    }

    fn notify_state_changed(&self) {
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        if let Ok(mut guard) = inner.state.try_lock() {
            guard.revision += 1;
            inner
                .cache
                .mark_state_versions(guard.revision, guard.motion_feedback.generation);
        }
        inner.telemetry_wake.notify();
    }
}

struct EngineGuestCallbacks {
    inner: Weak<LinkEngineInner>,
    shm_client: Mutex<Option<(PathBuf, ShmCommandClient)>>,
}

impl EngineGuestCallbacks {
    fn new(inner: Weak<LinkEngineInner>) -> Self {
        Self {
            inner,
            shm_client: Mutex::new(None),
        }
    }

    fn with_shm_scope(&self, inner: &LinkEngineInner, f: impl FnOnce(&ShmCommandClient)) {
        let target = inner.scope_shm_path.clone().unwrap_or_else(|| {
            std::env::temp_dir()
                .join("rtscope")
                .join("rtscope-daemon.shm")
        });
        let Ok(mut guard) = self.shm_client.lock() else {
            return;
        };
        let need_open = guard
            .as_ref()
            .is_none_or(|(p, c)| p != &target || !c.is_alive());
        if need_open {
            *guard = if target.is_file() {
                ShmCommandClient::open(&target).ok().map(|c| (target, c))
            } else {
                None
            };
        }
        if let Some((_, ref client)) = *guard {
            f(client);
        }
    }
}

impl remote::GuestCallbacks for EngineGuestCallbacks {
    fn publish_mirrored_fast(&self, fast: Arc<Value>) {
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        let rev = fast["revision"].as_u64().unwrap_or(1);
        let fb_seq = fast["feedbackSequence"].as_u64().unwrap_or(0);
        inner.cache.store_fast(rev, fb_seq, fast);
        inner.telemetry_wake.notify();
    }

    fn ingest_remote_samples(
        &self,
        channel_version: u64,
        seq: u64,
        channels: Option<&[SampleChannelMeta]>,
        stride: usize,
        flat_rows: &[f64],
    ) {
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        if let Some(ref sink) = inner.sample_sink {
            let _ = sink.ingest_rows(channel_version, seq, channels, stride, flat_rows);
            return;
        }
        self.with_shm_scope(&inner, |client| {
            let _ = client.send_sample_batch(
                channel_version,
                seq,
                channels,
                stride,
                flat_rows,
                Duration::from_millis(250),
            );
        });
    }

    fn dispatch_remote_scope_action(&self, action: &str, params: Value) {
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        if let Some(ref sink) = inner.sample_sink {
            sink.dispatch_action(action, params);
            return;
        }
        self.with_shm_scope(&inner, |client| {
            let _ = client.call_action(action, &params, Duration::from_millis(300));
        });
    }

    fn clear_local_scope(&self) {
        self.dispatch_remote_scope_action(
            "scope.configure",
            json!({"action": "clear", "quiet": true}),
        );
    }

    fn on_guest_disconnected(&self) {
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        self.clear_local_scope();
        if let Ok(mut guard) = inner.state.lock() {
            guard.revision += 1;
            let local_fast = Arc::new(guard.build_fast_state());
            inner
                .cache
                .store_fast(guard.revision, guard.motion_feedback.generation, local_fast);
        }
        inner.telemetry_wake.notify();
    }

    fn notify_state_changed(&self) {
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        if let Ok(mut guard) = inner.state.try_lock() {
            guard.revision += 1;
            inner
                .cache
                .mark_state_versions(guard.revision, guard.motion_feedback.generation);
        }
        inner.telemetry_wake.notify();
    }
}

#[derive(Clone)]
pub struct LinkEngine {
    inner: Arc<LinkEngineInner>,
}

impl LinkEngine {
    pub fn start(options: LinkEngineOptions, sample_sink: Option<Arc<dyn SampleSink>>) -> Self {
        let env_virtual = std::env::var_os("RTLINK_VIRTUAL")
            .is_some_and(|v| matches!(v.to_str(), Some("1" | "true" | "yes")));
        let use_virtual = options.virtual_mode || env_virtual;
        let prefs_path = if let Some(explicit) = options.prefs_path_override {
            Some(explicit)
        } else if options.ephemeral_prefs {
            None
        } else if use_virtual {
            std::env::var_os("RTLINK_PREFS_PATH")
                .map(PathBuf::from)
                .filter(|p| !p.as_os_str().is_empty())
        } else {
            prefs::default_prefs_path()
        };

        let shm_telemetry = options.telemetry_shm_path.as_ref().and_then(|telem_path| {
            ShmTelemetryWriter::create(
                telem_path.clone(),
                rt_shared::shm::DEFAULT_SHM_TELEM_PAYLOAD_CAP,
            )
            .ok()
        });

        let mut initial_state = RtlinkDaemonState::initialize_with_prefs(
            options.profile_path.as_deref(),
            options.scope_shm_path.clone(),
            prefs_path,
        );
        let remote_mgr = Arc::new(remote::RemoteManager::new());
        initial_state.remote_status = remote_mgr.status_arc();
        initial_state.command_shm_path = options.command_shm_path.clone();
        if use_virtual {
            initial_state.transport = "virtual".into();
            initial_state.transport_user_set = true;
            let _ = initial_state.ensure_virtual_device();
        }

        let zhifang = Arc::clone(&initial_state.bench.zhifang);
        let zhifang_scope = Arc::clone(&initial_state.bench.zhifang_scope);
        let query_cache = Arc::new(LiveQueryCache::new(initial_state.revision, shm_telemetry));
        let state = Arc::new(StateMutex::new(initial_state));
        let shutdown_flag = Arc::new(AtomicBool::new(false));
        let tick_stopped = Arc::new(AtomicBool::new(false));
        let tick_wake = Arc::new(TickWake::new());
        let telemetry_wake = Arc::new(TickWake::new());

        let pub_state = Arc::clone(&state);
        let pub_cache = Arc::clone(&query_cache);
        let pub_remote = Arc::clone(&remote_mgr);
        let pub_shutdown = Arc::clone(&shutdown_flag);
        let pub_wake = Arc::clone(&telemetry_wake);
        let _ = thread::Builder::new()
            .name("rtlink-telemetry-pub".into())
            .spawn(move || {
                let mut seen = pub_wake.current();
                loop {
                    if pub_shutdown.load(Ordering::Acquire) {
                        return;
                    }
                    let _ = pub_wake.wait_idle(&mut seen, Duration::from_millis(25));
                    if pub_shutdown.load(Ordering::Acquire) {
                        return;
                    }
                    if pub_remote.is_guest_active() {
                        pub_cache.touch_shm_heartbeat();
                        continue;
                    }
                    let rev = pub_cache.latest_revision.load(Ordering::Acquire);
                    let fb_seq = pub_cache.latest_feedback_seq.load(Ordering::Acquire);
                    let remote_gen = pub_remote.generation();
                    let remote_dirty =
                        pub_cache.published_remote_gen.load(Ordering::Acquire) != remote_gen;
                    let live = pub_cache.live_activity.load(Ordering::Acquire);
                    let now = Instant::now();
                    if !remote_dirty && !pub_cache.needs_publish(rev, fb_seq, now, live) {
                        pub_cache.touch_shm_heartbeat();
                        continue;
                    }
                    let pending = if live && !remote_dirty {
                        pub_state
                            .try_lock()
                            .ok()
                            .map(|g| pub_cache.snapshot_for_tick(&g, Instant::now(), live))
                    } else {
                        pub_state.lock_background().ok().map(|mut g| {
                            if remote_dirty {
                                g.revision += 1;
                                pub_cache
                                    .published_remote_gen
                                    .store(pub_remote.generation(), Ordering::Release);
                            }
                            pub_cache.snapshot_for_tick(&g, Instant::now(), live)
                        })
                    };
                    if let Some(p) = pending
                        && let Some(fast_arc) = pub_cache.commit_tick_publish(p)
                    {
                        pub_remote.publish_host_fast(fast_arc);
                    }
                }
            });

        let devices = Arc::clone(&state);
        let devices_cache = Arc::clone(&query_cache);
        thread::spawn(move || {
            let hw = HardwareOptions::detect();
            if let Ok(mut guard) = devices.lock_background()
                && !guard.connected
            {
                hw.apply(&mut guard);
                guard.revision += 1;
                devices_cache.mark_state_versions(guard.revision, guard.motion_feedback.generation);
            }
        });

        let hk_state = Arc::clone(&state);
        let hk_shutdown = Arc::clone(&shutdown_flag);
        let hk_done = Arc::clone(&tick_stopped);
        let hk_wake = Arc::clone(&tick_wake);
        let cmd_shm_watch = options.command_shm_path;
        let my_pid = std::process::id();
        let _ = thread::Builder::new()
            .name("rtlink-housekeeping".into())
            .spawn(move || {
                loop {
                    if hk_shutdown.load(Ordering::Acquire) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(380));
                    if hk_shutdown.load(Ordering::Acquire) {
                        return;
                    }
                    let dirty_prefs = hk_state
                        .lock_background()
                        .ok()
                        .and_then(|mut g| g.take_dirty_prefs_for_io());
                    if let Some((path, snapshot)) = dirty_prefs {
                        snapshot.save_to(&path);
                    }
                    if let Some(ref watch_path) = cmd_shm_watch
                        && let Ok(c) = ShmCommandClient::open(watch_path)
                        && c.server_pid() != my_pid
                    {
                        cleanup_state_for_shutdown(&hk_state, &hk_shutdown, &hk_done, &hk_wake);
                        return;
                    }
                }
            });

        let zf_poll_rig = Arc::clone(&zhifang);
        let zf_poll_scope = Arc::clone(&zhifang_scope);
        let zf_poll_state = Arc::clone(&state);
        let zf_poll_shutdown = Arc::clone(&shutdown_flag);
        let zf_poll_wake = Arc::clone(&tick_wake);
        let _ = thread::Builder::new()
            .name("rtlink-zhifang-ads".into())
            .spawn(move || {
                loop {
                    if zf_poll_shutdown.load(Ordering::Acquire) {
                        return;
                    }
                    let active = zf_poll_scope.read().ok().is_some_and(|g| g.is_some());
                    thread::sleep(Duration::from_millis(if active { 20 } else { 100 }));
                    if zf_poll_shutdown.load(Ordering::Acquire) {
                        return;
                    }
                    let dut = zf_poll_state
                        .try_lock()
                        .ok()
                        .map(|g| g.dut_safety_snapshot())
                        .unwrap_or_default();
                    if let Ok(mut rig) = zf_poll_rig.try_lock() {
                        if rig.is_connected() {
                            if let Ok(snap) = rig.poll(dut) {
                                bench::store_zhifang_scope(&zf_poll_scope, &snap);
                                zf_poll_wake.notify();
                            } else if let Ok(mut w) = zf_poll_scope.write() {
                                *w = None;
                            }
                        } else if active && let Ok(mut w) = zf_poll_scope.write() {
                            *w = None;
                        }
                    }
                }
            });

        let tick_state = Arc::clone(&state);
        let tick_cache = Arc::clone(&query_cache);
        let tick_remote = Arc::clone(&remote_mgr);
        let tick_shutdown = Arc::clone(&shutdown_flag);
        let tick_done = Arc::clone(&tick_stopped);
        let tick_wake_loop = Arc::clone(&tick_wake);
        let tick_telem_wake = Arc::clone(&telemetry_wake);
        let scope_shm_for_tick = options.scope_shm_path.clone();
        let sink_for_tick = sample_sink.clone();
        let _ = thread::Builder::new()
            .name("rtlink-rt-tick".into())
            .spawn(move || {
                let mut live_canfd: Option<crate::canfd::ZlgCanFdChannel> = None;
                let has_direct_sink = sink_for_tick.is_some();
                let scope_tx = scope_sink::spawn_with_remote(
                    sink_for_tick,
                    scope_shm_for_tick,
                    Some(Arc::clone(&tick_remote)),
                );
                let waiter = crate::transport::duration::DeadlineWaiter::new();
                let mut rt_sched = realtime::RealtimeScheduler::new();
                let mut busy_spin = false;
                let mut last_scope_flush = Instant::now();
                let mut last_cache_pub = Instant::now();
                let mut last_sched_mode: Option<realtime::RealtimeMode> = None;
                let mut next_deadline = Instant::now();
                let mut idle = true;
                let mut wake_seen = tick_wake_loop.current();

                loop {
                    if tick_shutdown.load(Ordering::Acquire) {
                        drop(live_canfd);
                        tick_done.store(true, Ordering::Release);
                        return;
                    }
                    let now = Instant::now();
                    if tick_state.has_pending_actions() {
                        waiter.wait(Duration::from_micros(250));
                        continue;
                    }
                    if next_deadline > now {
                        let rem = next_deadline - now;
                        if idle {
                            let _ = rt_sched.apply(realtime::RealtimeMode::Normal, false);
                            last_sched_mode = None;
                            busy_spin = false;
                            if tick_wake_loop
                                .wait_idle(&mut wake_seen, rem.min(Duration::from_millis(20)))
                            {
                                next_deadline = Instant::now();
                                idle = false;
                            }
                        } else if busy_spin {
                            rt_sched.wait_until_hybrid(next_deadline, &waiter, &tick_shutdown);
                        } else {
                            waiter.wait(rem.min(Duration::from_millis(10)));
                        }
                        continue;
                    }

                    let mut target_hz = 100.0_f64;
                    let mut should_wake_telemetry = false;
                    if let Ok(mut guard) = tick_state.lock_background() {
                        let zf_active = guard.bench.latest_zhifang_scope().is_some();
                        let any_active =
                            guard.connected || guard.ensemble.is_connected() || zf_active;
                        idle = !any_active;
                        let os_io_transport = guard.fsa_active.is_some()
                            || guard.canopen_active.is_some()
                            || guard.external_device.is_some()
                            || (!guard.connected && zf_active);
                        let pinned = rt_sched.apply(guard.realtime_mode, any_active);
                        let active_sched = rt_sched.active_mode();
                        busy_spin = rt_sched.is_busy_spin() && !os_io_transport;
                        if guard.realtime_core != pinned || last_sched_mode != active_sched {
                            guard.realtime_core = pinned;
                            if last_sched_mode != active_sched {
                                last_sched_mode = active_sched;
                                if let Some(m) = active_sched
                                    && m != realtime::RealtimeMode::Normal
                                {
                                    let tier = match (m, realtime::is_process_elevated()) {
                                        (realtime::RealtimeMode::Extreme, true) => "顶级 (已提权)",
                                        (realtime::RealtimeMode::Extreme, false) => "顶级",
                                        _ => "性能",
                                    };
                                    let core_note = pinned
                                        .map(|c| format!(" · 绑定 CPU 核心 #{c}"))
                                        .unwrap_or_default();
                                    guard.push_log(
                                        "info",
                                        LogSource::Rtlink,
                                        format!("{tier}实时调度已生效{core_note}"),
                                    );
                                }
                            }
                            guard.revision += 1;
                        }
                        let mut live_jlink = guard.live_jlink.take();
                        let mut live_ethercat = guard.live_ethercat.take();
                        guard.tick_hardware(&mut live_jlink, &mut live_canfd, &mut live_ethercat);
                        guard.live_jlink = live_jlink;
                        guard.live_ethercat = live_ethercat;
                        guard.tick_acoustic_cal();
                        guard.tick_ensemble();
                        if !guard.connected && zf_active {
                            let now_s = guard.started.elapsed().as_secs_f64();
                            let sample_t = guard.clamp_monotonic_scope_time(now_s, now_s, 1e-4);
                            guard.queue_scope_sample(sample_t);
                        }
                        guard.track_device_faults();
                        guard.track_gw_calibration_report();

                        let high_rate = guard.high_rate_burst_active();
                        let min_ctrl_hz = if !guard.connected {
                            0.0
                        } else if (guard.supports_pcm_over_pdo()
                            && (guard.audio.has_pdo_stream_work() || guard.band.playing))
                            || guard.sysid_running()
                            || guard.waveform_running
                            || guard.manual_ramp.running
                            || guard.trajectory.running
                            || guard.gravity_running()
                            || guard.jog_deadline.is_some()
                        {
                            1_000.0
                        } else if guard.audio.is_active()
                            || guard.audio.mic_active
                            || guard.acoustic.running
                            || guard.band.playing
                            || guard.midi.playing
                            || guard.midi.is_live_active()
                            || guard.sdo.running()
                            || guard.fault_reset.is_some()
                        {
                            250.0
                        } else if guard.has_seqlock_mailbox()
                            || guard.has_ethercat_pdo()
                            || guard.has_canfd_pdo()
                        {
                            let refresh_s = guard
                                .profile
                                .connection
                                .mailbox
                                .as_ref()
                                .map(mailbox::command_refresh_interval)
                                .unwrap_or(Duration::from_millis(16))
                                .as_secs_f64()
                                .max(0.002);
                            (4.0 / refresh_s).clamp(250.0, 1_000.0)
                        } else {
                            0.0
                        };
                        target_hz = if !guard.connected && !guard.ensemble.is_connected() {
                            if zf_active { 100.0 } else { 25.0 }
                        } else if !guard.connected && guard.ensemble.is_connected() {
                            if guard.ensemble.has_stream_work() {
                                1_000.0
                            } else {
                                100.0
                            }
                        } else if let Some(dev) = &guard.external_device {
                            (1.0 / dev.poll_interval().as_secs_f64()).clamp(100.0, 1_000.0)
                        } else if let Some(tchl) = &guard.tchl_active {
                            if tchl.dc_enabled && tchl.dc_period_us > 0 {
                                (1_000_000.0 / f64::from(tchl.dc_period_us)).clamp(100.0, 1_000.0)
                            } else {
                                guard.configured_sample_hz.clamp(100.0, 1_000.0)
                            }
                        } else if let Some(huayan) = &guard.huayan_active {
                            if huayan.dc_enabled && huayan.dc_period_us > 0 {
                                (1_000_000.0 / f64::from(huayan.dc_period_us)).clamp(100.0, 1_000.0)
                            } else {
                                guard.configured_sample_hz.clamp(100.0, 1_000.0)
                            }
                        } else if let Some(yita) = &guard.yita_active {
                            if yita.dc_enabled && yita.dc_period_us > 0 {
                                (1_000_000.0 / f64::from(yita.dc_period_us)).clamp(100.0, 1_000.0)
                            } else {
                                guard.configured_sample_hz.clamp(100.0, 1_000.0)
                            }
                        } else if guard.fsa_active.is_some() || guard.canopen_active.is_some() {
                            guard.configured_sample_hz.clamp(50.0, 1_000.0)
                        } else if high_rate {
                            500.0_f64.max(min_ctrl_hz)
                        } else {
                            let ensemble_hz = if guard.ensemble.has_stream_work() {
                                1_000.0
                            } else if guard.ensemble.is_connected() {
                                100.0
                            } else {
                                0.0
                            };
                            guard
                                .configured_sample_hz
                                .max(min_ctrl_hz)
                                .max(ensemble_hz)
                                .clamp(10.0, 50_000.0)
                        };

                        let has_actions = !guard.pending_scope_actions.is_empty();
                        let flush_threshold = if high_rate && guard.configured_sample_hz >= 10_000.0
                        {
                            2048
                        } else if high_rate {
                            512
                        } else {
                            128
                        };
                        let flush_interval = if high_rate {
                            Duration::from_millis(16)
                        } else {
                            Duration::from_millis(8)
                        };
                        let flush_rows = !guard.pending_scope_rows.is_empty()
                            && (has_actions
                                || last_scope_flush.elapsed() >= flush_interval
                                || guard.pending_scope_rows.len() >= flush_threshold);
                        if flush_rows || has_actions {
                            let can_send = has_direct_sink
                                || tick_remote.is_host_active()
                                || guard.scope_shm_path.as_ref().is_some_and(|p| p.is_file())
                                || (!cfg!(test)
                                    && std::env::temp_dir()
                                        .join("rtscope")
                                        .join("rtscope-daemon.shm")
                                        .is_file());
                            if can_send {
                                if flush_rows && scope_sink::enqueue(&scope_tx, &mut guard) {
                                    last_scope_flush = Instant::now();
                                }
                                if has_actions {
                                    scope_sink::enqueue_actions(&scope_tx, &mut guard);
                                }
                            } else {
                                if guard.pending_scope_rows.len() > flush_threshold * 4 {
                                    guard.pending_scope_rows.clear();
                                }
                                if guard.pending_scope_actions.len() > 64 {
                                    guard.pending_scope_actions.clear();
                                }
                            }
                        }

                        let pub_now = Instant::now();
                        let live_activity = guard.connected
                            || guard.ensemble.is_connected()
                            || zf_active
                            || guard.audio.mic_active
                            || guard.audio.is_active();
                        let prev_rev = tick_cache.latest_revision.load(Ordering::Relaxed);
                        let prev_fb = tick_cache.latest_feedback_seq.load(Ordering::Relaxed);
                        tick_cache
                            .live_activity
                            .store(live_activity, Ordering::Release);
                        tick_cache
                            .mark_state_versions(guard.revision, guard.motion_feedback.generation);
                        if prev_rev != guard.revision
                            || prev_fb != guard.motion_feedback.generation
                                && pub_now.saturating_duration_since(last_cache_pub)
                                    >= Duration::from_millis(6)
                            || live_activity
                                && pub_now.saturating_duration_since(last_cache_pub)
                                    >= Duration::from_millis(10)
                        {
                            last_cache_pub = pub_now;
                            should_wake_telemetry = true;
                        }
                    }
                    if should_wake_telemetry {
                        tick_telem_wake.notify();
                    }

                    let period_s = if target_hz.is_finite() && target_hz > 0.0 {
                        (1.0 / target_hz).clamp(0.000_020, 0.050)
                    } else {
                        0.001
                    };
                    let step = Duration::from_secs_f64(period_s);
                    let after = Instant::now();
                    next_deadline = if next_deadline + step > after {
                        next_deadline + step
                    } else {
                        after + Duration::from_micros(20)
                    };
                }
            });

        Self {
            inner: Arc::new(LinkEngineInner {
                state,
                zhifang,
                zhifang_scope,
                cache: query_cache,
                remote: remote_mgr,
                sample_sink,
                scope_shm_path: options.scope_shm_path,
                shutdown_flag,
                tick_stopped,
                tick_wake,
                telemetry_wake,
            }),
        }
    }

    pub fn telemetry_shm_path(&self) -> Option<PathBuf> {
        self.inner.cache.telemetry_path()
    }

    pub fn is_running(&self) -> bool {
        !self.inner.shutdown_flag.load(Ordering::Acquire)
    }

    pub fn has_active_stream(&self) -> bool {
        self.inner.cache.live_activity.load(Ordering::Acquire)
            || self.inner.remote.is_guest_active()
            || self
                .inner
                .cache
                .fast
                .read()
                .ok()
                .is_some_and(|c| c.payload["connected"] == true)
    }

    pub fn shutdown(&self) {
        self.inner.remote.shutdown();
        self.inner.telemetry_wake.notify();
        cleanup_state_for_shutdown(
            &self.inner.state,
            &self.inner.shutdown_flag,
            &self.inner.tick_stopped,
            &self.inner.tick_wake,
        );
        self.inner.telemetry_wake.notify();
        self.inner.cache.close_shm();
    }

    pub fn poll_fast_snapshot(&self) -> Result<Arc<Value>, String> {
        if let Some(remote_fast) = self.inner.remote.guest_fast_snapshot() {
            return Ok(remote_fast);
        }
        let remote_gen = self.inner.remote.generation();
        if let Some(cached) = self.inner.cache.try_read_fast(remote_gen) {
            return Ok(cached);
        }
        let mut guard = self
            .inner
            .state
            .lock()
            .map_err(|_| "通信服务内部状态异常, 请重启程序后重试")?;
        let cur_remote_gen = self.inner.remote.generation();
        if self
            .inner
            .cache
            .published_remote_gen
            .load(Ordering::Acquire)
            != cur_remote_gen
        {
            guard.revision += 1;
            self.inner
                .cache
                .published_remote_gen
                .store(cur_remote_gen, Ordering::Release);
        }
        let built = Arc::new(guard.build_fast_state());
        self.inner.cache.store_fast(
            guard.revision,
            guard.motion_feedback.generation,
            Arc::clone(&built),
        );
        Ok(built)
    }

    pub fn poll_feedback_snapshot(&self) -> Result<Arc<Value>, String> {
        if let Some(remote_fb) = self.inner.remote.guest_feedback_snapshot() {
            return Ok(remote_fb);
        }
        if let Some(cached) = self.inner.cache.try_read_feedback() {
            return Ok(cached);
        }
        let guard = self
            .inner
            .state
            .lock()
            .map_err(|_| "通信服务内部状态异常, 请重启程序后重试")?;
        let built = Arc::new(guard.build_feedback_state());
        self.inner.cache.store_feedback(
            guard.revision,
            guard.motion_feedback.generation,
            Arc::clone(&built),
        );
        Ok(built)
    }

    fn execute_remote_action(&self, action: &str, params: &Value) -> Result<Value, String> {
        let db_override = params["dbPath"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                self.inner
                    .state
                    .try_lock()
                    .ok()
                    .map(|g| g.records_db_path())
            });
        match action {
            "remote.status" => Ok(self.inner.remote.status_json()),
            "remote.sync_view" => self.inner.remote.guest_sync_view(params.clone()),
            "remote.cloud_sessions" => self
                .inner
                .remote
                .list_cloud_sessions(db_override.as_deref()),
            "remote.host_start" => {
                if self.inner.remote.is_guest_active() {
                    return Err("当前已接入远端联调主机, 请先退出远端联调后再开启本机共享".into());
                }
                let perm = remote::RemotePermission::parse(params["permission"].as_str());
                let watchdog = params["watchdogEnabled"].as_bool().unwrap_or(true);
                let publish_cloud = params["publishCloud"].as_bool().unwrap_or(true);
                let local_only = params["localOnly"].as_bool().unwrap_or(false);
                let cb = Arc::new(EngineHostCallbacks {
                    inner: Arc::downgrade(&self.inner),
                });
                let remote_json = self.inner.remote.start_host(
                    cb,
                    perm,
                    watchdog,
                    publish_cloud,
                    db_override,
                    local_only,
                )?;
                let full_state = if let Ok(mut guard) = self.inner.state.lock() {
                    guard.revision += 1;
                    let fast = Arc::new(guard.build_fast_state());
                    self.inner.cache.store_fast(
                        guard.revision,
                        guard.motion_feedback.generation,
                        fast,
                    );
                    guard.build_full_state()
                } else {
                    Value::Null
                };
                self.inner.telemetry_wake.notify();
                Ok(json!({
                    "ok": true,
                    "remote": remote_json,
                    "state": full_state,
                }))
            }
            "remote.host_stop" => {
                let remote_json = self.inner.remote.stop_host()?;
                let full_state = if let Ok(mut guard) = self.inner.state.lock() {
                    guard.revision += 1;
                    let fast = Arc::new(guard.build_fast_state());
                    self.inner.cache.store_fast(
                        guard.revision,
                        guard.motion_feedback.generation,
                        fast,
                    );
                    guard.build_full_state()
                } else {
                    Value::Null
                };
                self.inner.telemetry_wake.notify();
                Ok(json!({
                    "ok": true,
                    "remote": remote_json,
                    "state": full_state,
                }))
            }
            "remote.set_options" => {
                let perm = params
                    .get("permission")
                    .and_then(Value::as_str)
                    .map(|s| remote::RemotePermission::parse(Some(s)));
                let watchdog = params.get("watchdogEnabled").and_then(Value::as_bool);
                let remote_json = self.inner.remote.set_host_options(perm, watchdog)?;
                let full_state = if let Ok(mut guard) = self.inner.state.lock() {
                    guard.revision += 1;
                    let fast = Arc::new(guard.build_fast_state());
                    self.inner.cache.store_fast(
                        guard.revision,
                        guard.motion_feedback.generation,
                        fast,
                    );
                    guard.build_full_state()
                } else {
                    Value::Null
                };
                self.inner.telemetry_wake.notify();
                Ok(json!({
                    "ok": true,
                    "remote": remote_json,
                    "state": full_state,
                }))
            }
            "remote.takeover_stop" => {
                let remote_json = self.inner.remote.takeover_stop()?;
                let full_state = self
                    .inner
                    .state
                    .lock()
                    .map(|g| g.build_full_state())
                    .unwrap_or(Value::Null);
                self.inner.telemetry_wake.notify();
                Ok(json!({
                    "ok": true,
                    "remote": remote_json,
                    "state": full_state,
                }))
            }
            "remote.join" => {
                let local_connected = self
                    .inner
                    .state
                    .lock()
                    .map(|g| g.connected)
                    .unwrap_or(false);
                if local_connected {
                    return Err("请先断开本机设备连接".into());
                }
                let ticket = params["ticket"]
                    .as_str()
                    .or_else(|| params["code"].as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "请输入连接码或 6 位短码".to_owned())?;
                let label = params["clientLabel"].as_str();
                let local_only = params["localOnly"].as_bool().unwrap_or(false);
                let cb = Arc::new(EngineGuestCallbacks::new(Arc::downgrade(&self.inner)));
                self.inner
                    .remote
                    .join_guest(cb, ticket, label, db_override.as_deref(), local_only)
            }
            "remote.leave" => {
                let remote_json = self.inner.remote.leave_guest()?;
                let full_state = if let Ok(mut guard) = self.inner.state.lock() {
                    guard.revision += 1;
                    let fast = Arc::new(guard.build_fast_state());
                    self.inner.cache.store_fast(
                        guard.revision,
                        guard.motion_feedback.generation,
                        fast,
                    );
                    guard.build_full_state()
                } else {
                    Value::Null
                };
                self.inner.telemetry_wake.notify();
                Ok(json!({
                    "ok": true,
                    "remote": remote_json,
                    "state": full_state,
                }))
            }
            "remote.stop" => {
                let remote_json = self.inner.remote.stop_any()?;
                let full_state = if let Ok(mut guard) = self.inner.state.lock() {
                    guard.revision += 1;
                    let fast = Arc::new(guard.build_fast_state());
                    self.inner.cache.store_fast(
                        guard.revision,
                        guard.motion_feedback.generation,
                        fast,
                    );
                    guard.build_full_state()
                } else {
                    Value::Null
                };
                self.inner.telemetry_wake.notify();
                Ok(json!({
                    "ok": true,
                    "remote": remote_json,
                    "state": full_state,
                }))
            }
            _ => Err(format!("不支持的远程控制操作: {action}")),
        }
    }

    pub fn execute(&self, action: &str, params: &Value) -> Result<Value, String> {
        self.execute_with_progress(action, params, &|_, _| {})
    }

    pub fn execute_with_progress(
        &self,
        action: &str,
        params: &Value,
        progress: &(dyn Fn(u8, &str) + Send + Sync),
    ) -> Result<Value, String> {
        if action == "server.shutdown" || action == "daemon.shutdown" {
            self.shutdown();
            return Ok(json!({"ok": true}));
        }

        if action.starts_with("remote.") {
            return self.execute_remote_action(action, params);
        }

        if self.inner.remote.is_guest_active() {
            if action == "device.query" && params.get("expectedConnected").is_none() {
                if let Some(res) = self.inner.remote.guest_query(params) {
                    return Ok(res);
                }
            }
            return self.inner.remote.guest_call_action(action, params);
        }

        if action == "device.query" && params.get("expectedConnected").is_none() {
            let view = params["view"].as_str().unwrap_or("full");
            if view == "fast" {
                return self.poll_fast_snapshot().map(|arc| (*arc).clone());
            }
            if view == "feedback" {
                return self.poll_feedback_snapshot().map(|arc| (*arc).clone());
            }
        }

        if matches!(action, "update.transfer" | "device.erase_backup") {
            let need_wait = self
                .inner
                .state
                .lock()
                .map(|g| g.mbox_release_requested)
                .unwrap_or(false);
            if need_wait {
                thread::sleep(Duration::from_millis(50));
            }
        }

        let res = if action.starts_with("bench.zhifang_") {
            let (dut, allow_virtual) = self
                .inner
                .state
                .try_lock()
                .or_else(|_| self.inner.state.lock().map_err(|_| ()))
                .map(|g| (g.dut_safety_snapshot(), g.transport == "virtual"))
                .unwrap_or_else(|_| (crate::ts1000::DutSafetySnapshot::default(), false));
            let out = bench::dispatch_zhifang_action(
                &self.inner.zhifang,
                &self.inner.zhifang_scope,
                action,
                params,
                dut,
                allow_virtual,
            );
            if matches!(action, "bench.zhifang_connect" | "bench.zhifang_disconnect")
                && let Ok(mut guard) = self.inner.state.lock()
            {
                guard.revision += 1;
                let zf_on = guard.bench.latest_zhifang_scope().is_some();
                let live_activity = guard.connected
                    || guard.ensemble.is_connected()
                    || zf_on
                    || guard.audio.mic_active
                    || guard.audio.is_active();
                self.inner
                    .cache
                    .live_activity
                    .store(live_activity, Ordering::Release);
                self.inner
                    .cache
                    .mark_state_versions(guard.revision, guard.motion_feedback.generation);
            }
            self.inner.tick_wake.notify();
            self.inner.telemetry_wake.notify();
            out
        } else if action == "records.characteristic" {
            records::characteristics::dispatch(&self.inner.state, params)
        } else if action == "device.clear_fault" {
            fault_reset::dispatch(&self.inner.state, params)
        } else if matches!(action, "update.transfer" | "device.erase_backup") {
            flash_progress::dispatch(&self.inner.state, action, params, progress)
        } else {
            sdo::dispatch(&self.inner.state, action, params)
        };

        if matches!(
            action,
            "device.connect"
                | "device.toggle"
                | "device.disconnect"
                | "device.enable"
                | "device.disable"
                | "device.configure"
                | "device.load_description"
                | "device.reboot"
        ) || action.starts_with("pdo.")
            || action.starts_with("waveform.")
            || action.starts_with("trajectory.")
            || action.starts_with("workflow.")
            || action.starts_with("sound.")
            || action.starts_with("audio.")
            || action.starts_with("band.")
            || action.starts_with("acoustic.")
            || action.starts_with("gravity.")
            || action.starts_with("sysid.")
            || action.starts_with("sdo.")
        {
            if let Ok(ref payload) = res
                && payload.get("sdoEntries").is_none()
                && let Some(rev) = payload.get("revision").and_then(Value::as_u64)
            {
                if payload["connected"].as_bool() == Some(true) {
                    self.inner
                        .cache
                        .live_activity
                        .store(true, Ordering::Release);
                }
                let fb_seq = payload
                    .get("feedbackSequence")
                    .and_then(Value::as_u64)
                    .unwrap_or_else(|| {
                        self.inner.cache.latest_feedback_seq.load(Ordering::Acquire)
                    });
                let arc_fast = Arc::new(payload.clone());
                self.inner
                    .cache
                    .store_fast(rev, fb_seq, Arc::clone(&arc_fast));
                self.inner.remote.publish_host_fast(arc_fast);
            } else if let Ok(guard) = self.inner.state.lock() {
                let live_activity = guard.connected
                    || guard.ensemble.is_connected()
                    || guard.audio.mic_active
                    || guard.audio.is_active();
                self.inner
                    .cache
                    .live_activity
                    .store(live_activity, Ordering::Release);
                self.inner
                    .cache
                    .mark_state_versions(guard.revision, guard.motion_feedback.generation);
            }
            self.inner.telemetry_wake.notify();
            self.inner.tick_wake.notify();
        }
        res
    }
}

fn cleanup_state_for_shutdown(
    state: &StateMutex,
    shutdown: &AtomicBool,
    tick_stopped: &AtomicBool,
    tick_wake: &TickWake,
) {
    if shutdown.swap(true, Ordering::AcqRel) {
        return;
    }
    tick_wake.notify();
    let wait_start = Instant::now();
    while !tick_stopped.load(Ordering::Acquire) && wait_start.elapsed() < Duration::from_millis(250)
    {
        thread::sleep(Duration::from_millis(5));
    }
    if let Ok(mut guard) = state.lock() {
        if guard.connected {
            guard.end_link();
        }
        guard.mbox_release_requested = true;
        let mut live = guard.live_jlink.take();
        guard.release_jlink(&mut live);
        let mut live_ecat = guard.live_ethercat.take();
        guard.close_ethercat_session(&mut live_ecat);
        guard.ensemble.disconnect();
        guard.finish_records();
        guard.flush_prefs();
    }
}

pub fn run_shm_daemon(
    mut options: LinkEngineOptions,
    announce_stdout: bool,
) -> Result<Value, String> {
    let shm_path = options
        .command_shm_path
        .clone()
        .unwrap_or_else(daemon_shm_file);
    if shm_path.is_file()
        && let Ok(old_client) = ShmCommandClient::open(&shm_path)
        && old_client.server_pid() != std::process::id()
    {
        let _ = old_client.call_action("server.shutdown", &Value::Null, Duration::from_millis(250));
        thread::sleep(Duration::from_millis(60));
    }
    if let Some(parent) = shm_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        let _ = fs::create_dir_all(parent);
    }
    let stem = shm_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("rtlink");
    if options.telemetry_shm_path.is_none() {
        options.telemetry_shm_path =
            Some(shm_path.with_file_name(format!("{stem}-telemetry-{}.shm", std::process::id())));
    }
    options.command_shm_path = Some(shm_path.clone());

    let server = ShmCommandServer::create(&shm_path)?;
    let engine = LinkEngine::start(options, None);
    if announce_stdout {
        println!(
            "{}",
            json!({
                "tool": "rtlink",
                "ready": true,
                "shmPath": shm_path.display().to_string(),
                "shmTelemetryPath": engine.telemetry_shm_path().map(|p| p.display().to_string()),
                "elevated": realtime::is_process_elevated(),
            })
        );
        let _ = std::io::stdout().flush();
    }
    let stop = AtomicBool::new(false);
    server.serve_actions(&stop, |action, params, progress| {
        if action == "server.shutdown" || action == "daemon.shutdown" {
            stop.store(true, Ordering::Release);
            engine.shutdown();
            return Ok(json!({"ok": true}));
        }
        let res = engine.execute_with_progress(action, params, progress);
        if !engine.is_running() {
            stop.store(true, Ordering::Release);
        }
        res
    });
    engine.shutdown();
    Ok(json!({"status": "stopped"}))
}
