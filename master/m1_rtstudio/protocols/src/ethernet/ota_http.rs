use std::{
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

pub struct EphemeralOtaHttpServer {
    local_addr: SocketAddrV4,
    url_path: String,
    stop: Arc<AtomicBool>,
    bytes_sent: Arc<AtomicUsize>,
    download_completed: Arc<AtomicBool>,
    request_count: Arc<AtomicUsize>,
    worker: Option<JoinHandle<()>>,
}

impl EphemeralOtaHttpServer {
    pub fn start(
        bind_ip: Ipv4Addr,
        url_path: &str,
        payload: Arc<Vec<u8>>,
        on_progress: Arc<dyn Fn(usize, usize) + Send + Sync>,
    ) -> Result<Self, String> {
        let clean_path = if url_path.starts_with('/') {
            url_path.to_owned()
        } else {
            format!("/{url_path}")
        };
        let listener = TcpListener::bind(SocketAddrV4::new(bind_ip, 0))
            .map_err(|e| format!("无法在 {bind_ip} 启动本地 OTA HTTP 服务: {e}"))?;
        let local_addr = match listener
            .local_addr()
            .map_err(|e| format!("读取本地 OTA HTTP 端口失败: {e}"))?
        {
            std::net::SocketAddr::V4(v4) => v4,
            _ => return Err("本地 OTA HTTP 服务仅支持 IPv4 地址".into()),
        };
        let _ = listener.set_nonblocking(true);

        let stop = Arc::new(AtomicBool::new(false));
        let bytes_sent = Arc::new(AtomicUsize::new(0));
        let download_completed = Arc::new(AtomicBool::new(false));
        let request_count = Arc::new(AtomicUsize::new(0));

        let stop_bg = Arc::clone(&stop);
        let sent_bg = Arc::clone(&bytes_sent);
        let done_bg = Arc::clone(&download_completed);
        let count_bg = Arc::clone(&request_count);
        let path_bg = clean_path.clone();

        let worker = thread::Builder::new()
            .name("rtlink-fsa-ota-http".into())
            .spawn(move || {
                while !stop_bg.load(Ordering::Acquire) {
                    match listener.accept() {
                        Ok((stream, _peer)) => {
                            if stop_bg.load(Ordering::Acquire) {
                                break;
                            }
                            let _ = handle_client(
                                stream,
                                &path_bg,
                                &payload,
                                &stop_bg,
                                &sent_bg,
                                &done_bg,
                                &count_bg,
                                &*on_progress,
                            );
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(15));
                        }
                        Err(_) => {
                            thread::sleep(Duration::from_millis(20));
                        }
                    }
                }
            })
            .map_err(|e| format!("启动 OTA HTTP 线程失败: {e}"))?;

        Ok(Self {
            local_addr,
            url_path: clean_path,
            stop,
            bytes_sent,
            download_completed,
            request_count,
            worker: Some(worker),
        })
    }

    pub fn url(&self) -> String {
        format!(
            "http://{}:{}{}",
            self.local_addr.ip(),
            self.local_addr.port(),
            self.url_path
        )
    }

    pub fn bytes_sent(&self) -> usize {
        self.bytes_sent.load(Ordering::Acquire)
    }

    pub fn is_download_completed(&self) -> bool {
        self.download_completed.load(Ordering::Acquire)
    }

    pub fn request_count(&self) -> usize {
        self.request_count.load(Ordering::Acquire)
    }

    pub fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = TcpStream::connect_timeout(
            &std::net::SocketAddr::V4(self.local_addr),
            Duration::from_millis(80),
        );
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for EphemeralOtaHttpServer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_client(
    mut stream: TcpStream,
    expected_path: &str,
    payload: &[u8],
    stop: &AtomicBool,
    bytes_sent: &AtomicUsize,
    download_completed: &AtomicBool,
    request_count: &AtomicUsize,
    on_progress: &(dyn Fn(usize, usize) + Send + Sync),
) -> Result<(), String> {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));

    let mut req_buf = [0u8; 2048];
    let mut read_total = 0usize;
    while read_total < req_buf.len() {
        match stream.read(&mut req_buf[read_total..]) {
            Ok(0) => break,
            Ok(n) => {
                read_total += n;
                if req_buf[..read_total].windows(4).any(|w| w == b"\r\n\r\n")
                    || req_buf[..read_total].windows(2).any(|w| w == b"\n\n")
                {
                    break;
                }
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    if read_total == 0 {
        return Ok(());
    }
    let req_text = String::from_utf8_lossy(&req_buf[..read_total]);
    let first_line = req_text.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let raw_target = parts.next().unwrap_or("");
    let req_path = raw_target.split('?').next().unwrap_or("");

    if !matches!(method, "GET" | "HEAD") || (req_path != expected_path && req_path != "/ota.bin") {
        let resp = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
        let _ = stream.write_all(resp.as_bytes());
        let _ = stream.flush();
        return Ok(());
    }

    request_count.fetch_add(1, Ordering::AcqRel);
    let total = payload.len();
    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {total}\r\nAccept-Ranges: none\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(header.as_bytes())
        .map_err(|e| e.to_string())?;
    if method == "HEAD" {
        let _ = stream.flush();
        return Ok(());
    }

    bytes_sent.store(0, Ordering::Release);
    on_progress(0, total);
    let mut offset = 0usize;
    while offset < total {
        if stop.load(Ordering::Acquire) {
            return Err("OTA HTTP 服务已中止".into());
        }
        let end = (offset + 16_384).min(total);
        stream
            .write_all(&payload[offset..end])
            .map_err(|e| format!("向执行器传输 OTA 固件流中断: {e}"))?;
        offset = end;
        bytes_sent.store(offset, Ordering::Release);
        on_progress(offset, total);
    }
    let _ = stream.flush();
    download_completed.store(true, Ordering::Release);
    Ok(())
}
