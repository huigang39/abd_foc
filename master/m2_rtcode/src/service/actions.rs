use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

struct ProgressMapper {
    compile: bool,
    start: u32,
    span: u32,
    percent: u32,
}

fn fraction(s: &str) -> Option<(u32, u32)> {
    let (done, total) = s.split_once('/')?;
    let (done, total) = (done.parse().ok()?, total.parse().ok()?);
    (total > 0 && total <= 1_000_000 && done <= total).then_some((done, total))
}

impl ProgressMapper {
    fn new(compile: bool) -> Self {
        Self {
            compile,
            start: 15,
            span: 74,
            percent: 0,
        }
    }

    fn step(&mut self, line: &str) -> Option<(u8, String)> {
        let (tag, text) = line.strip_prefix('[')?.split_once("] ")?;
        let mapped = match tag {
            "准备" => Some((2, text.to_owned())),
            "bootloader" => Some((91, "编译引导程序".to_owned())),
            "封存" => Some((96, text.to_owned())),
            "完成" => Some((98, text.to_owned())),
            _ => None,
        };
        if let Some((pct, detail)) = mapped {
            self.percent = self.percent.max(pct).min(99);
            return Some((self.percent as u8, detail));
        }
        let (target, count) = tag.split_once(' ')?;
        let (pct, detail) = if count == "链接" {
            (
                self.start + self.span * 9 / 10,
                format!("{} · {text}", target.to_uppercase()),
            )
        } else {
            let (done, total) = fraction(count)?;
            match target {
                "源码" => {
                    let span = if self.compile { 12 } else { 87 };
                    (3 + span * done / total, format!("{text}  {done}/{total}"))
                }
                "目标" if done > 0 => {
                    self.start = 15 + 74 * (done - 1) / total;
                    self.span = 74 / total;
                    (self.start, format!("准备编译 {}", text.to_uppercase()))
                }
                _ => {
                    let target = target.to_uppercase();
                    if text.contains("链接完成") {
                        (self.start + self.span, format!("{target} · 链接完成"))
                    } else {
                        let pct = self.start + self.span * 9 * done / (total * 10);
                        let detail = if text.starts_with("增量") {
                            format!("{target} · {text}")
                        } else {
                            format!("{target} · 编译源文件  {done}/{total}")
                        };
                        (pct, detail)
                    }
                }
            }
        };
        self.percent = self.percent.max(pct).min(99);
        Some((self.percent as u8, detail))
    }
}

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
    Ok(json!({"valid": true}))
}

impl ProjectService {
    pub fn execute(&mut self, action: &str, params: &Value) -> Result<Value, String> {
        self.dispatch_action(action, params, &|_, _| {})
    }

    pub fn dispatch_action(
        &mut self,
        action: &str,
        params: &Value,
        progress: &(dyn Fn(u8, &str) + Send + Sync),
    ) -> Result<Value, String> {
        match action {
            "ping" | "server.info" | "daemon.info" => Ok(json!({
                "tool": "rtcode",
                "version": env!("CARGO_PKG_VERSION"),
                "protocolVersion": rt_shared::contracts::RTCODE_PROTOCOL_VERSION
            })),
            "project.state" if params["ifToolchainsReady"] == true && self.toolchains_pending => {
                Ok(Value::Null)
            }
            "project.state" => Ok(self.build_project_state()),
            "extensions.validate_platforms" => validate_platforms(params),
            "components.install" => self.updates.install_batch(params).map(|results| {
                self.library_check.clear();
                let count = results.iter().filter(|r| r["ok"] == true).count();
                let title = format!("组件安装成功 {count}/{}", results.len());
                self.last_build_status = Some(title.clone());
                self.revision += 1;
                json!({"title": title, "results": results, "state": self.build_project_state()})
            }),
            "components.import" | "components.check" | "components.update"
            | "components.switch" => {
                let op = match action {
                    "components.check" => "check_components",
                    "components.update" => "update_component",
                    "components.switch" => "switch_component",
                    _ => "import_component",
                };
                self.apply_mutation(&json!({
                    "op": op,
                    "path": params["path"],
                    "component": params["component"],
                    "versionId": params["versionId"]
                }))
            }
            "project.mutate" => self.apply_mutation(params),
            "project.open" => match params["path"].as_str() {
                Some(p) => self
                    .load_project_inner(
                        Path::new(p),
                        params["syncProfiles"] != false,
                        params["allowMissingSdk"] != true,
                    )
                    .map(|()| self.build_project_state()),
                None => Err("缺少文件路径参数".into()),
            },
            "project.new" => {
                self.new_project();
                Ok(self.build_project_state())
            }
            "project.save" => {
                let p = params["path"].as_str().map(Path::new);
                self.save_project(p).map(|saved| {
                    json!({
                        "savedPath": saved,
                        "state": self.build_project_state()
                    })
                })
            }
            "project.generate" | "project.build" => {
                let compile = action == "project.build";
                let mapper = Mutex::new(ProgressMapper::new(compile));
                let line_cb = |line: &str| {
                    if let Ok(mut guard) = mapper.lock()
                        && let Some((pct, detail)) = guard.step(line)
                    {
                        progress(pct, &detail);
                    }
                };
                self.execute_with_progress(compile, params["full"] == true, &line_cb)
            }
            "project.profile" => {
                let name = self.configuration["name"].as_str().unwrap_or("project");
                let out_dir = paths::project_output(name, self.project_path.as_deref());
                let devices_dir = paths::devices_directory(&self.root);
                let data_dir = paths::storage_directory(&self.root);
                let view = self.profile_view();
                let mut prof = rtlink_profile::build_rtlink_profile(&view, None);
                prof["baseDir"] = json!(out_dir.display().to_string());
                prof["devicesDir"] = json!(devices_dir.display().to_string());
                prof["dataDir"] = json!(data_dir.display().to_string());
                if self.project_path.is_none() {
                    prof["projectUnsaved"] = json!(true);
                }
                Ok(prof)
            }
            "project.scope_profile" => {
                let view = self.profile_view();
                Ok(crate::rtscope_profile::build_rtscope_profile(&view))
            }
            "project.sdo_template" => self.sdo_template(params),
            "test.contracts" => {
                crate::commands::contracts::export_contracts(&self.root, Some(&self.configuration))
            }
            "test.cli_command" => params["args"]
                .as_array()
                .ok_or_else(|| "缺少命令行参数数组".to_owned())
                .and_then(|arr| {
                    arr.iter()
                        .map(|v| {
                            v.as_str()
                                .ok_or_else(|| "命令行参数必须是字符串".to_owned())
                                .map(str::to_owned)
                        })
                        .collect::<Result<Vec<_>, _>>()
                })
                .and_then(|args| crate::commands::run(&args, None)),
            _ => Err(format!("不支持的服务操作: {action}")),
        }
    }
}

