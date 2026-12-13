use super::*;
pub fn handle_rpc_request(state: &mut ServeState, req: &Value) -> Value {
    handle_request(state, req, &|_| {})
}

fn handle_request(
    state: &mut ServeState,
    req: &Value,
    progress: &(dyn Fn(&str) + Send + Sync),
) -> Value {
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let method = req["method"].as_str().unwrap_or("");
    let params = req.get("params").unwrap_or(&Value::Null);

    let result: Result<Value, String> = match method {
        "ping" | "server.info" | "daemon.info" => Ok(json!({
            "tool": "rtcode",
            "version": env!("CARGO_PKG_VERSION"),
            "protocolVersion": 5
        })),
        "project.state" if params["ifToolchainsReady"] == true && state.toolchains_pending => {
            Ok(Value::Null)
        }
        "project.state" => Ok(state.build_project_state()),
        "project.mutate" => state.apply_mutation(params),
        "project.open" => match params["path"].as_str() {
            Some(p) => state
                .load_project(Path::new(p), params["syncProfiles"] != false)
                .map(|()| state.build_project_state()),
            None => Err("缺少 path 参数".into()),
        },
        "project.new" => {
            state.new_project();
            Ok(state.build_project_state())
        }
        "project.save" => {
            let p = params["path"].as_str().map(Path::new);
            state.save_project(p).map(|saved| {
                json!({
                    "savedPath": saved,
                    "state": state.build_project_state()
                })
            })
        }
        "project.generate" | "project.build" => {
            state.execute_with_progress(method == "project.build", progress)
        }
        "project.profile" => {
            let name = state.configuration["name"].as_str().unwrap_or("project");
            let out_dir = paths::project_output(name, state.project_path.as_deref());
            let view = crate::build_view(&state.configuration);
            let mut prof = rtlink_profile::build_rtlink_profile(&view, None);
            prof["baseDir"] = json!(out_dir.display().to_string());
            Ok(prof)
        }
        "project.scope_profile" => {
            let view = crate::build_view(&state.configuration);
            Ok(crate::rtscope_profile::build_rtscope_profile(&view))
        }
        _ => Err(format!("未知 RPC 方法: {method}")),
    };

    match result {
        Ok(val) => {
            let mut response = json!({"jsonrpc": "2.0", "id": id});
            response["result"] = val;
            response
        }
        Err(err) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32000, "message": err }
        }),
    }
}

pub fn run_stdio(root: PathBuf, project: Option<&Path>) -> Result<(), String> {
    let mut state = ServeState::new(root, project)?;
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
                handle_rpc_request(&mut state, &req)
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

pub fn run_tcp(root: PathBuf, project: Option<&Path>, port: u16) -> Result<Value, String> {
    let studio = std::env::var_os("RTSTUDIO_MANAGED").is_some();
    let initial = ServeState::initialize(root.clone(), project, studio)?;
    let pending = initial.toolchains_pending;
    let state = Arc::new(Mutex::new(initial));
    if pending {
        let shared = Arc::clone(&state);
        std::thread::spawn(move || {
            let items = toolchains::discover(&root).unwrap_or_default();
            if let Ok(mut state) = shared.lock()
                && state.toolchains_pending
            {
                state.toolchains_cache = items;
                state.toolchains_pending = false;
                state.revision += 1;
            }
        });
    }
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

fn handle_tcp_client(stream: TcpStream, state: Arc<Mutex<ServeState>>) {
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
                        handle_request(&mut guard, &req, &|line| {
                            if let Ok(mut reporter) = progress.lock() {
                                reporter.report(line);
                            }
                        })
                    } else {
                        handle_rpc_request(&mut guard, &req)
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
