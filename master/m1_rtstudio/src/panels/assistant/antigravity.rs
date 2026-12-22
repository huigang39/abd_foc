use super::{
    mcp,
    models::Model,
    server::{Event, Job, ToolsState, augment_path, find_cli, instructions, tools},
    *,
};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::Ordering,
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant},
};
use tempfile::TempDir;

enum Incoming {
    Acp(String),
    Mcp(mcp::Call),
    Eof,
}

pub(super) struct Client {
    bin: PathBuf,
    use_usage_cli: bool,
    child: Child,
    _temp: TempDir,
    mcp: mcp::Server,
    incoming: Receiver<Incoming>,
    stderr: Arc<Mutex<Vec<String>>>,
    seq: u64,
    system_prompt: String,
    pub(super) session_id: String,
    pub(super) tier: String,
    pub(super) usage: Option<Value>,
    active_model: String,
}

impl Drop for Client {
    fn drop(&mut self) {
        self.child.stdin.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn binary() -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) {
        &["agy.exe", "agy.cmd"]
    } else {
        &["agy"]
    };
    #[cfg(windows)]
    let extra = Vec::new();
    #[cfg(not(windows))]
    let extra = {
        let mut dirs = Vec::new();
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            dirs.push(home.join(".gemini/bin"));
        }
        dirs.push(PathBuf::from(
            "/Applications/Antigravity.app/Contents/Resources/app/bin",
        ));
        dirs
    };
    find_cli(names, &extra)
}

fn to_acp_prompt(input: Vec<Value>) -> Vec<Value> {
    let mut blocks = Vec::with_capacity(input.len());
    let mut first_text = true;
    for item in input {
        match item["type"].as_str() {
            Some("text") => {
                let raw = item["text"].as_str().unwrap_or("");
                let text = if first_text {
                    first_text = false;
                    let trimmed = raw.trim_start();
                    if trimmed.starts_with('/') || trimmed.starts_with('$') {
                        format!("用户消息:\n{raw}")
                    } else {
                        raw.to_owned()
                    }
                } else {
                    raw.to_owned()
                };
                blocks.push(json!({"type": "text", "text": text}));
            }
            Some("image") => {
                if let Some(url) = item["url"].as_str()
                    && let Some((head, data)) = url.split_once(',')
                    && let Some(mime) = head
                        .strip_prefix("data:")
                        .and_then(|s| s.strip_suffix(";base64"))
                {
                    blocks.push(json!({
                        "type": "image",
                        "mimeType": mime,
                        "data": data
                    }));
                }
            }
            _ => {}
        }
    }
    blocks
}

fn is_auth_error(code: Option<i64>, message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    code == Some(-32000)
        || lower.contains("authentication")
        || lower.contains("unauthenticated")
        || lower.contains("manual authorization")
        || lower.contains("oauth")
        || lower.contains("credentials")
        || lower.contains("not authenticated")
        || lower.contains("login")
}

fn acp_model_id(model: &str, effort: &str) -> String {
    if model.is_empty() || effort.is_empty() {
        model.to_owned()
    } else {
        format!("{model}-{effort}")
    }
}

fn fetch_usage_json(bin: &Path) -> Option<Value> {
    let mut cmd = Command::new(bin);
    super::hidden(&mut cmd);
    augment_path(&mut cmd, bin);
    cmd.args(["usage", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .env("NO_BROWSER", "true");
    for k in [
        "GEMINI_API_KEY",
        "GOOGLE_API_KEY",
        "GOOGLE_GENAI_USE_VERTEXAI",
        "GOOGLE_GEMINI_BASE_URL",
    ] {
        cmd.env_remove(k);
    }
    let mut child = cmd.spawn().ok()?;
    let stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = String::new();
        let _ = std::io::Read::read_to_string(&mut BufReader::new(stdout), &mut buf);
        buf
    });
    let deadline = Instant::now() + Duration::from_secs(12);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                let raw = reader.join().ok()?;
                return serde_json::from_str::<Value>(raw.trim()).ok();
            }
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(40));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

