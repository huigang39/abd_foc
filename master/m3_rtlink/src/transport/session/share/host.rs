use super::*;

struct HostInner {
    info: Mutex<ActiveSessionInfo>,
    supports_lease: bool,
    disconnect_requested: AtomicBool,
    lease_jobs: Mutex<VecDeque<(TcpStream, u32)>>,
    memory_jobs: Mutex<VecDeque<MemoryJob>>,
    sdo_jobs: Mutex<VecDeque<SdoJob>>,
    external_writes: Mutex<VecDeque<(CallerIdentity, WriteOp)>>,
    running: AtomicBool,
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
        let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| {
            if crate::transport::is_zh() {
                format!("无法绑定本地共享会话端口: {e}")
            } else {
                format!("Failed to bind local shared session port: {e}")
            }
        })?;
        let _ = listener.set_nonblocking(true);
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let info = ActiveSessionInfo {
            identity: identity.clone(),
            owner: owner.into(),
            pid: std::process::id(),
            port,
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
            lease_jobs: Mutex::new(VecDeque::new()),
            memory_jobs: Mutex::new(VecDeque::new()),
            sdo_jobs: Mutex::new(VecDeque::new()),
            external_writes: Mutex::new(VecDeque::new()),
            running: AtomicBool::new(true),
        });
        let thread_inner = inner.clone();
        let active_clients = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let worker = thread::spawn(move || {
            while thread_inner.running.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        if active_clients.load(Ordering::Acquire) >= 32 {
                            drop(stream);
                            continue;
                        }
                        active_clients.fetch_add(1, Ordering::AcqRel);
                        let clients = Arc::clone(&active_clients);
                        let _ = stream.set_nonblocking(false);
                        let client_inner = thread_inner.clone();
                        thread::spawn(move || {
                            struct Guard(Arc<std::sync::atomic::AtomicUsize>);
                            impl Drop for Guard {
                                fn drop(&mut self) {
                                    self.0.fetch_sub(1, Ordering::AcqRel);
                                }
                            }
                            let _g = Guard(clients);
                            handle_client(stream, &client_inner);
                        });
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(12));
                    }
                    Err(_) => break,
                }
            }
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
        let mut guard = self.inner.lease_jobs.lock().ok()?;
        guard
            .pop_front()
            .map(|(stream, caller_pid)| LeaseHandle { stream, caller_pid })
    }

    pub fn take_external_writes(&self) -> Vec<(CallerIdentity, WriteOp)> {
        let Ok(mut guard) = self.inner.external_writes.lock() else {
            return Vec::new();
        };
        guard.drain(..).collect()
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
        self.inner.running.store(false, Ordering::Relaxed);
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

fn handle_client(mut stream: TcpStream, host: &HostInner) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
    let Ok(cloned) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(cloned);
    let mut line = String::new();
    if rt_shared::fs_util::read_bounded_line(&mut reader, &mut line, 1024 * 1024).is_err()
        || line.trim().is_empty()
    {
        return;
    }
    let current_info = host
        .info
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|e| e.into_inner().clone());
    let stop_listener_after_reply = matches!(
        serde_json::from_str::<ShareRequest>(line.trim()),
        Ok(ShareRequest::Disconnect) if host.supports_lease
    );
    let response = match serde_json::from_str::<ShareRequest>(line.trim()) {
        Ok(ShareRequest::Ping) => ShareResponse::Pong(Box::new(current_info)),
        Ok(ShareRequest::Disconnect) => {
            if host.supports_lease {
                host.disconnect_requested.store(true, Ordering::Relaxed);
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
                ShareResponse::Error(if crate::transport::is_zh() {
                    format!(
                        "当前连接由 {} (PID {}) 持有, 不支持独占切换",
                        current_info.owner, current_info.pid
                    )
                } else {
                    format!(
                        "Session is currently held by {} (PID {}) and cannot yield exclusive lease",
                        current_info.owner, current_info.pid
                    )
                })
            } else if let Ok(mut leases) = host.lease_jobs.lock() {
                leases.push_back((stream, caller.pid));
                return;
            } else {
                ShareResponse::Error("Lease queue unavailable".into())
            }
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
        Ok(ShareRequest::Write { caller, op }) => match op {
            WriteOp::ReleaseForFlash => {
                if let Ok(mut ext) = host.external_writes.lock() {
                    ext.push_back((caller, WriteOp::ReleaseForFlash));
                }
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
    };
    if let Ok(mut encoded) = serde_json::to_string(&response) {
        encoded.push('\n');
        let _ = stream.write_all(encoded.as_bytes());
        let _ = stream.flush();
    }
    if stop_listener_after_reply {
        host.running.store(false, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests;
