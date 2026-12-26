use super::*;

#[test]
fn concurrent_read_and_write_forward_through_host() {
    let id = SessionIdentity::jlink(Some(999_999_991), 4000, "TEST_MCU");
    let host = SessionShareHost::start_daemon(
        id,
        "rtlink connect",
        SessionExtras {
            interface: Some("swd".into()),
            slave: None,
            speed_khz: Some(4000),
            elf: Some("test.elf".into()),
            profile: None,
        },
    )
    .unwrap();
    let active = ping_session(&host.info().shm_path).unwrap();
    assert_eq!(active.extras.elf.as_deref(), Some("test.elf"));
    let mem = Arc::new(Mutex::new(vec![0x11u8, 0x22, 0x33, 0x44]));
    let mem_worker = mem.clone();
    let running = Arc::new(AtomicBool::new(true));
    let run_flag = running.clone();
    let host_arc = Arc::new(host);
    let host_srv = host_arc.clone();
    let lease_cycles = Arc::new(AtomicU64::new(0));
    let lease_counter = lease_cycles.clone();
    let srv = thread::spawn(move || {
        while run_flag.load(Ordering::Relaxed) && !host_srv.disconnect_requested() {
            if let Some(mut lease) = host_srv.take_lease_request() {
                host_srv.begin_lease(lease.caller_pid());
                lease.acknowledge_and_wait_release();
                host_srv.end_lease();
                lease.notify_resumed();
                lease_counter.fetch_add(1, Ordering::Relaxed);
                continue;
            }
            host_srv.service_memory(
                |addr, len| {
                    let buf = mem_worker.lock().unwrap();
                    let start = (addr - 0x2000_0000) as usize;
                    Ok(buf[start..start + len].to_vec())
                },
                |addr, bytes| {
                    let mut buf = mem_worker.lock().unwrap();
                    let start = (addr - 0x2000_0000) as usize;
                    buf[start..start + bytes.len()].copy_from_slice(bytes);
                    Ok(())
                },
            );
            thread::sleep(Duration::from_millis(5));
        }
    });
    let read_back = read_memory_shared(&active, 0x2000_0000, 4, None).unwrap();
    assert_eq!(read_back, vec![0x11, 0x22, 0x33, 0x44]);
    let batch = read_memory_batch_shared(
        &active,
        &[
            MemoryReadSpan {
                address: 0x2000_0000,
                len: 2,
            },
            MemoryReadSpan {
                address: 0x2000_0002,
                len: 2,
            },
        ],
    )
    .unwrap();
    assert_eq!(batch, vec![vec![0x11, 0x22], vec![0x33, 0x44]]);
    write_memory_shared(&active, "unit-writer", 0x2000_0000, &[0xAA, 0xBB]).unwrap();
    {
        let _lease = acquire_exclusive_lease(&active, "unit-pdo").unwrap();
        let during = ping_session(&active.shm_path).unwrap();
        assert!(!during.allow_shared_reads);
    }
    thread::sleep(Duration::from_millis(25));
    assert_eq!(lease_cycles.load(Ordering::Relaxed), 1);
    let read_after = read_memory_shared(&active, 0x2000_0000, 4, None).unwrap();
    assert_eq!(read_after, vec![0xAA, 0xBB, 0x33, 0x44]);
    disconnect_session(&active).unwrap();
    running.store(false, Ordering::Relaxed);
    srv.join().unwrap();
}

