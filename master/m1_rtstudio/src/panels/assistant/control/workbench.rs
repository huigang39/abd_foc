use super::plan::Plan;
use super::*;

const MUTATIONS: &str = "set_peripheral_pin set_pwm_timer set_pointer set_observer_selections set_sensorless_param set_sensorless_child_param set_encoder_bitrate set_torque_bitrate set_mcu apply_board_preset apply_actuator_preset toggle_module toggle_child set_compiled_children set_communication_selection set_canfd_config set_angle_delay set_board_ntc set_current_offset_cal set_optional_schedule_tasks set_schedule_task_freq set_schedule_task_priority set_selected_faults move_fault_bit set_fault_bit reset_fault_word set_fault_rule set_fault_detection set_calibration_features set_actuator_sensors apply_driver_device bind_sensor_interface set_flash_mode set_flash_single set_flash_start set_flash_end rescan_toolchains set_codebase set_sdk import_component check_components update_component reload_schemas recheck set_boot_jump_address set_boot_mode export_bundle";
const LINK: &[(&str, &str)] = &[
    ("device.configure", "修改连接设置"),
    ("device.discover", "发现或扫描设备接口"),
    ("device.clear_fault", "清除故障"),
    ("device.reboot", "重启设备"),
    ("workflow.start", "启动校准, 设备可能运动或升温"),
    ("workflow.confirm", "写入校准结果"),
    ("workflow.discard", "放弃校准结果"),
    ("pdo.mode", "切换控制模式并设置中性指令"),
    ("pdo.manual", "下发持续运动指令, 目标保持至新指令或失能"),
    ("waveform.set", "设置运动波形"),
    ("waveform.toggle", "切换波形运动状态"),
    ("trajectory.load", "载入 CSV 轨迹文件"),
    ("trajectory.set", "设置 CSV 轨迹参数与列映射"),
    ("trajectory.toggle", "切换 CSV 轨迹下发状态"),
    ("gravity.capture_ref", "采集重力参考"),
    ("gravity.check_id", "检查重力辨识"),
    ("gravity.set_params", "设置重力参数"),
    ("gravity.start_id", "启动重力辨识, 设备将运动"),
    ("gravity.stop", "停止重力控制"),
    ("gravity.toggle_comp", "切换重力补偿 (开启后设备将输出力矩)"),
    ("gravity.confirm", "保存重力辨识"),
    ("gravity.discard", "放弃重力辨识"),
    ("sound.demo", "载入演示乐曲"),
    ("sound.load", "载入 MIDI 文件"),
    ("sound.set", "设置电机发声参数"),
    ("sound.seek", "跳转播放位置"),
    (
        "sound.toggle_play",
        "切换电机发声播放, 开始时会使能并激励电机",
    ),
    ("sound.stop", "停止电机发声"),
    ("logs.clear", "清空当前日志"),
    ("sdo.restore", "暂存设备默认 SDO"),
];
pub(super) fn tool() -> Value {
    json!({"type":"function","name":"studio_workbench",
        "description":"Full ABD-FOC workbench controls in both modes. Call name=catalog with arguments={} first to discover operations. arguments is ONE JSON object encoded as a string. Reads and display operations are direct. All changes to data, device commands, calibration and writes require one separate local confirmation each. Never retry automatically or use to bypass a rejection.",
        "inputSchema":{"type":"object","additionalProperties":false,"required":["name","arguments"],
        "properties":{"name":{"type":"string"},"arguments":{"type":"string"}}}})
}

