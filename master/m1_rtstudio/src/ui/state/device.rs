use super::*;
use rt_shared::diagnostics::{FRICTION_TEMP_REFUSAL, SDO_BUSY};

const SDO_BUSY_NOTICE: &str = "link:sdo-busy";
const RECORDING_ERROR_NOTICE: &str = "link:recording-error";

fn operation_key(method: &str, params: &Value) -> String {
    let target = if method == "pdo.zero" && !params["mode"].is_null() {
        "mode"
    } else {
        params
            .get("key")
            .or_else(|| params.get("workflowId"))
            .or_else(|| params.get("id"))
            .or_else(|| params.get("action"))
            .and_then(Value::as_str)
            .unwrap_or_default()
    };
    let scope = if params["temporary"] == true {
        "temporary"
    } else {
        "normal"
    };
    format!("link:{method}:{scope}:{target}")
}

fn rtlink_error_title(method: &str, params: &Value) -> &'static str {
    match method {
        "pdo.zero" if !params["mode"].is_null() => "切换控制模式失败",
        "pdo.zero" => "指令归零失败",
        "pdo.set_shaft" => "切换指令参考轴失败",
        "pdo.write"
            if params["writes"]
                .as_object()
                .is_some_and(|w| w.len() == 1 && w.contains_key("rxpdo.mode")) =>
        {
            "切换控制模式失败"
        }
        "pdo.write" => "下发控制指令失败",
        "pdo.tune" => "写入调参失败",
        "pdo.jog" => "点动操作失败",
        "pdo.enable_neutral" | "device.enable" => "使能失败",
        "device.disable" => "失能失败",
        "pdo.inject" => "指令注入失败",
        "pdo.read" => "读取实时数据失败",
        "waveform.set" => "更新波形参数失败",
        "waveform.capture_offset" => "采集波形偏置失败",
        "waveform.toggle" if params["running"] == false => "停止波形下发失败",
        "waveform.toggle" => "启动波形下发失败",
        "trajectory.load" => "导入 CSV 轨迹失败",
        "trajectory.clear" => "移除 CSV 轨迹失败",
        "trajectory.set" => "更新轨迹参数失败",
        "trajectory.capture_offset" => "采集轨迹偏置失败",
        "trajectory.toggle" if params["running"] == false => "停止轨迹下发失败",
        "trajectory.toggle" => "启动轨迹下发失败",
        "device.clear_fault" => "清除故障失败",
        "device.reboot" => "重启设备失败",
        "device.connect" => "连接设备失败",
        "device.disconnect" => "断开设备失败",
        "device.configure" => "更新连接设置失败",
        "device.discover" => "扫描设备失败",
        "device.identify" => "识别设备失败",
        "device.erase_backup" => "擦除备份失败",
        "device.load_description" => "加载设备描述失败",
        "device.action" => "设备操作失败",
        "adapter.exchange" => "通信交换失败",
        "sdo.read" => "读取参数失败",
        "sdo.write" => "写入参数失败",
        "sdo.save" => "写入参数失败",
        "sdo.restore" => "恢复参数失败",
        "workflow.start" => "启动流程失败",
        "workflow.confirm" => "写入校准结果失败",
        "workflow.discard" => "取消流程失败",
        "gravity.capture_ref" => "采集基准位置失败",
        "gravity.start_id" => "启动重力辨识失败",
        "gravity.stop" => "停止重力辨识失败",
        "gravity.confirm" => "写入重力参数失败",
        "gravity.discard" => "放弃重力辨识失败",
        "gravity.toggle_comp" => "切换重力补偿失败",
        "gravity.set_params" => "更新重力补偿参数失败",
        _ if method.starts_with("gravity.") => "重力补偿操作失败",
        "sysid.start" => "启动系统辨识失败",
        "sysid.stop" => "停止系统辨识失败",
        "sysid.set_params" => "更新系统辨识参数失败",
        "sysid.capture_offset" => "读取当前偏置失败",
        "sysid.export_csv" => "导出频响 CSV 失败",
        _ if method.starts_with("sysid.") => "系统辨识操作失败",
        _ if method.starts_with("sound.")
            || method.starts_with("audio.")
            || method.starts_with("band.")
            || method.starts_with("acoustic.") =>
        {
            "音频操作失败"
        }
        _ if method.starts_with("scope.") => "示波器操作失败",
        "logs.clear" => "清空日志失败",
        "remote.host_start" => "开启远程控制共享失败",
        "remote.host_stop" | "remote.stop" => "停止远程控制失败",
        "remote.join" => "连接远端主机失败",
        "remote.leave" => "断开远程控制失败",
        "remote.set_options" => "更新远程控制设置失败",
        "remote.takeover_stop" => "收回控制权失败",
        "remote.cloud_sessions" => "获取在线主机失败",
        _ if method.starts_with("remote.") => "远程控制操作失败",
        _ if method.starts_with("diagnostics.") => "读取诊断信息失败",
        _ => "操作失败",
    }
}

