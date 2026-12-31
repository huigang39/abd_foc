use super::*;
use rt_shared::terminal::{tr, tr_format};
use std::path::Path;

fn json_input(raw: &str) -> Result<Value, String> {
    serde_json::from_str(raw).map_err(|e| tr_format!("Invalid JSON: {}", "JSON 格式错误, {}", e))
}

fn on_off(value: &str) -> Result<bool, String> {
    match value {
        "on" | "true" => Ok(true),
        "off" | "false" => Ok(false),
        _ => Err(tr("Expected on or off", "请输入 on 或 off").into()),
    }
}

fn number(raw: &str) -> Result<f64, String> {
    rt_shared::strip_number_separators(raw)
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
        .ok_or_else(|| tr_format!("Invalid number {}", "无效数值 {}", raw))
}

fn project_path(input: &str) -> Result<String, String> {
    let file = Path::new(input);
    if input.is_empty() {
        return Err(tr(
            "Missing project name or file path",
            "缺少工程名称或文件路径",
        )
        .into());
    }
    if file.exists() || file.components().count() > 1 || input.ends_with(".json") {
        return std::path::absolute(file)
            .map(|p| p.display().to_string())
            .map_err(|e| e.to_string());
    }
    Ok(input.into())
}

fn scope(args: &[&str]) -> Result<Value, String> {
    let (panel, args) = match args {
        ["--panel", id, tail @ ..] | [tail @ .., "--panel", id] => (Some(*id), tail),
        _ => (None, args),
    };
    let mut cmd =
        json!({"cmd":"scope","panel":panel,"op":args.first().copied().unwrap_or("status")});
    match args {
        [] | ["status" | "pause" | "resume" | "free" | "follow" | "all" | "clear" | "new"] => {}
        [
            "turn",
            axis @ ("motor" | "output"),
            mode @ ("single" | "multi"),
        ] => {
            cmd["axis"] = (*axis).into();
            cmd["value"] = (*mode == "single").into();
        }
        ["labels" | "fft", v] => cmd["value"] = on_off(v)?.into(),
        ["points", v] => {
            let n = rt_shared::strip_number_separators(v)
                .parse::<usize>()
                .ok()
                .filter(|n| (64..=16384).contains(n) && n.is_power_of_two())
                .ok_or_else(|| {
                    tr(
                        "FFT points must be a power of two between 64 and 16384",
                        "FFT 点数需要是 64 到 16384 之间的 2 的幂",
                    )
                    .to_owned()
                })?;
            cmd["value"] = json!(n);
        }
        ["window", v] => cmd["value"] = number(v)?.into(),
        ["scale", v] => cmd["value"] = (*v).into(),
        ["channels", "none"] => cmd["value"] = json!([]),
        ["channels", ids @ ..] if !ids.is_empty() => {
            let values = ids
                .iter()
                .flat_map(|s| s.split(','))
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>();
            if values.is_empty() {
                return Err(tr(
                    "Select at least one channel, or pass `channels none`",
                    "请选择通道, 或使用 channels none",
                )
                .into());
            }
            cmd["value"] = json!(values);
        }
        ["trigger", mode, rest @ ..] if rest.len() <= 3 => {
            cmd["value"] = (*mode).into();
            if let Some(ch) = rest.first() {
                cmd["channel"] = (*ch).into();
            }
            if let Some(level) = rest.get(1) {
                cmd["level"] = number(level)?.into();
            }
            if let Some(edge) = rest.get(2) {
                cmd["edge"] = (*edge).into();
            }
        }
        _ => {
            return Err(tr(
                "Invalid scope command; run `rtstudio help scope` for usage",
                "示波器命令格式错误, 运行 rtstudio help scope 查看用法",
            )
            .into());
        }
    }
    Ok(cmd)
}