fn catalog() -> Value {
    json!({
        "read":"read {source:project|device|live|scope|ui|workbench, pointer:JSON pointer}. Empty pointer lists top-level keys. Drill down e.g. project /configuration, live /workflows, device /modeOptions. Optional offset and limit (up to 64 array rows). list {group:projects|pages|panels|channels|views|presets|workspaces}. Offline SQLite: studio_history.",
        "display":"float_panel {panel} opens or focuses a native window without leaving the chat. close_float {panel}. toggle_panel {panel,workspace}. modal {status,sdoSearch,sdoLayer,sdoGroup,pdoGroup,notificationId}. open_updates, open_components, guide {step}, set_appearance {mode}, apply_preset {workspace,preset}. Use studio_ui for navigation, live data, logs, SDO, scopes.",
        "scope":"scope.scale {value:dual|single|normalized}, scope.turn {axis,value:bool}, scope.channels {value:[ids]}, scope.toggle_channel {channel}, scope.trigger {value,channel,edge,level}, scope.clear. Optional panel. scope.configure {action,value} supports cursors, tabs, channels, trigger, scale, zoom. scope.export exports current data.",
        "project":"project.new, project.open {stem:listed workspace id}, project.save, project.generate, project.set {path:/configuration-relative-pointer,value}, project.mutate {op,...} as defined in workbench page bindings. Use studio_device for build and flash.",
        "projectReview":"project.set and project.mutate accept up to 64 KiB of JSON per operation. One complete table can be reviewed in a single confirmation. Never split a safety configuration by temporarily removing protections.",
        "faults":"Fault codes follow standard CiA 402 categories (0x2xxx-0x8xxx, 0xFFxx) and are read-only. Reorder the 6x32-bit fault words (0:actuator, 1:board, 2:software, 3:calibration_encoder, 4:calibration_torque, 5:calibration_friction) via project /faultWordRows using move_fault_bit {faultId, targetId}, set_fault_bit {faultId, word?:0..5, bit?:0..31}, or reset_fault_word. Use set_fault_rule for severity, action and recovery only. set_selected_faults changes membership and can discard rule settings.",
        "mutations":MUTATIONS,
        "device":LINK,
        "commands":"Use exact operation names. workflow.start {id,variant}, workflow.confirm/discard {id}. Stop calibration via studio_device disable. pdo.mode {mode} while disabled. pdo.manual {target,velocityFf,torqueFf} only when expressly asked for a sustained command, not for a timed jog. Use studio_device for connect, enable, jog, disable, neutral and SDO writes. Read live state before toggles. backup {region:0|1|2, sequence?:string,offset?:integer}. export.session or export.calibration {sn,id}."
    })
}

fn project_edit(name: &str) -> bool {
    matches!(name, "project.set" | "project.mutate")
}

fn args(name: &str, raw: &str) -> Result<Value, String> {
    if project_edit(name) {
        if raw.len() > 64 * 1024 {
            return Err(
                "单次工程修改超过 64 KiB, 未执行. 请保留完整配置, 不要临时移除保护项".into(),
            );
        }
    } else if raw.len() > 4096 {
        return Err("单项操作内容过长".into());
    }
    let args: Value = serde_json::from_str(raw).map_err(|_| "操作参数须为 JSON 对象")?;
    if !args.is_object() {
        return Err("操作参数须为 JSON 对象".into());
    }
    Ok(args)
}
fn select(data: &Value, a: &Value) -> Result<Value, String> {
    let path = a["pointer"].as_str().unwrap_or("");
    let v = data.pointer(path).ok_or("未找到指定字段")?;
    let offset = a["offset"].as_u64().unwrap_or(0) as usize;
    let count = a["limit"].as_u64().unwrap_or(32).clamp(1, 64) as usize;
    let out = if let Some(items) = v.as_array() {
        json!({"total":items.len(),"offset":offset,"rows":items.iter().skip(offset).take(count).collect::<Vec<_>>()})
    } else if let Some(map) = v
        .as_object()
        .filter(|_| path.is_empty() || v.to_string().len() > 16000)
    {
        json!({"keys":map.keys().skip(offset).take(count).collect::<Vec<_>>(),"total":map.len()})
    } else {
        v.clone()
    };
    if out.to_string().len() > 24000 {
        return Err("请缩小字段范围或减少 limit".into());
    }
    Ok(out)
}
fn read(ctx: &StudioCtx, a: &Value) -> Result<Value, String> {
    match a["source"].as_str().unwrap_or("") {
        "project" => select(&ctx.code_state.get_untracked(), a),
        "device" => select(&ctx.link_full.get_untracked(), a),
        "live" => select(&ctx.link_fast.get_untracked(), a),
        "scope" => select(&ctx.scope_frame.get_untracked(), a),
        "ui" => select(&ctx.ui_state.get_untracked(), a),
        "workbench" => select(&ctx.workbench.get_untracked(), a),
        _ => Err("请先查询 catalog, 选择正确的数据源".into()),
    }
}
pub(super) fn display(name: &str, p: &Value) -> Option<Value> {
    let cmd = match name {
        "list" => json!({"cmd":"list","group":p["group"]}),
        "float_panel" | "close_float" | "toggle_panel" | "guide" | "open_updates"
        | "open_components" | "apply_preset" | "set_appearance" => {
            json!({"cmd":"action","spec":{"action":name,"panel":p["panel"],"workspace":p["workspace"],"step":p["step"],"preset":p["preset"],"mode":p["mode"]}})
        }
        "modal" => {
            let mut c = p.clone();
            c["cmd"] = "modal".into();
            c.as_object_mut().unwrap().remove("panel");
            c
        }
        "scope.turn"
        | "scope.scale"
        | "scope.toggle_channel"
        | "scope.channels"
        | "scope.trigger" => {
            let mut c = p.clone();
            c["cmd"] = "scope".into();
            c["op"] = name[6..].into();
            c
        }
        "scope.configure"
            if matches!(
                p["action"].as_str(),
                Some(
                    "wheel_zoom"
                        | "place_cursor"
                        | "select_tab"
                        | "close_tab"
                        | "toggle_channel"
                        | "solo_channel"
                        | "reset_channels"
                        | "toggle_pause"
                        | "arm_single"
                        | "set_fft_points"
                        | "set_window_s"
                        | "set_scale_mode"
                        | "set_trigger_mode"
                        | "set_trigger_edge"
                        | "set_trigger_channel"
                        | "set_trigger_level"
                        | "trigger_auto_level"
                        | "toggle_cursors"
                        | "clear_cursors"
                )
            ) =>
        {
            json!({"cmd":"invoke","service":"rtscope","method":"scope.configure","params":p,"ackOnly":true})
        }
        _ => return None,
    };
    Some(cmd)
}

