use super::*;

#[derive(Debug, PartialEq)]
pub(super) struct Plan {
    pub title: String,
    pub detail: String,
    pub preview: Option<super::preview::Preview>,
    pub command: Value,
    pub(super) guard: Value,
}

pub(super) fn entries<'a>(fast: &Value, full: &'a Value) -> Result<&'a [Value], String> {
    if fast["connected"] != true
        || !fast["deviceSessionId"].is_i64()
        || fast["deviceSessionId"] != full["deviceSessionId"]
        || full["sdoSource"] != "firmware"
    {
        return Err("请先连接并读取当前设备的 SDO".into());
    }
    full["sdoEntries"]
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| "尚未取得设备 SDO".into())
}

pub(super) fn prepare(ctx: &StudioCtx, op: &Operation) -> Result<Plan, String> {
    if ctx.active_job.get_untracked().is_some()
        || ctx.connection_pending.get_untracked()
        || ctx.connection_prompt.get_untracked().is_some()
        || ctx.sdo_pending.get_untracked().is_some()
        || ctx.pending_edits.get_untracked() != 0
    {
        return Err("工程或设备操作未结束, 请稍后再试".into());
    }
    build(
        op,
        &ctx.link_fast.get_untracked(),
        &ctx.link_full.get_untracked(),
        &ctx.code_state.get_untracked(),
    )
}

fn invoke_link(method: &str, params: Value) -> Value {
    json!({"cmd":"invoke","service":"rtlink","method":method,"params":params})
}

pub(super) fn build(
    op: &Operation,
    fast: &Value,
    full: &Value,
    code: &Value,
) -> Result<Plan, String> {
    if let Operation::Workbench { name, arguments } = op {
        return workbench::plan(name, arguments, fast, full, code);
    }
    let Operation::Device {
        action,
        index,
        value,
        duration_ms: ms,
    } = op
    else {
        return Err("无效请求".into());
    };
    if !value.is_finite() || index.len() > 24 {
        return Err("请求格式无效".into());
    }
    let name = code["projectName"].as_str().unwrap_or("未命名工程");
    let conn = &full["connection"];
    let project = json!([code["projectPath"], code["revision"], code["dirty"]]);
    let connected = fast["connected"].as_bool().ok_or("连接状态未知")?;
    let enabled = fast["enabled"] == true;
    let in_use = enabled
        || fast["disableAvailable"] == true
        || fast["jogActive"] == true
        || fast["rxpdoValues"]["controlword"].as_f64() == Some(15.);
    if action == "build" {
        if code["projectPath"].as_str().is_none_or(str::is_empty) {
            return Err("请先打开工程".into());
        }
        return Ok(Plan {
            title: "构建固件".into(),
            preview: None,
            detail: format!("工程 {name}\n将生成工程配置并编译固件, 更新该工程的构建产物."),
            command: json!({"cmd":"project","op":"build","wait":true}),
            guard: project,
        });
    }
    if full["assistedControlVersion"] != 1 || full["connected"] != connected {
        return Err("连接状态尚未同步或 RTLink 版本过旧, 未下发操作".into());
    }
    if action == "connect" || action == "flash" {
        if connected || in_use {
            return Err("请先失能并断开连接".into());
        }
        if action == "flash" {
            return flash(code, conn, project);
        }
        return Ok(Plan {
            title: "连接设备".into(),
            preview: None,
            detail: format!(
                "工程 {name}\n{}\n按当前连接设置打开设备编号选择窗口.",
                fast["connectionSummary"].as_str().unwrap_or("")
            ),
            command: json!({"cmd":"connection_prompt"}),
            guard: json!([project, fast["transport"], conn]),
        });
    }
    let id = fast["deviceSessionId"].as_i64().ok_or("尚未连接设备")?;
    let mode = fast["effectiveMode"].as_i64().ok_or("控制模式未知")?;
    if !connected || full["deviceSessionId"] != id {
        return Err("设备会话不匹配".into());
    }
    let who = format!(
        "工程 {name} · {} · SN {} · 会话 {id}",
        fast["transport"].as_str().unwrap_or(""),
        fast["deviceSn"].as_str().unwrap_or("未填写")
    );
    let params = json!({"expectedSessionId":id,"expectedMode":mode});
    let guard = json!([
        project,
        id,
        mode,
        enabled,
        fast["disableAvailable"],
        fast["jogActive"],
        fast["transport"],
        fast["rxpdoValues"]["controlword"],
        fast["rxpdoValues"]["target"],
        fast["rxpdoValues"]["velocity_ff"],
        fast["rxpdoValues"]["torque_ff"]
    ]);
    let (title, detail, command) = match action.as_str() {
        "disconnect" if !in_use => (
            "断开连接",
            "停止本次设备通信和记录.".into(),
            invoke_link("device.disconnect", params),
        ),
        "disable" => (
            "失能",
            "撤销使能, 同时中止正在运行的运动或校准.".into(),
            invoke_link("device.disable", params),
        ),
        "neutral" if fast["jogActive"] != true => (
            "归零指令",
            "位置模式保持执行时的当前位置, 其他模式目标清零. 前馈清零.".into(),
            invoke_link("pdo.zero", json!({"deviceSessionId":id,"expectedMode":mode})),
        ),
        "enable" if !in_use => (
            "使能设备",
            "设备即将通电使能并输出力矩. 位置模式保持当前位置, 其他模式目标值与前馈均清零. 请确认现场安全并可随时停机.".into(),
            invoke_link("pdo.enable_neutral", params),
        ),
        "jog" => jog(fast, *value, *ms, params)?,
        "sdo_refresh" => (
            "读取 SDO",
            "从当前设备重新读取 SDO.".into(),
            invoke_link("sdo.read", params),
        ),
        "sdo_tune" | "sdo_stage" | "sdo_save" => sdo(fast, full, action, index, *value, in_use, params)?,
        _ => return Err("未知操作或设备当前状态不允许执行".into()),
    };
    let status = if enabled { "已使能" } else { "未使能" };
    let label = full["modeOptions"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|m| m["value"].as_i64() == Some(mode))
        .and_then(|m| m["label"].as_str())
        .unwrap_or("模式");
    Ok(Plan {
        title: title.into(),
        preview: None,
        detail: format!("{who}\n{status} · {label} ({mode})\n{detail}"),
        command,
        guard,
    })
}

