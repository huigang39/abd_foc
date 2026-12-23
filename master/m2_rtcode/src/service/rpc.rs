use super::*;

fn validate_platforms(params: &Value) -> Result<Value, String> {
    let mut registry = platforms::Registry {
        platforms: platforms::registry().platforms.clone(),
        errors: Vec::new(),
    };
    for doc in params["platforms"].as_array().ok_or("缺少平台定义")? {
        let platform: platforms::Platform = serde_json::from_value(doc["after"].clone())
            .map_err(|e| format!("平台描述无效, {e}"))?;
        platform.validate()?;
        if let Some(id) = doc["before"].as_str() {
            if id != platform.id {
                return Err("不能更改现有平台的标识".into());
            }
            registry.platforms.retain(|p| p.id != id);
        } else if platform.backend != platforms::Backend::Generic {
            return Err("新增平台应使用现有 generic 构建接口".into());
        }
        registry.check_unique(&platform)?;
        registry.platforms.push(platform);
    }
    Ok(json!({"valid":true}))
}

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
            "protocolVersion": rt_shared::contracts::RTCODE_PROTOCOL_VERSION
        })),
        "project.state" if params["ifToolchainsReady"] == true && state.toolchains_pending => {
            Ok(Value::Null)
        }
        "project.state" => Ok(state.build_project_state()),
        "extensions.validate_platforms" => validate_platforms(params),
        "components.install" => state.updates.install_batch(params).map(|results| {
            state.library_check.clear();
            let count = results.iter().filter(|r| r["ok"] == true).count();
            let title = format!("组件安装成功 {count}/{}", results.len());
            state.last_build_status = Some(title.clone());
            state.revision += 1;
            json!({"title":title, "results":results, "state":state.build_project_state()})
        }),
        "components.import" | "components.check" | "components.update" | "components.switch" => {
            let op = match req["method"].as_str() {
                Some("components.check") => "check_components",
                Some("components.update") => "update_component",
                Some("components.switch") => "switch_component",
                _ => "import_component",
            };
            state.apply_mutation(
                &json!({"op":op,"path":params["path"],"component":params["component"],
                                         "versionId":params["versionId"]}),
            )
        }
        "project.mutate" => state.apply_mutation(params),
        "project.open" => match params["path"].as_str() {
            Some(p) => state
                .load_project_inner(
                    Path::new(p),
                    params["syncProfiles"] != false,
                    params["allowMissingSdk"] != true,
                )
                .map(|()| state.build_project_state()),
            None => Err("缺少文件路径参数".into()),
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
            state.execute_with_progress(method == "project.build", params["full"] == true, progress)
        }
        "project.profile" => {
            let name = state.configuration["name"].as_str().unwrap_or("project");
            let out_dir = paths::project_output(name, state.project_path.as_deref());
            let devices_dir = paths::devices_directory(&state.root);
            let data_dir = paths::storage_directory(&state.root);
            let view = state.profile_view();
            let mut prof = rtlink_profile::build_rtlink_profile(&view, None);
            prof["baseDir"] = json!(out_dir.display().to_string());
            prof["devicesDir"] = json!(devices_dir.display().to_string());
            prof["dataDir"] = json!(data_dir.display().to_string());
            if state.project_path.is_none() {
                prof["projectUnsaved"] = json!(true);
            }
            Ok(prof)
        }
        "project.scope_profile" => {
            let view = state.profile_view();
            Ok(crate::rtscope_profile::build_rtscope_profile(&view))
        }
        "test.contracts" => {
            crate::commands::contracts::export_contracts(&state.root, Some(&state.configuration))
        }
        _ => Err(format!("不支持的服务方法: {method}")),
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

impl crate::engine::server::ProjectService for ProjectService {
    fn request(&mut self, req: &Value, progress: &(dyn Fn(&str) + Send + Sync)) -> Value {
        handle_request(self, req, progress)
    }
}

pub fn run_stdio(root: PathBuf, project: Option<&Path>) -> Result<(), String> {
    crate::engine::server::run_stdio(ProjectService::new(root, project)?)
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
    crate::engine::server::run_tcp(state, port)
}
