use super::*;

static NEXT_RPC_ID: AtomicU64 = AtomicU64::new(1);

struct LiveRpcStream {
    port: u16,
    writer: TcpStream,
    reader: BufReader<TcpStream>,
}

impl LiveRpcStream {
    fn connect(port: u16) -> Result<Self, String> {
        let writer = TcpStream::connect_timeout(
            &SocketAddr::from(([127, 0, 0, 1], port)),
            Duration::from_millis(450),
        )
        .map_err(|e| format!("连接本地端口 127.0.0.1:{port} 失败: {e}"))?;
        let _ = writer.set_nodelay(true);
        let _ = writer.set_read_timeout(Some(Duration::from_secs(300)));
        let _ = writer.set_write_timeout(Some(Duration::from_secs(10)));
        let reader_stream = writer
            .try_clone()
            .map_err(|e| format!("克隆本地 RPC 套接字失败: {e}"))?;
        Ok(Self {
            port,
            writer,
            reader: BufReader::new(reader_stream),
        })
    }

    fn write_request(&mut self, encoded: &str) -> Result<(), String> {
        self.writer
            .write_all(encoded.as_bytes())
            .map_err(|e| e.to_string())
    }

    fn send_request(&mut self, encoded: &str) -> Result<String, String> {
        self.write_request(encoded)?;
        self.read_response()
    }

    fn read_response(&mut self) -> Result<String, String> {
        let mut resp_line = String::new();
        let n = self
            .reader
            .read_line(&mut resp_line)
            .map_err(|e| format!("读取 RPC 响应失败: {e}"))?;
        if n == 0 {
            return Err("连接已关闭 (EOF)".into());
        }
        Ok(resp_line)
    }
}

#[derive(Default)]
pub(super) struct ProviderEndpoint {
    pub(super) port: Option<u16>,
    discovery_file: Option<PathBuf>,
    live: Option<LiveRpcStream>,
}

impl ProviderEndpoint {
    pub(super) fn new(discovery_file: Option<PathBuf>) -> Self {
        Self {
            port: None,
            discovery_file,
            live: None,
        }
    }

    pub(super) fn set_port(&mut self, port: Option<u16>) {
        if self.port != port {
            self.live = None;
            self.port = port;
        }
    }

    pub(super) fn reset(&mut self) {
        self.port = None;
        self.live = None;
    }

    pub(super) fn call(
        &mut self,
        provider_name: &str,
        method: &str,
        params: Value,
    ) -> Result<Value, String> {
        if provider_name == "rtcode" && self.live.is_some() && !is_retryable_read_method(method) {
            let probe = self.request(provider_name, "ping", json!({}))?;
            parse_rpc_response(&probe)?;
        }
        let line = self.request(provider_name, method, params)?;
        parse_rpc_response(&line)
    }

    pub(super) fn request(
        &mut self,
        provider_name: &str,
        method: &str,
        params: Value,
    ) -> Result<String, String> {
        if self.port.is_none()
            && let Some(ref disc) = self.discovery_file
            && let Some(p) = probe_discovery_port(disc)
        {
            self.port = Some(p);
        }
        let mut port = self
            .port
            .ok_or_else(|| format!("{provider_name} 服务尚未连接"))?;

        let id = NEXT_RPC_ID.fetch_add(1, Ordering::Relaxed);
        let req = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        });
        let mut encoded = serde_json::to_string(&req).map_err(|e| e.to_string())?;
        encoded.push('\n');

        if let Some(ref mut stream) = self.live {
            if stream.port == port {
                match stream.write_request(&encoded) {
                    Ok(()) => match stream.read_response() {
                        Ok(resp_line) => return Ok(resp_line),
                        Err(err) => {
                            self.live = None;
                            if !is_retryable_read_method(method) {
                                return Err(err);
                            }
                        }
                    },
                    Err(_) => {
                        self.live = None;
                    }
                }
            } else {
                self.live = None;
            }
        }

        if let Some(ref disc) = self.discovery_file
            && let Some(fresh_port) = read_discovery_port_raw(disc)
            && fresh_port != port
            && rpc_call_port(fresh_port, "ping", json!({})).is_ok()
        {
            port = fresh_port;
            self.port = Some(fresh_port);
        }

        let mut fresh = LiveRpcStream::connect(port)?;
        let resp_line = fresh.send_request(&encoded)?;
        self.live = Some(fresh);
        Ok(resp_line)
    }
}

fn is_retryable_read_method(method: &str) -> bool {
    matches!(
        method,
        "ping"
            | "daemon.info"
            | "device.query"
            | "device.identify"
            | "pdo.read"
            | "scope.read"
            | "project.inspect"
            | "project.state"
            | "project.profile"
            | "project.scope_profile"
            | "sdo.read"
            | "diagnostics.profiling"
            | "diagnostics.events"
            | "test.virtual_state"
    )
}

fn parse_rpc_response(resp_line: &str) -> Result<Value, String> {
    let mut parsed: Value =
        serde_json::from_str(resp_line.trim()).map_err(|e| format!("解析 RPC JSON 失败: {e}"))?;
    if let Some(err) = parsed.get("error") {
        let msg = err["message"].as_str().unwrap_or("操作失败");
        return Err(msg.to_owned());
    }
    Ok(parsed["result"].take())
}

pub fn rpc_call_port(port: u16, method: &str, params: Value) -> Result<Value, String> {
    let mut stream = LiveRpcStream::connect(port)?;
    let id = NEXT_RPC_ID.fetch_add(1, Ordering::Relaxed);
    let req = json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": method,
        "params": params
    });
    let mut encoded = serde_json::to_string(&req).map_err(|e| e.to_string())?;
    encoded.push('\n');
    let resp_line = stream.send_request(&encoded)?;
    parse_rpc_response(&resp_line)
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobUpdate {
    pub percent: u8,
    pub detail: String,
}