pub(super) fn direct(
    ctx: &StudioCtx,
    name: &str,
    raw: &str,
    req: &Request,
) -> Result<bool, String> {
    let p = args(name, raw)?;
    if matches!(name, "catalog" | "read") {
        let data = if name == "catalog" {
            catalog()
        } else {
            read(ctx, &p)?
        };
        let _ = req.reply.send(json!({"ok":true,"data":data}));
    } else if let Some(cmd) = display(name, &p) {
        dispatch_local(ctx, &cmd, req.reply.clone());
    } else if name == "backup" {
        let fast = ctx.link_fast.get_untracked();
        let id = fast["deviceSessionId"].as_i64().ok_or("请先连接设备")?;
        let region = p["region"]
            .as_u64()
            .filter(|n| *n < 3)
            .ok_or("备份分区无效")?;
        let params = json!({"session":id,"region":region,"sequence":p["sequence"]});
        let orch = ctx.orch.clone();
        let reply = req.reply.clone();
        let current = ctx.link_fast;
        ctx.spawn_task(async move{
            let data=blocking(move|| orch.call("rtlink","sdo.history",params)).await;
            let result=match data {
                Ok(Ok(v)) if current.get_untracked()["deviceSessionId"]==id => {
                    let mut query=p;
                    query["pointer"]="/rows".into();
                    match select(&v,&query) {
                        Ok(page)=>json!({"ok":true,"data":page,"sequence":v["sequence"],"versions":v["versions"],"invalid":v["invalid"]}),
                        Err(e)=>json!({"ok":false,"error":e})
                    }
                }
                Ok(Err(e))=>json!({"ok":false,"error":e}),
                _=>json!({"ok":false,"error":"读取备份失败或设备已切换"})
            };
            let _=reply.send(result);
        });
    } else {
        return Ok(false);
    }
    Ok(true)
}

