use super::*;
use ring::rand::{SecureRandom, SystemRandom};
use std::{
    collections::HashMap,
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Sender},
    },
    time::Duration,
};

const MAX_HEADER_BYTES: usize = 32 * 1024;
const MAX_BODY_BYTES: usize = 4 * 1024 * 1024;

pub(super) struct Call {
    pub name: String,
    pub args: Value,
    pub reply: Sender<Result<String, String>>,
}

pub(super) struct Server {
    addr: SocketAddr,
    token: String,
    shutdown: Arc<AtomicBool>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(100));
    }
}

impl Server {
    pub(super) fn start(
        tools: Vec<Value>,
        on_call: impl Fn(Call) + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let listener =
            TcpListener::bind("127.0.0.1:0").map_err(|e| format!("无法启动本地工具服务, {e}"))?;
        let addr = listener.local_addr().map_err(|e| e.to_string())?;
        let token = random_hex(32)?;
        let session_id = random_hex(16)?;
        let shutdown = Arc::new(AtomicBool::new(false));
        let mcp_tools = Arc::new(tools.into_iter().map(to_mcp_tool).collect::<Vec<_>>());
        let handler = Arc::new(on_call);
        let auth_header = Arc::new(format!("Bearer {token}"));
        let sid = Arc::new(session_id);
        let flag = Arc::clone(&shutdown);
        let active_clients = Arc::new(std::sync::atomic::AtomicUsize::new(0));

        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if flag.load(Ordering::Acquire) {
                    break;
                }
                let Ok(stream) = stream else { continue };
                if active_clients.load(Ordering::Acquire) >= 16 {
                    drop(stream);
                    continue;
                }
                active_clients.fetch_add(1, Ordering::AcqRel);
                let clients = Arc::clone(&active_clients);
                let tools = Arc::clone(&mcp_tools);
                let handler = Arc::clone(&handler);
                let auth = Arc::clone(&auth_header);
                let sid = Arc::clone(&sid);
                let stop = Arc::clone(&flag);
                std::thread::spawn(move || {
                    struct Guard(Arc<std::sync::atomic::AtomicUsize>);
                    impl Drop for Guard {
                        fn drop(&mut self) {
                            self.0.fetch_sub(1, Ordering::AcqRel);
                        }
                    }
                    let _g = Guard(clients);
                    handle_connection(stream, &auth, &sid, &tools, &*handler, &stop);
                });
            }
        });

        Ok(Self {
            addr,
            token,
            shutdown,
        })
    }

    pub(super) fn url(&self) -> String {
        format!("http://{}/mcp", self.addr)
    }

    pub(super) fn token(&self) -> &str {
        &self.token
    }
}

fn random_hex(len: usize) -> Result<String, String> {
    let mut bytes = vec![0u8; len];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| "无法生成随机令牌".to_owned())?;
    let mut out = String::with_capacity(len * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    Ok(out)
}

