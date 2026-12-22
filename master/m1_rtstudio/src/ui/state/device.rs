use super::*;
use rt_shared::diagnostics::{FRICTION_TEMP_REFUSAL, SDO_BUSY};

const SDO_BUSY_NOTICE: &str = "link:sdo-busy";

fn operation_key(method: &str, params: &Value) -> String {
    let target = params
        .get("key")
        .or_else(|| params.get("workflowId"))
        .or_else(|| params.get("id"))
        .or_else(|| params.get("action"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let scope = if params["temporary"] == true {
        "temporary"
    } else {
        "normal"
    };
    format!("link:{method}:{scope}:{target}")
}

fn operation_confirmed(payload: &Value) -> bool {
    payload["ok"] != false
        && payload["notice"]
            .as_object()
            .is_none_or(|_| payload["notice"]["tone"] == "success")
}

impl StudioCtx {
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
            self.prepare_link_state(&mut state_obj);
            let fast_patch = super::telemetry::fast_patch(&state_obj);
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
    pub fn call_rtlink(&self, method: &str, params: Value, toast_msg: Option<&str>) {
        let method = if method == "device.toggle" {
            if self.connection_pending.get_untracked() || self.is_booting() {
                return;
            }
            if self.link_fast.get_untracked()["connected"] == true {
                "device.disconnect"
            } else if crate::ui::extension::current().connection_prompt.is_some() {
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
            let Some(updates) = ctx.start_job("update.transfer", "job:flash", "正在烧录固件...")
            else {
                return;
            };
            self.spawn_task(async move {
                if !ctx.edits_ready(started).await {
                    ctx.finish_job(
                        "job:flash",
                        "danger",
                        "烧录已取消",
                        "刚才的配置修改未通过校验",
                    );
                    return;
                }
                let plan = &ctx.code_state.get_untracked()["flashPlan"];
                if plan["layoutChanged"] == true {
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
                let fast = ctx.link_fast.get_untracked();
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
        let clearing_fault = method == "device.clear_fault";
        let silent_sdo_refresh = method == "sdo.read" && ok_msg.is_none();
        let op_key = operation_key(method, &params);
        let staged_key = (method == "sdo.write" && params["temporary"] != true)
            .then(|| params["key"].as_str().map(str::to_owned))
            .flatten();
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
                if sdo && let Some(id) = ctx.keyed_toast_ids.borrow().get(SDO_BUSY_NOTICE).copied()
                {
                    ctx.dismiss_toast(id);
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
                (Ok(Err(e)), _)
                    if silent_sdo_refresh
                        && (e.contains("尚未连接关节设备") || e.contains("尚未连接设备")) =>
                    {}
                (Ok(Err(e)), _) => {
                    let title = if clearing_fault {
                        "清除故障失败"
                    } else {
                        "通信操作失败"
                    };
                    ctx.push_keyed_toast(&op_key, "danger", title, e);
                }
                (Err(_), _) => {
                    ctx.push_keyed_toast(&op_key, "danger", "通信任务异常退出", "");
                }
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
            switch_toast_label(Some("力矩闭环已开启"), "sdo.420C"),
            "力矩闭环"
        );
        assert_eq!(
            switch_toast_label(Some("\"力矩闭环\"已关闭"), "sdo.420C"),
            "力矩闭环"
        );
        assert_eq!(switch_toast_label(None, "力矩闭环"), "力矩闭环");
    }
}