fn project_command(name: &str, p: &Value, code: &Value) -> Result<(&'static str, Value), String> {
    Ok(match name {
        "project.new" => ("新建工程", json!({"cmd":"project","op":"new"})),
        "project.open" => {
            let entry = code["presets"]["workspaceProjects"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|v| v["value"].is_string() && v["value"] == p["stem"])
                .ok_or("请先列出工作区工程并选择工程编号")?;
            (
                "打开工程",
                json!({"cmd":"project","op":"open","path":entry["path"]}),
            )
        }
        "project.save" => ("保存当前工程", json!({"cmd":"project","op":"save"})),
        "project.set" => {
            let path = p["path"]
                .as_str()
                .filter(|s| s.starts_with('/'))
                .ok_or("请指定配置路径")?;
            if code["configuration"].pointer(path).is_none() || p.get("value").is_none() {
                return Err("未找到配置项或缺少值".into());
            }
            (
                "修改工程配置",
                json!({"cmd":"project","op":"set","path":path,"value":p["value"]}),
            )
        }
        "project.generate" => (
            "生成固件工程",
            json!({"cmd":"project","op":"generate","wait":true}),
        ),
        "project.mutate"
            if p["op"]
                .as_str()
                .is_some_and(|op| MUTATIONS.split_whitespace().any(|v| v == op)) =>
        {
            (
                "修改工程或组件",
                json!({"cmd":"invoke","service":"rtcode","method":name,"params":p}),
            )
        }
        "scope.clear" => (
            "清空当前示波器视图",
            json!({"cmd":"scope","op":"clear","panel":p["panel"]}),
        ),
        "scope.export" => (
            "导出示波器 CSV",
            json!({"cmd":"invoke","service":"rtscope","method":"scope.configure","params":{"action":"export_csv"}}),
        ),
        "export.session" | "export.calibration" => {
            let sn = p["sn"].as_str().ok_or("请选择录波所在的设备")?;
            if sn != rt_shared::device_sn::UNASSIGNED
                && rt_shared::device_sn::normalize(sn)? != Some(sn)
            {
                return Err("请选择设备 SN".into());
            }
            let id = p["id"].as_i64().filter(|v| *v > 0).ok_or("记录编号无效")?;
            (
                "导出历史记录",
                json!({"cmd":"export","sn":sn,"id":id,"calibration":name=="export.calibration"}),
            )
        }
        _ => return Err("未知操作, 请先查询 catalog".into()),
    })
}

pub(super) fn export(ctx: &StudioCtx, cmd: &Value, reply: mpsc::Sender<Value>) {
    let code_snapshot = ctx.code_state.get_untracked();
    let link_full = ctx.link_full.get_untracked();
    let db_path = link_full["recordsDb"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            crate::panels::database::store::resolve_records_db_from_code_state(&code_snapshot)
        });
    let model = link_full["deviceModel"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            code_snapshot["projectName"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        });
    let cmd = cmd.clone();
    ctx.spawn_task(async move {
        let result = blocking(move || -> Result<Value, String> {
            let db_path = db_path.ok_or("请先打开工程")?;
            let sn = cmd["sn"].as_str().ok_or("缺少设备编号")?;
            let id = cmd["id"].as_i64().ok_or("缺少记录编号")?;
            let flag = if cmd["calibration"] == true {
                "--calibration"
            } else {
                "--session"
            };
            let check = |path: &Path, folder: bool| -> Result<(), String> {
                let m = std::fs::symlink_metadata(path).map_err(|_| "未找到本地记录")?;
                #[cfg(windows)]
                if std::os::windows::fs::MetadataExt::file_attributes(&m) & 0x400 != 0 {
                    return Err("不支持重解析路径".into());
                }
                if m.is_symlink() || (folder && !m.is_dir()) || (!folder && !m.is_file()) {
                    return Err("记录路径无效".into());
                }
                Ok(())
            };
            if let Some(parent) = db_path.parent() {
                check(parent, true)?;
            }
            check(&db_path, false)?;
            let doc = crate::connection::records::read(
                &db_path,
                model.as_deref(),
                Some(sn),
                Some((flag, id)),
                None,
            )?;
            let path = doc["exportedPath"]
                .as_str()
                .ok_or("未返回导出路径, 请核对记录目录")?;
            Ok(json!({"ok":true,"exportedPath":path}))
        })
        .await;
        let _ = reply.send(match result {
            Ok(Ok(v)) => v,
            Ok(Err(e)) => json!({"ok":false,"error":e}),
            Err(_) => json!({"ok":false,"error":"导出结果未知, 请核对记录目录"}),
        });
    });
}

fn manual(p: &Value, fast: &Value) -> Result<Value, String> {
    if fast["enabled"] != true
        || fast["rxpdoValues"]["controlword"].as_f64() != Some(15.)
        || fast["waveforms"]["running"] == true
        || fast["trajectory"]["running"] == true
        || fast["sound"]["playing"] == true
        || matches!(
            fast["gravity"]["phase"].as_str(),
            Some("compensating" | "identifying")
        )
    {
        return Err("请先在手动模式使能, 确认无其他运动".into());
    }
    let check = |key: &str, max: &str, available: bool| -> Result<f64, String> {
        if key != "target" && p.get(key).is_none() {
            return Ok(0.);
        }
        let value = p[key]
            .as_f64()
            .filter(|n| n.is_finite())
            .ok_or("运动指令须为数值")?;
        if value != 0. && (!available || !fast[max].as_f64().is_some_and(|v| value.abs() <= v)) {
            return Err(format!("当前模式下 {key} 不可用或超限"));
        }
        Ok(value)
    };
    let target = check("target", "targetMax", true)?;
    let vf = check("velocityFf", "velSpan", fast["modeHasVelFf"] == true)?;
    let tf = check("torqueFf", "effortSpan", fast["modeHasTrqFf"] == true)?;
    Ok(json!({"writes":{"rxpdo.target":target,"rxpdo.velocity_ff":vf,"rxpdo.torque_ff":tf}}))
}