#[derive(Clone)]
pub struct RtcodeEngine {
    inner: Arc<Mutex<ProjectService>>,
}

impl RtcodeEngine {
    pub fn new(root: PathBuf, initial_project: Option<&Path>) -> Result<Self, String> {
        Ok(Self {
            inner: Arc::new(Mutex::new(ProjectService::new(root, initial_project)?)),
        })
    }

    pub fn new_studio(root: PathBuf, initial_project: Option<&Path>) -> Result<Self, String> {
        let initial = ProjectService::initialize(root.clone(), initial_project, true)?;
        let pending = initial.toolchains_pending;
        let state = Arc::new(Mutex::new(initial));
        if pending {
            let shared = Arc::clone(&state);
            std::thread::spawn(move || {
                let items = toolchains::discover(&root).unwrap_or_default();
                if let Ok(mut guard) = shared.lock()
                    && guard.toolchains_pending
                {
                    guard.toolchains_cache = items;
                    guard.toolchains_pending = false;
                    guard.revision += 1;
                }
            });
        }
        Ok(Self { inner: state })
    }

    pub fn execute(&self, action: &str, params: &Value) -> Result<Value, String> {
        self.execute_with_progress(action, params, &|_, _| {})
    }

    pub fn execute_with_progress(
        &self,
        action: &str,
        params: &Value,
        progress: &(dyn Fn(u8, &str) + Send + Sync),
    ) -> Result<Value, String> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| "工程服务内部状态异常, 请重启程序后重试".to_owned())?;
        guard.dispatch_action(action, params, progress)
    }

    pub fn serve_shm(&self, shm_path: PathBuf) -> Result<Value, String> {
        use std::io::Write;
        let server = rt_shared::shm::ShmCommandServer::create(&shm_path)?;
        let ready = json!({
            "tool": "rtcode",
            "ready": true,
            "shmPath": shm_path.display().to_string(),
            "pid": std::process::id(),
        });
        let _ = writeln!(std::io::stdout(), "{ready}");
        let _ = std::io::stdout().flush();
        let stop = AtomicBool::new(false);
        server.serve_actions(&stop, |action, params, progress| {
            if action == "server.shutdown" || action == "daemon.shutdown" {
                stop.store(true, Ordering::Release);
                return Ok(json!({"ok": true}));
            }
            self.execute_with_progress(action, params, progress)
        });
        server.shutdown();
        Ok(json!({"status": "stopped"}))
    }
}

pub fn run_shm_worker(
    root: PathBuf,
    project: Option<&Path>,
    shm_path: PathBuf,
) -> Result<Value, String> {
    let engine = RtcodeEngine::new(root, project)?;
    engine.serve_shm(shm_path)
}

#[cfg(test)]
mod progress_tests {
    use super::*;

    #[test]
    fn dual_core_progress_uses_real_counts_and_stays_monotonic() {
        let mut mapper = ProgressMapper::new(true);
        let mut events = Vec::new();
        for line in [
            "[准备] 准备",
            "[源码 1/3] 校验",
            "[目标 1/2] cm7",
            "[cm7 12/45] 编译",
            "[cm7 链接] 链接固件镜像",
            "warning: ignore",
            "[目标 2/2] cm4",
            "[cm4 0/2] 编译",
            "[cm4 2/2] 编译",
            "[bootloader] 编译",
            "[封存] 打包",
            "[完成] 刷新",
        ] {
            if let Some(ev) = mapper.step(line) {
                events.push(ev);
            }
        }
        assert_eq!(events.len(), 11);
        assert!(events[3].1.contains("12/45"));
        let pcts: Vec<u8> = events.iter().map(|(p, _)| *p).collect();
        assert!(pcts.is_sorted());
        assert_eq!(pcts.last(), Some(&98));
    }
}
