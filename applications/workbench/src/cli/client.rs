use super::*;
use std::{path::Path, time::Instant};

struct Session {
    port: u16,
    pid: u64,
    control: bool,
}

impl Session {
    fn discover() -> Option<Self> {
        let file = std::env::temp_dir().join("rtstudio/rtstudio-ui.json");
        let doc: Value = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
        if doc["tool"] != "rtstudio" {
            return None;
        }
        Some(Self {
            port: u16::try_from(doc["port"].as_u64()?).ok()?,
            pid: doc["pid"].as_u64()?,
            control: doc["controlVersion"] == 1,
        })
    }
    fn connect(&self) -> std::io::Result<TcpStream> {
        TcpStream::connect_timeout(
            &([127, 0, 0, 1], self.port).into(),
            Duration::from_millis(600),
        )
    }
    fn send(&self, mut socket: TcpStream, mut cmd: Value) -> Result<Value, String> {
        if cmd["cmd"] != "inspect" && !self.control {
            return Err("当前工作台版本不支持命令控制, 请保存工程并重新启动新版 rtstudio".into());
        }
        cmd["pid"] = self.pid.into();
        let timeout = if cmd["wait"] == true {
            325
        } else if cmd["cmd"] == "project" {
            35
        } else {
            7
        };
        socket
            .set_read_timeout(Some(Duration::from_secs(timeout)))
            .map_err(|e| e.to_string())?;
        socket
            .set_write_timeout(Some(Duration::from_secs(5)))
            .map_err(|e| e.to_string())?;
        writeln!(socket, "{cmd}").map_err(|e| e.to_string())?;
        let mut line = String::new();
        BufReader::new(socket)
            .read_line(&mut line)
            .map_err(|e| format!("读取工作台响应失败, {e}"))?;
        let result: Value = serde_json::from_str(&line).map_err(|_| "工作台未返回有效结果")?;
        if result["ok"] != true {
            return Err(result["error"]
                .as_str()
                .unwrap_or("工作台操作失败")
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
        let loaded = rtstudio_ui::workbench::resolve_selection(&path)?;
        if let Some(wb) = loaded.workbench_path {
            args.extend(["--workbench".into(), wb.display().to_string()]);
        }
        if let Some(project) = loaded.project_path {
            args.extend(["--project".into(), project.display().to_string()]);
        }
    }
    let launched = rtstudio_ui::terminal::launch_studio(None, "configure", &args)?;
    wait_ready(launched["pid"].as_u64().ok_or("无法确认工作台进程")?)
}

fn wait_ready(pid: u64) -> Result<Value, String> {
    let start = Instant::now();
    let timeout = Duration::from_secs(25);
    let deadline = start + Duration::from_secs(300);
    let mut until = start + timeout;
    let mut delay = Duration::from_millis(65);
    while Instant::now() < until {
        std::thread::sleep(delay);
        if let Some(session) = Session::discover()
            && pid == session.pid
            && let Ok(socket) = session.connect()
        {
            let result = session.send(socket, json!({"cmd":"inspect"}))?;
            if result["booting"] == false {
                if !result["projectName"].is_string() {
                    return Err(result["notifications"][0]["detail"]
                        .as_str()
                        .unwrap_or("工程加载失败")
                        .to_owned());
                }
                return Ok(result);
            }
            if matches!(
                result["startupStage"].as_str(),
                Some("building_tools" | "waiting_for_cargo")
            ) {
                until = (Instant::now() + timeout).min(deadline);
                delay = Duration::from_millis(300);
            } else {
                delay = Duration::from_millis(65);
            }
        }
    }
    Err("工作台启动超时, 请查看窗口状态".into())
}

pub(super) fn run(args: &[String]) -> Result<Value, String> {
    let starting = args.len() == 1 && args[0] == "start";
    let cmd = if starting {
        json!({"cmd":"inspect"})
    } else {
        commands::parse(args)?
    };
    if let Some(session) = Session::discover() {
        match session.connect() {
            Ok(socket) => {
                let closing = cmd["cmd"] == "quit";
                let result = session.send(socket, cmd)?;
                if closing {
                    let end = Instant::now() + Duration::from_secs(10);
                    while Session::discover().is_some_and(|s| s.pid == session.pid) {
                        if Instant::now() >= end {
                            return Err("工作台仍在运行, 请检查当前任务或未保存的修改".into());
                        }
                        std::thread::sleep(Duration::from_millis(40));
                    }
                }
                if starting && result["booting"] == true {
                    return wait_ready(session.pid);
                }
                return Ok(result);
            }
            Err(e)
                if !matches!(
                    e.kind(),
                    std::io::ErrorKind::ConnectionRefused | std::io::ErrorKind::TimedOut
                ) =>
            {
                return Err(format!("连接工作台失败, {e}"));
            }
            _ => {}
        }
    }
    if starting {
        return start(None);
    }
    if cmd["cmd"] == "project" && cmd["op"] == "open" {
        return start(cmd["path"].as_str());
    }
    Err("未找到运行中的工作台, 请先运行 rtstudio start".into())
}
