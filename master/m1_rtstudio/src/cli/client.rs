use super::*;
use rt_shared::terminal::{tr, tr_format};
use std::{path::Path, time::Instant};

struct Session {
    client: rt_shared::shm::ShmCommandClient,
    pid: u64,
}

impl Session {
    fn discover() -> Option<Self> {
        let shm_path = crate::ui::cli_client::ui_shm_file();
        let client = rt_shared::shm::ShmCommandClient::open(&shm_path).ok()?;
        if !client.is_alive() {
            return None;
        }
        let pid = u64::from(client.server_pid());
        (pid > 0).then_some(Self { client, pid })
    }

    fn send(&self, mut cmd: Value) -> Result<Value, String> {
        cmd["pid"] = self.pid.into();
        let timeout = if cmd["wait"] == true {
            325
        } else if cmd["cmd"] == "project" || cmd["cmd"] == "invoke" {
            35
        } else {
            7
        };
        let payload = serde_json::to_vec(&cmd).map_err(|e| e.to_string())?;
        let reply = self
            .client
            .call_raw(&payload, Duration::from_secs(timeout), None)
            .map_err(|e| {
                tr_format!(
                    "Failed to read workbench response: {}",
                    "读取工作台响应失败, {}",
                    e
                )
            })?;
        let result: Value = serde_json::from_slice(&reply).map_err(|_| {
            tr(
                "Workbench returned an invalid response",
                "工作台未返回有效结果",
            )
            .to_owned()
        })?;
        if result["ok"] != true {
            return Err(result["error"]
                .as_str()
                .unwrap_or(tr("Workbench operation failed", "工作台操作失败"))
                .to_owned());
        }
        Ok(result)
    }
}

fn start(path: Option<&str>) -> Result<Value, String> {
    let mut args = vec![];
    if let Some(input) = path {
        let mut path = Path::new(input).to_owned();
        if path.is_relative() && !path.exists() {
            path = Path::new("projects").join(path);
        }
        let loaded = crate::ui::workbench::resolve_selection(&path)?;
        if let Some(wb) = loaded.workbench_path {
            args.extend(["--workbench".into(), wb.display().to_string()]);
        }
        if let Some(project) = loaded.project_path {
            args.extend(["--project".into(), project.display().to_string()]);
        }
    }
    let launched = crate::ui::terminal::launch_studio(None, "configure", &args)?;
    wait_ready(launched["pid"].as_u64().ok_or_else(|| {
        tr(
            "Could not confirm workbench process PID",
            "无法确认工作台进程",
        )
        .to_owned()
    })?)
}

fn wait_ready(pid: u64) -> Result<Value, String> {
    let start = Instant::now();
    let until = start + Duration::from_secs(45);
    while Instant::now() < until {
        std::thread::sleep(Duration::from_millis(55));
        if let Some(session) = Session::discover()
            && pid == session.pid
        {
            let result = session.send(json!({"cmd":"inspect"}))?;
            if result["booting"] == false {
                if !result["projectName"].is_string() {
                    return Err(result["notifications"][0]["detail"]
                        .as_str()
                        .unwrap_or(tr("Failed to load project", "工程加载失败"))
                        .to_owned());
                }
                return Ok(result);
            }
        }
    }
    Err(tr(
        "Timed out waiting for workbench startup; check window status",
        "工作台启动超时, 请查看窗口状态",
    )
    .into())
}

pub(super) fn run(args: &[String]) -> Result<Value, String> {
    let starting = args.len() == 1 && args[0] == "start";
    let cmd = if starting {
        json!({"cmd":"inspect"})
    } else {
        commands::parse(args)?
    };
    if let Some(session) = Session::discover() {
        let closing = cmd["cmd"] == "quit";
        let result = session.send(cmd)?;
        if closing {
            let end = Instant::now() + Duration::from_secs(10);
            while Session::discover().is_some_and(|s| s.pid == session.pid) {
                if Instant::now() >= end {
                    return Err(tr(
                        "Workbench is still running; check active jobs or unsaved edits",
                        "工作台仍在运行, 请检查当前任务或未保存的修改",
                    )
                    .into());
                }
                std::thread::sleep(Duration::from_millis(35));
            }
        }
        if starting && result["booting"] == true {
            return wait_ready(session.pid);
        }
        return Ok(result);
    }
    if starting {
        return start(None);
    }
    if cmd["cmd"] == "project" && cmd["op"] == "open" {
        return start(cmd["path"].as_str());
    }
    Err(tr(
        "No running workbench found; run `rtstudio start` first",
        "未找到运行中的工作台, 请先运行 rtstudio start",
    )
    .into())
}