fn operation_confirmed(payload: &Value) -> bool {
    payload["ok"] != false
        && payload["notice"]
            .as_object()
            .is_none_or(|_| payload["notice"]["tone"] == "success")
}

impl StudioCtx {
    pub(crate) fn sync_recording_error_notice(&self, next_fast: &Value) {
        let prev_err = self.link_fast.get_untracked()["recordingError"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned);
        let next_err = next_fast["recordingError"]
            .as_str()
            .filter(|s| !s.trim().is_empty());
        if next_err != prev_err.as_deref() {
            if let Some(err) = next_err {
                self.push_keyed_toast(RECORDING_ERROR_NOTICE, "warning", "记录异常", err);
            } else {
                self.resolve_keyed_notification(RECORDING_ERROR_NOTICE);
            }
        }
    }

    pub(crate) fn prepare_link_state(&self, state: &mut Value) {
        let Some(diagnostics) = &crate::ui::extension::current().diagnostics else {
            return;
        };
        (diagnostics.decorate)(state);
        let full = self.link_full.get_untracked();
        let profile = state
            .get("diagnosticProfile")
            .unwrap_or(&full["diagnosticProfile"]);
        if (diagnostics.changed)(&self.link_fast.get_untracked(), state)
            || state
                .get("diagnosticProfile")
                .is_some_and(|v| *v != full["diagnosticProfile"])
        {
            let view = (diagnostics.build)(state, profile);
            if *self.device_diagnostics.get_untracked() != view {
                self.device_diagnostics.set(Rc::new(view));
            }
        }
    }

    pub fn apply_rtlink_payload(&self, mut raw: Value, ok_msg: Option<String>) {
        let mut had_non_success_notice = false;
        if let Some(notice) = raw.get("notice").filter(|v| v.is_object()) {
            let tone = notice["tone"].as_str().unwrap_or("warning");
            let title = notice["title"].as_str().unwrap_or("通信提示");
            let detail = notice["detail"].as_str().unwrap_or("");
            if tone != "success" {
                had_non_success_notice = true;
            }
            self.push_toast(tone, title, detail);
        }

        let detail = raw["message"].as_str().unwrap_or("").to_owned();
        let mut state_obj = if raw.get("state").is_some_and(Value::is_object) {
            raw["state"].take()
        } else {
            raw
        };

        if state_obj.get("revision").is_some() || state_obj.get("connected").is_some() {
            if state_obj["connected"] == true && self.connection_prompt.get_untracked().is_some() {
                self.connection_prompt.set(None);
            }
            self.prepare_link_state(&mut state_obj);
            let fast_patch = super::telemetry::fast_patch(&state_obj);
            self.sync_recording_error_notice(&fast_patch);
            if *self.link_fast.get_untracked() != fast_patch {
                self.link_fast.set(Rc::new(fast_patch));
            }

            if state_obj.get("sdoEntries").is_some() {
                self.link_full.set(Rc::new(state_obj));
            } else if state_obj.get("excitation").is_some() {
                let current = self.link_full.get_untracked();
                if current.is_object() && current["excitation"] != state_obj["excitation"] {
                    let mut merged = (*current).clone();
                    merged["excitation"] = state_obj["excitation"].clone();
                    if !state_obj["fullRevision"].is_null() {
                        merged["fullRevision"] = state_obj["fullRevision"].clone();
                    }
                    self.link_full.set(Rc::new(merged));
                }
            }
        }

        if !had_non_success_notice && let Some(msg) = ok_msg {
            self.push_toast("success", msg, detail);
        }
    }
}
impl StudioCtx {
    pub fn step_back_connection_records(&self) -> bool {
        let mut stepped_back = false;
        self.connection_prompt.update(|prompt| {
            if let Some(p) = prompt
                && p["recordsDb"].is_string()
                && (p["records"].is_object() || p["reading"] == true)
            {
                p["records"] = Value::Null;
                p["recordsDb"] = Value::Null;
                p["recordsModel"] = Value::Null;
                p["recordsSn"] = Value::Null;
                p["recordsTitle"] = Value::Null;
                p["reading"] = Value::Null;
                stepped_back = true;
            }
        });
        stepped_back
    }