type ActionPlan = Result<(&'static str, String, Value), String>;

fn jog(fast: &Value, value: f64, ms: u64, mut params: Value) -> ActionPlan {
    let enabled = fast["enabled"] == true;
    let mode = fast["effectiveMode"].as_i64().ok_or("控制模式未知")?;
    let commands = &fast["rxpdoValues"];
    if !enabled
        || mode != 9
        || fast["targetUnit"] != "rad/s"
        || fast["jogActive"] == true
        || fast["waveforms"]["running"] == true
        || fast["trajectory"]["running"] == true
        || commands["controlword"].as_f64() != Some(15.)
        || ["target", "velocity_ff", "torque_ff"]
            .iter()
            .any(|k| commands[*k].as_f64().unwrap_or(0.) != 0.)
    {
        return Err("试转要求 CSV 已使能, 目标与前馈为零, 且没有其他运动任务".into());
    }
    if !(100..=60000).contains(&ms)
        || value == 0.
        || !fast["targetMax"]
            .as_f64()
            .is_some_and(|max| value.abs() <= max)
    {
        return Err("速度超出当前范围或时长不在 100 至 60000 ms 内".into());
    }
    params["velocity"] = value.into();
    params["durationMs"] = ms.into();
    let info = format!(
        "CSV 输出轴 {value:+} rad/s, 持续 {ms} ms\n按指令估算位移 {:+.5} rad. 到时由 RTLink 下发失能. 请确认行程充足, 台架固定且现场可立即停机.",
        value * (ms as f64) * 0.001
    );
    Ok(("限时试转", info, invoke_link("pdo.jog", params)))
}

fn sdo(
    fast: &Value,
    full: &Value,
    action: &str,
    index: &str,
    value: f64,
    in_use: bool,
    mut params: Value,
) -> ActionPlan {
    let items = entries(fast, full)?;
    if !full["sdoVersion"].as_array().is_some_and(|a| a.len() == 2) {
        return Err("请重新读取 SDO".into());
    }
    params["expectedSdoVersion"] = full["sdoVersion"].clone();
    params["expectedEnabled"] = fast["enabled"].clone();
    Ok(if action == "sdo_save" {
        if in_use {
            return Err("请先失能".into());
        }
        params["requireDisabled"] = true.into();
        (
            "写入全部暂存的 SDO",
            "设备会保存当前全部暂存值, 包括此前手动暂存的修改. 重启后生效.".into(),
            invoke_link("sdo.save", params),
        )
    } else {
        let temporary = action == "sdo_tune";
        let mut matching = items.iter().filter(|e| {
            ["index", "id"].iter().any(|k| {
                e[*k]
                    .as_str()
                    .is_some_and(|s| s.eq_ignore_ascii_case(index))
            })
        });
        let row = matching.next().ok_or("未找到该 SDO 索引")?;
        if matching.next().is_some()
            || row["preview"] == true
            || row["writable"] != true
            || row["hidden"] == true
            || !row["id"].is_string()
        {
            return Err("索引不唯一或该 SDO 只读".into());
        }
        if row["requiresDisabled"] == true && in_use {
            return Err("此项要求先失能".into());
        }
        if temporary && row["activeValue"].is_null() {
            return Err("此项没有独立临时值, 未写入".into());
        }
        if !row["min"].as_f64().is_some_and(|n| value >= n)
            || !row["max"].as_f64().is_some_and(|n| value <= n)
            || (row["integer"] == true && value.fract() != 0.)
            || (row["type"] == "bool" && !matches!(value, 0. | 1.))
        {
            return Err("数值不符合该项设备范围或类型".into());
        }
        let old = &row[if temporary { "activeValue" } else { "value" }];
        let unit = row["unit"].as_str().unwrap_or("");
        params["key"] = row["id"].clone();
        params["value"] = value.into();
        params["expectedValue"] = old.clone();
        params["temporary"] = temporary.into();
        params["requireDisabled"] = row["requiresDisabled"].clone();
        let (title, note) = if temporary {
            ("临时调节 SDO", "立即改变运行值, 不保存.")
        } else {
            ("暂存 SDO", "写到设备暂存区, 不执行持久化.")
        };
        (
            title,
            format!(
                "{} · {}  {}\n{old} → {value} {unit}\n{note}",
                row["group"].as_str().unwrap_or(""),
                row["label"].as_str().unwrap_or(""),
                row["index"].as_str().unwrap_or("")
            ),
            invoke_link("sdo.write", params),
        )
    })
}

fn flash(code: &Value, conn: &Value, guard: Value) -> Result<Plan, String> {
    if code["dirty"] != false {
        return Err("请保存并构建当前工程".into());
    }
    let probe = conn["debuggerProbe"]
        .as_str()
        .filter(|s| s.parse::<u32>().is_ok_and(|v| v > 0))
        .ok_or("请先选择调试器")?;
    let device = conn["debuggerDevice"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("未选择目标芯片")?;
    let dir = Path::new(code["projectPath"].as_str().ok_or("请打开工程")?)
        .parent()
        .ok_or("工程目录无效")?
        .join("build");
    let manifest: Value = serde_json::from_slice(
        &std::fs::read(dir.join("manifest.json")).map_err(|_| "请先构建固件")?,
    )
    .map_err(|_| "构建清单无效")?;
    let outputs = manifest["artifacts"].as_array().ok_or("缺少构建产物")?;
    let artifact = ["hex", "bin"]
        .iter()
        .find_map(|kind| outputs.iter().find(|a| a["kind"] == *kind))
        .ok_or("当前工程没有可烧录的固件")?;
    let file = Path::new(artifact["path"].as_str().ok_or("固件路径无效")?)
        .file_name()
        .ok_or("固件文件名无效")?;
    let path = dir.join(file);
    if !path.is_file() || manifest["status"] != "built" || manifest["firmwareReady"] != true {
        return Err("构建尚未完成或文件已丢失".into());
    }
    let digest = artifact["sha256"]
        .as_str()
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("缺少固件摘要")?;
    let detail = format!(
        "工程 {} · {device} · 调试器 S/N {probe}\n{}\nSHA-256 {}...\n将覆盖固件, 写入工程参数并重启目标板. 请确认目标板已失能且现场有人看护.",
        code["projectName"].as_str().unwrap_or(""),
        display_path(&path),
        &digest[..16]
    );
    Ok(Plan {
        title: "烧录固件".into(),
        preview: None,
        detail,
        guard,
        command: invoke_link(
            "update.transfer",
            json!({"path":path,"expectedImage":{"device":device,"probe":probe,"digest":digest}}),
        ),
    })
}

pub(super) fn report(cmd: &Value, result: &Value) -> Value {
    if result["ok"] != true {
        return json!({"ok":false,"error":result["error"].as_str().unwrap_or("操作失败")});
    }
    let raw = &result["result"];
    if let Some(path) = raw["exportedPath"].as_str() {
        return json!({"ok":true,"exportedPath":path});
    }
    let state = raw.get("state").unwrap_or(raw);
    if cmd["method"] == "sdo.write" {
        let p = &cmd["params"];
        let row = state["sdoEntries"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|r| r["id"] == p["key"]);
        let field = if p["temporary"] == true {
            "activeValue"
        } else {
            "value"
        };
        let Some(actual) = row.and_then(|r| r.get(field)).and_then(|v| {
            v.as_f64()
                .or_else(|| v.as_bool().map(|v| f64::from(u8::from(v))))
        }) else {
            return json!({"ok":false,"error":"未取得写入后的读回值, 禁止自动重试"});
        };
        if state["deviceSessionId"] != p["expectedSessionId"]
            || Some(actual as f32) != p["value"].as_f64().map(|v| v as f32)
        {
            return json!({"ok":false,"error":"设备或读回值不符, 请人工核对"});
        }
        return json!({"ok":true,"readBack":actual});
    }
    json!({"ok":true,"message":result["message"].as_str().unwrap_or("请求已下发, 实际运行状态请核对反馈"),
        "connected":state["connected"],"enabled":state["enabled"],"jogActive":state["jogActive"]})
}