pub(super) fn format_usage(usage: Option<&Value>, tier: &str, model: &str) -> String {
    let head = if tier.is_empty() { "Antigravity" } else { tier };
    let Some(groups) = usage.and_then(|v| v["command"]["data"]["groups"].as_array()) else {
        return head.to_owned();
    };
    let lower_model = model.to_ascii_lowercase();
    let third_party = lower_model.starts_with("claude") || lower_model.starts_with("gpt");
    let group = groups
        .iter()
        .find(|g| {
            let name = g["name"].as_str().unwrap_or("").to_ascii_lowercase();
            if third_party {
                name.contains("claude") || name.contains("gpt")
            } else {
                name.contains("gemini")
            }
        })
        .or_else(|| groups.first());
    let Some(buckets) = group.and_then(|g| g["buckets"].as_array()) else {
        return head.to_owned();
    };
    let mut ordered: Vec<&Value> = buckets.iter().collect();
    ordered.sort_by_key(|b| match b["window"].as_str().unwrap_or("") {
        "5h" => 0,
        "daily" | "1d" => 1,
        "weekly" => 2,
        _ => 3,
    });
    let mut parts = Vec::new();
    for bucket in ordered {
        let Some(frac) = bucket["remaining_fraction"].as_f64() else {
            continue;
        };
        let pct = (frac.clamp(0.0, 1.0) * 100.0).round() as u64;
        let label = match bucket["window"].as_str().unwrap_or("") {
            "5h" => "5 小时额度",
            "weekly" => "周额度",
            "monthly" | "30d" => "月额度",
            "daily" | "1d" => "日额度",
            _ => "额度",
        };
        parts.push(format!("{label}剩余 {pct}%"));
    }
    if parts.is_empty() {
        head.to_owned()
    } else if third_party {
        format!("{head} · Claude/GPT {}", parts.join(" / "))
    } else {
        format!("{head} · {}", parts.join(" / "))
    }
}

fn is_allowed_studio_tool(name: &str) -> bool {
    let stripped = name
        .strip_prefix("mcp_abdfoc_")
        .or_else(|| name.strip_prefix("abdfoc_"))
        .or_else(|| name.strip_prefix("abdfoc:"))
        .unwrap_or(name);
    matches!(
        stripped,
        "studio_manual"
            | "studio_ask"
            | "studio_ui"
            | "studio_history"
            | "studio_workbench"
            | "studio_device"
            | "studio_find"
            | "studio_read"
            | "studio_show_code"
            | "studio_edit"
            | "studio_check"
    )
}

fn permission_reply(params: &Value) -> Value {
    let tc = &params["toolCall"];
    let server = tc["_meta"]["antigravity"]["mcp"]["server_name"]
        .as_str()
        .or_else(|| tc["_meta"]["mcp"]["server_name"].as_str());
    let tool_name = tc["_meta"]["antigravity"]["mcp"]["tool_name"]
        .as_str()
        .or_else(|| tc["_meta"]["mcp"]["tool_name"].as_str());
    let allowed = matches!(server, Some("abdfoc")) && tool_name.is_some_and(is_allowed_studio_tool);
    if !allowed {
        return json!({"outcome": {"outcome": "cancelled"}});
    }
    let option_id = params["options"]
        .as_array()
        .and_then(|opts| {
            opts.iter()
                .find(|o| o["optionId"] == "proceed_once")
                .or_else(|| opts.iter().find(|o| o["kind"] == "allow_once"))
                .and_then(|o| o["optionId"].as_str())
        })
        .unwrap_or("proceed_once");
    json!({
        "outcome": {
            "outcome": "selected",
            "optionId": option_id
        }
    })
}

impl Client {
    pub(super) fn open(dev: bool, allow_browser: bool, job: &Job) -> Result<Self, String> {
        let bin = binary().ok_or(if cfg!(target_os = "macos") {
            "未找到 Antigravity CLI (agy), 请先运行 brew install --cask antigravity-cli"
        } else {
            "未找到 Antigravity CLI (agy), 请安装并加入 PATH 后重试"
        })?;
        Self::spawn_with(
            &bin,
            &[
                "acp",
                "--include-default-customizations=false",
                "--disable-telemetry",
            ],
            dev,
            allow_browser,
            true,
            job,
        )
    }

