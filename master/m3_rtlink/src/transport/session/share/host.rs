use super::*;

struct ActiveLeaseChannel {
    token: u64,
    release_tx: SyncSender<()>,
    resumed_rx: Receiver<()>,
}

struct HostInner {
    info: Mutex<ActiveSessionInfo>,
    supports_lease: bool,
    disconnect_requested: AtomicBool,
    next_lease_token: AtomicU64,
    lease_jobs: Mutex<VecDeque<LeaseHandle>>,
    active_lease: Mutex<Option<ActiveLeaseChannel>>,
    memory_jobs: Mutex<VecDeque<MemoryJob>>,
    sdo_jobs: Mutex<VecDeque<SdoJob>>,
    external_writes: Mutex<VecDeque<(CallerIdentity, WriteOp)>>,
    wake: (Mutex<u64>, Condvar),
    stop: AtomicBool,
}

impl HostInner {
    fn notify_activity(&self) {
        let mut guard = self.wake.0.lock().unwrap_or_else(|e| e.into_inner());
        *guard = guard.wrapping_add(1);
        self.wake.1.notify_all();
    }

    fn has_pending_activity(&self) -> bool {
        self.disconnect_requested.load(Ordering::Relaxed)
            || self.stop.load(Ordering::Relaxed)
            || self.lease_jobs.lock().is_ok_and(|q| !q.is_empty())
            || self.memory_jobs.lock().is_ok_and(|q| !q.is_empty())
            || self.sdo_jobs.lock().is_ok_and(|q| !q.is_empty())
            || self.external_writes.lock().is_ok_and(|q| !q.is_empty())
    }
}

pub struct SessionShareHost {
    inner: Arc<HostInner>,
    file_path: PathBuf,
    worker: Option<JoinHandle<()>>,
}

impl SessionShareHost {
    pub fn start(
        identity: SessionIdentity,
        owner: impl Into<String>,
        allow_shared_reads: bool,
    ) -> Result<Self, String> {
        Self::start_full(
            identity,
            owner,
            allow_shared_reads,
            SessionExtras::default(),
            false,
        )
    }

    pub fn start_with_extras(
        identity: SessionIdentity,
        owner: impl Into<String>,
        allow_shared_reads: bool,
        extras: SessionExtras,
    ) -> Result<Self, String> {
        Self::start_full(identity, owner, allow_shared_reads, extras, false)
    }

    pub fn start_daemon(
        identity: SessionIdentity,
        owner: impl Into<String>,
        extras: SessionExtras,
    ) -> Result<Self, String> {
        Self::start_full(identity, owner, true, extras, true)
    }

    fn start_full(
        identity: SessionIdentity,
        owner: impl Into<String>,
        allow_shared_reads: bool,
        extras: SessionExtras,
        supports_lease: bool,
    ) -> Result<Self, String> {
        let shm_file = session_shm_file_for(&identity.key);
        let server =
            rt_shared::shm::ShmCommandServer::create_with_caps(&shm_file, 512, 524_288, 524_288)?;
        let shm_path = shm_file.display().to_string();
        let info = ActiveSessionInfo {
            identity: identity.clone(),
            owner: owner.into(),
            pid: std::process::id(),
            shm_path,
            allow_shared_reads,
            leased_to_pid: None,
            extras,
        };
        let file_path = session_file_for(&identity.key);
        if let Ok(json_bytes) = serde_json::to_vec_pretty(&info) {
            let _ = fs::write(&file_path, json_bytes);
        }
        let inner = Arc::new(HostInner {
            info: Mutex::new(info),
            supports_lease,
            disconnect_requested: AtomicBool::new(false),
            next_lease_token: AtomicU64::new(1),
            lease_jobs: Mutex::new(VecDeque::new()),
            active_lease: Mutex::new(None),
            memory_jobs: Mutex::new(VecDeque::new()),
            sdo_jobs: Mutex::new(VecDeque::new()),
            external_writes: Mutex::new(VecDeque::new()),
            wake: (Mutex::new(0), Condvar::new()),
            stop: AtomicBool::new(false),
        });
        let thread_inner = Arc::clone(&inner);
        let worker = thread::spawn(move || {
            server.serve_raw(&thread_inner.stop, |raw, _| {
                let resp = handle_request(raw, &thread_inner);
                serde_json::to_vec(&resp).map_err(|e| e.to_string())
            });
        });
        Ok(Self {
            inner,
            file_path,
            worker: Some(worker),
        })
    }

