use super::*;
pub fn handle_rpc_request(state: &mut ProjectService, req: &Value) -> Value {
    handle_request(state, req, &|_| {})
}

fn handle_request(
    state: &mut ProjectService,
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
        "components.import" | "components.check" | "components.update" => {
            let op = match req["method"].as_str() {
                Some("components.check") => "check_components",
                Some("components.update") => "update_component",
                _ => "import_component",
            };
            state.apply_mutation(&json!({"op":op,"path":params["path"],"component":params["component"]}))
        }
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
            let view = state.profile_view();
            let mut prof = rtlink_profile::build_rtlink_profile(&view, None);
            prof["baseDir"] = json!(out_dir.display().to_string());
            Ok(prof)
        }
        "project.scope_profile" => {
            let view = state.profile_view();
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

impl rtcode_engine::server::ProjectService for ProjectService {
    fn request(&mut self, req: &Value, progress: &(dyn Fn(&str) + Send + Sync)) -> Value {
        handle_request(self, req, progress)
    }
}

pub fn run_stdio(root: PathBuf, project: Option<&Path>) -> Result<(), String> {
    rtcode_engine::server::run_stdio(ProjectService::new(root, project)?)
}

pub fn run_tcp(root: PathBuf, project: Option<&Path>, port: u16) -> Result<Value, String> {
    let studio = std::env::var_os("RTSTUDIO_MANAGED").is_some();
    let initial = ProjectService::initialize(root.clone(), project, studio)?;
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
    rtcode_engine::server::run_tcp(state, port)
}