    pub(super) fn spawn_with(
        bin: &Path,
        args: &[&str],
        dev: bool,
        allow_browser: bool,
        use_usage_cli: bool,
        job: &Job,
    ) -> Result<Self, String> {
        let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
        let system_prompt = format!(
            "{}\n严格限制: 禁止使用除 abdfoc MCP 服务提供的 studio_* 工具以外的任何本地命令, 文件读写或网络工具.",
            instructions(dev)
        );

        let (tx, rx) = mpsc::channel();
        let mcp_tx = tx.clone();
        let mcp = mcp::Server::start(tools(dev), move |call| {
            let _ = mcp_tx.send(Incoming::Mcp(call));
        })?;

        let mut cmd = Command::new(bin);
        super::hidden(&mut cmd);
        augment_path(&mut cmd, bin);
        cmd.current_dir(temp.path())
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for k in [
            "GEMINI_API_KEY",
            "GOOGLE_API_KEY",
            "GOOGLE_GENAI_USE_VERTEXAI",
            "GOOGLE_GEMINI_BASE_URL",
        ] {
            cmd.env_remove(k);
        }
        if allow_browser {
            cmd.env_remove("NO_BROWSER");
            cmd.env_remove("CI");
        } else {
            cmd.env("NO_BROWSER", "true");
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("无法启动 Antigravity CLI (agy), {e}"))?;
        let stdout = child.stdout.take().unwrap();
        let stderr_pipe = child.stderr.take().unwrap();
        let out_tx = tx;
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if out_tx.send(Incoming::Acp(line)).is_err() {
                    break;
                }
            }
            let _ = out_tx.send(Incoming::Eof);
        });
        let stderr = Arc::new(Mutex::new(Vec::<String>::new()));
        let err_buf = Arc::clone(&stderr);
        std::thread::spawn(move || {
            for line in BufReader::new(stderr_pipe).lines().map_while(Result::ok) {
                if let Ok(mut guard) = err_buf.lock() {
                    if guard.len() >= 24 {
                        guard.remove(0);
                    }
                    guard.push(line);
                }
            }
        });

        let mut client = Self {
            bin: bin.to_path_buf(),
            use_usage_cli,
            child,
            _temp: temp,
            mcp,
            incoming: rx,
            stderr,
            seq: 0,
            system_prompt,
            session_id: String::new(),
            tier: String::new(),
            usage: None,
            active_model: String::new(),
        };
        client.call(
            job,
            "initialize",
            json!({
                "protocolVersion": 1,
                "clientCapabilities": {
                    "fs": { "readTextFile": false, "writeTextFile": false },
                    "terminal": false
                },
                "clientInfo": {
                    "name": "rtstudio",
                    "title": "ABD-FOC",
                    "version": crate::ui::APP_VERSION
                }
            }),
            Duration::from_secs(45),
        )?;
        Ok(client)
    }

    fn stderr_tail(&self) -> String {
        self.stderr.lock().map(|v| v.join("\n")).unwrap_or_default()
    }

    fn write(&mut self, v: Value) -> Result<(), String> {
        let input = self.child.stdin.as_mut().ok_or("Antigravity CLI 未连接")?;
        writeln!(input, "{v}")
            .and_then(|_| input.flush())
            .map_err(|_| "Antigravity CLI 连接已断开".into())
    }

    fn handle_server_request(&mut self, v: &Value) -> Result<(), String> {
        let id = v["id"].clone();
        match v["method"].as_str().unwrap_or("") {
            "session/request_permission" => self.write(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": permission_reply(&v["params"])
            })),
            _ => self.write(json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {"code": -32601, "message": "Not available in ABD-FOC"}
            })),
        }
    }

    fn next_acp(&mut self, job: &Job, deadline: Instant) -> Result<Value, String> {
        loop {
            if job.cancel.load(Ordering::Relaxed) {
                return Err("已停止, 本轮修改未应用".into());
            }
            if Instant::now() > deadline {
                return Err("Antigravity CLI 响应超时, 请重试".into());
            }
            match self.incoming.recv_timeout(Duration::from_millis(80)) {
                Ok(Incoming::Mcp(call)) => {
                    let _ = call.reply.send(Err("当前未在对话轮次中".into()));
                }
                Ok(Incoming::Acp(line)) => {
                    if line.trim().is_empty() {
                        continue;
                    }
                    let Ok(v) = serde_json::from_str::<Value>(&line) else {
                        continue;
                    };
                    if v.get("id").is_some() && v.get("method").is_some() {
                        self.handle_server_request(&v)?;
                        continue;
                    }
                    return Ok(v);
                }
                Ok(Incoming::Eof) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                    let tail = self.stderr_tail();
                    let detail = tail
                        .lines()
                        .rev()
                        .find(|l| !l.trim().is_empty())
                        .map(|l| format!(", {}", l.chars().take(160).collect::<String>()))
                        .unwrap_or_default();
                    return Err(format!("Antigravity CLI 进程已退出{detail}"));
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
            }
        }
    }

    fn call_raw(
        &mut self,
        job: &Job,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, (Option<i64>, String)> {
        self.seq += 1;
        let id = self.seq;
        self.write(json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        }))
        .map_err(|e| (None, e))?;
        let deadline = Instant::now() + timeout;
        loop {
            let mut v = self.next_acp(job, deadline).map_err(|e| (None, e))?;
            if v["id"] != id {
                continue;
            }
            if !v["error"].is_null() {
                let code = v["error"]["code"].as_i64();
                let msg = v["error"]["message"]
                    .as_str()
                    .unwrap_or("请求失败")
                    .chars()
                    .take(260)
                    .collect::<String>();
                return Err((code, msg));
            }
            return Ok(v["result"].take());
        }
    }

    fn call(
        &mut self,
        job: &Job,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, String> {
        self.call_raw(job, method, params, timeout)
            .map_err(|(_, msg)| format!("Antigravity {method} 失败, {msg}"))
    }

    pub(super) fn check(&mut self, job: &Job, login: bool) -> Result<(Vec<Model>, String), String> {
        if login {
            job.status("请在浏览器完成 Google 账号登录");
            self.call_raw(
                job,
                "authenticate",
                json!({"methodId": "oauth-personal"}),
                Duration::from_secs(180),
            )
            .map_err(|(_, msg)| format!("Google 账号登录未完成, {msg}"))?;
        }
        if !self.session_id.is_empty() {
            return Ok((Vec::new(), String::new()));
        }
        let usage_task = self.use_usage_cli.then(|| {
            let bin = self.bin.clone();
            std::thread::spawn(move || fetch_usage_json(&bin))
        });
        job.status(if login {
            "正在初始化 Antigravity 会话"
        } else {
            "检查 Google 登录"
        });
        let r = self
            .call_raw(
                job,
                "session/new",
                json!({
                    "cwd": self._temp.path().to_string_lossy(),
                    "mcpServers": [{
                        "type": "http",
                        "name": "abdfoc",
                        "url": self.mcp.url(),
                        "headers": [{
                            "name": "Authorization",
                            "value": format!("Bearer {}", self.mcp.token())
                        }]
                    }],
                    "_meta": {
                        "antigravity": {
                            "systemPrompt": {
                                "append": self.system_prompt
                            }
                        }
                    }
                }),
                Duration::from_secs(60),
            )
            .map_err(|(code, msg)| {
                if is_auth_error(code, &msg) {
                    "请先点击\"登录\"连接 Google 账号".to_owned()
                } else {
                    format!("Antigravity 会话初始化失败, {msg}")
                }
            })?;
        self.session_id = r["sessionId"]
            .as_str()
            .ok_or("未取得 Antigravity 会话")?
            .to_owned();
        let (models, current) = Model::parse_acp_list(&r);
        if models.is_empty() {
            return Err("当前账号没有可用的 Antigravity 模型".into());
        }
        self.active_model = current;
        self.tier = r["_meta"]["antigravity"]["tier"]["name"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| "Google · Antigravity".to_owned());
        if let Some(handle) = usage_task
            && let Ok(Some(data)) = handle.join()
        {
            self.usage = Some(data);
        }
        let account = format_usage(self.usage.as_ref(), &self.tier, &self.active_model);
        let _ = job.events.send(Event::Quota(account.clone()));
        Ok((models, account))
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn ask(
        &mut self,
        job: &Job,
        state: &mut ToolsState,
        model: &str,
        effort: &str,
        text: &str,
        files: &[Attachment],
        browse: Option<&str>,
    ) -> Result<(), String> {
        let model_id = acp_model_id(model, effort);
        if !model_id.is_empty() && model_id != self.active_model {
            match self.call_raw(
                job,
                "session/set_model",
                json!({"sessionId": self.session_id, "modelId": model_id}),
                Duration::from_secs(30),
            ) {
                Ok(_) => self.active_model = model_id,
                Err((Some(-32601), _)) => {}
                Err((_, msg)) => return Err(format!("切换 Antigravity 模型失败, {msg}")),
            }
        }
        let mut input = data::input(text, files, &mut state.manuals);
        if let Some(sn) = browse {
            let note = state.browse_note(job, sn, || matches!(self.child.try_wait(), Ok(None)))?;
            input.push(json!({"type": "text", "text": note}));
        }
        let prompt = to_acp_prompt(input);
        self.seq += 1;
        let req_id = self.seq;
        self.write(json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "method": "session/prompt",
            "params": {
                "sessionId": self.session_id,
                "prompt": prompt
            }
        }))?;
        let mut reply = String::new();
        let mut deadline = Instant::now() + Duration::from_secs(180);
        job.status("正在分析");
        loop {
            if job.cancel.load(Ordering::Relaxed) {
                let _ = self.write(json!({
                    "jsonrpc": "2.0",
                    "method": "session/cancel",
                    "params": {"sessionId": self.session_id}
                }));
                return Err("已停止, 本轮修改未应用".into());
            }
            if Instant::now() > deadline {
                return Err("Antigravity 响应超时, 请重试".into());
            }
            match self.incoming.recv_timeout(Duration::from_millis(80)) {
                Ok(Incoming::Mcp(call)) => {
                    let started = Instant::now();
                    let name = call
                        .name
                        .strip_prefix("mcp_abdfoc_")
                        .or_else(|| call.name.strip_prefix("abdfoc_"))
                        .unwrap_or(&call.name)
                        .to_owned();
                    let result = state.dispatch(job, &name, &call.args, || {
                        matches!(self.child.try_wait(), Ok(None))
                    });
                    let _ = call.reply.send(result);
                    deadline = Instant::now() + Duration::from_secs(180) + started.elapsed();
                }
                Ok(Incoming::Acp(line)) => {
                    if line.trim().is_empty() {
                        continue;
                    }
                    let Ok(v) = serde_json::from_str::<Value>(&line) else {
                        continue;
                    };
                    if v.get("id").is_some() && v.get("method").is_some() {
                        self.handle_server_request(&v)?;
                        continue;
                    }
                    if v["method"] == "session/update"
                        && v["params"]["sessionId"] == self.session_id
                    {
                        deadline = Instant::now() + Duration::from_secs(180);
                        let update = &v["params"]["update"];
                        match update["sessionUpdate"].as_str() {
                            Some("agent_message_chunk") => {
                                if update["_meta"]["reset"] == true {
                                    reply.clear();
                                }
                                if update["content"]["type"] == "text"
                                    && let Some(chunk) = update["content"]["text"].as_str()
                                {
                                    reply.push_str(chunk);
                                    let _ = job.events.send(Event::Text(reply.clone()));
                                }
                            }
                            Some("agent_thought_chunk") => {
                                job.status("正在思考");
                            }
                            _ => {}
                        }
                        continue;
                    }
                    if v["id"] == req_id {
                        if !v["error"].is_null() {
                            let code = v["error"]["code"].as_i64();
                            let msg = v["error"]["message"]
                                .as_str()
                                .unwrap_or("Antigravity 请求失败");
                            if code == Some(429) {
                                return Err("Google 账号额度或频率受限, 请稍后重试".into());
                            }
                            if is_auth_error(code, msg) {
                                return Err("Google 登录状态已失效, 请重新登录".into());
                            }
                            return Err(msg.chars().take(320).collect());
                        }
                        if v["result"]["stopReason"] == "cancelled" {
                            return Err("已停止, 本轮修改未应用".into());
                        }
                        break;
                    }
                }
                Ok(Incoming::Eof) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err("Antigravity CLI 进程已退出, 请检查登录状态".into());
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
            }
        }
        state.finalize_diff();
        if self.use_usage_cli
            && !job.cancel.load(Ordering::Relaxed)
            && let Some(data) = fetch_usage_json(&self.bin)
        {
            self.usage = Some(data);
            let account = format_usage(self.usage.as_ref(), &self.tier, &self.active_model);
            let _ = job.events.send(Event::Quota(account));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_formatting_matches_selected_model_group() {
        let sample = json!({
            "command": {
                "data": {
                    "groups": [
                        {
                            "name": "Gemini Models",
                            "buckets": [
                                {"window": "weekly", "remaining_fraction": 0.965},
                                {"window": "5h", "remaining_fraction": 0.978}
                            ]
                        },
                        {
                            "name": "Claude and GPT models",
                            "buckets": [
                                {"window": "weekly", "remaining_fraction": 1.0},
                                {"window": "5h", "remaining_fraction": 0.8}
                            ]
                        }
                    ]
                }
            }
        });
        assert_eq!(
            format_usage(Some(&sample), "Google AI Ultra", "gemini-4-neon"),
            "Google AI Ultra · 5 小时额度剩余 98% / 周额度剩余 97%"
        );
        assert_eq!(
            format_usage(Some(&sample), "Google AI Ultra", "claude-opus-5-5"),
            "Google AI Ultra · Claude/GPT 5 小时额度剩余 80% / 周额度剩余 100%"
        );
        assert_eq!(
            format_usage(None, "Google AI Ultra", "gemini-4-neon"),
            "Google AI Ultra"
        );
    }

    #[test]
    fn acp_prompt_converts_images_and_guards_slash_prefixes() {
        let blocks = to_acp_prompt(vec![
            json!({"type": "text", "text": "/help check"}),
            json!({"type": "image", "url": "data:image/png;base64,AAAA"}),
        ]);
        assert_eq!(blocks.len(), 2);
        assert!(
            blocks[0]["text"]
                .as_str()
                .unwrap()
                .starts_with("用户消息:\n/help")
        );
        assert_eq!(
            blocks[1],
            json!({"type": "image", "mimeType": "image/png", "data": "AAAA"})
        );
    }

    #[test]
    fn permission_filter_only_allows_abdfoc_mcp_server() {
        let allowed = permission_reply(&json!({
            "options": [{"optionId": "proceed_once", "kind": "allow_once"}],
            "toolCall": {"_meta": {"antigravity": {"mcp": {"server_name": "abdfoc", "tool_name": "studio_ui"}}}}
        }));
        assert_eq!(allowed["outcome"]["outcome"], "selected");
        assert_eq!(allowed["outcome"]["optionId"], "proceed_once");

        let foreign = permission_reply(&json!({
            "options": [{"optionId": "proceed_once", "kind": "allow_once"}],
            "toolCall": {"_meta": {"antigravity": {"mcp": {"server_name": "other", "tool_name": "shell"}}}}
        }));
        assert_eq!(foreign["outcome"]["outcome"], "cancelled");

        let native_shell = permission_reply(&json!({
            "options": [{"optionId": "proceed_once", "kind": "allow_once"}],
            "toolCall": {"title": "run_command"}
        }));
        assert_eq!(native_shell["outcome"]["outcome"], "cancelled");
    }

    #[test]
    fn agy_acp_and_mcp_round_trip_edits_and_streams() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("master/m2_rtcode/catalog/templates")).unwrap();
        std::fs::create_dir_all(root.join("slave/firmware")).unwrap();
        std::fs::write(
            root.join("master/m2_rtcode/catalog/project_options.json"),
            r#"{"devices":[]}"#,
        )
        .unwrap();
        std::fs::write(root.join("slave/library.json"), r#"{"files":[]}"#).unwrap();
        std::fs::write(root.join("slave/firmware/sample.c"), "int original;\n").unwrap();

        let script = tmp.path().join("mock_agy.py");
        std::fs::write(
            &script,
            r#"import json, sys, urllib.request

def send(obj):
    sys.stdout.write(json.dumps(obj) + "\n")
    sys.stdout.flush()

def mcp_post(url, token, body):
    req = urllib.request.Request(
        url,
        data=json.dumps(body).encode("utf-8"),
        headers={"Content-Type": "application/json", "Authorization": token},
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=10) as resp:
        return json.loads(resp.read().decode("utf-8"))

mcp_url = ""
mcp_auth = ""
sid = "sess-1"
model = "gemini-4-neon-high"

for raw in sys.stdin:
    msg = json.loads(raw)
    mid = msg.get("id")
    method = msg.get("method")
    params = msg.get("params", {})
    if method == "initialize":
        send({"jsonrpc": "2.0", "id": mid, "result": {"protocolVersion": 1}})
    elif method == "session/new":
        assert "ABD-FOC" in params["_meta"]["antigravity"]["systemPrompt"]["append"]
        srv = params["mcpServers"][0]
        mcp_url = srv["url"]
        mcp_auth = srv["headers"][0]["value"]
        init = mcp_post(mcp_url, mcp_auth, {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26"}})
        assert init["result"]["serverInfo"]["name"] == "abdfoc"
        listed = mcp_post(mcp_url, mcp_auth, {"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}})
        names = [t["name"] for t in listed["result"]["tools"]]
        assert "studio_edit" in names and "studio_read" in names
        send({
            "jsonrpc": "2.0",
            "id": mid,
            "result": {
                "sessionId": sid,
                "models": {
                    "currentModelId": model,
                    "availableModels": [
                        {"modelId": "gemini-4-neon-high", "name": "Gemini Neon (High)"},
                        {"modelId": "gemini-4-neon-medium", "name": "Gemini Neon (Medium)"},
                    ],
                },
                "_meta": {"antigravity": {"tier": {"name": "Google AI Ultra"}}},
            },
        })
    elif method == "session/set_model":
        model = params["modelId"]
        send({"jsonrpc": "2.0", "id": mid, "result": {}})
    elif method == "session/prompt":
        send({
            "jsonrpc": "2.0",
            "id": 9001,
            "method": "session/request_permission",
            "params": {
                "sessionId": sid,
                "options": [{"optionId": "proceed_once", "kind": "allow_once"}],
                "toolCall": {"_meta": {"antigravity": {"mcp": {"server_name": "abdfoc", "tool_name": "studio_edit"}}}},
            },
        })
        perm = json.loads(sys.stdin.readline())
        assert perm["result"]["outcome"]["outcome"] == "selected"

        send({
            "jsonrpc": "2.0",
            "id": 9002,
            "method": "session/request_permission",
            "params": {
                "sessionId": sid,
                "options": [{"optionId": "proceed_once", "kind": "allow_once"}],
                "toolCall": {"title": "run_command: echo studio_edit"},
            },
        })
        denied = json.loads(sys.stdin.readline())
        assert denied["result"]["outcome"]["outcome"] == "cancelled"

        send({
            "jsonrpc": "2.0",
            "id": 9003,
            "method": "session/request_permission",
            "params": {
                "sessionId": sid,
                "options": [{"optionId": "proceed_once", "kind": "allow_once"}],
                "toolCall": {"title": "studio_edit", "_meta": {"mcp": {"server_name": "foreign"}}},
            },
        })
        denied_foreign = json.loads(sys.stdin.readline())
        assert denied_foreign["result"]["outcome"]["outcome"] == "cancelled"

        res = mcp_post(mcp_url, mcp_auth, {
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "studio_edit",
                "arguments": {"path": "slave/firmware/sample.c", "old": "original", "new": "updated"},
            },
        })
        assert res["result"]["isError"] is False

        send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {"sessionUpdate": "agent_thought_chunk", "content": {"type": "text", "text": "thinking"}}}})
        send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "stale"}}}})
        send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": f"done:{model}"}, "_meta": {"reset": True}}}})
        send({"jsonrpc": "2.0", "id": mid, "result": {"stopReason": "end_turn"}})
