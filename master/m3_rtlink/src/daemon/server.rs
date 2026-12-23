use super::*;
use std::sync::{
    Condvar,
    atomic::{AtomicBool, Ordering},
};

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
pub fn run_daemon(
    port: u16,
    profile_path: Option<&Path>,
    scope_port: Option<u16>,
) -> Result<Value, String> {
    run_daemon_with_options(port, profile_path, scope_port, false)
}

pub fn run_daemon_with_options(
    port: u16,
    profile_path: Option<&Path>,
    scope_port: Option<u16>,
    virtual_mode: bool,
) -> Result<Value, String> {
    let listener =
        TcpListener::bind(("127.0.0.1", port)).map_err(|e| format!("绑定端口失败: {e}"))?;
    let actual_port = listener.local_addr().map_err(|e| e.to_string())?.port();

    let disc = daemon_discovery_file();
    if let Ok(old_bytes) = fs::read(&disc)
        && let Ok(old_doc) = serde_json::from_slice::<Value>(&old_bytes)
        && old_doc["tool"].as_str() == Some("rtlink")
        && let Some(old_port) = old_doc["port"].as_u64().and_then(|p| u16::try_from(p).ok())
        && old_port != actual_port
        && let Ok(mut s) = TcpStream::connect_timeout(
            &SocketAddr::from(([127, 0, 0, 1], old_port)),
            Duration::from_millis(120),
        )
    {
        let _ = s.set_write_timeout(Some(Duration::from_millis(120)));
        let _ = writeln!(
            s,
            "{}",
            json!({"jsonrpc": "2.0", "id": 1, "method": "server.shutdown", "params": {}})
        );
        let _ = s.flush();
        thread::sleep(Duration::from_millis(80));
    }
    let my_pid = std::process::id();
    let _ = fs::write(
        &disc,
        serde_json::to_vec_pretty(&json!({
            "tool": "rtlink",
            "port": actual_port,
            "pid": my_pid
        }))
        .unwrap_or_default(),
    );

    println!(
        "{}",
        json!({"tool": "rtlink", "ready": true, "port": actual_port})
    );
    let _ = std::io::stdout().flush();

    let env_virtual = std::env::var_os("RTLINK_VIRTUAL")
        .is_some_and(|v| matches!(v.to_str(), Some("1" | "true" | "yes")));
    let prefs_path = if virtual_mode || env_virtual {
        std::env::var_os("RTLINK_PREFS_PATH")
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty())
    } else {
        prefs::default_prefs_path()
    };
    let mut initial_state =
        RtlinkDaemonState::initialize_with_prefs(profile_path, scope_port, prefs_path);
    if virtual_mode || env_virtual {
        initial_state.transport = "virtual".into();
        initial_state.transport_user_set = true;
        let _ = initial_state.ensure_virtual_device();
    }
    let state = Arc::new(Mutex::new(initial_state));
    let shutdown_flag = Arc::new(AtomicBool::new(false));
    let tick_stopped = Arc::new(AtomicBool::new(false));
    let tick_wake = Arc::new(TickWake::new());

    let devices = Arc::clone(&state);
    thread::spawn(move || {
        let options = HardwareOptions::detect();
        if let Ok(mut guard) = devices.lock()
            && !guard.connected
        {
            options.apply(&mut guard);
            guard.revision += 1;
        }
    });
    let tick_state = Arc::clone(&state);
    let tick_shutdown = Arc::clone(&shutdown_flag);
    let tick_done = Arc::clone(&tick_stopped);
    let tick_wake_loop = Arc::clone(&tick_wake);
    thread::spawn(move || {
        let mut live_canfd: Option<crate::canfd::ZlgCanFdChannel> = None;
        let scope_tx = scope_stream::spawn(Arc::clone(&tick_state));
        let waiter = crate::transport::duration::DeadlineWaiter::new();
        let mut rt_sched = realtime::RealtimeScheduler::new();
        let mut busy_spin = false;
        let mut last_scope_flush = Instant::now();
        let mut last_owner_check = Instant::now();
        let mut next_deadline = Instant::now();
        let mut idle = true;
        let mut wake_seen = tick_wake_loop.current();
        let disc_watch = disc.clone();

        loop {
            if tick_shutdown.load(Ordering::Acquire) {
                drop(live_canfd);
                tick_done.store(true, Ordering::Release);
                return;
            }
            if last_owner_check.elapsed() >= Duration::from_millis(450) {
                last_owner_check = Instant::now();
                if let Ok(mut state) = tick_state.lock()
                    && state.prefs_dirty
                {
                    state.save_prefs(true);
                }
                if let Ok(bytes) = fs::read(&disc_watch)
                    && let Ok(doc) = serde_json::from_slice::<Value>(&bytes)
                    && let Some(owner_pid) = doc["pid"].as_u64()
                    && owner_pid != u64::from(my_pid)
                {
                    if let Ok(mut state) = tick_state.lock() {
                        state.flush_prefs();
                        state.live_jlink = None;
                        let mut live_ecat = state.live_ethercat.take();
                        state.close_ethercat_session(&mut live_ecat);
                        state.finish_records();
                    }
                    drop(live_canfd);
                    tick_done.store(true, Ordering::Release);
                    std::process::exit(0);
                }
            }
            let now = Instant::now();
            if next_deadline > now {
                let rem = next_deadline - now;
                if idle {
                    let _ = rt_sched.apply(realtime::RealtimeMode::Normal, false);
                    busy_spin = false;
                    if tick_wake_loop.wait_idle(&mut wake_seen, rem.min(Duration::from_millis(20)))
                    {
                        next_deadline = Instant::now();
                        idle = false;
                    }
                } else if busy_spin {
                    rt_sched.wait_until(next_deadline, &tick_shutdown);
                } else {
                    waiter.wait(rem.min(Duration::from_millis(10)));
                }
                continue;
            }

            let mut target_hz = 100.0_f64;
            if let Ok(mut guard) = tick_state.lock() {
                idle = !guard.connected;
                let pinned = rt_sched.apply(guard.realtime_mode, guard.connected);
                busy_spin = rt_sched.is_busy_spin();
                if guard.realtime_core != pinned {
                    guard.realtime_core = pinned;
                    if let Some(core) = pinned {
                        guard.push_log(
                            "info",
                            "rtlink",
                            format!("高性能运行模式已生效 (绑定 CPU 核心 #{core})"),
                        );
                    }
                    guard.revision += 1;
                }
                let mut live_jlink = guard.live_jlink.take();
                let mut live_ethercat = guard.live_ethercat.take();
                guard.tick_hardware(&mut live_jlink, &mut live_canfd, &mut live_ethercat);
                guard.live_jlink = live_jlink;
                guard.live_ethercat = live_ethercat;
                guard.track_device_faults();
                guard.track_gw_calibration_report();

                let high_rate = guard.high_rate_burst_active();
                let min_ctrl_hz = if !guard.connected {
                    0.0
                } else if guard.audio.is_active()
                    || guard.audio.mic_active
                    || guard.midi.playing
                    || guard.midi.is_live_active()
                    || guard.sdo.running()
                    || guard.fault_reset.is_some()
                {
                    200.0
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
                    (2.0 / refresh_s).clamp(100.0, 500.0)
                } else {
                    0.0
                };
                target_hz = if !guard.connected {
                    25.0
                } else if let Some(dev) = &guard.external_device {
                    (1.0 / dev.poll_interval().as_secs_f64()).clamp(100.0, 1_000.0)
                } else if let Some(tchl) = &guard.tchl_active {
                    if tchl.dc_enabled && tchl.dc_period_us > 0 {
                        (1_000_000.0 / f64::from(tchl.dc_period_us)).clamp(100.0, 1_000.0)
                    } else {
                        guard.configured_sample_hz.clamp(100.0, 1_000.0)
                    }
                } else if high_rate {
                    400.0
                } else {
                    guard
                        .configured_sample_hz
                        .max(min_ctrl_hz)
                        .clamp(10.0, 50_000.0)
                };

                let has_rpcs = !guard.pending_scope_rpcs.is_empty();
                let flush_threshold = if high_rate && guard.configured_sample_hz >= 10_000.0 {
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
                    && (has_rpcs
                        || last_scope_flush.elapsed() >= flush_interval
                        || guard.pending_scope_rows.len() >= flush_threshold);
                if flush_rows || has_rpcs {
                    if let Some(port) = guard.resolve_scope_port() {
                        if flush_rows && scope_stream::enqueue(&scope_tx, &mut guard, port) {
                            last_scope_flush = Instant::now();
                        }
                        if has_rpcs {
                            scope_stream::enqueue_rpcs(&scope_tx, &mut guard, port);
                        }
                    } else {
                        if guard.pending_scope_rows.len() > flush_threshold * 4 {
                            guard.pending_scope_rows.clear();
                        }
                        if guard.pending_scope_rpcs.len() > 64 {
                            guard.pending_scope_rpcs.clear();
                        }
                    }
                }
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

    let active_clients = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    for incoming in listener.incoming() {
        let Ok(stream) = incoming else {
            continue;
        };
        if active_clients.load(Ordering::Acquire) >= 64 {
            drop(stream);
            continue;
        }
        active_clients.fetch_add(1, Ordering::AcqRel);
        let clients = Arc::clone(&active_clients);
        let shared = Arc::clone(&state);
        let shutdown = Arc::clone(&shutdown_flag);
        let stopped = Arc::clone(&tick_stopped);
        let wake = Arc::clone(&tick_wake);
        thread::spawn(move || {
            struct ClientGuard(Arc<std::sync::atomic::AtomicUsize>);
            impl Drop for ClientGuard {
                fn drop(&mut self) {
                    self.0.fetch_sub(1, Ordering::AcqRel);
                }
            }
            let _guard = ClientGuard(clients);
            handle_client(stream, shared, shutdown, stopped, wake);
        });
    }
    Ok(json!({"status": "stopped"}))
}

fn handle_client(
    stream: TcpStream,
    state: Arc<Mutex<RtlinkDaemonState>>,
    shutdown: Arc<AtomicBool>,
    tick_stopped: Arc<AtomicBool>,
    tick_wake: Arc<TickWake>,
) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    while let Ok(n) = rt_shared::fs_util::read_bounded_line(
        &mut reader,
        &mut line,
        rt_shared::fs_util::MAX_RPC_LINE_BYTES,
    ) {
        if n == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let resp = match serde_json::from_str::<Value>(trimmed) {
            Ok(req) => {
                if req["method"] == "server.shutdown" {
                    shutdown.store(true, Ordering::Release);
                    tick_wake.notify();
                    let wait_start = Instant::now();
                    while !tick_stopped.load(Ordering::Acquire)
                        && wait_start.elapsed() < Duration::from_millis(250)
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
                        guard.finish_records();
                        guard.flush_prefs();
                    }
                    let ack = json!({"jsonrpc": "2.0", "id": req["id"], "result": {"ok": true}});
                    let _ = writeln!(writer, "{ack}");
                    let _ = writer.flush();
                    std::process::exit(0);
                }
                if matches!(
                    req["method"].as_str(),
                    Some("update.transfer" | "device.erase_backup")
                ) {
                    let need_wait = state
                        .lock()
                        .map(|g| g.mbox_release_requested)
                        .unwrap_or(false);
                    if need_wait {
                        thread::sleep(Duration::from_millis(50));
                    }
                }
                if req["method"] == "records.characteristic" {
                    records::characteristics::dispatch(&state, &req)
                } else if req["method"] == "device.clear_fault" {
                    fault_reset::dispatch(&state, &req)
                } else if matches!(
                    req["method"].as_str(),
                    Some("update.transfer" | "device.erase_backup")
                ) && req["params"]["streamProgress"] == true
                {
                    flash_progress::dispatch(&state, &req, &mut writer)
                } else {
                    let out = sdo::dispatch(&state, &req);
                    if let Some(m) = req["method"].as_str()
                        && (matches!(
                            m,
                            "device.connect"
                                | "device.toggle"
                                | "device.enable"
                                | "device.disable"
                                | "device.configure"
                                | "device.load_description"
                                | "device.reboot"
                        ) || m.starts_with("pdo.")
                            || m.starts_with("workflow.")
                            || m.starts_with("sound.")
                            || m.starts_with("audio.")
                            || m.starts_with("gravity.")
                            || m.starts_with("sdo."))
                    {
                        tick_wake.notify();
                    }
                    out
                }
            }
            Err(e) => {
                let err = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": {"code": -32700, "message": e.to_string()}
                });
                if let Ok(mut bytes) = serde_json::to_vec(&err) {
                    bytes.push(b'\n');
                    let _ = writer.write_all(&bytes);
                }
                break;
            }
        };
        if let Ok(mut bytes) = serde_json::to_vec(&resp) {
            bytes.push(b'\n');
            if writer.write_all(&bytes).is_err() {
                break;
            }
        }
    }
}