    pub fn call_rtlink(&self, method: &str, params: Value, toast_msg: Option<&str>) {
        let method = if method == "device.toggle" {
            if self.connection_pending.get_untracked() || self.is_booting() {
                return;
            }
            if self.link_fast.get_untracked()["connected"] == true {
                "device.disconnect"
            } else if self.link_fast.get_untracked()["remote"]["role"] == "guest" {
                "device.connect"
            } else if crate::ui::extension::current().connection_prompt.is_some() {
                self.show_connection_settings.set(false);
                self.show_remote_collab.set(false);
                self.connection_prompt.set(Some(json!({
                    "params": params,
                    "toast": toast_msg,
                    "project": self.code_state.get_untracked()["projectPath"]
                })));
                return;
            } else {
                "device.connect"
            }
        } else {
            method
        };
        let ctx = self.clone();
        let orch = Arc::clone(&self.orch);
        let m = method.to_owned();
        let ok_msg = toast_msg.map(str::to_owned);
        if m == "update.transfer" {
            let started = Instant::now();
            let is_ota = params.get("protocol").is_some()
                || ctx.link_fast.get_untracked()["transport"] == "ethernet";
            let job_title = if is_ota {
                "正在执行 OTA 固件升级..."
            } else {
                "正在烧录固件..."
            };
            let Some(updates) = ctx.start_job("update.transfer", "job:flash", job_title) else {
                return;
            };
            self.spawn_task(async move {
                if !is_ota && !ctx.edits_ready(started).await {
                    ctx.finish_job(
                        "job:flash",
                        "danger",
                        "烧录已取消",
                        "刚才的配置修改未通过校验",
                    );
                    return;
                }
                let fast = ctx.link_fast.get_untracked();
                let plan = &ctx.code_state.get_untracked()["flashPlan"];
                if !is_ota && fast["transport"] == "debugger" && plan["layoutChanged"] == true {
                    ctx.finish_job(
                        "job:flash",
                        "danger",
                        "烧录已取消",
                        plan["notice"]
                            .as_str()
                            .unwrap_or("分区已变更, 请先编译固件"),
                    );
                    return;
                }
                let was_connected = fast["connected"] == true;
                let device_sn = fast["deviceSn"].clone();
                let res = blocking(move || {
                    let profile = orch.call("rtcode", "project.profile", json!({}))?;
                    let mut params = params;
                    params["projectFingerprint"] = profile["projectFingerprint"].clone();
                    if was_connected {
                        let _ = updates.send(crate::ui::cli_client::JobUpdate {
                            percent: 2,
                            detail: "正在断开设备连接...".into(),
                        });
                        orch.call("rtlink", "device.disconnect", json!({}))?;
                    }
                    let mut payload = orch.run_job("update.transfer", params, &updates)?;
                    if was_connected && payload["ok"] == true {
                        let _ = updates.send(crate::ui::cli_client::JobUpdate {
                            percent: 97,
                            detail: "烧录完成, 正在重新连接设备...".into(),
                        });
                        let connect_params = if device_sn.is_string() {
                            json!({"deviceSn": device_sn})
                        } else {
                            json!({})
                        };
                        let reconnect = orch.call("rtlink", "device.connect", connect_params);
                        match reconnect {
                            Ok(reconnected) if reconnected["connected"] == true => {
                                payload["state"] = orch
                                    .call("rtlink", "device.query", json!({}))
                                    .unwrap_or(reconnected);
                                let msg = payload["message"].as_str().unwrap_or("固件烧录完成");
                                payload["message"] = json!(format!("{msg}, 已自动重新连接"));
                            }
                            Ok(reconnected) => {
                                let detail = reconnected["notice"]["detail"]
                                    .as_str()
                                    .unwrap_or("请手动重新连接");
                                let msg = payload["message"].as_str().unwrap_or("固件烧录完成");
                                payload["message"] =
                                    json!(format!("{msg} (自动重连失败: {detail})"));
                            }
                            Err(err) => {
                                let msg = payload["message"].as_str().unwrap_or("固件烧录完成");
                                payload["message"] = json!(format!("{msg} (自动重连失败: {err})"));
                            }
                        }
                    }
                    Ok::<_, String>(payload)
                })
                .await
                .unwrap_or_else(|_| Err("烧录任务异常退出".into()));
                match res {
                    Ok(mut payload) => {
                        let (tone, title, detail) = flash_result(&payload, ok_msg.as_deref());
                        payload["notice"].take();
                        ctx.apply_rtlink_payload(payload, None);
                        ctx.finish_job("job:flash", tone, &title, detail);
                    }
                    Err(e) => ctx.finish_job("job:flash", "danger", "固件烧录失败", e),
                }
            });
            return;
        }
        let toggling = matches!(method, "device.connect" | "device.disconnect");
        let switch = if method == "sdo.write" && params["temporary"] == true {
            params["key"].as_str().and_then(|key| {
                self.link_full.with(|full| {
                    live_switch(full, key).map(|(entry, _)| {
                        (
                            key.to_owned(),
                            switch_toast_label(toast_msg, entry["label"].as_str().unwrap_or(key)),
                        )
                    })
                })
            })
        } else {
            None
        };
        let requested = requested_switch_state(&params["value"]);
        let sdo = method.starts_with("sdo.");
        if sdo {
            if self.sdo_pending.get_untracked().is_some() || self.connection_pending.get_untracked()
            {
                if method != "sdo.read" || ok_msg.is_some() {
                    self.push_keyed_toast(
                        SDO_BUSY_NOTICE,
                        "warning",
                        "SDO 正在读写",
                        "请等待本次读写完成",
                    );
                }
                return;
            }
            self.sdo_pending.set(Some("SDO".to_owned()));
        }
        if toggling {
            if self.connection_pending.get_untracked() {
                return;
            }
            self.connection_pending.set(true);
        }
        let starting = method == "workflow.start";
        let err_title = rtlink_error_title(method, &params);
        let silent_sdo_refresh = method == "sdo.read" && ok_msg.is_none();
        let op_key = operation_key(method, &params);
        let staged_key = (method == "sdo.write" && params["temporary"] != true)
            .then(|| params["key"].as_str().map(str::to_owned))
            .flatten();
        let auto_discover_after = method == "device.configure"
            && [
                "transport",
                "ethernetProtocol",
                "canProtocol",
                "canAdapter",
                "canNominalBitrate",
                "canDataBitrate",
            ]
            .iter()
            .any(|k| params.get(*k).is_some());
        self.spawn_task(async move {
            let reply = blocking(move || orch.call("rtlink", &m, params)).await;
            if toggling {
                ctx.connection_pending.set(false);
            }
            if sdo {
                ctx.sdo_pending.set(None);
            }
            if let Ok(Ok(payload)) = &reply
                && operation_confirmed(payload)
                && switch.as_ref().is_none_or(|(key, _)| {
                    live_switch(payload, key).map(|(_, value)| value) == Some(requested)
                })
            {
                ctx.resolve_errors(&op_key);
                if starting {
                    ctx.resolve_errors("link:device.clear_fault:normal:");
                }
                if sdo {
                    ctx.resolve_keyed_notification(SDO_BUSY_NOTICE);
                }
            }
            match (reply, switch) {
                (Ok(Ok(payload)), Some((key, label))) => {
                    let confirmed = live_switch(&payload, &key).map(|(_, v)| v) == Some(requested);
                    ctx.apply_rtlink_payload(payload, None);
                    if confirmed {
                        ctx.push_toast(
                            "success",
                            if requested {
                                format!("{label}已开启")
                            } else {
                                format!("{label}已关闭")
                            },
                            sdo::TEMPORARY_READBACK,
                        );
                    } else {
                        ctx.push_keyed_toast(
                            &op_key,
                            "danger",
                            format!("{label}切换未确认"),
                            "请重新读取 SDO",
                        );
                    }
                }
                (Ok(Ok(payload)), _) => {
                    let restored = staged_key.as_deref().is_some_and(|key| {
                        let state = payload.get("state").unwrap_or(&payload);
                        state["sdoEntries"].as_array().is_some_and(|rows| {
                            rows.iter().any(|row| {
                                row["id"] == key
                                    && row["modified"] == false
                                    && row["writable"] == true
                                    && !row["savedValue"].is_null()
                            })
                        })
                    });
                    let message = ok_msg.map(|msg| {
                        if restored {
                            "SDO 当前项已还原".into()
                        } else {
                            msg
                        }
                    });
                    ctx.apply_rtlink_payload(payload, message);
                    if auto_discover_after {
                        ctx.trigger_auto_discover(None);
                    }
                }
                (Ok(Err(e)), _) if starting && e.starts_with(FRICTION_TEMP_REFUSAL) => {
                    let detail = e
                        .trim_start_matches(FRICTION_TEMP_REFUSAL)
                        .trim_start_matches(", ");
                    ctx.push_toast("warning", FRICTION_TEMP_REFUSAL, detail);
                }
                (Ok(Err(e)), _) if sdo && e == SDO_BUSY => {
                    ctx.push_keyed_toast(SDO_BUSY_NOTICE, "warning", "SDO 正在读写", "请稍后重试");
                }
                (Ok(Err(e)), _) if silent_sdo_refresh && e.contains("尚未连接设备") => {}
                (Ok(Err(e)), switch) => {
                    let title = match switch {
                        Some((_, label)) => format!("切换{label}失败"),
                        None => err_title.to_owned(),
                    };
                    ctx.push_keyed_toast(&op_key, "danger", title, e);
                }
                (Err(_), _) => {
                    ctx.push_keyed_toast(&op_key, "danger", "通信任务异常退出", "");
                }
            }
        });
    }