    pub fn info(&self) -> ActiveSessionInfo {
        self.inner
            .info
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|e| e.into_inner().clone())
    }

    pub fn set_allow_shared_reads(&self, allow: bool) {
        if let Ok(mut guard) = self.inner.info.lock() {
            guard.allow_shared_reads = allow;
        }
    }

    pub fn begin_lease(&self, caller_pid: u32) {
        if let Ok(mut guard) = self.inner.info.lock() {
            guard.allow_shared_reads = false;
            guard.leased_to_pid = Some(caller_pid);
        }
        self.restore_session_file();
    }

    pub fn end_lease(&self) {
        if let Ok(mut guard) = self.inner.info.lock() {
            guard.leased_to_pid = None;
            guard.allow_shared_reads = true;
        }
        self.restore_session_file();
    }

    pub fn restore_session_file(&self) {
        let info = self.info();
        if let Ok(json_bytes) = serde_json::to_vec_pretty(&info) {
            let _ = fs::write(&self.file_path, json_bytes);
        }
    }

    pub fn disconnect_requested(&self) -> bool {
        self.inner.disconnect_requested.load(Ordering::Relaxed)
    }

    pub fn take_lease_request(&self) -> Option<LeaseHandle> {
        self.inner.lease_jobs.lock().ok()?.pop_front()
    }

    pub fn take_external_writes(&self) -> Vec<(CallerIdentity, WriteOp)> {
        let Ok(mut guard) = self.inner.external_writes.lock() else {
            return Vec::new();
        };
        guard.drain(..).collect()
    }

    pub fn wait_for_activity(&self, timeout: Duration) {
        if self.inner.has_pending_activity() {
            return;
        }
        let guard = self.inner.wake.0.lock().unwrap_or_else(|e| e.into_inner());
        if self.inner.has_pending_activity() {
            return;
        }
        let _ = self.inner.wake.1.wait_timeout(guard, timeout);
    }

    pub fn service_memory(
        &self,
        mut read_fn: impl FnMut(u32, usize) -> Result<Vec<u8>, String>,
        mut write_fn: impl FnMut(u32, &[u8]) -> Result<(), String>,
    ) {
        let jobs: Vec<MemoryJob> = {
            let Ok(mut guard) = self.inner.memory_jobs.lock() else {
                return;
            };
            guard.drain(..).collect()
        };
        for job in jobs {
            match job {
                MemoryJob::Read {
                    address,
                    len,
                    reply,
                } => {
                    let _ = reply.send(read_fn(address, len));
                }
                MemoryJob::ReadBatch { spans, reply } => {
                    let mut out = Vec::with_capacity(spans.len());
                    let mut err_opt = None;
                    for sp in spans {
                        match read_fn(sp.address, sp.len) {
                            Ok(bytes) => out.push(bytes),
                            Err(e) => {
                                err_opt = Some(e);
                                break;
                            }
                        }
                    }
                    let _ = reply.send(match err_opt {
                        Some(e) => Err(e),
                        None => Ok(out),
                    });
                }
                MemoryJob::Write {
                    caller,
                    address,
                    bytes,
                    reply,
                } => {
                    let res = write_fn(address, &bytes);
                    if res.is_ok()
                        && let Ok(mut ext) = self.inner.external_writes.lock()
                    {
                        ext.push_back((caller, WriteOp::WriteMemory { address, bytes }));
                    }
                    let _ = reply.send(res);
                }
            }
        }
    }

    pub fn service_ethercat(
        &self,
        mut handler: impl FnMut(u16, u16, u8, Option<&[u8]>) -> Result<Vec<u8>, String>,
    ) {
        let jobs: Vec<SdoJob> = {
            let Ok(mut guard) = self.inner.sdo_jobs.lock() else {
                return;
            };
            guard.drain(..).collect()
        };
        for job in jobs {
            match job {
                SdoJob::Read {
                    slave,
                    index,
                    subindex,
                    reply,
                } => {
                    let _ = reply.send(handler(slave, index, subindex, None));
                }
                SdoJob::Write {
                    caller,
                    slave,
                    index,
                    subindex,
                    bytes,
                    reply,
                } => {
                    let res = handler(slave, index, subindex, Some(&bytes)).map(|_| ());
                    if res.is_ok()
                        && let Ok(mut ext) = self.inner.external_writes.lock()
                    {
                        ext.push_back((
                            caller,
                            WriteOp::WriteSdo {
                                slave,
                                index,
                                subindex,
                                bytes,
                            },
                        ));
                    }
                    let _ = reply.send(res);
                }
            }
        }
    }

    pub fn service_ethercat_master(&self, master: &mut crate::transport::ethercat::Master) {
        self.service_ethercat(|sl, idx, sub, write_opt| match write_opt {
            None => master.sdo_read(sl, idx, sub),
            Some(bytes) => master.sdo_write(sl, idx, sub, bytes).map(|()| Vec::new()),
        });
    }
}

