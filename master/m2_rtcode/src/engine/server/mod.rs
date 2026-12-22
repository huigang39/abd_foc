mod progress;

use serde_json::{Value, json};
use std::{
    io::{BufReader, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

const MAX_TCP_CLIENTS: usize = 32;

pub trait ProjectService: Send + 'static {
    fn request(&mut self, req: &Value, progress: &(dyn Fn(&str) + Send + Sync)) -> Value;
}

pub fn run_stdio(mut state: impl ProjectService) -> Result<(), String> {
    let stdin = std::io::stdin();
    let mut reader = BufReader::new(stdin.lock());
    let mut stdout = std::io::stdout();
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
                if req["method"].as_str() == Some("server.shutdown") {
                    let ack = json!({"jsonrpc": "2.0", "id": req["id"], "result": {"ok": true}});
                    let _ = writeln!(stdout, "{ack}");
                    let _ = stdout.flush();
                    break;
                }
                state.request(&req, &|_| {})
            }
            Err(e) => json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32700, "message": format!("JSON 解析失败: {e}") }
            }),
        };
        let encoded = serde_json::to_string(&resp).map_err(|e| e.to_string())?;
        writeln!(stdout, "{encoded}").map_err(|e| e.to_string())?;
        stdout.flush().map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn run_tcp(state: Arc<Mutex<impl ProjectService>>, port: u16) -> Result<Value, String> {
    let listener =
        TcpListener::bind(("127.0.0.1", port)).map_err(|e| format!("绑定端口失败: {e}"))?;
    let actual_port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let _ = listener.set_nonblocking(true);
    eprintln!("rtcode serve listening on 127.0.0.1:{actual_port}");
    println!(
        "{}",
        json!({"tool": "rtcode", "ready": true, "port": actual_port})
    );
    let _ = std::io::stdout().flush();

    let shutdown = Arc::new(AtomicBool::new(false));
    let active = Arc::new(AtomicUsize::new(0));
    while !shutdown.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((stream, _)) => {
                let _ = stream.set_nonblocking(false);
                if active.load(Ordering::Acquire) >= MAX_TCP_CLIENTS {
                    drop(stream);
                    continue;
                }
                active.fetch_add(1, Ordering::AcqRel);
                let shared = Arc::clone(&state);
                let stop = Arc::clone(&shutdown);
                let counter = Arc::clone(&active);
                std::thread::spawn(move || {
                    handle_tcp_client(stream, shared, stop);
                    counter.fetch_sub(1, Ordering::AcqRel);
                });
            }
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(15));
            }
            Err(_) => continue,
        }
    }
    Ok(json!({"status": "stopped"}))
}

fn handle_tcp_client(
    stream: TcpStream,
    state: Arc<Mutex<impl ProjectService>>,
    shutdown: Arc<AtomicBool>,
) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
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
        let Ok(req) = serde_json::from_str::<Value>(trimmed) else {
            let err = json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32700, "message": "invalid json" }
            });
            if let Ok(s) = serde_json::to_string(&err) {
                let _ = writeln!(writer, "{s}");
                let _ = writer.flush();
            }
            break;
        };
        if req["method"].as_str() == Some("server.shutdown") {
            let ack = json!({"jsonrpc": "2.0", "id": req["id"], "result": {"ok": true}});
            if let Ok(s) = serde_json::to_string(&ack) {
                let _ = writeln!(writer, "{s}");
                let _ = writer.flush();
            }
            shutdown.store(true, Ordering::Release);
            break;
        }
        let resp = if let Ok(mut guard) = state.lock() {
            if req["params"]["streamProgress"] == true
                && matches!(
                    req["method"].as_str(),
                    Some("project.generate" | "project.build")
                )
            {
                let progress = Mutex::new(progress::Reporter::new(&req, &mut writer));
                guard.request(&req, &|line| {
                    if let Ok(mut reporter) = progress.lock() {
                        reporter.report(line);
                    }
                })
            } else {
                guard.request(&req, &|_| {})
            }
        } else {
            json!({"jsonrpc": "2.0", "id": req["id"], "error": {"code": -32603, "message": "state poisoned"}})
        };
        if let Ok(s) = serde_json::to_string(&resp)
            && (writeln!(writer, "{s}").is_err() || writer.flush().is_err())
        {
            break;
        }
    }
}