#[test]
fn concurrent_ethercat_sdo_read_and_write_forward_through_host() {
    let nic = "\\Device\\NPF_{UNIT_TEST_ECAT_991}";
    let id = SessionIdentity::ethercat(nic, 1, 1000);
    let host = SessionShareHost::start_daemon(
        id,
        "rtlink connect",
        SessionExtras {
            interface: Some(nic.into()),
            slave: Some(1),
            speed_khz: None,
            elf: None,
            profile: None,
        },
    )
    .unwrap();
    let active = find_ethercat_session(nic, 2).unwrap();
    assert_eq!(extract_ethercat_interface(&active).as_deref(), Some(nic));
    assert_eq!(extract_ethercat_slave(&active), Some(1));

    let sdo_store = Arc::new(Mutex::new(std::collections::HashMap::<
        (u16, u16, u8),
        Vec<u8>,
    >::new()));
    sdo_store
        .lock()
        .unwrap()
        .insert((1, 0x6041, 0), vec![0x37, 0x02]);
    let store_worker = sdo_store.clone();
    let running = Arc::new(AtomicBool::new(true));
    let run_flag = running.clone();
    let host_arc = Arc::new(host);
    let host_srv = host_arc.clone();
    let srv = thread::spawn(move || {
        while run_flag.load(Ordering::Relaxed) && !host_srv.disconnect_requested() {
            host_srv.service_ethercat(|slave, index, sub, write_opt| match write_opt {
                None => store_worker
                    .lock()
                    .unwrap()
                    .get(&(slave, index, sub))
                    .cloned()
                    .ok_or_else(|| "SDO object not found".to_owned()),
                Some(bytes) => {
                    store_worker
                        .lock()
                        .unwrap()
                        .insert((slave, index, sub), bytes.to_vec());
                    Ok(Vec::new())
                }
            });
            thread::sleep(Duration::from_millis(4));
        }
    });

    let status = read_sdo_shared(&active, 1, 0x6041, 0).unwrap();
    assert_eq!(status, vec![0x37, 0x02]);
    write_sdo_shared(&active, "unit-ecat-writer", 1, 0x6040, 0, &[0x0F, 0x00]).unwrap();
    let cw = read_sdo_shared(&active, 1, 0x6040, 0).unwrap();
    assert_eq!(cw, vec![0x0F, 0x00]);
    disconnect_session(&active).unwrap();
    running.store(false, Ordering::Relaxed);
    srv.join().unwrap();
}

#[test]
fn cross_process_lease_grants_exclusive_access_to_lessee_without_deadlock() {
    let id = SessionIdentity::jlink(Some(999_999_992), 4000, "HPM5E31xGNx");
    let host = SessionShareHost::start_daemon(
        id.clone(),
        "rtlink connect",
        SessionExtras {
            interface: Some("jtag".into()),
            slave: None,
            speed_khz: Some(4000),
            elf: Some("motor_drive.elf".into()),
            profile: None,
        },
    )
    .unwrap();
    let fake_daemon_pid = std::process::id().wrapping_add(10_000);
    if let Ok(mut g) = host.inner.info.lock() {
        g.pid = fake_daemon_pid;
    }
    host.restore_session_file();

    let blocked_before = ensure_exclusive_access(&id);
    assert!(blocked_before.is_err());

    let active = ping_session(&host.info().shm_path).unwrap();
    assert_eq!(active.pid, fake_daemon_pid);

    let running = Arc::new(AtomicBool::new(true));
    let run_flag = running.clone();
    let host_arc = Arc::new(host);
    let host_srv = host_arc.clone();
    let srv = thread::spawn(move || {
        while run_flag.load(Ordering::Relaxed) && !host_srv.disconnect_requested() {
            if let Some(mut lease) = host_srv.take_lease_request() {
                host_srv.begin_lease(lease.caller_pid());
                lease.acknowledge_and_wait_release();
                host_srv.end_lease();
                lease.notify_resumed();
                continue;
            }
            thread::sleep(Duration::from_millis(4));
        }
    });

    {
        let _lease = acquire_exclusive_lease(&active, "rtlink pdo").unwrap();
        let during = ping_session(&active.shm_path).unwrap();
        assert!(!during.allow_shared_reads);
        assert_eq!(during.leased_to_pid, Some(std::process::id()));
        ensure_exclusive_access(&id).expect("lessee PID must pass ensure_exclusive_access");
    }

    thread::sleep(Duration::from_millis(25));
    let blocked_after = ensure_exclusive_access(&id);
    assert!(blocked_after.is_err());

    if let Ok(mut g) = host_arc.inner.info.lock() {
        g.pid = std::process::id();
    }
    host_arc.restore_session_file();
    disconnect_session(&active).unwrap();
    running.store(false, Ordering::Relaxed);
    srv.join().unwrap();
}
