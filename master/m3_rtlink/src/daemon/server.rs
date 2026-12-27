use super::*;
use rt_shared::shm::{SampleSink, ShmCommandClient, ShmCommandServer, ShmTelemetryWriter};
use std::sync::{
    Condvar, RwLock,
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

    fn commit_tick_publish(&self, pending: PendingTickPublish) {
        if let Some(fast_val) = pending.fast {
            let arc_val = Arc::new(fast_val);
            self.publish_shm_fast(pending.rev, pending.fb_seq, &arc_val);
            if let Ok(mut w) = self.fast.write() {
                w.revision = pending.rev;
                w.feedback_seq = pending.fb_seq;
                w.captured_at = Some(pending.now);
                w.payload = arc_val;
            }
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
    }

    fn try_read_fast(&self) -> Option<Arc<Value>> {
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

struct LinkEngineInner {
    state: Arc<Mutex<RtlinkDaemonState>>,
    cache: Arc<LiveQueryCache>,
    shutdown_flag: Arc<AtomicBool>,
    tick_stopped: Arc<AtomicBool>,
    tick_wake: Arc<TickWake>,
    telemetry_wake: Arc<TickWake>,
}

impl Drop for LinkEngineInner {
    fn drop(&mut self) {
        self.telemetry_wake.notify();
        cleanup_state_for_shutdown(
            &self.state,
            &self.shutdown_flag,
            &self.tick_stopped,
            &self.tick_wake,
        );
        self.telemetry_wake.notify();
        self.cache.close_shm();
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
        } else if use_virtual {
            std::env::var_os("RTLINK_PREFS_PATH")
                .map(PathBuf::from)
                .filter(|p| !p.as_os_str().is_empty())
        } else {
            prefs::default_prefs_path()
        };

        let telem_path = options.telemetry_shm_path.unwrap_or_else(|| {
            std::env::temp_dir()
                .join("rtlink")
                .join("sessions")
                .join(format!("rtlink-telemetry-{}.shm", std::process::id()))
        });
        let shm_telemetry =
            ShmTelemetryWriter::create(telem_path, rt_shared::shm::DEFAULT_SHM_TELEM_PAYLOAD_CAP)
                .ok();

        let mut initial_state = RtlinkDaemonState::initialize_with_prefs(
            options.profile_path.as_deref(),
            options.scope_shm_path.clone(),
            prefs_path,
        );
        initial_state.command_shm_path = options.command_shm_path.clone();
        if use_virtual {
            initial_state.transport = "virtual".into();
            initial_state.transport_user_set = true;
            let _ = initial_state.ensure_virtual_device();
        }

        let query_cache = Arc::new(LiveQueryCache::new(initial_state.revision, shm_telemetry));
        let state = Arc::new(Mutex::new(initial_state));
        let shutdown_flag = Arc::new(AtomicBool::new(false));
        let tick_stopped = Arc::new(AtomicBool::new(false));
        let tick_wake = Arc::new(TickWake::new());
        let telemetry_wake = Arc::new(TickWake::new());

        let pub_state = Arc::clone(&state);
        let pub_cache = Arc::clone(&query_cache);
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
                    let rev = pub_cache.latest_revision.load(Ordering::Acquire);
                    let fb_seq = pub_cache.latest_feedback_seq.load(Ordering::Acquire);
                    let live = pub_cache.live_activity.load(Ordering::Acquire);
                    let now = Instant::now();
                    if !pub_cache.needs_publish(rev, fb_seq, now, live) {
                        pub_cache.touch_shm_heartbeat();
                        continue;
                    }
                    let pending = if live {
                        pub_state
                            .try_lock()
                            .ok()
                            .map(|g| pub_cache.snapshot_for_tick(&g, Instant::now(), live))
                    } else {
                        pub_state
                            .lock()
                            .ok()
                            .map(|g| pub_cache.snapshot_for_tick(&g, Instant::now(), live))
                    };
                    if let Some(p) = pending {
                        pub_cache.commit_tick_publish(p);
                    }
                }
            });

        let devices = Arc::clone(&state);
        let devices_cache = Arc::clone(&query_cache);
        thread::spawn(move || {
            let hw = HardwareOptions::detect();
            if let Ok(mut guard) = devices.lock()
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
                        .lock()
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

        let tick_state = Arc::clone(&state);
        let tick_cache = Arc::clone(&query_cache);
        let tick_shutdown = Arc::clone(&shutdown_flag);
        let tick_done = Arc::clone(&tick_stopped);
        let tick_wake_loop = Arc::clone(&tick_wake);
        let tick_telem_wake = Arc::clone(&telemetry_wake);
        let scope_shm_for_tick = options.scope_shm_path;
        let _ = thread::Builder::new()
            .name("rtlink-rt-tick".into())
            .spawn(move || {
                let mut live_canfd: Option<crate::canfd::ZlgCanFdChannel> = None;
                let has_direct_sink = sample_sink.is_some();
                let scope_tx = scope_sink::spawn(sample_sink, scope_shm_for_tick);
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
                    if let Ok(mut guard) = tick_state.lock() {
                        let any_active = guard.connected || guard.ensemble.is_connected();
                        idle = !any_active;
                        let pinned = rt_sched.apply(guard.realtime_mode, any_active);
                        let active_sched = rt_sched.active_mode();
                        busy_spin = rt_sched.is_busy_spin();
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
                        guard.track_device_faults();
                        guard.track_gw_calibration_report();

                        let high_rate = guard.high_rate_burst_active();
                        let min_ctrl_hz = if !guard.connected {
                            0.0
                        } else if (guard.supports_pcm_over_pdo()
                            && (guard.audio.has_pdo_stream_work() || guard.band.playing))
                            || guard.sysid_running()
                            || guard.waveform_running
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
                            25.0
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
                        } else if let Some(yt) = &guard.yt_active {
                            if yt.dc_enabled && yt.dc_period_us > 0 {
                                (1_000_000.0 / f64::from(yt.dc_period_us)).clamp(100.0, 1_000.0)
                            } else {
                                guard.configured_sample_hz.clamp(100.0, 1_000.0)
                            }
                        } else if high_rate {
                            500.0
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
                                || guard.scope_shm_path.as_ref().is_some_and(|p| p.is_file())
                                || std::env::temp_dir()
                                    .join("rtscope")
                                    .join("rtscope-daemon.shm")
                                    .is_file();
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
                cache: query_cache,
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

    pub fn shutdown(&self) {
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
        if let Some(cached) = self.inner.cache.try_read_fast() {
            return Ok(cached);
        }
        let guard = self
            .inner
            .state
            .lock()
            .map_err(|_| "通信服务状态锁已损坏")?;
        let built = Arc::new(guard.build_fast_state());
        self.inner.cache.store_fast(
            guard.revision,
            guard.motion_feedback.generation,
            Arc::clone(&built),
        );
        Ok(built)
    }

    pub fn poll_feedback_snapshot(&self) -> Result<Arc<Value>, String> {
        if let Some(cached) = self.inner.cache.try_read_feedback() {
            return Ok(cached);
        }
        let guard = self
            .inner
            .state
            .lock()
            .map_err(|_| "通信服务状态锁已损坏")?;
        let built = Arc::new(guard.build_feedback_state());
        self.inner.cache.store_feedback(
            guard.revision,
            guard.motion_feedback.generation,
            Arc::clone(&built),
        );
        Ok(built)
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

        let res = if action == "records.characteristic" {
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
            || action.starts_with("workflow.")
            || action.starts_with("sound.")
            || action.starts_with("audio.")
            || action.starts_with("band.")
            || action.starts_with("acoustic.")
            || action.starts_with("gravity.")
            || action.starts_with("sysid.")
            || action.starts_with("sdo.")
        {
            if let Ok(guard) = self.inner.state.lock() {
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
    state: &Mutex<RtlinkDaemonState>,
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