fn navigate(args: &[&str]) -> Result<Value, String> {
    if let [id] = args
        && !id.starts_with('-')
    {
        return Ok(json!({"cmd":"navigate","target":id}));
    }
    let mut cmd = json!({"cmd":"navigate"});
    if args.is_empty() || !args.len().is_multiple_of(2) {
        return Err(tr(
            "Specify a target workspace, page, or panel",
            "请指定工作区, 页面或面板",
        )
        .into());
    }
    for pair in args.as_chunks::<2>().0 {
        let key = match pair[0] {
            "--workspace" => "workspace",
            "--page" => "page",
            "--panel" => "panel",
            "--preset" => "preset",
            flag => {
                return Err(tr_format!(
                    "Unknown navigation option {}",
                    "未知导航参数 {}",
                    flag
                ));
            }
        };
        if !cmd[key].is_null() {
            return Err(tr_format!("Duplicate option {}", "重复参数 {}", pair[0]));
        }
        cmd[key] = pair[1].into();
    }
    if ["page", "panel", "preset"]
        .iter()
        .filter(|&&k| !cmd[k].is_null())
        .count()
        > 1
    {
        return Err(tr(
            "Select only one of --page, --panel, or --preset at a time",
            "一次只能选择一个页面, 面板或布局",
        )
        .into());
    }
    Ok(cmd)
}