fn to_mcp_tool(mut value: Value) -> Value {
    if let Some(obj) = value.as_object_mut() {
        obj.remove("type");
    }
    value
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn handle_connection(
    mut stream: TcpStream,
    expected_auth: &str,
    session_id: &str,
    tools: &[Value],
    on_call: &(dyn Fn(Call) + Send + Sync),
    shutdown: &AtomicBool,
) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let Ok((method, path, headers, body)) = read_request(&mut stream) else {
        return;
    };
    let clean_path = path.split('?').next().unwrap_or("");
    if clean_path != "/mcp" {
        write_response(&mut stream, "404 Not Found", &[], &[]);
        return;
    }
    let supplied = headers
        .get("authorization")
        .map(String::as_str)
        .unwrap_or("");
    if !constant_time_eq(supplied.as_bytes(), expected_auth.as_bytes()) {
        write_response(&mut stream, "401 Unauthorized", &[], &[]);
        return;
    }
    match method.as_str() {
        "GET" => {
            write_response(
                &mut stream,
                "405 Method Not Allowed",
                &[("Allow", "POST, DELETE")],
                &[],
            );
        }
        "DELETE" => {
            write_response(&mut stream, "200 OK", &[], &[]);
        }
        "POST" => {
            let Ok(rpc) = serde_json::from_slice::<Value>(&body) else {
                let err = json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}});
                write_json(&mut stream, "400 Bad Request", session_id, &err);
                return;
            };
            let rpc_method = rpc["method"].as_str().unwrap_or("");
            let id = rpc.get("id").cloned();
            if id.is_none() || rpc_method.starts_with("notifications/") {
                write_response(
                    &mut stream,
                    "202 Accepted",
                    &[("Mcp-Session-Id", session_id)],
                    &[],
                );
                return;
            }
            let id = id.unwrap_or(Value::Null);
            let params = &rpc["params"];
            let payload = match rpc_method {
                "initialize" => {
                    let version = params["protocolVersion"]
                        .as_str()
                        .filter(|v| !v.is_empty())
                        .unwrap_or("2025-03-26");
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "protocolVersion": version,
                            "capabilities": { "tools": {} },
                            "serverInfo": {
                                "name": "abdfoc",
                                "version": crate::ui::APP_VERSION
                            }
                        }
                    })
                }
                "ping" => json!({"jsonrpc":"2.0","id":id,"result":{}}),
                "tools/list" => json!({"jsonrpc":"2.0","id":id,"result":{"tools":tools}}),
                "tools/call" => {
                    let name = params["name"].as_str().unwrap_or("").to_owned();
                    let args = if params["arguments"].is_object() {
                        params["arguments"].clone()
                    } else {
                        json!({})
                    };
                    let (reply_tx, reply_rx) = mpsc::channel();
                    on_call(Call {
                        name,
                        args,
                        reply: reply_tx,
                    });
                    let started = std::time::Instant::now();
                    let outcome = loop {
                        if shutdown.load(Ordering::Acquire) {
                            break Err("会话已关闭".to_owned());
                        }
                        if started.elapsed() > Duration::from_secs(120) {
                            break Err("工具执行超时".to_owned());
                        }
                        match reply_rx.recv_timeout(Duration::from_millis(200)) {
                            Ok(res) => break res,
                            Err(mpsc::RecvTimeoutError::Timeout) => continue,
                            Err(_) => break Err("工具执行中断".to_owned()),
                        }
                    };
                    let (is_error, text) = match outcome {
                        Ok(text) => (false, text),
                        Err(err) => (true, err),
                    };
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{"type": "text", "text": text}],
                            "isError": is_error
                        }
                    })
                }
                _ => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": {"code": -32601, "message": "Method not found"}
                }),
            };
            write_json(&mut stream, "200 OK", session_id, &payload);
        }
        _ => {
            write_response(
                &mut stream,
                "405 Method Not Allowed",
                &[("Allow", "POST, DELETE")],
                &[],
            );
        }
    }
}

type HttpRequest = (String, String, HashMap<String, String>, Vec<u8>);

fn read_request(stream: &mut TcpStream) -> Result<HttpRequest, ()> {
    let mut buf = Vec::with_capacity(1024);
    let mut tmp = [0u8; 4096];
    let header_end = loop {
        if let Some(pos) = find_header_end(&buf) {
            break pos;
        }
        if buf.len() >= MAX_HEADER_BYTES {
            return Err(());
        }
        let n = stream.read(&mut tmp).map_err(|_| ())?;
        if n == 0 {
            return Err(());
        }
        buf.extend_from_slice(&tmp[..n]);
    };
    let head = std::str::from_utf8(&buf[..header_end]).map_err(|_| ())?;
    let mut lines = head.split("\r\n");
    let first = lines.next().ok_or(())?;
    let mut parts = first.split_whitespace();
    let method = parts.next().ok_or(())?.to_owned();
    let path = parts.next().ok_or(())?.to_owned();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
        }
    }
    let mut rest = buf[header_end + 4..].to_vec();
    let body = if headers
        .get("transfer-encoding")
        .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"))
    {
        read_chunked(stream, rest)?
    } else if let Some(len) = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
    {
        if len > MAX_BODY_BYTES {
            return Err(());
        }
        while rest.len() < len {
            let need = (len - rest.len()).min(tmp.len());
            let n = stream.read(&mut tmp[..need]).map_err(|_| ())?;
            if n == 0 {
                return Err(());
            }
            rest.extend_from_slice(&tmp[..n]);
        }
        rest.truncate(len);
        rest
    } else {
        Vec::new()
    };
    Ok((method, path, headers, body))
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn read_chunked(stream: &mut TcpStream, mut pending: Vec<u8>) -> Result<Vec<u8>, ()> {
    let mut out = Vec::new();
    let mut tmp = [0u8; 4096];
    loop {
        let crlf = loop {
            if let Some(pos) = pending.windows(2).position(|w| w == b"\r\n") {
                break pos;
            }
            if pending.len() > 256 {
                return Err(());
            }
            let n = stream.read(&mut tmp).map_err(|_| ())?;
            if n == 0 {
                return Err(());
            }
            pending.extend_from_slice(&tmp[..n]);
        };
        let size_line = std::str::from_utf8(&pending[..crlf]).map_err(|_| ())?;
        let hex = size_line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(hex, 16).map_err(|_| ())?;
        pending.drain(..crlf + 2);
        if size == 0 {
            break;
        }
        if out.len().saturating_add(size) > MAX_BODY_BYTES {
            return Err(());
        }
        let Some(chunk_end) = size.checked_add(2) else {
            return Err(());
        };
        while pending.len() < chunk_end {
            let n = stream.read(&mut tmp).map_err(|_| ())?;
            if n == 0 {
                return Err(());
            }
            pending.extend_from_slice(&tmp[..n]);
        }
        if &pending[size..chunk_end] != b"\r\n" {
            return Err(());
        }
        out.extend_from_slice(&pending[..size]);
        pending.drain(..chunk_end);
    }
    Ok(out)
}