    pub fn trigger_auto_discover(&self, target: Option<&str>) {
        if self.headless
            || self.is_booting()
            || self.connection_pending.get_untracked()
            || self.link_fast.get_untracked()["connected"] == true
        {
            return;
        }
        if self.auto_discover_busy.get() {
            if target.is_none() {
                self.auto_discover_pending.set(true);
            }
            return;
        }
        self.auto_discover_busy.set(true);
        let ctx = self.clone();
        let orch = Arc::clone(&self.orch);
        let params = match target {
            Some(t) if !t.is_empty() => json!({"kind": "auto", "target": t}),
            _ => json!({"kind": "auto"}),
        };
        self.spawn_task(async move {
            let reply = blocking(move || orch.call("rtlink", "device.discover", params)).await;
            if let Ok(Ok(payload)) = reply
                && payload["changed"] == true
                && payload["state"].is_object()
            {
                ctx.apply_rtlink_payload(payload, None);
            }
            ctx.auto_discover_busy.set(false);
            if ctx.auto_discover_pending.replace(false) {
                ctx.trigger_auto_discover(None);
            }
        });
    }

    pub fn trigger_auto_discover_poll(&self) {
        if self.headless
            || self.is_booting()
            || self.auto_discover_busy.get()
            || self.connection_pending.get_untracked()
            || self.link_fast.get_untracked()["connected"] == true
        {
            return;
        }
        self.auto_discover_busy.set(true);
        let ctx = self.clone();
        let orch = Arc::clone(&self.orch);
        self.spawn_task(async move {
            let reply = blocking(move || {
                orch.call("rtlink", "device.discover", json!({"kind": "auto_poll"}))
            })
            .await;
            if let Ok(Ok(payload)) = reply
                && payload["changed"] == true
                && payload["state"].is_object()
            {
                ctx.apply_rtlink_payload(payload, None);
            }
            ctx.auto_discover_busy.set(false);
            if ctx.auto_discover_pending.replace(false) {
                ctx.trigger_auto_discover(None);
            }
        });
    }
}