impl CliOrchestrator {
    pub fn run_job(
        &self,
        method: &str,
        params: Value,
        updates: &std::sync::mpsc::Sender<JobUpdate>,
    ) -> Result<Value, String> {
        let endpoint = match method {
            "project.generate" | "project.build" => &self.rtcode_ep,
            "update.transfer" | "device.erase_backup" => &self.rtlink_ep,
            _ => return Err("此操作不支持进度通知".into()),
        };
        let port = {
            let guard = endpoint.lock().unwrap_or_else(|e| e.into_inner());
            guard.port.ok_or("后台服务尚未连接")?
        };
        run_job_at(port, method, params, updates)
    }
}

fn run_job_at(
    port: u16,
    method: &str,
    mut params: Value,
    updates: &std::sync::mpsc::Sender<JobUpdate>,
) -> Result<Value, String> {
    let mut stream = LiveRpcStream::connect(port)?;
    let id = NEXT_RPC_ID.fetch_add(1, Ordering::Relaxed);
    params["streamProgress"] = true.into();
    let req = json!({"jsonrpc":"2.0","method":method,"params":params,"id":id});
    let mut line = stream.send_request(&format!("{req}\n"))?;
    loop {
        let mut frame: Value =
            serde_json::from_str(&line).map_err(|e| format!("无法解析任务响应: {e}"))?;
        if frame["method"] == "job.progress" && frame["params"]["requestId"] == id {
            if let Ok(update) = serde_json::from_value(frame["params"].take()) {
                let _ = updates.send(update);
            }
            line = stream.read_response()?;
            continue;
        }
        if frame["id"] != id || !frame.is_object() {
            return Err("任务响应与请求不匹配".into());
        }
        if let Some(err) = frame.get("error") {
            let message = err["message"].as_str().unwrap_or("任务失败");
            if matches!(method, "project.build" | "project.generate") {
                return Err(crate::ui::terminal::build_diagnostics::message(
                    message,
                    crate::ui::terminal::Lang::Zh,
                ));
            }
            return Err(message.to_owned());
        }
        return frame
            .get_mut("result")
            .map(Value::take)
            .ok_or_else(|| "任务未返回执行结果".into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Shutdown, TcpListener};

    fn read_request(sock: &TcpStream) -> Value {
        let mut line = String::new();
        BufReader::new(sock).read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }

    fn reply(sock: &mut TcpStream, method: &str) {
        let req = read_request(sock);
        assert_eq!(req["method"], method);
        let response = json!({"jsonrpc":"2.0","id":req["id"],"result":method});
        writeln!(sock, "{response}").unwrap();
    }

    #[test]
    fn new_project_reconnects_before_sending_to_an_expired_connection() {
        let server = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let mut endpoint = ProviderEndpoint::default();
        endpoint.set_port(Some(server.local_addr().unwrap().port()));
        let peer = std::thread::spawn(move || {
            let (mut cached, _) = server.accept().unwrap();
            reply(&mut cached, "project.state");
            cached.shutdown(Shutdown::Write).unwrap();
            assert_eq!(read_request(&cached)["method"], "ping");
            let (mut fresh, _) = server.accept().unwrap();
            reply(&mut fresh, "ping");
            reply(&mut fresh, "project.new");
        });
        endpoint.call("rtcode", "project.state", json!({})).unwrap();
        let result = endpoint.call("rtcode", "project.new", json!({})).unwrap();
        assert_eq!(result, "project.new");
        peer.join().unwrap();
    }

    #[test]
    fn new_project_is_not_replayed_when_its_response_is_lost() {
        let server = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let mut endpoint = ProviderEndpoint::default();
        endpoint.set_port(Some(server.local_addr().unwrap().port()));
        let peer = std::thread::spawn(move || {
            let (mut sock, _) = server.accept().unwrap();
            reply(&mut sock, "project.state");
            reply(&mut sock, "ping");
            assert_eq!(read_request(&sock)["method"], "project.new");
        });
        endpoint.call("rtcode", "project.state", json!({})).unwrap();
        let err = endpoint
            .call("rtcode", "project.new", json!({}))
            .unwrap_err();
        assert_eq!(err, "连接已关闭 (EOF)");
        peer.join().unwrap();
    }

    #[test]
    fn streaming_job_waits_for_final_response_and_never_retries_on_disconnect() {
        for end in ["success", "error", "eof", "legacy"] {
            let server = TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let port = server.local_addr().unwrap().port();
            let peer = std::thread::spawn(move || {
                let (mut sock, _) = server.accept().unwrap();
                let req = read_request(&sock);
                assert_eq!(req["params"]["streamProgress"], true);
                let id = &req["id"];
                if end != "legacy" {
                    let event = json!({"method":"job.progress","params":{"requestId":id,"percent":56,"detail":"测试进度"}});
                    writeln!(sock, "{event}").unwrap();
                }
                let result = match end {
                    "eof" => return,
                    "error" => json!({"id":id,"error":{"message":"失败"}}),
                    _ => json!({"id":id,"result":{"ok":true}}),
                };
                writeln!(sock, "{result}").unwrap();
            });
            let (tx, rx) = std::sync::mpsc::channel();
            let result = run_job_at(port, "update.transfer", json!({}), &tx);
            peer.join().unwrap();
            if end != "legacy" {
                assert_eq!(rx.try_recv().unwrap().percent, 56);
            }
            if end == "success" || end == "legacy" {
                assert_eq!(result.unwrap()["ok"], true);
            } else {
                assert!(result.is_err());
            }
        }
    }
}
