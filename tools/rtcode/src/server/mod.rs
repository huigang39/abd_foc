mod progress;

use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex},
};

pub trait ProjectService: Send + 'static {
    fn request(&mut self, req: &Value, progress: &(dyn Fn(&str) + Send + Sync)) -> Value;
}

pub fn run_stdio(mut state: impl ProjectService) -> Result<(), String> {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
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
    eprintln!("rtcode serve listening on 127.0.0.1:{actual_port}");
    println!(
        "{}",
        json!({"tool": "rtcode", "ready": true, "port": actual_port})
    );
    let _ = std::io::stdout().flush();

    for incoming in listener.incoming() {
        let Ok(stream) = incoming else {
            continue;
        };
        let shared = Arc::clone(&state);
        std::thread::spawn(move || handle_tcp_client(stream, shared));
    }
    Ok(json!({"status": "stopped"}))
}

fn handle_tcp_client(stream: TcpStream, state: Arc<Mutex<impl ProjectService>>) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(10)));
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
                    let ack = json!({"jsonrpc": "2.0", "id": req["id"], "result": {"ok": true}});
                    if let Ok(s) = serde_json::to_string(&ack) {
                        let _ = writeln!(writer, "{s}");
                        let _ = writer.flush();
                    }
                    std::process::exit(0);
                }
                if let Ok(mut guard) = state.lock() {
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
                }
            }
            Err(e) => json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32700, "message": e.to_string() }
            }),
        };
        if let Ok(s) = serde_json::to_string(&resp)
            && (writeln!(writer, "{s}").is_err() || writer.flush().is_err())
        {
            break;
        }
    }
}