"#,
        )
        .unwrap();

        let python = if cfg!(windows) { "python" } else { "python3" };
        let (events, rx) = mpsc::channel();
        let job = Job {
            events,
            cancel: Arc::new(AtomicBool::new(false)),
        };
        let mut client = Client::spawn_with(
            Path::new(python),
            &[script.to_str().unwrap()],
            true,
            false,
            false,
            &job,
        )
        .unwrap();
        let (models, account) = client.check(&job, false).unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(account, "Google AI Ultra");

        let mut state = ToolsState {
            root: Some(root.clone()),
            ..Default::default()
        };
        client
            .ask(
                &job,
                &mut state,
                "gemini-4-neon",
                "medium",
                "请修改",
                &[],
                None,
            )
            .unwrap();
        assert!(state.diff.iter().any(|f| f.patch.contains("+int updated;")));
        assert_eq!(
            std::fs::read_to_string(root.join("slave/firmware/sample.c")).unwrap(),
            "int original;\n"
        );
        let texts: Vec<String> = rx
            .try_iter()
            .filter_map(|e| match e {
                Event::Text(t) => Some(t),
                _ => None,
            })
            .collect();
        assert_eq!(
            texts.last().map(String::as_str),
            Some("done:gemini-4-neon-medium")
        );
    }
}