pub(super) fn parse(raw: &[String]) -> Result<Value, String> {
    let args = raw.iter().map(String::as_str).collect::<Vec<_>>();
    match args.as_slice() {
        ["inspect"] => Ok(json!({"cmd":"inspect"})),
        ["quit"] => Ok(json!({"cmd":"quit"})),
        ["list"] => Ok(json!({"cmd":"list","group":"views"})),
        ["list", group] => Ok(json!({"cmd":"list","group":group})),
        ["navigate" | "go", args @ ..] => navigate(args),
        [kind @ ("page" | "panel" | "preset" | "workspace"), id] => {
            Ok(json!({"cmd":"navigate",(*kind):id}))
        }
        ["open", path]
        | ["open", path, "--discard"]
        | ["project", "open", path]
        | ["project", "open", path, "--discard"]
            if !path.starts_with("--") =>
        {
            Ok(
                json!({"cmd":"project","op":"open","path":project_path(path)?,"discard":args.last()==Some(&"--discard")}),
            )
        }
        ["project", op @ ("new" | "save" | "build" | "generate")]
        | ["project", op @ "new", "--discard"]
        | ["project", op @ ("build" | "generate"), "--wait"] => Ok(
            json!({"cmd":"project","op":op,"discard":args.last()==Some(&"--discard"),"wait":args.last()==Some(&"--wait")}),
        ),
        ["get", path] if path.starts_with('/') || path.starts_with('$') => {
            Ok(json!({"cmd":"get","path":path}))
        }
        ["set", path, v] => Ok(
            json!({"cmd":"project","op":"set","path":path,"value":serde_json::from_str::<Value>(v).unwrap_or_else(|_|Value::String((*v).into()))}),
        ),
        ["set", path, "--string", v] => {
            Ok(json!({"cmd":"project","op":"set","path":path,"value":v}))
        }
        ["scope", args @ ..] => scope(args),
        ["theme", mode @ ("light" | "dark" | "system" | "schedule")] => {
            Ok(json!({"cmd":"action","spec":{"action":"set_appearance","mode":mode}}))
        }
        ["modal", "status", v] => Ok(json!({"cmd":"modal","status":on_off(v)?})),
        ["modal", "notification", id] => {
            let id = if *id == "off" {
                0
            } else {
                id.parse::<u64>().map_err(|_| {
                    tr("Expected notification ID or off", "请输入通知 ID 或 off").to_owned()
                })?
            };
            Ok(json!({"cmd":"modal","notificationId":id}))
        }
        ["sdo", "search", q] => Ok(json!({"cmd":"modal","sdoSearch":q})),
        ["sdo", "group", g] => Ok(json!({"cmd":"modal","sdoGroup":g})),
        ["pdo", "group", g] => Ok(json!({"cmd":"modal","pdoGroup":g})),
        ["invoke", service, method] | ["invoke", service, method, _] => {
            let params = if let Some(s) = args.get(3) {
                json_input(s)?
            } else {
                json!({})
            };
            if !params.is_object() {
                return Err(tr(
                    "Invoke parameters must be a JSON object",
                    "调用参数需要 JSON 对象",
                )
                .into());
            }
            Ok(
                json!({"cmd":"invoke","service":service,"method":method,"params":params,"wait":true}),
            )
        }
        ["action", spec] | ["action", "--file", spec] => {
            let input = if args.len() == 3 {
                let buf = std::fs::read_to_string(spec).map_err(|e| {
                    tr_format!("Failed to read {}: {}", "读取 {} 失败, {}", spec, e)
                })?;
                json_input(buf.trim_start_matches('\u{feff}'))?
            } else {
                json_input(spec)?
            };
            if input["action"].is_string() {
                Ok(json!({"cmd":"action","spec":input}))
            } else if input["spec"]["action"].is_string() {
                Ok(
                    json!({"cmd":"action","spec":input["spec"],"value":input["value"],"picked":input["picked"]}),
                )
            } else {
                Err(tr(
                    "Provide a workbench action JSON containing an `action` field",
                    "请提供包含 action 字段的工作台动作",
                )
                .into())
            }
        }
        [cmd, ..] => Err(tr_format!(
            "Unknown command or invalid arguments; run `rtstudio help {}` for usage",
            "未知命令或参数有误, 运行 rtstudio help {} 查看用法",
            cmd
        )),
        _ => Err(tr("Missing command", "缺少命令").into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cmd(args: &[&str]) -> Result<Value, String> {
        parse(&args.iter().map(|v| (*v).to_owned()).collect::<Vec<_>>())
    }
    #[test]
    fn turn_requires_an_axis_and_a_mode() {
        let parsed = cmd(&["scope", "turn", "motor", "single"]).unwrap();
        assert_eq!(parsed["axis"], "motor");
        assert_eq!(parsed["value"], true);
        assert_eq!(
            cmd(&["scope", "turn", "output", "multi"]).unwrap()["value"],
            false
        );
        assert!(cmd(&["scope", "turn", "both", "single"]).is_err());
        assert!(cmd(&["scope", "turn", "motor", "maybe"]).is_err());
    }

    #[test]
    fn preserve_cli_values_and_target() {
        assert_eq!(cmd(&["panel", "scope"]).unwrap()["panel"], "scope");
        assert!(cmd(&["scope", "status"]).unwrap()["panel"].is_null());
        assert!(
            cmd(&["sdo", "search", "gain"])
                .unwrap()
                .get("panel")
                .is_none()
        );
        assert!(
            cmd(&["pdo", "group", "power"])
                .unwrap()
                .get("panel")
                .is_none()
        );
        assert_eq!(
            cmd(&["open", "YITA_100P_C"]).unwrap()["path"],
            "YITA_100P_C"
        );
        assert_eq!(
            cmd(&["set", "/name", "中文 名称"]).unwrap()["value"],
            "中文 名称"
        );
        assert_eq!(
            cmd(&["set", "/name", "--string", "123"]).unwrap()["value"],
            "123"
        );
        assert_eq!(cmd(&["set", "/num", "123"]).unwrap()["value"], 123);
        assert_eq!(cmd(&["project", "build", "--wait"]).unwrap()["wait"], true);
        assert_eq!(
            cmd(&["scope", "channels", "a,b", "c", "--panel", "op::scope:2"]).unwrap()["value"],
            json!(["a", "b", "c"])
        );
        assert_eq!(
            cmd(&["theme", "schedule"]).unwrap()["spec"],
            json!({"action": "set_appearance", "mode": "schedule"})
        );
    }
    #[test]
    fn reject_incomplete_commands() {
        for args in [
            &["open"][..],
            &["project", "build", "--discard"],
            &["navigate", "--page"],
            &["scope", "points", "500"],
            &["scope", "fft", "invalid"],
            &["scope", "window", "NaN"],
            &["action", "{}"],
            &["invoke", "rtlink", "device.query", "false"],
        ] {
            assert!(cmd(args).is_err(), "{args:?}");
        }
    }
}