pub(super) fn plan(
    name: &str,
    raw: &str,
    fast: &Value,
    full: &Value,
    code: &Value,
) -> Result<Plan, String> {
    let p = args(name, raw)?;
    if name.len() > 64 || (!project_edit(name) && p.to_string().chars().count() > 640) {
        return Err("确认内容过长, 请拆分为单项操作".into());
    }
    let project = code["projectName"].as_str().unwrap_or("未命名工程");
    let connected = fast["connected"].as_bool().ok_or("连接状态未知")?;
    let enabled = fast["enabled"] == true;
    let mut guard = json!({"project":code["projectPath"],"revision":code["revision"],"dirty":code["dirty"],
        "connected":connected,"enabled":enabled,"session":fast["deviceSessionId"],"transport":fast["transport"]});
    let display = || {
        if p.as_object().is_some_and(|v| v.is_empty()) {
            String::new()
        } else {
            format!("\n{p}")
        }
    };
    let Some((_, title)) = LINK.iter().find(|(key, _)| *key == name) else {
        if name.starts_with("project.") && (enabled || fast["disableAvailable"] == true) {
            return Err("请先停止运动, 再修改工程".into());
        }
        if matches!(name, "project.new" | "project.open") && (connected || code["dirty"] == true) {
            return Err("请先断开连接并保存工程".into());
        }
        let (title, command) = project_command(name, &p, code)?;
        let preview = preview::project(&command, code);
        let detail = match &preview {
            Some(data) => format!("工程 {project}  ·  {}", data.summary),
            None => format!("工程 {project}\n{name}{}", display()),
        };
        return Ok(Plan {
            title: title.into(),
            detail,
            preview,
            command,
            guard,
        });
    };
    if full["assistedControlVersion"] != 1
        || full["connected"] != connected
        || full["deviceSessionId"] != fast["deviceSessionId"]
    {
        return Err("RTLink 状态未同步".into());
    }
    let setup = matches!(name, "device.configure" | "device.discover");
    if setup && connected {
        return Err("请先断开连接再更改或扫描接口".into());
    }
    if !connected
        && !setup
        && !matches!(
            name,
            "logs.clear"
                | "sound.demo"
                | "sound.load"
                | "sound.set"
                | "sound.seek"
                | "waveform.set"
                | "trajectory.load"
                | "trajectory.set"
                | "gravity.set_params"
        )
    {
        return Err("请先连接设备".into());
    }
    if fast["jogActive"] == true {
        return Err("限时试转中, 请先失能".into());
    }
    if (enabled || fast["disableAvailable"] == true)
        && matches!(
            name,
            "device.reboot" | "sdo.restore" | "pdo.mode" | "workflow.start"
        )
    {
        return Err("请先失能".into());
    }
    let mut method = name;
    let mut params = p.clone();
    let mut info = String::new();
    if setup {
        guard["connection"] = full["connection"].clone();
    } else if connected {
        if !fast["deviceSessionId"].is_i64() || !fast["effectiveMode"].is_i64() {
            return Err("设备会话或控制模式未知".into());
        }
        guard["mode"] = fast["effectiveMode"].clone();
        guard["commands"] = fast["rxpdoValues"].clone();
        guard["waveforms"] = fast["waveforms"].clone();
        guard["trajectory"] = fast["trajectory"].clone();
        guard["sound"] = json!([
            fast["sound"]["songName"],
            fast["sound"]["playing"],
            fast["sound"]["paused"]
        ]);
        guard["gravity"] = fast["gravity"]["phase"].clone();
        let mode = &fast["effectiveMode"];
        let unit = fast["targetUnit"].as_str().unwrap_or("");
        info = format!(
            "\n设备 {} · SN {} · 模式 {mode} · 目标单位 {unit} · {}",
            fast["transport"].as_str().unwrap_or(""),
            fast["deviceSn"].as_str().unwrap_or("未填写"),
            if enabled { "已使能" } else { "失能" }
        );
    }
    match name {
        "waveform.toggle" => {
            let running = p["running"]
                .as_bool()
                .ok_or("请明确指定 running 为 true 或 false")?;
            params = json!({"running":running, "expectedRunning":fast["waveforms"]["running"]});
            info.push_str(if running {
                "\n启动波形运动, 请核对波形和行程."
            } else {
                "\n停止波形运动."
            });
            if running {
                info.push_str(&format!("\n{}", fast["waveforms"]));
            }
        }
        "trajectory.toggle" => {
            let running = p["running"]
                .as_bool()
                .ok_or("请明确指定 running 为 true 或 false")?;
            params = json!({"running":running, "expectedRunning":fast["trajectory"]["running"]});
            info.push_str(if running {
                "\n启动 CSV 轨迹运动, 请核对轨迹与行程."
            } else {
                "\n停止 CSV 轨迹运动."
            });
            if running {
                info.push_str(&format!("\n{}", full["trajectory"]));
            }
        }
        "sound.toggle_play" => {
            let playing = fast["sound"]["playing"] == true && fast["sound"]["paused"] != true;
            params = json!({"expectedPlaying":playing});
            info.push_str(if playing {
                "\n暂停播放"
            } else {
                "\n开始播放并使能"
            });
        }
        "gravity.toggle_comp" => {
            let active = fast["gravity"]["phase"] == "compensating";
            params = json!({"expectedCompensating":active});
            info.push_str(if active {
                "\n关闭重力补偿并失能"
            } else {
                "\n启动重力补偿"
            });
        }
        "workflow.start" | "workflow.confirm" | "workflow.discard" => {
            let w = fast["workflows"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|v| v["id"] == p["id"] && p["id"].is_string())
                .ok_or("未知校准项目")?;
            let starting = name == "workflow.start";
            if (!starting && w["phase"] != "pending_confirm")
                || (starting && matches!(w["phase"].as_str(), Some("pending_confirm" | "running")))
            {
                return Err("校准阶段不满足该操作".into());
            }
            let variants = w["variants"].as_array().map_or(&[][..], Vec::as_slice);
            let variant = if starting {
                p["variant"].as_str().unwrap_or("")
            } else {
                w["activeVariant"].as_str().unwrap_or("")
            };
            let label = variants
                .iter()
                .find(|v| v["id"] == variant)
                .and_then(|v| v["label"].as_str());
            if starting && (!variants.is_empty() || !variant.is_empty()) && label.is_none() {
                return Err("请先查看 live /workflows, 明确选择校准项或温度点".into());
            }
            info.push_str(&format!(
                "\n{} {}",
                w["title"].as_str().unwrap_or(""),
                label.unwrap_or("")
            ));
            guard["workflow"] = json!([
                w["phase"],
                w["activeVariant"],
                w["calibrated"],
                w["variants"]
            ]);
            params = json!({"id":w["id"],"variant":variant});
        }
        "pdo.mode" => {
            if !p["mode"].is_i64()
                || !full["modeOptions"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|v| v["value"] == p["mode"]))
            {
                return Err("控制模式无效".into());
            }
            method = "pdo.zero";
            params = json!({"deviceSessionId":fast["deviceSessionId"],"mode":p["mode"]});
        }
        "pdo.manual" => {
            method = "pdo.write";
            params = manual(&p, fast)?;
            info.push_str("\n不会自动停机. 请确认目标, 行程和现场停机条件.");
        }
        "sdo.restore" => {
            if !full["sdoVersion"].is_array() {
                return Err("请先读取 SDO".into());
            }
            params = json!({"expectedSdoVersion":full["sdoVersion"],"requireDisabled":true});
        }
        _ => {}
    }
    if p.as_object()
        .unwrap()
        .keys()
        .any(|k| k.starts_with("expected") || k == "deviceSessionId")
    {
        return Err("不接受外部会话条件".into());
    }
    params["expectedConnected"] = connected.into();
    if connected {
        params["expectedSessionId"] = fast["deviceSessionId"].clone();
        params["expectedMode"] = fast["effectiveMode"].clone();
        params["expectedEnabled"] = enabled.into();
    }
    let command = json!({"cmd":"invoke","service":"rtlink","method":method,"params":params});
    Ok(Plan {
        title: title.to_string(),
        detail: format!("工程 {project}{info}\n{name}{}", display()),
        preview: None,
        command,
        guard,
    })
}