impl Drop for SessionShareHost {
    fn drop(&mut self) {
        self.inner.stop.store(true, Ordering::Release);
        self.inner.notify_activity();
        if let Ok(bytes) = fs::read(&self.file_path)
            && let Ok(saved) = serde_json::from_slice::<ActiveSessionInfo>(&bytes)
            && saved.pid == std::process::id()
        {
            let _ = fs::remove_file(&self.file_path);
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn handle_request(raw: &[u8], host: &HostInner) -> ShareResponse {
    let current_info = host
        .info
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|e| e.into_inner().clone());
    match serde_json::from_slice::<ShareRequest>(raw) {
        Ok(ShareRequest::Ping) => ShareResponse::Pong(Box::new(current_info)),
        Ok(ShareRequest::Disconnect) => {
            if host.supports_lease {
                host.disconnect_requested.store(true, Ordering::Relaxed);
                host.stop.store(true, Ordering::Release);
                host.notify_activity();
                ShareResponse::Ack
            } else {
                ShareResponse::Error(
                    crate::transport::tr(
                        "Active session is managed by an external host application; close or disconnect it from that application",
                        "当前会话由外部宿主程序持有, 请在该程序中关闭或断开连接",
                    )
                    .into(),
                )
            }
        }
        Ok(ShareRequest::AcquireLease { caller }) => {
            if !host.supports_lease {
                return ShareResponse::Error(if crate::transport::is_zh() {
                    format!(
                        "当前连接由 {} (PID {}) 持有, 不支持独占切换",
                        current_info.owner, current_info.pid
                    )
                } else {
                    format!(
                        "Session is currently held by {} (PID {}) and cannot yield exclusive lease",
                        current_info.owner, current_info.pid
                    )
                });
            }
            if current_info.leased_to_pid.is_some() {
                return ShareResponse::Error("Session is already leased".into());
            }
            let token = host.next_lease_token.fetch_add(1, Ordering::Relaxed).max(1);
            let (ack_tx, ack_rx) = mpsc::sync_channel(1);
            let (release_tx, release_rx) = mpsc::sync_channel(1);
            let (resumed_tx, resumed_rx) = mpsc::sync_channel(1);
            if let Ok(mut active) = host.active_lease.lock() {
                *active = Some(ActiveLeaseChannel {
                    token,
                    release_tx,
                    resumed_rx,
                });
            } else {
                return ShareResponse::Error("Lease channel unavailable".into());
            }
            if let Ok(mut queue) = host.lease_jobs.lock() {
                queue.push_back(LeaseHandle {
                    caller_pid: caller.pid,
                    ack_tx: Some(ack_tx),
                    release_rx,
                    resumed_tx: Some(resumed_tx),
                });
            } else {
                return ShareResponse::Error("Lease queue unavailable".into());
            }
            host.notify_activity();
            match ack_rx.recv_timeout(Duration::from_secs(5)) {
                Ok(()) => ShareResponse::LeaseGranted { token },
                Err(_) => {
                    if let Ok(mut active) = host.active_lease.lock()
                        && active.as_ref().is_some_and(|a| a.token == token)
                    {
                        *active = None;
                    }
                    ShareResponse::Error("Timed out waiting for exclusive lease".into())
                }
            }
        }
        Ok(ShareRequest::ReleaseLease { token }) => {
            let chan_opt = host.active_lease.lock().ok().and_then(|mut guard| {
                if guard.as_ref().is_some_and(|a| a.token == token) {
                    guard.take()
                } else {
                    None
                }
            });
            if let Some(chan) = chan_opt {
                let _ = chan.release_tx.send(());
                let _ = chan.resumed_rx.recv_timeout(Duration::from_secs(8));
            }
            ShareResponse::Ack
        }
        Ok(ShareRequest::ReadSdo {
            slave,
            index,
            subindex,
        }) => {
            if !current_info.allow_shared_reads {
                ShareResponse::Error(
                    crate::transport::tr(
                        "Session is temporarily in exclusive mode; concurrent SDO reads unavailable",
                        "当前会话处于独占操作状态, 暂不支持共享 SDO 读取",
                    )
                    .into(),
                )
            } else {
                let (tx, rx) = mpsc::sync_channel(1);
                if let Ok(mut queue) = host.sdo_jobs.lock() {
                    queue.push_back(SdoJob::Read {
                        slave,
                        index,
                        subindex,
                        reply: tx,
                    });
                }
                host.notify_activity();
                match rx.recv_timeout(Duration::from_secs(4)) {
                    Ok(Ok(bytes)) => ShareResponse::Sdo(bytes),
                    Ok(Err(err)) => ShareResponse::Error(err),
                    Err(_) => ShareResponse::Error(
                        crate::transport::tr(
                            "Timed out waiting for session host to read EtherCAT SDO",
                            "等待宿主会话读取 EtherCAT SDO 超时",
                        )
                        .into(),
                    ),
                }
            }
        }
        Ok(ShareRequest::ReadMemory { address, len }) => {
            if !current_info.allow_shared_reads {
                ShareResponse::Error(
                    crate::transport::tr(
                        "Session is temporarily in exclusive mode; concurrent memory reads unavailable",
                        "当前会话处于独占操作状态, 暂不支持共享内存读取",
                    )
                    .into(),
                )
            } else if len == 0 || len > SHARED_MEMORY_CHUNK_MAX {
                ShareResponse::Error(format!(
                    "Shared memory read size must be within 1..={SHARED_MEMORY_CHUNK_MAX}"
                ))
            } else {
                let (tx, rx) = mpsc::sync_channel(1);
                if let Ok(mut queue) = host.memory_jobs.lock() {
                    queue.push_back(MemoryJob::Read {
                        address,
                        len,
                        reply: tx,
                    });
                }
                host.notify_activity();
                match rx.recv_timeout(Duration::from_secs(4)) {
                    Ok(Ok(bytes)) => ShareResponse::Memory(bytes),
                    Ok(Err(err)) => ShareResponse::Error(err),
                    Err(_) => ShareResponse::Error(
                        crate::transport::tr(
                            "Timed out waiting for session host to read memory",
                            "等待宿主会话读取内存超时",
                        )
                        .into(),
                    ),
                }
            }
        }
        Ok(ShareRequest::ReadMemoryBatch { spans }) => {
            let total_bytes: usize = spans.iter().map(|s| s.len).sum();
            if !current_info.allow_shared_reads {
                ShareResponse::Error(
                    crate::transport::tr(
                        "Session is temporarily in exclusive mode; concurrent memory reads unavailable",
                        "当前会话处于独占操作状态, 暂不支持共享内存读取",
                    )
                    .into(),
                )
            } else if spans.is_empty()
                || spans.len() > 512
                || total_bytes > SHARED_MEMORY_CHUNK_MAX * 2
                || spans
                    .iter()
                    .any(|s| s.len == 0 || s.len > SHARED_MEMORY_CHUNK_MAX)
            {
                ShareResponse::Error("Invalid shared batch memory read spans".into())
            } else {
                let (tx, rx) = mpsc::sync_channel(1);
                if let Ok(mut queue) = host.memory_jobs.lock() {
                    queue.push_back(MemoryJob::ReadBatch { spans, reply: tx });
                }
                host.notify_activity();
                match rx.recv_timeout(Duration::from_secs(4)) {
                    Ok(Ok(chunks)) => ShareResponse::MemoryBatch(chunks),
                    Ok(Err(err)) => ShareResponse::Error(err),
                    Err(_) => ShareResponse::Error(
                        crate::transport::tr(
                            "Timed out waiting for session host to read memory batch",
                            "等待宿主会话批量读取内存超时",
                        )
                        .into(),
                    ),
                }
            }
        }
        Ok(ShareRequest::Write { caller, op }) => match op {
            WriteOp::ReleaseForFlash => {
                if let Ok(mut ext) = host.external_writes.lock() {
                    ext.push_back((caller, WriteOp::ReleaseForFlash));
                }
                host.notify_activity();
                ShareResponse::Ack
            }
            WriteOp::WriteMemory { address, bytes } => {
                if !current_info.allow_shared_reads {
                    ShareResponse::Error(
                        crate::transport::tr(
                            "Session is temporarily in exclusive mode; concurrent memory writes unavailable",
                            "当前会话处于独占操作状态, 暂不支持共享内存写入",
                        )
                        .into(),
                    )
                } else if bytes.is_empty() || bytes.len() > SHARED_MEMORY_CHUNK_MAX {
                    ShareResponse::Error(
                        crate::transport::tr(
                            "Invalid shared memory write length",
                            "共享内存写入长度无效",
                        )
                        .into(),
                    )
                } else {
                    let (tx, rx) = mpsc::sync_channel(1);
                    if let Ok(mut queue) = host.memory_jobs.lock() {
                        queue.push_back(MemoryJob::Write {
                            caller,
                            address,
                            bytes,
                            reply: tx,
                        });
                    }
                    host.notify_activity();
                    match rx.recv_timeout(Duration::from_secs(4)) {
                        Ok(Ok(())) => ShareResponse::Ack,
                        Ok(Err(err)) => ShareResponse::Error(err),
                        Err(_) => ShareResponse::Error(
                            crate::transport::tr(
                                "Timed out waiting for session host to write memory",
                                "等待宿主会话写入内存超时",
                            )
                            .into(),
                        ),
                    }
                }
            }
            WriteOp::WriteSdo {
                slave,
                index,
                subindex,
                bytes,
            } => {
                if !current_info.allow_shared_reads {
                    ShareResponse::Error(
                        crate::transport::tr(
                            "Session is temporarily in exclusive mode; concurrent SDO writes unavailable",
                            "当前会话处于独占操作状态, 暂不支持共享 SDO 写入",
                        )
                        .into(),
                    )
                } else if bytes.is_empty() || bytes.len() > SHARED_MEMORY_CHUNK_MAX {
                    ShareResponse::Error(
                        crate::transport::tr(
                            "Invalid shared SDO write length",
                            "共享 SDO 写入长度无效",
                        )
                        .into(),
                    )
                } else {
                    let (tx, rx) = mpsc::sync_channel(1);
                    if let Ok(mut queue) = host.sdo_jobs.lock() {
                        queue.push_back(SdoJob::Write {
                            caller,
                            slave,
                            index,
                            subindex,
                            bytes,
                            reply: tx,
                        });
                    }
                    host.notify_activity();
                    match rx.recv_timeout(Duration::from_secs(4)) {
                        Ok(Ok(())) => ShareResponse::Ack,
                        Ok(Err(err)) => ShareResponse::Error(err),
                        Err(_) => ShareResponse::Error(
                            crate::transport::tr(
                                "Timed out waiting for session host to write EtherCAT SDO",
                                "等待宿主会话写入 EtherCAT SDO 超时",
                            )
                            .into(),
                        ),
                    }
                }
            }
        },
        Err(err) => ShareResponse::Error(format!("Request parse error: {err}")),
    }
}

#[cfg(test)]
mod tests;
