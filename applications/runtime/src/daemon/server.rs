use super::*;
pub fn run_daemon(
    port: u16,
    profile_path: Option<&Path>,
    scope_port: Option<u16>,
) -> Result<Value, String> {
    let listener =
        TcpListener::bind(("127.0.0.1", port)).map_err(|e| format!("绑定端口失败: {e}"))?;
    let actual_port = listener.local_addr().map_err(|e| e.to_string())?.port();

    let disc = daemon_discovery_file();
    if let Ok(old_bytes) = fs::read(&disc)
        && let Ok(old_doc) = serde_json::from_slice::<Value>(&old_bytes)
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

    let mut initial_state = RtlinkDaemonState::initialize(profile_path, scope_port);
    if std::env::var_os("RTLINK_VIRTUAL")
        .is_some_and(|v| matches!(v.to_str(), Some("1" | "true" | "yes")))
    {
        initial_state.transport = "virtual".into();
        initial_state.transport_user_set = true;
        let _ = initial_state.ensure_virtual_device();
    }
    let state = Arc::new(Mutex::new(initial_state));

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
    thread::spawn(move || {
        let mut live_canfd: Option<crate::canfd::ZlgCanFdChannel> = None;
        let scope_tx = scope_stream::spawn(Arc::clone(&tick_state));
        let mut last_scope_flush = Instant::now();
        let mut last_owner_check = Instant::now();
        let mut next_deadline = Instant::now();
        let mut idle = true;
        let disc_watch = disc.clone();

        loop {
            if last_owner_check.elapsed() >= Duration::from_millis(450) {
                last_owner_check = Instant::now();
                if let Ok(bytes) = fs::read(&disc_watch)
                    && let Ok(doc) = serde_json::from_slice::<Value>(&bytes)
                    && let Some(owner_pid) = doc["pid"].as_u64()
                    && owner_pid != u64::from(my_pid)
                {
                    if let Ok(mut state) = tick_state.lock() {
                        state.live_jlink = None;
                        let mut live_ecat = state.live_ethercat.take();
                        state.close_ethercat_session(&mut live_ecat);
                    }
                    drop(live_canfd);
                    std::process::exit(0);
                }
            }
            let now = Instant::now();
            if next_deadline > now {
                let rem = next_deadline - now;
                if idle {
                    thread::sleep(rem);
                } else if rem > Duration::from_millis(2) {
                    thread::sleep(rem - Duration::from_millis(1));
                } else if rem > Duration::from_micros(80) {
                    thread::yield_now();
                }
                continue;
            }

            let mut target_hz = 100.0_f64;
            if let Ok(mut guard) = tick_state.lock() {
                idle = !guard.connected;
                let mut live_jlink = guard.live_jlink.take();
                let mut live_ethercat = guard.live_ethercat.take();
                guard.tick_hardware(&mut live_jlink, &mut live_canfd, &mut live_ethercat);
                guard.live_jlink = live_jlink;
                guard.live_ethercat = live_ethercat;
                guard.track_device_faults();

                let high_rate = guard.high_rate_burst_active();
                target_hz = if !guard.connected {
                    25.0
                } else if let Some(tchl) = &guard.tchl_active {
                    if tchl.dc_enabled && tchl.dc_period_us > 0 {
                        (1_000_000.0 / f64::from(tchl.dc_period_us)).clamp(100.0, 1_000.0)
                    } else {
                        guard.configured_sample_hz.clamp(100.0, 1_000.0)
                    }
                } else if high_rate {
                    400.0
                } else {
                    guard.configured_sample_hz.clamp(10.0, 50_000.0)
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
                        guard.pending_scope_rows.clear();
                        guard.pending_scope_rpcs.clear();
                    }
                }
            }

            let step = Duration::from_secs_f64((1.0 / target_hz).clamp(0.000_020, 0.050));
            let after = Instant::now();
            next_deadline = if next_deadline + step > after {
                next_deadline + step
            } else {
                after + Duration::from_micros(20)
            };
        }
    });

    for incoming in listener.incoming() {
        let Ok(stream) = incoming else {
            continue;
        };
        let shared = Arc::clone(&state);
        thread::spawn(move || handle_client(stream, shared));
    }
    Ok(json!({"status": "stopped"}))
}

fn handle_client(stream: TcpStream, state: Arc<Mutex<RtlinkDaemonState>>) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let reader = BufReader::new(stream);
    for line in reader.lines() {
        let Ok(line) = line else {
            break;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let resp = match serde_json::from_str::<Value>(trimmed) {
            Ok(req) => {
                if req["method"].as_str() == Some("server.shutdown") {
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
                    }
                    let ack = json!({"jsonrpc": "2.0", "id": req["id"], "result": {"ok": true}});
                    let _ = writeln!(writer, "{ack}");
                    let _ = writer.flush();
                    std::process::exit(0);
                }
                if matches!(
                    req["method"].as_str(),
                    Some("conn.flash" | "conn.erase_backup")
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
                } else if req["method"] == "conn.clear_fault" {
                    fault_reset::dispatch(&state, &req)
                } else if matches!(
                    req["method"].as_str(),
                    Some("conn.flash" | "conn.erase_backup")
                ) && req["params"]["streamProgress"] == true
                {
                    flash_progress::dispatch(&state, &req, &mut writer)
                } else {
                    parameters::dispatch(&state, &req)
                }
            }
            Err(e) => json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": {"code": -32700, "message": e.to_string()}
            }),
        };
        if let Ok(mut bytes) = serde_json::to_vec(&resp) {
            bytes.push(b'\n');
            if writer.write_all(&bytes).is_err() {
                break;
            }
        }
    }
}