fn requested_switch_state(value: &Value) -> bool {
    value
        .as_bool()
        .or_else(|| value.as_f64().map(|v| v != 0.0))
        .unwrap_or(false)
}

fn switch_toast_label(toast_msg: Option<&str>, fallback: &str) -> String {
    toast_msg
        .map(str::trim)
        .filter(|msg| !msg.is_empty())
        .map(|msg| {
            msg.trim_end_matches("已开启")
                .trim_end_matches("已关闭")
                .trim()
                .trim_matches('"')
                .trim()
                .to_owned()
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback.to_owned())
}

fn flash_result(payload: &Value, success: Option<&str>) -> (&'static str, String, String) {
    let notice = &payload["notice"];
    let warning = matches!(notice["tone"].as_str(), Some("warn" | "warning"));
    if payload["ok"] == true
        && !warning
        && !matches!(notice["tone"].as_str(), Some("error" | "danger"))
    {
        return (
            "success",
            success.unwrap_or("固件烧录完成").into(),
            payload["message"].as_str().unwrap_or_default().to_owned(),
        );
    }
    (
        if warning { "warning" } else { "danger" },
        notice["title"].as_str().unwrap_or("固件烧录未完成").into(),
        notice["detail"]
            .as_str()
            .or_else(|| payload["message"].as_str())
            .unwrap_or("设备未确认烧录成功")
            .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovery_requires_a_successful_reply_for_the_same_operation() {
        assert!(operation_confirmed(
            &json!({"connected":true,"sdoSource":"firmware"})
        ));
        assert!(!operation_confirmed(&json!({"ok":false})));
        assert!(!operation_confirmed(&json!({"notice":{"tone":"warning"}})));
        let key = |p| operation_key("sdo.write", &p);
        let write = key(json!({"key":"sdo.9201","value":3}));
        assert_ne!(write, operation_key("sdo.read", &json!({})));
        assert_ne!(write, key(json!({"key":"sdo.9202"})));
        assert_ne!(write, key(json!({"key":"sdo.9201","temporary":true})));
        assert_eq!(write, key(json!({"key":"sdo.9201","value":2})));
        assert_ne!(
            operation_key("device.action", &json!({"action":"tare"})),
            operation_key("device.action", &json!({"action":"soft_zero"}))
        );
        assert_ne!(
            operation_key("pdo.zero", &json!({"mode": 1})),
            operation_key("pdo.zero", &json!({"mode": null}))
        );
    }

    #[test]
    fn rtlink_error_titles_match_operation_semantics() {
        assert_eq!(
            rtlink_error_title("pdo.zero", &json!({"mode": 1})),
            "切换控制模式失败"
        );
        assert_eq!(
            rtlink_error_title("pdo.zero", &json!({"mode": null})),
            "指令归零失败"
        );
        assert_eq!(
            rtlink_error_title("pdo.write", &json!({"writes": {"rxpdo.mode": 6}})),
            "切换控制模式失败"
        );
        assert_eq!(
            rtlink_error_title("pdo.write", &json!({"writes": {"rxpdo.target": 1.0}})),
            "下发控制指令失败"
        );
        assert_eq!(
            rtlink_error_title("waveform.toggle", &json!({"running": true})),
            "启动波形下发失败"
        );
        assert_eq!(
            rtlink_error_title("waveform.toggle", &json!({"running": false})),
            "停止波形下发失败"
        );
        assert_eq!(
            rtlink_error_title("device.clear_fault", &json!({})),
            "清除故障失败"
        );
        assert_eq!(
            rtlink_error_title("device.connect", &json!({})),
            "连接设备失败"
        );
        assert_eq!(
            rtlink_error_title("workflow.start", &json!({"id": "electrical_zero"})),
            "启动流程失败"
        );
        assert_eq!(
            rtlink_error_title("sdo.write", &json!({"key": "sdo.4202"})),
            "写入参数失败"
        );
        assert_eq!(
            rtlink_error_title("gravity.start_id", &json!({})),
            "启动重力辨识失败"
        );
        assert_eq!(rtlink_error_title("sound.play", &json!({})), "音频操作失败");
        assert_eq!(rtlink_error_title("custom.op", &json!({})), "操作失败");
    }

    #[test]
    fn only_an_explicit_flash_success_completes_progress() {
        let warning = json!({"ok":false,"notice":{"tone":"warning","title":"无探针"}});
        assert_eq!(flash_result(&warning, Some("已完成")).0, "warning");
        assert_eq!(flash_result(&warning, None).1, "无探针");
        assert_eq!(flash_result(&json!({}), None).0, "danger");
        assert_eq!(flash_result(&json!({"ok":true}), None).0, "success");
    }

    #[test]
    fn switch_confirmation_accepts_float_values_and_avoids_nested_quotes() {
        assert!(requested_switch_state(&json!(true)));
        assert!(requested_switch_state(&json!(1)));
        assert!(requested_switch_state(&json!(1.0)));
        assert!(!requested_switch_state(&json!(false)));
        assert!(!requested_switch_state(&json!(0)));
        assert!(!requested_switch_state(&json!(0.0)));
        assert_eq!(
            switch_toast_label(Some("力矩闭环已开启"), "sdo.4202"),
            "力矩闭环"
        );
        assert_eq!(
            switch_toast_label(Some("\"力矩闭环\"已关闭"), "sdo.4202"),
            "力矩闭环"
        );
        assert_eq!(switch_toast_label(None, "力矩闭环"), "力矩闭环");
    }
}