fn write_json(stream: &mut TcpStream, status: &str, session_id: &str, payload: &Value) {
    let body = serde_json::to_vec(payload).unwrap_or_default();
    write_response(
        stream,
        status,
        &[
            ("Content-Type", "application/json"),
            ("Mcp-Session-Id", session_id),
        ],
        &body,
    );
}

fn write_response(stream: &mut TcpStream, status: &str, headers: &[(&str, &str)], body: &[u8]) {
    let mut head = format!("HTTP/1.1 {status}\r\n");
    for (k, v) in headers {
        head.push_str(k);
        head.push_str(": ");
        head.push_str(v);
        head.push_str("\r\n");
    }
    head.push_str(&format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    ));
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn http_raw(addr: SocketAddr, req: &str) -> (u16, String, String) {
        let mut s = TcpStream::connect(addr).unwrap();
        s.write_all(req.as_bytes()).unwrap();
        s.flush().unwrap();
        let mut resp = Vec::new();
        s.read_to_end(&mut resp).unwrap();
        let text = String::from_utf8(resp).unwrap();
        let (head, body) = text.split_once("\r\n\r\n").unwrap();
        let status = head
            .lines()
            .next()
            .unwrap()
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        (status, head.to_owned(), body.to_owned())
    }

    #[test]
    fn mcp_server_enforces_bearer_auth_and_serves_tools() {
        let server = Server::start(
            vec![json!({
                "type": "function",
                "name": "studio_ping",
                "description": "test tool",
                "inputSchema": {"type": "object", "properties": {"x": {"type": "string"}}}
            })],
            |call| {
                let res = if call.name == "studio_ping" {
                    Ok(format!("pong:{}", call.args["x"].as_str().unwrap_or("")))
                } else {
                    Err("unknown".into())
                };
                let _ = call.reply.send(res);
            },
        )
        .unwrap();
        let addr = server.addr;
        let tok = server.token().to_owned();

        let (code, _, _) = http_raw(
            addr,
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 2\r\n\r\n{}",
        );
        assert_eq!(code, 401);

        let (code, _, _) = http_raw(
            addr,
            &format!("GET /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {tok}\r\n\r\n"),
        );
        assert_eq!(code, 405);

        let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#;
        let (code, head, body) = http_raw(
            addr,
            &format!(
                "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {tok}\r\nContent-Length: {}\r\n\r\n{init}",
                init.len()
            ),
        );
        assert_eq!(code, 200);
        assert!(head.contains("Mcp-Session-Id:"));
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["result"]["serverInfo"]["name"], "abdfoc");

        let notify = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
        let (code, _, _) = http_raw(
            addr,
            &format!(
                "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {tok}\r\nContent-Length: {}\r\n\r\n{notify}",
                notify.len()
            ),
        );
        assert_eq!(code, 202);

        let list = r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}"#;
        let (code, _, body) = http_raw(
            addr,
            &format!(
                "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {tok}\r\nContent-Length: {}\r\n\r\n{list}",
                list.len()
            ),
        );
        assert_eq!(code, 200);
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["result"]["tools"][0]["name"], "studio_ping");
        assert!(v["result"]["tools"][0].get("type").is_none());

        let call = r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"studio_ping","arguments":{"x":"ok"}}}"#;
        let chunked = format!("{:x}\r\n{call}\r\n0\r\n\r\n", call.len());
        let (code, _, body) = http_raw(
            addr,
            &format!(
                "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {tok}\r\nTransfer-Encoding: chunked\r\n\r\n{chunked}"
            ),
        );
        assert_eq!(code, 200);
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["result"]["isError"], false);
        assert_eq!(v["result"]["content"][0]["text"], "pong:ok");
    }
}
